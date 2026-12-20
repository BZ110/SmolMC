//! Trusted in-process M2A control plane. Locks cover lifecycle/admin work only;
//! movement and chunk serialization consume per-world immutable watch snapshots.
pub(crate) mod commands;
pub(crate) mod lighting;
use crate::control::{ControlError, ControlEvent, EVENT_CAPACITY, Events, PlayerSnapshot};
use smolmc_protocol_777::login::Profile;
use smolmc_world::{
    InstanceOverlay, Material, OverlayMemory, WorldError, WorldHandle, WorldId, WorldManager,
    WorldProfile, WorldState,
};
use std::sync::OnceLock;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use tokio::sync::{broadcast, mpsc, watch};

pub type Terrain = InstanceOverlay;
/// A requested world switch ([`Worlds::switch`] / [`Worlds::switch_to`]).
/// `dest` is the exact landing position of a cross-level command teleport
/// (`ServerPlayer.teleport` other-level branch); `None` lets the play loop
/// resolve the safe spawn.
#[derive(Clone, Copy, Debug)]
pub struct SwitchRequest {
    pub world: WorldHandle,
    pub dest: Option<[f64; 3]>,
}
struct Runtime {
    terrain: watch::Sender<Terrain>,
    // Main player directory is global. Collision work visits only players
    // with gameplay state subscribed to this world's terrain.
    collision_players: Vec<i32>,
}
struct Player {
    world: WorldId,
    target: watch::Sender<SwitchRequest>,
    control: Option<(Arc<Profile>, mpsc::Sender<String>)>,
    /// The joined profile's UUID, kept whether or not the control plane is
    /// enabled, so the in-process player API (`validate_player`) works
    /// without the bridge.
    uuid: Option<[u8; 16]>,
    game: Option<crate::gameplay::Shared>,
}
struct CommandRegistration {
    owner: u64,
    audience: Option<ArenaCommandAudience>,
}
#[derive(Clone, Copy)]
struct ArenaCommandAudience {
    world: WorldHandle,
    player: [u8; 16],
}
impl ArenaCommandAudience {
    fn matches(self, world: WorldHandle, player: [u8; 16]) -> bool {
        self.world == world && self.player == player
    }
}
struct Catalog {
    manager: WorldManager,
    worlds: HashMap<WorldId, Runtime>,
    players: HashMap<i32, Player>,
    routes: Vec<WorldId>,
    commands: HashMap<String, CommandRegistration>,
    light_pending: HashMap<WorldId, WorldHandle>,
    container_anchors: Vec<(WorldHandle, [i32; 3])>,
    chests: HashMap<WorldId, (WorldHandle, Arc<crate::storage::Chests>, bool)>,
    furnaces: HashMap<WorldId, (WorldHandle, Arc<crate::furnace::Furnaces>, bool)>,
}
impl Catalog {
    fn protects_instance(&self, handle: WorldHandle) -> bool {
        self.container_anchors
            .iter()
            .any(|&(world, _)| world == handle)
            || self
                .chests
                .get(&handle.id)
                .is_some_and(|&(h, _, protected)| h == handle && protected)
            || self
                .furnaces
                .get(&handle.id)
                .is_some_and(|&(h, _, protected)| h == handle && protected)
    }
}
pub struct Worlds {
    catalog: Mutex<Catalog>,
    events: OnceLock<Events>,
    light_sender: OnceLock<lighting::Sender>,
    light_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    furnace_wake: Arc<tokio::sync::Notify>,
}
pub struct Membership {
    worlds: Arc<Worlds>,
    entity: i32,
    pub handle: WorldHandle,
    pub target: watch::Receiver<SwitchRequest>,
    pub terrain: watch::Receiver<Terrain>,
    pub messages: Option<mpsc::Receiver<String>>,
    pub commands: Option<watch::Receiver<()>>,
}
impl Worlds {
    pub fn new(manager: WorldManager, seed: WorldId) -> Self {
        Self {
            catalog: Mutex::new(Catalog {
                manager,
                worlds: HashMap::new(),
                players: HashMap::new(),
                routes: vec![seed],
                commands: HashMap::new(),
                light_pending: HashMap::new(),
                container_anchors: Vec::new(),
                chests: HashMap::new(),
                furnaces: HashMap::new(),
            }),
            events: OnceLock::new(),
            light_sender: OnceLock::new(),
            light_task: Mutex::new(None),
            furnace_wake: Arc::default(),
        }
    }
    pub fn route(&self, sequence: usize) -> Result<WorldId, WorldError> {
        let c = self.catalog.lock().unwrap();
        if c.routes.is_empty() {
            return Err(WorldError::UnknownInstance);
        }
        Ok(c.routes[sequence % c.routes.len()])
    }
    /// The routed worlds (every joinable instance).
    pub fn routes(&self) -> Vec<WorldId> {
        self.catalog.lock().unwrap().routes.clone()
    }
    pub fn handle(&self, id: WorldId) -> Result<WorldHandle, WorldError> {
        self.catalog.lock().unwrap().manager.handle(id)
    }
    pub fn create(&self) -> Result<WorldHandle, WorldError> {
        self.create_profiled(WorldProfile::default())
    }
    pub fn create_profiled(&self, profile: WorldProfile) -> Result<WorldHandle, WorldError> {
        let mut c = self.catalog.lock().unwrap();
        let spawn = c
            .manager
            .template(smolmc_world::TemplateId(1))
            .ok_or(WorldError::UnknownTemplate)?
            .signature
            .dimension
            .spawn;
        let id = c
            .manager
            .create_profiled(smolmc_world::TemplateId(1), spawn, profile)?;
        c.routes.push(id);
        eprintln!("world={} event=created generation=1", id.0);
        let handle = c.manager.handle(id)?;
        self.emit(&mut c, 1, handle, None, String::new(), None);
        Ok(handle)
    }
    pub fn edit(
        &self,
        handle: WorldHandle,
        pos: [i32; 3],
        material: Material,
    ) -> Result<(), WorldError> {
        self.edit_batch(handle, &[(pos, material)])
    }
    pub fn edit_batch(
        &self,
        handle: WorldHandle,
        edits: &[([i32; 3], Material)],
    ) -> Result<(), WorldError> {
        let mut c = self.catalog.lock().unwrap();
        if c.manager.validate(handle)?.template.terrain.is_some() {
            return Err(WorldError::UnsupportedFeature);
        }
        c.manager.set_blocks(handle, edits)?;
        if let Some(runtime) = c.worlds.get(&handle.id) {
            runtime
                .terrain
                .send_replace(c.manager.instance(handle.id)?.overlay.clone());
        }
        self.emit(&mut c, 5, handle, None, String::new(), None);
        Ok(())
    }
    #[cfg(any(test, unix))]
    pub(crate) fn terrain_snapshot(
        &self,
        handle: WorldHandle,
    ) -> Result<InstanceOverlay, WorldError> {
        Ok(self
            .catalog
            .lock()
            .unwrap()
            .manager
            .validate(handle)?
            .overlay
            .clone())
    }
    #[cfg(unix)]
    pub(crate) fn restore_imported_blocks_with_lights(
        &mut self,
        handle: WorldHandle,
        edits: &[([i32; 3], Material)],
        emitters: &[([i32; 3], u8)],
    ) -> Result<(), WorldError> {
        self.catalog
            .get_mut()
            .unwrap()
            .manager
            .restore_imported_blocks_with_lights(handle, edits, emitters)
    }
    #[cfg(unix)]
    pub(crate) fn protect_container(&mut self, handle: WorldHandle, position: [i32; 3]) {
        self.catalog
            .get_mut()
            .unwrap()
            .container_anchors
            .push((handle, position));
    }
    #[cfg(unix)]
    pub(crate) fn register_chests(
        self: &Arc<Self>,
        handle: WorldHandle,
        chests: Arc<crate::storage::Chests>,
        protected: bool,
    ) {
        self.catalog
            .lock()
            .unwrap()
            .chests
            .insert(handle.id, (handle, chests, protected));
    }
    pub(crate) fn chests(&self, handle: WorldHandle) -> Option<Arc<crate::storage::Chests>> {
        self.catalog
            .lock()
            .unwrap()
            .chests
            .get(&handle.id)
            .filter(|(h, _, _)| *h == handle)
            .map(|(_, chests, _)| Arc::clone(chests))
    }
    pub(crate) fn ensure_ephemeral_chests(
        self: &Arc<Self>,
        handle: WorldHandle,
    ) -> Option<Arc<crate::storage::Chests>> {
        let mut c = self.catalog.lock().unwrap();
        if let Some((h, chests, _)) = c.chests.get(&handle.id)
            && *h == handle
        {
            return Some(Arc::clone(chests));
        }
        let instance = c.manager.validate(handle).ok()?;
        if instance.template.terrain.is_none()
            || !instance
                .profile
                .enabled(smolmc_world::Feature::BlockInteractions)
        {
            return None;
        }
        let chests = Arc::new(crate::storage::Chests::new(handle, Default::default()));
        c.chests
            .insert(handle.id, (handle, Arc::clone(&chests), false));
        Some(chests)
    }
    #[cfg(unix)]
    pub(crate) fn register_furnaces(
        self: &Arc<Self>,
        handle: WorldHandle,
        furnaces: Arc<crate::furnace::Furnaces>,
        protected: bool,
    ) {
        furnaces.bind_worlds(self);
        self.catalog
            .lock()
            .unwrap()
            .furnaces
            .insert(handle.id, (handle, furnaces, protected));
    }
    pub(crate) fn furnaces(&self, handle: WorldHandle) -> Option<Arc<crate::furnace::Furnaces>> {
        self.catalog
            .lock()
            .unwrap()
            .furnaces
            .get(&handle.id)
            .filter(|(h, _, _)| *h == handle)
            .map(|(_, furnaces, _)| Arc::clone(furnaces))
    }
    pub(crate) fn ensure_ephemeral_furnaces(
        self: &Arc<Self>,
        handle: WorldHandle,
    ) -> Option<Arc<crate::furnace::Furnaces>> {
        let mut c = self.catalog.lock().unwrap();
        if let Some((h, furnaces, _)) = c.furnaces.get(&handle.id)
            && *h == handle
        {
            return Some(Arc::clone(furnaces));
        }
        let instance = c.manager.validate(handle).ok()?;
        if instance.template.terrain.is_none()
            || !instance
                .profile
                .enabled(smolmc_world::Feature::BlockInteractions)
        {
            return None;
        }
        let furnaces = Arc::new(crate::furnace::Furnaces::new(handle, Default::default()));
        furnaces.bind_worlds(self);
        c.furnaces
            .insert(handle.id, (handle, Arc::clone(&furnaces), false));
        Some(furnaces)
    }
    pub(crate) fn wake_furnace_lighting(self: &Arc<Self>) {
        self.ensure_lighting_worker();
        self.furnace_wake.notify_one();
    }
    pub fn clone_world(&self, source: WorldHandle) -> Result<WorldHandle, WorldError> {
        let mut c = self.catalog.lock().unwrap();
        if c.protects_instance(source) {
            return Err(WorldError::FeatureDisabled);
        }
        let handle = c.manager.clone_instance(source)?;
        c.routes.push(handle.id);
        self.emit(&mut c, 2, handle, None, String::new(), None);
        Ok(handle)
    }
    pub fn park(&self, handle: WorldHandle) -> Result<(), WorldError> {
        let mut c = self.catalog.lock().unwrap();
        c.manager.park(handle)?;
        self.emit(&mut c, 6, handle, None, String::new(), None);
        Ok(())
    }
    pub fn memory(&self) -> OverlayMemory {
        self.catalog.lock().unwrap().manager.overlay_memory()
    }
    pub fn resources(&self, handle: WorldHandle) -> Result<WorldResources, WorldError> {
        let c = self.catalog.lock().unwrap();
        let i = c.manager.validate(handle)?;
        Ok(WorldResources {
            state: i.state,
            profile: i.profile,
            players: i.players,
            edits: i.overlay.edit_count(),
            modified_chunks: i.overlay.modified_chunks(),
            overlay_charged_bytes: i.overlay.logical_bytes(),
            owned_tasks: 0,
            owned_timers: 0,
        })
    }
    pub fn reset(&self, handle: WorldHandle) -> Result<WorldHandle, WorldError> {
        let mut c = self.catalog.lock().unwrap();
        if c.protects_instance(handle) {
            return Err(WorldError::FeatureDisabled);
        }
        let new = c.manager.reset(handle)?;
        c.light_pending.remove(&handle.id);
        c.chests.remove(&handle.id);
        c.furnaces.remove(&handle.id);
        // Occupied reset is rejected, so idle worlds retain no watch allocation.
        c.worlds.remove(&handle.id);
        self.remove_world_commands(&mut c, handle);
        eprintln!(
            "world={} event=reset generation={}",
            handle.id.0, new.generation
        );
        self.emit(&mut c, 3, new, None, String::new(), None);
        Ok(new)
    }
    pub fn destroy(&self, handle: WorldHandle) -> Result<(), WorldError> {
        let mut c = self.catalog.lock().unwrap();
        if c.protects_instance(handle) {
            return Err(WorldError::FeatureDisabled);
        }
        c.manager.destroy(handle)?;
        crate::gamerules::forget(handle.id);
        c.light_pending.remove(&handle.id);
        c.chests.remove(&handle.id);
        c.furnaces.remove(&handle.id);
        c.worlds.remove(&handle.id);
        self.remove_world_commands(&mut c, handle);
        c.routes.retain(|id| *id != handle.id);
        if c.routes.is_empty() {
            c.routes = Vec::new();
        }
        if c.worlds.is_empty() {
            c.worlds = HashMap::new();
        }
        eprintln!(
            "world={} event=destroyed generation={}",
            handle.id.0, handle.generation
        );
        self.emit(&mut c, 4, handle, None, String::new(), None);
        Ok(())
    }
    pub fn switch(&self, entity: i32, target: WorldHandle) -> Result<(), WorldError> {
        self.switch_request(
            entity,
            SwitchRequest {
                world: target,
                dest: None,
            },
        )
    }
    /// A cross-level command teleport (`execute in <dim> run tp`): the play
    /// loop lands the player at `dest` instead of resolving a safe spawn.
    pub fn switch_to(
        &self,
        entity: i32,
        target: WorldHandle,
        dest: [f64; 3],
    ) -> Result<(), WorldError> {
        self.switch_request(
            entity,
            SwitchRequest {
                world: target,
                dest: Some(dest),
            },
        )
    }
    fn switch_request(&self, entity: i32, request: SwitchRequest) -> Result<(), WorldError> {
        let c = self.catalog.lock().unwrap();
        c.manager.validate(request.world)?;
        c.players
            .get(&entity)
            .ok_or(WorldError::UnknownPlayer)?
            .target
            .send_replace(request);
        Ok(())
    }
    #[cfg(test)]
    pub fn attach(
        self: &Arc<Self>,
        entity: i32,
        handle: WorldHandle,
    ) -> Result<Membership, WorldError> {
        self.attach_profile(entity, handle, None)
    }
    #[cfg(test)]
    pub fn attach_profile(
        self: &Arc<Self>,
        entity: i32,
        handle: WorldHandle,
        profile: Option<Arc<Profile>>,
    ) -> Result<Membership, WorldError> {
        self.attach_game(entity, handle, profile, None)
    }
    pub fn attach_game(
        self: &Arc<Self>,
        entity: i32,
        handle: WorldHandle,
        profile: Option<Arc<Profile>>,
        game: Option<crate::gameplay::Shared>,
    ) -> Result<Membership, WorldError> {
        let mut c = self.catalog.lock().unwrap();
        c.manager.validate(handle)?;
        if c.players.len() >= crate::PLAYER_CAPACITY || c.players.contains_key(&entity) {
            return Err(WorldError::CapacityExceeded);
        }
        c.manager.enter(handle.id)?;
        let (target, receiver) = watch::channel(SwitchRequest {
            world: handle,
            dest: None,
        });
        let terrain = subscribe(&mut c, handle.id, game.as_ref().map(|_| entity));
        let mut messages = None;
        let uuid = profile.as_ref().map(|p| p.uuid);
        let control = profile
            .filter(|_| self.events.get().is_some())
            .map(|profile| {
                let (tx, rx) = mpsc::channel(8);
                messages = Some(rx);
                (profile, tx)
            });
        let snapshot = control
            .as_ref()
            .map(|(p, _)| PlayerSnapshot::new(entity, p, handle));
        c.players.insert(
            entity,
            Player {
                world: handle.id,
                target,
                control,
                uuid,
                game,
            },
        );
        self.emit(&mut c, 7, handle, snapshot, String::new(), None);
        eprintln!("entity={entity} world={} event=entered", handle.id.0);
        Ok(Membership {
            worlds: Arc::clone(self),
            entity,
            handle,
            target: receiver,
            terrain,
            messages,
            commands: self.events.get().map(|e| e.commands.subscribe()),
        })
    }
    pub fn enable_control(&self) -> Result<(), ControlError> {
        let c = self.catalog.lock().unwrap();
        if !c.players.is_empty() && self.events.get().is_none() {
            return Err(ControlError::Conflict);
        }
        self.events.get_or_init(|| {
            let (tx, _) = broadcast::channel(EVENT_CAPACITY);
            let (commands, _) = watch::channel(());
            Events {
                tx,
                commands,
                sequence: Mutex::new(0),
            }
        });
        Ok(())
    }
    pub fn control_enabled(&self) -> bool {
        self.events.get().is_some()
    }
    pub fn events(&self) -> Result<broadcast::Receiver<Arc<ControlEvent>>, ControlError> {
        self.events
            .get()
            .map(|e| e.tx.subscribe())
            .ok_or(ControlError::Disabled)
    }
    fn emit(
        &self,
        _c: &mut Catalog,
        kind: u8,
        world: WorldHandle,
        player: Option<PlayerSnapshot>,
        text: String,
        owner: Option<u64>,
    ) {
        if let Some(events) = self.events.get() {
            events.emit(ControlEvent {
                sequence: 0,
                kind,
                world,
                player,
                text,
                owner,
                combat: None,
            });
        }
    }
    pub fn list(&self) -> Vec<WorldHandle> {
        let c = self.catalog.lock().unwrap();
        c.routes
            .iter()
            .map(|id| c.manager.handle(*id).unwrap())
            .collect()
    }
    pub fn read(
        &self,
        handle: WorldHandle,
        positions: &[[i32; 3]],
    ) -> Result<Vec<Material>, WorldError> {
        if positions.len() > 4096 {
            return Err(WorldError::BatchTooLarge);
        }
        let c = self.catalog.lock().unwrap();
        let i = c.manager.validate(handle)?;
        if positions.iter().any(|p| {
            p[0].abs_diff(0) > 100000 || p[2].abs_diff(0) > 100000 || !(-64..=319).contains(&p[1])
        }) {
            return Err(WorldError::InvalidPosition);
        }
        Ok(positions
            .iter()
            .map(|p| {
                i.overlay
                    .override_at(*p)
                    .unwrap_or_else(|| i.template.material(*p))
            })
            .collect())
    }
    pub fn combat_snapshot(
        &self,
        entity: i32,
        uuid: [u8; 16],
    ) -> Result<crate::control::CombatSnapshot, ControlError> {
        let game = {
            let c = self.catalog.lock().unwrap();
            let player = c.players.get(&entity).ok_or(WorldError::UnknownPlayer)?;
            let (profile, _) = player.control.as_ref().ok_or(ControlError::Disabled)?;
            if profile.uuid != uuid {
                return Err(WorldError::StaleHandle.into());
            }
            player.game.clone().ok_or(ControlError::Disabled)?
        };
        let state = game.lock().unwrap().snapshot();
        Ok(state)
    }
    pub fn inventory_snapshot(
        &self,
        entity: i32,
        uuid: [u8; 16],
    ) -> Result<crate::gameplay::Inventory, ControlError> {
        let c = self.catalog.lock().unwrap();
        let p = c.players.get(&entity).ok_or(WorldError::UnknownPlayer)?;
        if p.control
            .as_ref()
            .is_none_or(|(profile, _)| profile.uuid != uuid)
        {
            return Err(WorldError::StaleHandle.into());
        }
        let game = p.game.clone().ok_or(ControlError::Disabled)?;
        drop(c);
        let inventory = game.lock().unwrap().inventory.clone();
        Ok(inventory)
    }
    pub fn combat_event(
        &self,
        kind: u8,
        world: WorldHandle,
        player: crate::control::PlayerSnapshot,
        notice: crate::control::CombatNotice,
    ) {
        if let Some(events) = self.events.get() {
            events.emit(ControlEvent {
                sequence: 0,
                kind,
                world,
                player: Some(player),
                text: String::new(),
                owner: None,
                combat: Some(notice),
            });
        }
    }
    pub fn players(&self) -> Vec<PlayerSnapshot> {
        let c = self.catalog.lock().unwrap();
        c.players
            .iter()
            .filter_map(|(id, p)| {
                p.control.as_ref().map(|(profile, _)| {
                    PlayerSnapshot::new(*id, profile, c.manager.handle(p.world).unwrap())
                })
            })
            .collect()
    }
    pub fn control_player(
        &self,
        entity: i32,
        uuid: [u8; 16],
        target: Option<WorldHandle>,
        message: Option<String>,
    ) -> Result<(), ControlError> {
        let c = self.catalog.lock().unwrap();
        let p = c.players.get(&entity).ok_or(WorldError::UnknownPlayer)?;
        let (profile, tx) = p.control.as_ref().ok_or(ControlError::Disabled)?;
        if profile.uuid != uuid {
            return Err(WorldError::StaleHandle.into());
        }
        if let Some(target) = target {
            c.manager.validate(target)?;
            p.target.send_replace(SwitchRequest {
                world: target,
                dest: None,
            });
        }
        if let Some(message) = message {
            if message.len() > 1024 || message.chars().any(|c| c.is_control()) {
                return Err(ControlError::InvalidRequest);
            }
            tx.try_send(message)
                .map_err(|_| ControlError::Backpressure)?;
        }
        Ok(())
    }
    pub fn register_command(&self, owner: u64, name: &str) -> Result<(), ControlError> {
        self.register(owner, name, None)
    }
    pub fn register_arena_command(
        &self,
        owner: u64,
        name: &str,
        world: WorldHandle,
        player: [u8; 16],
    ) -> Result<(), ControlError> {
        self.register(owner, name, Some(ArenaCommandAudience { world, player }))
    }
    fn register(
        &self,
        owner: u64,
        name: &str,
        audience: Option<ArenaCommandAudience>,
    ) -> Result<(), ControlError> {
        if self.events.get().is_none() {
            return Err(ControlError::Disabled);
        }
        if name.is_empty()
            || name.len() > 32
            || !name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        {
            return Err(ControlError::InvalidRequest);
        }
        let mut c = self.catalog.lock().unwrap();
        if let Some(audience) = audience {
            c.manager.validate(audience.world)?;
        }
        if c.commands.contains_key(name) {
            return Err(ControlError::Conflict);
        }
        if c.commands.len() >= 64 {
            return Err(ControlError::Backpressure);
        }
        c.commands
            .insert(name.to_owned(), CommandRegistration { owner, audience });
        self.commands_changed();
        Ok(())
    }
    pub fn unregister_commands(&self, owner: u64, name: Option<&str>) {
        let mut c = self.catalog.lock().unwrap();
        self.remove_commands(&mut c, |key, command| {
            command.owner == owner && name.is_none_or(|name| name == key)
        });
    }
    fn remove_world_commands(&self, c: &mut Catalog, world: WorldHandle) {
        self.remove_commands(c, |_, command| {
            command
                .audience
                .is_some_and(|audience| audience.world == world)
        });
    }
    fn remove_commands(
        &self,
        c: &mut Catalog,
        matches: impl Fn(&str, &CommandRegistration) -> bool,
    ) {
        let previous = c.commands.len();
        c.commands.retain(|name, command| !matches(name, command));
        if c.commands.len() != previous {
            self.commands_changed();
        }
    }
    fn commands_changed(&self) {
        if let Some(events) = self.events.get() {
            events.commands.send_replace(());
        }
    }
    pub fn command_names(&self, world: WorldHandle, player: [u8; 16]) -> Vec<String> {
        let c = self.catalog.lock().unwrap();
        let mut names: Vec<_> = c
            .commands
            .iter()
            .filter(|(_, command)| command.audience.is_none_or(|a| a.matches(world, player)))
            .map(|(name, _)| name.clone())
            .collect();
        names.sort_unstable();
        names
    }
    pub fn invoke_command(&self, entity: Option<i32>, command: &str) -> Result<(), ControlError> {
        if command.len() > 256 || command.chars().any(|c| c.is_control()) {
            return Err(ControlError::InvalidRequest);
        }
        let name = command.split(' ').next().unwrap_or("");
        let mut c = self.catalog.lock().unwrap();
        let registration = c.commands.get(name).ok_or(ControlError::InvalidRequest)?;
        let player = entity.and_then(|id| {
            c.players.get(&id).and_then(|p| {
                p.control.as_ref().map(|(profile, _)| {
                    PlayerSnapshot::new(id, profile, c.manager.handle(p.world).unwrap())
                })
            })
        });
        if let Some(audience) = registration.audience
            && player
                .as_ref()
                .is_none_or(|p| !audience.matches(p.world, p.uuid))
        {
            return Err(ControlError::PermissionDenied);
        }
        let owner = registration.owner;
        let world = player.as_ref().map(|p| p.world).unwrap_or(WorldHandle {
            id: WorldId(0),
            generation: 0,
        });
        self.emit(&mut c, 10, world, player, command.to_owned(), Some(owner));
        Ok(())
    }
    pub fn empty(&self) -> bool {
        self.catalog.lock().unwrap().players.is_empty()
    }
    pub(crate) fn validate_world(&self, handle: WorldHandle) -> Result<WorldId, ControlError> {
        let c = self.catalog.lock().unwrap();
        c.manager.validate(handle)?;
        Ok(handle.id)
    }
    pub(crate) fn validate_player(
        &self,
        entity: i32,
        uuid: [u8; 16],
    ) -> Result<(WorldHandle, WorldId), ControlError> {
        let c = self.catalog.lock().unwrap();
        let p = c.players.get(&entity).ok_or(WorldError::UnknownPlayer)?;
        if p.uuid.ok_or(ControlError::Disabled)? != uuid {
            return Err(WorldError::StaleHandle.into());
        }
        let handle = c.manager.handle(p.world)?;
        Ok((handle, p.world))
    }
    /// Gameplay state of a connected player (command handlers).
    pub(crate) fn player_game(&self, entity: i32) -> Option<crate::gameplay::Shared> {
        let c = self.catalog.lock().unwrap();
        c.players.get(&entity).and_then(|p| p.game.clone())
    }
    /// Test-only, read-only: true while any world has a lighting job in
    /// flight (`light_pending`), or while the catalog is locked (reported as
    /// pending so callers retry). The vanilla-likeness harness's `settle()`
    /// waits on it. Never blocks and changes no state or scheduling.
    #[cfg(all(test, unix, feature = "vanilla-likeness"))]
    pub(crate) fn test_light_pending(&self) -> bool {
        self.catalog
            .try_lock()
            .map_or(true, |c| !c.light_pending.is_empty())
    }
    #[cfg(test)]
    pub(crate) fn test_game(&self, entity: i32) -> Option<crate::gameplay::Shared> {
        self.catalog
            .lock()
            .unwrap()
            .players
            .get(&entity)
            .and_then(|p| p.game.clone())
    }
}
impl Membership {
    pub fn move_to(&mut self, target: WorldHandle) -> Result<(), WorldError> {
        let mut c = self.worlds.catalog.lock().unwrap();
        c.manager.validate(target)?;
        c.manager.enter(target.id)?;
        c.manager.leave(self.handle.id)?;
        let player = c.players.get_mut(&self.entity).unwrap();
        let collision_player = player.game.as_ref().map(|_| self.entity);
        player.world = target.id;
        let changed_world = self.handle.id != target.id;
        if changed_world {
            unsubscribe(&mut c, self.handle.id, collision_player);
        }
        let snapshot = c
            .players
            .get(&self.entity)
            .and_then(|p| p.control.as_ref())
            .map(|(p, _)| PlayerSnapshot::new(self.entity, p, target));
        self.worlds
            .emit(&mut c, 9, target, snapshot, String::new(), None);
        self.handle = target;
        self.terrain = subscribe(
            &mut c,
            target.id,
            collision_player.filter(|_| changed_world),
        );
        eprintln!(
            "entity={} world={} event=switched generation={}",
            self.entity, target.id.0, target.generation
        );
        Ok(())
    }
}
impl Drop for Membership {
    fn drop(&mut self) {
        let mut c = self.worlds.catalog.lock().unwrap();
        if let Some(player) = c.players.remove(&self.entity) {
            let snapshot = player
                .control
                .as_ref()
                .map(|(p, _)| PlayerSnapshot::new(self.entity, p, self.handle));
            self.worlds
                .emit(&mut c, 8, self.handle, snapshot, String::new(), None);
            c.manager
                .leave(player.world)
                .expect("membership pins occupied world");
            unsubscribe(
                &mut c,
                player.world,
                player.game.as_ref().map(|_| self.entity),
            );
            if c.worlds.is_empty() {
                c.worlds = HashMap::new();
            }
        }
        if c.players.is_empty() {
            c.players = HashMap::new();
        }
    }
}

