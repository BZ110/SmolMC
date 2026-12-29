//! World-local bounded dropped items, spatial pickup/merge and shared scheduling.
use super::*;
use smolmc_protocol_777::{items as wire, pvp::Item};
use smolmc_world::{
    Material,
    collision::{Aabb, TerrainSnapshot},
};
use std::{
    sync::OnceLock,
    sync::atomic::{AtomicI32, AtomicUsize},
    time::Duration,
};
static NEXT_ITEM: AtomicI32 = AtomicI32::new(1_000_000_000);
#[derive(Debug)]
pub struct Reservation {
    id: i32,
    world: Arc<AtomicUsize>,
    shared: Arc<AtomicUsize>,
    retained: Option<Arc<AtomicUsize>>,
}
impl Drop for Reservation {
    fn drop(&mut self) {
        self.world.fetch_sub(1, Relaxed);
        self.shared.fetch_sub(1, Relaxed);
        if let Some(retained) = &self.retained {
            retained.fetch_sub(1, Relaxed);
        }
    }
}
#[derive(Debug, Default)]
pub struct Outcome {
    pub pos: [i32; 3],
    pub loot: Item,
    pub cost: u16,
    pub consume: Option<usize>,
    pub wear_slot: Option<(usize, u16)>,
    pub reservation: Option<Reservation>,
    pub(super) chest: Option<Box<ChestChange>>,
    pub(super) furnace: Option<Box<FurnaceChange>>,
    /// `Block.popExperience` amount rolled for this break (already gated:
    /// `block_drops`, correct tool, no Silk Touch); spawns as split orbs
    /// at the block centre.
    pub(super) xp: Option<i32>,
    /// Campfire registry change from this block interaction:
    /// (position, placing=true registers a lit campfire, false removes).
    pub(super) campfire: Option<([i32; 3], bool)>,
    pub(super) extra_drops: Vec<([i32; 3], Item, Reservation)>,
    pub(super) hand_swing: Option<u8>,
    pub(super) block_sound: Option<(&'static str, [i32; 3])>,
    pub(super) trigger_gravity: Vec<[i32; 3]>,
    pub(super) spawn_tnt: Option<([i32; 3], Option<i32>)>,
    /// `RespawnAnchorBlock.explode`: (block-centre, damage type id).
    pub(super) anchor_boom: Option<([f64; 3], i32)>,
    pub(super) bucket: Option<Box<BucketExchange>>,
    pub replace_slot: Option<(usize, Item)>,
    pub(super) notify_fluids: Vec<([i32; 3], Material)>,
}

#[derive(Debug)]
pub(super) struct BucketExchange {
    pub(super) hand_slot: Option<(usize, Item)>,
    pub(super) result: Item,
    pub(super) overflow: Option<Reservation>,
    pub(super) drop_pos: [i32; 3],
}

#[derive(Debug)]
pub(super) struct ChestChange {
    pub edit: crate::storage::Edit,
    pub drops: Vec<(Item, Reservation)>,
}

#[derive(Debug)]
pub(super) struct FurnaceChange {
    pub edit: crate::furnace::Edit,
    pub drops: Vec<(Item, Reservation)>,
    /// Stored `recipesUsed` experience (`preRemoveSideEffects` pops it).
    pub xp: i32,
}
/// Reserved directory capacity makes commit effects independent of socket IO.
pub(crate) struct Completion {
    permit: mpsc::OwnedPermit<Command>,
    instance: WorldId,
    entity: i32,
    token: u64,
    game: gameplay::Shared,
    outcome: Outcome,
}
impl Completion {
    pub(super) fn reserve(
        index: &InstanceDir,
        instance: WorldId,
        entity: i32,
        outcome: Outcome,
    ) -> Option<Self> {
        let permit = index.sender.as_ref()?.clone().try_reserve_owned().ok()?;
        let member = index.members.get(&entity)?;
        Some(Self {
            permit,
            instance,
            entity,
            token: member.token,
            game: member.game.clone()?,
            outcome,
        })
    }
    pub(crate) fn finish(self, ok: bool) {
        self.permit.send(Command::BlockComplete {
            instance: self.instance,
            entity: self.entity,
            token: self.token,
            game: self.game,
            ok,
            outcome: Box::new(self.outcome),
        });
    }
}
pub(super) fn complete_inventory(
    shared: &gameplay::Shared,
    ok: bool,
    outcome: &mut Outcome,
) -> bool {
    let mut game = shared.lock().unwrap();
    if !game.pending_block {
        return false;
    }
    game.pending_block = false;
    game.pending_commit = false;
    if ok {
        if let Some(exchange) = &mut outcome.bucket {
            if let Some((slot, expected)) = exchange.hand_slot {
                if game.inventory.slots[slot] == expected {
                    game.inventory.slots[slot].take(1);
                    game.inventory.potion_kinds[slot] = 0;
                    if game.inventory.slots[slot] == Item::Empty {
                        game.inventory.slots[slot] = exchange.result;
                    } else {
                        let left = game.inventory.insert(exchange.result);
                        if left != Item::Empty {
                            let reservation = exchange
                                .overflow
                                .take()
                                .expect("stacked bucket reserves overflow before commit");
                            outcome
                                .extra_drops
                                .push((exchange.drop_pos, left, reservation));
                        }
                    }
                    game.inventory.changed();
                }
            } else if !game.inventory.slots[9..46].contains(&exchange.result) {
                game.inventory.insert(exchange.result);
            }
        } else if let Some((slot, replacement)) = outcome.replace_slot {
            game.inventory.slots[slot] = replacement;
            game.inventory.changed();
        } else if let Some(slot) = outcome.consume {
            game.inventory.slots[slot].take(1);
            game.inventory.changed();
        } else if let Some((slot, wear)) = outcome.wear_slot {
            if wear > 0 {
                // `hurtAndBreak` → `processDurabilityChange` (Unbreaking).
                let wear = crate::enchant::process_durability(game.inventory.slots[slot], wear);
                game.inventory.slots[slot].wear(wear);
                game.inventory.changed();
            }
        } else {
            game.inventory.wear_main(outcome.cost);
        }
        if let Some(change) = &outcome.chest {
            change.edit.commit();
        }
        if let Some(change) = &outcome.furnace {
            change.edit.commit();
        }
    }
    if !game.item_active
        && let Some((accounts, uuid)) = &game.account
    {
        let survival =
            crate::inventory::SavedPlayerState::from_state(&game, tokio::time::Instant::now());
        accounts.lock().unwrap().insert(
            *uuid,
            crate::inventory::AccountEntry {
                inventory: game.inventory.clone(),
                pending: false,
                live: None,
                survival,
            },
        );
    }
    true
}
pub(super) struct DropItem {
    pub(super) stack: Item,
    pub(super) position: [f64; 3],
    velocity: [f64; 3],
    pickup: Instant,
    expires: Instant,
    /// `ItemEntity.age`: `++age` unless `-32768` (`INFINITE_LIFETIME`);
    /// `age >= 6000` discards in the same tick.
    pub(super) age: i32,
    /// `ItemEntity.pickupDelay`: decremented once per item tick unless
    /// `32767` (`INFINITE_PICKUP_DELAY`); pickup needs `0`.
    pub(super) pickup_delay: i32,
    /// `ItemEntity.target` (NBT `Owner`): only this player UUID may pick
    /// the item up; `Thrower` is never consulted (`playerTouch` 356-374).
    owner: Option<[u8; 16]>,
    /// `Entity.UUID` from the `/summon item` tag: the fixed UUID `/data`
    /// queries resolve.
    pub(super) uuid: Option<[u8; 16]>,
    /// `Entity.noGravity`: skip the `-0.04` gravity term in `step`.
    pub(super) no_gravity: bool,
    /// `Entity.tickCount`: incremented by `Entity.commonTick` before every
    /// `ItemEntity.tick`; drives the `tickCount % (moved ? 2 : 40)` merge
    /// cadence.
    pub(super) tick_count: u32,
    /// `ItemEntity.health`: int 5 (`hurtServer` 303-321 subtracts the
    /// damage; destroyed at `<= 0`).
    health: i32,
    /// `Entity.remainingFireTicks`: `igniteForSeconds(8)` = 160; the
    /// `baseTick` `onFire` check runs before the decrement.
    fire_ticks: u32,
    pub(super) viewers: HashSet<i32>,
    _reservation: Reservation,
}
#[derive(Default)]
pub(super) struct Drops {
    pub(super) entities: HashMap<i32, DropItem>,
    cells: HashMap<ChunkPos, HashSet<i32>>,
    count: Arc<AtomicUsize>,
    retained: OnceLock<Arc<AtomicUsize>>,
}
impl Drops {
    pub(super) fn keeps_instance(&self) -> bool {
        self.retained.get().is_some_and(|n| n.load(Relaxed) > 0)
    }

