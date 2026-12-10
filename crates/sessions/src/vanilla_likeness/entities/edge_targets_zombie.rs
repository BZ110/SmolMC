//! `entities::edge_targets_zombie` — the zombie RANGE/DISTANCE boundary
//! matrix: acquisition bound (vanilla FOLLOW_RANGE 35 vs SmolMC's flat 16),
//! pursuit/target-loss bound, the sight (mustSee) acquisition gate and the
//! vertical bound of the melee attack box. End to end (Awaiting validation).
//!
//! Scenarios run once on SmolMC and once as an ignored stock witness through
//! `edge_spawn_support::dual!`. All expectations come from `unz/net/minecraft/`
//! (cited per test; derived constants in `edge_targets_support`). Selection
//! between candidates, the invisible-retaliation trigger, head-yaw tracking,
//! the swell LOS gate and Tempt/Panic are owned by `edge_ai` and NOT
//! re-asserted here. Melee DAMAGE and cadence are owned by `combat`
//! (`edge_mobs_zombie`) and are not re-asserted here either — only the
//! RANGE boundaries.
use super::edge_ai_support::*;
use super::edge_spawn_support::*;
use super::edge_targets_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;

/// VANILLA: `world/entity/monster/zombie/Zombie.java:136` `createAttributes`:
///   the zombie's FOLLOW_RANGE is 35.0. `NearestAttackableTargetGoal`
///   (`world/entity/ai/goal/target/NearestAttackableTargetGoal.java:40`)
///   builds `TargetingConditions.forCombat().range(getFollowDistance())`;
///   `TargetingConditions.test`
///   (`world/entity/ai/targeting/TargetingConditions.java:74-82`) accepts a
///   target while `targeter.distanceToSqr(target) <= visibilityDistance^2`,
///   visibilityDistance = max(35 * getVisibilityPercent (=1.0 for a visible
///   survival player), 2.0) = 35. The summon carries an NBT argument (`"{}"`),
///   so `SummonCommand` passes `finalize=false`
///   (`server/commands/SummonCommand.java:44-46`) and `finalizeSpawn` never
///   applies the RANDOM_SPAWN_BONUS (`Mob.java:1184-1193`): the bound is
///   EXACTLY 35. Acquisition is rolled 1/5 EVERY tick
///   (`NearestAttackableTargetGoal.canUse`, randomInterval =
///   reducedTickDelay(10) = 5; `GoalSelector.tick:114` evaluates `canUse`
///   every tick), ~5 ticks expected. Once set, `ZombieAttackGoal extends
///   MeleeAttackGoal` (`ai/goal/ZombieAttackGoal.java`) paths to the target
///   (speed 0.23 = MOVEMENT_SPEED, `Zombie.java:136`) and attacks on
///   `adjustedTickDelay(20)` cadence inside the melee reach.
/// PATH: summon -> first eligible target-goal tick -> getNearestPlayer ->
///   distanceToSqr <= 35^2 -> setTarget -> ZombieAttackGoal path+attack ->
///   DamageEvent(victim = player, cause = zombie) + SetHealth.
/// EXPECT: a zombie 24.5 blocks from a visible survival player (inside the
///   vanilla bound 35, outside SmolMC's flat acquisition bound
///   `d2 <= 256.0` = 16 blocks, `replication/mobs.rs:898`) melee-damages the
///   player within 250 ticks, and the player's health drops.
/// WHY: 24.5 is mid-band: 10.5 inside the vanilla bound (a single pre-
/// acquisition stroll burst moves <= 10 blocks, `RandomStrollGoal`
/// `DefaultRandomPos.getPos(mob, 10, 7)`, so it cannot leave the bound
/// before the first successful roll) and 8.5 outside the SmolMC bound (a
/// 0.08-blocks/tick random walk with directions re-rolled every 2-4 s needs
/// ~2 aligned bursts to cross — the residual risk is the defect being MASKED
/// on SmolMC, never a false failure; the stock witness is unaffected).
/// Window 300 covers the ~5-tick expected acquisition (P(no 1/5 roll in 150
/// ticks) = 0.8^150 ~ 4e-15) plus ~124 ticks of pathing at 0.23 blocks/tick
/// even if a stroll first carried the zombie to ~30.
/// DETECTS: a backend that under-acquires a valid vanilla target in the
///   16-35 band (SmolMC's flat 16); a backend that never acquires at all.
/// LIMITS: EASY default difficulty (one hit = 2.5, the scenario ends at the
///   first hit); the zombie must not be blocked (flat open terrain); the
///   DamageEvent lands a few server ticks after the attack (bounded wait);
///   pre-acquisition stroll is bounded-RNG (the residual flake class is the
///   zombie strolling AWAY beyond 35 for every roll tick of the window —
///   sub-0.1% per run; a stock failure there is an ENV rerun, never a
///   weakened expectation).
async fn scenario_band_acquire(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let me = c.entity();
    let z = summon(b, &c, "zombie", [24.5, 64.0, 0.5], "{}").await;
    let m = c.mark();
    step_until(
        b,
        &c,
        m,
        300,
        "the zombie melee-attacks the player 24.5 blocks away (inside FOLLOW_RANGE 35)",
        |ev| !damage_from(ev, me, z.id).is_empty(),
    )
    .await;
    let ev = c.events_since(m);
    assert!(
        !health_below(&ev, 20.0).is_empty(),
        "the zombie's melee hit must drop the player's health:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: same acquisition path as the band test, with the bound at the
/// other side: `TargetingConditions.test` rejects `distanceToSqr > 35^2`
/// (visibilityDistance 35, exact for an `"{}"` summon — `SummonCommand.java:44-46`
/// finalizes with `false`, so no spawn bonus applies; even with one the
/// ceiling 35 * (1 + 0.11485) = 39.01975 `Mob.java:1184-1193` would be
/// exceeded with margin). The far zombie is 48 blocks from the player —
/// outside the vanilla bound AND outside the spawn-bonus ceiling — so it
/// must never acquire. Positive evidence in the same scenario: a control
/// zombie 8.5 blocks away DOES acquire and melee-damage the player within
/// 150 ticks (the attack machinery, the DamageEvent observation and the
/// player's targetability are all live in this very window).
/// PATH: summon the far zombie at (17.5) while the player is at HOME (gap 17:
///   pairs on both backends — inside the SmolMC harness's 32-block tracking
///   range (LIMITS) and outside its flat 16, so no pre-step acquisition there;
///   stock may briefly acquire at 17 <= 35 — harmless, see LIMITS)
///   -> the player steps to the west edge (-30.5, <= 8 blocks per packet; the
///   gap becomes 48) -> summon the control at (-22) (8.5 from the player) ->
///   control acquires (roll, distanceToSqr 8.5^2 <= 35^2) -> DamageEvent(player,
///   control) -> 60-tick negative window: the far zombie (48 blocks,
///   distanceToSqr 48^2 > 35^2) produces no DamageEvent -> phase 3: the player
///   steps back to HOME and the far zombie must be present in the client's
///   entity table (persistence guard).
/// EXPECT: (1) the control zombie melee-attacks the player within 150 ticks;
///   (2) no DamageEvent from the far zombie in the following 60-tick window;
///   (3) after returning to HOME the far zombie is present in the client entity
///   table (SmolMC: re-pairs when the re-approach brings it inside the 32-block
///   tracking range; stock: tracked throughout — identical assertion both).
/// WHY: 48 leaves 8.98 blocks of margin over the 39.01975 ceiling. The negative
///   window (60 ticks) ends ~123 ticks after the summon: a drifted-into-range
///   acquisition plus the 35 -> 1.43 pathing needs >= ~200 ticks even under
///   worst-case perfectly directed strolling (0.23 blocks/tick, stroll speed
///   modifier 1.0, `Zombie.java:127`: ~57 ticks to reach 35 from 48 + ~146 to
///   close), so no wander drift can turn the negative into a hit inside it.
/// DETECTS: a backend that acquires beyond the zombie's follow range — an
///   over-acquiring backend produces a DamageEvent from the far zombie, which
///   stays observable even while the mob sits outside the client's tracking
///   view (SmolMC's `sim_tick_mobs` iterates every mob regardless of distance,
///   and `apply_damage` delivers the victim's DamageEvent without gating on
///   the mob's viewer set); a dead or despawned far zombie that would make the
///   negative vacuous (the phase-3 re-approach guard: a gone subject cannot
///   re-pair).
/// LIMITS: the SmolMC harness backend runs the accepted library arena config
///   (`LIBRARY_VIEW_DISTANCE = 2`, `crates/sessions/src/properties.rs:754` —
///   "the library keeps SmolMC's accepted M1-M4B arena radius"): the client's
///   viewDistance 8 request is clamped to the server value (vanilla
///   `ChunkMap.getPlayerViewDistance` `[2, serverViewDistance]`), so the entity
///   tracking range is `min(160, 2*16) = 32` blocks — the 48-block far zombie
///   LOSES VIEWERSHIP (RemoveEntities) on SmolMC while it keeps ticking its AI
///   (no simulation-distance filter in `sim_tick_mobs`) and its attacks would
///   still reach the player (see DETECTS); phase 3 proves persistence through
///   the re-approach re-pair. Stock runs view-distance 10 (range 128) and keeps
///   the far zombie tracked throughout. The far zombie sits 14.5 blocks inside
///   the finite world edge (x = 31) so a wander burst cannot carry it off the
///   terrain into a void despawn (a 61-gap summon at 30.5 left only 0.5-1.5
///   blocks of margin). The stock pre-step acquisition at 17 <= 35 is
///   vanilla-correct and harmless: the step moves the player 8 blocks per
///   packet, the target is lost at gap 48 > 35 within ~3 packets, the chase
///   covers <= ~1 block, and a hit from 17 would need ~67 ticks (17 -> 1.43 at
///   0.23/tick). The far negative window is 60 ticks (the control keeps hitting
///   the player every 20 ticks; a longer window would kill it — EASY 2.5/hit).
async fn scenario_beyond_range(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let me = c.entity();
    // Summon the far zombie FIRST, while the player is still at HOME: 17 blocks
    // away — inside the SmolMC harness's 32-block tracking range (pairs) and
    // outside its flat 16 acquisition bound (no pre-step acquisition there).
    // Stock may briefly acquire (17 <= 35) — the step below loses the target at
    // gap 48 > 35 within ~3 packets and no hit is possible (see LIMITS).
    let far = summon(b, &c, "zombie", [17.5, 64.0, 0.5], "{}").await;
    // Step the player to the finite world's west edge (x >= -32): the gap becomes
    // 48 — beyond FOLLOW_RANGE 35 and the 39.01975 spawn-bonus ceiling. On the
    // SmolMC harness backend (arena view distance 2 -> 32-block tracking range)
    // the far zombie loses viewership here; it keeps ticking its AI and any
    // attack would still deliver a DamageEvent to the player.
    step_player(b, &c, OP, [-30.5, 64.0, 0.5]).await;
    let near = summon(b, &c, "zombie", [-22.0, 64.0, 0.5], "{}").await;
    let m1 = c.mark();
    step_until(
        b,
        &c,
        m1,
        150,
        "the control zombie melee-attacks the player 8.5 blocks away",
        |ev| !damage_from(ev, me, near.id).is_empty(),
    )
    .await;
    // Positive evidence established in this scenario: the control zombie
    // acquired, pathed and melee-damaged the player.
    let m2 = c.mark();
    b.tick_bulk(60).await;
    let ev2 = c.events_since(m2);
    assert!(
        damage_from(&ev2, me, far.id).is_empty(),
        "a zombie 48 blocks away is beyond the zombie FOLLOW_RANGE 35 (and \
         the 39.01975 spawn-bonus ceiling): it must not acquire the player:\n{}",
        fmt_events(&ev2)
    );
    // Phase 3 — persistence guard (backend-agnostic): return the player to HOME.
    // On SmolMC the far zombie re-pairs once the re-approach brings it inside
    // the 32-block tracking range (RemoveEntities dropped viewership, not the
    // entity); on stock it was tracked the whole time (range 128 >= 48). If the
    // far zombie died or despawned during the window, no re-pair happens here.
    step_player(b, &c, OP, HOME).await;
    b.tick_bulk(10).await;
    let (present, live) = {
        let st = c.st();
        (
            st.entities.contains_key(&far.id),
            st.entities.keys().copied().collect::<Vec<i32>>(),
        )
    };
    assert!(
        present,
        "the far zombie must still be present after re-approach (alive, not \
         despawned; live entities: {live:?}):\n{}",
        fmt_events(&c.events_since(m2))
    );
    c.assert_healthy();
}

/// VANILLA: `world/entity/ai/goal/target/TargetGoal.java` `canContinueToUse`
///   (lines 36-70): while a target is held, the goal keeps it only while
///   `mob.distanceToSqr(target) <= followDistance^2` with
///   `getFollowDistance()` = the raw FOLLOW_RANGE attribute (line 60-66:
///   35.0 exact for an `"{}"` summon) and, for mustSee goals, while LOS
///   memory lasts (`unseenTicks > reducedTickDelay(60) = 30` drops it —
///   sight is continuous on flat open ground here). Beyond that bound the
///   goal stops and `TargetGoal.stop` clears the target (lines 78-82);
///   `MeleeAttackGoal.canUse` is throttled to once per 20 game ticks
///   (`MeleeAttackGoal.java:36-40`, COOLDOWN_BETWEEN_CAN_USE_CHECKS) and
///   re-paths on a target move >= 1 block (tick, lines 105-130).
/// PATH: summon at 8.5 -> first hit (positive: the target is set and the
///   attack machinery is live) -> the player steps to 20.5 (<= 8 blocks per
///   packet, edge_ai trap 9; no world tick runs between the steps) -> vanilla
///   keeps the target (gap ~18.6 < 35) and lands a second hit within 220
///   ticks -> the player runs to zombie_x + 37 (gap > 35): the target is
///   lost and no third hit may land within 80 ticks.
/// EXPECT: (1) a second DamageEvent from the zombie within 220 ticks of the
///   player moving to 20.5 blocks (inside the 35 bound); (2) after the player
///   is > 35 blocks from the zombie, no further DamageEvent within 80 ticks.
/// WHY: SmolMC's flat acquisition bound (`d2 <= 256.0`,
///   `replication/mobs.rs:898`) is evaluated per sim tick with no retention
///   state, so its zombie drops the target at 16 and never lands the second
///   hit — the vanilla expectation (persistence to 35) is the defect report.
///   Phase 2 re-engagement budget: <= 20 ticks goal throttle + ~12 ticks
///   re-path (+5 for d^2 > 256) + ~75 ticks pathing 17.2 blocks at 0.23.
///   Phase 3's 37-block gap leaves 2 blocks of margin over the loss bound
///   (position-sync staleness is <= ~0.7 blocks).
/// DETECTS: a backend that drops a held target at 16 instead of FOLLOW_RANGE
///   35 (pursuit-loss DISCREPANCY); a backend that never loses the target;
///   a backend whose zombie attacks a target 37 blocks away.
/// LIMITS: phase 3 is only reachable on a backend that passes phase 2 (on
///   SmolMC the test fails at phase 2 and phase 3 stays unexecuted — a
///   downstream mask, not a second result); the run-away phase steps the
///   player west to ~zombie_x - 38 (the finite SmolMC world ends at x = -32;
///   after the chase the zombie sits just west of the player, so west is the
///   in-world run-away direction).
async fn scenario_pursuit_band(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let me = c.entity();
    let z = summon(b, &c, "zombie", [8.5, 64.0, 0.5], "{}").await;
    // Phase a: the first hit proves the target is set and the attack
    // machinery is live (positive evidence for both later phases).
    let m1 = c.mark();
    step_until(
        b,
        &c,
        m1,
        150,
        "the zombie's first melee hit at 8.5 blocks",
        |ev| !damage_from(ev, me, z.id).is_empty(),
    )
    .await;
    // Phase b: step the player to 20.5 — still inside the vanilla retention
    // bound (35), outside SmolMC's flat bound (16). No ticks run mid-step.
    step_player(b, &c, OP, [20.5, 64.0, 0.5]).await;
    // Phase c: vanilla keeps the target and re-engages.
    let m2 = c.mark();
    step_until(
        b,
        &c,
        m2,
        220,
        "the zombie attacks again while the player stands 20.5 blocks away \
         (inside FOLLOW_RANGE 35, beyond SmolMC's flat 16)",
        |ev| !damage_from(ev, me, z.id).is_empty(),
    )
    .await;
    // Phase d: run past the loss bound. After the chase the zombie sits just
    // WEST of the player; running east would leave the finite SmolMC world
    // (x <= 31), so the player runs WEST — through the zombie's position and
    // on to ~zombie_x - 38, where the gap exceeds 35. Read the zombie's
    // tracked position first; the zombie closes ~0.23/tick during the steps,
    // so the final gap stays > 35. The target is lost (distanceToSqr > 35^2,
    // TargetGoal.canContinueToUse) and no further hit may land.
    let zpos = {
        let st = c.st();
        st.entities.get(&z.id).map(|e| e.pos)
    }
    .expect("the zombie must be tracked by the player");
    step_player(b, &c, OP, [zpos[0] - 38.0, 64.0, zpos[2]]).await;
    let ppos = c.position();
    let gap = horizontal_disp(zpos, ppos);
    assert!(
        gap > FOLLOW_RANGE_ZOMBIE,
        "PRECONDITION: after running away the player must be farther than \
         the 35-block FOLLOW_RANGE from the zombie: zombie {zpos:?}, player \
         {ppos:?}, gap {gap}"
    );
    let m3 = c.mark();
    b.tick_bulk(80).await;
    let ev3 = c.events_since(m3);
    assert!(
        damage_from(&ev3, me, z.id).is_empty(),
        "a zombie that lost its target beyond FOLLOW_RANGE 35 must not \
         attack again:\n{}",
        fmt_events(&ev3)
    );
    c.assert_healthy();
}

/// VANILLA: `NearestAttackableTargetGoal(this, Player.class, true)`
///   (`world/entity/monster/zombie/Zombie.java:129`) — mustSee = true.
///   `TargetingConditions.test` (lines 89-95): when `checkLineOfSight` is
///   set (the `forCombat()` default, line 16) and the targeter is a Mob,
///   acquisition fails unless `mob.getSensing().hasLineOfSight(target)` —
///   an eye-to-eye raycast clipped against COLLIDER shapes, clear only on
///   `HitResult.Type.MISS` (`LivingEntity.java:3556-3568`;
///   `ai/sensing/Sensing.java` caches per tick). A full-cube `minecraft:glass`
///   in the ray blocks it. The 3-high perimeter ring (`edge_ai_support::pen`,
///   the geometry validated by `edge_ai_swell`): every outside cell sees the
///   centre only through a ring perimeter cell, and a 1.95-tall zombie
///   (`EntityTypes.java:349`) cannot climb a 3-high wall.
/// PATH: seal the player in the glass ring -> summon a zombie 8.5 blocks
///   east -> 100 ticks: acquisition fails every eligible tick (LOS) -> no
///   DamageEvent; remove the ring -> LOS returns -> the zombie acquires
///   (distanceToSqr 8.5^2 <= 35^2), paths and melee-damages the player.
/// EXPECT: (1) no DamageEvent for the player from the zombie during the
///   100 sealed ticks and the zombie still tracked; (2) after the ring is
///   removed, a DamageEvent from the zombie within 200 ticks and the player's
///   health drops.
/// WHY: this isolates the ACQUISITION gate (mustSee) from the swell LOS gate
///   covered by `edge_ai_swell` (creeper + Explode signal): the zombie never
///   gets a target while sealed, so it neither approaches nor attacks; the
///   post-unseal hit in the same scenario is the positive evidence that the
///   machinery and the observation are live. Windows: acquisition roll
///   <= ~25 ticks expected (bounded geometric), pathing ~31 ticks at 0.23
///   (or ~56 at SmolMC's 0.13) from <= 10.5 blocks (seal-phase drift < 2).
/// DETECTS: a backend that acquires a target it cannot see; a backend whose
///   LOS raycast passes through glass; a backend that never acquires even
///   with clear sight.
/// LIMITS: the sealed-phase negative covers the acquisition gate only — a
///   backend could in principle acquire without sight and still be blocked
///   from attacking by the attack-time LOS check; the in-sight positive
///   (phase 2) is what makes the sealed silence attributable to LOS.
async fn scenario_los_gate(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let me = c.entity();
    // Seal FIRST, then summon (edge_ai_swell ordering: no race where the
    // zombie acquires while the ring blocks are still being placed).
    let ring = pen(&[[0, 0]], 64);
    blocks(b, &ring, "glass").await;
    let z = summon(b, &c, "zombie", [8.5, 64.0, 0.5], "{}").await;
    let m1 = c.mark();
    b.tick_bulk(100).await;
    let ev1 = c.events_since(m1);
    assert!(
        damage_from(&ev1, me, z.id).is_empty(),
        "a zombie that cannot see the player (mustSee acquisition) must not \
         attack behind the sealed glass ring:\n{}",
        fmt_events(&ev1)
    );
    assert!(
        c.st().entities.contains_key(&z.id),
        "the zombie must still be tracked (it has not attacked):\n{}",
        fmt_events(&ev1)
    );
    // Unseal: LOS returns, so acquisition succeeds and the zombie closes in.
    blocks(b, &ring, "air").await;
    let m2 = c.mark();
    step_until(
        b,
        &c,
        m2,
        200,
        "the zombie melee-attacks once it can see the player",
        |ev| !damage_from(ev, me, z.id).is_empty(),
    )
    .await;
    let ev2 = c.events_since(m2);
    assert!(
        !health_below(&ev2, 20.0).is_empty(),
        "the post-unseal hit must drop the player's health:\n{}",
        fmt_events(&ev2)
    );
    c.assert_healthy();
}

/// VANILLA: `Mob.isWithinMeleeAttackRange` (`world/entity/Mob.java:1459-1476`):
///   with no ATTACK_RANGE component on the held item, `maxRange =
///   Mob.DEFAULT_ATTACK_REACH` (= sqrt(2.0399999618530273) - 0.6000000238418579
///   ~ 0.8283, `Mob.java:117`) and the test is
///   `getAttackBoundingBox(maxRange).intersects(target.getHitbox())` with
///   `getAttackBoundingBox` inflating the mob box by `(R, 0.0, R)` — NO
///   vertical expansion (`Mob.java:1477-1491`). `AABB.intersects` needs an
///   overlap on EVERY axis. Zombie box height 1.95
///   (`EntityTypes.java:349`), standing player box 0.6 x 1.8
///   (`world/entity/Avatar.java:22`): a player whose feet are 2.0 above the
///   zombie's (on a 2-block pedestal) has box [feet+2, feet+3.8] vs the
///   zombie attack box [feet, feet+1.95] — a 0.05 vertical gap: the boxes
///   never intersect, so `MeleeAttackGoal.canPerformAttack`
///   (`ai/goal/MeleeAttackGoal.java`, isWithinMeleeAttackRange conjunct) can
///   never pass, however close the zombie stands horizontally (per-axis gap
///   1.0 < 0.6 + R ~ 1.4283 here). Positive evidence in the same scenario: a
///   control zombie and a control player on the SAME plane (2.0 apart) — the
///   control zombie melee-damages the control player within the window.
/// PATH: 2-block stone pedestal at (3,64,0),(3,65,0) -> the operator stands
///   on top (feet y=66) -> zombie A at (2.5,64,0.5) (pedestal base, adjacent,
///   3D gap sqrt(1+4) ~ 2.24, inside every acquisition bound, LOS clear over
///   the pedestal top) -> zombie B at (-4.5,64,0.5) with the second player at
///   (-2.5,64,0.5) -> windows run.
/// EXPECT: within the windows, zombie B melee-damages the second player
///   (positive), while zombie A produces NO DamageEvent for the operator and
///   stays tracked (negative).
/// WHY: zombie A acquires the operator (canBeSeenAsEnemy, distanceToSqr 5 <=
///   35^2/16^2, LOS clear) but its attack can never satisfy the vertical
///   bound; the pedestal is 2 high so no path exists (a 1-block step is the
///   navigation maximum) and the zombie cannot jump up unaided. The control
///   pair is at the same plane 2.0 apart: acquisition (d^2 = 4) plus ~3
///   ticks of closing to the 1.4283 axis threshold — the hit lands well
///   inside 150 ticks on both backends.
/// DETECTS: a melee-reach implementation that ignores the vertical axis
///   (attacks a target 2 blocks above); one with an unbounded sphere; the
///   control pair also proves the negative is not a dead-mob artifact.
/// LIMITS: zombie A's target retention does not imply an attack attempt —
///   with no path and no in-range box its attack goal stays inactive (the
///   assertion is behavioural: no damage ever); the second player spawns at
///   the world spawn and is stepped to its post (<= 8 blocks per packet).
async fn scenario_attack_box_vertical(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let me = c.entity();
    let other = b.join("Second").await;
    // Pedestal: two stone blocks; the operator stands on top (feet y = 66).
    blocks(b, &[[3, 64, 0], [3, 65, 0]], "stone").await;
    step_player(b, &c, OP, [3.5, 66.0, 0.5]).await;
    // Control pair on the flat ground.
    step_player(b, &other, "Second", [-2.5, 64.0, 0.5]).await;
    let z_hi = summon(b, &c, "zombie", [2.5, 64.0, 0.5], "{}").await;
    let z_lo = summon(b, &c, "zombie", [-4.5, 64.0, 0.5], "{}").await;
    let m_hi = c.mark();
    let m_lo = other.mark();
    // Positive first: the control zombie hits the control player. (The id is
    // hoisted: `entity()` locks the client state and must never run inside a
    // wait predicate — edge_ai trap 6.)
    let other_id = other.entity();
    step_until(
        b,
        &other,
        m_lo,
        150,
        "the control zombie melee-attacks the same-plane player 2.0 blocks away",
        |ev| !damage_from(ev, other_id, z_lo.id).is_empty(),
    )
    .await;
    // Then give the pedestal zombie the same total window.
    b.tick_bulk(150).await;
    let ev_hi = c.events_since(m_hi);
    assert!(
        damage_from(&ev_hi, me, z_hi.id).is_empty(),
        "a zombie cannot melee a player standing 2 blocks above it: the \
         attack box has NO vertical expansion (Mob.getAttackBoundingBox \
         inflates by (R, 0, R)) and the zombie box (height 1.95) never \
         reaches the player box [feet+2, feet+3.8] (0.05 gap):\n{}",
        fmt_events(&ev_hi)
    );
    assert!(
        c.st().entities.contains_key(&z_hi.id),
        "the pedestal zombie must still be tracked (alive):\n{}",
        fmt_events(&ev_hi)
    );
    c.assert_healthy();
    other.assert_healthy();
}

dual! {
    zombie_acquires_player_in_the_sixteen_to_thirty_five_band_and_melee_attackes => scenario_band_acquire();
    zombie_does_not_acquire_player_beyond_its_follow_range => scenario_beyond_range();
    zombie_keeps_its_target_within_thirty_five_and_drops_it_beyond => scenario_pursuit_band();
    zombie_does_not_acquire_a_player_it_cannot_see_until_los_returns => scenario_los_gate();
    zombie_cannot_melee_a_player_two_blocks_above_its_attack_box => scenario_attack_box_vertical();
}

