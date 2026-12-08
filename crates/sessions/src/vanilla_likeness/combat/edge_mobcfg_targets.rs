//! Hostile mobs versus spectator and creative targets, and the shared
//! damage window between two attacking mobs (awaiting independent
//! validation).
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `world/entity/ai/targeting/TargetingConditions.java` `test`: a target
//!   with `!canBeSeenByAnyone()` is rejected first; combat conditions also
//!   need `targeter.canAttack(target)` (`LivingEntity.canAttack` →
//!   `target.canBeSeenAsEnemy()`).
//!   `world/entity/LivingEntity.java` `canBeSeenByAnyone`: `!isSpectator()
//!   && isAlive()`; `world/entity/player/Player.java` `canBeSeenAsEnemy`:
//!   `!abilities.invulnerable && super…` (creative and spectator are
//!   invulnerable). `NearestAttackableTargetGoal` therefore never selects
//!   such a player, so `MeleeAttackGoal` (zombie), `RangedBowAttackGoal`
//!   (skeleton) and `SwellGoal` (creeper, needs a target) never start.
//! - `world/entity/LivingEntity.java` `hurtServer`: while
//!   `damageCooldownTime > 10` a hit is accepted only if it exceeds
//!   `lastHurt` (and then only the difference, without a DamageEvent);
//!   `damageCooldownTime` is per victim, set to 20 by an accepted full hit
//!   and decremented once per tick in `ServerPlayer.tick`.
//! - `world/entity/ai/goal/MeleeAttackGoal.java` `checkAndPerformAttack`:
//!   every attack swings (`ClientboundSwingAnimationPacket`) and calls
//!   `doHurtTarget` in the same tick.
use super::edge_mobcfg_support::*;
use super::edge_mobs_support::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const BOW: &str = "{PersistenceRequired:1b,equipment:{mainhand:{id:\"minecraft:bow\",count:1}}}";

/// Every Mob-flags value (entity data 15) sent for `id`.
fn flag_history(ev: &[Event], id: i32) -> Vec<(u64, i8)> {
    ev.iter()
        .flat_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == id => values
                .iter()
                .filter_map(|(k, v)| match (k, v) {
                    (15, MetaValue::Byte(b)) => Some((e.tick, *b)),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        })
        .collect()
}

/// VANILLA: see module doc.
/// EXPECT: with the victim in `mode` before the mob is summoned 3 (zombie,
///   creeper) or 6 (skeleton) blocks away, for 160 ticks: no DamageEvent,
///   health 20, the mob never sets its aggressive flag (Mob flags bit 4),
///   the zombie never swings, the skeleton adds no arrow, the creeper never
///   plays entity.creeper.primed and never explodes.
/// DETECTS: mobs that target or attack spectators / creative players, or
///   that start their attack animation without a valid target.
/// LIMITS: SmolMC: the spectator game mode (`fixture_game_mode(3)`) and the
///   hostile kinds are fixtures; a fixture panic is MISSING.
async fn ignores_target(b: &Backend, mode: &str, mode_id: u8, kind: &str) {
    let v = arena(b, Diff::Easy, &[]).await;
    set_mode(b, &v, mode, mode_id).await;
    b.tick(2).await;
    assert_eq!(
        v.st().game_mode,
        Some(mode_id as i8),
        "PRECONDITION: victim is in {mode}"
    );
    let m = v.mark();
    let (pos, nbt) = match kind {
        "skeleton" => ([6.5, 64.0, 0.5], BOW),
        _ => (MOB_POS, PLAIN),
    };
    let id = summon(b, &v, kind, pos, nbt).await;
    if kind == "skeleton" {
        assert_eq!(
            mainhand(&v, id),
            "bow",
            "PRECONDITION: the skeleton holds a bow"
        );
    }
    b.tick(160).await;
    let ev = v.events_since(m);
    assert!(
        hits(&ev, v.entity()).is_empty(),
        "{kind} hurt a {mode} player:\n{}",
        quiet(&ev)
    );
    assert!(
        flag_history(&ev, id)
            .iter()
            .all(|f| f.1 & MOB_FLAG_AGGRESSIVE == 0),
        "{kind} became aggressive towards a {mode} player: {:?}",
        flag_history(&ev, id)
    );
    assert!(
        swings(&ev).iter().all(|s| s.0 != id),
        "{kind} swung at a {mode} player: {:?}",
        swings(&ev)
    );
    assert!(
        adds(&ev, "arrow").is_empty(),
        "{kind} shot at a {mode} player:\n{}",
        quiet(&ev)
    );
    assert!(
        sound_ticks(&ev, "entity.creeper.primed").is_empty() && explosions(&ev).is_empty(),
        "{kind} swelled/exploded near a {mode} player:\n{}",
        quiet(&ev)
    );
    assert_health(&v, 20.0, &format!("{mode} victim near a {kind}"));
    v.assert_healthy();
}

