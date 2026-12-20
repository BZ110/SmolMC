//! Shared support for the `entities::edge_tax_decoration_armorstand_*` slice:
//! armor-stand flag toggles, slot equipment and break drops. Status:
//! **Awaiting validation**.
//!
//! This module only drives the client, runs setup commands and reads packets;
//! every expectation lives in the scenario modules and comes from
//! `unz/net/minecraft/**` (paths below are relative to `unz/net/minecraft/`).
//!
//! # Feasibility trace (STEP 1)
//!
//! ## SmolMC summonability — UNMASKED (UNMASK U1, 2026-12-20)
//!
//! The historical uniform `commands.summon.failed` setup mask for this family
//! is RETIRED: `armor_stand` is in the live roster. Re-verified at HEAD
//! `e9f2c1b` (+ combat-lane working tree): `MobKind::ArmorStand`
//! (`replication/mobs.rs:157`, non-hostile — absent from `is_hostile`
//! :445-464), `MobKind::from_name` maps `"armor_stand"` (:210; 39-arm
//! `from_name` :175-219), `/summon` dispatch `commands/handlers.rs summon()`
//! :1472-1525 (unknown-kind refusal :1495-1497; peaceful-refusal :1499-1501
//! cannot fire — the kind is non-hostile; StandFlags NBT `stand_flags`
//! :1203; `finish_summon` :1367). The uniform mask was emergent (the
//! shared `summon` helper's `ok()` precondition panic), not an explicit
//! invocation, so unmasking required no test-body change: every scenario
//! below now executes its real assertions on SmolMC.
//!
//! U1 dual-flip outcome (smolmc shard evidence
//! `.agent-state/agent/runs/unmask-u1-gates/`): NO row flipped to green
//! parity — all 5 legs stay RED as genuine defects (contracts carried, none
//! weakened): the command-layer entity selector resolves only online players
//! (`handlers.rs select()` :65-149; `Filter::Type` models `"player"` :112),
//! so `@e[type=minecraft:armor_stand]` replies `argument.entity.notfound.entity`
//! for the `/data merge` / `/item replace` legs (MISSING, defect AS-01), and
//! armor stands get no gravity/fall simulation (`tick_armor_stand` models
//! fire only), so the falling control stand never moves (MISSING, defect
//! AS-02). Stock witnesses re-verified exact FIRST (7/7 `1 passed`,
//! threads=1). Family mask fully retired — no masked legs remain in this
//! family. Historical refusal cite (superseded): `handlers.rs:1199-1201` →
//! `CommandError::new("commands.summon.failed")`.
//!
//! ## Stock-reachable surfaces (tested)
//!
//! | Mechanic | Source | Test |
//! | --- | --- | --- |
//! | Runtime flag toggles → SetEntityData client-flags byte (index 15): Small(1)/ShowArms(4)/NoBasePlate(8)/Marker(16), cumulative `setBit` OR/AND-NOT | `decoration/ArmorStand.java:74-78,143-152,503-543`; `server/commands/data/DataCommands.java:445-463`; `server/commands/data/EntityDataAccessor.java:41-49,72-74` | `flag_merge_cycle_syncs_client_flags_byte` |
//! | Unchanged merge → `commands.data.merge.failed`, no packet | `DataCommands.java:49,453-454` | same (negative row) |
//! | Marker → `hasPhysics()` false → `travel` no-op → no gravity (mid-air stand stays); control stand falls | `ArmorStand.java:133-135,448-453`; `Entity.travel` gravity | `marker_stand_ignores_gravity_control_falls` |
//! | `/item replace` equips HEAD/CHEST/FEET/LEGS; HAND slots equip even without ShowArms (command path has no `canUseSlot` gate) | `server/commands/item/SlotSourceArgument` names (`world/inventory/SlotRanges.java:33-52`); `LivingEntity.java:4251-4256,4257-4259` (`getEquipmentSlot`: 98/99/100-103/105/106); `world/entity/SlotAccess.java:28-48` (HEAD/MAINHAND/OFFHAND validator = always true); `LivingEntity.java:2415-2417` (`setItemSlot`) | `item_replace_equips_stand_slots_and_rejects_body` |
//! | Equipment sync: `LivingEntity.tick` → `detectEquipmentUpdates` → `handleEquipmentChanges` → SetEquipment to tracking players (entity-tick cadence, not command cadence) | `LivingEntity.java:2943,3093-3103,3105-3160,3181-3194`; `server/level/ServerEntity.java:352-371` (pairing form) | same |
//! | BODY slot rejected by the item validator: `canUseSlot(BODY)` false → `getEquipmentSlotForItem(wolf_armor)` = MAINHAND ≠ BODY → `SlotAccess.set` false → 0 changes → `commands.item.target.failed.known_item` | `ArmorStand.java:154-157`; `LivingEntity.java:4239-4242`; `SlotAccess.java:33-41`; `ItemCommands.java:59-62`; `EntityItemAccessor.java:76-79` | same (negative row) |
//! | Survival break (2nd hit within the 5-tick window): `brokenByPlayer` pops the `armor_stand` item (with CustomName) at blockPosition, `brokenByAnything` pops each non-empty equipment slot (VALUES order) at blockPosition.above() + break sound; empty loot table | `ArmorStand.java:324-360,414-436`; `Block.java:389-399,420-432` (popResource ±0.25, ITEM half-height 0.125, pickup delay 10: `ItemEntity.java:419-421`); `data/loot_table/entities/armor_stand.json` (no entries) | `survival_break_drops_equipment_and_named_stand_item` |
//! | Explosion break: IS_EXPLOSION → `brokenByAnything` only (no stand item) + equipment drops | `ArmorStand.java:309-312`; `Combat` dedup below | `explosion_breaks_dropping_equipment_only` |
//!
//! ## Wire-index derivation (DATA_CLIENT_FLAGS = 15)
//!
//! `SynchedEntityData.defineId` (`network/syncher/SynchedEntityData.java:31-51`)
//! assigns ids through `util/ClassTreeIdRegistry.java:37-43`: per class, the
//! first id is the superclass's last id + 1, in static-declaration order.
//! Entity declares 8 accessors (`Entity.java:257,265-271`) → 0-7; LivingEntity
//! 7 (`LivingEntity.java:184-190`, health = 9) → 8-14. ArmorStand extends
//! LivingEntity directly and declares 7 (`ArmorStand.java:78-84`) →
//! **DATA_CLIENT_FLAGS = 15**, poses 16-21.
//! Cross-checks: pig pairing health 10.0 at 9 + mob flags at 15 — Mob declares
//! 1 accessor (`Mob.java:103`, shared flags, inherited by subclasses); pig's
//! own fields start at 16.
//! (`edge_sync_meta.rs`); `edge_sync_meta.rs` header pins "ArmorStand 15
//! client flags".
//!
//! ## Excluded (each source-backed)
//!
//! - **Small hitbox wire effect**: dimensions are not a packet; the client
//!   derives them from DATA_CLIENT_FLAGS (ArmorStand.java:656-663
//!   `getDefaultDimensions`), and `refreshDimensions` (:123-131) sends
//!   nothing. Only the flag byte is observable → covered by the flag cycle.
//! - **`isPushable`/`doPush` entity-push negatives** (:187-193): the push
//!   chain (`LivingEntity.pushEntities:3428` → `Level.getPushableEntities:654`
//!   → `EntitySelector.pushableBy:53-61` filters `isPushable`, then
//!   `Entity.push:2013-2044` re-checks it) needs a deterministic mover
//!   adjacent to the stand; the budget went to the equipment/drop surfaces
//!   first. Piston variant (`getPistonPushReaction:493-496`) likewise open.
//! - **`isIgnoringBlockTriggers`** (:498-501): needs a pressure-plate
//!   scenario (blocks surface); open.
//! - **`thunderHit` no-op** (:633-634) and **`isAffectedByPotions` false**
//!   (:636-639): negatives with weak positive triggers; open.
//! - **`DisabledSlots` / `canUseSlot` interact path** (:154-157,271-297):
//!   player right-click equipment swap; open.
//! - **Pose accessors (16-21)**: runtime-settable via `/data merge entity
//!   {Pose:{…}}` (`EntityDataAccessor.setData:49` → `Entity.load` →
//!   `ArmorStand.readAdditionalSaveData:184` reads `"Pose"` →
//!   `setArmorStandPose` dirties accessors 16-21); coverage queued as a
//!   follow-up, open here.
//!
//! ## Dedup (referenced, not repeated)
//!
//! - `entities/edge_persist2_stock.rs:153` + `edge_persist2_smolmc.rs:20`:
//!   flag PERSISTENCE across save/restart (NBT round-trip,
//!   `ArmorStand.java:159-185`). This slice is runtime toggles only.
//! - `entities/edge_evt_stock.rs:63` + `combat/edge_targets_stands.rs`:
//!   hurtServer wobble/break threshold, creative instant kill (no drops),
//!   invisible/marker/invulnerable/adventure refusals, sword wear, crits,
//!   arrow break, explosion break WITHOUT equipment, fire burn health math.
//!   This slice adds the equipment-drop variants of those break paths only.
//! - `entities/edge_sync_meta.rs`: spawn-time pairing metadata incl. the
//!   invisible armor stand row and `/data merge` deltas on a pig.
//! - `entities/edge_spawn_nbt.rs::equipment_tag_pairs_set_equipment`:
//!   spawn NBT → slot pairing (not the runtime `/item replace` path).

