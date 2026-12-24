//! Bounded container and player sections, including optional crafting inputs and multiple chests/furnaces.
//! All stacks use the same supported item/count/damage checks as live gameplay.
use super::{Format, input, invalid};
use crate::{
    Service, WorldHandle,
    furnace::{MAX_FURNACES, SavedSet, Snapshot},
    inventory::{AccountEntry, Inventory, SavedPlayerState},
    storage::{CHEST_SLOTS, MAX_CHESTS, SavedSet as SavedChests},
};
use smolmc_protocol_777::pvp::Item;
use smolmc_world::InstanceOverlay;
use std::{collections::BTreeMap, io};

const STACK_BYTES: usize = 7;
const INVENTORY_BYTES: usize = 16 + 1 + 47 * STACK_BYTES;
const GRID_BYTES: usize = 9 * STACK_BYTES;
const CHEST_BYTES: usize = 12 + CHEST_SLOTS * STACK_BYTES;
const FURNACE_RECORD_BYTES: usize = 12 + 3 * STACK_BYTES + 6;
const SURVIVAL_PLAYER_MAX_BYTES: usize = 4
    + 4
    + 4
    + 4 // `foodExhaustionLevel` (V9 record; FoodData.java:81-93)
    + 4 // `foodTickTimer` (V9 record; FoodData.java:81-93)
    + 1
    + 24
    + 1
    + 24 // `SavedPosition.Pos` (V10 record; ServerPlayer.java:2509-2514)
    + 8 // `SavedPosition.Rotation` (V10 record; Vec2 yRot/xRot)
    + 1
    + crate::effects::MAX_EFFECTS * 9
    + crate::commands::player::PlayerSave::BYTES;
pub(super) const MAX_ACCOUNTS: usize = 1024;
pub(super) const MAX_BYTES: usize = 1
    + 12
    + 2
    + MAX_CHESTS * CHEST_BYTES
    + 12
    + 2
    + MAX_FURNACES * FURNACE_RECORD_BYTES
    + 2
    + MAX_ACCOUNTS * (INVENTORY_BYTES + GRID_BYTES + SURVIVAL_PLAYER_MAX_BYTES)
    + 12;

pub(super) struct Items {
    pub chest_anchor: Option<[i32; 3]>,
    pub chests: Vec<([i32; 3], [Item; CHEST_SLOTS])>,
    pub furnace_origin: Option<[i32; 3]>,
    pub furnaces: Vec<([i32; 3], Snapshot)>,
    players: BTreeMap<[u8; 16], Inventory>,
    day_time: i64,
    time_rate: f32,
    clock_custom: bool,
    player_survival: BTreeMap<[u8; 16], SavedPlayerState>,
}

impl Items {
    pub fn empty() -> Self {
        Self {
            chest_anchor: None,
            chests: Vec::new(),
            furnace_origin: None,
            furnaces: Vec::new(),
            players: BTreeMap::new(),
            day_time: 6000,
            time_rate: 1.0,
            clock_custom: false,
            player_survival: BTreeMap::new(),
        }
    }

    pub fn has_v7_state(&self) -> bool {
        self.clock_custom
            || (self.time_rate - 1.0).abs() > 1.0e-4
            || self.player_survival.values().any(|s| !s.is_default())
    }

    pub fn format(&self, crafting: bool) -> Format {
        if self.player_survival.values().any(|s| s.has_v10_state()) {
            Format::V10
        } else if self.player_survival.values().any(|s| s.has_v9_state()) {
            Format::V9
        } else if self.player_survival.values().any(|s| s.has_v8_state()) {
            Format::V8
        } else if self.has_v7_state() {
            Format::V7
        } else if self.chests.len() > 1
            || self
                .chests
                .first()
                .is_some_and(|&(pos, _)| self.chest_anchor != Some(pos))
        {
            Format::V6
        } else if self.furnace_origin.is_some() && self.furnaces.len() <= 1 {
            Format::V4
        } else if !self.furnaces.is_empty() || self.chest_anchor.is_none() {
            Format::V5
        } else if crafting {
            Format::V3
        } else {
            Format::V2
        }
    }