dual! {
    /// Zombie ignores a spectator.
    zombie_ignores_spectator / stock_zombie_ignores_spectator => ignores_target("spectator", 3, "zombie");
    /// Skeleton never shoots a spectator.
    skeleton_ignores_spectator / stock_skeleton_ignores_spectator => ignores_target("spectator", 3, "skeleton");
    /// Creeper never swells near a spectator.
    creeper_ignores_spectator / stock_creeper_ignores_spectator => ignores_target("spectator", 3, "creeper");
    /// Creeper never swells near a creative player.
    creeper_ignores_creative / stock_creeper_ignores_creative => ignores_target("creative", 1, "creeper");
    /// Skeleton never shoots a creative player from the start.
    skeleton_ignores_creative / stock_skeleton_ignores_creative => ignores_target("creative", 1, "skeleton");
}

/// VANILLA: see module doc. Two unarmed zombies (3.0 → EASY 2.5 each, equal
///   damage) attack the same victim from both sides. For every zombie swing
///   at tick t, `hurtServer` accepts it (DamageEvent at t) exactly when no
///   hit was accepted in [t − 9, t]: an accepted hit at t′ leaves
///   `damageCooldownTime = 20 − (t − t′)`, which is > 10 for t − t′ ≤ 9, and
///   2.5 ≤ lastHurt 2.5 is then rejected (also for a second swing in the same
///   tick). Players tick before the later-added zombies (wave-1 trap).
/// EXPECT: up to 40 ticks after the first hit: every DamageEvent tick is a
///   zombie swing tick; DamageEvents are ≥ 10 ticks apart (one per tick at
///   most); every swing tick t has a DamageEvent in [t − 9, t]; health =
///   20 − 2.5 × DamageEvents.
/// DETECTS: per-attacker windows (two mobs doubling the damage rate),
///   windows that reject longer than 10 ticks, rejected hits that still
///   damage.
/// LIMITS: SmolMC only: on stock the victim's window runs in real time under
///   `tick freeze` (`TickRateManager.isEntityFrozen` exempts players), so the
///   9-tick relation to the stepped zombies does not hold there. The zombie
///   timing itself is random (target acquisition, `NearestAttackableTargetGoal`
///   random interval 10), so only invariants are asserted; the second zombie
///   may not engage within the window (then the rows are weaker, not wrong).
#[tokio::test(start_paused = true)]
async fn two_zombies_share_one_damage_window() {
    let b = Backend::smolmc(Spec::survival()).await;
    let v = arena(&b, Diff::Easy, &[]).await;
    let me = v.entity();
    let m = v.mark();
    let z1 = summon(&b, &v, "zombie", MOB_POS, PLAIN).await;
    let z2 = summon(&b, &v, "zombie", [-2.5, 64.0, 0.5], PLAIN).await;
    b.until(&v, 300, "first zombie hit", move |st| {
        !hits(&st.events[m..], me).is_empty()
    })
    .await;
    b.tick(40).await;
    let ev = v.events_since(m);
    let dmg: Vec<u64> = hits(&ev, me).iter().map(|h| h.0).collect();
    let sw: Vec<u64> = swings(&ev)
        .iter()
        .filter(|s| s.0 == z1 || s.0 == z2)
        .map(|s| s.1)
        .collect();
    assert!(!dmg.is_empty(), "PRECONDITION: a zombie hit landed");
    for w in dmg.windows(2) {
        assert!(
            w[1] - w[0] >= 10,
            "accepted equal-damage hits {} and {} are inside one window (DamageEvents {dmg:?}, swings {sw:?})",
            w[0],
            w[1]
        );
    }
    // Window behaviour first, independent of the per-hit amount
    // (CMB-edge_mobs-01: SmolMC does not scale zombie damage on EASY).
    let l = 20.0
        - health_sequence(&ev)
            .first()
            .copied()
            .expect("SetHealth after the first hit");
    assert_health(
        &v,
        20.0 - l * dmg.len() as f32,
        &format!(
            "{} accepted zombie hits of {l} each (swings {sw:?})",
            dmg.len()
        ),
    );
    for d in &dmg {
        assert!(
            sw.contains(d),
            "DamageEvent at {d} without a zombie swing in that tick (swings {sw:?})"
        );
    }
    for t in &sw {
        assert!(
            dmg.iter().any(|d| *d <= *t && *t - *d <= 9),
            "swing at {t} neither landed nor fell inside a window (DamageEvents {dmg:?}, swings {sw:?})"
        );
    }
    assert_eq!(
        l, 2.5,
        "per-hit damage of an unarmed zombie on EASY (Player.hurtServer: min(3/2 + 1, 3))"
    );
    v.assert_healthy();
}
