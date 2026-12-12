//! Shared support for the `entities::edge_ai_goals2_*` slice: ZOMBIE
//! door-breaking (`BreakDoorGoal`) end to end (Awaiting validation).
//!
//! Every scenario is one `async fn(&Backend)`; [`dual!`] from
//! `edge_spawn_support` generates the SmolMC test and an ignored `stock::`
//! witness with the identical body. Expected values come only from
//! `unz/net/minecraft/**` and `unz/data/minecraft/**` (cited per constant
//! below and per test). No shared file is edited.
//!
//! # Scope correction (verified against `unz/`, not the scout restatement)
//!
//! The slice brief said "DoorInteractGoal / OpenDoorGoal: zombie OPENS (not
//! breaks) doors on hard". `unz/` says otherwise:
//! - `OpenDoorGoal` (`world/entity/ai/goal/OpenDoorGoal.java`) has exactly
//!   ONE consumer in 26.3: `AbstractIllager.RaiderOpenDoorGoal`
//!   (`world/entity/monster/illager/AbstractIllager.java:46-56`, registered
//!   by `Vindicator.java:69`, gated on `hasActiveRaid()`). Zombies never
//!   construct or register it.
//! - The zombie's only door goal is `BreakDoorGoal`
//!   (`world/entity/monster/zombie/Zombie.java:102`) — direct CONSTRUCTION
//!   is zombie-only in 26.3; `Vindicator.VindicatorBreakDoorGoal`
//!   (`world/entity/monster/illager/Vindicator.java:181-207`, raid-gated,
//!   `seconds=6` -> `max(240, 6) = 240`, sets the MOVE flag) SUBCLASSES it.
//!   A zombie BREAKS a closed wooden door on HARD;
//!   it never opens or closes one. `DoorInteractGoal`
//!   (`world/entity/ai/goal/DoorInteractGoal.java`) is the shared base
//!   (node scan + `isOpen`/`setOpen` helpers); villager door use is
//!   `world/entity/ai/behavior/InteractWithDoor.java` (a brain behavior, out
//!   of this slice — see the area doc "Not covered").
//!
//! # Trigger mechanism (why the scene looks like this)
//!
//! `BreakDoorGoal.canUse` (`BreakDoorGoal.java:34-37` via
//! `DoorInteractGoal.canUse`, `DoorInteractGoal.java:56-81`) needs ALL of:
//! `mob.horizontalCollision`, a live unfinished navigation path whose node
//! scan finds a wooden door within 2.25 (sqr), `mobGriefing`, HARD, and a
//! closed door. `canContinueToUse` (`BreakDoorGoal.java:45-48`) then needs
//! only `breakTime <= 240 && !isOpen && doorPos.closerToCenterThan(mob, 2.0)
//! && HARD` — NO path and NO target (verified: neither appears in the
//! expression).
//!
//! How does a zombie ever get a path through a CLOSED door plus a collision?
//! - A closed wooden door blocks eye-to-eye LOS (`hasLineOfSight` is a
//!   COLLIDER raycast, `LivingEntity.java:3556-3568`; the closed-door slab
//!   spans the block face, `DoorBlock.java:49,63-67` + `Shapes.java:335-345`),
//!   so `NearestAttackableTargetGoal` (`Zombie.java:129`, mustSee=true)
//!   cannot acquire a player standing behind it — the classic "zombie sees
//!   player, paths at them, door closes" race is the ONLY deterministic way
//!   to produce the path+collision state:
//!   1. the door starts OPEN: LOS through the doorway acquires the player
//!      (`NearestAttackableTargetGoal.java:38-45`: 1/5 roll per full target
//!      pass; range = FOLLOW_RANGE 35, `Zombie.java:136`);
//!   2. `MeleeAttackGoal.canUse` (`MeleeAttackGoal.java:33-52`) then creates
//!      a path to the target (`createPath(target, 0)`; the in-range fallback
//!      only applies when no path exists) and `start()` calls
//!      `setAggressive(true)` (`Mob.java:1434-1438` — synched byte
//!      `DATA_MOB_FLAGS_ID`, index 15, bit 4: Entity defines 8 data ids
//!      (`Entity.java:338-345`), LivingEntity 7 more (`LivingEntity.java:184-190`)
//!      — cross-confirmed by SmolMC's own production encoder
//!      `crates/protocol-777/src/pvp.rs:527-535` (packet 0x65, index 15,
//!      value 4));
//!   3. the scenario CLOSES the door while the zombie is mid-approach:
//!      `sendBlockUpdated` → `shouldRecomputePath` → `recomputePath`
//!      (`ServerLevel.java:1204-1219`) re-runs A*; the door cell is now
//!      `DOOR_WOOD_CLOSED`, which `world/level/pathfinder/WalkNodeEvaluator.java:425` converts to
//!      `WALKABLE_DOOR` (malus 0, `PathType.java:11`) because the summon NBT
//!      set `navigation.setCanOpenDoors(true)` (`Zombie.java:155-170`);
//!   4. the zombie walks into the closed door's slab, is stopped
//!      (`horizontalCollision`, `Entity.java:829`), and `BreakDoorGoal`
//!      starts on the next full `GoalSelector` pass.
//! - A stroll-only trigger is NOT viable: the zombie's stroll is
//!   `WaterAvoidingRandomStrollGoal` (`Zombie.java:127`), which off-water
//!   takes `LandRandomPos.getPos(mob, 10, 7)` with probability 0.999
//!   (`WaterAvoidingRandomStrollGoal.java:29`) and falls back to the base
//!   `DefaultRandomPos.getPos(mob, 10, 7)` (`RandomStrollGoal.java:66-68`)
//!   for the remaining 0.001 (`:10` `PROBABILITY`). Either generator is
//!   best-of-10-attempts over random ±10/±7 directions
//!   (`RandomPos.java:22-28,93-111`, `LandRandomPos.java:19-29`; equal
//!   `getWalkTargetValue` 0.0F weights `PathfinderMob.java:22-28` make the
//!   first valid candidate win; the LandRandomPos path adds the
//!   solid-ground-below stability filter `GoalUtils.isNotStable` =
//!   `PathNavigation.java:411-415`); door-crossing targets are ~3 of the
//!   ~460 valid surface cells, so P(trigger per passing 1/60 roll) ≈ 0.7% —
//!   a 1200-tick window would fail >90% of the time. The attack-path
//!   trigger above is deterministic instead.
//!
//! # Scene geometry (3-cell west pocket + corridor, all rows share it)
//!
//! Flat grass at y=63 (standing surface y=64). Walls (stone, y=64..66): the
//! z=±1 rows run x=−4..4, the x=−4 column seals the pocket west, the x=4
//! column seals the east corridor. Interior: the west pocket cells
//! (−3..−1,64,0) — zombie spawn (−2.5, 64, 0.5) — mid cell (−1,64,0), the
//! door at (0,64,0)+(0,65,0) facing EAST, then corridor cells (1..3,64,0)
//! with the player at (2.5, 64, 0.5).
//!
//! - The spawn AABB (width 0.6 → x∈[−2.8,−2.2], cell −3) and the player
//!   AABB (cell 2) must not overlap ANY wall cell: an entity overlapping a
//!   wall takes `in_wall` damage 1 per 10 ticks (`DamageTypes` registry id
//!   22 in the 26.3 reference sync; stock evidence `goals2_diag3.log`) and
//!   its LOS/AI collapse. The first scene draft sealed the pocket at x=−3
//!   (spawn inside the wall) and every stock row failed on this; the
//!   self-check now asserts no wall overlaps either AABB.
//!
//! - The 2-cell approach corridor is load-bearing for the close-the-door
//!   race: the zombie needs ≈9.6 ticks to walk from spawn (−2.5) to the slab
//!   contact point (−0.3, zombie half-width 0.3 vs the east-facing slab at
//!   x∈[0,3/16] — `DoorBlock.getShape` `DoorBlock.java:63-67` +
//!   `Shapes.rotateHorizontal`), while the close (flag observed → 2×
//!   `set_block` → quiet) lands ≈4-6 ticks after the flag and the zombie
//!   has then walked ≈1.2-1.6 blocks (x ≈ −1.35..−0.89, speed 0.23
//!   `Zombie.java:136`) — safely west of the slab-overlap band
//!   (x < −0.4875 = 3/16 − 0.3, self-check below).
//! - The player is REACHABLE (floor level, path exists through the door
//!   cell) — required for `MeleeAttackGoal.canUse`'s `createPath` to return
//!   a path (an unreachable player yields path=null and the in-range
//!   fallback fails, `MeleeAttackGoal.java:49-51`). Consequence: AFTER the
//!   break completes the zombie can re-acquire (LOS through the doorway)
//!   and eventually attack the player; the exact-sequence row therefore
//!   ends its observation window tightly (stop stage + 2 ticks ≈ S+244) —
//!   the first possible attack is ~S+257+ (re-acquisition roll + 20-tick
//!   `canUse` cooldown + ~12 ticks of walking), outside the frozen event
//!   window (LIMITS).
//! - Confinement for the exact-sequence row: every position the zombie can
//!   hold while the break runs (pressed at −0.3 → distSqr 2.89; mid cell
//!   −0.5 → 3.25) is inside the `closerToCenterThan(2.0)` radius of the
//!   upper-half center (0.5, 65.5, 0.5) (`BreakDoorGoal.java:46`;
//!   `Vec3i.closerToCenterThan` → `distToCenterSqr < 4.0`). A stroll target
//!   ANYWHERE west past the 2.0 radius (e.g. pocket cell −1.5 → 6.25 > 4)
//!   WOULD abort the break — the residual flake class, OBSERVED 2/5
//!   exact-sequence runs (area-doc flake table): the stroll roll (1/60 per
//!   tick, `RandomStrollGoal.java:47`) is ungated in-scene (noActionTime
//!   resets within 32 blocks — `MobCategory.java:16` + `Mob.java:770-777`,
//!   the reset NOT persistence-gated; `BreakDoorGoal`/`DoorInteractGoal`
//!   set no control flags, so `GoalSelector.java:110-127` lets the stroll
//!   start) and can fire ANYWHERE in S..S+242. The earlier ~0.34%/run
//!   bound (gated-window model) is RETRACTED — not supported by
//!   observation (self-check §5 keeps its arithmetic as a loose guard).
//!
//! # Wire-shape note (block-state updates)
//!
//! Two same-section block changes in one tick do NOT produce two
//! `ClientboundBlockUpdatePacket`s on stock: `ChunkHolder.broadcastChanges`
//! (`ChunkHolder.java:204-235`) sends a single `ClientboundSectionBlocksUpdatePacket`
//! when `changedBlocks.size() > 1` (the harness decodes it as
//! `Cb::SectionBlocks { updates }`). The chunk broadcast phase runs BEFORE
//! the entity phase of a server tick (`ServerLevel.tick`: `chunkSource.tick`
//! ≈line 386 precedes `entityTickList.forEach` ≈line 413;
//! `ServerChunkCache.tickChunks` → `broadcastChangedChunks`
//! `ServerChunkCache.java:344-373`), so the phase-order derivation predicts
//! that changes made during the entity phase of tick R flush at tick R+1 —
//! but the M3 live dump shows the single SectionBlocks stamped at R ITSELF.
//! The removal cascade therefore asserts state observations in a [R, R+2]
//! window (covering either stamp) plus a mirrored-state poll, while every
//! DIRECT packet (destruction stages, level events, AddEntity) keeps its
//! exact tick R stamp. `block_updates_at` below accepts both packet shapes
//! so the dual witness is backend-neutral.
//!
//! This module holds ONLY derived constants (each with its `unz/` citation
//! and arithmetic), decoders, scene helpers and self-checks. Scenario bodies
//! live in `edge_ai_goals2_break.rs` and `edge_ai_goals2_gates.rs`.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Event, last_difficulty};
use crate::vanilla_likeness::vanilla::{self, play_cb as cb};