    pub fn restore_containers_and_players(
        mut self,
        service: &mut Service,
    ) -> (SavedChests, SavedSet) {
        *service.world_clock.lock().unwrap() =
            (self.day_time, self.time_rate <= 0.0, self.clock_custom);
        service
            .item_accounts
            .lock()
            .unwrap()
            .extend(self.players.into_iter().map(|(uuid, inventory)| {
                let survival = self.player_survival.remove(&uuid).unwrap_or_default();
                (
                    uuid,
                    AccountEntry {
                        inventory,
                        pending: false,
                        live: None,
                        survival,
                    },
                )
            }));
        (
            SavedChests {
                anchor: self.chest_anchor,
                entries: self.chests,
            },
            SavedSet {
                origin: self.furnace_origin,
                entries: self.furnaces,
            },
        )
    }

    pub fn capture(service: &Service, world: WorldHandle) -> io::Result<(InstanceOverlay, Self)> {
        let persistent_chests = service
            .persistent_chests
            .and_then(|handle| service.worlds.chests(handle));
        let persistent_furnaces = service
            .persistent_furnaces
            .and_then(|handle| service.worlds.furnaces(handle));
        if persistent_chests
            .as_ref()
            .is_some_and(|chests| chests.has_pending_edit())
            || persistent_furnaces
                .as_ref()
                .is_some_and(|furnaces| furnaces.has_pending_edit())
        {
            return Err(busy());
        }
        let entries = service.item_accounts.lock().unwrap();
        let active = entries
            .iter()
            .filter_map(|(uuid, entry)| entry.live.as_ref().map(|live| (*uuid, live)))
            .map(|(uuid, live)| Ok((uuid, live.upgrade().ok_or_else(busy)?)))
            .collect::<io::Result<Vec<_>>>()?;
        // Writers may hold a game before taking the account lock. Try every game
        // without waiting, then hold the entire cut until the overlay and containers
        // have both been copied. Pending terrain receipts span the two owners.
        let games = active
            .iter()
            .map(|(uuid, live)| Ok((*uuid, live.try_lock().map_err(|_| busy())?)))
            .collect::<io::Result<Vec<_>>>()?;
        if entries.values().any(|entry| entry.pending)
            || games.iter().any(|(_, game)| game.pending_block)
        {
            return Err(busy());
        }
        let now = tokio::time::Instant::now();
        let mut players = entries
            .iter()
            .filter(|(_, entry)| entry.live.is_none())
            .map(|(uuid, entry)| (*uuid, entry.inventory.clone()))
            .collect::<BTreeMap<_, _>>();
        let mut player_survival = entries
            .iter()
            .filter(|(_, entry)| entry.live.is_none())
            .map(|(uuid, entry)| (*uuid, entry.survival.clone()))
            .collect::<BTreeMap<_, _>>();
        players.extend(
            games
                .iter()
                .map(|(uuid, game)| (*uuid, game.inventory.clone())),
        );
        player_survival.extend(
            games
                .iter()
                .map(|(uuid, game)| (*uuid, SavedPlayerState::from_state(game, now))),
        );
        let (day_time, paused, custom) = *service.world_clock.lock().unwrap();
        let time_rate = if paused { 0.0 } else { 1.0 };
        let clock_custom = custom || (day_time - 6000).abs() >= 1200;
        let overlay = service
            .worlds
            .terrain_snapshot(world)
            .map_err(super::world_error)?;
        let saved_chests = persistent_chests.as_ref().map(|chests| chests.save());
        let (chest_anchor, chests) =
            saved_chests.map_or((None, Vec::new()), |s| (s.anchor, s.entries));
        let saved_furnaces = persistent_furnaces
            .as_ref()
            .map(|furnaces| furnaces.save(now));
        let (furnace_origin, furnaces) =
            saved_furnaces.map_or((None, Vec::new()), |s| (s.origin, s.entries));
        Ok((
            overlay,
            Self {
                chest_anchor,
                chests,
                furnace_origin,
                furnaces,
                players,
                day_time,
                time_rate,
                clock_custom,
                player_survival,
            },
        ))
    }

