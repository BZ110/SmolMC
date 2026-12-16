//! `edge_tax_monsters_ranged_enderman` support — the ENDERMAN slice
//! (`entities::edge_tax_monsters_ranged_enderman_*`). Status: AWAITING
//! VALIDATION (every case; the stock witnesses carry the contract — SmolMC
//! cannot create an enderman at all, see the mask inventory below).
//!
//! All paths are relative to `unz/net/minecraft/` (and `unz/data/` for tags
//! and loot tables) unless marked `unz/data`. This module holds ONLY helpers,
//! constants and the wire/mask/RNG inventories; every scenario lives in
//! `edge_tax_monsters_ranged_enderman_core.rs` with its own
//! VANILLA/PATH/EXPECT/WHY/DETECTS/LIMITS block.
//!
//! # Reuse (established cross-slice chain)
//!
//! This module chains `edge_tax_golem_support::*`, which chains
//! `edge_tax_equine_support::*` → `edge_tame2_support::*` →
//! `edge_breed_support::*` → `edge_drops_support::*` (the same chain the
//! other tax families use). Available from the chain: `dual!` (one SmolMC
//! test + one `#[ignore]`d stock witness per scenario), `op_player`, `cmd`,
//! `steps`, `await_event`, `await_event_bulk`, `bulk_steps`, `meta_reports`,
//! `sound_reports`, `assert_one_sound_exact`, `sounds_named`, `meta`,
//! `meta_bool`, `meta_float`, `set_creative`, `IDX_HEALTH` (9),
//! `ANGER_MIN_TICKS` (400) / `ANGER_MAX_TICKS` (780). Scenario files import
//! `edge_spawn_support::summon` directly (the `{id, uuid, tick, feedback,
//! events}` form the tax files use).
//!
//! # Wire-index inventory (ENDERMAN)
//!
//! `Enderman.defineSynchedData` (`world/entity/monster/Enderman.java:141-146`)
//! defines three accessors AFTER the superclass chain, in static declaration
//! order (`:81-83`): `DATA_CARRY_STATE` (OPTIONAL_BLOCK_STATE),
//! `DATA_CREEPY` (BOOLEAN), `DATA_STARED_AT` (BOOLEAN).
//!
//! `SynchedEntityData.defineId` (`network/syncher/SynchedEntityData.java
//! :31,41-53`) assigns the wire id through `ClassTreeIdRegistry.define`
//! (`util/ClassTreeIdRegistry.java:37-43`): `id = lastId(class chain) + 1`,
//! cached per DEFINING class; `getLastIdFor` walks superclasses until a
//! cached class is found (`:12-34`). The chain inventory (re-verified from
//! source 2026-12-16, matching the live-stock-probed `edge_tax_golem_support`
//! inventory): Entity 0-7 (`Entity.java:257,265-271`), LivingEntity 8-14
//! (flags 8, HEALTH **9**, particles 10, ambience 11, arrow 12, stinger 13,
//! sleeping 14 — `LivingEntity.java:184-190` static declaration order; the
//! live stock probe `scratchpad/entities/logs/probe-water.log` confirms
//! FLOAT health at 9), Mob 15 (`Mob.java:103,308-310`, the single
//! `DATA_MOB_FLAGS_ID`). `Monster` defines NO synched data (whole-file grep:
//! `defineSynchedData` absent). Enderman's first define therefore gets
//! `lastId(Mob) + 1 = 16`, and JLS static-initialisation order (:81 before
//! :82 before :83) fixes the rest:
//!
//! - `DATA_CARRY_STATE` **16** — OPTIONAL_BLOCK_STATE: `VarInt` block id,
//!   `0` = empty (`EntityDataSerializers.java:73-89`); the harness decodes
//!   it as `MetaValue::OptBlockState(varint)` (`harness/packets.rs:996`).
//! - `DATA_CREEPY` **17** — BOOLEAN (`:82`).
//! - `DATA_STARED_AT` **18** — BOOLEAN (`:83`).
//!
//! The stock witnesses of this slice observe indices 16/17/18 directly, so
//! each run doubles as the live index probe (the `edge_tax_golem_support`
//! pattern); a mismatch fails the stock witness, never this inventory.
//!
//! # SmolMC mask inventory (why every row is red on SmolMC by design)
//!
//! - `Service::spawn_mob` (`crates/sessions/src/lib.rs:1291-1299`) resolves
//!   the kind through `replication::mobs::MobKind::from_name`
//!   (`replication/mobs.rs:57-67`): ONLY `cow`, `pig`, `sheep`, `zombie`,
//!   `skeleton`, `creeper`. `enderman` → `ControlError::InvalidRequest` →
//!   `fixture_mob` panics `MISSING FUNCTIONALITY`
//!   (`harness/mod.rs:853-859`).
//! - `/summon minecraft:enderman ...` → `commands/handlers.rs` `summon`:
//!   `summoned()` returns None for the path (`:858-876`), then
//!   `MobKind::from_name` is None → `Err(CommandError::new(
//!   "commands.summon.failed"))` (`:912-914`). The support `cmd()` helper
//!   requires the vanilla `commands.summon.success` reply, so the SmolMC
//!   side of every scenario fails at the summon precondition with the
//!   MISSING FUNCTIONALITY message (the accepted D1 pattern; stock carries
//!   the contract).
//! - SmolMC does implement `/damage` (`commands/mod.rs:360` →
//!   `commands/env.rs:245`), `/kill` (`:379`), `/setblock`, `/gamemode`,
//!   but none of them is reachable for an enderman because the entity
//!   itself cannot exist in a SmolMC world.
//!
//! # RNG surfaces and the asserted invariants
//!
//! - `Enderman.teleport()` (`Enderman.java:252-262`): target
//!   `x ± (rand-0.5)·64` → dx ∈ [-32, 32); `y + (nextInt(64) - 32)` →
//!   dy ∈ [-32, 31]; same for z. Gated by `LivingEntity.randomTeleport`
//!   (`LivingEntity.java:3928-3947`: scan down for
//!   `BlockTags.ENTITIES_CAN_TELEPORT_TO` = `#minecraft:blocks_motion`,
//!   `unz/data/minecraft/tags/block/entities_can_teleport_to.json`) and
//!   `checkPositionAndTeleport` (`:3950-3975`: destination block not in
//!   `BlockTags.ENDERMAN_DOES_NOT_TELEPORT_TO` = `#minecraft:dangerous_for_
//!   teleportation` + bedrock, `unz/data/minecraft/tags/block/
//!   enderman_does_not_teleport_to.json`; `noCollision` and no liquid in the
//!   AABB; `canRandomlyTeleportTo` — Enderman override `Enderman.java:303-308`:
//!   the block BELOW the destination is not WATER). Teleport rows assert
//!   these bounds/gates as invariants, never a sampled outcome.
//! - `hurtServer` (`Enderman.java:367-404`): projectile sources →
//!   `repeatedlyTryToTeleport()` + NO damage (`:384-386` — already covered
//!   by `mobs_deep.rs` `enderman_teleports_away_from_arrow_and_takes_no_
//!   damage`, deduplicated); non-living-entity sources → `super.hurtServer`
//!   then `teleport()` with probability 9/10 (`random.nextInt(10) != 0`,
//!   `:396-398`). Rows using `/damage` assert the deterministic damage
//!   part and the teleport bounds conditionally (a 1/10 no-move hit is
//!   legal vanilla; LIMITS says so).
//! - Ambient sound (`Mob.java:128,313-315,322-331,336-342`):
//!   `ambientSoundTime` starts at 0; every `baseTick` (which runs every tick
//!   — `Entity.java:539,555`) plays when `nextInt(1000) < ambientSoundTime++`
//!   → the FIRST ambient of a fresh entity is guaranteed by tick 1001 (at
//!   value 1000 the comparison is always true); after any hurt the counter
//!   resets to `-getAmbientSoundInterval()` = -80 (`Mob.java:313-315` —
//!   Enderman/Monster do not override it) → guaranteed by hurt-tick + 1081.
//!   Which sound: `getAmbientSound()` = `isCreepy() ? ENDERMAN_SCREAM :
//!   ENDERMAN_AMBIENT` (`Enderman.java:322-324`) — a strict either/or
//!   invariant per anger state.
//! - Persistent anger (`Enderman.java:86,149-151` + `NeutralMob.java`
//!   `updatePersistentAnger`): `PERSISTENT_ANGER_TIME =
//!   TimeUtil.rangeOfSeconds(20, 39) = UniformInt.of(400, 780)`
//!   (`util/TimeUtil.java:17-19` — `minInclusive·20` .. `maxInclusive·20`,
//!   both inclusive; same constants as the golem slice's
//!   `ANGER_MIN/MAX_TICKS`), but `updatePersistentAnger` re-samples
//!   `startPersistentAngerTimer()` EVERY tick while a target is present
//!   (`NeutralMob.java` `updatePersistentAnger`: `newTarget ||
//!   stayAngryIfTargetPresent` → always true from `Enderman.aiStep:227`
//!   passing `true`) → the timer never expires while the target lives, and
//!   `persistentAngerEndTime` is never synced → the [400,780] range itself
//!   is NOT wire-observable; excluded (see below). The observable calm
//!   path is `stopBeingAngry` (creative/spectator/peaceful/`playerDied`),
//!   which the creative-calm row asserts.
//! - Loot (`unz/data/minecraft/loot_table/entities/enderman.json`): one
//!   pool, 1 roll, `minecraft:ender_pearl`, `set_count uniform(0, 1)` +
//!   `enchanted_count_increase` looting (0 without looting) → per kill the
//!   count is 0 or 1 with no looting; NO `killed_by_player` condition in
//!   this build, so ANY death rolls it (`LivingEntity.java:1648-1659`
//!   `dropAllDeathLoot` gated by `shouldDropLoot` = `!isBaby && MOB_DROPS`
//!   gamerule, `:592-594`). Rows constrain every OBSERVED stack to exactly
//!   1 and disclose the 0-outcome probability; XP orbs are NOT dropped by
//!   `/kill` (no killer → `lastHurtByPlayerMemoryTime == 0` →
//!   `dropExperience` gate `:1663-1667`).
//!
//! # Exclusions (traced, with reasons)
//!
//! - `customServerAiStep` daylight teleport (`Enderman.java:239-250`):
//!   needs `isBrightOutside()` + `tickCount >= targetChangeTime + 600` +
//!   the RNG float gate `nextFloat()·30 < (br - 0.4)·2` with
//!   `getLightLevelDependentMagicValue()` — no deterministic trigger
//!   surface in a test world; recorded as an open question instead.
//! - `playStareSound` / `entity.enderman.stare` (`Enderman.java:173-181`):
//!   the ONLY caller is `onSyncedDataUpdated` (`:184-190`) behind
//!   `level().isClientSide()` — whole-`unz/` grep finds no other caller —
//!   so the stare sound is client-side only and has no server wire
//!   surface; the server-observable stare state is `DATA_STARED_AT` (18),
//!   asserted in the anger row.
//! - `EndermanTakeBlockGoal` / `EndermanLeaveBlockGoal`
//!   (`Enderman.java:470-546`): pickup attempts fire with probability
//!   1/`reducedTickDelay(20)` = 1/10 per tick (`:522`,
//!   `Goal.java:52-54`) at a uniformly random position in a ±2/±1 block box
//!   (`:529-531`); a holdable block there is NOT guaranteed within any
//!   bound (the attempt may sample air/stone — `unz/data/minecraft/tags/
//!   block/enderman_holdable.json` excludes stone), so no strict invariant
//!   exists for pickup/put-back. The carried-block surface is instead
//!   provided deterministically through `/summon` NBT
//!   (`carriedBlockState`, read by `readAdditionalSaveData`
//!   `Enderman.java:205-211` via `SummonCommand.createEntity` →
//!   `EntityType.loadEntityRecursive`; the NBT `/summon` form passes
//!   `finalize = false`, `server/commands/SummonCommand.java:45-46,50-62`).
//! - Arrow immunity: existing coverage `mobs_deep.rs:1519+`
//!   `enderman_teleports_away_from_arrow_and_takes_no_damage` (dedup).
//! - Basic one-hit drown: existing coverage `mobs_deep.rs:1478+`
//!   `enderman_takes_1_drown_damage_in_water` (dedup); the water row here
//!   adds the first-accepted-hit + conditional water-flight assertions
//!   (no GUARANTEED sustained cadence exists for an enderman — flight
//!   usually leaves the water — but impossibility is not established:
//!   consecutive 0-draws / exhausted 64-attempt retries can keep it in
//!   water, `Enderman.java:310-318`).
//! - `teleportTowards` distance LOWER bound: the destination
//!   `x ± (rand-0.5)·8 - dir·16` (`Enderman.java:264-274`) can overshoot
//!   the player, so only the UPPER bound is asserted — derived from the
//!   displacement formula + fixture geometry in the R7 doc block
//!   (< sqrt(8.0012² + 4²) ≈ 8.945 → 8.95 with margin).

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::MetaValue;

