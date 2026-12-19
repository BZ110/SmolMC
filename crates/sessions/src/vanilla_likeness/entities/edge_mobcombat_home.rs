//! `edge_mobcombat` F18 — the mob home keys (`home_radius`/`home_pos` NBT)
//! and what they do and do NOT restrict on a 26.3 zombie. Awaiting
//! validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/Mob.java` (:425-428 save, :451-455 load): `home_radius`
//!   is an INT (`getIntOr("home_radius", -1)`; -1 = NO home — the keys are
//!   only saved when `hasHome()`) and `home_pos` a `BlockPos.CODEC` int
//!   array. The summon NBT variant loads them through the same
//!   `readAdditionalSaveData` (`SummonCommand.java:58-64` →
//!   `EntityType.loadEntityRecursive`), while skipping finalizeSpawn
//!   (:38-45) — so `{home_radius:N, home_pos:[I;x,y,z]}` summon NBT is the
//!   operator-reachable fixture, and `/data get entity <sel> home_radius`
//!   reads the key back (`NbtPredicate.getEntityTagToCompare` →
//!   `EntityDataAccessor.java:67-69`; reply key `commands.data.entity.query`,
//!   `DataCommands.java:83-90` + scalar path `getData:360-419`,
//!   `EntityDataAccessor.java:77-79`).
//! - **Proactive acquisition is HOME-FREE on a 26.3 zombie.** The player
//!   goal is `NearestAttackableTargetGoal(Player, mustSee=true)`
//!   (`Zombie.java:129`, targetSelector goal 2): `canUse` → `findTarget` →
//!   `level.getNearestPlayer(TargetingConditions.forCombat()…)` — and
//!   `TargetingConditions.test:75` checks only `Mob.canAttack`
//!   (`Mob.java:295-297`: peaceful + `canBeSeenAsEnemy`), never home. The
//!   strict-`<` gate `TargetGoal.canAttack(target, conditions):95-102`
//!   (`!mob.isWithinHome(target.blockPosition())` at :100,
//!   `Mob.java:1309-1311`) exists but is invoked ONLY by the retaliation
//!   goals (`HurtByTargetGoal.java:54`, `OwnerHurtByTargetGoal.java:37`) —
//!   with `universal_anger` default FALSE (`GameRules.java:82`) that gate is
//!   reachable for player attackers, yet observable only when the player is
//!   not proactively visible (line of sight blocked) — which needs a
//!   terrain fixture (see the area doc's not-covered list).
//! - Retention does NOT re-check home either: `TargetGoal.canContinueToUse`
//!   (:40-77) checks alive/canAttack/team/follow-distance(35)/mustSee only,
//!   and `ai/goal/MeleeAttackGoal.java` `canContinueToUse` (:56-78) checks
//!   home ONLY in the `followingTargetEvenIfNotSeen` branch (:65) — the
//!   zombie's attack goal is built with `trackTarget = false`
//!   (`Zombie.java:125`), so its continuation gate is `!navigation.isDone()`
//!   (:63-64). `MoveTowardsRestrictionGoal` (the only walk-back-home goal)
//!   is registered by Blaze/Guardian, NOT zombies
//!   (`Blaze.java:48`, `Guardian.java:73`).
//! - Acquisition cadence: scan roll every `reducedTickDelay(10)` =
//!   `ceil(10/2)` = 5 ticks (`Goal.java:52-54`,
//!   `NearestAttackableTargetGoal.java`).
//!
//! So the rows pin the ACTUAL 26.3 contract: a home-bound zombie acquires
//! and attacks a player AT OR BEYOND the radius distance exactly like an
//! unbound one (rows A/B/C vs control D), and an engagement once started is
//! not ended by the target leaving the home (row E). The stock legs witness
//! the precondition with a `/data get` read-back of `home_radius` (SmolMC
//! has no `/data` handler and drops ALL summon NBT except Motion —
//! `crates/sessions/src/commands/handlers.rs:1044-1068` — so its legs run the
//! same behavior without the keys: documented fixture divergence).
//!
//! PATH: summon NBT → `Mob.readAdditionalSaveData` (stock) → player
//! repositioned (harness `move_player`) → `NearestAttackableTargetGoal`
//! 5-tick scan (home-free) → target set → `ZombieAttackGoal` →
//! `Mob.doHurtTarget` → DamageEvent(mob_attack, cause=direct=zombie).
//!
//! EXPECT: rows A/B/C — the player stands at the row's spot (block distance
//! from the home block AT or BEYOND the radius; stock read-back proves the
//! key was applied): the first zombie melee hit lands within 300 ticks
//! (≥60 acquisition rolls; the ≤6-block approach at speed 0.23 costs ≤ ~30
//! ticks). Row D (no `home_radius` key → -1 → unrestricted): identical hit
//! from the same 6-block spot — the control proving the behavior is
//! home-independent, not distance-dependent. Row E: acquired at dx=3, the
//! hit cadence CONTINUES after the player leaves to dx=6 (retention ≠
//! leash).
//! WHY: the first design of this slice encoded the (wrong) belief that the
//! strict-`<` gate bounds proactive acquisition — the stock witnesses
//! (run `mobcombat_stock1`, rows A/B/C phase-1) empirically refuted it
//! (the zombie attacked from outside the home), and the goal-flow trace
//! above shows why: the gate is dead code for `NearestAttackableTargetGoal`.
//! The redesigned rows keep the boundary geometry (dx=r exactly, dx=r±1) so
//! a future implementation that wires the gate into acquisition would FAIL
//! these rows — the boundary remains pinned, just on the correct side.
//! DETECTS: home wired into proactive acquisition (A/B/C fail — the hit
//! would not land outside/at the radius); radius read from the wrong field
//! (read-back fails); home keys silently dropped by the summon path (stock
//! read-back fails); home applied as a movement leash (row E fails); the
//! scene itself unable to attack at 6 blocks (row D fails).
//! LIMITS: RNG — acquisition rolls every 5 ticks over a 300-tick window
//! make a false fail vanishingly unlikely; the zombie's random stroll can
//! drift it but never suppresses a 6-block approach inside follow range 35.
//! Night + natural spawning off keep sun-burn and stray mobs out of the
//! scene. The retaliation gate (the ONLY live home effect on zombies) is
//! NOT covered — it needs a line-of-sight-blocked attacker (wall fixture),
//! recorded in the area doc's not-covered list.