    pub fn has_crafting_inputs(&self) -> bool {
        self.players.values().any(|inventory| {
            inventory
                .crafting_grid()
                .iter()
                .any(|&item| item != Item::Empty)
        })
    }

    pub fn encode(&self, out: &mut Vec<u8>, crafting: bool, format: Format) -> io::Result<()> {
        if self.players.len() > MAX_ACCOUNTS {
            return Err(input("world save item account capacity"));
        }
        if self.chests.len() > MAX_CHESTS {
            return Err(input("world save chest capacity"));
        }
        if self.furnaces.len() > MAX_FURNACES {
            return Err(input("world save furnace capacity"));
        }
        let legacy_chest = self
            .chest_anchor
            .and_then(|anchor| self.chests.iter().find(|&&(pos, _)| pos == anchor).copied());
        match format {
            Format::V1 => unreachable!(),
            Format::V2 | Format::V3 => {
                let (position, stacks) =
                    legacy_chest.ok_or_else(|| input("V2/V3 checkpoint requires storage chest"))?;
                write_container(out, position, stacks);
            }
            Format::V4 => {
                let origin = self
                    .furnace_origin
                    .ok_or_else(|| input("V4 checkpoint requires furnace origin"))?;
                let (position, items) = match self.furnaces.as_slice() {
                    [] => (None, Snapshot::default()),
                    [(pos, items)] => (Some(*pos), *items),
                    _ => return Err(input("V4 checkpoint holds at most one furnace")),
                };
                let moved = position != Some(origin);
                out.push(
                    u8::from(legacy_chest.is_some())
                        | (u8::from(crafting) << 1)
                        | (u8::from(moved) << 2)
                        | (u8::from(moved && position.is_some()) << 3),
                );
                if let Some((chest_pos, stacks)) = legacy_chest {
                    write_container(out, chest_pos, stacks);
                }
                write_container(out, origin, items.slots);
                for ticks in [items.burn_left, items.burn_total, items.progress] {
                    out.extend(ticks.to_be_bytes());
                }
                if let Some(position) = position.filter(|&position| position != origin) {
                    for coordinate in position {
                        out.extend(coordinate.to_be_bytes());
                    }
                }
            }
            Format::V5 => {
                out.push(
                    u8::from(legacy_chest.is_some())
                        | (u8::from(crafting) << 1)
                        | (u8::from(self.furnace_origin.is_some()) << 2),
                );
                if let Some((chest_pos, stacks)) = legacy_chest {
                    write_container(out, chest_pos, stacks);
                }
                if let Some(origin) = self.furnace_origin {
                    for coordinate in origin {
                        out.extend(coordinate.to_be_bytes());
                    }
                }
                write_furnaces(out, &self.furnaces);
            }
            Format::V6 | Format::V7 | Format::V8 | Format::V9 | Format::V10 => {
                out.push(
                    u8::from(self.chest_anchor.is_some())
                        | (u8::from(crafting) << 1)
                        | (u8::from(self.furnace_origin.is_some()) << 2),
                );
                if let Some(anchor) = self.chest_anchor {
                    for coordinate in anchor {
                        out.extend(coordinate.to_be_bytes());
                    }
                }
                out.extend((self.chests.len() as u16).to_be_bytes());
                for &(pos, slots) in &self.chests {
                    write_container(out, pos, slots);
                }
                if let Some(origin) = self.furnace_origin {
                    for coordinate in origin {
                        out.extend(coordinate.to_be_bytes());
                    }
                }
                write_furnaces(out, &self.furnaces);
            }
        }
        out.extend((self.players.len() as u16).to_be_bytes());
        for (uuid, inventory) in &self.players {
            out.extend(uuid);
            out.push(inventory.selected);
            for stack in inventory.slots {
                write_stack(out, stack);
            }
            write_stack(out, inventory.cursor);
            if crafting {
                for stack in inventory.crafting_grid() {
                    write_stack(out, *stack);
                }
            }
        }
        if matches!(format, Format::V7 | Format::V8 | Format::V9 | Format::V10) {
            out.extend(self.day_time.to_be_bytes());
            out.extend(self.time_rate.to_be_bytes());
            for uuid in self.players.keys() {
                let state = self.player_survival.get(uuid).cloned().unwrap_or_default();
                out.extend(state.health.to_be_bytes());
                out.extend(state.food.to_be_bytes());
                out.extend(state.saturation.to_be_bytes());
                match state.respawn_pos {
                    Some(pos) => {
                        out.push(1);
                        for v in pos {
                            out.extend(v.to_be_bytes());
                        }
                    }
                    None => out.push(0),
                }
                let cap = state.effects.len().min(crate::effects::MAX_EFFECTS);
                out.push(cap as u8);
                for &(id, amp, ticks) in state.effects.iter().take(cap) {
                    out.extend(id.to_be_bytes());
                    out.push(amp);
                    out.extend(ticks.to_be_bytes());
                }
                if matches!(format, Format::V8 | Format::V9 | Format::V10) {
                    state.player.encode(out);
                }
                if matches!(format, Format::V9 | Format::V10) {
                    // `FoodData.addAdditionalSaveData` (FoodData.java:88-93):
                    // the V9 record extends V8 with the persisted food
                    // fields; V7/V8 records stop at the effects/player state.
                    out.extend(state.exhaustion.to_be_bytes());
                    out.extend(state.food_timer.to_be_bytes());
                }
                if format == Format::V10 {
                    // `Entity.addAdditionalSaveData` (:2246 `Pos`, :2250
                    // `Rotation`) + `ServerPlayer.java:481`: the V10 record
                    // extends V9 with the saved live pose; earlier records
                    // keep the configured-spawn fallback.
                    match state.live_pose {
                        Some((pos, yaw, pitch)) => {
                            out.push(1);
                            for v in pos {
                                out.extend(v.to_be_bytes());
                            }
                            out.extend(yaw.to_be_bytes());
                            out.extend(pitch.to_be_bytes());
                        }
                        None => out.push(0),
                    }
                }
            }
        }
        Ok(())
    }