use super::edge_spawn_support::{Summoned, ok, summon, wait_events};

// ---------------------------------------------------------------------------
// BreakDoorGoal constants (re-derived in the self-check at the bottom)
// ---------------------------------------------------------------------------

/// `world/entity/ai/goal/BreakDoorGoal.java:12`:
/// `DEFAULT_DOOR_BREAK_TIME = 240`; `getDoorBreakTime()` (lines 30-32) is
/// `Math.max(240, this.doorBreakTime)`. The zombie builds the 2-arg goal
/// (`Zombie.java:102`: `new BreakDoorGoal(this, DOOR_BREAKING_PREDICATE)` ->
/// constructor lines 17-21 sets `doorBreakTime = -1`), so the effective
/// break time is `max(240, -1) = 240` ticks.
pub(super) const DOOR_BREAK_TIME: i32 = 240;

/// Stage cadence: `tick()` (`BreakDoorGoal.java:55-78`) computes
/// `progress = (int)((float)breakTime / (float)240 * 10.0F)` and sends
/// `destroyBlockProgress(id, doorPos, progress)` whenever it differs from
/// `lastBreakProgress` (initial -1, line 18). The float progression flips
/// exactly at `breakTime = 24k` (self-check §1 re-runs the Java expression
/// in Rust f32), so stage k goes out on goal-tick S + 24k − 1. The goal
/// ticks EVERY server tick (`requiresUpdateEveryTick() = true`,
/// `DoorInteractGoal.java:98-100`, honored by `tickRunningGoals(false)` on
/// the odd-parity passes, `GoalSelector.java:132-146` + `Mob.java:793-800`);
/// stage 0 goes out on S itself (first tick: progress 0 != lastBreakProgress
/// -1). S is always a FULL `GoalSelector.tick()` pass (start() only runs
/// there, `GoalSelector.java:104-130`).
pub(super) const STAGE_INTERVAL: i32 = 24;

