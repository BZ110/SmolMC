//! `edge_tax_land_armadillo` support — the ARMADILLO type-axis family
//! (state wire contract + NBT load, shed scute timing, brush scute, scared
//! hurt-sound + damage halving, empty death loot). Status: AWAITING
//! VALIDATION.
//!
//! All paths below are relative to `unz/net/minecraft/` (and `unz/data/`
//! for tags/loot). This module holds ONLY helpers + constants + the
//! wire-shape inventory; every scenario lives in
//! `edge_tax_land_armadillo_state.rs` / `edge_tax_land_armadillo_brush.rs`
//! with its own VANILLA/PATH/EXPECT/WHY/DETECTS/LIMITS block.
//!
//! # Reuse (established cross-slice chain)
//!
//! `edge_tax_land_armadillo_support` chains `edge_tax_equine_support::*`,
//! which chains `edge_tame2_support::*` → `edge_breed_support::*` →
//! `edge_drops_support::*` (the same chain the other tax families use).
//! Available from the chain: `dual!` (one SmolMC test + one `#[ignore]`d
//! stock witness per scenario), `op_player`, `cmd`, `poke`, `steps`,
//! `await_event`, `summon_wait_frac`, `frac_coord`, `pen3`, `meta_rows`,
//! `meta_reports`, `sound_reports`, `assert_one_sound_exact`,
//! `assert_one_sound_volume_range`, `sounds_named`, `added`, `removed_at`,
//! `item_data`, `inventory`, `clear`, `slot`, `event_codes`, `has_event`,
//! `gamerule`. The scenario files import `edge_spawn_support::summon`
//! directly (the `{id, uuid, tick, events}` form the tax files use).
//!
//! # Wire-index inventory (declaration order — `SynchedEntityData.defineId`
//! # assigns ids through the class tree; the layout is VERIFIED against the
//! # committed `edge_spawn_nbt`/`edge_tame2`/`edge_breed_tame` layouts)
//!
//! - Entity 0-7 (SHARED_FLAGS 0, AIR_SUPPLY 1, CUSTOM_NAME 2,
//!   CUSTOM_NAME_VISIBLE 3, SILENT 4, NO_GRAVITY 5, POSE 6, TICKS_FROZEN 7
//!   — `Entity.java:257-271`).
//! - LivingEntity 8-14 (static-field order, `LivingEntity.java:184-190`).
//! - Mob 15 (flags); AgeableMob 16 (baby) / 17 (age-locked)
//!   (`AgeableMob.java:30-31` — the ONLY two defines in the chain below
//!   Mob; `Animal.java` defines NO synched data — grep-verified).
//! - `Armadillo.ARMADILLO_STATE` **18** (`Armadillo.java:70,94-97`:
//!   `defineSynchedData` calls `super` then defines the ONE accessor →
//!   18). Serializer `EntityDataSerializers.ARMADILLO_STATE`
//!   (`EntityDataSerializers.java:126`) = `Armadillo.ArmadilloState.STREAM_CODEC`
//!   = `ByteBufCodecs.idMapper(BY_ID, id)` (`Armadillo.java:433`) → an
//!   INT-VALUE row whose value is the enum id: IDLE **0**, ROLLING **1**,
//!   SCARED **2**, UNROLLING **3** (`Armadillo.java:404-429` — the
//!   explicit `id` field of each enum constant). Default IDLE 0 omitted
//!   (`ServerEntity.java:97` non-default-only pairing).
//!
//! # NBT-load contracts (the deterministic summon surface)
//!
//! - `Armadillo.readAdditionalSaveData` (`Armadillo.java:267-273`):
//!   `state` via `ArmadilloState.CODEC` = `StringRepresentable.fromEnum`
//!   (`Armadillo.java:431` — the serialized names "idle"/"rolling"/
//!   "scared"/"unrolling", `:406-424`) → `switchToState` (115-117:
//!   `entityData.set`); missing/invalid → `.orElse(IDLE)`.
//!   `scute_time` INT (`:263,270-272`) overwrites the constructor's
//!   `pickNextScuteDropTime()` random (`:81,160-162` =
//!   `nextInt(6000) + 6000` ∈ [6000, 11999] — RNG, never asserted raw).
//!   A `/summon` with NBT SKIPS `finalizeSpawn` (tame2 trap 5 —
//!   `SummonCommand.java:41-46` gates on NBT absence), so the loaded
//!   state is what pairs.
//!
//! # State-machine timing (server-side, brain-driven)
//!
//! - `tick()` increments `inStateTicks` (`Armadillo.java:175`); EVERY
//!   state change resets it to 0 (`onSyncedDataUpdated` `:119-126` —
//!   `entityData.set` fires the accessor listener server-side too).
//! - `shouldSwitchToScaredState` (`:107-109`): ROLLING && inStateTicks >
//!   ROLLING.animationDuration (10 — `:412`) → `ArmadilloBallUp.tick`
//!   (`ArmadilloAi.java`: ROLLING→SCARED at inStateTicks > 10 — and
//!   `Armadillo.tick` increments inStateTicks AFTER super.tick() runs the
//!   brain (`:164-176`), so the row lands at transition tick + 12;
//!   stock-verified 2026-12-16) + `ARMADILLO_LAND` iff onGround).
//! - `ARMADILLO_ROLLING_OUT` (`ArmadilloAi.java` CORE one-shot):
//!   DANGER_DETECTED_RECENTLY ABSENT && isScared → `rollOut()`
//!   (`Armadillo.java:285-291`: `ARMADILLO_UNROLL_FINISH` sound + IDLE).
//!   A summoned non-idle state WITHOUT danger therefore unrolls at the
//!   FIRST entity tick (the entity's first server tick is the tick AFTER
//!   the summon — edge_drops_support timing note).
//! - `rollUp()` (`:275-283`): only when NOT scared — `ARMADILLO_ROLL`
//!   sound + ENTITY_ACTION game event + ROLLING. Reached from
//!   `actuallyHurt` (`:303-316`) when the attacker is a LivingEntity and
//!   `canStayRolledUp()` (`:348-350`: !panicking, !in liquid, !leashed,
//!   !passenger, !vehicle — all true on flat ground); it ALSO sets
//!   DANGER_DETECTED_RECENTLY with expiry 80 (`:307`).
//! - `hurtServer` (`:294-300`): while scared, damage = (damage − 1)/2.
//!   `getHurtSound` (`:373-375`): scared → `ARMADILLO_HURT_REDUCED`,
//!   else `ARMADILLO_HURT`. Entity health is NOT wire-synced (only the
//!   player's `Cb::Health` is), so the hurt-sound name IS the observable.
//!
//! # Loot contracts (the scute surface — all from `unz/data/`)
//!
//! - Shed: `customServerAiStep` (`Armadillo.java:148-155`): `--scuteTime
//!   <= 0 && shouldDropLoot` (LivingEntity.java:592-594: !baby &&
//!   gamerule mobDrops — default true) → `dropFromGiftLootTable`
//!   `BuiltInLootTables.ARMADILLO_SHED` = `gameplay/armadillo_shed`
//!   (`BuiltInLootTables.java:104`) — `unz/data/minecraft/loot_table/
//!   gameplay/armadillo_shed.json`: gift table, ONE pool, rolls 1, entry
//!   `minecraft:armadillo_scute` → exactly one ItemEntity; on success
//!   `ARMADILLO_SCUTE_DROP` 1.0/pitch `(rand−rand)·0.2 + 1.0` ∈ (0.8,
//!   1.2) OPEN (`Armadillo.java:150`) + ENTITY_PLACE game event; then
//!   `scuteTime` resets to `pickNextScuteDropTime()` ∈ [6000, 11999]
//!   (`:154,160-162`) — the next shed is ≥ 6000 ticks out (only the
//!   NEGATIVE within a bounded window is asserted).
//! - Brush: `mobInteract` (`:319-328`): main/off hand BRUSH && !baby →
//!   `brushOffScute` (`:330-346`): `dropFromEntityInteractLootTable`
//!   `BuiltInLootTables.ARMADILLO_BRUSH` = `brush/armadillo`
//!   (`BuiltInLootTables.java:117`) — `unz/data/minecraft/loot_table/
//!   brush/armadillo.json`: entity_interact table, ONE pool, rolls 1,
//!   entry `minecraft:armadillo_scute` → exactly one ItemEntity;
//!   `ARMADILLO_BRUSH` sound (`playSound(SoundEvent)` default 1.0/1.0 —
//!   `Entity.java:1611-1614`) + ENTITY_INTERACT game event; caller
//!   `hurtAndBreak(16, ...)` (`:323` — brush durability 64,
//!   `Items.java:1915`; the durability rows are NOT wire-observable in
//!   this harness — recorded in the area doc). The brush branch runs
//!   BEFORE the `isScared() ? FAIL` fall-through (`:322,326`) — brushing
//!   works while scared. Baby → `brushOffScute` false (`:331-333`) →
//!   NO scute, NO brush sound (falls to `super.mobInteract`, which does
//!   nothing for a non-food item — `armadillo_food.json` = spider_eye).
//! - Death: the entity loot table `unz/data/minecraft/loot_table/
//!   entities/armadillo.json` has NO pools (empty) → an adult kill drops
//!   NO items (no scutes; XP orbs are ExperienceOrb entities, not items).
//!
//! # SmolMC surface (the mask class — evidence-based, re-verified 2026-12-16)
//!
//! - `MobKind` = exactly 6 kinds (cow/pig/sheep/zombie/skeleton/creeper —
//!   `crates/sessions/src/replication/mobs.rs:43-50`); NO armadillo kind.
//! - `/summon` (`crates/sessions/src/commands/handlers.rs:854-877`): the
//!   special roster covers tnt/lightning_bolt/snowball/egg/ender_pearl/
//!   arrow ONLY; `armadillo` falls to `MobKind::from_name` → None →
//!   `commands.summon.failed` (a direct `Err` at handlers.rs:912-914;
//!   `finish_summon` 881-886 is the separate created=false path). EVERY armadillo summon replies
//!   `commands.summon.failed` → the shared `cmd`/`summon` helpers panic
//!   at the precondition (the documented MISSING FUNCTIONALITY setup-mask
//!   class, ENT-edge_tame2-01 family).
//! - `armadillo`/`armadillo_scute`/`armadillo_spawn_egg` appear ONLY in
//!   the command-argument registries (`commands/registries.rs:237,290,389`)
//!   and the protocol item catalog — no spawn path, no scute drop, no
//!   state machine, no peek concept in production code (grep-verified
//!   2026-12-16). Classification: every SmolMC leg is a SETUP MASK
//!   (uniform `commands.summon.failed`); the stock witnesses carry the
//!   contract.