pub(super) use super::edge_tax_golem_support::*;

// ---------------------------------------------------------------------------
// Enderman constants
// ---------------------------------------------------------------------------

/// `Enderman.DATA_CARRY_STATE` — OPTIONAL_BLOCK_STATE (VarInt block id,
/// 0 = empty; `Enderman.java:81,143` + `EntityDataSerializers.java:73-89`;
/// index derivation in the module header).
pub(super) const IDX_CARRY_STATE: u8 = 16;
/// `Enderman.DATA_CREEPY` — BOOLEAN (`Enderman.java:82,144`).
pub(super) const IDX_CREEPY: u8 = 17;
/// `Enderman.DATA_STARED_AT` — BOOLEAN (`Enderman.java:83,145`).
pub(super) const IDX_STARED_AT: u8 = 18;
/// `Enderman.createAttributes` MAX_HEALTH 40.0 (`Enderman.java:116-118`).
pub(super) const ENDERMAN_MAX_HEALTH: f32 = 40.0;
/// `Mob.baseTick` (`Mob.java:322-331`): `ambientSoundTime` starts 0
/// (`:128`) and the first ambient of a fresh entity is guaranteed by tick
/// 1001 (at value 1000, `nextInt(1000) < 1000` is always true).
pub(super) const AMBIENT_FIRST_MAX_TICKS: u64 = 1001;
/// `Mob.resetAmbientSoundTime` (`Mob.java:336-342`) +
/// `getAmbientSoundInterval` 80 (`:313-315`): after a hurt the first
/// ambient is guaranteed by hurt-tick + 80 + 1000 (+1 margin).
pub(super) const AMBIENT_AFTER_HURT_MAX_TICKS: u64 = 1081;
/// `Enderman.teleport()` sample ranges (`Enderman.java:254-256`):
/// dx/dz ∈ [-32, 32), dy ∈ [-32, 31].
pub(super) const TELEPORT_HALF: f64 = 32.0;
pub(super) const TELEPORT_Y_MIN: f64 = -32.0;
pub(super) const TELEPORT_Y_MAX: f64 = 31.0;
/// `teleportTowards` (`Enderman.java:264-274`): destination
/// `x + (rand-0.5)·8 - dir.x·16` etc. — from the towards row's geometry
/// (enderman [10.5, 64, 8.5], operator [30.5, 64, 8.5], `y(0.5)` =
/// 64 + 2.9·0.5 = 65.45 per `Entity.getY(0.5)` `Entity.java:4177-4179`,
/// operator eye 65.62): dir ≈ (-0.99993, -0.0085, 0) →
/// xx ∈ [22.4988, 30.4988), zz ∈ [4.5, 12.5) → horizontal distance to
/// the operator < sqrt(8.0012² + 4²) ≈ 8.945; the asserted bound adds
/// the 1/4096 delta-resolution margin. The ring blocks the MeleeAttack
/// walk, so the pre-teleport distance stays 20 (derivation in the R7 doc
/// block).
pub(super) const TOWARDS_BOUND: f64 = 8.95;
/// A single-tick stroll moves ≤ ~0.3·speed; a horizontal displacement
/// above this between consecutive client positions can only be a
/// teleport (the goals' movement is capped far below it).
pub(super) const TELEPORT_SHIFT_MIN: f64 = 1.0;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Builds a 2-high stone ring (16 blocks) around the 1×1 cell whose lower
/// corner is `cell`: every neighbour column at layers `y` and `y+1`. Two
/// uses: (1) blocks `MeleeAttackGoal` walking (enderman step height 1.0 <
/// 2, `Enderman.createAttributes` :117); (2) keeps line of sight clear —
/// the operator-eyes 65.62 → enderman-eyes 66.55 ray passes over the ring
/// top (66.0) at the ring column, unlike the 3-high `stone_pen` (which
/// blocked LOS and delayed LOS-gated aggro by ~50 ticks in the live probe
/// `probe-calm-full.log`). Stone is NOT in `BlockTags.ENDERMAN_HOLDABLE`
/// (`unz/data/minecraft/tags/block/enderman_holdable.json`), so
/// `EndermanTakeBlockGoal` (`Enderman.java:512-546`, gate `:539`) cannot
/// take the ring.
pub(super) async fn stone_ring2(
    b: &Backend,
    c: &crate::vanilla_likeness::harness::Client,
    cell: [i32; 3],
) {
    let [x, y, z] = cell;
    for dx in -1..=1 {
        for dz in -1..=1 {
            if dx == 0 && dz == 0 {
                continue;
            }
            for dy in 0..2 {
                cmd(
                    b,
                    c,
                    &format!("setblock {} {} {} stone", x + dx, y + dy, z + dz),
                    "commands.setblock.success",
                )
                .await;
            }
        }
    }
}

