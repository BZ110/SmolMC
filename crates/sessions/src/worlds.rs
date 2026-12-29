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
    /// EXT-3 (ADR-012): trusted native command provider consulted at the
    /// invoke boundary. `None` is the legacy name-only registration path
    /// (bridge ops 15/16/17/25) and keeps its exact previous behavior.
    provider: Option<Arc<dyn crate::extensions::CommandProvider>>,
    /// EXT-4 D1: registry-minted provider id (monotonic from 1) for
    /// provider-backed registrations; `0` is the legacy/unattributed
    /// sentinel and is never minted for name-only registrations.
    provider_id: u32,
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
    /// EXT-1 (ADR-012): trusted native terrain providers, consulted only
    /// under this catalog lock. Empty registry = disabled path.
    extensions: crate::extensions::TerrainRegistry,
    /// EXT-3 (ADR-012): command-provider observation state (counters +
    /// bounded audit ring). Provider references live in `commands`; this
    /// registry only records conflicts and consult outcomes. Mutated only
    /// under this catalog lock.
    command_registry: crate::extensions::CommandRegistry,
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
                extensions: crate::extensions::TerrainRegistry::default(),
                command_registry: crate::extensions::CommandRegistry::default(),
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
        // EXT-1 (ADR-012): control-plane funnel of the terrain authority
        // boundary; decisions flow through the existing commit path.
        let rewritten;
        let edits = match c.extensions.admit(handle, false, edits) {
            crate::extensions::Admission::Proceed => edits,
            crate::extensions::Admission::Rewrite(replacement) => {
                rewritten = replacement;
                &rewritten
            }
            crate::extensions::Admission::Denied => return Err(WorldError::ExtensionDenied),
        };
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
    /// EXT-1 (ADR-012): register a trusted native terrain provider. The
    /// manifest is validated; ids are monotonic and never reused.
    pub fn register_terrain_provider(
        &self,
        manifest: crate::extensions::ExtensionManifest,
        provider: Arc<dyn crate::extensions::TerrainProvider>,
    ) -> Result<crate::extensions::ExtensionId, crate::extensions::ExtensionError> {
        self.catalog
            .lock()
            .unwrap()
            .extensions
            .register(manifest, provider)
    }
    /// EXT-1: revoke a provider; future admissions skip it. Bounded audit
    /// entries already recorded remain.
    pub fn unregister_terrain_provider(
        &self,
        id: crate::extensions::ExtensionId,
    ) -> Result<(), crate::extensions::ExtensionError> {
        self.catalog.lock().unwrap().extensions.unregister(id)
    }
    /// EXT-1: sessions-local observation snapshot (counters + bounded ring).
    pub fn extension_diagnostics(&self) -> crate::extensions::ExtensionDiagnostics {
        self.catalog.lock().unwrap().extensions.diagnostics()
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
    /// EXT-3 (ADR-012): register a trusted native command provider under a
    /// name. Same gates as [`Worlds::register_command`] (disabled, name
    /// charset/bound, first-wins conflict, 64-name budget), plus manifest
    /// validation at the same EXT-1 bounds. The provider is consulted only
    /// at the invoke boundary, after all existing gates; collisions keep
    /// first-registration-wins and are audited + counted. Unregistration
    /// uses the existing owner-scoped [`Worlds::unregister_commands`].
    pub fn register_command_provider(
        &self,
        owner: u64,
        name: &str,
        manifest: crate::extensions::ExtensionManifest,
        provider: Arc<dyn crate::extensions::CommandProvider>,
    ) -> Result<(), ControlError> {
        if self.events.get().is_none() {
            return Err(ControlError::Disabled);
        }
        if !Self::command_name_valid(name) {
            return Err(ControlError::InvalidRequest);
        }
        // Manifest validation shares the EXT-1 bounds; any violation fails
        // the registration closed (mapped to the request-shape error).
        crate::extensions::validate_manifest(&manifest)
            .map_err(|_| ControlError::InvalidRequest)?;
        let mut c = self.catalog.lock().unwrap();
        if c.commands.contains_key(name) {
            c.command_registry.record_conflict(name);
            return Err(ControlError::Conflict);
        }
        if c.commands.len() >= 64 {
            return Err(ControlError::Backpressure);
        }
        // EXT-4 D1/D2: the id is minted only after every rejection gate
        // (rejected registrations consume none) and the admission emits
        // the Registered half of the lifecycle pair.
        let provider_id = c.command_registry.mint_provider_id();
        c.commands.insert(
            name.to_owned(),
            CommandRegistration {
                owner,
                audience: None,
                provider: Some(provider),
                provider_id,
            },
        );
        c.command_registry.record_lifecycle(
            crate::extensions::LifecycleAction::Registered,
            // The minted command id stays u32 in the registry; the
            // lifecycle ring carries u64 (supersession 2026-12-28).
            u64::from(provider_id),
            name,
        );
        self.commands_changed();
        Ok(())
    }
    /// EXT-3: sessions-local command-provider observation snapshot
    /// (counters + bounded ring; provider count from live registrations).
    pub fn command_diagnostics(&self) -> crate::extensions::CommandDiagnostics {
        let c = self.catalog.lock().unwrap();
        let providers = c
            .commands
            .values()
            .filter(|registration| registration.provider.is_some())
            .count();
        c.command_registry.diagnostics(providers)
    }
    fn command_name_valid(name: &str) -> bool {
        !name.is_empty()
            && name.len() <= 32
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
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
        if !Self::command_name_valid(name) {
            return Err(ControlError::InvalidRequest);
        }
        let mut c = self.catalog.lock().unwrap();
        if let Some(audience) = audience {
            c.manager.validate(audience.world)?;
        }
        if c.commands.contains_key(name) {
            // EXT-3: first-registration-wins stays, but the collision is
            // now audited and counted (previously silent).
            c.command_registry.record_conflict(name);
            return Err(ControlError::Conflict);
        }
        if c.commands.len() >= 64 {
            return Err(ControlError::Backpressure);
        }
        c.commands.insert(
            name.to_owned(),
            CommandRegistration {
                owner,
                audience,
                provider: None,
                // EXT-4 D2: legacy name-only registrations are NOT
                // extensions: no id is minted, no lifecycle event emits.
                provider_id: 0,
            },
        );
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
        // EXT-4 D2: each provider-backed removal emits a Revoked lifecycle
        // event (name + minted id). Legacy name-only registrations are not
        // extensions and stay silent. The collect happens before the
        // retain so the closure borrows end cleanly.
        let revoked: Vec<(u32, String)> = c
            .commands
            .iter()
            .filter(|(name, command)| matches(name, command))
            .filter_map(|(name, command)| {
                command
                    .provider
                    .as_ref()
                    .map(|_| (command.provider_id, name.clone()))
            })
            .collect();
        c.commands.retain(|name, command| !matches(name, command));
        for (id, name) in revoked {
            c.command_registry.record_lifecycle(
                crate::extensions::LifecycleAction::Revoked,
                // The minted command id stays u32 in registrations; the
                // lifecycle ring carries u64 (supersession 2026-12-28).
                u64::from(id),
                &name,
            );
        }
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
        // EXT-3 (ADR-012): consult the provider only when one is registered
        // (legacy name-only registrations take the byte-identical path
        // below). The Arc is cloned out of the registry first (EXT-1
        // pattern) so the consult can run under the catalog lock; the
        // callback is synchronous and must not re-enter `Worlds`. A Deny
        // returns the same PermissionDenied as the audience gate,
        // preserving the client unknown-command collapse and the bridge
        // status-3 mapping.
        if let Some(provider) = registration.provider.clone() {
            // EXT-4 D1: the minted id is copied out before the consult so
            // the registry borrow ends cleanly under the catalog lock.
            let provider_id = registration.provider_id;
            let ctx = crate::extensions::CommandContext {
                name,
                command,
                world,
                player: player.as_ref().map(|p| crate::extensions::PlayerSnapshot {
                    world: p.world.id,
                    uuid: p.uuid,
                }),
            };
            if matches!(
                c.command_registry.consult(&ctx, provider_id, &provider),
                crate::extensions::CommandAdmission::Denied
            ) {
                return Err(ControlError::PermissionDenied);
            }
        }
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

/// EXT-1 (ADR-012): the terrain authority boundary enforces provider
/// decisions end-to-end through the control-plane funnel.
#[cfg(test)]
mod ext_tests {
    use super::*;
    use crate::extensions::{
        AuditOutcome, CAP_TERRAIN_INTERCEPT, ExtensionManifest, TerrainContext, TerrainDecision,
        TerrainProvider,
    };
    use std::sync::atomic::{AtomicBool, Ordering};

    struct PolicyProbe {
        manifest: ExtensionManifest,
        deny_initial: AtomicBool,
        rewrite_to: std::sync::Mutex<Option<Material>>,
    }
    impl PolicyProbe {
        fn new(name: &str, capabilities: u32) -> Arc<Self> {
            Arc::new(Self {
                manifest: ExtensionManifest {
                    name: name.to_string(),
                    version: "0.1.0".to_string(),
                    capabilities,
                },
                deny_initial: AtomicBool::new(true),
                rewrite_to: std::sync::Mutex::new(None),
            })
        }
    }
    impl TerrainProvider for PolicyProbe {
        fn manifest(&self) -> &ExtensionManifest {
            &self.manifest
        }
        fn on_terrain_submit(&self, ctx: &TerrainContext<'_>) -> TerrainDecision<'_> {
            // The bootstrap/created worlds start at generation 1; a reset
            // advances the generation, so <= 1 means "pre-reset".
            if ctx.world.generation <= 1 && self.deny_initial.load(Ordering::Relaxed) {
                return TerrainDecision::Deny {
                    reason: "initial-generation policy",
                };
            }
            match *self.rewrite_to.lock().unwrap() {
                Some(material) => TerrainDecision::Rewrite {
                    // Fixed target position, distinct from the requested one,
                    // so the committed result proves the rewrite replaced the
                    // batch (a same-position rewrite to the template material
                    // would collapse to no visible override).
                    edits: vec![([9, 62, 8], material)],
                },
                None => TerrainDecision::Allow,
            }
        }
    }
    fn manifest(name: &str, capabilities: u32) -> ExtensionManifest {
        ExtensionManifest {
            name: name.to_string(),
            version: "0.1.0".to_string(),
            capabilities,
        }
    }

    #[test]
    fn denied_provider_blocks_commit_and_audits() {
        let service = crate::Service::new().unwrap();
        let world = service.default_world().unwrap();
        let probe = PolicyProbe::new("denier", CAP_TERRAIN_INTERCEPT);
        let id = service
            .register_terrain_provider(
                manifest("denier", CAP_TERRAIN_INTERCEPT),
                Arc::clone(&probe) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        assert_eq!(
            service.edit_world(world, [8, 62, 8], Material::Air),
            Err(WorldError::ExtensionDenied)
        );
        assert_eq!(service.world_resources(world).unwrap().edits, 0);
        let diagnostics = service.extension_diagnostics();
        assert_eq!(diagnostics.counters.denied, 1);
        assert_eq!(diagnostics.audit.len(), 1);
        assert_eq!(diagnostics.audit[0].extension, id);
        assert_eq!(diagnostics.audit[0].outcome, AuditOutcome::Denied);
        assert_eq!(diagnostics.audit[0].detail, "initial-generation policy");
        assert_eq!(diagnostics.audit[0].world, world);
        assert!(!diagnostics.audit[0].client);
        service.unregister_terrain_provider(id).unwrap();
    }

    #[test]
    fn rewrite_provider_replaces_material_through_the_funnel() {
        let service = crate::Service::new().unwrap();
        let world = service.default_world().unwrap();
        let probe = PolicyProbe::new("rewriter", CAP_TERRAIN_INTERCEPT);
        probe.deny_initial.store(false, Ordering::Relaxed);
        *probe.rewrite_to.lock().unwrap() = Some(Material::Air);
        service
            .register_terrain_provider(
                manifest("rewriter", CAP_TERRAIN_INTERCEPT),
                Arc::clone(&probe) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        service
            .edit_world(world, [8, 62, 8], Material::Air)
            .unwrap();
        assert_eq!(service.world_resources(world).unwrap().edits, 1);
        // The provider redirected the batch to its fixed position; the
        // requested position stays untouched (Stone template).
        assert_eq!(
            service
                .worlds
                .terrain_snapshot(world)
                .unwrap()
                .override_at([8, 62, 8]),
            None
        );
        assert_eq!(
            service
                .worlds
                .terrain_snapshot(world)
                .unwrap()
                .override_at([9, 62, 8]),
            Some(Material::Air)
        );
        assert_eq!(service.extension_diagnostics().counters.rewritten, 1);
    }

    #[test]
    fn ungranted_provider_cannot_deny_or_rewrite() {
        let service = crate::Service::new().unwrap();
        let world = service.default_world().unwrap();
        let probe = PolicyProbe::new("observer", 0);
        *probe.rewrite_to.lock().unwrap() = Some(Material::Stone);
        service
            .register_terrain_provider(
                manifest("observer", 0),
                Arc::clone(&probe) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        // Generation zero would deny; the missing capability fails closed
        // toward the engine instead.
        service
            .edit_world(world, [8, 62, 8], Material::Air)
            .unwrap();
        assert_eq!(service.world_resources(world).unwrap().edits, 1);
        assert_eq!(
            service
                .worlds
                .terrain_snapshot(world)
                .unwrap()
                .override_at([8, 62, 8]),
            Some(Material::Air)
        );
        let diagnostics = service.extension_diagnostics();
        assert_eq!(diagnostics.counters.capability_skipped, 1);
        assert_eq!(diagnostics.counters.denied, 0);
        assert_eq!(diagnostics.counters.rewritten, 0);
    }

    #[test]
    fn reset_generation_flows_to_providers_and_new_handle_commits() {
        let service = crate::Service::new().unwrap();
        let world = service.default_world().unwrap();
        let probe = PolicyProbe::new("gen-policy", CAP_TERRAIN_INTERCEPT);
        service
            .register_terrain_provider(
                manifest("gen-policy", CAP_TERRAIN_INTERCEPT),
                Arc::clone(&probe) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        assert_eq!(
            service.edit_world(world, [8, 62, 8], Material::Air),
            Err(WorldError::ExtensionDenied)
        );
        probe.deny_initial.store(false, Ordering::Relaxed);
        let fresh = service.reset_world(world).unwrap();
        assert_ne!(fresh.generation, world.generation);
        service
            .edit_world(fresh, [8, 62, 8], Material::Air)
            .unwrap();
        assert_eq!(service.world_resources(fresh).unwrap().edits, 1);
        // The stale handle stays invalid regardless of providers.
        assert_eq!(
            service.edit_world(world, [8, 62, 8], Material::Air),
            Err(WorldError::StaleHandle)
        );
        service.destroy_world(fresh).unwrap();
    }

    #[test]
    fn providers_add_no_world_tasks_and_revocation_restores_defaults() {
        let service = crate::Service::new().unwrap();
        let probe = PolicyProbe::new("churn", CAP_TERRAIN_INTERCEPT);
        probe.deny_initial.store(false, Ordering::Relaxed);
        *probe.rewrite_to.lock().unwrap() = Some(Material::Stone);
        let id = service
            .register_terrain_provider(
                manifest("churn", CAP_TERRAIN_INTERCEPT),
                Arc::clone(&probe) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        for round in 0..25 {
            let world = service.create_world().unwrap();
            service
                .edit_world(world, [round % 16, 0, round], Material::Air)
                .unwrap();
            let resources = service.world_resources(world).unwrap();
            assert_eq!(resources.owned_tasks + resources.owned_timers, 0);
            service.destroy_world(world).unwrap();
        }
        service.unregister_terrain_provider(id).unwrap();
        let world = service.create_world().unwrap();
        service
            .edit_world(world, [8, 62, 8], Material::Air)
            .unwrap();
        assert_eq!(
            service
                .worlds
                .terrain_snapshot(world)
                .unwrap()
                .override_at([8, 62, 8]),
            Some(Material::Air)
        );
        let before = service.extension_diagnostics().counters.consulted;
        service
            .edit_world(world, [9, 62, 9], Material::Air)
            .unwrap();
        assert_eq!(service.extension_diagnostics().counters.consulted, before);
        service.destroy_world(world).unwrap();
    }
}

/// EXT-1 (ADR-012) B3: the client/command funnel (`submit_terrain`) enforces
/// provider decisions through the real lighting worker: deny returns
/// `ExtensionDenied` without leaving a `light_pending` gate, a rewrite
/// commits at the rewritten positions, and stale handles are rejected before
/// providers are consulted (validate precedes admission on both funnels).
#[cfg(test)]
mod funnel_tests {
    use super::*;
    use crate::extensions::{ExtensionManifest, TerrainContext, TerrainDecision, TerrainProvider};
    use crate::worlds::lighting::Reply;
    use smolmc_world::terrain::{ImportBounds, ImportedTerrain, TerrainChunk};
    use smolmc_world::{
        ChunkPos, Dimension, HEIGHT, MIN_Y, Material, SURFACE, TemplateId, TemplateSignature,
        WorldError, WorldManager, WorldProfile, lighting::relight_base,
    };
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tokio::sync::oneshot;

    struct FunnelProbe {
        manifest: ExtensionManifest,
        deny: AtomicBool,
        rewrite_to: Mutex<Option<([i32; 3], Material)>>,
    }
    impl TerrainProvider for FunnelProbe {
        fn manifest(&self) -> &ExtensionManifest {
            &self.manifest
        }
        fn on_terrain_submit(&self, _ctx: &TerrainContext<'_>) -> TerrainDecision<'_> {
            if self.deny.load(Ordering::Relaxed) {
                return TerrainDecision::Deny {
                    reason: "funnel denial",
                };
            }
            match *self.rewrite_to.lock().unwrap() {
                Some((pos, material)) => TerrainDecision::Rewrite {
                    edits: vec![(pos, material)],
                },
                None => TerrainDecision::Allow,
            }
        }
    }
    fn probe(name: &str) -> Arc<FunnelProbe> {
        Arc::new(FunnelProbe {
            manifest: ExtensionManifest {
                name: name.to_string(),
                version: "0.1.0".to_string(),
                capabilities: crate::extensions::CAP_TERRAIN_INTERCEPT,
            },
            deny: AtomicBool::new(false),
            rewrite_to: Mutex::new(None),
        })
    }

    /// A minimal imported-terrain world (all-air template) so the
    /// `submit_terrain` funnel is reachable without a real import.
    fn imported_worlds() -> (Arc<Worlds>, WorldHandle) {
        let pos = ChunkPos::ORIGIN;
        let chunk = TerrainChunk {
            pos,
            sections: (0..24).map(|_| None).collect(),
            light_sections: Default::default(),
            bytes: 0,
        };
        let mut base = ImportedTerrain {
            bounds: ImportBounds {
                min: [0, 48, 0],
                max: [16, 96, 16],
            },
            chunks: [(pos, Arc::new(chunk))].into(),
            bytes: 0,
            input_bytes: 0,
            clipped_blocks: 0,
            source_files: Vec::new(),
            removed_palette_entries: Default::default(),
        };
        relight_base(&mut base).unwrap();
        let mut manager = WorldManager::new();
        let signature = TemplateSignature {
            surface: SURFACE,
            material_below: Material::Air,
            dimension: Dimension {
                key: 0,
                min_y: MIN_Y,
                height: HEIGHT,
                spawn: [8, 64, 8],
            },
        };
        manager
            .declare_imported(TemplateId(1), signature, Arc::new(base))
            .unwrap();
        let seed = manager
            .create_profiled(TemplateId(1), [8, 64, 8], WorldProfile::builder())
            .unwrap();
        let worlds = Arc::new(Worlds::new(manager, seed));
        let handle = worlds.handle(seed).unwrap();
        (worlds, handle)
    }

    #[tokio::test]
    async fn client_deny_blocks_commit_and_leaves_no_pending_gate() {
        let (worlds, handle) = imported_worlds();
        let denier = probe("denier");
        denier.deny.store(true, Ordering::Relaxed);
        let id = worlds
            .register_terrain_provider(
                ExtensionManifest {
                    name: "denier".into(),
                    version: "0.1.0".into(),
                    capabilities: crate::extensions::CAP_TERRAIN_INTERCEPT,
                },
                Arc::clone(&denier) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        let (tx, mut rx) = oneshot::channel();
        assert_eq!(
            worlds.submit_terrain(
                handle,
                vec![([8, 64, 8], Material::Stone)],
                true,
                None,
                Reply::Control(tx)
            ),
            Err(WorldError::ExtensionDenied)
        );
        // No reply was produced and nothing is queued: the denial is
        // synchronous, before the job/gate.
        assert!(rx.try_recv().is_err());
        assert!(worlds.catalog.lock().unwrap().light_pending.is_empty());
        // Revoke, then two consecutive control submissions both commit:
        // proves the denied world carries no stuck per-world gate and the
        // worker funnel commits normally.
        worlds.unregister_terrain_provider(id).unwrap();
        for _ in 0..2 {
            let (tx, rx) = oneshot::channel();
            worlds
                .submit_terrain(
                    handle,
                    vec![([8, 64, 8], Material::Stone)],
                    false,
                    None,
                    Reply::Control(tx),
                )
                .unwrap();
            rx.await.unwrap().unwrap();
        }
        assert_eq!(
            worlds
                .terrain_snapshot(handle)
                .unwrap()
                .override_at([8, 64, 8]),
            Some(Material::Stone)
        );
        assert_eq!(worlds.extension_diagnostics().counters.denied, 1);
    }

    #[tokio::test]
    async fn client_rewrite_commits_through_the_worker_at_rewritten_positions() {
        let (worlds, handle) = imported_worlds();
        let rewriter = probe("rewriter");
        *rewriter.rewrite_to.lock().unwrap() = Some(([9, 64, 8], Material::Stone));
        worlds
            .register_terrain_provider(
                ExtensionManifest {
                    name: "rewriter".into(),
                    version: "0.1.0".into(),
                    capabilities: crate::extensions::CAP_TERRAIN_INTERCEPT,
                },
                Arc::clone(&rewriter) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        let (tx, rx) = oneshot::channel();
        worlds
            .submit_terrain(
                handle,
                vec![([8, 64, 8], Material::Stone)],
                true,
                None,
                Reply::Control(tx),
            )
            .unwrap();
        rx.await.unwrap().unwrap();
        let snapshot = worlds.terrain_snapshot(handle).unwrap();
        // The rewritten position committed; the requested one did not.
        assert_eq!(snapshot.override_at([8, 64, 8]), None);
        assert_eq!(snapshot.override_at([9, 64, 8]), Some(Material::Stone));
        assert_eq!(worlds.extension_diagnostics().counters.rewritten, 1);
    }

    #[tokio::test]
    async fn stale_handles_are_rejected_before_provider_admission() {
        let (worlds, handle) = imported_worlds();
        let denier = probe("denier");
        denier.deny.store(true, Ordering::Relaxed);
        worlds
            .register_terrain_provider(
                ExtensionManifest {
                    name: "denier".into(),
                    version: "0.1.0".into(),
                    capabilities: crate::extensions::CAP_TERRAIN_INTERCEPT,
                },
                Arc::clone(&denier) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        let fresh = worlds.reset(handle).unwrap();
        assert_ne!(fresh.generation, handle.generation);
        // Both funnels validate the handle before consulting providers.
        assert_eq!(
            worlds.edit_batch(handle, &[([8, 64, 8], Material::Stone)]),
            Err(WorldError::StaleHandle)
        );
        let (tx, _rx) = oneshot::channel();
        assert_eq!(
            worlds.submit_terrain(
                handle,
                vec![([8, 64, 8], Material::Stone)],
                true,
                None,
                Reply::Control(tx)
            ),
            Err(WorldError::StaleHandle)
        );
        assert_eq!(worlds.extension_diagnostics().counters.consulted, 0);
        worlds.destroy(fresh).unwrap();
    }
}

/// EXT-3 (ADR-012): the command authority boundary. Provider consults run
/// inside `invoke_command` AFTER every existing gate (input bound, name
/// extraction, lookup, player snapshot, audience re-check) and BEFORE the
/// kind-10 emit; Deny collapses to `PermissionDenied` exactly like the
/// audience gate (client unknown-command collapse + bridge status 3
/// preserved). Legacy name-only registrations keep the byte-identical path.
#[cfg(test)]
mod ext3_tests {
    use super::*;
    use crate::extensions::{
        CAP_COMMAND_PROVIDE, CommandAuditOutcome, CommandContext, CommandDecision, CommandProvider,
        ExtensionManifest, PlayerSnapshot as ExtPlayerSnapshot,
    };
    use smolmc_protocol_777::login::Profile;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// What a probe records about one consulted invocation.
    type ObservedCommand = (String, String, WorldHandle, Option<ExtPlayerSnapshot>);

    struct CmdProbe {
        manifest: ExtensionManifest,
        deny: AtomicBool,
        consulted: AtomicBool,
        observed: Mutex<Option<ObservedCommand>>,
    }
    impl CmdProbe {
        fn new(name: &str, capabilities: u32) -> Arc<Self> {
            Arc::new(Self {
                manifest: ExtensionManifest {
                    name: name.to_string(),
                    version: "0.1.0".to_string(),
                    capabilities,
                },
                deny: AtomicBool::new(false),
                consulted: AtomicBool::new(false),
                observed: Mutex::new(None),
            })
        }
    }
    impl CommandProvider for CmdProbe {
        fn manifest(&self) -> &ExtensionManifest {
            &self.manifest
        }
        fn on_command(&self, ctx: &CommandContext<'_>) -> CommandDecision<'_> {
            self.consulted.store(true, Ordering::Relaxed);
            *self.observed.lock().unwrap() = Some((
                ctx.name.to_string(),
                ctx.command.to_string(),
                ctx.world,
                ctx.player,
            ));
            if self.deny.load(Ordering::Relaxed) {
                CommandDecision::Deny {
                    reason: "probe denial",
                }
            } else {
                CommandDecision::Allow
            }
        }
    }
    fn manifest(name: &str, capabilities: u32) -> ExtensionManifest {
        ExtensionManifest {
            name: name.to_string(),
            version: "0.1.0".to_string(),
            capabilities,
        }
    }
    fn service_with_control() -> crate::Service {
        let service = crate::Service::new().unwrap();
        service.enable_control().unwrap();
        service
    }
    /// Deterministic filter: events for completed operations are already
    /// queued synchronously, so `try_recv` never needs to wait.
    fn next_event(rx: &mut broadcast::Receiver<Arc<ControlEvent>>, kind: u8) -> Arc<ControlEvent> {
        loop {
            let event = rx.try_recv().expect("expected a queued control event");
            if event.kind == kind {
                return event;
            }
        }
    }

    // Witness 1: Allow succeeds silently through the unchanged success
    // path; kind-10 carries the full command text and the registration
    // owner; a legacy no-provider registration is untouched by the seam.
    #[test]
    fn provider_allow_invokes_silently_emits_kind10_and_legacy_stays_unchanged() {
        let service = service_with_control();
        let world = service.default_world().unwrap();
        let mut events = service.control_events().unwrap();
        let probe = CmdProbe::new("gate", CAP_COMMAND_PROVIDE);
        service
            .register_command_provider(
                7,
                "gate",
                manifest("gate", CAP_COMMAND_PROVIDE),
                Arc::clone(&probe) as Arc<dyn CommandProvider>,
            )
            .unwrap();
        assert_eq!(
            service.worlds.command_names(world, [0; 16]),
            vec!["gate".to_string()]
        );
        assert_eq!(service.invoke_command("gate hello"), Ok(()));
        let event = next_event(&mut events, 10);
        assert_eq!(event.text, "gate hello");
        assert_eq!(event.owner, Some(7));
        assert!(event.player.is_none());
        // Player-less invoke: the engine placeholder world, no player.
        assert_eq!(
            *probe.observed.lock().unwrap(),
            Some((
                "gate".to_string(),
                "gate hello".to_string(),
                WorldHandle {
                    id: WorldId(0),
                    generation: 0
                },
                None
            ))
        );
        let diagnostics = service.command_diagnostics();
        assert_eq!(diagnostics.providers, 1);
        assert_eq!(diagnostics.counters.consulted, 1);
        assert_eq!(diagnostics.counters.allowed, 1);
        assert_eq!(diagnostics.audit[0].name, "gate");
        assert_eq!(diagnostics.audit[0].outcome, CommandAuditOutcome::Allowed);
        // Legacy name-only registration: identical behavior, no consult.
        service.register_command(8, "legacy").unwrap();
        assert_eq!(service.invoke_command("legacy x"), Ok(()));
        let event = next_event(&mut events, 10);
        assert_eq!(event.text, "legacy x");
        assert_eq!(event.owner, Some(8));
        let diagnostics = service.command_diagnostics();
        assert_eq!(diagnostics.providers, 1);
        assert_eq!(diagnostics.counters.consulted, 1);
        assert_eq!(diagnostics.counters.allowed, 1);
        assert_eq!(diagnostics.audit.len(), 1);
    }

    // Witness 2: Deny returns PermissionDenied — the same error the
    // audience gate returns — so the client collapses to unknown-command
    // and the bridge keeps status 3; nothing is emitted.
    #[test]
    fn provider_deny_returns_permission_denied_without_emitting() {
        let service = service_with_control();
        let mut events = service.control_events().unwrap();
        let probe = CmdProbe::new("ban", CAP_COMMAND_PROVIDE);
        probe.deny.store(true, Ordering::Relaxed);
        service
            .register_command_provider(
                7,
                "ban",
                manifest("ban", CAP_COMMAND_PROVIDE),
                Arc::clone(&probe) as Arc<dyn CommandProvider>,
            )
            .unwrap();
        assert_eq!(
            service.invoke_command("ban strike"),
            Err(ControlError::PermissionDenied)
        );
        assert!(probe.consulted.load(Ordering::Relaxed));
        // The denial precedes the emit: the queue stays empty.
        assert!(matches!(
            events.try_recv(),
            Err(broadcast::error::TryRecvError::Empty)
        ));
        let diagnostics = service.command_diagnostics();
        assert_eq!(diagnostics.counters.consulted, 1);
        assert_eq!(diagnostics.counters.denied, 1);
        assert_eq!(diagnostics.counters.allowed, 0);
        assert_eq!(diagnostics.audit[0].outcome, CommandAuditOutcome::Denied);
        assert_eq!(diagnostics.audit[0].detail, "probe denial");
        assert_eq!(diagnostics.audit[0].name, "ban");
    }

    // Witness 3: a capability-less provider is skipped at the boundary and
    // audited; the invocation fails closed toward the engine.
    #[test]
    fn capability_less_provider_is_skipped_and_invoke_succeeds() {
        let service = service_with_control();
        let mut events = service.control_events().unwrap();
        let probe = CmdProbe::new("open", 0);
        // A consulted capability-less provider would deny; it must not run.
        probe.deny.store(true, Ordering::Relaxed);
        service
            .register_command_provider(
                7,
                "open",
                manifest("open", 0),
                Arc::clone(&probe) as Arc<dyn CommandProvider>,
            )
            .unwrap();
        assert_eq!(service.invoke_command("open strike"), Ok(()));
        assert!(!probe.consulted.load(Ordering::Relaxed));
        let event = next_event(&mut events, 10);
        assert_eq!(event.text, "open strike");
        assert_eq!(event.owner, Some(7));
        let diagnostics = service.command_diagnostics();
        assert_eq!(diagnostics.counters.consulted, 1);
        assert_eq!(diagnostics.counters.capability_skipped, 1);
        assert_eq!(diagnostics.counters.allowed, 0);
        assert_eq!(
            diagnostics.audit[0].outcome,
            CommandAuditOutcome::CapabilitySkipped
        );
    }

    // Witness 4: first-registration-wins stays; every collision (legacy,
    // provider or arena) is audited and counted, and the ORIGINAL
    // registration keeps serving.
    #[test]
    fn duplicate_name_conflicts_are_audited_and_first_wins() {
        let service = service_with_control();
        let world = service.default_world().unwrap();
        let first = CmdProbe::new("dup", CAP_COMMAND_PROVIDE);
        service
            .register_command_provider(
                7,
                "dup",
                manifest("dup", CAP_COMMAND_PROVIDE),
                Arc::clone(&first) as Arc<dyn CommandProvider>,
            )
            .unwrap();
        assert_eq!(
            service.register_command(8, "dup"),
            Err(ControlError::Conflict)
        );
        let second = CmdProbe::new("dup", CAP_COMMAND_PROVIDE);
        second.deny.store(true, Ordering::Relaxed);
        assert_eq!(
            service.register_command_provider(
                9,
                "dup",
                manifest("dup", CAP_COMMAND_PROVIDE),
                Arc::clone(&second) as Arc<dyn CommandProvider>,
            ),
            Err(ControlError::Conflict)
        );
        assert_eq!(
            service.register_arena_command(10, "dup", world, [0; 16]),
            Err(ControlError::Conflict)
        );
        // First registration still serves: the second (denying) provider
        // never ran. The successful invoke adds its Allowed audit entry.
        assert_eq!(service.invoke_command("dup x"), Ok(()));
        assert!(first.consulted.load(Ordering::Relaxed));
        assert!(!second.consulted.load(Ordering::Relaxed));
        let diagnostics = service.command_diagnostics();
        assert_eq!(diagnostics.counters.conflicts, 3);
        assert_eq!(diagnostics.counters.allowed, 1);
        let conflicts: Vec<_> = diagnostics
            .audit
            .iter()
            .filter(|e| e.outcome == CommandAuditOutcome::Conflict)
            .collect();
        assert_eq!(conflicts.len(), 3);
        assert!(conflicts.iter().all(|e| e.name == "dup"));
        assert_eq!(
            diagnostics.audit.last().unwrap().outcome,
            CommandAuditOutcome::Allowed
        );
        assert_eq!(diagnostics.providers, 1);
    }

    // Witness 5: exact thresholds — name charset 32/33 bytes, the 64-name
    // registration budget, and the 256/257-byte invoke input gate.
    #[test]
    fn registration_and_invoke_boundaries_are_exact() {
        let service = service_with_control();
        let probe = CmdProbe::new("g", CAP_COMMAND_PROVIDE);
        let provider = Arc::clone(&probe) as Arc<dyn CommandProvider>;
        // A 32-byte name is exactly at the bound: valid, and a second
        // registration of it collides under the same first-wins gate.
        service
            .register_command_provider(
                7,
                &"a".repeat(32),
                manifest("g", CAP_COMMAND_PROVIDE),
                Arc::clone(&provider),
            )
            .unwrap();
        assert_eq!(
            service.register_command_provider(
                7,
                &"a".repeat(32),
                manifest("g", CAP_COMMAND_PROVIDE),
                Arc::clone(&provider),
            ),
            Err(ControlError::Conflict)
        );
        // 33 bytes is rejected; charset rejections are unchanged.
        assert_eq!(
            service.register_command_provider(
                7,
                &"a".repeat(33),
                manifest("g", CAP_COMMAND_PROVIDE),
                Arc::clone(&provider),
            ),
            Err(ControlError::InvalidRequest)
        );
        assert_eq!(
            service.register_command_provider(
                7,
                "",
                manifest("g", CAP_COMMAND_PROVIDE),
                Arc::clone(&provider),
            ),
            Err(ControlError::InvalidRequest)
        );
        assert_eq!(
            service.register_command_provider(
                7,
                "UPPER",
                manifest("g", CAP_COMMAND_PROVIDE),
                Arc::clone(&provider),
            ),
            Err(ControlError::InvalidRequest)
        );
        // Manifest bounds share the EXT-1 validation.
        assert_eq!(
            service.register_command_provider(
                7,
                "mv",
                manifest("", CAP_COMMAND_PROVIDE),
                Arc::clone(&provider),
            ),
            Err(ControlError::InvalidRequest)
        );
        assert_eq!(
            service.register_command_provider(
                7,
                "mv",
                manifest("n", CAP_COMMAND_PROVIDE),
                Arc::clone(&provider),
            ),
            Ok(())
        );
        // Invoke input gate: 256 bytes passes, 257 is rejected before any
        // lookup, and control characters stay rejected.
        service
            .register_command_provider(
                7,
                "g",
                manifest("g", CAP_COMMAND_PROVIDE),
                Arc::clone(&provider),
            )
            .unwrap();
        let at_bound = format!("g{}", " ".repeat(255));
        assert_eq!(at_bound.len(), 256);
        assert_eq!(service.invoke_command(&at_bound), Ok(()));
        let over_bound = format!("g{}", " ".repeat(256));
        assert_eq!(over_bound.len(), 257);
        assert_eq!(
            service.invoke_command(&over_bound),
            Err(ControlError::InvalidRequest)
        );
        assert_eq!(
            service.invoke_command("g\nx"),
            Err(ControlError::InvalidRequest)
        );
        // Registration budget: the 64-name cap counts provider
        // registrations too; the 65th is rejected.
        let service = service_with_control();
        let probe = CmdProbe::new("b", CAP_COMMAND_PROVIDE);
        let provider = Arc::clone(&probe) as Arc<dyn CommandProvider>;
        for index in 0..64 {
            assert_eq!(
                service.register_command_provider(
                    7,
                    &format!("b{index}"),
                    manifest("b", CAP_COMMAND_PROVIDE),
                    Arc::clone(&provider),
                ),
                Ok(()),
                "budget slot {index}"
            );
        }
        assert_eq!(
            service.register_command_provider(
                7,
                "b64",
                manifest("b", CAP_COMMAND_PROVIDE),
                Arc::clone(&provider),
            ),
            Err(ControlError::Backpressure)
        );
        assert_eq!(service.command_diagnostics().providers, 64);
    }

    // Witness 6: the audience re-check still runs BEFORE any provider
    // consult (entity=None on an arena command is denied without
    // touching providers), and a matching player re-matches after a
    // world switch. Provider context carries the frozen player shape.
    #[test]
    fn arena_audience_gate_precedes_provider_and_rematches_after_switch() {
        let service = service_with_control();
        let a = service.default_world().unwrap();
        let b = service.create_world().unwrap();
        let mut events = service.control_events().unwrap();
        service.register_arena_command(7, "ac", a, [9; 16]).unwrap();
        let probe = CmdProbe::new("pc", CAP_COMMAND_PROVIDE);
        service
            .register_command_provider(
                8,
                "pc",
                manifest("pc", CAP_COMMAND_PROVIDE),
                Arc::clone(&probe) as Arc<dyn CommandProvider>,
            )
            .unwrap();
        // Player-less arena invoke: denied by the audience gate, no
        // provider involved. The player-less provider invoke proceeds
        // with the placeholder world and no player.
        assert_eq!(
            service.invoke_command("ac x"),
            Err(ControlError::PermissionDenied)
        );
        assert_eq!(service.invoke_command("pc y"), Ok(()));
        assert_eq!(
            *probe.observed.lock().unwrap(),
            Some((
                "pc".to_string(),
                "pc y".to_string(),
                WorldHandle {
                    id: WorldId(0),
                    generation: 0
                },
                None
            ))
        );
        let profile = Arc::new(Profile {
            uuid: [9; 16],
            name: "Fixture".into(),
            properties: Vec::new(),
        });
        let mut member = service.worlds.attach_profile(1, a, Some(profile)).unwrap();
        // The player path goes through `Worlds::invoke_command` with the
        // entity: the Service facade is player-less by design.
        assert_eq!(service.worlds.invoke_command(Some(1), "ac x"), Ok(()));
        assert_eq!(service.worlds.invoke_command(Some(1), "pc y"), Ok(()));
        assert_eq!(
            *probe.observed.lock().unwrap(),
            Some((
                "pc".to_string(),
                "pc y".to_string(),
                a,
                Some(ExtPlayerSnapshot {
                    world: a.id,
                    uuid: [9; 16],
                })
            ))
        );
        next_event(&mut events, 10);
        next_event(&mut events, 10);
        // Switch away: the audience no longer matches -> PermissionDenied.
        member.move_to(b).unwrap();
        assert_eq!(
            service.worlds.invoke_command(Some(1), "ac x"),
            Err(ControlError::PermissionDenied)
        );
        // Switch back: re-match restores the success path.
        member.move_to(a).unwrap();
        assert_eq!(service.worlds.invoke_command(Some(1), "ac x"), Ok(()));
    }

    // Witness 7: owner-scoped unregistration removes provider
    // registrations; the name then behaves exactly like an unregistered
    // (or freshly legacy-registered) command.
    #[test]
    fn unregister_stops_provider_consultation_and_is_owner_scoped() {
        let service = service_with_control();
        let deny = CmdProbe::new("temp", CAP_COMMAND_PROVIDE);
        deny.deny.store(true, Ordering::Relaxed);
        service
            .register_command_provider(
                7,
                "temp",
                manifest("temp", CAP_COMMAND_PROVIDE),
                Arc::clone(&deny) as Arc<dyn CommandProvider>,
            )
            .unwrap();
        assert_eq!(
            service.invoke_command("temp x"),
            Err(ControlError::PermissionDenied)
        );
        service.unregister_commands(7, Some("temp"));
        assert_eq!(
            service.invoke_command("temp x"),
            Err(ControlError::InvalidRequest)
        );
        assert_eq!(service.command_diagnostics().providers, 0);
        // The freed name serves a legacy registration unchanged (owner 9:
        // the owner-scoped sweep below must not remove it).
        service.register_command(9, "temp").unwrap();
        assert_eq!(service.invoke_command("temp x"), Ok(()));
        // Owner scoping: another owner's provider registration survives.
        let keep = CmdProbe::new("keep", CAP_COMMAND_PROVIDE);
        service
            .register_command_provider(
                8,
                "keep",
                manifest("keep", CAP_COMMAND_PROVIDE),
                Arc::clone(&keep) as Arc<dyn CommandProvider>,
            )
            .unwrap();
        service.unregister_commands(7, None);
        assert_eq!(
            service
                .worlds
                .command_names(service.default_world().unwrap(), [0; 16]),
            vec!["keep".to_string(), "temp".to_string()]
        );
        assert_eq!(service.invoke_command("keep x"), Ok(()));
        assert!(keep.consulted.load(Ordering::Relaxed));
    }

    // Witness 8: providers add no tasks or timers; the resource
    // accounting stays zero with a provider registered and invoked.
    #[test]
    fn providers_add_no_world_tasks_or_timers() {
        let service = service_with_control();
        let probe = CmdProbe::new("churn", CAP_COMMAND_PROVIDE);
        service
            .register_command_provider(
                7,
                "churn",
                manifest("churn", CAP_COMMAND_PROVIDE),
                Arc::clone(&probe) as Arc<dyn CommandProvider>,
            )
            .unwrap();
        for round in 0..8 {
            let world = service.create_world().unwrap();
            service
                .edit_world(world, [round % 16, 0, round], smolmc_world::Material::Air)
                .unwrap();
            // F1 closure: the provider must ACTUALLY run each round, so the
            // zero-task/zero-timer accounting is tested against a live
            // on_command execution, not an absent trigger.
            assert_eq!(service.invoke_command(&format!("churn {round}")), Ok(()));
            let resources = service.world_resources(world).unwrap();
            assert_eq!(resources.owned_tasks + resources.owned_timers, 0);
            service.destroy_world(world).unwrap();
        }
        // Positive trigger evidence: every round consulted and allowed the
        // provider, and the resource accounting still stayed zero.
        let counters = service.command_diagnostics().counters;
        assert_eq!(counters.consulted, 8);
        assert_eq!(counters.allowed, 8);
    }

    // Witness 9: the disabled path. No providers registered -> the legacy
    // behavior is byte-identical and the diagnostics stay empty; without
    // control enabled, provider registration is rejected like legacy.
    #[test]
    fn disabled_path_is_untouched_and_diagnostics_start_empty() {
        let service = crate::Service::new().unwrap();
        // Control not enabled: both registration paths are Disabled.
        assert_eq!(
            service.register_command_provider(
                7,
                "x",
                manifest("x", CAP_COMMAND_PROVIDE),
                CmdProbe::new("x", CAP_COMMAND_PROVIDE) as Arc<dyn CommandProvider>,
            ),
            Err(ControlError::Disabled)
        );
        assert_eq!(
            service.register_command(7, "x"),
            Err(ControlError::Disabled)
        );
        service.enable_control().unwrap();
        let mut events = service.control_events().unwrap();
        service.register_command(1, "leg").unwrap();
        assert_eq!(service.invoke_command("leg x"), Ok(()));
        let event = next_event(&mut events, 10);
        assert_eq!(event.text, "leg x");
        assert_eq!(event.owner, Some(1));
        let diagnostics = service.command_diagnostics();
        assert_eq!(diagnostics.providers, 0);
        assert_eq!(diagnostics.counters, Default::default());
        assert!(diagnostics.audit.is_empty());
    }
}

/// EXT-4 (ADR-012) governance foundations: grant/revoke lifecycle audit
/// rings (D2), command-provider id attribution (D1), the terrain provider
/// budget (D3), world-lifecycle immunity of the global registries (D8),
/// legacy name-only invariance, and the disabled identity. Every negative
/// assertion carries positive trigger evidence in the same scenario, and
/// boundary witnesses sit at the exact value in both directions.
#[cfg(test)]
mod ext4_tests {
    use super::*;
    use crate::extensions::{
        CAP_COMMAND_PROVIDE, CAP_TERRAIN_INTERCEPT, CommandAuditOutcome, CommandContext,
        CommandCounters, CommandDecision, CommandProvider, ExtensionCounters, ExtensionError,
        ExtensionId, ExtensionManifest, LIFECYCLE_CAPACITY, LifecycleAction, LifecycleEvent,
        MAX_TERRAIN_PROVIDERS, TerrainContext, TerrainDecision, TerrainProvider,
    };
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Terrain probe: records whether it was consulted; denies on demand.
    struct TerraProbe {
        manifest: ExtensionManifest,
        deny: AtomicBool,
    }
    impl TerraProbe {
        fn new(name: &str, capabilities: u32) -> Arc<Self> {
            Arc::new(Self {
                manifest: ExtensionManifest {
                    name: name.to_string(),
                    version: "0.1.0".to_string(),
                    capabilities,
                },
                deny: AtomicBool::new(false),
            })
        }
    }
    impl TerrainProvider for TerraProbe {
        fn manifest(&self) -> &ExtensionManifest {
            &self.manifest
        }
        fn on_terrain_submit(&self, _ctx: &TerrainContext<'_>) -> TerrainDecision<'_> {
            if self.deny.load(Ordering::Relaxed) {
                TerrainDecision::Deny {
                    reason: "ext4 deny",
                }
            } else {
                TerrainDecision::Allow
            }
        }
    }

    /// Command probe: records consultation; denies on demand.
    struct CmdProbe {
        manifest: ExtensionManifest,
        deny: AtomicBool,
        consulted: AtomicBool,
    }
    impl CmdProbe {
        fn new(name: &str, capabilities: u32) -> Arc<Self> {
            Arc::new(Self {
                manifest: ExtensionManifest {
                    name: name.to_string(),
                    version: "0.1.0".to_string(),
                    capabilities,
                },
                deny: AtomicBool::new(false),
                consulted: AtomicBool::new(false),
            })
        }
    }
    impl CommandProvider for CmdProbe {
        fn manifest(&self) -> &ExtensionManifest {
            &self.manifest
        }
        fn on_command(&self, _ctx: &CommandContext<'_>) -> CommandDecision<'_> {
            self.consulted.store(true, Ordering::Relaxed);
            if self.deny.load(Ordering::Relaxed) {
                CommandDecision::Deny {
                    reason: "ext4 deny",
                }
            } else {
                CommandDecision::Allow
            }
        }
    }

    fn manifest(name: &str, capabilities: u32) -> ExtensionManifest {
        ExtensionManifest {
            name: name.to_string(),
            version: "0.1.0".to_string(),
            capabilities,
        }
    }
    fn service_with_control() -> crate::Service {
        let service = crate::Service::new().unwrap();
        service.enable_control().unwrap();
        service
    }
    fn event(rx: &mut broadcast::Receiver<Arc<ControlEvent>>, kind: u8) -> Arc<ControlEvent> {
        loop {
            let event = rx.try_recv().expect("expected a queued control event");
            if event.kind == kind {
                return event;
            }
        }
    }
    fn lifecycle(seq: u64, action: LifecycleAction, id: u64, name: &str) -> LifecycleEvent {
        LifecycleEvent {
            seq,
            action,
            id,
            name: name.to_string(),
        }
    }

    // W1 — terrain lifecycle: register emits Registered(id, name),
    // unregister emits Revoked(id, name), sequence is monotonic per
    // registry. Positive trigger: the returned ExtensionId and the Ok()
    // revocation. Negative: an unknown-id revocation errors and emits
    // nothing (the valid revocation above already emitted, so the ring is
    // live and the absence is meaningful).
    #[test]
    fn ext4_w1_terrain_lifecycle_registered_and_revoked() {
        let service = crate::Service::new().unwrap();
        let probe = TerraProbe::new("terra", CAP_TERRAIN_INTERCEPT);
        let id = service
            .register_terrain_provider(
                manifest("terra", CAP_TERRAIN_INTERCEPT),
                Arc::clone(&probe) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        assert_eq!(id, ExtensionId(1));
        let ring = service.extension_diagnostics().lifecycle;
        assert_eq!(
            ring,
            vec![lifecycle(1, LifecycleAction::Registered, 1, "terra")],
            "register must emit Registered(seq=1, id=1, name)"
        );
        // Second registration: monotonic seq and a distinct id.
        let probe2 = TerraProbe::new("terra2", CAP_TERRAIN_INTERCEPT);
        let id2 = service
            .register_terrain_provider(
                manifest("terra2", CAP_TERRAIN_INTERCEPT),
                Arc::clone(&probe2) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        service.unregister_terrain_provider(id).unwrap();
        let ring = service.extension_diagnostics().lifecycle;
        assert_eq!(
            ring,
            vec![
                lifecycle(1, LifecycleAction::Registered, 1, "terra"),
                lifecycle(2, LifecycleAction::Registered, 2, "terra2"),
                lifecycle(3, LifecycleAction::Revoked, 1, "terra"),
            ],
            "unregister must emit Revoked(seq=3, id=1, name); seq monotonic"
        );
        // Negative with positive trigger: unknown id errors, no new event.
        assert_eq!(
            service.unregister_terrain_provider(ExtensionId(u64::MAX)),
            Err(ExtensionError::UnknownExtension)
        );
        assert_eq!(service.extension_diagnostics().lifecycle.len(), 3);
        service.unregister_terrain_provider(id2).unwrap();
    }

    // W2 — command lifecycle: provider registration emits Registered; an
    // owner-scoped sweep emits exactly one Revoked per removed provider
    // registration; the sweep is owner-filtered (a different owner's
    // provider registration is untouched — discriminates an owner-less
    // sweep). Positive trigger: the surviving provider still consults.
    #[test]
    fn ext4_w2_command_lifecycle_registered_and_owner_scoped_revoked() {
        let service = service_with_control();
        let owner7 = CmdProbe::new("c7", CAP_COMMAND_PROVIDE);
        let owner8 = CmdProbe::new("c8", CAP_COMMAND_PROVIDE);
        service
            .register_command_provider(
                7,
                "c7",
                manifest("c7", CAP_COMMAND_PROVIDE),
                Arc::clone(&owner7) as Arc<dyn CommandProvider>,
            )
            .unwrap();
        service
            .register_command_provider(
                8,
                "c8",
                manifest("c8", CAP_COMMAND_PROVIDE),
                Arc::clone(&owner8) as Arc<dyn CommandProvider>,
            )
            .unwrap();
        let ring = service.command_diagnostics().lifecycle;
        assert_eq!(
            ring,
            vec![
                lifecycle(1, LifecycleAction::Registered, 1, "c7"),
                lifecycle(2, LifecycleAction::Registered, 2, "c8"),
            ],
            "provider registration must emit Registered with the minted id"
        );
        // Sweep owner 7 only: exactly one Revoked (c7); owner 8 survives.
        service.unregister_commands(7, None);
        let ring = service.command_diagnostics().lifecycle;
        assert_eq!(
            ring,
            vec![
                lifecycle(1, LifecycleAction::Registered, 1, "c7"),
                lifecycle(2, LifecycleAction::Registered, 2, "c8"),
                lifecycle(3, LifecycleAction::Revoked, 1, "c7"),
            ],
            "owner-7 sweep must emit exactly one Revoked for c7"
        );
        // Positive trigger: the untouched owner-8 provider still consults.
        let mut events = service.control_events().unwrap();
        assert_eq!(service.invoke_command("c8 x"), Ok(()));
        event(&mut events, 10);
        assert!(owner8.consulted.load(Ordering::Relaxed));
        assert_eq!(service.command_diagnostics().providers, 1);
        // Sweeping the survivor emits its Revoked.
        service.unregister_commands(8, None);
        let ring = service.command_diagnostics().lifecycle;
        assert_eq!(
            ring.last().unwrap(),
            &lifecycle(4, LifecycleAction::Revoked, 2, "c8")
        );
    }

    // W3 — command audit attribution (closes validator F4): allow/deny/
    // capability-skip audit entries carry the minted provider id, and two
    // providers get distinct ids. Positive trigger: each outcome is really
    // produced by its own provider (allow/deny/skip all observed).
    #[test]
    fn ext4_w3_command_audit_carries_minted_provider_ids() {
        let service = service_with_control();
        let mut events = service.control_events().unwrap();
        let allow = CmdProbe::new("allow", CAP_COMMAND_PROVIDE);
        let deny = CmdProbe::new("deny", CAP_COMMAND_PROVIDE);
        deny.deny.store(true, Ordering::Relaxed);
        let skip = CmdProbe::new("skip", 0);
        skip.deny.store(true, Ordering::Relaxed);
        service
            .register_command_provider(
                7,
                "allow",
                manifest("allow", CAP_COMMAND_PROVIDE),
                Arc::clone(&allow) as Arc<dyn CommandProvider>,
            )
            .unwrap();
        service
            .register_command_provider(
                8,
                "deny",
                manifest("deny", CAP_COMMAND_PROVIDE),
                Arc::clone(&deny) as Arc<dyn CommandProvider>,
            )
            .unwrap();
        service
            .register_command_provider(
                9,
                "skip",
                manifest("skip", 0),
                Arc::clone(&skip) as Arc<dyn CommandProvider>,
            )
            .unwrap();
        // ids are minted in registration order: allow=1, deny=2, skip=3.
        assert_eq!(service.invoke_command("allow x"), Ok(()));
        event(&mut events, 10);
        assert_eq!(
            service.invoke_command("deny x"),
            Err(ControlError::PermissionDenied)
        );
        assert_eq!(service.invoke_command("skip x"), Ok(()));
        event(&mut events, 10);
        assert!(allow.consulted.load(Ordering::Relaxed));
        assert!(deny.consulted.load(Ordering::Relaxed));
        assert!(!skip.consulted.load(Ordering::Relaxed));
        let audit = service.command_diagnostics().audit;
        let by_name: std::collections::HashMap<&str, (u32, CommandAuditOutcome)> = audit
            .iter()
            .map(|e| (e.name.as_str(), (e.provider, e.outcome)))
            .collect();
        assert_eq!(by_name["allow"], (1, CommandAuditOutcome::Allowed));
        assert_eq!(by_name["deny"], (2, CommandAuditOutcome::Denied));
        assert_eq!(by_name["skip"], (3, CommandAuditOutcome::CapabilitySkipped));
        // Distinct ids across providers (F4: attribution is per-provider).
        let ids: Vec<u32> = audit.iter().map(|e| e.provider).collect();
        assert_eq!(ids, vec![1, 2, 3]);
    }

    // W4 — terrain provider budget (D3): the 16th registration is the exact
    // boundary (Ok), the 17th is rejected with ProviderBudget BEFORE insert
    // (the first 16 still admit and consult). Positive trigger: a registered
    // provider actually denies an edit through the funnel.
    #[test]
    fn ext4_w4_terrain_provider_budget_exact_boundary() {
        let service = crate::Service::new().unwrap();
        let world = service.default_world().unwrap();
        let deny = TerraProbe::new("denier", CAP_TERRAIN_INTERCEPT);
        deny.deny.store(true, Ordering::Relaxed);
        for index in 0..MAX_TERRAIN_PROVIDERS {
            let probe = TerraProbe::new(&format!("p{index}"), CAP_TERRAIN_INTERCEPT);
            let shared = if index == 0 {
                Arc::clone(&deny) as Arc<dyn TerrainProvider>
            } else {
                Arc::clone(&probe) as Arc<dyn TerrainProvider>
            };
            assert_eq!(
                service.register_terrain_provider(
                    manifest(&format!("p{index}"), CAP_TERRAIN_INTERCEPT),
                    shared,
                ),
                Ok(ExtensionId((index + 1) as u64)),
                "registration {index} must be within the budget"
            );
        }
        assert_eq!(
            service.extension_diagnostics().providers,
            MAX_TERRAIN_PROVIDERS
        );
        // Positive trigger: the registered denier cancels the edit.
        assert_eq!(
            service.edit_world(world, [8, 62, 8], Material::Air),
            Err(WorldError::ExtensionDenied)
        );
        // The 17th is the exact over-bound: rejected, nothing inserted.
        let extra = TerraProbe::new("p16", CAP_TERRAIN_INTERCEPT);
        assert_eq!(
            service.register_terrain_provider(
                manifest("p16", CAP_TERRAIN_INTERCEPT),
                Arc::clone(&extra) as Arc<dyn TerrainProvider>,
            ),
            Err(ExtensionError::ProviderBudget),
            "the 17th registration must be rejected with ProviderBudget"
        );
        assert_eq!(
            service.extension_diagnostics().providers,
            MAX_TERRAIN_PROVIDERS
        );
        // The rejected registration emitted no lifecycle event.
        assert_eq!(
            service.extension_diagnostics().lifecycle.len(),
            MAX_TERRAIN_PROVIDERS
        );
    }

    // W5 — disabled identity: zero registrations leave the lifecycle rings
    // empty and every diagnostics field at its pre-EXT-4 default. Positive
    // trigger: a legacy registration + invoke still works (the service is
    // live), so the empty rings are a real disabled state, not a dead path.
    #[test]
    fn ext4_w5_zero_registrations_keep_disabled_identity() {
        let service = service_with_control();
        let mut events = service.control_events().unwrap();
        service.register_command(1, "leg").unwrap();
        assert_eq!(service.invoke_command("leg x"), Ok(()));
        event(&mut events, 10);
        let extension = service.extension_diagnostics();
        assert_eq!(extension.providers, 0);
        assert_eq!(extension.counters, ExtensionCounters::default());
        assert!(extension.audit.is_empty());
        assert!(extension.lifecycle.is_empty());
        let command = service.command_diagnostics();
        assert_eq!(command.providers, 0);
        assert_eq!(command.counters, CommandCounters::default());
        assert!(command.audit.is_empty());
        assert!(command.lifecycle.is_empty());
    }

    // W6 — world-lifecycle immunity (D8): providers and lifecycle rings are
    // GLOBAL. Reset/destroy/create churn must not touch the provider
    // registries or emit lifecycle events. Positive trigger: a provider
    // registered before the churn still consults and denies after it.
    #[test]
    fn ext4_w6_world_churn_leaves_registries_and_rings_untouched() {
        let service = crate::Service::new().unwrap();
        let world = service.default_world().unwrap();
        let probe = TerraProbe::new("global", CAP_TERRAIN_INTERCEPT);
        probe.deny.store(true, Ordering::Relaxed);
        let id = service
            .register_terrain_provider(
                manifest("global", CAP_TERRAIN_INTERCEPT),
                Arc::clone(&probe) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        let before = service.extension_diagnostics();
        assert_eq!(before.lifecycle.len(), 1);
        // Churn: create, reset, destroy must not touch the global registry.
        let spawned = service.create_world().unwrap();
        service.destroy_world(spawned).unwrap();
        let fresh = service.reset_world(world).unwrap();
        assert_ne!(fresh.generation, world.generation);
        let after = service.extension_diagnostics();
        assert_eq!(after.providers, before.providers);
        assert_eq!(
            after.lifecycle, before.lifecycle,
            "world churn must not emit or drop lifecycle events (D8)"
        );
        // Positive trigger: the provider registered before the churn still
        // denies an edit on the fresh generation.
        assert_eq!(
            service.edit_world(fresh, [8, 62, 8], Material::Air),
            Err(WorldError::ExtensionDenied)
        );
        service.unregister_terrain_provider(id).unwrap();
    }

    // W7 — legacy invariance: name-only registration/invoke is NOT an
    // extension — no lifecycle events, no audit entries, identical error
    // values. Positive trigger: the legacy invoke really succeeds and a
    // duplicate really conflicts (same error as before EXT-4; the EXT-3
    // conflict audit stays, the lifecycle ring stays empty).
    #[test]
    fn ext4_w7_legacy_name_only_is_not_an_extension() {
        let service = service_with_control();
        let mut events = service.control_events().unwrap();
        service.register_command(1, "leg").unwrap();
        assert_eq!(service.invoke_command("leg x"), Ok(()));
        event(&mut events, 10);
        let command = service.command_diagnostics();
        assert_eq!(command.providers, 0);
        assert!(
            command.lifecycle.is_empty(),
            "legacy must emit no lifecycle"
        );
        assert!(command.audit.is_empty(), "legacy must emit no audit entry");
        assert_eq!(command.counters, CommandCounters::default());
        // Duplicate legacy registration: identical Conflict error; the
        // EXT-3 conflict audit stays (one entry) and the lifecycle ring
        // still stays empty.
        assert_eq!(
            service.register_command(2, "leg"),
            Err(ControlError::Conflict)
        );
        let command = service.command_diagnostics();
        assert_eq!(command.audit.len(), 1);
        assert_eq!(command.audit[0].outcome, CommandAuditOutcome::Conflict);
        // F-1 closure: the conflict sentinel is 0 — mints start at 1 and
        // conflicts are pre-admission, so 0 unambiguously means "no
        // provider" (pinned; mutation M6 kills a sentinel change).
        assert_eq!(command.audit[0].provider, 0);
        assert!(command.lifecycle.is_empty());
        // Owner-sweep of a legacy registration emits no lifecycle either.
        service.unregister_commands(1, None);
        assert!(service.command_diagnostics().lifecycle.is_empty());
        // Terrain side: no terrain registration => empty terrain ring.
        assert!(service.extension_diagnostics().lifecycle.is_empty());
    }

    // W8 — lifecycle ring bounded (D2): 160 pushes into a 128-capacity ring
    // keep the newest 128; first.seq == 33 (160 - 128 + 1), mirroring the
    // audit-ring arithmetic. Boundary in both directions: at exactly 128
    // pushes nothing is dropped; the 129th drops seq 1. Positive trigger:
    // each push is a real register/unregister that also moves `providers`.
    #[test]
    fn ext4_w8_lifecycle_ring_is_bounded_and_keeps_newest() {
        let service = crate::Service::new().unwrap();
        // 64 register+unregister pairs = 128 pushes: exactly at capacity,
        // nothing dropped yet.
        for index in 0..(LIFECYCLE_CAPACITY / 2) {
            let probe = TerraProbe::new(&format!("b{index}"), CAP_TERRAIN_INTERCEPT);
            let id = service
                .register_terrain_provider(
                    manifest(&format!("b{index}"), CAP_TERRAIN_INTERCEPT),
                    Arc::clone(&probe) as Arc<dyn TerrainProvider>,
                )
                .unwrap();
            service.unregister_terrain_provider(id).unwrap();
        }
        let ring = service.extension_diagnostics().lifecycle;
        assert_eq!(ring.len(), LIFECYCLE_CAPACITY);
        assert_eq!(ring.first().unwrap().seq, 1, "at capacity nothing drops");
        assert_eq!(ring.last().unwrap().seq, 128);
        // 16 more pairs = 32 more pushes (160 total): the ring keeps the
        // newest 128, so first.seq == 160 - 128 + 1 == 33.
        for index in 0..16 {
            let probe = TerraProbe::new(&format!("c{index}"), CAP_TERRAIN_INTERCEPT);
            let id = service
                .register_terrain_provider(
                    manifest(&format!("c{index}"), CAP_TERRAIN_INTERCEPT),
                    Arc::clone(&probe) as Arc<dyn TerrainProvider>,
                )
                .unwrap();
            service.unregister_terrain_provider(id).unwrap();
        }
        let ring = service.extension_diagnostics().lifecycle;
        assert_eq!(ring.len(), LIFECYCLE_CAPACITY);
        assert_eq!(
            ring.first().unwrap().seq,
            33,
            "160 pushes must keep newest 128: first.seq == 33"
        );
        assert_eq!(ring.last().unwrap().seq, 160);
    }
}

/// EXT-6a facade witnesses: the Service-level fork registration seam
/// (P2 T1 in-process trusted), the EXT-4 D2 lifecycle ring, first-wins
/// conflict auditing at the facade boundary, and the zero-resource
/// accounting (P8 / W7) with providers registered. The consult-side
/// promotion and the byte-identity witnesses live in
/// `replication/entities.rs::ext6a_site_tests` and
/// `extensions.rs::fork_tests`.
#[cfg(test)]
mod ext6a_tests {
    use super::*;
    use crate::extensions::{
        CAP_FORK_F13, ExtensionError, ExtensionManifest, ForkAuditOutcome, ForkContext,
        ForkDecision, ForkDiagnostics, ForkProvider, LifecycleAction, LifecycleEvent,
    };
    use std::sync::atomic::{AtomicU64, Ordering};

    struct ForkProbe {
        manifest: ExtensionManifest,
        calls: AtomicU64,
    }
    impl ForkProbe {
        fn new(name: &str, capabilities: u32) -> Arc<Self> {
            Arc::new(Self {
                manifest: ExtensionManifest {
                    name: name.to_string(),
                    version: "0.1.0".to_string(),
                    capabilities,
                },
                calls: AtomicU64::new(0),
            })
        }
    }
    impl ForkProvider for ForkProbe {
        fn manifest(&self) -> &ExtensionManifest {
            &self.manifest
        }
        fn fork(&self, _ctx: &ForkContext<'_>) -> ForkDecision<'_> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            ForkDecision::Decline {
                reason: "facade probe",
            }
        }
    }
    fn manifest(name: &str, capabilities: u32) -> ExtensionManifest {
        ExtensionManifest {
            name: name.to_string(),
            version: "1".to_string(),
            capabilities,
        }
    }
    fn lifecycle(seq: u64, action: LifecycleAction, id: u64, name: &str) -> LifecycleEvent {
        LifecycleEvent {
            seq,
            action,
            id,
            name: name.to_string(),
        }
    }
    fn service() -> crate::Service {
        crate::Service::new().unwrap()
    }

    /// W5 (facade half): two F13 registrations — the second is admitted
    /// but shadowed (conflict audited + counted once), the lifecycle ring
    /// carries Registered/Revoked with the minted ids, and an unknown-id
    /// unregister errors with no new event (negative with positive
    /// trigger: the valid unregister emits its Revoked).
    #[test]
    fn ext6a_w5_facade_first_wins_conflict_and_lifecycle() {
        let service = service();
        let first = ForkProbe::new("fA", CAP_FORK_F13);
        let second = ForkProbe::new("fB", CAP_FORK_F13);
        let id1 = service
            .register_fork_provider(
                manifest("fA", CAP_FORK_F13),
                Arc::clone(&first) as Arc<dyn ForkProvider>,
            )
            .unwrap();
        let id2 = service
            .register_fork_provider(
                manifest("fB", CAP_FORK_F13),
                Arc::clone(&second) as Arc<dyn ForkProvider>,
            )
            .unwrap();
        let diagnostics = service.fork_diagnostics();
        assert_eq!(diagnostics.providers, 2);
        assert_eq!(diagnostics.counters.conflicts, 1);
        assert_eq!(diagnostics.audit.len(), 1);
        assert_eq!(diagnostics.audit[0].outcome, ForkAuditOutcome::Conflict);
        assert_eq!(diagnostics.audit[0].provider, id2.0);
        assert_eq!(diagnostics.audit[0].fork, 13);
        assert_eq!(diagnostics.audit[0].detail, "first registration wins");
        assert_eq!(
            diagnostics.lifecycle,
            vec![
                lifecycle(1, LifecycleAction::Registered, id1.0, "fA"),
                lifecycle(2, LifecycleAction::Registered, id2.0, "fB"),
            ]
        );
        // Negative with positive trigger: unknown id errors, no new event;
        // the valid unregister emits exactly its Revoked.
        assert_eq!(
            service.unregister_fork_provider(crate::extensions::ExtensionId(u64::MAX)),
            Err(ExtensionError::UnknownExtension)
        );
        assert_eq!(service.fork_diagnostics().lifecycle.len(), 2);
        service.unregister_fork_provider(id1).unwrap();
        let ring = service.fork_diagnostics().lifecycle;
        assert_eq!(
            ring.last().unwrap(),
            &lifecycle(3, LifecycleAction::Revoked, id1.0, "fA")
        );
        assert_eq!(ring.len(), 3);
        assert_eq!(service.fork_diagnostics().providers, 1);
    }

    /// W7 (facade half): the disabled identity is all-zero before any
    /// registration, and a registered (firing-capable) provider adds no
    /// world tasks or timers — across world churn the registry survives
    /// (the ext4-w6 pattern) with accounting still zero.
    #[test]
    fn ext6a_w7_facade_zero_resource_and_disabled_identity() {
        let service = service();
        let empty: ForkDiagnostics = service.fork_diagnostics();
        assert_eq!(empty.providers, 0);
        assert_eq!(empty.counters, Default::default());
        assert!(empty.audit.is_empty());
        assert!(empty.lifecycle.is_empty());
        let world = service.create_world().unwrap();
        let before = service.world_resources(world).unwrap();
        assert_eq!(before.owned_tasks + before.owned_timers, 0);
        let probe = ForkProbe::new("zero", CAP_FORK_F13);
        let id = service
            .register_fork_provider(
                manifest("zero", CAP_FORK_F13),
                Arc::clone(&probe) as Arc<dyn ForkProvider>,
            )
            .unwrap();
        let after = service.world_resources(world).unwrap();
        assert_eq!(
            after.owned_tasks + after.owned_timers,
            0,
            "fork providers own no tasks or timers"
        );
        // Churn: create/edit/destroy worlds with the provider registered —
        // accounting stays zero and the registry survives.
        for round in 0..8 {
            let w = service.create_world().unwrap();
            service
                .edit_world(w, [round % 16, 0, round], smolmc_world::Material::Air)
                .unwrap();
            let r = service.world_resources(w).unwrap();
            assert_eq!(r.owned_tasks + r.owned_timers, 0);
            service.destroy_world(w).unwrap();
        }
        assert_eq!(service.fork_diagnostics().providers, 1);
        service.unregister_fork_provider(id).unwrap();
        assert_eq!(service.fork_diagnostics().providers, 0);
        service.destroy_world(world).unwrap();
    }

    /// The registry holder inside `Metrics` is the one the directory task
    /// clones (the EXT-5 D3 standalone pattern): the facade and the site
    /// see one registry per Service — a registration through the facade
    /// is visible to `ForkRegistry::is_empty` consumers immediately.
    #[test]
    fn ext6a_facade_registry_is_shared_and_budget_enforced() {
        let service = service();
        assert!(service.metrics.forks.is_empty());
        let probe = ForkProbe::new("shared", CAP_FORK_F13);
        let shared_id = service
            .register_fork_provider(
                manifest("shared", CAP_FORK_F13),
                Arc::clone(&probe) as Arc<dyn ForkProvider>,
            )
            .unwrap();
        assert!(!service.metrics.forks.is_empty());
        // Budget: fill to MAX_FORK_PROVIDERS through the facade; the next
        // registration fails closed (the registry-level boundary witness
        // in extensions.rs::fork_tests pins id density).
        let mut ids = vec![shared_id];
        while service.fork_diagnostics().providers < crate::extensions::MAX_FORK_PROVIDERS {
            let p = ForkProbe::new("fill", CAP_FORK_F13);
            ids.push(
                service
                    .register_fork_provider(
                        manifest("fill", CAP_FORK_F13),
                        Arc::clone(&p) as Arc<dyn ForkProvider>,
                    )
                    .unwrap(),
            );
        }
        let overflow = ForkProbe::new("overflow", CAP_FORK_F13);
        assert_eq!(
            service.register_fork_provider(
                manifest("overflow", CAP_FORK_F13),
                Arc::clone(&overflow) as Arc<dyn ForkProvider>,
            ),
            Err(ExtensionError::ForkBudget)
        );
        for id in ids {
            service.unregister_fork_provider(id).unwrap();
        }
        assert_eq!(service.fork_diagnostics().providers, 0);
    }
}