/// Removal tick offset: `breakTime == getDoorBreakTime()`
/// (`BreakDoorGoal.java:73-77`) first holds at breakTime 240 = goal-tick
/// S+239: that tick runs `removeBlock(doorPos, false)` + `levelEvent(1021,
/// doorPos, 0)` + `levelEvent(2001, doorPos, Block.getId(getBlockState(doorPos)))`
/// — the state is read AFTER removal, so the 2001 data is the AIR state id 0.
pub(super) const REMOVAL_OFFSET: i64 = 239;

/// Stop offset: `canContinueToUse` (`BreakDoorGoal.java:45-48`) fails when
/// `breakTime > 240`. The cleanup that calls `stop()` (->
/// `destroyBlockProgress(id, doorPos, -1)`, lines 50-53) runs only in the
/// FULL `GoalSelector.tick()` cleanup phase (`GoalSelector.java:90-102`),
/// which `Mob.serverAiStep` runs when `(tickCount + id) % 2 == 0`
/// (`Mob.java:791-807`). S is a full pass; breakTime is 241 at S+240 and
/// 242 at S+241 (both still tick — odd parity ticks running goals); the
/// first cleanup seeing `242 <= 240` fail is the full pass at S+242: stage
/// -1 lands exactly at S+242.
pub(super) const STOP_OFFSET: i64 = 242;

/// `BreakDoorGoal.java:46`: `doorPos.closerToCenterThan(mob.position(),
/// 2.0D)` — strictly-less-than squared distance from the door-block CENTER
/// (`Vec3i.closerToCenterThan` -> `distToCenterSqr < dist*dist`, 4.0).
pub(super) const CONTINUE_RADIUS: f64 = 2.0;
pub(super) const CONTINUE_RADIUS_SQR: f64 = 4.0;

/// `DoorInteractGoal.java:63-70`: the canUse node scan accepts a candidate
/// while `mob.distanceToSqr(doorPos.x, mob.y, doorPos.z) <= 2.25` and sets
/// `doorPos = (node.x, node.y + 1, node.z)` — the UPPER half for a
/// floor-level doorway node (nodes sit at the mob's standing height). All
/// break packets key on the upper half (0,65,0).
pub(super) const NODE_SCAN_RADIUS_SQR: f64 = 2.25;

/// `world/entity/ai/goal/target/TargetGoal.java:32,62-66`: with `mustSee`,
/// retention drops the target once `++unseenTicks > reducedTickDelay(60)`
/// = 30 (`Goal.java:52-54`). `canContinueToUse` runs only on the FULL pass
/// cleanup (every 2 server ticks), so the memory spans ≈60 ticks of no LOS —
/// this is why the close-the-door trigger must let `BreakDoorGoal` start
/// within ≈60 ticks of the close (it starts ≈4-8; see module doc).
pub(super) const UNSEEN_MEMORY_REDUCED: i32 = 30;
pub(super) const UNSEEN_MEMORY_TICKS: i32 = 60;

/// `ai/goal/target/NearestAttackableTargetGoal.java:19,38-45`: acquisition
/// rolls `random.nextInt(reducedTickDelay(10)=5) != 0 -> skip` = 1/5 per
/// eligible full target pass. P(no acquisition in W ticks) ≤ (4/5)^(W/2):
/// 5.4e-8 at W=150.
pub(super) const ACQ_ROLL_INTERVAL: usize = 5;

/// `ai/goal/RandomStrollGoal.java:11,20-27,43,47-49`: stroll rolls
/// `random.nextInt(reducedTickDelay(120)=60) == 0` = 1/60 per eligible full
/// pass (`:47-49`); `checkNoActionTime` is true via the constructor chain
/// (`:20-27`) but the ≥100 gate (`:43`) never blocks while a player is
/// within `noDespawnDistance` = 32 (`MobCategory.java:16`; `Mob.checkDespawn`
/// `Mob.java:770-778` resets `noActionTime` — the reset branch does NOT
/// require persistence). P(no passing roll in W ticks) ≤ (59/60)^(W/2).
pub(super) const STROLL_ROLL_INTERVAL: usize = 60;

/// `BreakDoorGoal.java:57-63`: every tick with probability 1/20
/// (`nextInt(20) == 0`) the goal emits `levelEvent(1019, doorPos, 0)`
/// (`LevelEvent.java:21` SOUND_ZOMBIE_WOODEN_DOOR) and, unless already
/// swinging, `swingForAttack(getUsedItemHand())`. The goal ticks 242 times
/// (S..S+241): P(no 1019 in the whole break) = (19/20)^242 ≈ 4.07e-6.
pub(super) const SWING_ROLL_INTERVAL: usize = 20;
pub(super) const BREAK_TICKS_ROLLED: i64 = 242;

/// `world/entity/monster/zombie/Zombie.java:91-93`:
/// `DOOR_BREAKING_PREDICATE = dx -> dx == Difficulty.HARD`;
/// `world/Difficulty.java:14`: PEACEFUL 0, EASY 1, NORMAL 2, HARD 3.
pub(super) const DIFFICULTY_HARD: u8 = 3;
pub(super) const DIFFICULTY_NORMAL: u8 = 2;
pub(super) const DIFFICULTY_EASY: u8 = 1;

/// `BreakDoorGoal.java:36`: canUse ANDs
/// `getGameRules().get(GameRules.MOB_GRIEFING)`; `GameRules.java:56`:
/// `registerBoolean("mob_griefing", MOBS, true)` — default true.
pub(super) const GRIEFING_RULE: &str = "mob_griefing";

