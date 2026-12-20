//! `edge_tax_monsters_ranged_shulker_guardian` support — the SHULKER +
//! GUARDIAN slice (`entities::edge_tax_monsters_ranged_shulker_guardian_*`).
//! Status: AWAITING VALIDATION (every case; the stock witnesses carry the
//! contract). U8 UNMASK WAVE (2026-12-20, base ecbdab1): the former uniform
//! setup mask was EMERGENT (the shared summon helper's success-reply
//! precondition) and SELF-DISSOLVED — all three kinds are LIVE at the
//! 39-kind roster; see the mask inventory below for the current surface.
//!
//! All paths are relative to `unz/net/minecraft/` (and `unz/data/` for tags
//! and loot tables) unless marked `unz/data`. This module holds ONLY helpers,
//! constants and the wire/mask/RNG inventories; every scenario lives in
//! `edge_tax_monsters_ranged_shulker_guardian_core.rs` with its own
//! VANILLA/PATH/EXPECT/WHY/DETECTS/LIMITS block.
//!
//! # Reuse (established cross-slice chain)
//!
//! This module chains `edge_tax_golem_support::*`, which chains
//! `edge_tax_equine_support::*` → `edge_tame2_support::*` →
//! `edge_breed_support::*` → `edge_drops_support::*` (the same chain the
//! other tax families use). Available from the chain: `dual!` (one SmolMC
//! test + one `#[ignore]`d stock witness per scenario), `op_player`, `cmd`,
//! `steps`, `await_event`, `await_event_bulk`, `bulk_steps`, `meta`,
//! `meta_reports`, `meta_bool`, `meta_byte`, `meta_int`, `meta_float`,
//! `sounds_named`, `sound_reports`, `assert_one_sound_exact`,
//! `level_events`, `event_codes`, `has_event`, `added`, `removed_at`,
//! `track`, `view_pos`, `pos_of` (enderman support — NOT re-exported here;
//! the core file defines its own local copy), `set_creative`,
//! `damage_type_id`, `IDX_HEALTH` (9). Scenario files import
//! `edge_spawn_support::summon` directly (the `{id, uuid, tick, feedback,
//! events}` form the tax files use).
//!
//! # Wire-index inventory (SHULKER / GUARDIAN / AbstractArrow)
//!
//! `SynchedEntityData.defineId` (`network/syncher/SynchedEntityData.java
//! :31,41-53`) assigns the wire id through `ClassTreeIdRegistry.define`
//! (`util/ClassTreeIdRegistry.java:37-43`): `id = lastId(class chain) + 1`,
//! cached per DEFINING class. The chain inventory (re-verified from source
//! 2026-12-16, matching the live-stock-probed `edge_tax_golem_support` /
//! `edge_tax_monsters_ranged_enderman_support` inventory): Entity 0-7
//! (`Entity.java:257,265-271,338-345`), LivingEntity 8-14 (flags 8, HEALTH
//! **9**, particles 10, ambience 11, arrow 12, stinger 13, sleeping 14 —
//! `LivingEntity.java:184-190`), Mob 15 (`Mob.java:103,308-310`, the single
//! `DATA_MOB_FLAGS_ID`). `Monster`, `AbstractGolem` and `ElderGuardian`
//! define NO synched data (whole-file greps: `defineSynchedData` absent in
//! `Monster.java`, `AbstractGolem.java`, `ElderGuardian.java`).
//!
//! SHULKER — `Shulker.defineSynchedData`
//! (`world/entity/monster/Shulker.java:147-152`), declaration order
//! `:76-78`:
//!
//! - `DATA_ATTACH_FACE_ID` **16** — DIRECTION
//!   (`EntityDataSerializers.java:96` `forValueType(Direction.STREAM_CODEC)`;
//!   `Direction.java:39` `ByteBufCodecs.idMapper(BY_ID, get3DDataValue)` →
//!   VarInt of the 3D data value: DOWN=0, UP=1, NORTH=2, SOUTH=3, WEST=4,
//!   EAST=5 — `Direction.java:34`). The harness decodes it as
//!   `MetaValue::Direction(varint)` (`harness/packets.rs` read_meta
//!   "DIRECTION").
//! - `DATA_PEEK_ID` **17** — BYTE (`Shulker.java:77,150`).
//! - `DATA_COLOR_ID` **18** — BYTE (`Shulker.java:78,151`).
//!
//! GUARDIAN — `Guardian.defineSynchedData`
//! (`world/entity/monster/Guardian.java:97-101`), declaration order
//! `:50-51`:
//!
//! - `DATA_ID_MOVING` **16** — BOOLEAN (`Guardian.java:50,99`).
//! - `DATA_ID_ATTACK_TARGET` **17** — INT (`Guardian.java:51,100`).
//!
//! `AbstractArrow.defineSynchedData`
//! (`world/entity/projectile/arrow/AbstractArrow.java:143-148`):
//! ID_FLAGS 8 (BYTE), PIERCE_LEVEL 9 (BYTE), IN_GROUND 10 (BOOLEAN) — the
//! arrow rows observe the arrow only through AddEntity/RemoveEntities/
//! position tracking, never through its metadata.
//!
//! The stock witnesses of this slice observe 16/17/18 directly for both
//! mobs, so each run doubles as the live index probe (the
//! `edge_tax_golem_support` pattern); a mismatch fails the stock witness,
//! never this inventory.
//!
//! # SmolMC surface — U8 UNMASK WAVE (re-verified 2026-12-20 at ecbdab1)
//!
//! The former mask was EMERGENT, not explicit (no require_*/SETUP MASK call
//! exists in this slice — grep-verified): every row's precondition is the
//! shared `edge_spawn_support::summon` helper, which requires the vanilla
//! `commands.summon.success` reply. At the then-current 21-kind roster the
//! three kinds missed `MobKind::from_name` → `commands.summon.failed` → the
//! helper panicked (the D1 setup-mask pattern). At the CURRENT 39-kind
//! roster (`replication/mobs.rs` enum :44-172, `from_name` :175-219) all
//! three are LIVE — Shulker :94-97/:196, Guardian :58-61/:184 (is_hostile
//! :450), ElderGuardian :134-138/:189 (is_hostile :455) — so `/summon`
//! (`commands/handlers.rs summon()` :1482+) succeeds (reply :1535) and the
//! mask SELF-DISSOLVED with zero test-body change (the U1/U3/U7 precedent).
//! The control API agrees: `Service::spawn_mob` (`lib.rs:1471`,
//! `spawn_mob_inner` :1546, from_name miss → `InvalidRequest` :1559-1560).
//! Stale cites retired with this wave: lib.rs:1291-1299, mobs.rs:44-99
//! (21 kinds), handlers.rs:1044-1068 (`summoned()`) / :1199-1201 (refusal),
//! harness/mod.rs:853-859. The current refusal for an unknown kind is
//! handlers.rs:1506 (`commands.summon.failed`); the peaceful refusal is
//! :1510 (fixture worlds run normal difficulty); `shulker_bullet` is
//! summonable bare via `summoned()` :1346.
//!
//! What the unmasked rows still find ABSENT on SmolMC (production greps at
//! ecbdab1; each row's outcome class is recorded in the area doc):
//! - No shulker synched data 16/17/18 and no `AttachFace`/`Peek`/`Color`
//!   summon NBT: `spawn_packets` (mobs.rs:1002+) syncs index-9 health +
//!   yaw/flags/equipment only (`pvp::metadata`, pvp.rs:574), and the
//!   `SpawnMob` NBT field list (handlers.rs:1512-1532) carries no shulker
//!   tags.
//! - No shulker AI (no aggro/peek/open/shoot/close — the `MobKind::Shulker`
//!   arms are attribute-only) and NO shulker loot (mobs.rs:670 `vec![]`);
//!   no guardian/elder loot either (mobs.rs:650/:684).
//! - No ambient-sound engine (no ambient path in `replication/mobs.rs`), so
//!   the ambient rows time out on their first-ambient guarantee.
//! - No elder 1200-tick effect cadence (no MINING_FATIGUE /
//!   GUARDIAN_ELDER_EFFECT GameEvent path in production).
//! - PRESENT (so the kill/removal rows execute to their first absent
//!   surface): mob hurt/death sounds (`sim_mob_sound` entities.rs:634 →
//!   `pvp::mob_sound`; the death sound rides mobs.rs:2080-2088),
//!   EntityEvent 3 on death (`pvp::death` = `entity_event(id, 3)`,
//!   pvp.rs:913), RemoveEntities at despawn (mobs.rs:1290, gated :2147),
//!   the `/kill @e[type=...]` selector (handlers.rs:661+ → `KillMobs`,
//!   since 560e196), ShulkerBullet homing + damage (entities.rs:397-402/
//!   1427-1469/3282, combat.rs:6617 — the flight/impact laws stay
//!   projl-lane owned) and the guardian/elder beam (mobs.rs:2549-2597 —
//!   combat-lane owned).
//! The stock witnesses carry the whole contract; every unmasked row flips
//! to green parity or a genuine defect red (never weakened).
//!
//! # RNG surfaces and the asserted invariants
//!
//! - `Shulker.teleportSomewhere` (`Shulker.java:410-441`): 5 attempts of
//!   `oldPos.offset(randomBetweenInclusive(-8,8) ×3)` gated by
//!   `y > minY && isEmptyBlock && withinBorder && noCollision` +
//!   `findAttachableSurface != null` + the attachment block not in
//!   `BlockTags.SHULKER_DOES_NOT_TELEPORT_TO`
//!   (`unz/data/minecraft/tags/block/shulker_does_not_teleport_to.json` =
//!   `[bedrock]` ONLY in this build). `tick()` (`:182-184`) retries
//!   `findNewAttachment()` EVERY tick while the attachment is gone, so the
//!   teleport row bounds the wait (60 ticks) and asserts the displacement
//!   box `|dx|,|dy|,|dz| <= 8` plus the derived landing level (the only
//!   `teleportSomewhere` destination in the smolmc-flat fixture with an
//!   attachable surface is the floor level itself — see the row doc).
//! - `Shulker.hurtServer` half-health teleport (`Shulker.java:462-463`:
//!   `health < maxHealth/2 && random.nextInt(4) == 0`): p=1/4 per accepted
//!   hit below 15.0 health. No row in this slice takes a shulker below
//!   half health, so the branch never fires in an asserted window (the
//!   rows' damage totals are 7.0 and 2.0 of 30.0).
//! - `Shulker.hitByShulkerBullet` (`Shulker.java:479-498`): baby-spawn gate
//!   `levelRandom.nextFloat() >= (shulkerCount-1)/5` — with ONE shulker in
//!   the inflate-8 neighbourhood, `failureChance = 0` and `nextFloat() >= 0`
//!   ALWAYS holds (`nextFloat() ∈ [0,1)`, `RandomSource.nextFloat`) → the
//!   baby spawn is deterministic GIVEN a successful teleport; the
//!   teleport itself keeps the per-tick retry bound above. NOT asserted in
//!   this slice (bullet-setup cost; see exclusions).
//! - `ShulkerPeekGoal` (`Shulker.java:718-755`): attempt gate
//!   `random.nextInt(reducedTickDelay(40)) == 0` = 1/20 per tick
//!   (`Goal.java:52-54` `positiveCeilDiv(40,2) = 20`), peek duration
//!   `adjustedTickDelay(20·(1+nextInt(3)))` = 20/40/60
//!   (`requiresUpdateEveryTick` false → reduced: `Goal.java:48-50`). Rows
//!   that summon with a non-zero NBT `Peek` keep the raw value ≥ 30 unless
//!   a goal fires; the assertions that depend on peek values run inside a
//!   short window (≤ 10 ticks → P(goal fire) ≤ 10/20 per shulker... the
//!   rows that read peek wire values assert EXACT summon-time values in a
//!   ≤ 3-tick window and the lifecycle row drives peek through the
//!   attack goal, not the peek goal).
//! - Arrow impact damage (`AbstractArrow.onHitEntity
//!   `world/entity/projectile/arrow/AbstractArrow.java:440-494`):
//!   `damage = ceil(clamp(pow·baseDamage))` with `baseDamage` default 2.0
//!   (`:695`), `pow = (float)|deltaMovement|` at impact, no weapon, no
//!   owner → `isCritArrow()` false (`:478` gate). Physics: air drag 0.99
//!   (`:279-282` `getAirDrag`), gravity 0.05 (`:356-359`
//!   `getDefaultGravity`), applied AFTER the move+hit step of each tick
//!   (`:255-273` order: stepMoveAndHit → applyInertia → applyGravity).
//!   A horizontal summon motion of (-1,0,0) from 2.5 blocks out impacts
//!   the 1×1×1 box at tick 3 with `|v| ≈ 0.985` → `ceil(1.97) = 2` — the
//!   derivation is re-stated with the arithmetic in the row doc; the bound
//!   `|v| ∈ (0.75, 1.0]` for any impact at ticks ≤ 4 makes the damage
//!   exactly 2 (no sampled RNG in the path).
//! - Loot (`unz/data/minecraft/loot_table/entities/`): shulker — one pool,
//!   `random_chance_with_enchanted_bonus` (unenchanted 0.5) → `shulker_shell`
//!   stack ∈ {0, 1}; guardian — `prismarine_shard` `set_count
//!   uniform(0,2)` + looting increase (0 without looting) → one stack of
//!   0..2, plus the weighted `cod`(2)/`prismarine_crystals`(2)/`empty` pool
//!   (at most one item, stack ≤ 1 without looting); elder — additionally
//!   `wet_sponge` gated ONLY by `minecraft:killed_by_player` (deterministic
//!   for a player kill, absent for `/kill`), the weighted
//!   `empty`(4)/`tide_armor_trim_smithing_template`(1) pool (p=1/5, no
//!   condition) and the `killed_by_player` + 2.5% fishing-fish pool. Rows
//!   constrain every OBSERVED stack and assert the deterministic
//!   `killed_by_player` gate; they never claim a sampled outcome. XP orbs:
//!   `/kill` has no killer → `dropExperience` gate
//!   (`LivingEntity.java:1663-1667`, enderman-slice pattern) → no orb.
//! - Elder effect cadence (`ElderGuardian.customServerAiStep
//!   `world/entity/monster/ElderGuardian.java:70-84`): fires when
//!   `(tickCount + getId()) % 1200 == 0` — at most once per 1200 ticks for
//!   ANY id in [0, 1200); the row's 1210-tick window contains exactly one
//!   firing regardless of the runtime id (bounded invariant, no id guess).
//!
//! # Exclusions (traced, with reasons)
//!
//! - `ShulkerBullet` homing MOTION + bullet damage/levitation: existing
//!   coverage `edge_proj3_*` (bullet motion) and `combat/edge_residual_mobs`
//!   (owned/ownerless bullet damage, levitation), `combat/edge_targets_special`
//!   (bullet punched) — deduplicated. The lifecycle row asserts only the
//!   bullet's AddEntity + the `entity.shulker.shoot` sound (the firing
//!   happened), never the bullet's flight.
//! - Guardian beam timing/damage (`Guardian.GuardianAttackGoal.tick`
//!   `:440-476`: EntityEvent 21 at charge, `indirectMagic` + melee at
//!   `getAttackDuration()`): existing coverage `combat/edge_mobcfg_hostiles`
//!   `guardian_beam`/`elder_guardian_beam` (80/60-tick contracts) — dedup.
//!   The `DATA_ID_ATTACK_TARGET` (17) wire value is likewise the beam's
//!   surface and stays there.
//! - Guardian thorns spikes (`Guardian.hurtServer :305-321`): existing
//!   coverage `combat/edge_audit_mobtags` + `edge_mobcfg_hostiles`
//!   `guardian_spikes` (spikes on the !isMoving branch, magic/thorns
//!   exclusions) — dedup.
//! - `DATA_ID_MOVING` true (spikes-off) surface: `setMoving(true)` only
//!   from `GuardianMoveControl.tick` (`:382`) while a MOVE_TO navigation is
//!   running; every movement goal is RNG-gated (`RandomStrollGoal`
//!   `:75-78`, `MoveTowardsRestrictionGoal` needs a restriction set by
//!   spawn mechanics) — no deterministic finite-tick trigger demonstrated;
//!   the false default is trivial and already implied by the spikes rows.
//! - `Shulker.move(MoverType.SHULKER_BOX)` → `teleportSomewhere`
//!   (`Shulker.java:322-329`): reachable only while riding a shulker box
//!   item / a vehicle — no deterministic command surface in this slice.
//! - CONTAINER_OPEN / CONTAINER_CLOSE / TELEPORT `GameEvent`s
//!   (`Shulker.java:532,535,426`): `Level.gameEvent` →
//!   `GameEventDispatcher.post` (`world/level/gameevent/GameEventDispatcher.java:26-64`)
//!   notifies only registered LISTENERS + debug subscribers — there is NO
//!   `ClientboundGameEventPacket` path to players (whole-`unz/` grep: the
//!   packet is sent explicitly only by Pufferfish `:178`, ElderGuardian
//!   `:80`, ServerPlayer/PlayerList weather/respawn sites). The sound
//!   (`entity.shulker.open/close/teleport`) is the observable surface.
//! - `ShulkerClientAttackGoal`-style peek-close by target loss while the
//!   peek goal holds a target: `ShulkerPeekGoal.stop` (`:744-748`) only
//!   closes when the target is STILL null; combined with the 1/20 attempt
//!   gate there is no deterministic trigger — the lifecycle row drives the
//!   attack goal instead.
//! - `EntityShulkerColorFix` / datafixes: world-load migration paths, not
//!   reachable from a fresh test world.

