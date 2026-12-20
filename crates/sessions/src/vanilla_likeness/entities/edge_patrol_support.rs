//! `entities::edge_patrol_support` — shared helpers + the full source-citation
//! map for the PATROL + CAPTAIN family (coverage-ledger Tier 2 #2, M81-M82).
//!
//! # The mechanism (every expectation below traces to a `unz/net/minecraft/**`
//! path; the area doc `entities-edge_patrol.md` carries the coverage matrix)
//!
//! 1. **PatrolSpawner** (`world/level/levelgen/PatrolSpawner.java`, registered
//!    OVERWORLD-only in `server/MinecraftServer.java:448-450`):
//!    `tick(level, spawnEnemies)` :24-74 — gates in order: `spawnEnemies` :25
//!    (`ServerChunkCache.java:68,420,587-589` <- `MinecraftServer.updateMobSpawningFlags`
//!    :1437-1445 <- `ServerLevel.isSpawningMonsters` :1924-1926 = the
//!    `do_mob_spawning` AND `do_monsters` gamerules, refreshed at startup
//!    :598 and on `/difficulty` :1425-1431); `GameRules.SPAWN_PATROLS` :26
//!    (`GameRules.java:74` `spawn_patrols` default true); the `nextTick`
//!    countdown :29-31 — the field starts at 0 (:19) so the FIRST `tick()`
//!    call fires immediately (0-1 = -1 <= 0) and then resets
//!    `nextTick += 12000 + random.nextInt(1200)` (cycle 12000..13199);
//!    `isBrightOutside()` :32 (`Level.java:355-357`: no fixed time AND
//!    `skyDarken < 4`, `skyDarken = (int)(15.0F - SKY_LIGHT_LEVEL)` :524);
//!    the 1/5 roll `random.nextInt(5) == 0` :33; `players().size() >= 1`
//!    :34-36 with a random non-spectator player :37-39;
//!    `!isCloseToVillage(player.blockPosition(), 2)` :40
//!    (`ServerLevel.java:1608-1610` — POI-section distance <= 2); the spawn
//!    offset `(24 + nextInt(24)) * ±1` per axis :41-43 (24..47 blocks);
//!    `hasChunksAt(spawnPos ± 10)` :46; `CAN_PILLAGER_PATROL_SPAWN` at the
//!    spawn pos :47 (`EnvironmentAttributes.java:66` default TRUE;
//!    `OverworldBiomes.java:240` mushroomFields FALSE; EARLY_GAME timeline
//!    `Timelines.java:114-116` keyframes (0,false) (120000,true) with the AND
//!    modifier and the boolean constant-step lerp (`BooleanModifier.java:47-49`
//!    `ofConstant` = `LerpFunction.java:13,36-39` `ofStep(1.0)`) → FALSE for
//!    overworld totalTicks in [0, 120000), TRUE at >= 120000; the flat
//!    reference world's biome is PLAINS (`FlatLevelGeneratorSettings.java:48`
//!    codec fallback) which does not override the attribute;
//!    `groupSize = (int) ceil(effectiveDifficulty) + 1` :48
//!    (`DifficultyInstance.java:24-26,41-59`: peaceful 0; else
//!    `baseId * (0.75 + globalScale + localScale)`, `globalScale =
//!    clamp((totalGameTime-72000)/1440000, 0, 1) * 0.25`,
//!    `localScale = clamp(localGameTime/3600000,0,1)*(hard?1:0.75) +
//!    clamp(moonBrightness*0.25, 0, globalScale)`, easy halves localScale;
//!    `Difficulty.java:13` ids peaceful 0 / easy 1 / normal 2 / hard 3 — at
//!    world start (totalGameTime 0) the moon term clamps to [0,0] = 0, so
//!    easy 0.75 -> ceil 1 -> group 2, normal 1.5 -> ceil 2 -> group 3,
//!    hard 2.25 -> ceil 3 -> group 4); the member loop :50-62 (i == 0 is the
//!    LEADER: `setPatrolLeader(true)` + `findPatrolTarget()` on failure of
//!    the first member BREAKS :52-55; per-member jitter
//!    `nextInt(5) - nextInt(5)` = -4..+4 :60-61); `spawnPatrolMember` :76-100
//!    (`NaturalSpawner.isValidEmptySpawnBlock` — not full-collision, no
//!    signal source, no fluid, not PREVENT_MOB_SPAWNING_INSIDE, not
//!    dangerous; `PatrollingMonster.checkPatrollingMonsterSpawnRules` :84-86
//!    — BLOCK brightness > 8 rejects, else `checkAnyLightMonsterSpawnRules`
//!    (`Monster.java:108-110`) = `checkMobSpawnRules` (`Mob.java:883-887`) =
//!    the block below is a valid spawn; `EntitySpawnReason.PATROL` ->
//!    `finalizeSpawn` -> `patrolling = true` (:77-79), members get NO
//!    patrol target — only the leader calls `findPatrolTarget` :87-90).
//!
//! 2. **PatrollingMonster** (`world/entity/monster/PatrollingMonster.java`):
//!    hierarchy `Raider extends PatrollingMonster` (`Raider.java:46`),
//!    `AbstractIllager extends Raider` (:13), Pillager/Vindicator extend
//!    AbstractIllager, Evoker extends SpellcasterIllager, Witch/Ravager
//!    extend Raider — all five are PatrollingMonsters; `canBeLeader()` true
//!    (:62-64), Witch FALSE (`Witch.java:255-257`), Ravager FALSE
//!    (`Ravager.java:365-367`). NBT state (:47-60): `patrol_target`
//!    (`BlockPos.CODEC` = INT_STREAM 3 ints; the SNBT summon form is
//!    `[I;x,y,z]` — semicolon after the `I` type prefix, COMMAS between the
//!    elements, the form the green slices use for `UUIDUtil.CODEC` arrays
//!    (`edge_drops_support.rs:463-466`, `edge_persist_support.rs:442-445`).
//!    Two wrong forms fail differently: `[I,x,y,z]` (all commas) parses as a
//!    LIST of strings, the codec decode fails, `EntityType` logs
//!    "Serialization errors: Failed to decode value ... from field
//!    'patrol_target'" and the field stays NULL while the summon still
//!    succeeds — the root cause of the first group-witness run
//!    (`patrol_stock_group1.log` + reference-server logs); `[I;x;y;z]`
//!    (all semicolons) is a PARSE error (`argument.literal.incorrect`).
//!    Booleans `PatrolLeader`, `Patrolling` load via `getBooleanOr` :55-60
//!    unharmed). `finalizeSpawn` :67-82: the
//!    6% captain roll (:68: `spawnReason != PATROL && != EVENT && !=
//!    STRUCTURE && level.getRandom().nextFloat() < 0.06F && canBeLeader()`);
//!    a patrol leader gets HEAD = `Raid.getOminousBannerInstance`
//!    (`Raid.java:704-705` = template.create() = the `white_banner` item
//!    carrying `getBannerComponentPatch` :689-700 — the patch VALUE contract
//!    is owned by `edge_raid_bossbar/waves`, cited not re-pinned) +
//!    `setDropChance(HEAD, 2.0F)` (:72-75); reason PATROL -> `patrolling`
//!    :77-79. `removeWhenFarAway` :89-91 (`!patrolling || distSqr > 16384.0`
//!    — patrolling mobs never despawn within 128^2; consumed by
//!    `Mob.checkDespawn` :754-780 — despawn-adjacent, `edge_spawn_despawn`
//!    owns that boundary). `findPatrolTarget` :119-122 (target within
//!    -500+nextInt(1000) per axis). `canJoinPatrol` true (:115-117);
//!    `Raider.canJoinPatrol = !hasActiveRaid()` (`Raider.java:149-151`).
//!
//! 3. **LongDistancePatrolGoal** (`PatrollingMonster.java:132-212`, inner
//!    class — the 26.3 name for what older versions call the patrol move
//!    goal; registered at priority 4 with the MOVE flag, :41-44, speed
//!    modifier 0.7 and LEADER speed 0.595, :43; pillager base movement
//!    speed 0.35, `Pillager.java:86`). `canUse` :149-153:
//!    `isPatrolling() && getTarget() == null && !hasControllingPassenger() &&
//!    hasPatrolTarget() && gameTime >= cooldownUntil`. `tick` :162-198 runs
//!    its body ONLY when `navigation.isDone()` (:166;
//!    `PathNavigation.java:363-365` — `path == null || path.isDone()`, TRUE
//!    at spawn because no path exists yet): companions =
//!    `findPatrolCompanions` :200-204 (PatrollingMonsters within
//!    `bbox.inflate(16)`, `canJoinPatrol()`, not self); then
//!    (a) `isPatrolling() && companions.isEmpty()` -> `setPatrolling(false)`
//!    — a LONE patroller's patrol ENDS on the first navigation-done tick
//!    (:169-170); (b) leader && target `closerToCenterThan(position, 10.0)`
//!    -> `findPatrolTarget` (new random target) :171-172; (c) else the
//!    waypoint branch: `longDistanceTarget = Vec3.atBottomCenterOf(target)`;
//!    `distance = self - longDistanceTarget`; `longDistanceTarget +=
//!    distance.yRot(90.0F).scale(0.4)` (:174-178) — NOTE: `Vec3.yRot` takes
//!    RADIANS (`Vec3.java:248` `yRot(final float radians)`), so the argument
//!    90.0F is 90 RADIANS (~5156.6 degrees), NOT 90 degrees: cos(90.0) =
//!    -0.4480736161291702, sin(90.0) = 0.8939966636005579, and the rotation
//!    is `x' = x*cos + z*sin`, `z' = z*cos - x*sin` (`Vec3.java:248-255`);
//!    `moveTarget = normalize(longDistanceTarget - self) * 10 + self` (:179);
//!    `pathTarget = BlockPos.containing(moveTarget)` then heightmap
//!    `MOTION_BLOCKING_NO_LEAVES` (:180-182 — flat reference world: grass at
//!    y 63, heightmap value **64** — the heightmap stores `y + 1`, the first
//!    position ABOVE the highest matching block: `world/level/levelgen/
//!    Heightmap.java:84,117,126` `setHeight(x, z, y + 1)`; predicate :178-179
//!    `BLOCKS_MOTION_IN_HEIGHTMAP_NO_LEAVES`; empirically confirmed by the
//!    group-5 broadcast value `[I; 37, 64, -31]`); `moveTo(pathTarget, leader ?
//!    0.595 : 0.7)` (:183; reach 1 — `PathNavigation.moveTo` :183-185 ->
//!    `createPath(x, y, z, 1)`); on failure `moveRandomly` (:184, :206-211,
//!    offset -8+nextInt(16)) + cooldown `gameTime + 200`
//!    (`NAVIGATION_FAILED_COOLDOWN` :134,185); on success && leader ->
//!    EVERY companion gets `setPatrolTarget(pathTarget)` (:186-194) — the
//!    LEADER ROUTING broadcast (and `setPatrolTarget` :93-96 also sets
//!    `patrolling = true`, waking a targetless companion's goal).
//!
//! 4. **SummonCommand** (`server/commands/SummonCommand.java`): the grammar
//!    :37-45 — `/summon <type>` and `/summon <type> <pos>` pass
//!    `finalize = true`, `/summon <type> <pos> <nbt>` passes `finalize =
//!    false`; `createEntity` :49-83: bounds + peaceful check (:52-54 —
//!    `isAllowedInPeaceful`; all five illagers are `.notInPeaceful()`,
//!    `EntityTypes.java:218,291,303,339,343`); `EntityType.loadEntityRecursive`
//!    (:59-63 — applies the NBT via `load`/`readAdditionalSaveData`,
//!    `EntityType.java:340-397` + `loadStaticEntity` -> `create` only, NO
//!    `finalizeSpawn` inside); `snapTo(pos)`; then
//!    `if (finalize && entity instanceof Mob) mob.finalizeSpawn(level,
//!    currentDifficulty, EntitySpawnReason.COMMAND, null)` (:71-75);
//!    `tryAddFreshEntityWithPassengers` (:77). Consequences: a PLAIN summon
//!    runs `finalizeSpawn` with reason COMMAND (the 6% roll is ACTIVE —
//!    COMMAND is not in the PATROL/EVENT/STRUCTURE exclusion set — and
//!    `Pillager.finalizeSpawn` :147-159 adds the CROSSBOW mainhand); an NBT
//!    summon applies the patrol flags but grants NO equipment (the banner
//!    cannot be NBT-faked — it comes only from `finalizeSpawn`).
//!
//! 5. **Banner drop chance 2.0** (`Mob.java`, `DropChances.java`):
//!    `setDropChance(slot, percent)` = `dropChances.withEquipmentChance`
//!    (`Mob.java:1200-1203`); `DropChances.DEFAULT` = 0.085 per slot
//!    (`DropChances.java:15-17`); `isPreserved(slot) = chance > 1.0F`
//!    (:56-58) — 2.0 is PRESERVED; death drop `dropCustomDeathLoot`
//!    (`Mob.java:968-1000`): drop iff
//!    `!empty && !PREVENT_EQUIPMENT_DROP && (killedByPlayer || preserve) &&
//!    nextFloat() < dropChance` (:993) — chance 2.0 makes the comparison
//!    always true, and `preserve` removes the killer requirement: the
//!    captain's banner drops GUARANTEED on any death. The banner item has NO
//!    durability (`Blocks.java:1080-1082` — no `durability(...)` property),
//!    so the damageable branch (:995-997) is skipped — it drops pristine.
//!    `spawnAtLocation(level, stack)` = offset (0,0,0) (`Entity.java:2426-2438`)
//!    — the drop lands exactly at the captain's position. Death removal:
//!    `LivingEntity.kill` (:319-322 `genericKill`, MAX_VALUE) -> `die()` at
//!    command time; `tickDeath` (:579-586 region — `++deathTime; deathTime
//!    >= 20` -> EntityEvent 60 + `remove(KILLED)`), and frozen-server mobs
//!    tick ONLY on stepped iterations, so REMOVE lands at kill_tick + 20
//!    exactly under the step driver.
//!
//! 6. **XP interaction** (cited, owned elsewhere): `getBaseExperienceReward`
//!    (`Mob.java:345-365`) adds 1+nextInt(3) per non-empty equipment slot
//!    with `dropChance <= 1.0` — the captain's banner (2.0) adds NOTHING, the
//!    crossbow (0.085) adds 1..3 (RNG); the XP/orb surface belongs to the
//!    XP slices, not here.
//!
//! 7. **mobGriefing**: the patrol family has NO mobGriefing interaction —
//!    `PatrolSpawner`, `PatrollingMonster` and `LongDistancePatrolGoal` touch
//!    no blocks. (Adjacent context, not patrol behavior: the vindicator
//!    door-break goal IS griefing-gated — `BreakDoorGoal.java:36` requires
//!    `GameRules.MOB_GRIEFING` — but that is a combat-context goal of the
//!    vindicator mob, registered on every vindicator
//!    (`Vindicator.java` registerGoals priority 2), not part of the patrol
//!    movement contract.)
//!
//! 8. **RandomStrollGoal noise and how the group scenarios stay deterministic**
//!    (`world/entity/ai/goal/RandomStrollGoal.java`): every patrol-capable mob
//!    registers a stroll goal — pillager/vindicator/evoker
//!    `RandomStrollGoal(this, 0.6)` interval 120 (`Pillager.java:76` etc.),
//!    witch/ravager `WaterAvoidingRandomStrollGoal` (:71/:87). `canUse` :38-58:
//!    blocked once `getNoActionTime() >= 100` (:43), else a `1/reducedTickDelay(120)`
//!    = 1/60 roll (:46, `Goal.reducedTickDelay` = `positiveCeilDiv(ticks, 2)`),
//!    then `DefaultRandomPos.getPos(mob, 10, 7)` — a candidate within ±10 x/z.
//!    The FULL goal-selector tick (the only place `canUse` is checked) runs on
//!    ALTERNATE ticks only: `Mob.serverAiStep` :791-807 ticks the full selector
//!    when `(tickCount + id) % 2 == 0` (or tickCount <= 1), otherwise only
//!    `tickRunningGoals(false)` — so the effective trigger rate is ~1/120 per
//!    tick. `noActionTime` increments every `serverAiStep` (:785) and is RESET
//!    to 0 by `Mob.checkDespawn` :775-776 while the nearest player is within
//!    `noDespawnDistance` = 32 blocks (strict `<`, `MobCategory.java:16`;
//!    checkDespawn runs every tick for unfrozen entities,
//!    `ServerLevel.java:413-417`) — so a mob WITHIN 32 of the player is
//!    stroll-eligible FOREVER (~1/120 per tick), and a mob BEYOND 32 blocks has
//!    its stroll window close permanently at tick 100. Consequences for this
//!    slice: (a) a mob with a VALID patrol target never strolls —
//!    `LongDistancePatrolGoal` (priority 4) preempts the stroll (priority 8)
//!    inside the same tick: `GoalSelector` start loop locks MOVE, and
//!    `WrappedGoal.canBeReplacedBy` = `isInterruptable() && priority <` —
//!    `Goal.isInterruptable()` defaults TRUE (`Goal.java:21-23`) — so a
//!    target-bearing patroller walks deterministically; (b) a TARGETLESS
//!    pillager cannot be kept still reliably (~57% stroll chance within its
//!    first 100 ticks) — the group scenarios therefore pin stationary controls
//!    with `NoAI:1b` (`Mob.java:126,459` — `isEffectiveAi()` false,
//!    `LivingEntity.java:3261-3263` skips `serverAiStep` entirely; a NoAI
//!    pillager still COUNTS as a patrol companion — the companion search
//!    `getEntitiesOfClass(PatrollingMonster.class, ...)` :200-204 is instance-
//!    based) and observe wake/end state through `/data get` (section 9) instead
//!    of motion.
//!
//! 9. **NBT state observation via `/data get entity`** — the routing broadcast
//!    and the companion-gated patrol end are SERVER-SIDE state with no wire
//!    packet of their own; both are observable exactly through the data
//!    commands: `EntityDataAccessor.getData()` =
//!    `NbtPredicate.getEntityTagToCompare(entity)` = `entity.saveWithoutId`
//!    (`EntityDataAccessor.java:71-74`, `NbtPredicate.java:44-52`) — the FULL
//!    live save including `patrol_target`/`Patrolling`/`PatrolLeader`
//!    (`PatrollingMonster.addAdditionalSaveData` :47-52; `putBoolean` stores
//!    unconditionally, `CompoundTag.putBoolean` — `0b`/`1b` both present).
//!    `data get entity <uuid> <path>`: path match -> success
//!    `commands.data.entity.query` = "%s has the following entity data: %s"
//!    (`lang/en_us.json:2760`) with `NbtUtils.toPrettyComponent` — an
//!    IntArrayTag prints `[I; 37, 64, -31]` (LIST_OPEN `[`, INT_ARRAY_PREFIX
//!    `I`, LIST_TYPE_SEPARATOR `;`, ELEMENT_SPACING " ", ELEMENT_SEPARATOR ",",
//!    `TextComponentTagVisitor.java:128-143,377-379`); a ByteTag prints `1b`
//!    (:79-81 + BYTE_SUFFIX). Path miss -> `arguments.nbtpath.nothing_found` =
//!    "Found no elements matching %s" (`lang/en_us.json:421`, thrown by
//!    `NbtPathArgument` before `getSingleTag`). UUID targets parse in
//!    `EntitySelectorParser.parseNameOrUUID` :309-318. The harness runs
//!    console commands and captures the resolved English console line via
//!    `Stock::run(cmd, expect)` (`harness/stock.rs:617-624`) — the established
//!    idiom (`animal_food_matrix.rs:97-125`). Attribution: `setPatrolling(false)`
//!    has exactly ONE call site — the companion-gate end branch
//!    (`PatrollingMonster.java:170`) — so `Patrolling:0b` in the live tag
//!    proves the gate fired.
//!
//! # SmolMC surface reality (the uniform SETUP mask ENT-edge_patrol-01)
//!
//! RE-VERIFIED AT UNMASK WAVE U12 (pin `0e4e320`, 2026-12-20) — the mask
//! STANDS for every row of this family; the old blanket claims were stale
//! and are corrected here (mask-ID-identical text edit, moving-target
//! ruling):
//!
//! - **PILLAGER is absent from the 39-kind roster.** `MobKind`
//!   (`replication/mobs.rs:44`) + `from_name` (:175-219, 39 arms) roster
//!   vindicator (:187), evoker (:188) and witch (:192) — the old "no illager
//!   MobKind" claim is stale AS WRITTEN — but NOT pillager (grep "pillager"
//!   over mobs.rs/handlers.rs/lib.rs: zero hits) and not ravager. Every row
//!   of this family summons pillager (C5's in-scenario control batch
//!   included), so `/summon minecraft:pillager` misses the roster and
//!   replies `commands.summon.failed` (`commands/handlers.rs:1505-1506`,
//!   the check that PRECEDES the peaceful gate :1509-1510). The non-mob
//!   surface (`handlers.rs:1284` `summoned()` — tnt/lightning_bolt/
//!   projectiles/displays) has no pillager either.
//! - **The patrol NBT fields are still dropped.** Summon NBT is parsed
//!   broadly now (handlers.rs:1512-1533: equipment/body/stand/hang/veh/
//!   creeper flags, owner, NoAI, fixed UUID, health, anger, Air,
//!   Moistness) — the old "mob NBT is never applied" claim is stale — but
//!   NONE of `patrol_target`/`Patrolling`/`PatrolLeader`/`OnGround` is in
//!   the field list (grep over handlers.rs + replication*: zero hits), so
//!   the group rows' setup premise stays unestablishable (U2 ruling:
//!   dropped-NBT premise = setup-blocked).
//! - **The worldgen claims hold** (scout-unverified — verified at this
//!   pin): no PatrolSpawner code anywhere (grep: zero hits); `spawn_patrols`
//!   exists only as a stored gamerule value (`gamerules.rs:122`, no
//!   consumer, owned by `world::gamerules_catalog`); no village/POI/
//!   structure/jigsaw generation (grep matches are false positives:
//!   timeline ids, the HeroOfTheVillage effect, scoreboard criteria,
//!   block-tag lists).
//! - **C2's kill driver is also absent**: `/kill` (handlers.rs:661) kills
//!   players + `@e[type=<mob>]` selector mobs; there is no per-entity UUID
//!   kill (the U1 `/damage @e` player-only selector + U2 R9a notfound
//!   precedent class).
//!
//! The family is therefore a roster/NBT/structure-surface mask, NOT a
//! reachable-path parity failure: every scenario is stock-first (`dual!`),
//! the SmolMC twin panics at [`require_surface`] with the uniform mask, and
//! the stock witness carries the contract.
//!
//! # Stock-side unwitnessability of the PatrolSpawner cycle (cost exclusion)
//!
//! A live patrol spawn needs, on the stock reference backend: the first
//! `tick()` fires at world-load tick ~1 with ZERO players (the playerCount
//! gate :34-36 fails — the harness joins after boot; `pause-when-empty-
//! seconds=0`), consuming the 1/5 roll; the next opportunity is 12000..13199
//! ticks later; AND `CAN_PILLAGER_PATROL_SPAWN` is FALSE until totalTicks
//! 120000 (EARLY_GAME) — the first player-eligible opportunity is >= 120000
//! ticks (~100 minutes of stepped game time; hours of real stepping at the
//! G4 driver rate). Excluded on the `Raid.RAID_TIMEOUT` cost precedent
//! (`entities-edge_raid.md` Not-covered). The full derivation lives in the
//! area doc; the spawner family is delivered as a source matrix, not tests.