    pub(super) fn next_expiry(&self) -> Option<Instant> {
        self.entities.values().map(|item| item.expires).min()
    }
}
/// `BundleContents` wire helpers (BUN-02): the `bundle_contents` patch
/// payload is the raw `BundleContents.STREAM_CODEC` list — VarInt count,
/// then per template VarInt item, VarInt count, VarInt added, VarInt
/// removed (`ItemStackTemplate.java:24-27`). `added`/`removed` are
/// template bookkeeping; the throw path keeps them zero.
pub(crate) fn parse_bundle_contents(item: pvp::Item) -> Option<Vec<(i32, i32)>> {
    let bytes = item
        .patch()?
        .get(smolmc_protocol_777::components::ty::BUNDLE_CONTENTS)?;
    let mut r = crate::Reader::new(bytes);
    let count = r.varint().ok()?;
    if !(0..=64).contains(&count) {
        return None;
    }
    let mut items = Vec::new();
    for _ in 0..count {
        let id = r.varint().ok()?;
        let n = r.varint().ok()?;
        r.varint().ok()?;
        r.varint().ok()?;
        items.push((id, n));
    }
    r.finish().ok()?;
    Some(items)
}

pub(crate) fn bundle_contents_len(item: pvp::Item) -> Option<usize> {
    parse_bundle_contents(item).map(|items| items.len())
}

pub(crate) fn encode_bundle_contents(items: &[(i32, i32)]) -> Vec<u8> {
    fn put(out: &mut Vec<u8>, mut v: i32) {
        loop {
            let mut b = (v & 0x7f) as u8;
            v >>= 7;
            if v != 0 {
                b |= 0x80;
                out.push(b);
            } else {
                out.push(b);
                break;
            }
        }
    }
    let mut out = Vec::new();
    put(&mut out, items.len() as i32);
    for (id, n) in items {
        put(&mut out, *id);
        put(&mut out, *n);
        put(&mut out, 0);
        put(&mut out, 0);
    }
    out
}

fn cell(p: [f64; 3]) -> ChunkPos {
    ChunkPos {
        x: (p[0] / 16.).floor() as i32,
        z: (p[2] / 16.).floor() as i32,
    }
}
fn nearby(p: [f64; 3]) -> impl Iterator<Item = ChunkPos> {
    let c = cell(p);
    (-1..=1).flat_map(move |x| {
        (-1..=1).map(move |z| ChunkPos {
            x: c.x + x,
            z: c.z + z,
        })
    })
}
fn lookup_loot(material: Material, tool: Option<Item>) -> Item {
    static RULES: std::sync::OnceLock<HashMap<String, i32>> = std::sync::OnceLock::new();
    let info = material.info();
    if info.hardness < 0. {
        return Item::Empty;
    }
    if let Some(item) = tool
        && !gameplay::correct_tool(material, item)
    {
        return Item::Empty;
    }
    if let Some((kind, smolmc_world::SlabHalf::Double)) = material.slab_kind() {
        let base = match kind {
            smolmc_world::SlabKind::Oak => Item::OakSlab,
            smolmc_world::SlabKind::Cobblestone => Item::CobblestoneSlab,
            smolmc_world::SlabKind::Stone => Item::StoneSlab,
        };
        return base.with_count(2);
    }
    if material == Material::Gravel {
        return if tool.is_some_and(|i| i.info().is_some_and(|info| info.shovel)) {
            Item::Flint
        } else {
            Item::Gravel
        };
    }
    if let Some(age) = material.wheat_age() {
        return if age >= 7 {
            Item::Wheat
        } else {
            Item::WheatSeeds
        };
    }
    if matches!(info.name, "minecraft:short_grass" | "minecraft:tall_grass") {
        let mut roll = [0u8; 1];
        if openssl::rand::rand_bytes(&mut roll).is_ok() && roll[0] < 32 {
            return Item::WheatSeeds;
        }
        return Item::Empty;
    }
    if info.name == "minecraft:oak_leaves" {
        let mut roll = [0u8; 1];
        if openssl::rand::rand_bytes(&mut roll).is_ok() {
            if roll[0] < 13 {
                return Item::Apple;
            }
            if roll[0] < 26 {
                return Item::OakSapling;
            }
        }
        return Item::Empty;
    }
    RULES
        .get_or_init(|| {
            serde_json::from_str(include_str!("../../data/block_loot.json"))
                .expect("checked loot facts")
        })
        .get(info.name)
        .and_then(|&id| Item::new(id, 1, 0))
        .unwrap_or(Item::Empty)
}
pub(crate) fn loot(material: Material, item: Item) -> Item {
    lookup_loot(material, Some(item))
}
pub(crate) fn explosion_loot(material: Material) -> Item {
    lookup_loot(material, None)
}

/// `Blocks.java` `DropExperienceBlock` ranges (name -> inclusive XP range);
/// `SculkBlock` extends it with `ConstantInt(1)`. Blocks not listed award
/// no experience. LIMIT: only the `Blocks.java` wrappers are modelled.
pub(crate) fn block_xp(name: &str) -> Option<(i32, i32)> {
    Some(match name.strip_prefix("minecraft:").unwrap_or(name) {
        "coal_ore" | "deepslate_coal_ore" => (0, 2),
        "nether_gold_ore" => (0, 1),
        "lapis_ore" | "deepslate_lapis_ore" => (2, 5),
        "diamond_ore" | "deepslate_diamond_ore" => (3, 7),
        "emerald_ore" | "deepslate_emerald_ore" => (3, 7),
        "nether_quartz_ore" => (2, 5),
        "sculk" => (1, 1),
        _ => return None,
    })
}

/// One `UniformInt`/`ConstantInt` roll (vanilla draws `level.random`; the
/// exact draw is not observable per seed here, the range is the contract).
pub(crate) fn roll_xp(lo: i32, hi: i32) -> i32 {
    use std::sync::atomic::Ordering::Relaxed;
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Relaxed);
    let x = n
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    lo + ((x >> 33) as i32).rem_euclid(hi - lo + 1)
}
impl InstanceDir {
    pub(super) fn reserve_item(&self, config: gameplay::ItemConfig) -> Option<Reservation> {
        self.drops
            .count
            .try_update(Relaxed, Relaxed, |n| {
                (n < config.per_world).then_some(n + 1)
            })
            .ok()?;
        if self
            .item_count
            .try_update(Relaxed, Relaxed, |n| (n < config.shared).then_some(n + 1))
            .is_err()
        {
            self.drops.count.fetch_sub(1, Relaxed);
            return None;
        }
        let id = match NEXT_ITEM.try_update(Relaxed, Relaxed, |n| n.checked_add(1)) {
            Ok(id) => id,
            Err(_) => {
                self.drops.count.fetch_sub(1, Relaxed);
                self.item_count.fetch_sub(1, Relaxed);
                return None;
            }
        };
        Some(Reservation {
            id,
            world: Arc::clone(&self.drops.count),
            shared: Arc::clone(&self.item_count),
            retained: None,
        })
    }

    pub(super) fn reserve_container_drops(
        &self,
        config: gameplay::ItemConfig,
        block_item: Item,
        slots: impl IntoIterator<Item = Item>,
    ) -> Option<Vec<(Item, Reservation)>> {
        let retained = self.drops.retained.get_or_init(Arc::default);
        std::iter::once(block_item)
            .chain(slots)
            .filter(|&item| item != Item::Empty)
            .map(|item| {
                let mut reservation = self.reserve_item(config)?;
                retained.fetch_add(1, Relaxed);
                reservation.retained = Some(Arc::clone(retained));
                Some((item, reservation))
            })
            .collect()
    }
    pub(super) fn item_spawn(
        &mut self,
        stack: Item,
        position: [f64; 3],
        velocity: [f64; 3],
        delay: Duration,
        reservation: Reservation,
    ) {
        if stack == Item::Empty {
            return;
        }
        let id = reservation.id;
        let now = Instant::now();
        self.drops.entities.insert(
            id,
            DropItem {
                stack,
                position,
                velocity,
                pickup: now + delay,
                expires: now + Duration::from_secs(300),
                age: 0,
                pickup_delay: 0,
                owner: None,
                uuid: None,
                no_gravity: false,
                tick_count: 0,
                health: 5,
                fire_ticks: 0,
                viewers: HashSet::new(),
                _reservation: reservation,
            },
        );
        self.drops
            .cells
            .entry(cell(position))
            .or_default()
            .insert(id);
        self.item_publish(id, true);
    }