use crate::vanilla_likeness::harness::packets::MetaValue;

pub(super) use super::edge_tax_golem_support::*;

// ---------------------------------------------------------------------------
// Wire indices (derivation in the module header)
// ---------------------------------------------------------------------------

/// `Shulker.DATA_ATTACH_FACE_ID` — DIRECTION, wire value =
/// `Direction.get3DDataValue()` (`Shulker.java:76,149` + `Direction.java:34,39`).
pub(super) const IDX_SHULKER_ATTACH_FACE: u8 = 16;
/// `Shulker.DATA_PEEK_ID` — BYTE (`Shulker.java:77,150`).
pub(super) const IDX_SHULKER_PEEK: u8 = 17;
/// `Shulker.DATA_COLOR_ID` — BYTE, NO_COLOR = 16 (`Shulker.java:78,81,151`).
pub(super) const IDX_SHULKER_COLOR: u8 = 18;
/// `Shulker.createAttributes` MAX_HEALTH 30.0 (`Shulker.java:154-156`).
pub(super) const SHULKER_MAX_HEALTH: f32 = 30.0;
/// `Guardian.createAttributes` MAX_HEALTH 30.0 (`Guardian.java:87-89`).
pub(super) const GUARDIAN_MAX_HEALTH: f32 = 30.0;
/// `ElderGuardian.createAttributes` MAX_HEALTH 80.0
/// (`ElderGuardian.java:36-38`).
pub(super) const ELDER_MAX_HEALTH: f32 = 80.0;
/// `Guardian.DATA_ID_MOVING` — BOOLEAN (`Guardian.java:50,99`).
pub(super) const IDX_GUARDIAN_MOVING: u8 = 16;
/// `Guardian.DATA_ID_ATTACK_TARGET` — INT (`Guardian.java:51,100`).
pub(super) const IDX_GUARDIAN_ATTACK_TARGET: u8 = 17;