use super::edge_drops_support::DATA_8;
use super::edge_phys_support::{Via, track};
use super::edge_spawn_support::{Env, NOON, setup, uuid_string};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, Stack};
use crate::vanilla_likeness::harness::{Client, Event};
use crate::vanilla_likeness::vanilla;

/// The scenario environment: natural spawning OFF (stock `gamerule spawn_mobs
/// false` — which also sets `spawnEnemies` false via
/// `ServerLevel.isSpawningMonsters`, killing PatrolSpawner interference for
/// good), noon, creative observer (hostiles never target it —
/// `Player.canBeSeenAsEnemy`).
pub(super) const PATROL_ENV: Env = Env {
    natural: false,
    time: NOON,
    creative: true,
};

/// The uniform SETUP mask of the whole patrol family (ENT-edge_patrol-01).
/// Every scenario calls this FIRST: on SmolMC it panics with the mask
/// (the documented roster/NBT/worldgen surface limit — see the module
/// header's U12 re-verification), on stock it is a no-op and the scenario
/// runs the vanilla contract. U12 ruling: every row of this family is
/// setup-blocked at the PILLAGER roster surface (the rows summon pillager —
/// NOT the rostered vindicator/evoker/witch — and C5's positive control is
/// pillagers too), so the mask re-masks with the corrected pin wording.
pub(super) fn require_surface(b: &Backend, what: &str) {
    if !b.is_stock() {
        panic!(
            "SETUP MASK (ENT-edge_patrol-01): edge_patrol {what} — SmolMC \
             has no patrol surface: /summon has no PILLAGER MobKind \
             (replication/mobs.rs:44 + from_name :175-219 — 39-kind roster \
             that DOES roster vindicator :187/evoker :188/witch :192, so \
             the old blanket 'no illager' claim was stale; pillager/ravager \
             are absent → commands.summon.failed at \
             commands/handlers.rs:1505-1506, the check preceding the \
             peaceful gate :1509-1510), the patrol NBT fields \
             (patrol_target/Patrolling/PatrolLeader/OnGround) are not in \
             the (otherwise broad, handlers.rs:1512-1533) summon-NBT field \
             list — still dropped (U2 ruling), and there is no \
             PatrolSpawner/village/POI/structure worldgen (spawn_patrols is \
             a stored gamerule value only, gamerules.rs:122 — verified at \
             pin 0e4e320); the vanilla contract asserted below is \
             stock-witnessed only"
        );
    }
}