fn subscribe(
    c: &mut Catalog,
    id: WorldId,
    collision_player: Option<i32>,
) -> watch::Receiver<Terrain> {
    let runtime = c.worlds.entry(id).or_insert_with(|| {
        let (terrain, _) = watch::channel(c.manager.instance(id).unwrap().overlay.clone());
        Runtime {
            terrain,
            collision_players: Vec::new(),
        }
    });
    if let Some(entity) = collision_player {
        runtime.collision_players.push(entity);
    }
    runtime.terrain.subscribe()
}

fn unsubscribe(c: &mut Catalog, id: WorldId, collision_player: Option<i32>) {
    if c.manager.instance(id).unwrap().players == 0 {
        c.worlds.remove(&id);
    } else if let Some(entity) = collision_player {
        let players = &mut c.worlds.get_mut(&id).unwrap().collision_players;
        let index = players
            .iter()
            .position(|&id| id == entity)
            .expect("tracked member");
        players.swap_remove(index);
    }
}
#[derive(Clone, Copy, Debug)]
pub struct WorldResources {
    pub state: WorldState,
    pub profile: WorldProfile,
    pub players: usize,
    pub edits: usize,
    pub modified_chunks: usize,
    pub overlay_charged_bytes: usize,
    /// Actual world-owned construction counts. The shared directory/session and
    /// runtime timers are not charged as per-world workers.
    pub owned_tasks: usize,
    pub owned_timers: usize,
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn membership_pins_worlds_cancel_releases_and_stale_requests_fail() {
        let service = crate::Service::new().unwrap();
        let a = service.default_world().unwrap();
        let b = service.create_world().unwrap();
        let membership = service.worlds.attach(1, a).unwrap();
        assert_eq!(service.destroy_world(a), Err(WorldError::Occupied));
        assert_eq!(service.reset_world(a), Err(WorldError::Occupied));
        let pin = Arc::clone(&service.worlds);
        let task = tokio::spawn(async move {
            let _membership = membership;
            std::future::pending::<()>().await;
        });
        tokio::task::yield_now().await;
        task.abort();
        let _ = task.await;
        assert!(pin.empty());
        let new = service.reset_world(a).unwrap();
        assert!(matches!(
            service.worlds.attach(1, a),
            Err(WorldError::StaleHandle)
        ));
        let mut member = service.worlds.attach(1, new).unwrap();
        service.switch_player(1, b).unwrap();
        service.destroy_world(b).unwrap();
        assert_eq!(member.move_to(b), Err(WorldError::UnknownInstance));
        assert_eq!(service.destroy_world(new), Err(WorldError::Occupied));
        drop(member);
        service.destroy_world(new).unwrap();
        service.shutdown().await.unwrap();
    }
    #[test]
    fn optional_control_events_player_identity_message_bound_and_startup_guard() {
        let service = crate::Service::new().unwrap();
        let a = service.default_world().unwrap();
        let late = service.worlds.attach(42, a).unwrap();
        assert_eq!(service.enable_control(), Err(ControlError::Conflict));
        drop(late);
        service.enable_control().unwrap();
        let mut events = service.control_events().unwrap();
        let profile = Arc::new(Profile {
            uuid: [9; 16],
            name: "Fixture".into(),
            properties: Vec::new(),
        });
        let mut member = service.worlds.attach_profile(1, a, Some(profile)).unwrap();
        let event = events.try_recv().unwrap();
        assert_eq!(event.kind, 7);
        assert_eq!(event.player.as_ref().unwrap().uuid, [9; 16]);
        assert_eq!(service.list_players().len(), 1);
        assert_eq!(
            service.control_player(1, [8; 16], None, Some("spoof".into())),
            Err(WorldError::StaleHandle.into())
        );
        for _ in 0..8 {
            service
                .control_player(1, [9; 16], None, Some("bounded".into()))
                .unwrap();
        }
        assert_eq!(
            service.control_player(1, [9; 16], None, Some("overflow".into())),
            Err(ControlError::Backpressure)
        );
        assert_eq!(
            member.messages.as_mut().unwrap().try_recv().unwrap(),
            "bounded"
        );
        let b = service.create_world().unwrap();
        assert_eq!(events.try_recv().unwrap().kind, 1);
        member.move_to(b).unwrap();
        assert_eq!(events.try_recv().unwrap().kind, 9);
        drop(member);
        assert_eq!(events.try_recv().unwrap().kind, 8);
        assert!(service.list_players().is_empty());
        assert_eq!(
            service.control_player(1, [9; 16], None, Some("expired".into())),
            Err(WorldError::UnknownPlayer.into())
        );
    }
    #[test]
    fn reset_and_destroy_release_terrain_snapshots() {
        let service = crate::Service::new().unwrap();
        let a = service.default_world().unwrap();
        service.edit_world(a, [8, 62, 8], Material::Air).unwrap();
        let held = {
            let c = service.worlds.catalog.lock().unwrap();
            assert!(c.worlds.is_empty());
            c.manager.instance(a.id).unwrap().overlay.clone()
        };
        let used = service.world_overlay_memory().charged_bytes;
        assert!(used > 0);
        let a = service.reset_world(a).unwrap();
        assert_eq!(service.world_overlay_memory().charged_bytes, used); // retained reader still charged
        service.destroy_world(a).unwrap();
        drop(held);
        assert_eq!(service.world_overlay_memory().charged_bytes, 0);
    }
}