use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Event};

pub(super) use super::edge_tax_equine_support::*;

/// `Armadillo.ARMADILLO_STATE` synched-data index (18 — the inventory
/// above; `Armadillo.java:70,94-97`).
pub(super) const IDX_STATE: u8 = 18;

/// The four `ArmadilloState` wire values (`Armadillo.java:404-429` — the
/// enum `id` fields; the STREAM_CODEC idMapper ships exactly these).
pub(super) const STATE_IDLE: i8 = 0;
pub(super) const STATE_ROLLING: i8 = 1;
pub(super) const STATE_SCARED: i8 = 2;
pub(super) const STATE_UNROLLING: i8 = 3;

/// `ArmadilloState.ROLLING.animationDuration()` = 10
/// (`Armadillo.java:412`); the BallUp switch needs
/// `inStateTicks > 10` — and `Armadillo.tick` increments `inStateTicks`
/// AFTER `super.tick()` runs the brain (`:164-176`), so the check sees
/// k−1 at entity tick k and the SCARED row lands at transition tick + 12
/// (stock-verified — gate3 log 2026-12-16).
pub(super) const ROLLING_ANIM: u64 = 10;

/// `Armadillo.SCARE_CHECK_INTERVAL` = 80 (`Armadillo.java:63`) and the
/// `actuallyHurt` DANGER expiry `80L` (`:307`) — the danger window a
/// scare-driven row must stay inside (documented, not asserted: peek
/// needs ≥ 150 continuous ticks — see the area doc).
pub(super) const DANGER_TICKS: u64 = 80;

