//! `entities::edge_patrol_group` — the PATROL GROUP family: the
//! `LongDistancePatrolGoal` waypoint walk, the leader's companion routing
//! broadcast, and the companion-gated patrol end. Full source citations:
//! `edge_patrol_support.rs` module doc (sections 2, 3, 8, 9); coverage matrix
//! + traps: `docs/vanilla-likeness/areas/entities-edge_patrol.md`.
//!
//! Every scenario is stock-first (`dual!`): the SmolMC twin panics at
//! `require_surface` with the uniform SETUP mask ENT-edge_patrol-01.
//!
//! # Determinism strategy (revisions 2-3 — root causes of the first two
//! group runs)
//!
//! The first stock run (`patrol_stock_group1.log`, 0/3 passed) and the second
//! (`patrol_stock_group4.log`, 1/3 passed — G3 only) failed for three
//! independent reasons, all root-caused in `unz/`:
//!
//! 1. **The SNBT summon syntax was wrong.** `patrol_target:[I,0,63,-11]`
//!    (commas) parses as a LIST of strings — the reference-server log shows
//!    `EntityType` logging `Serialization errors: Failed to decode value
//!    '["I",0,63,-11]' from field 'patrol_target': Some elements are not
//!    ints` while the summon still succeeds; the field stays NULL, the patrol
//!    goal's `canUse` (:152 `hasPatrolTarget()`) never passes, and no mob
//!    ever walked. The correct SNBT int-array form is `[I;x,y,z]` —
//!    semicolon after the `I` type prefix, commas between elements (the
//!    `[I;x;y;z]` all-semicolon variant is a PARSE error —
//!    `patrol_stock_group3.log`). Every NBT summon in this file uses it.
//!
//! 2. **`RandomStrollGoal` noise contaminates motion assertions on targetless
//!    pillagers.** All five patrol-capable mobs register a stroll goal; its
//!    `canUse` rolls 1/60 on every OTHER tick (`Mob.serverAiStep` :791-807
//!    parity — effective ~1/120 per tick) while `noActionTime < 100`
//!    (`RandomStrollGoal.java:43`), and `Mob.checkDespawn` :775-776 resets
//!    `noActionTime` to 0 while a player is within 32 blocks — so a targetless
//!    pillager is stroll-eligible indefinitely near a player (~57% chance to
//!    move within its first 100 ticks). A mob WITH a valid patrol target is
//!    immune: the patrol goal (priority 4) preempts the stroll (priority 8) in
//!    the same tick (`GoalSelector` flag locking + `WrappedGoal.canBeReplacedBy`
//!    + `Goal.isInterruptable` default true). The scenarios therefore:
//!    - pin stationary controls with `NoAI:1b` (no goals at all — but still
//!      counted as patrol companions by the instance-based companion search);
//!    - observe the routing broadcast and the patrol end through
//!      `/data get entity <uuid> <path>` — the server-side state the mechanisms
//!      actually mutate (support module section 9) — instead of through motion;
//!    - summon C/D-style companions with the EMPTY NBT `{}` so
//!      `SummonCommand` passes `finalize = false` (:37-45) and the 6% captain
//!      roll (`finalizeSpawn` :68) cannot fire on them.
//!
//! 3. **The spawn-settling `moveTo` failure opens a 200-tick cooldown — and a
//!    stroll gap on top of it.** A freshly summoned mob's `onGround` field is
//!    FALSE until the first physics tick, and `GroundPathNavigation.
//!    canUpdatePath()` = `mob.onGround() || isInLiquid() || isPassenger()`
//!    makes the FIRST goal tick's `moveTo` fail (`createPath` returns null,
//!    `PathNavigation.java:154-160`) — the goal then takes the
//!    `NAVIGATION_FAILED_COOLDOWN` 200 ticks (:134,185). Group run 2's dumps
//!    show it exactly: the first leg attempt fails ~t70, a targetless stroll
//!    wanders through the gap, and the retry walks from t270 = t70 + 200 —
//!    G1/G2 timed out because their budgets ended before the delayed leg
//!    landed. `Entity.load` applies the NBT tag `OnGround`
//!    (`Entity.java:2344`; saved at :2254) and `SummonCommand`'s `snapTo`
//!    (:63) does not touch it, so every patrolling mob here is summoned with
//!    `OnGround:1b` (see `patrolling_nbt`): the first `moveTo` SUCCEEDS, the
//!    leg starts at the first goal tick, no stroll gap opens, and the
//!    broadcast value is exact (the leader has not moved when the companion
//!    search runs).
//!
//! Geometry discipline: waypoint legs are pinned by `first_path_target`
//! (support module — the FULL source chain: `atBottomCenterOf` +
//! `yRot(90.0F)` — 90 RADIANS, not degrees — `scale(0.4)` + the 10-block
//! projection + `BlockPos.containing` + heightmap, `PatrollingMonster.java:
//! 174-183`) and asserted with BOUNDED arrival tolerances (pathfinder reach 1)
//! — never an exact path or speed claim. All motion runs on the flat reference
//! world (grass y 63, MOTION_BLOCKING_NO_LEAVES heightmap 64 — the
//! `setHeight(x, z, y + 1)` first-air-above value); frozen stock
//! mobs tick only on stepped iterations; the creative operator is never
//! targeted (`Player.canBeSeenAsEnemy`), so the patrol goal is the only mover
//! of target-bearing mobs.