#[cfg(test)]
mod m2b_tests {
    use super::*;
    #[test]
    fn concurrent_lifecycle_clone_isolation_and_cleanup() {
        let service = Arc::new(crate::Service::new().unwrap());
        std::thread::scope(|scope| {
            for thread in 0..4 {
                let service = Arc::clone(&service);
                scope.spawn(move || {
                    for round in 0..100 {
                        let a = service.create_world().unwrap();
                        let pos = [thread * 16, 0, round];
                        service.edit_world(a, pos, Material::Air).unwrap();
                        let b = service.clone_world(a).unwrap();
                        service.edit_world(b, pos, Material::Stone).unwrap();
                        assert_eq!(service.world_resources(a).unwrap().edits, 1);
                        assert_eq!(service.world_resources(b).unwrap().edits, 0);
                        let fresh = service.reset_world(b).unwrap();
                        assert!(matches!(
                            service.world_resources(b),
                            Err(WorldError::StaleHandle)
                        ));
                        service.park_world(fresh).unwrap();
                        let r = service.world_resources(fresh).unwrap();
                        assert_eq!(r.owned_tasks + r.owned_timers, 0);
                        service.destroy_world(a).unwrap();
                        service.destroy_world(fresh).unwrap();
                    }
                });
            }
        });
        assert_eq!(service.world_overlay_memory().charged_bytes, 0);
        assert!(service.worlds.catalog.lock().unwrap().worlds.is_empty());
    }
    #[test]
    fn per_world_profile_and_lazy_watch_ownership() {
        let service = crate::Service::new().unwrap();
        let readonly = service
            .create_world_with_profile(WorldProfile::read_only())
            .unwrap();
        assert_eq!(
            service.edit_world(readonly, [0, 0, 0], Material::Air),
            Err(WorldError::FeatureDisabled)
        );
        let profile = WorldProfile::resolve(
            &[smolmc_world::Feature::WorldEdits],
            smolmc_world::WorldLimits {
                max_modified_chunks: 1,
                ..smolmc_world::WorldLimits::default()
            },
        )
        .unwrap();
        let world = service.create_world_with_profile(profile).unwrap();
        assert_eq!(
            service.edit_world_batch(
                world,
                &[([0, 0, 0], Material::Air), ([16, 0, 0], Material::Air)]
            ),
            Err(WorldError::WorldBudgetExceeded)
        );
        assert_eq!(service.world_resources(world).unwrap().edits, 0);
        assert_eq!(service.world_overlay_memory().charged_bytes, 0);
        assert!(service.worlds.catalog.lock().unwrap().worlds.is_empty());
        let member = service.worlds.attach(1, world).unwrap();
        assert_eq!(service.worlds.catalog.lock().unwrap().worlds.len(), 1);
        drop(member);
        assert!(service.worlds.catalog.lock().unwrap().worlds.is_empty());
        assert_eq!(
            service.world_resources(world).unwrap().state,
            WorldState::Parked
        );
        service.destroy_world(world).unwrap();
        service.destroy_world(readonly).unwrap();
    }
}