    /// `/summon item` (`ItemEntity` type constructor `ItemEntity.java:61-68`):
    /// the entity is created with the NBT `Item` stack, zero motion without
    /// a `Motion` tag, and the `Age`/`PickupDelay`/`Owner`/`UUID`/`NoGravity`
    /// tags. Returns false when the stack is empty or the item budget is
    /// exhausted (`commands.summon.failed`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn sim_summon_item(
        &mut self,
        pos: [f64; 3],
        stack: Item,
        motion: [f64; 3],
        no_gravity: bool,
        age: i32,
        pickup_delay: i32,
        owner: Option<[u8; 16]>,
        uuid: Option<[u8; 16]>,
    ) -> bool {
        if stack == Item::Empty {
            return false;
        }
        let config = self
            .members
            .values()
            .find_map(|m| m.game.as_ref())
            .map(|g| g.lock().unwrap().item_config)
            .unwrap_or_default();
        let Some(reservation) = self.reserve_item(config) else {
            return false;
        };
        let id = reservation.id;
        let now = Instant::now();
        self.drops.entities.insert(
            id,
            DropItem {
                stack,
                position: pos,
                velocity: motion,
                pickup: now,
                expires: now + Duration::from_secs(300),
                age,
                pickup_delay,
                owner,
                uuid,
                no_gravity,
                tick_count: 0,
                health: 5,
                fire_ticks: 0,
                viewers: HashSet::new(),
                _reservation: reservation,
            },
        );
        self.drops.cells.entry(cell(pos)).or_default().insert(id);
        self.item_publish(id, true);
        true
    }

    /// `CampfireBlock.getTicker` world pass (`CampfireBlock.java:268-282`):
    /// advance every registered campfire and eject finished food as
    /// ItemEntities (`cookTick` -> `Containers.dropItemStack`,
    /// `CampfireBlockEntity.java:58-88`). No XP is awarded (scout trace:
    /// the recipe `experience` field is furnace-only).
    pub(super) fn campfire_tick(&mut self, now: Instant) {
        if self.campfires.is_empty() {
            return;
        }
        let ejected = self.campfires.tick(now);
        if ejected.is_empty() {
            return;
        }
        let config = self
            .members
            .values()
            .find_map(|m| m.game.as_ref())
            .map(|g| g.lock().unwrap().item_config)
            .unwrap_or_default();
        for (pos, stack) in ejected {
            let center = [
                pos[0] as f64 + 0.5,
                pos[1] as f64 + 0.5,
                pos[2] as f64 + 0.5,
            ];
            if let Some(reservation) = self.reserve_item(config) {
                // `Containers.dropItemStack` (`Containers.java:38-55`):
                // block-centre spawn; the random offset/triangle velocity is
                // cosmetic and not modelled.
                self.item_spawn(
                    stack,
                    center,
                    [0.0; 3],
                    Duration::from_millis(500),
                    reservation,
                );
            }
        }
    }
    fn item_publish(&mut self, id: i32, moved: bool) {
        let item = &self.drops.entities[&id];
        let pos = cell(item.position);
        let mut recipients = self.subscribers.get(&pos).cloned().unwrap_or_default();
        // Remove old viewers after a cell crossing, without querying other worlds.
        recipients.extend(item.viewers.iter().copied());
        for viewer in recipients {
            let item = &self.drops.entities[&id];
            let member = &self.members[&viewer];
            let pose = member.pending.lock().unwrap().latest;
            let had = member.item_visible.contains(&id);
            let visible = pose.tracks_entity(item.position, super::ITEM_TRACKING_CHUNKS)
                && (had || member.item_visible.len() < 256);
            let packets = if visible {
                if !had {
                    vec![
                        wire::spawn(id, item.position, item.velocity),
                        wire::metadata(id, item.stack),
                    ]
                } else {
                    let mut p = if moved {
                        vec![]
                    } else {
                        vec![wire::metadata(id, item.stack)]
                    };
                    if moved {
                        p.push(presence::position(
                            id,
                            EntitySnapshot {
                                position: item.position,
                                rotation: [0.; 2],
                                on_ground: item.velocity == [0.; 3],
                                crouching: false,
                                sprinting: false,
                            },
                        ));
                        p.push(pvp::velocity(id, item.velocity));
                    }
                    p
                }
            } else if had {
                vec![presence::entity_remove(id)]
            } else {
                continue;
            };
            self.item_packets.entry(viewer).or_default().extend(packets);
            let member = self.members.get_mut(&viewer).unwrap();
            if visible {
                member.item_visible.insert(id);
            } else {
                member.item_visible.remove(&id);
            }
            let item = self.drops.entities.get_mut(&id).unwrap();
            if visible {
                item.viewers.insert(viewer);
            } else {
                item.viewers.remove(&viewer);
            }
        }
    }
    fn item_remove(&mut self, id: i32) {
        if let Some(item) = self.drops.entities.remove(&id) {
            remove_index(&mut self.drops.cells, cell(item.position), id);
            for v in item.viewers {
                if let Some(m) = self.members.get_mut(&v) {
                    m.item_visible.remove(&id);
                    self.item_refill.insert(v);
                    self.item_packets
                        .entry(v)
                        .or_default()
                        .push(presence::entity_remove(id));
                }
            }
        }
    }
    pub(super) fn item_view(&mut self, viewer: i32) {
        if self.drops.entities.is_empty() {
            return;
        }
        let pose = self.members[&viewer].pending.lock().unwrap().latest;
        let mut candidates = self.members[&viewer].item_visible.clone();
        if pose.ready {
            for c in pose.view.positions() {
                if let Some(ids) = self.drops.cells.get(&c) {
                    candidates.extend(ids);
                }
            }
        }
        let mut candidates: Vec<_> = candidates.into_iter().collect();
        candidates.sort_unstable();
        for id in candidates {
            let item = &self.drops.entities[&id];
            let had = self.members[&viewer].item_visible.contains(&id);
            let visible = pose.ready
                && pose.tracks_entity(item.position, super::ITEM_TRACKING_CHUNKS)
                && (had || self.members[&viewer].item_visible.len() < 256);
            if visible == had {
                continue;
            }
            let packets = if visible {
                vec![
                    wire::spawn(id, item.position, item.velocity),
                    wire::metadata(id, item.stack),
                ]
            } else {
                vec![presence::entity_remove(id)]
            };
            self.item_packets.entry(viewer).or_default().extend(packets);
            let member = self.members.get_mut(&viewer).unwrap();
            let item = self.drops.entities.get_mut(&id).unwrap();
            if visible {
                member.item_visible.insert(id);
                item.viewers.insert(viewer);
            } else {
                member.item_visible.remove(&id);
                item.viewers.remove(&viewer);
            }
        }
    }
    pub(super) fn flush_items(&mut self, world: WorldId) {
        for viewer in std::mem::take(&mut self.item_refill) {
            if self.members.contains_key(&viewer) {
                self.item_view(viewer);
            }
        }
        for id in std::mem::take(&mut self.item_dirty) {
            let game = self.members[&id].game.as_ref().unwrap().lock().unwrap();
            let own = game.inventory_packet();
            let equipment = game.inventory.equipment(id);
            drop(game);
            self.critical(id, gameplay::Delivery::packets(None, vec![own]));
            if self.item_equipment.remove(&id) {
                for &v in &self.members[&id].viewers {
                    self.item_packets
                        .entry(v)
                        .or_default()
                        .push(equipment.clone());
                }
            }
        }
        for (viewer, packets) in std::mem::take(&mut self.item_packets) {
            if packets.len() > 1024 || packets.iter().map(Vec::len).sum::<usize>() > 65536 {
                if let Some(m) = self.members.get(&viewer) {
                    m.closed.send_replace(true);
                    m.wake.notify_one();
                }
                continue;
            }
            self.critical(
                viewer,
                gameplay::Delivery::Items {
                    world,
                    visible: self.members[&viewer]
                        .item_visible
                        .iter()
                        .copied()
                        .collect::<Vec<_>>()
                        .into(),
                    packets: packets.into(),
                },
            );
        }
    }
    pub(super) fn inventory_sync(&self, id: i32) {
        let Some(g) = self.members.get(&id).and_then(|m| m.game.as_ref()) else {
            return;
        };
        let mut g = g.lock().unwrap();
        // CUR-01: a full-content send forces the whole window-0 remote view
        // (`sendInitialData` → `RemoteSlot.force`), so the next click diffs.
        let view = if g.crafting {
            let (limited, known) = g.book_gate();
            crate::crafting::personal_view(&g.inventory, limited, known)
        } else {
            g.inventory.slots
        };
        g.inventory.mark_synced(&view);
        let own = vec![g.inventory_packet(), g.inventory.attributes(id)];
        let equipment = g.inventory.equipment(id);
        drop(g);
        self.critical(id, gameplay::Delivery::packets(None, own));
        self.broadcast_critical(id, vec![equipment], false);
    }
    #[cfg(test)]
    fn block_complete(&mut self, id: i32, ok: bool, mut outcome: Outcome) {
        let game = self.members[&id].game.clone().unwrap();
        if complete_inventory(&game, ok, &mut outcome) {
            self.block_committed(Some(id), ok, outcome);
        }
    }
    pub(super) fn block_committed(&mut self, recipient: Option<i32>, ok: bool, outcome: Outcome) {
        if ok && let Some((pos, placing)) = outcome.campfire {
            // `CampfireBlockEntity` lifecycle: placement registers a lit
            // campfire, break (`preRemoveSideEffects`) deregisters it (the
            // in-flight food drops via the normal loot path).
            if placing {
                self.campfires.place(pos, Instant::now());
            } else {
                self.campfires.remove(pos);
            }
        }
        if ok
            && outcome.loot != Item::Empty
            && let Some(r) = outcome.reservation
        {
            self.item_spawn(
                outcome.loot,
                outcome.pos.map(|v| v as f64 + 0.5),
                [0., 0.2, 0.],
                Duration::from_millis(500),
                r,
            );
        }
        let spawn_spread =
            |dir: &mut InstanceDir, pos: [i32; 3], drops: Vec<(Item, Reservation)>| {
                let center = pos.map(|v| f64::from(v) + 0.5);
                for (idx, (stack, reservation)) in drops.into_iter().enumerate() {
                    let velocity = if idx == 0 {
                        [0., 0.2, 0.]
                    } else {
                        let angle = (idx as f64) * 2.399_963;
                        [angle.cos() * 0.06, 0.2, angle.sin() * 0.06]
                    };
                    dir.item_spawn(
                        stack,
                        center,
                        velocity,
                        Duration::from_millis(500),
                        reservation,
                    );
                }
            };
        if ok && let Some(change) = outcome.chest {
            spawn_spread(self, outcome.pos, change.drops);
        }
        if ok && let Some(change) = outcome.furnace {
            spawn_spread(self, outcome.pos, change.drops);
            // `AbstractFurnaceBlockEntity.preRemoveSideEffects`
            // (:452-460): the stored recipesUsed experience pops as
            // experience orbs at the block centre, split into
            // `getExperienceValue` buckets (`awardWithDirection`).
            if change.xp > 0 {
                let centre = outcome.pos.map(|v| f64::from(v) + 0.5);
                for value in crate::furnace::xp_split(change.xp) {
                    self.sim_spawn_experience_orb(centre, value, 1, 0, false, None);
                }
            }
        }
        if ok
            && let Some(xp) = outcome.xp
            && xp > 0
        {
            // `DropExperienceBlock.spawnAfterBreak` -> `Block.popExperience`
            // (:433-438): the rolled amount spawns as split-bucket orbs at
            // the block centre.
            let centre = outcome.pos.map(|v| f64::from(v) + 0.5);
            for value in crate::furnace::xp_split(xp) {
                self.sim_spawn_experience_orb(centre, value, 1, 0, false, None);
            }
        }
        if ok {
            for (pos, stack, reservation) in outcome.extra_drops {
                self.item_spawn(
                    stack,
                    pos.map(|v| f64::from(v) + 0.5),
                    [0., 0.2, 0.],
                    Duration::from_millis(500),
                    reservation,
                );
            }
            if let (Some(id), Some(hand)) = (recipient, outcome.hand_swing) {
                self.broadcast_critical(id, vec![smolmc_protocol_777::pvp::swing(id, hand)], true);
            }
            if let Some((sound, pos)) = outcome.block_sound {
                let mut seed = [0; 8];
                let _ = openssl::rand::rand_bytes(&mut seed);
                let packets: Arc<[Vec<u8>]> = Arc::from([smolmc_protocol_777::pvp::block_sound(
                    sound,
                    pos,
                    i64::from_be_bytes(seed),
                    1.0,
                )]);
                let center = pos.map(|coord| f64::from(coord) + 0.5);
                let at = Instant::now();
                let recipients: Vec<_> = self
                    .members
                    .iter()
                    .filter(|(_, member)| {
                        let pose = member.pending.lock().unwrap().latest;
                        pose.ready
                            && (0..3)
                                .map(|i| (pose.state.position[i] - center[i]).powi(2))
                                .sum::<f64>()
                                < 256.
                    })
                    .map(|(&id, _)| id)
                    .collect();
                for viewer in recipients {
                    self.critical(
                        viewer,
                        gameplay::Delivery::Packets {
                            entity: None,
                            packets: Arc::clone(&packets),
                            at,
                        },
                    );
                }
            }
            for pos in outcome.trigger_gravity {
                self.sim.queue_gravity(pos);
            }
            if let Some((pos, owner)) = outcome.spawn_tnt {
                let now = Instant::now();
                self.sim_spawn_tnt(pos, 80, false, owner, now);
            }
            if let Some((center, dmg_type)) = outcome.anchor_boom
                && let Some(ctx) = self.world_ctx()
            {
                // `RespawnAnchorBlock.explode`: entityless power-5.0
                // explosion at the block centre, `badRespawnPointExplosion`.
                self.sim_explode_center(
                    center,
                    5.0,
                    true,
                    &ctx,
                    Instant::now(),
                    Some(dmg_type),
                    None,
                );
            }
            if !outcome.notify_fluids.is_empty()
                && let Some(terrain) = self
                    .members
                    .values()
                    .find_map(|m| m.game.as_ref())
                    .and_then(|g| {
                        let mut g = g.lock().unwrap();
                        g.refresh_terrain();
                        g.terrain.clone()
                    })
            {
                self.fluids
                    .notify_neighbors_from(&outcome.notify_fluids, &terrain, Instant::now());
            }
        }
        if let Some(id) = recipient {
            self.inventory_sync(id);
        }
    }
    pub(super) fn item_tick(&mut self, now: Instant) {
        let occupied = !self.members.is_empty();
        let geometry = self
            .members
            .values()
            .find_map(|m| m.game.as_ref())
            .and_then(|g| {
                let mut g = g.lock().unwrap();
                g.refresh_terrain();
                g.terrain.clone()
            });
        let mut changed = HashSet::new();
        let mut ids: Vec<_> = self.drops.entities.keys().copied().collect();
        // `entityTickList` processes in insertion order; the item ids come
        // from a monotone counter, so sorting reproduces the spawn order
        // (HashMap order would let a later-summoned item tick first).
        ids.sort_unstable();
        for id in ids {
            let Some(item) = self.drops.entities.get_mut(&id) else {
                continue;
            };
            // `Entity.commonTick` increments `tickCount` before
            // `ItemEntity.tick`, so a resting item first checks the merge
            // cadence on its 40th tick.
            item.tick_count += 1;
            // `ItemEntity.tick` 124-126: `pickupDelay > 0 && pickupDelay !=
            // 32767` decrements once per item tick, before the player's
            // touch in the same tick.
            if item.pickup_delay > 0 && item.pickup_delay != 32767 {
                item.pickup_delay -= 1;
            }
            // `ItemEntity.tick` lifetime is TICK-driven (`age >= 6000`,
            // handled below once a member exists). The wall-clock `expires`
            // lane only governs the member-less case, where the age lane is
            // skipped — racing it against the age lane made items vanish one
            // harness tick early (the paused-clock mapping drifts).
            if (item.age != -32768 && !occupied && now >= item.expires) || item.position[1] < -128.
            {
                self.item_remove(id);
                continue;
            }
            if !occupied {
                continue;
            }
            let old = item.position;
            let moved;
            {
                let was_moving = item.velocity != [0.; 3];
                step(item, geometry.as_ref());
                let new = item.position;
                moved = cell(old) != cell(new);
                if moved {
                    remove_index(&mut self.drops.cells, cell(old), id);
                    self.drops.cells.entry(cell(new)).or_default().insert(id);
                }
                if was_moving || old != new {
                    self.item_publish(id, true);
                }
            }
            // `Entity.baseTick`: a burning item takes `onFire` 1 when
            // `remainingFireTicks % 20 == 0` (checked before the decrement;
            // fire-block ignition refreshes to 160 every tick, so an item
            // in fire burns from its second tick). Then
            // `BaseFireBlock.entityInside` 127-133: ignite (160 ticks) +
            // `hurt(inFire)` (fire 1, soul fire 2); `CactusBlock.entityInside`
            // 127-129: `hurt(cactus, 1)` every tick (not fire: netherite is
            // not resistant).
            if let Some(item) = self.drops.entities.get(&id) {
                let burning = item.fire_ticks;
                let pos = item.position;
                if burning > 0 && burning % 20 == 0 {
                    self.item_hurt(id, 1.0, "minecraft:on_fire");
                }
                if let Some(item) = self.drops.entities.get_mut(&id) {
                    item.fire_ticks = burning.saturating_sub(1);
                }
                if let Some(terrain) = geometry.as_ref() {
                    let c = [
                        pos[0].floor() as i32,
                        pos[1].floor() as i32,
                        pos[2].floor() as i32,
                    ];
                    let mat = terrain.block(c);
                    let fire = Material::parse("minecraft:fire", None);
                    let soul_fire = Material::parse("minecraft:soul_fire", None);
                    let cactus = Material::parse("minecraft:cactus", None);
                    if fire.is_some_and(|f| mat == f) {
                        self.item_hurt(id, 1.0, "minecraft:in_fire");
                        if let Some(item) = self.drops.entities.get_mut(&id) {
                            item.fire_ticks = 160;
                        }
                    } else if soul_fire.is_some_and(|f| mat == f) {
                        self.item_hurt(id, 2.0, "minecraft:in_fire");
                        if let Some(item) = self.drops.entities.get_mut(&id) {
                            item.fire_ticks = 160;
                        }
                    } else if cactus.is_some_and(|f| mat == f) {
                        self.item_hurt(id, 1.0, "minecraft:cactus");
                    }
                }
            }
            if !self.drops.entities.contains_key(&id) {
                continue;
            }
            // `ItemEntity.tick` 172-177: the merge check runs on
            // `tickCount % (moved ? 2 : 40) == 0` while the stack is
            // mergable — after the move, before the age handling.
            self.item_merge_inner(id, &mut changed, moved);
            if self.drops.entities.contains_key(&id) {
                // `ItemEntity.tick` 179-181: `age != -32768` -> `++age`;
                // `age >= 6000` discards in the same tick (checked after
                // the increment). The `-32768` sentinel neither ages nor
                // despawns.
                let item = self.drops.entities.get_mut(&id).unwrap();
                if item.age != -32768 {
                    item.age += 1;
                    if item.age >= 6000 {
                        self.item_remove(id);
                        continue;
                    }
                }
                self.item_pickup(id, now);
            }
        }
        for id in changed {
            if self.drops.entities.contains_key(&id) {
                self.item_publish(id, false);
            }
        }
    }
    #[cfg(test)]
    fn item_merge(&mut self, id: i32) {
        let mut changed = HashSet::new();
        self.item_merge_inner(id, &mut changed, false);
        for id in changed {
            self.item_publish(id, false);
        }
    }
    /// `ItemEntity` merge: the `tick` 172-177 cadence gates
    /// `mergeWithNeighbours` 218-237 (strict `inflate(0.5, 0, 0.5)` box),
    /// `tryToMerge` 245-257 (Owner equality, same item + components, sum
    /// fits) and `merge` 277-285 (survivor takes `max(pickupDelay)` and
    /// `min(age)`; the smaller stack moves into the larger, equal counts
    /// move `this` into `other`).
    fn item_merge_inner(&mut self, id: i32, changed: &mut HashSet<i32>, moved: bool) {
        let Some(item) = self.drops.entities.get(&id) else {
            return;
        };
        // `tick` 172-177: `rate = moved ? 2 : 40`; the check runs on
        // `tickCount % rate == 0` while the ticking stack is mergable.
        let rate = if moved { 2 } else { 40 };
        if item.tick_count % rate != 0 || !item_is_mergable(item) {
            return;
        }
        let position = item.position;
        let owner = item.owner;
        let stack = item.stack;
        let retained = item._reservation.retained.is_some();
        let candidates: Vec<_> = nearby(position)
            .filter_map(|c| self.drops.cells.get(&c))
            .flatten()
            .copied()
            .filter(|&i| i > id)
            .take(128)
            .collect();
        for other in candidates {
            let Some(b) = self.drops.entities.get(&other) else {
                continue;
            };
            // The search box is strict (`AABB.intersects`): |dx|, |dz| <
            // 0.75, |dy| < 0.25; the candidate must be mergable too.
            if !item_is_mergable(b)
                || (position[0] - b.position[0]).abs() >= 0.75
                || (position[2] - b.position[2]).abs() >= 0.75
                || (position[1] - b.position[1]).abs() >= 0.25
            {
                continue;
            }
            // `tryToMerge` 245-257: Owner equality, `isSameItemSameComponents`,
            // the sum fitting the max stack; container-retained drops never
            // mix with world drops.
            if b.owner != owner
                || !stack.compatible(b.stack)
                || retained != b._reservation.retained.is_some()
                || u16::from(stack.count()) + u16::from(b.stack.count())
                    > u16::from(stack.max_count())
            {
                continue;
            }
            // `merge` 277-285: the smaller stack moves into the larger
            // (equal counts: `this` moves into `other`). Copy the
            // candidate's values first: the mutable survivor borrow below
            // conflicts with the immutable candidate borrow.
            let (b_count, b_pickup, b_expires, b_delay, b_age) =
                (b.stack.count(), b.pickup, b.expires, b.pickup_delay, b.age);
            let survivor = if stack.count() > b_count { id } else { other };
            let absorbed = if survivor == id { other } else { id };
            let s = self.drops.entities.get_mut(&survivor).unwrap();
            s.stack = s.stack.with_count(stack.count() + b_count);
            s.pickup = s.pickup.max(b_pickup);
            s.expires = s.expires.max(b_expires);
            s.pickup_delay = s.pickup_delay.max(b_delay);
            s.age = s.age.min(b_age);
            self.item_remove(absorbed);
            changed.insert(survivor);
            break;
        }
    }
    fn item_pickup(&mut self, id: i32, now: Instant) {
        let Some(item) = self.drops.entities.get(&id) else {
            return;
        };
        // `ItemEntity.playerTouch` 356-374: pickup needs `pickupDelay == 0`
        // (`tick` 124-126 counts it down; 32767 never does).
        if item.pickup_delay > 0 {
            return;
        }
        if now < item.pickup {
            return;
        }
        let owner = item.owner;
        let position = item.position;
        let candidates: Vec<_> = nearby(position)
            .filter_map(|c| self.occupants.get(&c))
            .flatten()
            .copied()
            .collect();
        for player in candidates {
            let pose = self.members[&player].pending.lock().unwrap().latest;
            if !pose.ready
                || (position[0] - pose.state.position[0]).abs() > 1.425
                || (position[2] - pose.state.position[2]).abs() > 1.425
                || position[1] + 0.25 < pose.state.position[1] - 0.5
                || position[1]
                    > pose.state.position[1] + if pose.state.crouching { 2.0 } else { 2.3 }
            {
                continue;
            }
            let Some(shared) = self.members[&player].game.clone() else {
                continue;
            };
            let mut game = shared.lock().unwrap();
            if !game.item_active
                || game.dead
                || game.pending_block
                || game.item_config.policy == gameplay::InventoryPolicy::ArenaKit
            {
                continue;
            }
            // `Player.aiStep` 459-484: only while `getHealth() > 0 &&
            // !isSpectator()`; creative has no other game-mode gate.
            if game.mode == 3 {
                continue;
            }
            // `playerTouch` 356-374: `Owner` (target) is exclusive — a
            // differing player UUID is refused even when the owner is far
            // away; `Thrower` is never consulted.
            if owner.is_some_and(|o| o != self.members[&player].profile.uuid) {
                continue;
            }
            let equipment = game.inventory.equipment(player);
            let item = self.drops.entities.get_mut(&id).unwrap();
            let picked_id = item.stack.id();
            let before = item.stack.count();
            item.stack = game.inventory.insert(item.stack);
            let got = before - item.stack.count();
            let empty = item.stack == Item::Empty;
            let equip_changed = equipment != game.inventory.equipment(player);
            // `ItemEntity.playerTouch` -> `Player` advancements
            // (`CriteriaTriggers.INVENTORY_CHANGED`): an actual pickup
            // (got > 0) unlocks every display listing the item as an
            // ingredient (`advancement/recipes/*`), with the per-entry
            // `showNotification` flags and `replace = false`.
            let unlocked: Vec<u16> = if got > 0 {
                crate::crafting::unlocked_by(picked_id)
                    .into_iter()
                    .filter(|&display| game.recipe_book.unlock(display))
                    .collect()
            } else {
                Vec::new()
            };
            drop(game);
            if !unlocked.is_empty() {
                self.item_packets
                    .entry(player)
                    .or_default()
                    .push(crate::crafting::book_add(&unlocked));
            }
            if got == 0 {
                continue;
            }
            // `Inventory.add` 247-283 returns false when the stack only
            // partly fits: the entity's stack shrank in place (above), but
            // `playerTouch` skips `take` — no TakeItemEntity, no DATA_ITEM
            // re-send, the entity stays.
            if !empty {
                continue;
            }
            let recipients = self.drops.entities[&id].viewers.clone();
            for v in recipients {
                self.item_packets
                    .entry(v)
                    .or_default()
                    .push(wire::take(id, player, got));
            }
            self.item_dirty.insert(player);
            if equip_changed {
                self.item_equipment.insert(player);
            }
            self.item_remove(id);
            break;
        }
    }
    /// `ItemEntity.hurtServer` 303-321: `health -= damage` (int health,
    /// default 5); destroyed at `health <= 0`. Refused when the stack's
    /// `damage_resistant` component — or the item definition's
    /// `fireResistant` default — rejects the damage type (`canBeHurtBy`).
    pub(super) fn item_hurt(&mut self, id: i32, amount: f32, dtype: &str) {
        let Some(item) = self.drops.entities.get(&id) else {
            return;
        };
        let stack = item.stack;
        let health = item.health;
        if !crate::damage::can_be_hurt_by(stack, crate::damage::id(dtype).unwrap_or(0)) {
            return;
        }
        let hurt = (health as f32 - amount) as i32;
        let item = self.drops.entities.get_mut(&id).unwrap();
        item.health = hurt;
        if hurt <= 0 {
            self.item_remove(id);
        }
    }
}
fn fluid_current(terrain: &TerrainSnapshot, position: [f64; 3]) -> [f64; 3] {
    let cell = position.map(|n| n.floor() as i32);
    let Some((lava, surface)) = gameplay::fluid_surface(terrain, cell) else {
        return [0.0; 3];
    };
    if surface <= position[1] {
        return [0.0; 3];
    }
    let material = terrain.block(cell);
    let level = material
        .water_level()
        .or_else(|| material.lava_level())
        .unwrap_or(0);
    let height = |level: u8| f64::from(if level >= 8 { 8 } else { 8 - level }) / 9.0;
    let own_height = height(level);
    let fluid_level = |pos| {
        let neighbor = terrain.block(pos);
        if lava {
            neighbor.lava_level()
        } else {
            neighbor
                .water_level()
                .or_else(|| (neighbor.has_fluid_state() && !neighbor.is_lava()).then_some(0))
        }
    };
    let mut flow = [0.0, 0.0, 0.0];
    let mut ledge = false;
    for [dx, dz] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
        let next = [cell[0] + dx, cell[1], cell[2] + dz];
        let neighbor = terrain.block(next);
        let difference = if let Some(level) = fluid_level(next) {
            own_height - height(level)
        } else if !neighbor.has_fluid_state() && neighbor.info().boxes.is_empty() {
            fluid_level([next[0], next[1] - 1, next[2]])
                .map_or(0.0, |level| own_height + 8.0 / 9.0 - height(level))
        } else {
            ledge |= neighbor.solid() || terrain.block([next[0], next[1] + 1, next[2]]).solid();
            0.0
        };
        flow[0] += f64::from(dx) * difference;
        flow[2] += f64::from(dz) * difference;
    }
    let horizontal = flow[0].hypot(flow[2]);
    if horizontal > 0.0 {
        flow[0] /= horizontal;
        flow[2] /= horizontal;
    }
    if level == 8 && ledge {
        flow[1] = -6.0;
    }
    let length = flow[0].hypot(flow[2]).hypot(flow[1]);
    if length <= 1e-6 {
        return [0.0; 3];
    }
    let scale = if lava { 0.0045 } else { 0.014 };
    flow.map(|n| n * scale / length)
}