/// The stock console `kill <uuid>` (the G4 `kill_uuid` shape, with this
/// slice's mask message). Unreachable on SmolMC (`require_surface` fires
/// first).
pub(super) async fn kill_uuid_stock(b: &Backend, uuid: [u8; 16]) {
    let u = uuid_string(uuid);
    match b {
        Backend::Stock(s) => {
            s.run(&format!("kill {u}"), "Killed").await;
        }
        Backend::SmolMc(_) => {
            panic!(
                "MISSING FUNCTIONALITY: edge_patrol kill_uuid_stock — \
                 SmolMC has no patrol captain to kill (the scenario's summon \
                 mask fired first)"
            );
        }
    }
}

/// Joins the operator through the shared `setup` and asserts the uniform mask
/// gate; returns the client.
pub(super) async fn patrol_setup(b: &Backend, what: &str) -> Client {
    require_surface(b, what);
    setup(b, PATROL_ENV).await
}

/// Merged per-entity equipment slot map from the Equipment events in `ev`:
/// entity id -> slot -> (item name, component ids present).
pub(super) fn equipment_map(
    ev: &[Event],
) -> std::collections::HashMap<i32, std::collections::HashMap<u8, (String, Vec<i32>)>> {
    let mut slots_of: std::collections::HashMap<
        i32,
        std::collections::HashMap<u8, (String, Vec<i32>)>,
    > = std::collections::HashMap::new();
    for e in ev.iter().filter(|e| matches!(e.pkt, Cb::Equipment { .. })) {
        if let Cb::Equipment { id, slots } = &e.pkt {
            let entry = slots_of.entry(*id).or_default();
            for (slot, stack) in slots {
                entry.insert(
                    *slot,
                    (
                        stack.name().to_string(),
                        stack.components.iter().map(|(i, _)| *i).collect(),
                    ),
                );
            }
        }
    }
    slots_of
}