/// The client's current position of entity `id` (None if untracked).
pub(super) fn pos_of(c: &crate::vanilla_likeness::harness::Client, id: i32) -> Option<[f64; 3]> {
    c.st().entities.get(&id).map(|e| e.pos)
}

/// Test-local identity control for the carried-block drop row (R4):
/// `Enderman.dropCustomDeathLoot` (`Enderman.java:337-354`) drops
/// `carryingBlock.getDrops(params)` — for a carried DIRT block that is the
/// `Items.DIRT` stack (`Items.java:127` `registerBlock(BlockItemIds.DIRT,
/// Blocks.DIRT)`), which is a DIFFERENT item from `Items.GRASS_BLOCK`
/// (`Items.java:126`). The scenario asserts the observed ItemEntity's
/// numeric registry id AND name; this control pins that a grass-block drop
/// would be REJECTED by that identity match (ids distinct, names
/// distinct), i.e. the match is not a display-name fuzzy test.
#[test]
fn edge_tax_monsters_ranged_enderman_support_self_check() {
    let dirt = crate::vanilla_likeness::vanilla::item_id("minecraft:dirt");
    let grass = crate::vanilla_likeness::vanilla::item_id("minecraft:grass_block");
    let dirt_name = crate::vanilla_likeness::vanilla::item_name(dirt);
    let grass_name = crate::vanilla_likeness::vanilla::item_name(grass);
    assert_ne!(
        dirt, grass,
        "vanilla: Items.DIRT and Items.GRASS_BLOCK are distinct items \
         (Items.java:126-127) — the identity control must distinguish them"
    );
    assert_ne!(dirt_name, grass_name, "distinct registry names");
    // The live wire observation (gate-3 R4 probe: `item: 55`) matches the
    // generated table for dirt; grass differs by the registration offset.
    assert_eq!(dirt, 55, "dirt item id (wire-verified)");
    assert_ne!(grass, dirt, "grass-block drop must be rejected by identity");
}