/// `pickNextScuteDropTime` = `nextInt(6000) + 6000` ∈ [6000, 11999]
/// (`Armadillo.java:160-162`): the earliest POSSIBLE re-shed after any
/// shed. Bounded windows below this are guaranteed scute-free.
pub(super) const SCUTE_RESET_MIN: u64 = 6000;

/// `hurtServer` scared reduction: (damage − 1.0F) / 2.0F
/// (`Armadillo.java:294-300`).
pub(super) fn scared_damage(raw: f32) -> f32 {
    (raw - 1.0) / 2.0
}

/// The state byte of the LAST index-`IDX_STATE` row of entity `id` in
/// `ev`, or `None` when the index never synced (default 0 omitted —
/// `ServerEntity.java:97`). The wire value is an INT: the serializer is
/// `EntityDataSerializer.forValueType(ARMADILLO_STATE STREAM_CODEC)`
/// (`EntityDataSerializers.java:126`) and the idMapper codec ships a
/// VarInt (`Armadillo.java:433`) — stock-verified 2026-12-16: the pairing
/// rows read `(18, Int(1))` (gate3 log S1 dump).
pub(super) fn last_state(ev: &[Event], id: i32) -> Option<i8> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == id => values.iter().find_map(|(k, v)| match v {
            MetaValue::Int(x) if *k == IDX_STATE => Some(*x as i8),
            _ => None,
        }),
        _ => None,
    })
}

/// `Client`-side convenience wrapper of [`last_state`] (fresh read of the
/// events since the client's tracking start).
pub(super) fn state_now(c: &Client, id: i32) -> Option<i8> {
    let st = c.st();
    last_state(&st.events, id)
}

/// Self-check: the scared-damage port against the two asserted rows.
#[test]
fn edge_tax_land_armadillo_support_self_check() {
    // /damage 5 on a scared armadillo: (5 − 1)/2 = 2.0 exactly.
    assert_eq!(scared_damage(5.0), 2.0);
    // The enum ids the wire rows carry.
    assert_eq!(
        [STATE_IDLE, STATE_ROLLING, STATE_SCARED, STATE_UNROLLING],
        [0, 1, 2, 3]
    );
}