/// The four component ids of `Raid.getBannerComponentPatch`
/// (`Raid.java:689-700`) — the ominous-banner identity. Value-level ground
/// truth is owned by `edge_raid_bossbar/waves` (wire-verified values recorded
/// in `entities-edge_raid.md` Open questions 1); this slice asserts PRESENCE
/// in the patrol-captain contexts (HEAD equipment + the guaranteed drop).
pub(super) fn banner_patch_component_ids() -> Vec<i32> {
    vec![
        vanilla::component_id("banner_patterns"),
        vanilla::component_id("tooltip_display"),
        vanilla::component_id("item_name"),
        vanilla::component_id("rarity"),
    ]
}

/// The navigation target of the FIRST waypoint leg of
/// `LongDistancePatrolGoal.tick` (`PatrollingMonster.java:174-183`) for a mob
/// standing at `self_pos` (feet) with NBT `patrol_target` block `target`, on
/// the flat reference profile whose `MOTION_BLOCKING_NO_LEAVES` heightmap is
/// `heightmap_y` (64 on the flat reference profile — the heightmap stores
/// `y + 1`, the first position above the highest matching block:
/// `world/level/levelgen/Heightmap.java:84,117,126` `setHeight(x, z, y + 1)`):
///   ldt        = Vec3.atBottomCenterOf(target) = (x+0.5, y, z+0.5)  (:174,
///                `Vec3.atBottomCenterOf` :63-65 -> `atLowerCornerWithOffset`
///                keeps the Vec3i y integral)
///   distance   = self - ldt                                        (:175-176)
///   waypoint   = ldt + distance.yRot(90.0F).scale(0.4)             (:178) —
///                90 RADIANS (see module header section 3): cos(90.0) =
///                -0.4480736161291702, sin(90.0) = 0.8939966636005579;
///                `x' = x*cos + z*sin`, `z' = z*cos - x*sin`
///                (`Vec3.java:248-255`)
///   moveTarget = self + normalize(waypoint - self) * 10            (:179)
///   pathTarget = BlockPos.containing(moveTarget)                   (:180 —
///                floors every axis), then `getHeightmapPos`         (:182 —
///                the y component becomes `heightmap_y`)
/// Used only for bounded arrival tolerances (pathfinder reach 1, :183-185),
/// never as an exact-path claim. The 90-rad vs 90-degree variants land
/// ~1.41 apart after the 10-projection and floor — below the 3.0 arrival
/// tolerance, so the tolerance witnesses do NOT discriminate; G2's
/// EXACT-value gate DOES (a degrees variant yields [I; 36, 64, -32] vs the
/// observed [I; 37, 64, -31]) — the semantics are structurally pinned by
/// the helper's construction (citation) + that exact gate. (A dedicated
/// radians-to-degrees mutant is an optional tracked follow-up, not run.)
pub(super) fn first_path_target(
    self_pos: [f64; 3],
    target: [i32; 3],
    heightmap_y: i32,
) -> [i32; 3] {
    let ldt = [
        target[0] as f64 + 0.5,
        target[1] as f64,
        target[2] as f64 + 0.5,
    ];
    let d = [
        self_pos[0] - ldt[0],
        self_pos[1] - ldt[1],
        self_pos[2] - ldt[2],
    ];
    let c = 90.0f64.cos();
    let s = 90.0f64.sin();
    let rot = [d[0] * c + d[2] * s, d[1], d[2] * c - d[0] * s];
    let wp = [
        ldt[0] + rot[0] * 0.4,
        ldt[1] + rot[1] * 0.4,
        ldt[2] + rot[2] * 0.4,
    ];
    let dir = [
        wp[0] - self_pos[0],
        wp[1] - self_pos[1],
        wp[2] - self_pos[2],
    ];
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    let mt = [
        self_pos[0] + dir[0] / len * 10.0,
        self_pos[1] + dir[1] / len * 10.0,
        self_pos[2] + dir[2] / len * 10.0,
    ];
    // BlockPos.containing floors every axis; the heightmap replaces y.
    [mt[0].floor() as i32, heightmap_y, mt[2].floor() as i32]
}