use crate::vanilla_likeness::harness::backend::Backend;

use super::edge_mobcombat_support::*;
use super::edge_spawn_support::{OP, dual, ok, show, summon};

/// The zombie stands on its own home block (the home keys fix an arbitrary
/// anchor — the zombie's own location is irrelevant to them).
const ZOMBIE_HOME_POS: [f64; 3] = [8.5, 64.0, 0.5];
const HOME_BLOCK: [i32; 3] = [8, 64, 0];

/// Window for both legs (acquisition and continuation): ≥60 acquisition
/// rolls (5-tick cadence) plus the ≤6-block approach (≤ ~30 ticks at speed
/// 0.23) plus the melee cycle, with wide margin.
const WINDOW: u64 = 300;

struct Row {
    /// `None` = no `home_radius` key (Mob.java:451 default -1, unrestricted;
    /// the keys are only saved when `hasHome()`, Mob.java:425).
    radius: Option<i32>,
    /// The player spot for the acquisition leg: block distance from the
    /// home block AT or BEYOND the radius (the home-free acquisition must
    /// land from here).
    spot: [f64; 3],
    /// Row E only: after the first hit, leave to this spot (beyond the
    /// radius) and require the engagement to continue.
    exit: Option<[f64; 3]>,
    label: &'static str,
}

const ROWS: &[Row] = &[
    // A — clear outside (dx 6 → 36 ≥ 25): acquisition must still land.
    Row {
        radius: Some(5),
        spot: [14.5, 64.0, 0.5],
        exit: None,
        label: "A: r=5 applied, player at dx=6 (36 >= 25) — acquisition is home-free",
    },
    // B — the EXACT boundary: dx 5 → 25 == radius. The (refuted) strict-<
    // belief said OUTSIDE; the 26.3 truth: still acquired.
    Row {
        radius: Some(5),
        spot: [13.5, 64.0, 0.5],
        exit: None,
        label: "B: r=5 applied, player at dx=5 (25 == radius) — still acquired",
    },
    // C — radius-2 class at point-blank: dx 2 → 4 == radius².
    Row {
        radius: Some(2),
        spot: [10.5, 64.0, 0.5],
        exit: None,
        label: "C: r=2 applied, player at dx=2 (4 == radius²) — still acquired",
    },
    // D — control: NO home_radius key; the same 6-block spot as A attacks.
    Row {
        radius: None,
        spot: [14.5, 64.0, 0.5],
        exit: None,
        label: "D: no home_radius key (-1 default) at dx=6 — control identical to A",
    },
    // E — acquire at dx=3, then LEAVE to dx=6: the engagement must continue.
    Row {
        radius: Some(5),
        spot: [11.5, 64.0, 0.5],
        exit: Some([14.5, 64.0, 0.5]),
        label: "E: r=5 acquired at dx=3, then the target exits to dx=6 — engagement continues",
    },
];