/// `ItemEntity.isMergable` 239-243: alive, not the never-pickup sentinel,
/// not the unlimited-lifetime sentinel, not past the lifetime, and the
/// stack has room.
fn item_is_mergable(item: &DropItem) -> bool {
    item.pickup_delay != 32767
        && item.age != -32768
        && item.age < 6000
        && item.stack.count() < item.stack.max_count()
}
/// `ItemEntity.hurtServer` 303-321 lives in the `InstanceDir` impl below.
fn step(item: &mut DropItem, terrain: Option<&TerrainSnapshot>) {
    let [water, lava] = terrain.map_or([0.0; 2], |terrain| {
        gameplay::fluid_depths(terrain, item.position, 0.125, 0.25)
    });
    let drag = if water > 0.1 {
        Some(f64::from(0.99_f32))
    } else if lava > 0.1 {
        Some(f64::from(0.95_f32))
    } else {
        None
    };
    if let Some(drag) = drag {
        item.velocity[0] *= drag;
        item.velocity[2] *= drag;
        if item.velocity[1] < 0.06 {
            item.velocity[1] += 0.0005;
        }
    } else if !item.no_gravity {
        item.velocity[1] -= 0.04;
    }
    let b = Aabb {
        min: [
            item.position[0] - 0.125,
            item.position[1],
            item.position[2] - 0.125,
        ],
        max: [
            item.position[0] + 0.125,
            item.position[1] + 0.25,
            item.position[2] + 0.125,
        ],
    };
    let result = smolmc_world::collision::resolve_box(b, item.velocity, false, |p| {
        terrain.map_or_else(|| smolmc_world::VirtualStone.block(p[1]), |t| t.block(p))
    });
    let Some(r) = result else {
        item.velocity = [0.; 3];
        return;
    };
    for axis in 0..3 {
        item.position[axis] += r.delta[axis];
        if (r.delta[axis] - item.velocity[axis]).abs() > 1e-7 {
            item.velocity[axis] = 0.;
        }
    }
    let friction = if r.grounded {
        // `Entity.move` ground friction: `(double)(0.98F * friction)`
        // with the block's friction — the default 0.6, ice and packed
        // ice 0.98, blue ice 0.989.
        let p = [
            item.position[0].floor() as i32,
            (item.position[1] - 1e-3).floor() as i32,
            item.position[2].floor() as i32,
        ];
        let mat = terrain.map_or(Material::Air, |t| t.block(p));
        0.98_f64 * block_friction(mat)
    } else {
        0.98_f32 as f64
    };
    item.velocity[0] *= friction;
    item.velocity[2] *= friction;
    item.velocity[1] *= 0.98_f32 as f64;
    if let Some(terrain) = terrain
        && (water > 0.0 || lava > 0.0)
    {
        let current = fluid_current(terrain, item.position);
        item.velocity = std::array::from_fn(|i| item.velocity[i] + current[i]);
    }
    // Resting rule: a grounded horizontal axis at `v² <= 1e-7` stops
    // (the trajectory contract; sliding further would overshoot the
    // resting position beyond 1/4096).
    if r.grounded {
        if item.velocity[0] * item.velocity[0] <= 1e-7 {
            item.velocity[0] = 0.;
        }
        if item.velocity[2] * item.velocity[2] <= 1e-7 {
            item.velocity[2] = 0.;
        }
    }
}