    pub fn decode(mut bytes: &[u8], format: Format) -> io::Result<Self> {
        let mut crafting = matches!(format, Format::V3);
        let (chest_anchor, chests, furnace_origin, furnaces) = match format {
            Format::V1 => unreachable!(),
            Format::V2 | Format::V3 => {
                let chest = read_container(&mut bytes)?;
                (Some(chest.0), vec![chest], None, Vec::new())
            }
            Format::V4 => {
                let [flags] = take_bytes::<1>(&mut bytes)?;
                if flags & !15 != 0 || flags & 12 == 8 {
                    return Err(invalid("invalid world save item flags"));
                }
                let has_chest = flags & 1 != 0;
                crafting = flags & 2 != 0;
                let location = flags & 12;
                let chest = has_chest.then(|| read_container(&mut bytes)).transpose()?;
                let (origin, slots) = read_container(&mut bytes)?;
                let items = Snapshot {
                    slots,
                    burn_left: u16::from_be_bytes(take_bytes(&mut bytes)?),
                    burn_total: u16::from_be_bytes(take_bytes(&mut bytes)?),
                    progress: u16::from_be_bytes(take_bytes(&mut bytes)?),
                };
                let position = match location {
                    0 => Some(origin),
                    4 => None,
                    _ => Some(read_position(&mut bytes)?),
                };
                if !items.valid()
                    || position.is_none()
                        && (items.slots != [Item::Empty; 3]
                            || items.burn_total != 0
                            || items.progress != 0)
                {
                    return Err(invalid("invalid furnace checkpoint"));
                }
                let furnaces = position.map(|p| vec![(p, items)]).unwrap_or_default();
                let chest_anchor = chest.map(|(pos, _)| pos);
                let chests = chest.map(|c| vec![c]).unwrap_or_default();
                (chest_anchor, chests, Some(origin), furnaces)
            }
            Format::V5 => {
                let [flags] = take_bytes::<1>(&mut bytes)?;
                if flags & !7 != 0 {
                    return Err(invalid("invalid world save item flags"));
                }
                let has_chest = flags & 1 != 0;
                crafting = flags & 2 != 0;
                let has_origin = flags & 4 != 0;
                let chest = has_chest.then(|| read_container(&mut bytes)).transpose()?;
                let furnace_origin = has_origin.then(|| read_position(&mut bytes)).transpose()?;
                let furnaces = read_furnaces(&mut bytes)?;
                let chest_anchor = chest.map(|(pos, _)| pos);
                let chests = chest.map(|c| vec![c]).unwrap_or_default();
                (chest_anchor, chests, furnace_origin, furnaces)
            }
            Format::V6 | Format::V7 | Format::V8 | Format::V9 | Format::V10 => {
                let [flags] = take_bytes::<1>(&mut bytes)?;
                if flags & !7 != 0 {
                    return Err(invalid("invalid world save item flags"));
                }
                let has_chest_anchor = flags & 1 != 0;
                crafting = flags & 2 != 0;
                let has_furnace_origin = flags & 4 != 0;
                let chest_anchor = has_chest_anchor
                    .then(|| read_position(&mut bytes))
                    .transpose()?;
                let chest_count = u16::from_be_bytes(take_bytes(&mut bytes)?) as usize;
                if chest_count > MAX_CHESTS {
                    return Err(invalid("invalid world save chest count"));
                }
                let mut chests = Vec::with_capacity(chest_count);
                let mut prev_chest: Option<[i32; 3]> = None;
                for _ in 0..chest_count {
                    let (pos, slots) = read_container(&mut bytes)?;
                    if prev_chest.is_some_and(|last| last >= pos) {
                        return Err(invalid("invalid chest checkpoint"));
                    }
                    prev_chest = Some(pos);
                    chests.push((pos, slots));
                }
                if chest_anchor.is_some_and(|anchor| !chests.iter().any(|&(pos, _)| pos == anchor))
                {
                    return Err(invalid("invalid chest anchor checkpoint"));
                }
                let furnace_origin = has_furnace_origin
                    .then(|| read_position(&mut bytes))
                    .transpose()?;
                let furnaces = read_furnaces(&mut bytes)?;
                (chest_anchor, chests, furnace_origin, furnaces)
            }
        };
        let count = u16::from_be_bytes(take_bytes(&mut bytes)?) as usize;
        let record_bytes = INVENTORY_BYTES + if crafting { GRID_BYTES } else { 0 };
        let needed = count
            .checked_mul(record_bytes)
            .ok_or_else(|| invalid("invalid world save item account count"))?;
        if count > MAX_ACCOUNTS
            || (!matches!(format, Format::V7 | Format::V8 | Format::V9 | Format::V10)
                && bytes.len() != needed)
            || (matches!(format, Format::V7 | Format::V8 | Format::V9 | Format::V10)
                && bytes.len() < needed)
        {
            return Err(invalid("invalid world save item account count"));
        }
        let (records, mut trailer) = bytes.split_at(needed);
        let mut players = BTreeMap::new();
        for record in records.chunks_exact(record_bytes) {
            let uuid: [u8; 16] = record[..16].try_into().unwrap();
            if players
                .last_key_value()
                .is_some_and(|(last, _)| *last >= uuid)
                || record[16] >= 9
            {
                return Err(invalid(
                    "invalid world save inventory identity or selected slot",
                ));
            }
            let mut inventory = Inventory {
                selected: record[16],
                ..Inventory::default()
            };
            let stacks = record[17..].as_chunks::<STACK_BYTES>().0;
            for (n, raw) in stacks[..46].iter().enumerate() {
                let item = read_stack(raw)?;
                if item != Item::Empty && (n < 5 || n < 9 && item.armor_slot() != Some(n)) {
                    return Err(invalid("invalid world save inventory slot"));
                }
                inventory.slots[n] = item;
            }
            inventory.cursor = read_stack(&stacks[46])?;
            if crafting {
                let mut grid = [Item::Empty; 9];
                for (slot, stack) in grid.iter_mut().zip(&stacks[47..]) {
                    *slot = read_stack(stack)?;
                }
                if grid.iter().any(|&item| item != Item::Empty) {
                    inventory.crafting = Some(Box::new(grid));
                }
            }
            players.insert(uuid, inventory);
        }
        let mut day_time = 6000i64;
        let mut time_rate = 1.0f32;
        let mut player_survival = BTreeMap::new();
        if matches!(format, Format::V7 | Format::V8 | Format::V9 | Format::V10) {
            day_time = i64::from_be_bytes(take_bytes(&mut trailer)?);
            time_rate = f32::from_be_bytes(take_bytes(&mut trailer)?);
            if day_time < 0 || !time_rate.is_finite() || !(0.0..=100.0).contains(&time_rate) {
                return Err(invalid("invalid world save clock metadata"));
            }
            for &uuid in players.keys() {
                let health = f32::from_be_bytes(take_bytes(&mut trailer)?);
                let food = i32::from_be_bytes(take_bytes(&mut trailer)?);
                let saturation = f32::from_be_bytes(take_bytes(&mut trailer)?);
                let [has_respawn] = take_bytes::<1>(&mut trailer)?;
                let respawn_pos = match has_respawn {
                    0 => None,
                    1 => Some([
                        f64::from_be_bytes(take_bytes(&mut trailer)?),
                        f64::from_be_bytes(take_bytes(&mut trailer)?),
                        f64::from_be_bytes(take_bytes(&mut trailer)?),
                    ]),
                    _ => return Err(invalid("invalid world save respawn flag")),
                };
                let [effect_count] = take_bytes::<1>(&mut trailer)?;
                if usize::from(effect_count) > crate::effects::MAX_EFFECTS {
                    return Err(invalid("invalid world save effect count"));
                }
                let mut effects = Vec::with_capacity(usize::from(effect_count));
                for _ in 0..effect_count {
                    let id = i32::from_be_bytes(take_bytes(&mut trailer)?);
                    let [amp] = take_bytes::<1>(&mut trailer)?;
                    let ticks = i32::from_be_bytes(take_bytes(&mut trailer)?);
                    effects.push((id, amp, ticks));
                }
                let player = if matches!(format, Format::V8 | Format::V9 | Format::V10) {
                    crate::commands::player::PlayerSave::decode(&take_bytes(&mut trailer)?)
                        .ok_or_else(|| invalid("invalid world save player state"))?
                } else {
                    crate::commands::player::PlayerSave::default()
                };
                // `FoodData.readAdditionalSaveData` (FoodData.java:81-86):
                // the V9 record carries the persisted food fields after the
                // player-state record; V7/V8 saves load the vanilla defaults.
                let (exhaustion, food_timer) = if matches!(format, Format::V9 | Format::V10) {
                    (
                        f32::from_be_bytes(take_bytes(&mut trailer)?),
                        i32::from_be_bytes(take_bytes(&mut trailer)?),
                    )
                } else {
                    (0.0, 0)
                };
                // `Entity.readAdditionalSaveData` (:2327-2329 `Pos`/`Rotation`,
                // `ServerPlayer.java` `Dimension`): the V10 record extends V9
                // with the saved live pose; earlier records fall back to the
                // configured spawn (PrepareSpawnTask's findSpawn path).
                let live_pose = if format == Format::V10 {
                    let [has_pose] = take_bytes(&mut trailer)?;
                    match has_pose {
                        0 => None,
                        1 => Some((
                            [
                                f64::from_be_bytes(take_bytes(&mut trailer)?),
                                f64::from_be_bytes(take_bytes(&mut trailer)?),
                                f64::from_be_bytes(take_bytes(&mut trailer)?),
                            ],
                            f32::from_be_bytes(take_bytes(&mut trailer)?),
                            f32::from_be_bytes(take_bytes(&mut trailer)?),
                        )),
                        _ => return Err(invalid("invalid world save saved-pose flag")),
                    }
                } else {
                    None
                };
                let state = SavedPlayerState {
                    health,
                    food,
                    saturation,
                    exhaustion,
                    food_timer,
                    respawn_pos,
                    live_pose,
                    effects,
                    player,
                };
                if !state.valid() {
                    return Err(invalid("invalid world save survival state"));
                }
                player_survival.insert(uuid, state);
            }
            if !trailer.is_empty() {
                return Err(invalid("trailing bytes in world save V7 survival section"));
            }
        }
        Ok(Self {
            chest_anchor,
            chests,
            furnace_origin,
            furnaces,
            players,
            day_time,
            time_rate,
            clock_custom: matches!(format, Format::V7 | Format::V8 | Format::V9 | Format::V10),
            player_survival,
        })
    }
}