/// Removal cascade (all synchronous inside the goal tick at R=S+239):
/// `Level.removeBlock` (`Level.java:261-265`) = `setBlock(pos, air, 3)`
/// with `updateLimit` 512 (`LevelWriter.java:14-19`); the shape update
/// (`Level.java:243-248`: `blockState.updateNeighbourShapes(this, pos,
/// updateFlags & -34 = 2, 511)` -> `BlockBehaviour.java:1129-1141` ->
/// `NeighborUpdater.executeShapeUpdate` `NeighborUpdater.java:41-62`,
/// synchronous) reaches the LOWER half via `DoorBlock.updateShape`
/// (`DoorBlock.java:70-74`: vertical same-column neighbour whose state is
/// another door half -> `neighbourState.setValue(HALF, half)`; a non-door
/// neighbour state (AIR) -> `Blocks.AIR.defaultBlockState()`), and
/// `Block.updateOrDestroy` (`Block.java:232-243`) turns the AIR result into
/// `level.destroyBlock(lowerPos, dropResources=(2 & 32)==0 -> true, null,
/// 511)` (`Level.java:268-286`):
/// 1. `spawnDestroyParticles` -> `levelEvent(null, 2001, lowerPos,
///    getId(oak_lower_closed))` (`Block.java:496-502`) — a 2001 packet at
///    the LOWER half with the PRE-removal state id;
/// 2. `dropResources` -> loot table `data/minecraft/loot_table/blocks/
///    oak_door.json` (entry condition `match_block state half=lower` ->
///    exactly 1 `minecraft:oak_door`) -> `Block.popResource` (`Block.java:
///    389-398`): AddEntity at cell center ±0.25 (x/z), y = 64.5 ±0.25 −
///    ITEM halfHeight;
/// 3. `setBlock(lower, air, 3, 511)` (state flush deferred, module doc);
/// 4. async `gameEvent(BLOCK_DESTROY)` (no asserted packet).
/// Then the goal itself sends `levelEvent(1021, upper, 0)`
/// (`LevelEvent.java:23` SOUND_ZOMBIE_DOOR_CRASH) and `levelEvent(2001,
/// upper, air-id 0)`. Level-event delivery: `ServerLevel.levelEvent`
/// (`ServerLevel.java:1173-1183`) broadcasts to players within 64 blocks
/// (global=false). Direct-packet seq order at R:
/// destruction(10) < 2001@lower < AddEntity(item) < 1021 < 2001@upper.
pub(super) const LEVEL_EVENT_ZOMBIE_WOODEN_DOOR: i32 = 1019;
pub(super) const LEVEL_EVENT_ZOMBIE_DOOR_CRASH: i32 = 1021;
pub(super) const LEVEL_EVENT_PARTICLES_AND_SOUND_DESTROY_BLOCK: i32 = 2001;

// ---------------------------------------------------------------------------
// Scene geometry (flat grass y=63, standing surface y=64)
// ---------------------------------------------------------------------------

/// Pocket cell (−3,64,0): the zombie's spawn (AABB x∈[−2.8,−2.2], fully
/// inside this cell — no wall may overlap it, see `walls()`). Sealed west
/// (x=−4 column) and at z=±1; open only east through cells (−2..−1,64,0)
/// and the door.
pub(super) const ZOMBIE_SPAWN: [f64; 3] = [-2.5, 64.0, 0.5];
/// Door halves under test; `doorPos` in every packet is the UPPER half
/// (see `NODE_SCAN_RADIUS_SQR`).
pub(super) const DOOR_LOWER: [i32; 3] = [0, 64, 0];
pub(super) const DOOR_UPPER: [i32; 3] = [0, 65, 0];
/// Upper-half block center — the `closerToCenterThan` reference point.
pub(super) const DOOR_UPPER_CENTER: [f64; 3] = [0.5, 65.5, 0.5];
/// Player post: floor level in the east corridor, REACHABLE through the
/// door cell (required for `MeleeAttackGoal.canUse`'s `createPath`,
/// `MeleeAttackGoal.java:47-51`).
pub(super) const PLAYER_POST: [f64; 3] = [2.5, 64.0, 0.5];
/// Zombie eye height 1.74 (`EntityTypes.java:349` sized(0.6,1.95)
/// eyeHeight(1.74)); player eye 1.62 (`EntityTypes.java:354`).
pub(super) const ZOMBIE_EYE_Y: f64 = 64.0 + 1.74;
pub(super) const PLAYER_EYE_Y: f64 = 64.0 + 1.62;
/// Position-evidence threshold for the gate rows: the synced x must
/// eventually reach this band. Spawn is −2.5, so ≥1.6 blocks of travel are
/// proven; the pressed position is −0.3 (AABB half-width 0.3 against the
/// east-facing slab at x∈[0,3/16]). Position sync lags ≤3 ticks
/// (`EntityType.java:517` update interval) ≈0.7 blocks, and the approach is
/// eastward-monotone, so observed ≥ −0.9 implies actual ≥ −0.9.
pub(super) const REACHED_X: f64 = -0.9;
/// The zombie must stay WEST of this x while the door is closed and it has
/// no door-passing path (iron / no-NBT rows): the mid-cell node center is
/// −0.5, so −0.25 leaves a 0.25 margin against legitimate movement while
/// proving the door cell (x≥0) was never entered.
pub(super) const NEVER_PAST_X: f64 = -0.25;
/// Zombie walking speed 0.23 (`Zombie.java:136` MOVEMENT_SPEED).
pub(super) const ZOMBIE_SPEED: f64 = 0.23;

/// Every wall block of the scene (stone): the z=±1 rows run x=−4..4
/// (pocket sides, doorway sides, corridor sides), the x=−4 column seals the
/// pocket west, the x=4 column seals the corridor east (and blocks any
/// re-acquisition LOS once the break completes). Count: 9 x-values × 2 z ×
/// 3 y = 54, + 3 + 3 = 60. The west column is x=−4, NOT x=−3: the spawn
/// AABB ([-2.8,-2.2] in x) must stay clear of every wall cell — an entity
/// overlapping a wall takes `in_wall` damage 1 per 10 ticks (DamageTypes
/// registry id 22 in the 26.3 reference sync; stock evidence
/// `goals2_diag3.log`) and its LOS/AI collapse. The self-check below
/// asserts no wall overlaps the spawn or player AABB.
pub(super) fn walls() -> Vec<[i32; 3]> {
    let mut v = Vec::new();
    for x in -4..=4 {
        for z in [-1, 1] {
            for y in 64..=66 {
                v.push([x, y, z]);
            }
        }
    }
    for y in 64..=66 {
        v.push([-4, y, 0]); // pocket west wall
        v.push([4, y, 0]); // corridor east wall
    }
    v
}

// ---------------------------------------------------------------------------
// Decoders
// ---------------------------------------------------------------------------

/// `ClientboundBlockDestructionPacket`
/// (`network/protocol/game/ClientboundBlockDestructionPacket.java:15-45`):
/// VarInt entityId, BlockPos, UnsignedByte progress — the harness decodes
/// progress as i8 (`harness/packets.rs`), so −1 is the `stop()` clear
/// (`BreakDoorGoal.java:52`). Filtered to one entity id: (tick, seq, pos,
/// progress).
pub(super) fn block_destructions(ev: &[Event], id: i32) -> Vec<(u64, usize, [i32; 3], i8)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::BlockDestruction {
                id: i,
                pos,
                progress,
            } if *i == id => Some((e.tick, e.seq, *pos, *progress)),
            _ => None,
        })
        .collect()
}