async fn sc_home(b: &Backend, row: &'static Row) {
    let c = scene(b, false).await;
    let mob_attack = damage_type_id(&c, "minecraft:mob_attack");
    let me = c.entity();

    // The fixture: one summon whose NBT carries (or omits) the home keys.
    let nbt = match row.radius {
        Some(r) => format!(
            "{{home_radius:{r}, home_pos:[I;{}, {},{}], PersistenceRequired:1b}}",
            HOME_BLOCK[0], HOME_BLOCK[1], HOME_BLOCK[2]
        ),
        None => "{PersistenceRequired:1b}".to_string(),
    };
    let mark0 = c.mark();
    let s = summon(b, &c, ZOMBIE, ZOMBIE_HOME_POS, &nbt).await;
    let zid = s.id;
    assert!(
        c.st().entities.contains_key(&zid),
        "PRECONDITION: the home zombie #{zid} must be tracked after summon:\n{}",
        crate::vanilla_likeness::harness::fmt_events(&c.events_since(mark0))
    );

    // STOCK-ONLY precondition witness: the home keys were actually applied
    // by the summon — otherwise this row would pass vacuously if the NBT
    // silently failed to load. `/data get entity <sel> home_radius` reads
    // the entity's comparison tag (which includes `addAdditionalSaveData`,
    // Mob.java:425-428) and replies `commands.data.entity.query` carrying
    // the pretty tag (DataCommands.java:83-90 + getData:360-419;
    // EntityDataAccessor.java:67-69,77-79). The selector is unambiguous:
    // natural spawning is off and exactly one zombie exists. SmolMC has no
    // `/data` handler (documented fixture divergence — its legs drop the
    // NBT anyway and run the same behavior).
    if b.is_stock() {
        if let Some(r) = row.radius {
            let (text, _) = ok(
                b,
                &c,
                &format!("data get entity @e[type=minecraft:{ZOMBIE},limit=1] home_radius"),
                "commands.data.entity.query",
            )
            .await;
            let shown = show(&[text]);
            assert!(
                shown.contains(&r.to_string()),
                "PRECONDITION [{}]: the summoned zombie must carry \
                 home_radius:{r} (stock applied the summon NBT); read-back: \
                 {shown}",
                row.label
            );
        }
    }

    // Acquisition leg — the player stands AT/BEYOND the radius and the
    // home-free acquisition must land within the window.
    let m1 = c.mark();
    b.move_player(&c, OP, row.spot, Some((0.0, 0.0))).await;
    b.until(
        &c,
        WINDOW,
        &format!(
            "[{}] first zombie melee hit (acquisition is home-free)",
            row.label
        ),
        move |st| !zombie_melee_hits(&st.events[m1..], me, mob_attack, zid).is_empty(),
    )
    .await;

    // Row E — leave the home mid-engagement: retention does NOT re-check
    // home (TargetGoal.canContinueToUse:40-77; MeleeAttackGoal:63-66 home
    // branch applies only to followingTargetEvenIfNotSeen goals, and the
    // zombie's is built trackTarget=false, Zombie.java:125), so the next
    // hit must still land after the re-path.
    if let Some(exit) = row.exit {
        b.move_player(&c, OP, exit, Some((0.0, 0.0))).await;
        let m2 = c.mark();
        b.until(
            &c,
            WINDOW,
            &format!(
                "[{}] continued hit after leaving the home (retention does not re-check home)",
                row.label
            ),
            move |st| !zombie_melee_hits(&st.events[m2..], me, mob_attack, zid).is_empty(),
        )
        .await;
    }

    // Scene persistence: the zombie is still tracked at the row end
    // (positive control against a silently dead scene).
    assert!(
        c.st().entities.contains_key(&zid),
        "PRECONDITION [{}]: the zombie must still be tracked at the row end",
        row.label
    );
    c.assert_healthy();
}

dual! {
    home_radius_five_does_not_gate_acquisition_at_six_blocks => sc_home(&ROWS[0]);
    home_radius_boundary_at_exactly_the_radius_still_acquires => sc_home(&ROWS[1]);
    home_radius_two_acquires_at_the_adjacent_block_distance => sc_home(&ROWS[2]);
    mob_without_home_radius_is_unrestricted_at_six_blocks => sc_home(&ROWS[3]);
    leaving_the_home_keeps_an_existing_engagement => sc_home(&ROWS[4]);
}