fn write_furnaces(out: &mut Vec<u8>, furnaces: &[([i32; 3], Snapshot)]) {
    out.extend((furnaces.len() as u16).to_be_bytes());
    for &(pos, items) in furnaces {
        write_container(out, pos, items.slots);
        for ticks in [items.burn_left, items.burn_total, items.progress] {
            out.extend(ticks.to_be_bytes());
        }
    }
}

fn read_furnaces(bytes: &mut &[u8]) -> io::Result<Vec<([i32; 3], Snapshot)>> {
    let furnace_count = u16::from_be_bytes(take_bytes(bytes)?) as usize;
    if furnace_count > MAX_FURNACES {
        return Err(invalid("invalid world save furnace count"));
    }
    let mut furnaces = Vec::with_capacity(furnace_count);
    let mut prev: Option<[i32; 3]> = None;
    for _ in 0..furnace_count {
        let (pos, slots) = read_container(bytes)?;
        let items = Snapshot {
            slots,
            burn_left: u16::from_be_bytes(take_bytes(bytes)?),
            burn_total: u16::from_be_bytes(take_bytes(bytes)?),
            progress: u16::from_be_bytes(take_bytes(bytes)?),
        };
        if !items.valid() || prev.is_some_and(|last| last >= pos) {
            return Err(invalid("invalid furnace checkpoint"));
        }
        prev = Some(pos);
        furnaces.push((pos, items));
    }
    Ok(furnaces)
}