/// `ClientboundSwingAnimationPacket`
/// (`network/protocol/game/ClientboundSwingAnimationPacket.java:12-16`):
/// VarInt entityId + `InteractionHand` idMapper VarInt (`InteractionHand.java:13,18`
/// — MAIN_HAND 0) + `SwingAnimation` = (SwingAnimationType idMapper VarInt,
/// VarInt duration) (`SwingAnimationType.java:14,18`: NONE 0, WHACK 1, STAB 2;
/// `SwingAnimation.java:13`: DEFAULT = (WHACK, 6)). Emitted by
/// `Mob.swingForAttack` (`Mob.java:1607-1610`) with
/// `ItemStack.getAttackAnimation` (`ItemStack.java:1121-1123`) = DEFAULT for
/// the bare zombie's empty hand. The harness keeps unlisted packet ids as
/// `Cb::Other { id, len }` with the post-id payload in `Event.raw`; the id
/// is `cb::SWING_ANIMATION` = 0x7b. Decode: (tick, seq, entity, hand, type,
/// duration).
pub(super) fn swing_animations(ev: &[Event]) -> Vec<(u64, usize, i32, i32, i32, i32)> {
    ev.iter()
        .filter(|e| e.id == cb::SWING_ANIMATION && matches!(e.pkt, Cb::Other { .. }))
        .filter_map(|e| {
            let mut r = Rd::new(&e.raw);
            let entity = r.varint().ok()?;
            let hand = r.varint().ok()?;
            let kind = r.varint().ok()?;
            let duration = r.varint().ok()?;
            r.finish().ok()?;
            Some((e.tick, e.seq, entity, hand, kind, duration))
        })
        .collect()
}

/// Block-state observations for `pos` carried by `Cb::BlockUpdate` OR
/// `Cb::SectionBlocks` entries (stock batches >1 same-section change per
/// tick into a section packet — `ChunkHolder.java:204-235`; module doc):
/// (tick, state id).
pub(super) fn block_updates_at(ev: &[Event], pos: [i32; 3]) -> Vec<(u64, i32)> {
    let mut out = Vec::new();
    for e in ev {
        match &e.pkt {
            Cb::BlockUpdate { pos: p, state } if *p == pos => out.push((e.tick, *state)),
            Cb::SectionBlocks { updates } => {
                out.extend(
                    updates
                        .iter()
                        .filter(|(p, _)| *p == pos)
                        .map(|(_, s)| (e.tick, *s)),
                );
            }
            _ => {}
        }
    }
    out
}

/// LevelEvent packets of `kind` with every decoded field:
/// (tick, seq, pos, data, global).
pub(super) fn level_events_full(ev: &[Event], kind: i32) -> Vec<(u64, usize, [i32; 3], i32, bool)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::LevelEvent {
                kind: k,
                pos,
                data,
                global,
            } if *k == kind => Some((e.tick, e.seq, *pos, *data, *global)),
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Door state ids (datagen-derived; round-trip checked in the self-check)
// ---------------------------------------------------------------------------

pub(super) struct DoorStates {
    pub oak_lower_closed: i32,
    pub oak_upper_closed: i32,
    pub oak_lower_open: i32,
    pub oak_upper_open: i32,
    pub iron_lower_closed: i32,
    pub iron_upper_closed: i32,
    pub iron_lower_open: i32,
    pub iron_upper_open: i32,
    pub air: i32,
}

/// Facing is pinned to `east` for every fixture: `Shapes.rotateHorizontal`
/// (`Shapes.java:335-345`) + the NORTH slab `box(0,0,13,16,16,16)`
/// (`DoorBlock.java:49` + `Block.boxZ`) map to the WEST edge slab for
/// facing=east (closed), i.e. the slab faces the approaching zombie and
/// stops it OUTSIDE the door block (x contact −0.3). The datagen-derived
/// state table (`generated/ids.rs`, reduced by `scripts/vanilla_likeness/
/// derive.py` — the AUTHORING-approved expectation source) is resolved at
/// runtime via `vanilla::state` and round-tripped through
/// `vanilla::describe_state` in the self-check; nothing is hardcoded.
pub(super) fn door_states() -> DoorStates {
    let s = |name: &str, half: &str, open: bool| {
        vanilla::state(
            name,
            &[
                ("facing", "east"),
                ("half", half),
                ("open", if open { "true" } else { "false" }),
            ],
        )
    };
    DoorStates {
        oak_lower_closed: s("oak_door", "lower", false),
        oak_upper_closed: s("oak_door", "upper", false),
        oak_lower_open: s("oak_door", "lower", true),
        oak_upper_open: s("oak_door", "upper", true),
        iron_lower_closed: s("iron_door", "lower", false),
        iron_upper_closed: s("iron_door", "upper", false),
        iron_lower_open: s("iron_door", "lower", true),
        iron_upper_open: s("iron_door", "upper", true),
        air: vanilla::default_state("air"),
    }
}

// ---------------------------------------------------------------------------
// Client-state readers (guards released immediately — never hold `st()`
// across another state-reading helper)
// ---------------------------------------------------------------------------

/// The client's mirrored block state at `pos`.
pub(super) fn mirrored_block(c: &Client, pos: [i32; 3]) -> Option<i32> {
    c.st().block(pos)
}

/// The entity's last server-synced position as the client sees it.
pub(super) fn synced_pos(c: &Client, id: i32) -> Option<[f64; 3]> {
    c.st().entities.get(&id).map(|e| e.pos)
}

/// The aggressive bit (value 4) of synched data index 15
/// (`DATA_MOB_FLAGS_ID`, `Mob.java:103,1434-1438`; index derivation in the
/// self-check §6) in any `SetEntityData` for `id` in `ev`. Set by
/// `MeleeAttackGoal.start` (`MeleeAttackGoal.java:80-86`; setter `:83`) ->
/// `setAggressive(true)`) — the wire witness that target acquisition and
/// the attack-path start happened.
pub(super) fn aggressive_seen(ev: &[Event], id: i32) -> bool {
    crate::vanilla_likeness::entities::edge_spawn_support::data_values(ev, id, 15)
        .iter()
        .any(|(_, v)| matches!(v, MetaValue::Byte(b) if b & 4 != 0))
}

// ---------------------------------------------------------------------------
// Scene plumbing (preconditions only — never the behaviour under test)
// ---------------------------------------------------------------------------

/// Builds the scene AROUND a client still standing at HOME (0.5,64,0.5 —
/// which IS the door cell): walls first (none overlap HOME), then the
/// player moves to `PLAYER_POST`, THEN the door fixtures — SmolMC's
/// `edit_terrain` refuses an edit whose collision box would land inside a
/// live player (`harness/mod.rs` "Busy" exhaustion panic), so the player
/// must vacate the door cell before the door exists.
pub(super) async fn build_scene(b: &Backend, c: &Client, door: &str, open: bool) {
    super::edge_spawn_support::blocks(b, &walls(), "stone").await;
    b.move_player(
        c,
        super::edge_spawn_support::OP,
        PLAYER_POST,
        Some((0.0, 0.0)),
    )
    .await;
    set_door(b, c, door, open).await;
}