use super::edge_patrol_support::{first_path_target, max_deviation, max_plus_z, patrol_setup};
use super::edge_phys_support::{dual, track};
use super::edge_spawn_support::{step_until, summon, uuid_string};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::{Event, fmt_events};

/// The flat reference world's `MOTION_BLOCKING_NO_LEAVES` heightmap value —
/// `getHeightmapPos` replaces the y component of every pathTarget (:182).
/// 64, NOT 63: the heightmap stores `y + 1` — the first position ABOVE the
/// highest matching block (grass at y 63 → 64): `world/level/levelgen/
/// Heightmap.java:84,117,126` `setHeight(x, z, y + 1)`; empirically confirmed
/// by the group-5 broadcast value `[I; 37, 64, -31]`.
const HEIGHTMAP_Y: i32 = 64;

/// The NBT summon tag of a patroller with the given `patrol_target` block.
/// The NBT summon tag of a patroller with the given `patrol_target` block.
/// The int array MUST use the SNBT form `[I;x,y,z]` — semicolon after the
/// `I` type prefix, commas between elements (the `UUIDUtil.CODEC` array form
/// the green slices use — `edge_drops_support.rs:463-466`). The all-comma
/// form parses as a list of strings, the `BlockPos.CODEC` decode fails and
/// the field silently stays NULL (module header, revision-cause 1). Booleans
/// ride `PatrollingMonster.readAdditionalSaveData` :55-60.
///
/// `OnGround:1b` is the spawn-settling fix: a freshly summoned mob's
/// `onGround` field is FALSE until the first physics tick, and
/// `GroundPathNavigation.canUpdatePath()` = `mob.onGround() || ...` makes the
/// FIRST goal tick's `moveTo` fail (createPath returns null) — the goal then
/// takes the `NAVIGATION_FAILED_COOLDOWN` 200 ticks (:134,185) and the
/// targetless `RandomStrollGoal` wanders through the gap. `Entity.load`
/// applies the NBT tag (`Entity.java:2344`
/// `this.onGround = input.getBooleanOr("OnGround", false)` — saved at :2254),
/// and `SummonCommand`'s `snapTo` (:63) does not touch it, so summoning with
/// `OnGround:1b` makes the first `moveTo` SUCCEED: the leg starts at the
/// first goal tick, the patrol goal (priority 4) preempts the stroll from
/// tick one, and the computed expectations are exact.
fn patrolling_nbt(target: Option<[i32; 3]>, leader: bool) -> String {
    let mut s = String::from("{Patrolling:1b,OnGround:1b");
    if leader {
        s.push_str(",PatrolLeader:1b");
    }
    if let Some(t) = target {
        s.push_str(&format!(",patrol_target:[I;{},{},{}]", t[0], t[1], t[2]));
    }
    s.push('}');
    s
}