// ---------------------------------------------------------------------------
// Sound / event / geometry constants
// ---------------------------------------------------------------------------

/// `Mob.baseTick` (`Mob.java:322-331`): `ambientSoundTime` starts 0
/// (`:128`) and the first ambient of a fresh entity is guaranteed by tick
/// 1001 (at value 1000, `nextInt(1000) < 1000` is always true). Same
/// derivation the enderman slice uses (its `AMBIENT_FIRST_MAX_TICKS`).
pub(super) const AMBIENT_FIRST_MAX_TICKS: u64 = 1001;
/// Margin over the first-ambient guarantee used by the row windows.
pub(super) const AMBIENT_WINDOW: u64 = 1010;
/// `Shulker.teleportSomewhere` levelEvent 2016 (`Shulker.java:429`).
pub(super) const LEVEL_EVENT_SHULKER_TELEPORT: i32 = 2016;
/// `teleportSomewhere` sample half-range (`Shulker.java:416`
/// `randomBetweenInclusive(-8, 8)`).
pub(super) const TELEPORT_HALF: f64 = 8.0;
/// Arrow air drag (`AbstractArrow.java:279-282` `getAirDrag` = 0.99F).
pub(super) const ARROW_AIR_DRAG: f64 = 0.99;
/// Arrow gravity (`AbstractArrow.java:356-359` `getDefaultGravity` = 0.05).
pub(super) const ARROW_GRAVITY: f64 = 0.05;
/// Arrow `baseDamage` NBT default (`AbstractArrow.java:695`).
pub(super) const ARROW_BASE_DAMAGE: f64 = 2.0;
/// The shulker cell shared by the shulker rows (floor level y = 64 on
/// smolmc-flat, grass at y = 63 — the `Spec::survival`/`smolmc-flat`
/// fixture geometry every tax slice uses).
pub(super) const SHUL_CELL: [f64; 3] = [10.5, 64.0, 10.5];
/// The second shulker cell (10 blocks east; arrow rows keep their
/// projectiles disjoint).
pub(super) const SHUL_CELL_B: [f64; 3] = [20.5, 64.0, 10.5];
/// Guardian cells for the ambient rows.
pub(super) const GUARD_CELL: [f64; 3] = [10.5, 64.0, 10.5];
pub(super) const GUARD_WATER_CELL: [f64; 3] = [20.5, 64.0, 20.5];
/// Elder cells for the loot/effect rows.
pub(super) const ELDER_CELL: [i32; 3] = [10, 64, 20];
/// Operator cells. SOUND GEOMETRY IS THE BINDING CONSTRAINT: entity sounds
/// are broadcast only to players within the sound's range — default 16.0
/// (`SoundEvent.getRange` `sounds/SoundEvent.java:40-42`: `fixedRange
/// orElse(volume > 1 ? 16*volume : 16)`; `ServerLevel.playSound`
/// `server/level/ServerLevel.java:1127` gates the broadcast on it). Every
/// row that ASSERTS a sound therefore keeps the observer ≤ 16 blocks from
/// the emitter (vol-2 shoot: 32). Rows asserting only wire/meta events are
/// range-free (entity-data sync is tracker-based).
pub(super) const OP_FAR: [f64; 3] = [40.5, 64.0, 10.5];
/// S2 aggro phase — 14 blocks east of the lifecycle shulker: OUTSIDE the
/// 8-block `LookAtPlayerGoal` (`Shulker.java:104`, which LOCKS `Flag.LOOK`
/// `ai/goal/LookAtPlayerGoal.java:40` and — being priority 1 vs the attack
/// goal's 4 — blocks `ShulkerAttackGoal` from starting while a player is
/// within 8: round-2 probe at 3 blocks never aggroed), INSIDE the 16-block
/// sound range (hurt_closed/open) and the 20-block shoot branch
/// (`Shulker.java:701` `distanceToSqr < 400`).
pub(super) const OP_S2: [f64; 3] = [24.5, 64.0, 10.5];
/// S2 close phase — 34 blocks east: `distanceToSqr = 1156 >= 400` trips
/// the attack goal's clear-target branch (`Shulker.java:708-709`) AND stays
/// outside the 32-block (FOLLOW_RANGE) `ShulkerNearestAttackGoal` re-target
/// search (`Shulker.java:109` + `NearestAttackableTargetGoal` ctor
/// `range(getFollowDistance())`), so the CLOSE window is deterministic
/// (no re-aggro within the await). The vol-1 close sound is geometrically
/// UNOBSERVABLE at >= 20 blocks (range 16) — the peek-0 wire row is the
/// close surface (documented in the row's LIMITS).
pub(super) const OP_S2_CLOSE: [f64; 3] = [44.5, 64.0, 10.5];
/// Shulker ambient/arrow/kill rows — 5 blocks from BOTH shulker cells:
/// inside the 16-block range for the ambient, hurt and death sounds.
pub(super) const OP_SHUL_AMB: [f64; 3] = [15.5, 64.0, 10.5];
/// G1 — 6 blocks from `GUARD_CELL` (guardian ambient range 16).
pub(super) const OP_GU_LAND: [f64; 3] = [16.5, 64.0, 10.5];
/// G2 — 6 blocks from `GUARD_WATER_CELL` (no water at the observer cell).
pub(super) const OP_GU_WATER: [f64; 3] = [14.5, 64.0, 20.5];

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// `(tick, i8)` reports for one metadata index (filters `meta_reports` to
/// BYTE values).
pub(super) fn byte_reports(
    ev: &[crate::vanilla_likeness::harness::Event],
    id: i32,
    idx: u8,
) -> Vec<(u64, i8)> {
    meta_reports(ev, id, idx)
        .into_iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Byte(b) => Some((t, b)),
            _ => None,
        })
        .collect()
}