/// Vanilla block friction for grounded horizontal movement (the slide
/// contract pins `f = (double)(0.98F * friction)`: default 0.6, ice
/// and packed ice 0.98, blue ice 0.989). LIMIT: slime/honey not in
/// scope.
fn block_friction(mat: Material) -> f64 {
    let ice = Material::parse("minecraft:ice", None);
    let packed = Material::parse("minecraft:packed_ice", None);
    let blue = Material::parse("minecraft:blue_ice", None);
    if ice.is_some_and(|m| mat == m) || packed.is_some_and(|m| mat == m) {
        0.98
    } else if blue.is_some_and(|m| mat == m) {
        0.989
    } else {
        0.6
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn block(n: u8) -> Item {
        Item::named("minecraft:cobblestone", n).unwrap()
    }

    #[tokio::test]
    async fn submerged_drop_rises_without_lateral_drift_in_still_water() {
        let terrain = crate::m1d_probe::terrain_with_edits(vec![
            ([8, 64, 8], Material::water(0)),
            ([8, 65, 8], Material::water(0)),
        ])
        .await;
        let (mut dir, _, _) = fixture();
        let reservation = dir.reserve_item(gameplay::ItemConfig::default()).unwrap();
        let start = [8.5, 64.15, 8.5];
        dir.item_spawn(
            Item::IronPickaxe,
            start,
            [0.0; 3],
            Duration::from_secs(2),
            reservation,
        );
        let item = dir.drops.entities.values_mut().next().unwrap();
        for _ in 0..100 {
            step(item, Some(&terrain));
        }
        assert_eq!([item.position[0], item.position[2]], [start[0], start[2]]);
        assert!(item.position[1] > 65.0 && item.position[1] < 66.0);
    }

    #[test]
    fn furnace_drop_budget_reserves_every_stack_or_releases_all() {
        let (index, _, _) = fixture();
        let mut config = gameplay::ItemConfig {
            per_world: 1,
            ..Default::default()
        };
        assert!(
            index
                .reserve_container_drops(
                    config,
                    Item::Furnace,
                    [block(1), Item::Empty, Item::Empty]
                )
                .is_none()
        );
        assert_eq!(index.drops.count.load(Relaxed), 0);
        assert!(!index.drops.keeps_instance());
        config.per_world = 2;
        let reserved = index
            .reserve_container_drops(config, Item::Furnace, [block(1), Item::Empty, Item::Empty])
            .unwrap();
        assert_eq!(reserved.len(), 2);
        assert!(index.drops.keeps_instance());
        drop(reserved);
        assert!(!index.drops.keeps_instance());
    }
    fn fixture() -> (InstanceDir, gameplay::Shared, Inbox) {
        let mut d = InstanceDir::new(Arc::default());
        let mut g = gameplay::State::new(Instant::now(), [8., 64., 8.]);
        g.item_config.policy = gameplay::InventoryPolicy::ItemsKeep;
        g.inventory.slots.fill(Item::Empty);
        let game = Arc::new(SlotMutex::new(g));
        let mut view = ChunkView::default();
        while let Some(c) = view.next_missing() {
            view.insert(c);
        }
        let pose = Replica {
            state: EntitySnapshot {
                position: [8., 64., 8.],
                rotation: [0.; 2],
                on_ground: true,
                crouching: false,
                sprinting: false,
            },
            view,
            ready: true,
            version: 0,
            at: Instant::now(),
        };
        let inbox = d
            .join_with_game(
                1,
                1,
                Arc::new(Profile {
                    uuid: [1; 16],
                    name: "Items".into(),
                    properties: vec![],
                }),
                pending(pose),
                Some(game.clone()),
            )
            .unwrap();
        (d, game, inbox)
    }
    fn spawn(d: &mut InstanceDir, stack: Item, p: [f64; 3], delay: Duration) -> i32 {
        let r = d.reserve_item(gameplay::ItemConfig::default()).unwrap();
        d.item_spawn(stack, p, [0., 0.2, 0.], delay, r);
        *d.drops.entities.keys().max().unwrap()
    }
    #[test]
    fn grounded_loot_rules_require_harvest_tools_and_preserve_colors() {
        for (name, tool, drop) in [
            ("stone", Item::IronPickaxe, "cobblestone"),
            ("stone", Item::IronSword, "air"),
            ("dirt", Item::Empty, "dirt"),
            ("oak_planks", Item::Empty, "oak_planks"),
            ("red_wool", Item::IronSword, "red_wool"),
            ("bedrock", Item::IronPickaxe, "air"),
        ] {
            let material = Material::parse(&format!("minecraft:{name}"), None).unwrap();
            let got = loot(material, tool);
            if drop == "air" {
                assert_eq!(got, Item::Empty);
            } else {
                assert_eq!(got, Item::named(&format!("minecraft:{drop}"), 1).unwrap());
            }
        }
        let worn = Item::new(1047, 1, 249).unwrap();
        assert_eq!(loot(Material::Stone, worn), block(1));
        assert_eq!(
            gameplay::mining_progress(
                Material::Stone,
                worn,
                true,
                &crate::effects::ActiveEffects::default(),
                // EXT-6f F12: unwired = disabled identity (P3).
                None
            ),
            gameplay::mining_progress(
                Material::Stone,
                Item::IronPickaxe,
                true,
                &crate::effects::ActiveEffects::default(),
                None
            )
        );
    }
    #[test]
    fn delay_partial_full_duplicate_and_competing_pickups_conserve_stacks() {
        let (mut d, g, _inbox) = fixture();
        let now = Instant::now();
        let id = spawn(&mut d, block(8), [8., 64., 8.], Duration::from_secs(1));
        {
            let mut g = g.lock().unwrap();
            g.inventory.slots[9..45].fill(block(64));
            g.inventory.slots[36] = block(61);
        }
        d.item_pickup(id, now);
        assert_eq!(d.drops.entities[&id].stack.count(), 8);
        d.item_pickup(id, now + Duration::from_secs(2));
        assert_eq!(d.drops.entities[&id].stack.count(), 5);
        assert_eq!(g.lock().unwrap().inventory.main().count(), 64);
        d.item_pickup(id, now + Duration::from_secs(2));
        assert_eq!(d.drops.entities[&id].stack.count(), 5);
        let p = *d.members[&1].state.borrow();
        let mut other = gameplay::State::new(now, [8., 64., 8.]);
        other.item_config.policy = gameplay::InventoryPolicy::ItemsKeep;
        other.inventory.slots.fill(Item::Empty);
        let other = Arc::new(SlotMutex::new(other));
        let _other_inbox = d
            .join_with_game(
                2,
                2,
                Arc::new(Profile {
                    uuid: [2; 16],
                    name: "Other".into(),
                    properties: vec![],
                }),
                pending(p),
                Some(other.clone()),
            )
            .unwrap();
        d.item_pickup(id, now + Duration::from_secs(2));
        assert!(!d.drops.entities.contains_key(&id));
        assert_eq!(other.lock().unwrap().inventory.main().count(), 5);
        assert_eq!(d.drops.count.load(Relaxed), 0);
    }
    #[test]
    fn item_motion_merging_component_identity_lifetime_and_budget_cleanup() {
        let (mut d, _g, _inbox) = fixture();
        let id = spawn(&mut d, block(20), [12., 66., 8.], Duration::from_secs(10));
        let second = spawn(&mut d, block(30), [12., 66., 8.], Duration::from_secs(20));
        d.item_merge(id);
        assert_eq!(d.drops.entities.len(), 1);
        assert!(!d.drops.entities.contains_key(&second));
        assert_eq!(d.drops.entities[&id].stack.count(), 50);
        assert_eq!(d.drops.count.load(Relaxed), 1);
        let first = d.drops.entities[&id].position;
        d.item_tick(Instant::now());
        assert_ne!(d.drops.entities[&id].position, first);
        for _ in 0..80 {
            d.item_tick(Instant::now());
        }
        assert!((d.drops.entities[&id].position[1] - 64.).abs() < 1e-8);
        d.item_tick(Instant::now() + Duration::from_secs(301));
        assert!(d.drops.entities.is_empty());
        assert_eq!(d.item_count.load(Relaxed), 0);
        let config = gameplay::ItemConfig {
            per_world: 1,
            shared: 1,
            ..Default::default()
        };
        let r = d.reserve_item(config).unwrap();
        assert!(d.reserve_item(config).is_none());
        drop(r);
        assert!(d.reserve_item(config).is_some());
    }
    #[test]
    fn failed_and_duplicate_terrain_completions_have_no_loot_or_durability_effect() {
        let (mut d, g, _inbox) = fixture();
        g.lock().unwrap().inventory.slots[36] = Item::IronPickaxe;
        for ok in [false, true] {
            g.lock().unwrap().pending_block = true;
            let r = d.reserve_item(gameplay::ItemConfig::default()).unwrap();
            d.block_complete(
                1,
                ok,
                Outcome {
                    pos: [10, 64, 8],
                    loot: block(1),
                    cost: 1,
                    consume: None,
                    reservation: Some(r),
                    ..Default::default()
                },
            );
            assert_eq!(g.lock().unwrap().inventory.main().damage(), u16::from(ok));
            assert_eq!(d.drops.entities.len(), usize::from(ok));
        }
        d.block_complete(
            1,
            true,
            Outcome {
                pos: [10, 64, 8],
                loot: block(1),
                cost: 1,
                consume: None,
                reservation: None,
                ..Default::default()
            },
        );
        assert_eq!(g.lock().unwrap().inventory.main().damage(), 1);
    }
    #[test]
    fn disconnect_during_commit_cannot_refresh_a_tool_or_lose_its_receipt() {
        for ok in [false, true] {
            let (_, g, _inbox) = fixture();
            g.lock().unwrap().inventory.slots[36] = Item::new(1047, 1, 17).unwrap();
            let accounts = crate::inventory::Accounts::default();
            let lease =
                crate::inventory::AccountLease::attach(accounts.clone(), [7; 16], g.clone())
                    .unwrap();
            {
                let mut game = g.lock().unwrap();
                game.pending_block = true;
                game.pending_commit = true;
            }
            drop(lease);
            let fresh = Arc::new(SlotMutex::new(gameplay::State::new(
                Instant::now(),
                [8., 64., 8.],
            )));
            assert!(
                crate::inventory::AccountLease::attach(accounts.clone(), [7; 16], fresh.clone())
                    .is_err()
            );
            let mut outcome = Outcome {
                pos: [10, 64, 8],
                loot: Item::Empty,
                cost: 1,
                consume: None,
                reservation: None,
                ..Default::default()
            };
            assert!(complete_inventory(&g, ok, &mut outcome));
            assert!(!complete_inventory(&g, ok, &mut outcome));
            let _lease =
                crate::inventory::AccountLease::attach(accounts, [7; 16], fresh.clone()).unwrap();
            assert_eq!(
                fresh.lock().unwrap().inventory.main().damage(),
                17 + u16::from(ok)
            );
        }
    }
    #[test]
    fn concurrent_disconnect_and_commit_preserve_the_final_inventory() {
        for i in 0..128 {
            let (_, game, _inbox) = fixture();
            game.lock().unwrap().inventory.slots[36] = Item::new(1047, 1, 17).unwrap();
            let accounts = crate::inventory::Accounts::default();
            let lease =
                crate::inventory::AccountLease::attach(accounts.clone(), [7; 16], game.clone())
                    .unwrap();
            {
                let mut g = game.lock().unwrap();
                g.pending_block = true;
                g.pending_commit = true;
            }
            let barrier = std::sync::Barrier::new(2);
            let ok = i % 2 == 0;
            std::thread::scope(|scope| {
                let barrier = &barrier;
                scope.spawn(move || {
                    barrier.wait();
                    drop(lease);
                });
                let game = &game;
                scope.spawn(move || {
                    barrier.wait();
                    assert!(complete_inventory(
                        game,
                        ok,
                        &mut Outcome {
                            pos: [10, 64, 8],
                            loot: Item::Empty,
                            cost: 1,
                            consume: None,
                            reservation: None,
                            ..Default::default()
                        }
                    ));
                });
            });
            let fresh = Arc::new(SlotMutex::new(gameplay::State::new(
                Instant::now(),
                [8., 64., 8.],
            )));
            let _lease =
                crate::inventory::AccountLease::attach(accounts, [7; 16], fresh.clone()).unwrap();
            assert_eq!(
                fresh.lock().unwrap().inventory.main().damage(),
                17 + u16::from(ok)
            );
        }
    }
    #[test]
    fn independent_directories_isolate_items_and_shed_overflow_without_closing() {
        let (mut a, _ga, mut inbox) = fixture();
        let (mut b, gb, _ib) = fixture();
        spawn(&mut a, block(1), [8., 64., 8.], Duration::ZERO);
        b.item_tick(Instant::now());
        assert_eq!(gb.lock().unwrap().inventory.main(), Item::Empty);
        a.item_tick(Instant::now());
        assert!(a.drops.entities.is_empty());
        assert!(b.drops.entities.is_empty());
        for _ in 0..=gameplay::QUEUE {
            a.critical(1, gameplay::Delivery::packets(None, vec![vec![1]]));
        }
        // Approved D4 contract (option B), critical-delivery half: overflow
        // SHEDS — the session stays alive, the shed is counted, and the
        // inbox is NOT closed (the replaced fail-closed test encoded the
        // prototype's by-design delta as a failure). The rate-limiter half of
        // the contract — bounded consecutive-window sheds, then escalation to
        // a vanilla-reason kick — is asserted in lib.rs by
        // `rate_window_sheds_the_257th_packet_and_resumes_after_window_reset`,
        // `rate_window_escalates_to_kick_after_n_consecutive_shed_windows`,
        // and `rate_kick_carries_vanilla_reason_key`.
        assert!(!*inbox.closed.borrow_and_update());
        assert_eq!(a.metrics.slow_viewers.load(Relaxed), 0);
        assert_eq!(a.metrics.critical_shed.load(Relaxed), 1);
        // Directory isolation preserved: the untouched directory sheds nothing.
        assert_eq!(b.metrics.critical_shed.load(Relaxed), 0);
    }
    #[test]
    fn reliable_payload_leases_bound_readers_and_release_shared_charges() {
        let local = Arc::new(AtomicUsize::new(0));
        let shared = Arc::new(AtomicUsize::new(0));
        let a = gameplay::PacketCharge::reserve(local.clone(), shared.clone(), 64 * 1024).unwrap();
        let b = gameplay::PacketCharge::reserve(local.clone(), shared.clone(), 64 * 1024).unwrap();
        assert!(gameplay::PacketCharge::reserve(local.clone(), shared.clone(), 1).is_none());
        drop(a);
        drop(b);
        assert_eq!(local.load(Relaxed), 0);
        assert_eq!(shared.load(Relaxed), 0);
        let mut leases = Vec::new();
        for _ in 0..128 {
            leases.push(
                gameplay::PacketCharge::reserve(
                    Arc::new(AtomicUsize::new(0)),
                    shared.clone(),
                    64 * 1024,
                )
                .unwrap(),
            );
        }
        assert!(
            gameplay::PacketCharge::reserve(Arc::new(AtomicUsize::new(0)), shared.clone(), 1)
                .is_none()
        );
        assert_eq!(shared.load(Relaxed), 8 * 1024 * 1024);
        drop(leases);
        assert_eq!(shared.load(Relaxed), 0);
    }
    #[test]
    fn rapid_item_pile_batches_are_bounded_and_last_leave_releases_every_reservation() {
        let (mut d, _g, mut inbox) = fixture();
        for n in 0..1000 {
            spawn(
                &mut d,
                block(64),
                [8. + (n % 16) as f64 / 32., 68., 8.],
                Duration::from_secs(10),
            );
        }
        assert_eq!(d.drops.count.load(Relaxed), 1000);
        assert_eq!(d.members[&1].item_visible.len(), 256);
        d.flush_items(WorldId(1));
        let rx = inbox.critical.as_mut().unwrap();
        assert_eq!(rx.len(), 1);
        assert!(!*inbox.closed.borrow());
        rx.try_recv().unwrap();
        d.item_tick(Instant::now());
        d.flush_items(WorldId(1));
        assert_eq!(rx.len(), 1);
        assert!(!*inbox.closed.borrow());
        let count = Arc::clone(&d.item_count);
        d.leave(1, 1);
        drop(d);
        assert_eq!(count.load(Relaxed), 0);
    }
    #[test]
    fn armored_sixteen_player_sweep_fits_existing_critical_queues() {
        let (mut d, source, first) = fixture();
        let now = Instant::now();
        source.lock().unwrap().mark_client_loaded(now);
        let pose = *d.members[&1].state.borrow();
        let mut inboxes = vec![first];
        for id in 2..=16 {
            let mut g = gameplay::State::new(now, pose.state.position);
            g.mark_client_loaded(now);
            g.item_config.policy = gameplay::InventoryPolicy::ItemsKeep;
            for (slot, part) in [
                (5, "helmet"),
                (6, "chestplate"),
                (7, "leggings"),
                (8, "boots"),
            ] {
                g.inventory.slots[slot] =
                    Item::named(&format!("minecraft:iron_{part}"), 1).unwrap();
            }
            inboxes.push(
                d.join_with_game(
                    id,
                    id as u64,
                    Arc::new(Profile {
                        uuid: [id as u8; 16],
                        name: format!("Armor{id}"),
                        properties: vec![],
                    }),
                    pending(pose),
                    Some(Arc::new(SlotMutex::new(g))),
                )
                .unwrap(),
            );
        }
        source.lock().unwrap().inventory.slots[36] = Item::IronSword;
        d.critical_batch.replace(Some(HashMap::new()));
        d.action(
            1,
            pvp::Action::Attack(2),
            ActionSource {
                state: pose.state,
                ready: true,
            },
            0,
        );
        d.flush_critical_batch();
        assert_eq!(d.metrics.combat_hits.load(Relaxed), 15);
        assert_eq!(source.lock().unwrap().inventory.main().damage(), 1);
        for inbox in inboxes {
            assert!(!*inbox.closed.borrow());
            assert!(inbox.critical.as_ref().unwrap().len() <= gameplay::QUEUE);
        }
        assert_eq!(d.metrics.slow_viewers.load(Relaxed), 0);
    }
    #[test]
    #[ignore = "explicit short item memory/processing profile"]
    fn item_resource_profile() {
        fn rss() -> u64 {
            let out = std::process::Command::new("ps")
                .args(["-o", "rss=", "-p", &std::process::id().to_string()])
                .output()
                .unwrap();
            assert!(out.status.success());
            String::from_utf8(out.stdout)
                .unwrap()
                .trim()
                .parse()
                .unwrap()
        }
        fn drain(d: &mut InstanceDir, inbox: &mut Inbox) {
            d.flush_items(WorldId(1));
            while inbox.critical.as_mut().unwrap().try_recv().is_ok() {}
            assert!(!*inbox.closed.borrow());
        }
        let (mut d, g, mut inbox) = fixture();
        let baseline = rss();
        let mut rows = vec![];
        for target in [100, 1000] {
            while d.drops.entities.len() < target {
                let n = d.drops.entities.len();
                spawn(
                    &mut d,
                    block(64),
                    [12. + (n % 16) as f64 / 32., 64., 8.],
                    Duration::from_secs(20),
                );
            }
            drain(&mut d, &mut inbox);
            for _ in 0..80 {
                d.item_tick(Instant::now());
                drain(&mut d, &mut inbox);
            }
            let memory = rss();
            let start = std::time::Instant::now();
            for _ in 0..100 {
                d.item_tick(Instant::now());
                drain(&mut d, &mut inbox);
            }
            let micros = start.elapsed().as_secs_f64() * 1e6 / 100.;
            rows.push(serde_json::json!({"items":target,"rss_kib":memory,"increment_from_baseline_kib":memory.saturating_sub(baseline),"settled_tick_mean_us":micros}));
        }
        drop(d);
        let (mut d, _g, mut inbox) = fixture();
        let start = std::time::Instant::now();
        for _ in 0..1000 {
            spawn(&mut d, block(1), [12., 64., 8.], Duration::from_secs(20));
        }
        drain(&mut d, &mut inbox);
        d.item_tick(Instant::now());
        drain(&mut d, &mut inbox);
        let merge_us = start.elapsed().as_secs_f64() * 1e6;
        let merged = d.drops.entities.len();
        let total: u64 = d
            .drops
            .entities
            .values()
            .map(|i| i.stack.count() as u64)
            .sum();
        assert_eq!(total, 1000);
        let (mut pickup, pg, mut pi) = fixture();
        for _ in 0..1000 {
            spawn(&mut pickup, block(1), [8., 64., 8.], Duration::ZERO);
        }
        drain(&mut pickup, &mut pi);
        let start = std::time::Instant::now();
        pickup.item_tick(Instant::now());
        drain(&mut pickup, &mut pi);
        let pickup_us = start.elapsed().as_secs_f64() * 1e6;
        let count: u32 = pg
            .lock()
            .unwrap()
            .inventory
            .slots
            .iter()
            .map(|s| s.count() as u32)
            .sum();
        assert_eq!(count, 1000);
        assert!(pickup.drops.entities.is_empty());
        let _ = g;
        let report = serde_json::json!({"baseline_rss_kib":baseline,"rows":rows,"spawn_and_merge_1000_us":merge_us,"remaining_merged_entities":merged,"merge_conserved_items":total,"pickup_1000_processing_us":pickup_us,"pickup_conserved_items":count,"method":"Release in-process item owner microprobe: one active viewer, default budgets, real spatial merge/pickup and bounded queue drains; no socket encryption/client rendering. RSS is whole test-process KiB; allocation/page granularity applies. 100 settled processing passes per size, no sleep or idle CPU claim."});
        let path = std::env::var("SMOLMC_ITEMS_REPORT").unwrap();
        std::fs::write(path, format!("{report:#}\n")).unwrap();
        println!("{report}");
    }
}