/// Last known position of entity `id` from `ev` (the AddEntity position when
/// no movement report arrived — stationary).
fn last_pos(ev: &[Event], id: i32, start: [f64; 3]) -> [f64; 3] {
    track(ev, id).last().map(|r| r.pos).unwrap_or(start)
}

/// Horizontal distance between two positions (the wire position is the feet;
/// the y axis is asserted separately in the arrival predicates).
fn horizontal(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dz = a[2] - b[2];
    (dx * dx + dz * dz).sqrt()
}

/// `data get entity <uuid> <path>` through the stock console, SUCCESS case:
/// waits for the resolved English line `commands.data.entity.query` =
/// "%s has the following entity data: %s" (`lang/en_us.json:2760`) and
/// returns it (`Stock::run`, `harness/stock.rs:617-624`).
async fn data_get(
    s: &crate::vanilla_likeness::harness::stock::Stock,
    uuid: [u8; 16],
    path: &str,
) -> String {
    let u = uuid_string(uuid);
    s.run(
        &format!("data get entity {u} {path}"),
        "has the following entity data:",
    )
    .await
}

/// `data get entity <uuid> <path>` where the path must NOT exist: the
/// `NbtPathArgument` failure `arguments.nbtpath.nothing_found` = "Found no
/// elements matching %s" (`lang/en_us.json:421`), thrown before
/// `getSingleTag` ever runs.
async fn data_get_absent(
    s: &crate::vanilla_likeness::harness::stock::Stock,
    uuid: [u8; 16],
    path: &str,
) -> String {
    let u = uuid_string(uuid);
    s.run(
        &format!("data get entity {u} {path}"),
        &format!("Found no elements matching {path}"),
    )
    .await
}