use crate::vanilla_likeness::harness::Event;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, Stack};
use crate::vanilla_likeness::vanilla;

/// `ArmorStand.DATA_CLIENT_FLAGS` wire index (derivation above): Entity 0-7,
/// LivingEntity 8-14, ArmorStand's first = 15 (`ArmorStand.java:78`).
pub(super) const DATA_CLIENT_FLAGS: u8 = 15;

/// `ItemEntity.DATA_ITEM` index (first accessor after Entity's 0-7;
/// `edge_drops_support::DATA_8`).
pub(super) const DATA_ITEM: u8 = 8;

/// Flag bit constants (`ArmorStand.java:74-77`) and the `setBit` rule
/// (`ArmorStand.java:535-543`: set → OR, clear → AND NOT).
pub(super) const FLAG_SMALL: i8 = 1;
pub(super) const FLAG_SHOW_ARMS: i8 = 4;
pub(super) const FLAG_NO_BASEPLATE: i8 = 8;
pub(super) const FLAG_MARKER: i8 = 16;

/// The arena cell: 2 blocks from the operator home (0.5, 64, 0.5), inside
/// survival attack reach; block position (2, 64, 0).
pub(super) const STAND: [f64; 3] = [2.5, 64.0, 0.5];
/// Selector for the single summoned stand (operator is op).
pub(super) const SEL: &str = "@e[type=minecraft:armor_stand,limit=1]";
/// `/item replace` success key for a known item on one entity slot
/// (`EntityItemAccessor.java:73-79,85-91`; the `edge_drops_support::inventory`
/// helper confirmed the same key on stock for container slots).
pub(super) const REPLACE_OK: &str = "commands.item.entity.replace.success.single.known_item";
/// `/item replace` failure when a known item changed nothing
/// (`ItemCommands.java:60-62` + `EntityItemAccessor.java:76-79`).
pub(super) const REPLACE_NO_CHANGE: &str = "commands.item.target.failed.known_item";
/// `/data merge entity` success key (`EntityDataAccessor.java:72-74`).
pub(super) const MERGE_OK: &str = "commands.data.entity.modified";
/// `/data merge entity` failure on an unchanged merge
/// (`DataCommands.java:49,453-454`).
pub(super) const MERGE_UNCHANGED: &str = "commands.data.merge.failed";