/// Sets both door halves to `open` (fixtures: precondition/control only).
/// Stock `/setblock` uses flags `2|256` (`SetBlockCommand.java:65`), so the
/// first half also mirrors the second through `DoorBlock.updateShape`
/// (`DoorBlock.java:70-74`); the explicit second set is harmless (same
/// state, still resent — `Level.java:226-233`). SmolMC has no mirroring;
/// both halves are set explicitly either way.
///
/// CROSS-TYPE SWAP WARNING: stock `BlockInput.place:77-84` runs the
/// requested state through `Block.updateFromNeighbourShapes` BEFORE
/// placement (flags `2|256` lack bit 16), so replacing one door type with
/// another yields the NEIGHBOUR's block type with the command's defined
/// properties overlaid (`overwriteWithDefinedProperties:84`): `/setblock
/// oak_door[open=true]` onto a closed iron half settles as
/// `iron_door[open=true]` (state 8522, evidence `goals2_diag4.log`: both
/// halves iron+open, stable over 40 ticks). Placement onto non-door
/// neighbours is clean because the cascade returns AIR and `place:80-82`
/// falls back to the requested state. To swap types, call `clear_door`
/// first.
pub(super) async fn set_door(b: &Backend, _c: &Client, door: &str, open: bool) {
    let o = if open { "true" } else { "false" };
    b.set_block(
        DOOR_LOWER,
        door,
        &[("facing", "east"), ("half", "lower"), ("open", o)],
    )
    .await;
    b.set_block(
        DOOR_UPPER,
        door,
        &[("facing", "east"), ("half", "upper"), ("open", o)],
    )
    .await;
    b.quiet().await;
}

/// Clears both door halves to air (upper first, then lower — no orphaned
/// half survives). Required before a CROSS-TYPE door swap: stock's
/// `BlockInput.place:77-84` transforms the requested state through
/// `updateFromNeighbourShapes` against the existing door pair, so placing
/// oak onto iron settles as iron-with-the-command's-properties (see
/// `set_door`'s CROSS-TYPE SWAP WARNING). Air placement is clean because
/// the cascade returns air and `place:80-82` falls back to the requested
/// state.
pub(super) async fn clear_door(b: &Backend) {
    b.set_block(DOOR_UPPER, "air", &[]).await;
    b.set_block(DOOR_LOWER, "air", &[]).await;
    b.quiet().await;
}

/// `{CanBreakDoors:true,PersistenceRequired:true}` — `/summon <kind> <pos>
/// <nbt>` passes `finalize=false` (`SummonCommand.java:46,66-71`), so
/// `finalizeSpawn` and its random `canBreakDoors`/leader rolls
/// (`Zombie.java:458,509-516`) never run; the NBT is read by
/// `readAdditionalSaveData` (`Zombie.java:378-383`) -> `setCanBreakDoors(true)`
/// (`Zombie.java:155-170`: registers `breakDoorGoal` at priority 1 +
/// `navigation.setCanOpenDoors(true)`). `PersistenceRequired` only removes
/// despawn ambiguity. A bare `"{}"` summon leaves `canBreakDoors=false`
/// (goal never registered, `canOpenDoors` stays false).
pub(super) const ZOMBIE_NBT: &str = "{CanBreakDoors:true,PersistenceRequired:true}";
pub(super) const BARE_NBT: &str = "{}";

pub(super) async fn summon_zombie(b: &Backend, c: &Client, nbt: &str) -> Summoned {
    summon(b, c, "zombie", ZOMBIE_SPAWN, nbt).await
}

/// Bounded wait for the aggressive-flag witness (target acquisition +
/// `MeleeAttackGoal.start`). Window 150 ticks: P(miss) ≤ (4/5)^75 ≈ 5.4e-8.
/// NOTE: `step_until` (per-tick advancing), NOT `wait_events` — on stock
/// `wait_events` polls WITHOUT advancing server time (frozen world), so an
/// AI-state witness could never arrive there.
pub(super) async fn wait_aggressive(b: &Backend, c: &Client, zid: i32, max: u64) {
    let m = c.mark();
    super::edge_spawn_support::step_until(
        b,
        c,
        m,
        max,
        &format!(
            "the zombie acquires the player and starts its attack path \
             (aggressive flag, data 15 bit 4, within {max} ticks)"
        ),
        move |ev| aggressive_seen(ev, zid),
    )
    .await;
}

/// Bounded wait for the zombie's synced position to reach the door-approach
/// band (`x >= REACHED_X`) — the "trigger state was reached" evidence for
/// the gate rows (module doc: non-vacuous, ≥1.6 blocks of travel from
/// spawn).
pub(super) async fn wait_reached_door(b: &Backend, c: &Client, zid: i32, max: u64) {
    b.until(
        c,
        max,
        &format!("the zombie reaches the door-approach band (synced x >= {REACHED_X})"),
        move |st| {
            st.entities
                .get(&zid)
                .map_or(false, |e| e.pos[0] >= REACHED_X)
        },
    )
    .await;
}

/// `/difficulty <name>` must succeed and the joining player must receive
/// `ChangeDifficulty(id)` (`MinecraftServer.setDifficulty` ->
/// `sendDifficultyUpdate`; SmolMC mirrors both, `commands/gamerule.rs:165-184`).
/// NOTE: `/difficulty easy` FAILS when the world already is easy (same-value
/// rejection, `commands/gamerule.rs:212-217` mirrors vanilla
/// `DifficultyCommand`) — EASY rows must NOT run it; they rely on the
/// dedicated-server default (`DedicatedServerProperties.java:125`) and check
/// the join-time packet on stock only (the `edge_mobs_support` pattern).
pub(super) async fn set_difficulty(b: &Backend, c: &Client, name: &str, id: u8) {
    // Mark BEFORE the command: SmolMC flushes the ChangeDifficulty packet
    // in the same response stream as the success SystemChat (observed in
    // run goals2_smol1: event id 10 at the command's own tick), so a mark
    // taken after `ok()` would start the wait window past the packet.
    let m = c.mark();
    ok(
        b,
        c,
        &format!("difficulty {name}"),
        "commands.difficulty.success",
    )
    .await;
    wait_events(
        b,
        c,
        m,
        10,
        &format!("ChangeDifficulty({id}) after /difficulty {name}"),
        |ev| last_difficulty(ev) == Some(id),
    )
    .await;
}

/// `/gamerule mob_griefing <value>` must succeed with `commands.gamerule.set`
/// (SmolMC `commands/gamerule.rs:146`; vanilla `GameRuleCommand` — setting
/// the current value fails with `not_set`, so callers only ever flip).
pub(super) async fn set_griefing(b: &Backend, c: &Client, value: &str) {
    ok(
        b,
        c,
        &format!("gamerule {GRIEFING_RULE} {value}"),
        "commands.gamerule.set",
    )
    .await;
}
// ---------------------------------------------------------------------------
// Self-checks (independent recomputation; no SmolMC value is ever an input)
// ---------------------------------------------------------------------------