/// VANILLA: a patrolling mob with an NBT `patrol_target` walks the
/// `LongDistancePatrolGoal` waypoint legs. `tick` (:162-198) runs its body
/// only when `navigation.isDone()` (:166 — true at spawn, no path yet;
/// `PathNavigation.isDone` = `path == null || path.isDone()`), finds
/// companions (:167, :200-204 — the NoAI anchor 3 blocks away keeps the
/// patrol alive against the :169-170 end branch — a NoAI pillager still
/// COUNTS: the search is instance-based), and takes the waypoint branch
/// (:173-185): first-leg navigation target = `first_path_target` (support
/// module — the full :174-183 chain with the 90-RADIANS `yRot`), `moveTo`
/// at the non-leader speed modifier 0.7 (:183, :43 — pillager base speed
/// 0.35, `Pillager.java:86`). A target-bearing mob NEVER strolls: the patrol
/// goal (priority 4) preempts `RandomStrollGoal` (priority 8) in the same
/// tick (support module section 8).
/// PATH: NBT summon `{Patrolling:1b,OnGround:1b,patrol_target:[I;0,63,-11]}`
/// at (0.5, 64, -30.5) + a `{NoAI:1b}` pillager at (0.5, 64, -27.5) → up to
/// 300 stepped ticks for the first leg, then 150 more.
/// EXPECT: the walker reaches within 3.0 (horizontal) of the computed
/// first-leg pathTarget (-3, 64, -21) with feet y in [63.0, 65.0]; over the
/// whole window its max +z (south) displacement >= 15 (legs 1+2 carry it
/// from z -30.5 toward the target at z -10.5 — ~18.5 by the second landing);
/// the NoAI anchor never leaves its summon position (deviation <= 0.25).
/// WHY: the waypoint formula is deterministic from (start, target) — the
/// tolerance covers the pathfinder reach (1) and the block rounding, not the
/// speed; the anchor-stationarity is the negative control pinning that a
/// companion needs no target of its own to keep a patrol alive.
/// DETECTS: a patroller that ignores its NBT target (the comma-NBT bug of
/// revision 1 — timeout), a waypoint computed with the wrong rotation/scale
/// (the mutation controls), a walk that never ends, a companion requirement
/// that rejects a NoAI companion (patrol ends → walker stops → timeout).
/// LIMITS: the `OnGround:1b` summon tag (patrolling_nbt doc) removes the
/// spawn-settling `moveTo` failure, so the leg starts at the first goal tick
/// (~t70) — without it the 200-tick cooldown would delay the leg past a
/// tight budget and open a stroll gap; the exact arrival tick is not asserted
/// (speed/friction dependent — the first group run measured ~0.07
/// blocks/tick walking on this build); the 90-rad vs 90-degree rotation
/// variants land within ~1.5 blocks of each other after the 10-projection +
/// floor, below any honest arrival tolerance — the formula is pinned by the
/// helper's construction and the mutation controls, not by the gate width.
async fn sc_patrol_target_makes_a_patrolling_mob_walk_its_waypoint(b: &Backend) {
    let c = patrol_setup(b, "patrol_waypoint_walk").await;
    let walker_pos = [0.5, 64.0, -30.5];
    let anchor_pos = [0.5, 64.0, -27.5];
    let target = [0i32, 63, -11];
    let mark = c.mark();
    let walker = summon(
        b,
        &c,
        "pillager",
        walker_pos,
        &patrolling_nbt(Some(target), false),
    )
    .await;
    let anchor = summon(b, &c, "pillager", anchor_pos, "{NoAI:1b}").await;
    // The computed first-leg navigation target (support helper — the full
    // :174-183 source chain).
    let pt = first_path_target(walker_pos, target, HEIGHTMAP_Y);
    let pt_flat = [pt[0] as f64, 0.0, pt[2] as f64];

    // Bounded arrival: the walker reaches the first-leg pathTarget within
    // 3.0 horizontally (pathfinder reach 1 + rounding). The leg starts at
    // the first goal tick (OnGround:1b) — budget 300 covers it at any walk
    // speed with margin.
    step_until(
        b,
        &c,
        mark,
        300,
        "patrol walker reaches its first computed pathTarget",
        |ev| {
            let p = last_pos(ev, walker.id, walker_pos);
            horizontal(p, pt_flat) <= 3.0 && p[1] >= 63.0 && p[1] <= 65.0
        },
    )
    .await;
    // 150 more stepped ticks: the second leg (toward the ~10-of-target
    // closerToCenterThan boundary) is covered at any walk speed.
    b.tick(150).await;
    b.quiet().await;
    let ev = c.events_since(mark);
    // The walker really walked toward the target (+z = south).
    let south = max_plus_z(&ev, walker.id, walker_pos);
    assert!(
        south >= 15.0,
        "the walker must really move toward its patrol target (max +z \
         displacement >= 15 blocks): computed first-leg pathTarget {pt:?}, \
         max +z {south}\n{}",
        fmt_events(&ev)
    );
    // The NoAI companion never moved (stationary control + companion search
    // is instance-based — the anchor keeps the patrol alive without any
    // goal of its own).
    let anchor_dev = max_deviation(&ev, anchor.id, anchor_pos);
    assert!(
        anchor_dev <= 0.25,
        "the NoAI anchor pillager must stay put (NoAI skips serverAiStep \
         entirely — LivingEntity.java:3261-3263): deviation {anchor_dev}\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: the LEADER ROUTING broadcast — the routing branch (:186-194)
/// runs in the SAME goal tick as a SUCCESSFUL waypoint `moveTo` (:183): when
/// a patrol LEADER's navigation is done (at spawn: `path == null` →
/// `PathNavigation.isDone` TRUE) and its target is >10 blocks away (:171-172),
/// it computes the next leg's pathTarget, `moveTo`s it, and on SUCCESS gives
/// EVERY companion within `bbox.inflate(16)` (:200-204)
/// `setPatrolTarget(pathTarget)` — and `setPatrolTarget` (:93-96) also sets
/// `patrolling = true`, WAKING a targetless companion (a natural patrol
/// member has no target — only the leader calls `findPatrolTarget`,
/// `PatrolSpawner.spawnPatrolMember` :87-90). The broadcast is server-side
/// state with NO wire packet of its own, so it is observed exactly through
/// `/data get entity` (support module section 9): the companion's live tag
/// gains `patrol_target` = the leader's computed pathTarget and
/// `Patrolling:1b`; a companion OUTSIDE the 16-block search gains NOTHING
/// (its `Patrolling` stays `0b` and `patrol_target` stays absent —
/// `putBoolean` stores unconditionally, `CompoundTag.putBoolean`).
/// Determinism: the leader is summoned with `OnGround:1b` (module doc of
/// `patrolling_nbt` — without it the first goal tick's `moveTo` fails on
/// `canUpdatePath` and the 200-tick cooldown opens a `RandomStrollGoal`
/// gap that would drift the leader and corrupt the broadcast value); with
/// it the FIRST goal tick (~2 ticks after summon) computes pathTarget₁ =
/// (37, 64, -31) (support helper — the full :174-183 chain), `moveTo`
/// SUCCEEDS and BROADCASTS IT in that same tick — the leader is still at
/// its summon position when the companion search runs. C (36.5, -31.5) is
/// 9.85 blocks from the leader's summon position (< 16) and D (5.5, -45.5)
/// is 35.36 blocks away (> 16) — both distances are EXACT (no drift
/// tolerance needed: the broadcast precedes any movement). The reads below
/// happen right after the leader's FIRST moved report (leg 1 underway —
/// broadcast₁ already done) and far before leg 1 completes (broadcast₂
/// needs the next navigation-done tick — ≥ ~50 ticks later even at the
/// fast walk speed), so C's tag still shows pathTarget₁.
/// PATH: leader L (NBT PatrolLeader+Patrolling+OnGround+target
/// `[I;40,63,-11]`) at (40.5, 64, -40.5); wake companion C (empty NBT
/// `{}` — finalize=false, no 6% captain roll) at (36.5, 64, -31.5); control
/// D (empty NBT) at (5.5, 64, -45.5) → step until the leader's first moved
/// report (bounded 300), then eight point-in-time `data get` reads in the
/// SAME frozen tick (console commands between ticks — no game time passes).
/// EXPECT: C's live tag shows `patrol_target` = `[I; 37, 64, -31]` (EXACTLY
/// the leader's computed first-leg pathTarget) and `Patrolling:1b`; D's
/// shows NO `patrol_target` and `Patrolling:0b`; L's still shows its own
/// NBT target `[I; 40, 63, -11]`, `PatrolLeader:1b` and `Patrolling:1b`.
/// PRECONDITION (ordering): before any stepping, C's tag shows
/// `Patrolling:0b` and NO `patrol_target`.
/// WHY: the broadcast VALUE pins the whole chain (leader's NBT target →
/// waypoint formula → pathTarget → setPatrolTarget); the D read pins the
/// 16-block radius (a broadcast that skipped the radius check, or a
/// companion search without the inflate(16) bound, would wake D); the C
/// precondition read pins that C had nothing before the broadcast (the
/// value came from the leader, not the summon); the L read pins that the
/// leader keeps its own target through the routing.
/// DETECTS: a leader that never broadcasts (C's reads fail), a broadcast
/// that skips the 16-block radius (D's reads fail), a broadcast that carries
/// the wrong value (C's value mismatch — e.g. the cooldown-drift scenario
/// above), a `setPatrolTarget` that forgets the patrolling flag (C's
/// `Patrolling:0b`), a leader that re-targets its OWN NBT on broadcast (L's
/// read).
/// LIMITS: the 6% captain roll is excluded on C/D by the empty-NBT summon
/// (finalize=false, `SummonCommand.java:37-45`); C's own post-wake motion is
/// deliberately NOT asserted (G1 owns the walk contract — C's wake-walk
/// start position depends on whether C strolled in its first ~2 ticks,
/// P ≈ 2%, and the state reads are immune); the read window [first moved
/// report, leg-1 completion] is ≥ ~50 ticks wide at any walk speed.
async fn sc_patrol_leader_routes_companions_to_its_waypoint(b: &Backend) {
    let c = patrol_setup(b, "leader_routing").await;
    let leader_pos = [40.5, 64.0, -40.5];
    let companion_pos = [36.5, 64.0, -31.5];
    let control_pos = [5.5, 64.0, -45.5];
    let leader_target = [40i32, 63, -11];
    let mark = c.mark();
    let leader = summon(
        b,
        &c,
        "pillager",
        leader_pos,
        &patrolling_nbt(Some(leader_target), true),
    )
    .await;
    let companion = summon(b, &c, "pillager", companion_pos, "{}").await;
    let control = summon(b, &c, "pillager", control_pos, "{}").await;
    // The leader's first-leg navigation target (support helper — the full
    // :174-183 chain): the broadcast value of the FIRST successful moveTo.
    let pt = first_path_target(leader_pos, leader_target, HEIGHTMAP_Y);

    let Backend::Stock(s) = b else {
        unreachable!("require_surface admitted stock only");
    };

    // PRECONDITION (ordering): the wake companion starts with NOTHING —
    // Patrolling stores unconditionally (0b), patrol_target is absent.
    let q = data_get(s, companion.uuid, "Patrolling").await;
    assert!(
        q.ends_with(": 0b"),
        "PRECONDITION: the wake companion must start unwoken (Patrolling \
         0b, setPatrolTarget :93-96 not yet called): {q}"
    );
    let q = data_get_absent(s, companion.uuid, "patrol_target").await;
    assert!(
        q.ends_with("Found no elements matching patrol_target"),
        "PRECONDITION: the wake companion must start WITHOUT a patrol \
         target: {q}"
    );

    // The broadcast fires in the leader's FIRST goal tick (navigation done
    // at spawn, OnGround:1b makes the moveTo succeed) — wait for the leg to
    // visibly start (first moved report), then read. Budget 300: the leg
    // starts within ~3 ticks, and even a cooldown-delayed start (~t270)
    // stays inside the bound.
    step_until(
        b,
        &c,
        mark,
        300,
        "the leader's first waypoint leg starts (broadcast tick)",
        |ev| last_pos(ev, leader.id, leader_pos) != leader_pos,
    )
    .await;
    // All reads below are console commands in the SAME frozen tick — no game
    // time passes between them, and leg 1 (≥ ~50 ticks at any walk speed)
    // cannot complete before them (broadcast₂ needs the next done tick).
    b.quiet().await;

    // C: the broadcast value + the wake flag.
    let q = data_get(s, companion.uuid, "patrol_target").await;
    let expected = format!("[I; {}, {}, {}]", pt[0], pt[1], pt[2]);
    assert!(
        q.ends_with(&format!(": {expected}")),
        "the leader's broadcast must give the wake companion EXACTLY the \
         leader's first-leg pathTarget {expected:?} (setPatrolTarget \
         :192/:93-96; pretty form TextComponentTagVisitor visitIntArray \
         :128-143): {q}"
    );
    let q = data_get(s, companion.uuid, "Patrolling").await;
    assert!(
        q.ends_with(": 1b"),
        "setPatrolTarget must also set patrolling = true (:95 — the wake \
         of a targetless natural patrol member): {q}"
    );
    // D: the radius control — outside the 16-block companion search it
    // receives NOTHING.
    let q = data_get_absent(s, control.uuid, "patrol_target").await;
    assert!(
        q.ends_with("Found no elements matching patrol_target"),
        "the control 34 blocks from the broadcast point must receive \
         NOTHING (the companion search is bbox.inflate(16), :200-204; \
         drift-tolerant geometry — module doc): {q}"
    );
    let q = data_get(s, control.uuid, "Patrolling").await;
    assert!(
        q.ends_with(": 0b"),
        "the out-of-radius control must never receive setPatrolTarget \
         (its Patrolling stays 0b): {q}"
    );
    // L: the leader keeps its OWN NBT target (the broadcast does not
    // re-target the leader) and its leader/patrol flags.
    let q = data_get(s, leader.uuid, "patrol_target").await;
    let own = format!(
        "[I; {}, {}, {}]",
        leader_target[0], leader_target[1], leader_target[2]
    );
    assert!(
        q.ends_with(&format!(": {own}")),
        "the leader keeps its own NBT patrol target {own:?} (the broadcast \
         branch :186-194 touches COMPANIONS only): {q}"
    );
    let q = data_get(s, leader.uuid, "PatrolLeader").await;
    assert!(
        q.ends_with(": 1b"),
        "the leader flag must persist through the routing: {q}"
    );
    let q = data_get(s, leader.uuid, "Patrolling").await;
    assert!(
        q.ends_with(": 1b"),
        "the leader must still be patrolling after the broadcast: {q}"
    );
    c.assert_healthy();
}

/// VANILLA: the companion-gated patrol END — `LongDistancePatrolGoal.tick`
/// (:162-170): on a navigation-done tick with `isPatrolling()` and NO
/// companions within `bbox.inflate(16)` (:200-204), the mob
/// `setPatrolling(false)` — the patrol ends WITHOUT moving (at spawn the
/// navigation is done — `PathNavigation.isDone` = `path == null ||
/// path.isDone()`, TRUE at spawn because no path exists). `setPatrolling(
/// false)` has exactly ONE call site (:170), so `Patrolling:0b` in the live
/// tag PROVES the gate fired — observed through `/data get entity`
/// (support module section 9), which is immune to the `RandomStrollGoal`
/// noise that makes a lone walker's MOTION unassertable (after the end the
/// lone is stroll-eligible again — module header revision-cause 2). The
/// anchored twin with the IDENTICAL tag is the positive evidence: its
/// companion keeps its patrol alive (state) AND it walks (motion).
/// PATH: anchored walker (NBT Patrolling+OnGround+target `[I;0,63,-11]`) +
/// `{NoAI:1b}` anchor at (0.5, 64, -30.5)/(0.5, 64, -27.5); LONE walker
/// (identical NBT shape, target `[I;0,63,60]`) at (0.5, 64, 40.5) — 68+
/// blocks from every other PatrollingMonster and 40 from the (creative,
/// untargetable) operator → 30 stepped ticks (the gate fires on the lone's
/// FIRST goal tick — the first aiStep is always a full selector tick,
/// `Mob.serverAiStep` :793-807 `tickCount <= 1`), then the state reads,
/// then up to 300 more for the walker (OnGround:1b — the leg starts at the
/// first goal tick).
/// EXPECT: the LONE's live tag shows `Patrolling:0b` (the gate fired) while
/// its `patrol_target` is UNCHANGED (`[I; 0, 63, 60]` — the end branch
/// flips the flag only, :170); the anchored walker's tag shows
/// `Patrolling:1b` + its own target; over the whole window the anchored
/// walker reaches within 3.0 of its computed first-leg pathTarget
/// (-3, 64, -21) and the NoAI anchor never moves (deviation <= 0.25).
/// WHY: the end branch (:169-170) is the ONLY difference between the twins
/// — same tag shape, same target distance, same world; the lone's first
/// goal tick finds zero companions and ends the patrol before any
/// navigation. The state observation is exact and attribution-clean (one
/// call site).
/// DETECTS: a lone patroller whose patrol does NOT end (the companion gate
/// missing or inverted — `Patrolling` stays `1b`), an anchored patrol that
/// ends too (companions not counted — walker `Patrolling:0b`), a gate that
/// also clears the target (lone target read), an anchored patrol that never
/// walks (the motion leg).
/// LIMITS: the lone's MOTION is deliberately NOT asserted — after the end
/// the lone is stroll-eligible (support module section 8) and a motion
/// assertion would be probabilistic; the state read is the witness. The
/// anchored walker's arrival tolerance is as in the walk scenario (flat
/// world pathfinding assumption, bounded 3.0 gate).
async fn sc_patrol_ends_without_companions_while_anchored_patrol_walks(b: &Backend) {
    let c = patrol_setup(b, "companion_gated_patrol_end").await;
    let walker_pos = [0.5, 64.0, -30.5];
    let anchor_pos = [0.5, 64.0, -27.5];
    let lone_pos = [0.5, 64.0, 40.5];
    let target = [0i32, 63, -11];
    let lone_target = [0i32, 63, 60];
    let mark = c.mark();
    let walker = summon(
        b,
        &c,
        "pillager",
        walker_pos,
        &patrolling_nbt(Some(target), false),
    )
    .await;
    let anchor = summon(b, &c, "pillager", anchor_pos, "{NoAI:1b}").await;
    let lone = summon(
        b,
        &c,
        "pillager",
        lone_pos,
        &patrolling_nbt(Some(lone_target), false),
    )
    .await;
    let pt = first_path_target(walker_pos, target, HEIGHTMAP_Y);

    let Backend::Stock(s) = b else {
        unreachable!("require_surface admitted stock only");
    };

    // PRECONDITION: both twins start patrolling (the NBT applied).
    let q = data_get(s, lone.uuid, "Patrolling").await;
    assert!(
        q.ends_with(": 1b"),
        "PRECONDITION: the lone summon must carry Patrolling:1b: {q}"
    );
    let q = data_get(s, walker.uuid, "Patrolling").await;
    assert!(
        q.ends_with(": 1b"),
        "PRECONDITION: the anchored walker summon must carry Patrolling:1b: {q}"
    );

    // 30 stepped ticks: the lone's gate fires on its first goal tick (at
    // most 2 ticks after spawn); the walker starts its first leg.
    b.tick(30).await;
    b.quiet().await;

    // The lone's patrol ENDED (the companion gate — the single call site
    // :170 sets Patrolling false) while its target is UNCHANGED.
    let q = data_get(s, lone.uuid, "Patrolling").await;
    assert!(
        q.ends_with(": 0b"),
        "the LONE patroller (no companion within 16) must END its patrol \
         on its first navigation-done tick (LongDistancePatrolGoal \
         :169-170 — the ONLY setPatrolling(false) call site): Patrolling \
         must read 0b; its anchored twin with the IDENTICAL tag kept \
         walking, so the NBT/goal machinery works\n{q}"
    );
    let lone_expected = format!(
        "[I; {}, {}, {}]",
        lone_target[0], lone_target[1], lone_target[2]
    );
    let q = data_get(s, lone.uuid, "patrol_target").await;
    assert!(
        q.ends_with(&format!(": {lone_expected}")),
        "the patrol end flips the patrolling FLAG only (:170) — the lone's \
         target {lone_expected:?} must persist: {q}"
    );
    // The anchored twin's patrol is ALIVE (state) — its companion keeps it.
    let q = data_get(s, walker.uuid, "Patrolling").await;
    assert!(
        q.ends_with(": 1b"),
        "the anchored walker's patrol must stay alive (the NoAI companion \
         within 16 keeps :169-170 from firing): {q}"
    );
    let walker_expected = format!("[I; {}, {}, {}]", target[0], target[1], target[2]);
    let q = data_get(s, walker.uuid, "patrol_target").await;
    assert!(
        q.ends_with(&format!(": {walker_expected}")),
        "the anchored walker keeps its own NBT target {walker_expected:?}: {q}"
    );

    // The motion positive control: the anchored walker walks its first leg.
    let pt_flat = [pt[0] as f64, 0.0, pt[2] as f64];
    step_until(
        b,
        &c,
        mark,
        300,
        "the anchored patrol walker reaches its first computed pathTarget",
        |ev| {
            let p = last_pos(ev, walker.id, walker_pos);
            horizontal(p, pt_flat) <= 3.0 && p[1] >= 63.0 && p[1] <= 65.0
        },
    )
    .await;
    b.quiet().await;
    let ev = c.events_since(mark);
    // The NoAI anchor never moved (stationary control).
    let anchor_dev = max_deviation(&ev, anchor.id, anchor_pos);
    assert!(
        anchor_dev <= 0.25,
        "the NoAI anchor must stay put (NoAI skips serverAiStep entirely — \
         LivingEntity.java:3261-3263): deviation {anchor_dev}\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

dual! {
    patrol_target_makes_a_patrolling_mob_walk_its_waypoint / stock_patrol_target_makes_a_patrolling_mob_walk_its_waypoint => sc_patrol_target_makes_a_patrolling_mob_walk_its_waypoint();
    patrol_leader_routes_companions_to_its_waypoint / stock_patrol_leader_routes_companions_to_its_waypoint => sc_patrol_leader_routes_companions_to_its_waypoint();
    patrol_ends_without_companions_while_anchored_patrol_walks / stock_patrol_ends_without_companions_while_anchored_patrol_walks => sc_patrol_ends_without_companions_while_anchored_patrol_walks();
}
