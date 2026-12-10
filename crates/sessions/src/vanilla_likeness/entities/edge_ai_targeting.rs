//! `entities::edge_ai_targeting` — target acquisition and selection end to
//! end (Awaiting validation).
//!
//! Scenarios run once on SmolMC and once as an ignored stock witness through
//! `edge_spawn_support::dual!`. All expectations come from `unz/net/minecraft/`
//! (cited per test); the setup/summon/wait helpers come from
//! `edge_spawn_support`, the decoders/geometry from `edge_ai_support`.
use super::edge_ai_support::*;
use super::edge_spawn_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::out;

/// VANILLA: `world/entity/ai/goal/target/HurtByTargetGoal.java`:
///   `HURT_BY_TARGETING = TargetingConditions.forCombat().ignoreLineOfSight()
///   .ignoreInvisibilityTesting()` (no range set: `TargetingConditions.range`
///   stays -1, so `test` skips the range check); `canUse` fires once per new
///   `getLastHurtByMobTimestamp` (unless gamerule `universal_anger`, default
///   `false` — `world/level/gamerules/GameRules.java:82`); `start` sets the
///   mob target to the attacker and `unseenMemoryTicks = 300`.
///   `world/entity/ai/targeting/TargetingConditions.java` `test`: the natural
///   gate `NearestAttackableTargetGoal` uses multiplies the follow range by
///   `target.getVisibilityPercent(...)`: an invisible, armour-less player gets
///   `0.7 * max(getArmorCoverPercentage()=0 -> 0.1, ...) = 0.07`
///   (`LivingEntity.getVisibilityPercent`, `getArmorCoverPercentage`), so the
///   natural visibility distance is `max(35 * 0.07, 2.0) = 2.45` blocks
///   (`Zombie.createAttributes`: FOLLOW_RANGE 35). `Player.canBeSeenAsEnemy`
///   stays true (survival player), so only the range check blocks acquisition.
///   A player attack itself is not raycast-checked:
///   `ServerGamePacketListenerImpl.handleAttack` -> `Player.isWithinAttackRange`
///   -> `AttackRange.isInRange`: eye-to-AABB distance <= maxReach(3.0,
///   `Player.DEFAULT_ENTITY_INTERACTION_RANGE`) + hitboxMargin + 3.0 buffer,
///   so a hit lands at 4.7 > 2.45 (natural range) but <= 6.0 (attack range).
///   Then `ai/goal/MeleeAttackGoal.java` paths to the target and
///   `checkAndPerformAttack` requires `isWithinMeleeAttackRange` + line of
///   sight (clear here), hitting every `adjustedTickDelay(20)` = 20 ticks.
/// PATH: attack packet -> handleAttack -> LivingEntity.hurtServer ->
///   broadcastDamageEvent (victim=zombie) -> next eligible target-goal tick
///   (`Mob.serverAiStep` parity) -> HurtByTargetGoal.canUse/start ->
///   mob.setTarget -> MeleeAttackGoal path+attack -> DamageEvent(victim=player,
///   cause=zombie) + SetHealth to the player.
/// EXPECT: an invisible survival player 5.0 blocks from a zombie takes no
///   damage for 40 ticks (natural acquisition impossible: 5.0 > 2.45); after
///   one punch (registered by a DamageEvent for the zombie), the same zombie
///   crosses the 5.0 blocks and melee-damages the player (DamageEvent with
///   cause = zombie id + SetHealth < 20) within 120 ticks.
/// WHY: the pre-window isolates the invisibility range gate; the post-hit
///   attack proves the attack machinery and that HurtByTargetGoal bypasses
///   the gate (ignoreInvisibilityTesting, no range). The existing
///   `entities::ai::zombie_pursues_and_attacks_nearby_survival_player`
///   (visible player at 5.0 blocks) is the contrasting control: with the same
///   geometry a visible player is acquired naturally.
/// DETECTS: mobs acquiring invisible targets beyond 2.45 blocks; HurtBy
///   retaliation missing or range/LOS/visibility-limited; player hits not
///   registering; zombie melee not firing at all.
/// LIMITS: EASY default difficulty (2.5-3.0 per hit; <= 5 hits inside the
///   window keep the player alive). The pre-window negative is backed by the
///   post-hit attack in the same scenario: the zombie does melee-damage the
///   player once HurtByTargetGoal gives it a target, so the attack machinery is
///   live and the pre-window silence is the invisibility range gate, not a dead
///   mob. A visible player at 5.0 blocks would be acquired naturally (contrast
///   control `entities::ai::zombie_pursues_and_attacks_nearby_survival_player`),
///   so the pre-window passing also evidences that invisibility took effect.
async fn scenario_hurt_by_invisible(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let me = c.entity();
    // Invisibility for the operator (hidden: no particles).
    ok(
        b,
        &c,
        "effect give @s minecraft:invisibility 100 0 true",
        "commands.effect.give.success.single",
    )
    .await;
    // Zombie 5.0 blocks away: inside follow range (35) with clear line of
    // sight, but beyond the invisible player's natural acquisition range 2.45.
    let z = summon(b, &c, "zombie", [5.5, 64.0, 0.5], "{}").await;

    // Pre-window: 40 ticks, no attack may land on the player.
    let pre = c.mark();
    b.tick_bulk(40).await;
    let pre_ev = c.events_since(pre);
    assert!(
        damage_to(&pre_ev, me).is_empty(),
        "an invisible player 5.0 blocks away is beyond the natural visibility \
         range max(35*0.07, 2)=2.45: no DamageEvent for the player is expected \
         (Player.canBeSeenAsEnemy stays true; only the range gate applies):\n{}",
        fmt_events(&pre_ev)
    );

    // The punch: server-side range check eye->AABB 4.7 <= 6.0 passes even at
    // 5.0 blocks; the hit must register as a DamageEvent for the zombie.
    let hit = c.mark();
    c.send(out::attack(z.id));
    // The DamageEvent lands a few server ticks after the attack packet, so
    // wait for it boundedly rather than sampling after a fixed 2 ticks.
    step_until(
        b,
        &c,
        hit,
        10,
        "the punch registers a DamageEvent for the zombie",
        |ev| !damage_to(ev, z.id).is_empty(),
    )
    .await;
    let hit_ev = c.events_since(hit);
    assert!(
        !damage_to(&hit_ev, z.id).is_empty(),
        "the punch must register: vanilla broadcasts ClientboundDamageEventPacket \
         for the zombie (ServerLevel.broadcastDamageEvent, hurtServer):\n{}",
        fmt_events(&hit_ev)
    );

    // HurtByTargetGoal (ignores invisibility, no range) sets the target; the
    // zombie paths the 5.0 blocks and melee-attacks.
    let after = c.mark();
    b.until(
        &c,
        120,
        "the punched zombie attacks the invisible player",
        |st| !damage_from(&st.events[after..], me, z.id).is_empty(),
    )
    .await;
    let ev = c.events_since(after);
    assert!(
        !health_below(&ev, 20.0).is_empty(),
        "the player must actually lose health from the zombie melee:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `world/entity/ai/goal/target/NearestAttackableTargetGoal.java`
///   `findTarget`: for `Player.class` it calls
///   `ServerLevel.getNearestPlayer(targetConditions, mob, mob.getX(),
///   mob.getEyeY(), mob.getZ())` -> `server/level/ServerEntityGetter.java`
///   `getNearestEntity(players, ...)`: iterates all players, keeps those
///   passing `TargetingConditions.test`, and picks the minimum
///   `distanceToSqr(x, y, z)` (strict `<`, first wins ties).
///   `TargetingConditions.test` (forCombat, range = FOLLOW_RANGE): a survival
///   player passes (`canBeSeenAsEnemy` true, visibility 1.0 -> visibility
///   distance = follow range); `Zombie.createAttributes` sets FOLLOW_RANGE
///   35.0, line of sight is clear on flat terrain.
///   Acquisition is gated by `randomInterval = reducedTickDelay(10) = 5`
///   (`Goal.reducedTickDelay` = ceil(ticks/2), unconditional in 26.3):
///   `canUse` only rolls `random.nextInt(5) == 0` on full target-goal ticks.
///   Once set, `TargetGoal.canContinueToUse` keeps the target while within the
///   follow range and (mustSee) LOS memory `reducedTickDelay(60) = 30`.
/// PATH: summon -> first eligible target-goal tick -> getNearestPlayer ->
///   min distanceToSqr -> mob.setTarget -> MeleeAttackGoal path+attack ->
///   DamageEvent(victim = nearer player, cause = zombie).
/// EXPECT: with a zombie at (8.5, 64, 0.5), a player at (0.5, 64, 0.5) (8.0
///   blocks) and a second player at (22.5, 64, 0.5) (14.0 blocks — a valid
///   target in BOTH backends: the 16-block SmolMC acquisition bound and
///   vanilla FOLLOW_RANGE 35), the zombie damages the NEARER player within 120
///   ticks; the farther player takes no damage and receives no DamageEvent for
///   itself; the attacked player is the one nearer to the zombie at check time.
/// WHY: both players pass every acquisition condition in both backends, so
///   selection is purely by distance from the zombie. The farther player is
///   placed 14.0 blocks away so the zombie would need > 3 blocks of
///   pre-acquisition stroll drift (past the 11.5 midpoint between the two
///   players) to make it the nearer one — impossible while acquisition is still
///   pending (expected ~5 ticks; a strolling mob covers << 1 block), so the
///   per-seed invariant "victim = nearer player" holds for every seed.
/// DETECTS: target selection by join order instead of distance; wrong
///   distance metric; mobs attacking the farther player; no targeting at all.
/// LIMITS: EASY default difficulty keeps the victim alive (<= 5 hits inside
///   the window); the pre-acquisition stroll drift argument above bounds the
///   selection invariant.
async fn scenario_nearest_of_two(b: &Backend) {
    let a = setup(b, Env::NIGHT_SURVIVAL).await;
    let far = b.join("FarPlayer").await;
    // Move the decoy in <= 8-block increments. SmolMC faithfully enforces
    // vanilla's per-packet movement check (`movecheck.rs`: a packet whose
    // SQUARED distance from the last accepted position exceeds `limit` = 100,
    // i.e. more than 10 blocks, is rubber-banded), so a single long move packet
    // is rejected and the decoy would stay beside the victim; stock's
    // `move_player` uses `tp`, which bypasses the check. Stepping keeps the
    // placement backend-independent. The decoy lands 14.0 blocks from the
    // zombie — a valid target in BOTH backends (SmolMC acquisition bound 16,
    // vanilla FOLLOW_RANGE 35) and farther than the victim (8.0).
    let target = [22.5, 64.0, 0.5];
    let mut cur = far.position();
    for _ in 0..12 {
        let (dx, dz) = (target[0] - cur[0], target[2] - cur[2]);
        let d = (dx * dx + dz * dz).sqrt();
        if d < 0.5 {
            break;
        }
        let k = d.min(8.0) / d;
        let np = [cur[0] + dx * k, cur[1], cur[2] + dz * k];
        b.move_player(&far, "FarPlayer", np, Some((0.0, 0.0))).await;
        cur = np;
    }
    let z = summon(b, &a, "zombie", [8.5, 64.0, 0.5], "{}").await;

    let a_id = a.entity();
    let mark_a = a.mark();
    let mark_f = far.mark();
    step_until(
        b,
        &a,
        mark_a,
        120,
        "the zombie melee-attacks the nearer player",
        |ev| !damage_from(ev, a_id, z.id).is_empty(),
    )
    .await;

    let ev_a = a.events_since(mark_a);
    assert!(
        !health_below(&ev_a, 20.0).is_empty(),
        "the nearer player must lose health:\n{}",
        fmt_events(&ev_a)
    );

    // Per-seed invariant: the victim is the player nearer the zombie.
    let zpos = {
        let st = a.st();
        st.entities.get(&z.id).map(|e| e.pos)
    }
    .expect("the zombie must be tracked by the nearer player");
    let apos = a.position();
    let da = horizontal_disp(zpos, apos);
    let db = horizontal_disp(zpos, far.position());
    assert!(
        da < db,
        "the attacked player must be the one nearer to the zombie: zombie \
         {zpos:?}, near distance {da}, far distance {db}"
    );

    // The farther player is unharmed.
    let ev_f = far.events_since(mark_f);
    assert!(
        health_below(&ev_f, 20.0).is_empty(),
        "the farther player must not lose health:\n{}",
        fmt_events(&ev_f)
    );
    assert!(
        damage_to(&ev_f, far.entity()).is_empty(),
        "no DamageEvent may name the farther player as victim:\n{}",
        fmt_events(&ev_f)
    );
    a.assert_healthy();
    far.assert_healthy();
}

/// VANILLA: `world/entity/ai/goal/MeleeAttackGoal.java` `tick`: every tick
///   with a target it calls `mob.getLookControl().setLookAt(target, 30.0F,
///   30.0F)`; `world/entity/ai/control/LookControl.java` `tick` then rotates
///   `yHeadRot` toward the target bearing by at most `yMaxRotSpeed` = 30
///   degrees per tick (`rotateTowards`), clamped to `yBodyRot +-
///   getMaxHeadYRot()` (= 75, `Mob.java:832`) while pathing.
///   `server/level/ServerEntity.java` `sendChanges`: `byte yHeadRot =
///   Mth.packDegrees(entity.getYHeadRot())` and a
///   `ClientboundRotateHeadPacket` is sent to tracking players whenever
///   `|yHeadRot - lastSentYHeadRot| >= 1` (`Mth.packDegrees` =
///   `(byte) floor(angle*256/360)`, `util/Mth.java:176`).
///   The zombie's body yaw follows the walk direction (`LivingEntity.tick`
///   `yBodyRotT = walkDirection` while moving), which during a straight chase
///   equals the target bearing, so the 75-degree head clamp is not binding.
/// PATH: summon -> target acquisition (NearestAttackableTargetGoal) ->
///   MeleeAttackGoal.tick -> LookControl.setLookAt/tick -> yHeadRot ->
///   ServerEntity.sendChanges -> ClientboundRotateHeadPacket (packed byte).
/// EXPECT: a zombie chasing a player 8.0 blocks away emits at least one
///   RotateHead within 80 ticks, and its last packed head yaw within the
///   window decodes to a yaw within 45 degrees of the zombie->player bearing
///   computed from the reported positions.
/// WHY: tolerance envelope = packDegrees quantisation (360/256 = 1.40625
///   degrees) + <= 1 tick of position lag between the head packet and the
///   position read (bearing drift <= ~5 degrees at 4-8 blocks) + knockback
///   displacement of the player along the line of sight (<= ~5 degrees) +
///   transient convergence (30 degrees/tick is fast but the body clamp and
///   path curvature can lag it); 45 degrees is a conservative envelope that
///   still rejects a head stuck at the spawn yaw (0 = south) while the bearing
///   is +/-90 (west), or a head pointing away from the target.
/// DETECTS: missing mob head-yaw sync during AI looks; head yaw that never
///   tracks the target; wrong yaw convention/quantisation.
/// LIMITS: asserts rough tracking, not exact convergence (exact convergence
///   would need the per-tick position history the harness does not retain);
///   the zombie melee-damages the player inside the window (EASY: <= 4 hits,
///   player survives).
async fn scenario_chase_head_yaw(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let z = summon(b, &c, "zombie", [8.5, 64.0, 0.5], "{}").await;
    let mark = c.mark();
    b.until(&c, 80, "a RotateHead packet for the chasing zombie", |st| {
        !rotate_heads(&st.events[mark..], z.id).is_empty()
    })
    .await;
    b.tick_bulk(20).await;
    let ev = c.events_since(mark);
    let heads = rotate_heads(&ev, z.id);
    assert!(
        !heads.is_empty(),
        "MeleeAttackGoal.tick sets the look control every tick; ServerEntity \
         must send ClientboundRotateHeadPacket while yHeadRot changes:\n{}",
        fmt_events(&ev)
    );
    let (_, byte) = *heads.last().unwrap();
    let zpos = {
        let st = c.st();
        st.entities.get(&z.id).map(|e| e.pos)
    }
    .expect("the zombie must be tracked");
    let apos = c.position();
    let bearing = bearing_yaw_deg(zpos, apos);
    let decoded = unpack_degrees(byte) as f64;
    let err = wrap_deg(decoded - bearing).abs();
    assert!(
        err <= 45.0,
        "head yaw byte {byte} decodes to {decoded} but the zombie->player \
         bearing is {bearing} (error {err} > 45): zombie {zpos:?}, player \
         {apos:?}, heads {heads:?}"
    );
    c.assert_healthy();
}

dual! {
    hurt_by_target_anger_at_an_invisible_player => scenario_hurt_by_invisible();
    nearest_attackable_target_goal_selects_the_nearest_player => scenario_nearest_of_two();
    chasing_zombie_head_yaw_tracks_the_target => scenario_chase_head_yaw();
}