/// Horizontal distance between two positions.
pub(super) fn horiz(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dz = a[2] - b[2];
    (dx * dx + dz * dz).sqrt()
}

/// `(tick, bool)` reports for one metadata index (filters `meta_reports`
/// to BOOLEAN values).
pub(super) fn bool_reports(
    ev: &[crate::vanilla_likeness::harness::Event],
    id: i32,
    idx: u8,
) -> Vec<(u64, bool)> {
    meta_reports(ev, id, idx)
        .into_iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Bool(b) => Some((t, b)),
            _ => None,
        })
        .collect()
}

/// Builds a 3-high stone pen (24 blocks) around the 1×1 cell whose lower
/// corner is `cell`: every neighbour column of the cell at layers
/// `y`, `y+1`, `y+2`. Stone is NOT in `BlockTags.ENDERMAN_HOLDABLE`
/// (`unz/data/minecraft/tags/block/enderman_holdable.json`), so
/// `EndermanTakeBlockGoal` (`Enderman.java:512-546`) cannot take the walls
/// (`:539` gate). Used to pin an enderman in place for the ambient and
/// teleport-towards rows without `NoAI` (which would block the target
/// goals those rows need — `LivingEntity.java:3261,3317` gate goal
/// simulation on `isEffectiveAi`, `Mob.java:1419`).
pub(super) async fn stone_pen(
    b: &Backend,
    c: &crate::vanilla_likeness::harness::Client,
    cell: [i32; 3],
) {
    let [x, y, z] = cell;
    for dx in -1..=1 {
        for dz in -1..=1 {
            if dx == 0 && dz == 0 {
                continue;
            }
            for dy in 0..3 {
                cmd(
                    b,
                    c,
                    &format!("setblock {} {} {} stone", x + dx, y + dy, z + dz),
                    "commands.setblock.success",
                )
                .await;
            }
        }
    }
}