/// Count of `Cb::Sound` packets for `sound` (e.g.
/// `entity.armor_stand.break`, `ArmorStand.java:438-440`).
pub(super) fn sound_count(ev: &[Event], sound: &str) -> usize {
    let want = vanilla::sound(sound);
    ev.iter()
        .filter(|e| matches!(&e.pkt, Cb::Sound { sound: s, .. } if *s == want))
        .count()
}

/// The last `DATA_ITEM` stack seen for item entity `id`.
pub(super) fn last_stack(ev: &[Event], id: i32) -> Option<Stack> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == id => values.iter().find_map(|(k, v)| match v {
            MetaValue::Stack(s) if *k == DATA_ITEM => Some(s.clone()),
            _ => None,
        }),
        _ => None,
    })
}

/// True when `pos` is within `r` of `(cx, cz)` in x/z and inside
/// `[ylo, yhi]` in y (the popResource bands; the x and z centres of a cell
/// differ, e.g. x 8.5 / z 0.5).
pub(super) fn in_range(pos: [f64; 3], cx: f64, cz: f64, r: f64, ylo: f64, yhi: f64) -> bool {
    (pos[0] - cx).abs() <= r && (pos[2] - cz).abs() <= r && pos[1] >= ylo && pos[1] <= yhi
}