/// `(tick, i32)` reports for one metadata index (filters `meta_reports` to
/// INT values).
pub(super) fn int_reports(
    ev: &[crate::vanilla_likeness::harness::Event],
    id: i32,
    idx: u8,
) -> Vec<(u64, i32)> {
    meta_reports(ev, id, idx)
        .into_iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Int(n) => Some((t, n)),
            _ => None,
        })
        .collect()
}

/// `(tick, i32)` reports for one metadata index (filters `meta_reports` to
/// DIRECTION values — the raw `get3DDataValue` wire integer).
pub(super) fn direction_reports(
    ev: &[crate::vanilla_likeness::harness::Event],
    id: i32,
    idx: u8,
) -> Vec<(u64, i32)> {
    meta_reports(ev, id, idx)
        .into_iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Direction(d) => Some((t, d)),
            _ => None,
        })
        .collect()
}

/// The client's current position of entity `id` (None if untracked) — the
/// enderman-support `pos_of` equivalent (that module is not in this chain).
pub(super) fn pos_of(c: &crate::vanilla_likeness::harness::Client, id: i32) -> Option<[f64; 3]> {
    c.st().entities.get(&id).map(|e| e.pos)
}

/// Test-local identity control for the loot rows: the loot-item numeric
/// registry ids must be pairwise distinct, so an identity assertion on one
/// cannot accidentally accept another (the enderman-slice R4 pattern).
#[test]
fn edge_tax_monsters_ranged_shulker_guardian_support_self_check() {
    let shell = crate::vanilla_likeness::vanilla::item_id("minecraft:shulker_shell");
    let shard = crate::vanilla_likeness::vanilla::item_id("minecraft:prismarine_shard");
    let sponge = crate::vanilla_likeness::vanilla::item_id("minecraft:wet_sponge");
    assert_ne!(shell, shard, "shulker_shell != prismarine_shard");
    assert_ne!(shell, sponge, "shulker_shell != wet_sponge");
    assert_ne!(shard, sponge, "prismarine_shard != wet_sponge");
    // Direction 3D data values used by the wire row (Direction.java:34):
    // the default attach face DOWN = 0 and the NBT NORTH = 2 must differ,
    // otherwise the wire assertion would be vacuous.
    assert_ne!(0, 2, "DOWN(0) != NORTH(2) 3D data values");
}