fn write_container<const N: usize>(out: &mut Vec<u8>, position: [i32; 3], stacks: [Item; N]) {
    for coordinate in position {
        out.extend(coordinate.to_be_bytes());
    }
    for stack in stacks {
        write_stack(out, stack);
    }
}

fn read_container<const N: usize>(bytes: &mut &[u8]) -> io::Result<([i32; 3], [Item; N])> {
    let position = read_position(bytes)?;
    let mut slots = [Item::Empty; N];
    for slot in &mut slots {
        *slot = read_stack(&take_bytes(bytes)?)?;
    }
    Ok((position, slots))
}

fn read_position(bytes: &mut &[u8]) -> io::Result<[i32; 3]> {
    let mut position = [0; 3];
    for coordinate in &mut position {
        *coordinate = i32::from_be_bytes(take_bytes(bytes)?);
    }
    Ok(position)
}

fn take_bytes<const N: usize>(bytes: &mut &[u8]) -> io::Result<[u8; N]> {
    let (head, tail) = bytes
        .split_first_chunk()
        .ok_or_else(|| invalid("truncated world save item section"))?;
    *bytes = tail;
    Ok(*head)
}

fn write_stack(out: &mut Vec<u8>, item: Item) {
    out.extend(item.id().to_be_bytes());
    out.push(item.count());
    out.extend(item.damage().to_be_bytes());
}

fn read_stack(raw: &[u8; STACK_BYTES]) -> io::Result<Item> {
    Item::new(
        i32::from_be_bytes(raw[..4].try_into().unwrap()),
        raw[4],
        u16::from_be_bytes(raw[5..].try_into().unwrap()),
    )
    .ok_or_else(|| invalid("invalid world save item stack"))
}

fn busy() -> io::Error {
    io::Error::new(
        io::ErrorKind::WouldBlock,
        "world save inventory transaction is completing",
    )
}