#[test]
fn edge_ai_goals2_support_self_check() {
    // ---- 1. The exact float progression of BreakDoorGoal.tick ----------
    // Java: `(int) ((float) breakTime / (float) 240 * 10.0F)`. Rust f32 is
    // IEEE-754 single precision like Java float, and Rust's `as i32`
    // truncates like Java's `(int)` cast (ties round-to-even on both), so
    // this reproduces the wire values bit-for-bit.
    let progress = |b: i32| -> i32 { (((b as f32) / 240.0f32) * 10.0f32) as i32 };
    // Stage k first appears at breakTime 24k and NOT at 24k-1, every k.
    for k in 0..=10i32 {
        assert_eq!(progress(24 * k), k, "progress at breakTime {}", 24 * k);
        if k > 0 {
            assert_eq!(
                progress(24 * k - 1),
                k - 1,
                "progress just below the boundary {}",
                24 * k
            );
        }
    }
    // Post-removal ticks keep progress pinned at 10 (no new stage packet
    // until stop()): breakTime 241 and 242 both map to 10.
    assert_eq!(progress(241), 10);
    assert_eq!(progress(242), 10);
    // The full emitted sequence for one uninterrupted break: stage 0 at S
    // (first tick: progress 0 != lastBreakProgress -1, BreakDoorGoal.java:18),
    // stage k at S+24k-1, -1 at S+242.
    let mut expected: Vec<(i64, i8)> = vec![(0, 0)];
    for k in 1..=10i32 {
        expected.push(((STAGE_INTERVAL * k) as i64 - 1, k as i8));
    }
    expected.push((STOP_OFFSET, -1));
    assert_eq!(expected.len(), 12);
    assert_eq!(expected[1], (23, 1));
    assert_eq!(expected[10], (REMOVAL_OFFSET, 10)); // removal shares stage 10
    assert_eq!(expected[11], (242, -1));
    assert_eq!(expected[11].0, BREAK_TICKS_ROLLED); // last 1019-eligible tick + 1

    // ---- 2. Constant cross-checks (each anchored above) ---------------
    assert_eq!(STAGE_INTERVAL, DOOR_BREAK_TIME / 10);
    assert_eq!(CONTINUE_RADIUS_SQR, CONTINUE_RADIUS * CONTINUE_RADIUS);
    assert_eq!(NODE_SCAN_RADIUS_SQR, 2.25);
    assert_eq!(UNSEEN_MEMORY_TICKS, UNSEEN_MEMORY_REDUCED * 2); // full-pass counting
    assert_eq!(ACQ_ROLL_INTERVAL, 5); // reducedTickDelay(10)
    assert_eq!(STROLL_ROLL_INTERVAL, 60); // reducedTickDelay(120)
    assert_eq!(SWING_ROLL_INTERVAL, 20);
    assert_eq!(GRIEFING_RULE, "mob_griefing");
    assert_eq!(
        (
            LEVEL_EVENT_ZOMBIE_WOODEN_DOOR,
            LEVEL_EVENT_ZOMBIE_DOOR_CRASH,
            LEVEL_EVENT_PARTICLES_AND_SOUND_DESTROY_BLOCK
        ),
        (1019, 1021, 2001)
    );
    assert_eq!(
        (DIFFICULTY_EASY, DIFFICULTY_NORMAL, DIFFICULTY_HARD),
        (1, 2, 3)
    );

    // ---- 3. Geometry: walls, confinement, close-the-door race ----------
    let w = walls();
    assert_eq!(w.len(), 60, "wall count: 9*2*3 + 3 + 3");
    for p in &w {
        // No wall on the spawn cell, the pocket, mid cell, door cells, the
        // cell above the door, the corridor cells or the player post.
        assert_ne!(*p, [-3, 64, 0]);
        assert_ne!(*p, [-2, 64, 0]);
        assert_ne!(*p, [-1, 64, 0]);
        assert_ne!(*p, DOOR_LOWER);
        assert_ne!(*p, DOOR_UPPER);
        assert_ne!(*p, [0, 66, 0]);
        for x in 1..=3 {
            assert_ne!(*p, [x, 64, 0]);
        }
        assert_ne!(*p, [2, 64, 0]);
    }
    // REGRESSION GUARD (the in_wall trap): no wall may overlap the zombie
    // spawn AABB (x∈[-2.8,-2.2], y∈[64,65.95], z∈[0.2,0.8]) or the player
    // post AABB (x∈[2.2,2.8], same y/z). An entity spawned inside a wall
    // takes `in_wall` damage 1/10 ticks and its LOS/AI collapse — that was
    // the first scene's fatal defect (west wall at x=-3).
    let aabb_hit = |cell: [i32; 3], ex: (f64, f64)| -> bool {
        let cx = cell[0] as f64;
        let cy = cell[1] as f64;
        let cz = cell[2] as f64;
        // Entity AABB: x in `ex`, y in [64, 65.95], z in [0.2, 0.8].
        cx < ex.1 && cx + 1.0 > ex.0 && cy < 65.95 && cy + 1.0 > 64.0 && cz < 0.8 && cz + 1.0 > 0.2
    };
    for p in &w {
        assert!(
            !aabb_hit(*p, (-2.8, -2.2)),
            "wall {p:?} overlaps the zombie spawn AABB (in_wall trap)"
        );
        assert!(
            !aabb_hit(*p, (2.2, 2.8)),
            "wall {p:?} overlaps the player post AABB"
        );
    }
    // The pocket is sealed: every non-door neighbour of the spawn cell
    // (-3,64,0) within the structure is a wall.
    let is_wall = |p: [i32; 3]| w.contains(&p);
    assert!(is_wall([-4, 64, 0]) && is_wall([-4, 65, 0]) && is_wall([-4, 66, 0]));
    assert!(is_wall([-3, 64, -1]) && is_wall([-3, 65, -1]) && is_wall([-3, 66, -1]));
    assert!(is_wall([-3, 64, 1]) && is_wall([-3, 65, 1]) && is_wall([-3, 66, 1]));
    assert!(is_wall([-1, 64, -1]) && is_wall([-1, 64, 1]));
    assert!(is_wall([0, 64, -1]) && is_wall([0, 64, 1]));
    assert!(!is_wall([0, 66, 0]));
    // Corridor sealed east.
    assert!(is_wall([4, 64, 0]) && is_wall([4, 65, 0]) && is_wall([4, 66, 0]));

    // Confinement radius (closerToCenterThan 2.0 around (0.5,65.5,0.5)):
    let dist_sqr = |p: [f64; 3]| -> f64 {
        let d = [
            p[0] - DOOR_UPPER_CENTER[0],
            p[1] - DOOR_UPPER_CENTER[1],
            p[2] - DOOR_UPPER_CENTER[2],
        ];
        d[0] * d[0] + d[1] * d[1] + d[2] * d[2]
    };
    // Pressed against the east-facing slab (contact center -0.3):
    assert!((dist_sqr([-0.3, 64.0, 0.5]) - 2.89).abs() < 1e-9);
    assert!(dist_sqr([-0.3, 64.0, 0.5]) < CONTINUE_RADIUS_SQR);
    // Mid-cell node center (-0.5):
    assert!((dist_sqr([-0.5, 64.0, 0.5]) - 3.25).abs() < 1e-9);
    assert!(dist_sqr([-0.5, 64.0, 0.5]) < CONTINUE_RADIUS_SQR);
    // Pocket cell center (-1.5): OUTSIDE the radius — the documented
    // west-stroll-drag flake class (module doc + LIMITS).
    assert!(dist_sqr([-1.5, 64.0, 0.5]) > CONTINUE_RADIUS_SQR); // 4+2.25=6.25

    // Close-the-door race: spawn -2.5, slab contact -0.3 (AABB half-width
    // 0.3 vs slab west face x=0), speed 0.23:
    let ticks_to_slab = (-0.3 - ZOMBIE_SPAWN[0]) / ZOMBIE_SPEED; // 2.2/0.23
    assert!((ticks_to_slab - 2.2 / 0.23).abs() < 1e-9);
    assert!(
        ticks_to_slab > 9.5,
        "zombie needs >9.5 ticks to reach the slab"
    );
    // Close latency budget: flag observed -> 2x set_block -> quiet lands
    // ≈4-6 ticks; the zombie then stands at spawn + speed*(latency+1):
    let closest_at_close = ZOMBIE_SPAWN[0] + ZOMBIE_SPEED * 7.0; // worst case 7 ticks
    assert!(
        closest_at_close < -0.4875,
        "zombie must stay west of the slab-overlap band: {closest_at_close}"
    );
    assert!(
        closest_at_close < -0.3,
        "and west of slab contact: {closest_at_close}"
    );

    // ---- 4. LOS through the OPEN doorway (acquisition geometry) --------
    // Ray zombie eye (-2.5, 65.74, 0.5) -> player eye (2.5, 65.62, 0.5),
    // z constant 0.5. The open-door slabs lie at the z EDGES of the door
    // cells (facing=east open -> 90-degree rotation, DoorBlock.getShape
    // DoorBlock.java:63-67): z bands [0,3/16] and [13/16,1]; the ray at
    // z=0.5 clears both by 0.3125. Height: the ray must pass through the
    // doorway opening (y in [64,66]) at the door column:
    let ray_y = |x: f64| -> f64 {
        let t = (x - ZOMBIE_SPAWN[0]) / (PLAYER_POST[0] - ZOMBIE_SPAWN[0]);
        ZOMBIE_EYE_Y + t * (PLAYER_EYE_Y - ZOMBIE_EYE_Y)
    };
    assert!(
        ray_y(0.0) > 64.0 && ray_y(0.0) < 66.0,
        "ray through doorway at x=0: {}",
        ray_y(0.0)
    );
    assert!(
        ray_y(1.0) > 64.0 && ray_y(1.0) < 66.0,
        "ray through doorway at x=1: {}",
        ray_y(1.0)
    );
    let slab_clearance = 0.5 - 3.0 / 16.0; // z=0.5 vs the nearest open-slab band edge
    assert!(
        slab_clearance > 0.3,
        "ray clears the open slabs by {slab_clearance}"
    );
    // The CLOSED door must block this same floor-level ray (why the door
    // has to start open for acquisition): at the door column the ray is
    // inside y in [64,66] where the closed slab spans the full face.
    assert!(ray_y(0.5) > 65.0 && ray_y(0.5) < 66.0);

    // ---- 5. Probability bounds quoted in the scenario windows ----------
    // P(no acquisition roll passes in 150 ticks) <= (4/5)^75.
    let acq: f64 = (4.0f64 / 5.0f64).powf(75.0);
    assert!(acq < 6e-8, "{acq}");
    // P(no passing stroll roll in 1200 ticks) <= (59/60)^600.
    let stroll: f64 = (59.0f64 / 60.0f64).powf(600.0);
    assert!(stroll < 5e-5, "{stroll}");
    // P(no 1019 over the 242 break ticks) = (19/20)^242.
    let e1019: f64 = (19.0f64 / 20.0f64).powf(242.0);
    assert!(e1019 < 5e-6, "{e1019}");
    // West-drift flake class — CORRECTED MECHANISM: the stroll roll
    // (1/60 per tick, RandomStrollGoal.java:47) is ungated in-scene
    // (noActionTime resets within 32 blocks — MobCategory.java:16 +
    // Mob.java:770-777; BreakDoorGoal/DoorInteractGoal set no control
    // flags, so GoalSelector.java:110-127 lets the stroll start), so it
    // can fire ANYWHERE in S..S+242 with ANY westward target; OBSERVED
    // 2/5 exact-sequence drifts (area-doc flake table). The arithmetic
    // below is the RETRACTED gated-window model (pocket-cell 1/460 x 1.55
    // rolls) kept ONLY as a loose sanity guard on the quantity — it is
    // NOT the observed bound.
    let drag: f64 = (1.0f64 / 460.0f64) * 1.55;
    assert!(drag < 5e-3, "{drag}");

    // ---- 6. Entity-data index derivation (aggressive flag) -------------
    // Entity defines 8 synched ids (Entity.java:338-345), LivingEntity 7
    // more (LivingEntity.java:184-190 declaration order), so Mob's
    // DATA_MOB_FLAGS_ID (Mob.java:103) is index 8+7 = 15. Cross-confirmed
    // by SmolMC's production encoder (protocol-777/src/pvp.rs:527-535:
    // packet 0x65, index byte 15, value 4 = bit 4 = aggressive,
    // Mob.java:1434-1438).
    assert_eq!(8 + 7, 15);
    assert_eq!(4i8, 1 << 2); // bit value of setAggressive (Mob.java:1437)

    // ---- 7. Door state ids round-trip ----------------------------------
    let st = door_states();
    assert_eq!(st.air, 0);
    assert!(vanilla::describe_state(st.oak_lower_closed).starts_with("oak_door["));
    assert!(vanilla::describe_state(st.oak_upper_closed).contains("half=upper"));
    assert!(vanilla::describe_state(st.oak_lower_closed).contains("half=lower"));
    assert!(vanilla::describe_state(st.oak_lower_open).contains("open=true"));
    assert!(vanilla::describe_state(st.oak_lower_closed).contains("open=false"));
    assert!(vanilla::describe_state(st.iron_upper_closed).contains("open=false"));
    assert!(vanilla::describe_state(st.iron_lower_closed).starts_with("iron_door["));
    assert!(vanilla::describe_state(st.iron_lower_open).contains("open=true"));
    for id in [
        st.oak_lower_closed,
        st.oak_upper_closed,
        st.oak_lower_open,
        st.oak_upper_open,
        st.iron_lower_closed,
        st.iron_upper_closed,
        st.iron_lower_open,
        st.iron_upper_open,
    ] {
        assert!(vanilla::describe_state(id).contains("facing=east"));
    }
    assert_ne!(st.oak_lower_closed, st.oak_lower_open);
    assert_ne!(st.oak_upper_closed, st.oak_upper_open);
    assert_ne!(st.oak_lower_closed, st.oak_upper_closed);
    assert_ne!(st.iron_lower_closed, st.oak_lower_closed);
    assert_ne!(st.iron_lower_open, st.oak_lower_open);
}