/// Max deviation of entity `id` from `start` across all post-Add position
/// reports in `ev` (0.0 when the entity never reported a new position —
/// stationary).
pub(super) fn max_deviation(ev: &[Event], id: i32, start: [f64; 3]) -> f64 {
    let reports = track(&ev, id);
    reports
        .iter()
        .filter(|r| r.via != Via::Add)
        .map(|r| {
            let dx = r.pos[0] - start[0];
            let dy = r.pos[1] - start[1];
            let dz = r.pos[2] - start[2];
            (dx * dx + dy * dy + dz * dz).sqrt()
        })
        .fold(0.0, f64::max)
}

/// Max +z displacement of entity `id` (vanilla +z = SOUTH): max over reports
/// of `pos.z - start.z` (0.0 when stationary). The G1 walk signal — the
/// computed legs carry the walker from z -30.5 toward the target at z -10.5,
/// i.e. monotonically +z while the patrol is alive.
pub(super) fn max_plus_z(ev: &[Event], id: i32, start: [f64; 3]) -> f64 {
    let reports = track(&ev, id);
    reports
        .iter()
        .map(|r| r.pos[2] - start[2])
        .fold(0.0, f64::max)
}

/// The stack of item entity `id` at data index `DATA_8` (the ItemEntity item
/// slot, `edge_drops_support.rs:64,313-321`), from the LAST EntityData packet
/// carrying it in `ev`.
pub(super) fn dropped_stack<'a>(ev: &'a [Event], id: i32) -> Option<&'a Stack> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == id => values.iter().find_map(|(k, v)| match v {
            MetaValue::Stack(s) if *k == DATA_8 => Some(s),
            _ => None,
        }),
        _ => None,
    })
}
