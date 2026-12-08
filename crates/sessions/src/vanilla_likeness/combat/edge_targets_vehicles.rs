//! Attacks on boats and minecarts, and mounted combat (Awaiting independent
//! validation).
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/vehicle/VehicleEntity.java` `hurtServer`: removed → true;
//!   `isInvulnerableToBase` → false; else flip `hurtDir`, `hurtTime = 10`,
//!   `markHurt`, `damage += damage * 10`; a creative attacker
//!   (`abilities.instabuild`) → `discard()` (no drop); otherwise
//!   `damage > 40` → `destroy`: `kill` + `spawnAtLocation(getDropItem())`
//!   (oak_boat / minecart) when `entity_drops`; returns true.
//!   Synched data: DATA_ID_HURT 8 (int), DATA_ID_HURTDIR 9 (int, default 1),
//!   DATA_ID_DAMAGE 10 (float) after Entity's 0-7.
//! - `vehicle/boat/AbstractBoat.java` / `vehicle/minecart/AbstractMinecart.java`
//!   `tick`: `hurtTime -= 1` and `damage -= 1` each tick while positive.
//! - `server/level/ServerLevel.java` `tick`: `getChunkSource().tick` (→
//!   `ChunkMap.tick` → `ServerEntity.sendChanges`) runs before the entity
//!   list ticks, so a value set between ticks is sent before that tick's
//!   decay.
//! - `world/entity/player/Player.java` `attack`: no crit unless the target is
//!   a LivingEntity; a sprinting full-strength hit on a non-living target
//!   calls `entity.push(-sin(yRot)·k, 0.1, cos(yRot)·k)` with k = 0.5
//!   (`causeExtraKnockback`), and `Entity.push` sets `needsSync`.
//!   `canCriticalAttack` rejects `isPassenger()`.
//! - `server/level/ServerPlayer.java` `startRiding` (SetPassengers, teleport)
//!   and `removeVehicle` (SetPassengers of the old vehicle to the rider);
//!   `Entity.remove` → passengers `stopRiding`.
//! - `world/entity/LivingEntity.java` `knockback`: no passenger check:
//!   `x = old.x / 2 − n.x·0.4000000059604645`; a passenger's motion is reset
//!   to zero by `Entity.rideTick`.
//! - `server/network/ServerGamePacketListenerImpl.java`
//!   `handlePlayerPositionChange`: a passenger's move packet only rotates it
//!   (no `doCheckFallDamage`), `handleInteract` → `AbstractBoat.interact` →
//!   `startRiding`, then `swingAndResetAttackStrength`.
use super::edge_melee_support::*;
use super::edge_targets_support::*;
use super::formulas::*;
use super::pvp_support::{begin_exact, end_exact, send_exact, settle_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const BOAT: [f64; 3] = [2.5, 64.0, 0.5];
const STRONG: &str = "entity.player.attack.strong";
const SWEEP: &str = "entity.player.attack.sweep";
const NODAMAGE: &str = "entity.player.attack.nodamage";

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

/// VANILLA: survival fist (1.0 at full strength) on a boat or minecart:
///   damage 0 + 1·10 = 10 (≤ 40, kept), hurtTime 10, hurtDir 1 → −1; true
///   → `[strong]`. Each later tick decays damage by 1.
/// EXPECT: DATA_ID_DAMAGE values [10, 9, 8] over the next 3 ticks, first
///   DATA_ID_HURT 10, first DATA_ID_HURTDIR −1; no removal, no drop.
/// DETECTS: vehicles taking living-entity damage, wrong ×10 factor, missing
///   hurt data, decay before the first send.
async fn fist_hit(b: &Backend, kind: &str) {
    let f = solo(b, &[]).await;
    let (v, _) = summon(b, &f.a, kind, BOAT, "{}").await;
    let ev = hit(b, &f.a, v).await;
    assert_eq!(attack_sounds(&ev), s(&[STRONG]));
    let dmg = data_floats(&ev, v, V_DAMAGE);
    assert_eq!(
        dmg.get(..3),
        Some(&[10.0f32, 9.0, 8.0][..]),
        "{kind} damage data over 3 ticks: {dmg:?}"
    );
    assert_eq!(
        data_ints(&ev, v, V_HURT).first(),
        Some(&10),
        "{kind} hurt time"
    );
    assert_eq!(
        data_ints(&ev, v, V_HURTDIR).first(),
        Some(&-1),
        "{kind} hurt dir flipped from 1"
    );
    assert!(!removed(&ev, v), "{kind} survives 10 damage");
    assert!(dropped(&ev).is_empty());
    f.a.assert_healthy();
}

/// VANILLA: one full-strength sword hit: wooden sword 4.0 → 40.0 (`<= 40`,
///   kept, boundary); stone sword 5.0 → 50.0 → destroyed with its drop item.
///   Both sweep (`[sweep]`: on ground, still, sword, true result).
/// EXPECT: wooden: first damage value 40.0, no removal, no drop. Stone:
///   removal and exactly one `<drop> x1` item.
/// DETECTS: `>=` instead of `>`, damage not scaled ×10, missing drop,
///   wrong drop item.
async fn sword_hit(b: &Backend, kind: &str, sword: &str, destroyed: bool, drop: &str) {
    let f = solo(b, &[(HOTBAR0, sword, 1)]).await;
    let (v, _) = summon(b, &f.a, kind, BOAT, "{}").await;
    let ev = hit(b, &f.a, v).await;
    assert_eq!(attack_sounds(&ev), s(&[SWEEP]), "{sword} on {kind}");
    if destroyed {
        assert!(
            removed(&ev, v),
            "{sword} destroys the {kind}:\n{}",
            quiet(&ev)
        );
        assert_eq!(dropped(&ev), vec![format!("{drop} x1")], "{kind} drop");
    } else {
        assert_eq!(
            data_floats(&ev, v, V_DAMAGE).first(),
            Some(&40.0),
            "{sword} on {kind}: damage data"
        );
        assert!(!removed(&ev, v), "40.0 is not above the break threshold");
        assert!(dropped(&ev).is_empty());
    }
    f.a.assert_healthy();
}

/// VANILLA: two fist hits on a boat 5 ticks apart (the fist is fully charged
///   again after 5 ticks): 10 is sent, then decays 9, 8, 7, 6 (sent) and 5
///   when the second hit adds 10 → 15, sent and decaying to 14, 13.
///   hurtTime restarts at 10, hurtDir flips back to 1.
/// EXPECT: DATA_ID_DAMAGE values [10, 9, 8, 7, 6, 15, 14, 13]; hurt
///   [10, 9, 8, 7, 6, 10, 9, 8]; hurtDir [−1, 1].
/// LIMITS: stock is unfrozen so the boat ticks with the exact player-tick
///   driver.
/// DETECTS: no decay, decay of more than 1 per tick, damage reset per hit,
///   destroy on accumulated damage below 40.
async fn accumulate(b: &Backend) {
    let f = solo(b, &[]).await;
    let (v, _) = summon(b, &f.a, "oak_boat", BOAT, "{}").await;
    let m = f.a.mark();
    unfreeze(b).await;
    exact(
        b,
        vec![
            S::Send(&f.a, atk(v)),
            S::Ticks(5),
            S::Send(&f.a, atk(v)),
            S::Ticks(3),
        ],
    )
    .await;
    b.freeze().await;
    let ev = f.a.events_since(m);
    assert_eq!(attack_sounds(&ev), s(&[STRONG, STRONG]));
    let dmg = data_floats(&ev, v, V_DAMAGE);
    assert_eq!(
        dmg.get(..8),
        Some(&[10.0f32, 9.0, 8.0, 7.0, 6.0, 15.0, 14.0, 13.0][..]),
        "damage data: {dmg:?}"
    );
    let hurt = data_ints(&ev, v, V_HURT);
    assert_eq!(
        hurt.get(..8),
        Some(&[10, 9, 8, 7, 6, 10, 9, 8][..]),
        "hurt time data: {hurt:?}"
    );
    assert_eq!(
        data_ints(&ev, v, V_HURTDIR),
        vec![-1, 1],
        "hurt dir flips per hit"
    );
    assert!(!removed(&ev, v));
    f.a.assert_healthy();
}

/// VANILLA: creative attacker → `discard()` whatever the damage (no drop).
///   `Invulnerable:1b` is ignored for a creative source
///   (`isInvulnerableToBase`: `!source.isCreativePlayer()`).
/// EXPECT: removal, no item, sounds `[strong]` — plain and invulnerable boat.
/// DETECTS: creative players needing several hits or getting the item back.
async fn creative_discard(b: &Backend, nbt: &str) {
    let f = solo(b, &[]).await;
    mode(b, &f.a, NA, "creative").await;
    let (v, _) = summon(b, &f.a, "oak_boat", BOAT, nbt).await;
    let ev = hit(b, &f.a, v).await;
    assert_eq!(attack_sounds(&ev), s(&[STRONG]));
    assert!(
        removed(&ev, v),
        "creative hit discards the boat ({nbt}):\n{}",
        quiet(&ev)
    );
    assert!(
        dropped(&ev).is_empty(),
        "no drop for creative: {:?}",
        dropped(&ev)
    );
    f.a.assert_healthy();
}

/// VANILLA: `Invulnerable:1b` boat, survival attacker: `isInvulnerableToBase`
///   → false → PLAYER_ATTACK_NODAMAGE; no data change.
/// EXPECT: sounds `[nodamage]`, no DATA_ID_DAMAGE update, no removal.
/// DETECTS: invulnerable vehicles damaged or destroyed.
async fn invulnerable_survival(b: &Backend) {
    let f = solo(b, &[(HOTBAR0, "diamond_sword", 1)]).await;
    let (v, _) = summon(b, &f.a, "oak_boat", BOAT, "{Invulnerable:1b}").await;
    let ev = hit(b, &f.a, v).await;
    assert_eq!(attack_sounds(&ev), s(&[NODAMAGE]));
    assert!(
        data_floats(&ev, v, V_DAMAGE).is_empty(),
        "no damage data for an invulnerable boat"
    );
    assert!(!removed(&ev, v));
    f.a.assert_healthy();
}

/// VANILLA: a falling full-strength fist hit on a boat: `canCriticalAttack`
///   needs a LivingEntity → no crit (no ×1.5, no crit sound/animation);
///   airborne → no sweep → `[strong]`.
/// EXPECT: first damage value 10.0 (not 15.0), sounds `[strong]`, no
///   Animate(boat, CRITICAL_HIT = 1).
/// DETECTS: crits applied to non-living targets.
async fn no_crit_on_boat(b: &Backend) {
    let f = solo(b, &[]).await;
    let (v, _) = summon(b, &f.a, "oak_boat", BOAT, "{}").await;
    let m = f.a.mark();
    exact(
        b,
        vec![
            S::Send(&f.a, mv(&f.a, [0.5, 65.0, 0.5], YAW_POS_X, false)),
            S::Ticks(1),
            S::Send(
                &f.a,
                vec![
                    out::move_pos_rot([0.5, 64.5, 0.5], YAW_POS_X, 0.0, false),
                    out::attack(v),
                    out::client_tick_end(),
                ],
            ),
            S::Ticks(2),
        ],
    )
    .await;
    let ev = f.a.events_since(m);
    assert_eq!(attack_sounds(&ev), s(&[STRONG]), "falling hit on a boat");
    assert_eq!(
        data_floats(&ev, v, V_DAMAGE).first(),
        Some(&10.0),
        "no crit multiplier on a boat"
    );
    assert_eq!(animations(&ev, v, CRIT_ANIM), 0, "no crit animation");
    f.a.assert_healthy();
}

/// VANILLA: sprinting full-strength fist hit on a resting boat:
///   PLAYER_ATTACK_KNOCKBACK, no sweep (knockback attack) → `[knockback,
///   strong]`; `push(-Mth.sin(yaw·0.017453292F)·0.5F, 0.1, Mth.cos(..)·0.5F)`
///   on the boat's resting motion. A grounded boat ends each tick with zero
///   motion (`floatBoat` then `move` into the ground zeroes y via
///   `updateEntityMovementAfterFallOn`; no x/z input). The next
///   `sendChanges` (before the boat ticks) sends that motion.
/// EXPECT: the first SetEntityMotion of the boat equals the LpVec3 round
///   trip of (−sin(−90°)·0.5, 0.1, cos(−90°)·0.5) from the Mth table.
/// WHY: LpVec3 quantisation is the only error (`lp_vec3_roundtrip`).
/// LIMITS: stock is unfrozen so the resting-motion assumption is checked.
/// DETECTS: no push on non-living targets, LivingEntity knockback formula
///   used for vehicles, missing motion sync.
async fn sprint_push(b: &Backend) {
    let f = solo(b, &[]).await;
    let (v, _) = summon(b, &f.a, "oak_boat", BOAT, "{}").await;
    let ae = f.a.entity();
    let m = f.a.mark();
    unfreeze(b).await;
    exact(
        b,
        vec![
            S::Send(
                &f.a,
                vec![
                    out::player_command(ae, out::START_SPRINTING, 0),
                    out::client_tick_end(),
                ],
            ),
            S::Ticks(1),
            S::Send(&f.a, atk(v)),
            S::Ticks(2),
        ],
    )
    .await;
    b.freeze().await;
    let ev = f.a.events_since(m);
    assert_eq!(
        attack_sounds(&ev),
        s(&["entity.player.attack.knockback", STRONG])
    );
    let r = yaw_rad(YAW_POS_X);
    let want = lp_vec3_roundtrip([
        f64::from(-mth_sin(r) * 0.5f32),
        0.1,
        f64::from(mth_cos(r) * 0.5f32),
    ]);
    assert_eq!(
        first_motion(&ev, v),
        Some(want),
        "boat push motion:\n{}",
        quiet(&ev)
    );
    f.a.assert_healthy();
}

/// VANILLA: D rides a boat (interact → `startRiding`), A punches D:
///   `LivingEntity.knockback(0.4000000059604645, A.x − D.x, A.z − D.z)` with
///   D at the boat's x/z (single passenger offset 0): direction (−1, 0) →
///   x = old.x/2 + 0.4000000059604645, z = old.z/2. D keeps riding.
///   D's state between ticks (the boat carries a player, so it ticks even
///   under stock `tick freeze`, `TickRateManager.isEntityFrozen`): the
///   level tick runs `Entity.rideTick` (motion ← ZERO, `ServerPlayer.tick`
///   has no physics, `positionRider`); then the connection tick runs
///   `ServerPlayer.doTick` → `LivingEntity.aiStep` → `travel` →
///   `travelInAir`: `move(SELF, 0)`, movement y = 0 − 0.08, × 0.98F →
///   old = (0, −0.08·0.98F, 0), the resting value. `Player.tick` (run by
///   `doTick` before `aiStep`) sets `onGround = false` for every passenger
///   (`isSpectator() || isPassenger()`), and `Entity.move(SELF, 0)` does
///   not set it again (only when `|delta.y| > 0` or the instance is
///   authoritative; a server player is client authoritative), so D is
///   airborne for the knockback: y = old.y.
/// EXPECT: D at 19; D's first SetEntityMotion = LpVec3 round trip of
///   `knockback(resting, 0.4000000059604645, −2, 0, on_ground = false)`
///   (all three components); no SetPassengers(boat, []) after the hit.
/// WHY: LpVec3 quantisation is the only error.
/// DETECTS: passengers immune to knockback, knockback dismounting the
///   rider, knockback direction from the vehicle instead of the rider,
///   riders treated as on ground (vertical boost to 0.3608) or given the
///   vehicle's motion.
async fn rider_knockback(b: &Backend) {
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[]),
        p([2.5, 64.0, 2.5], YAW_POS_X, &[]),
        None,
    )
    .await;
    let (v, _) = summon(b, &f.a, "oak_boat", BOAT, "{}").await;
    let dm = f.d.mark();
    f.d.send_all(vec![
        out::interact(v, 0, [0.0, 0.2, 0.0], false),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(3).await;
    let did = f.d.entity();
    assert!(
        passengers(&f.d.events_since(dm))
            .iter()
            .any(|(veh, ps)| *veh == v && *ps == vec![did]),
        "PRECONDITION: D rides the boat:\n{}",
        tail(&f.d, 15)
    );
    let m = f.d.mark();
    let am = f.a.mark();
    f.a.send_all(atk(did));
    b.quiet().await;
    b.tick_bulk(3).await;
    let ev = f.d.events_since(m);
    assert_eq!(attack_sounds(&f.a.events_since(am)), s(&[STRONG]));
    assert_health(&f.d, 19.0, "rider punched");
    let got = first_motion(&ev, did)
        .unwrap_or_else(|| panic!("no knockback motion for the rider:\n{}", quiet(&ev)));
    let want = lp_vec3_roundtrip(knockback(
        resting(),
        DEFAULT_KNOCKBACK,
        A_POS[0] - BOAT[0],
        A_POS[2] - BOAT[2],
        0.0,
        false,
    ));
    assert_eq!(
        got, want,
        "rider knockback (a passenger is never on ground after its player tick)"
    );
    assert!(
        !passengers(&ev)
            .iter()
            .any(|(veh, ps)| *veh == v && ps.is_empty()),
        "the rider stays mounted"
    );
    f.d.assert_healthy();
}

/// VANILLA: A rides a boat and attacks it: no rule protects the own
///   vehicle. Fist → damage 10, A keeps riding. Stone sword (5 → 50) →
///   destroyed: kill → passengers `stopRiding` → `ServerPlayer.removeVehicle`
///   sends SetPassengers(boat, []) to A; oak_boat item dropped.
/// EXPECT: fist: first damage value 10.0, no removal, no SetPassengers with
///   an empty list. Stone sword: removal, SetPassengers(boat, []), one
///   `oak_boat x1` item.
/// LIMITS: the interact that mounts resets the attack ticker
///   (`swingAndResetAttackStrength`), so 20 ticks pass before the hit.
/// DETECTS: attacks on the own vehicle ignored, destroyed vehicles leaving
///   a stale passenger.
async fn own_vehicle(b: &Backend, sword: Option<&str>) {
    let items: Vec<(usize, &str, i32)> = sword.map(|w| vec![(HOTBAR0, w, 1)]).unwrap_or_default();
    let f = solo(b, &items).await;
    let (v, _) = summon(b, &f.a, "oak_boat", BOAT, "{}").await;
    let am = f.a.mark();
    f.a.send_all(vec![
        out::interact(v, 0, [0.0, 0.2, 0.0], false),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(20).await;
    let aid = f.a.entity();
    assert!(
        passengers(&f.a.events_since(am))
            .iter()
            .any(|(veh, ps)| *veh == v && *ps == vec![aid]),
        "PRECONDITION: A rides the boat:\n{}",
        tail(&f.a, 15)
    );
    let ev = hit(b, &f.a, v).await;
    let left = passengers(&ev)
        .iter()
        .any(|(veh, ps)| *veh == v && ps.is_empty());
    match sword {
        None => {
            assert_eq!(
                data_floats(&ev, v, V_DAMAGE).first(),
                Some(&10.0),
                "own boat punched"
            );
            assert!(!removed(&ev, v) && !left, "A keeps riding:\n{}", quiet(&ev));
        }
        Some(w) => {
            assert!(
                removed(&ev, v),
                "{w} destroys the own boat:\n{}",
                quiet(&ev)
            );
            assert!(left, "A receives SetPassengers(boat, []):\n{}", quiet(&ev));
            assert_eq!(dropped(&ev), vec!["oak_boat x1".to_string()]);
        }
    }
    f.a.assert_healthy();
}

/// VANILLA: `canCriticalAttack` rejects a passenger even with a positive fall
///   distance. A jumps (UP move, `jumpFromGround`), sends a falling move
///   (fall distance 0.5, airborne); the console `/ride A mount <boat>` runs at
///   the end of the next tick (`DedicatedServer.handleConsoleInputs`, after
///   the player tick): `startRiding(force)` keeps the fall distance and
///   `onGround` (only `LivingEntity.rideTick`, in the next level tick,
///   resets it), and a forced mount does not reset the attack ticker. The
///   attack in the following packet gap is a full-strength airborne hit by a
///   passenger → no crit: fist 1.0, `[strong]`. Control without the ride:
///   crit 1.5, `[crit]`.
/// EXPECT: ride: D at 19, sounds `[strong]`, no Animate(D, CRITICAL_HIT = 1). Control: D
///   at 18.5, sounds `[crit]`, one Animate(D, CRITICAL_HIT = 1).
/// DETECTS: the isPassenger crit disqualifier missing.
async fn passenger_crit(b: &Backend, ride: bool) {
    let f = arena(b, p(A_POS, YAW_POS_X, &[]), p(B_POS, YAW_NEG_X, &[]), None).await;
    let (v, _) = summon(b, &f.a, "oak_boat", [0.5, 64.0, 3.5], "{}").await;
    let cmd = format!("ride {NA} mount @e[type=minecraft:oak_boat,limit=1]");
    if let (true, Backend::SmolMc(_)) = (ride, b) {
        op(
            b,
            &f.a,
            &cmd,
            "started riding",
            "commands.ride.mount.success[",
        )
        .await;
    }
    let m = f.a.mark();
    let console = match b {
        Backend::Stock(s) => Some(s.mark()),
        Backend::SmolMc(_) => None,
    };
    begin_exact(b).await;
    send_exact(b, &f.a, mv(&f.a, [0.5, 65.0, 0.5], YAW_POS_X, false)).await;
    ticks_exact(b, 1).await;
    send_exact(
        b,
        &f.a,
        vec![
            out::move_pos_rot([0.5, 64.5, 0.5], YAW_POS_X, 0.0, false),
            out::client_tick_end(),
        ],
    )
    .await;
    if let (true, Backend::Stock(s)) = (ride, b) {
        s.command(&cmd);
    }
    ticks_exact(b, 1).await;
    send_exact(b, &f.a, atk(f.d.entity())).await;
    ticks_exact(b, 2).await;
    settle_exact(b).await;
    end_exact(b).await;
    if let (true, Backend::Stock(s), Some(c)) = (ride, b, console) {
        s.wait_line(
            c,
            |l| l.contains("started riding"),
            std::time::Duration::from_secs(5),
            "ride feedback",
        )
        .await;
    }
    let ev = f.a.events_since(m);
    let aid = f.a.entity();
    if ride {
        assert!(
            passengers(&ev)
                .iter()
                .any(|(veh, ps)| *veh == v && *ps == vec![aid]),
            "PRECONDITION: A mounted:\n{}",
            quiet(&ev)
        );
    }
    let snd = attack_sounds(&ev);
    if ride {
        assert_health(&f.d, 19.0, "airborne passenger hit");
        assert_eq!(snd, s(&[STRONG]));
        assert_eq!(
            animations(&ev, f.d.entity(), CRIT_ANIM),
            0,
            "no crit animation for a passenger"
        );
    } else {
        assert_health(&f.d, 18.5, "airborne hit (control)");
        assert_eq!(snd, s(&["entity.player.attack.crit"]));
        assert_eq!(
            animations(&ev, f.d.entity(), CRIT_ANIM),
            1,
            "crit animation (control):\n{}",
            quiet(&ev)
        );
    }
    f.a.assert_healthy();
}

/// VANILLA: `Player.isSweepAttack` (full strength, no crit, no knockback
///   attack, `onGround()`) compares `getKnownMovement().horizontalDistanceSqr()`
///   with `(getSpeed() · 2.5)²` = 0.0625 (speed 0.1F, `isSweepAttack`).
///   `ServerPlayer.getKnownMovement`: a passenger whose vehicle is not
///   controlled by it uses `vehicle.getKnownMovement()`; a minecart has no
///   controlling passenger (`Entity.getControllingPassenger` null, not
///   overridden in `AbstractMinecart`), so that is `Entity.getKnownMovement`
///   = the minecart's delta movement.
///   Setup: a NoGravity minecart is summoned in the air next to the arena
///   with `Motion` (0.4, 0, 0) or zero. The `summon` step ticks it once
///   (`OldMinecartBehavior.tick` → no rail → `AbstractMinecart.comeOffTrack`:
///   clamp to `getMaxSpeed` 0.4, not on ground → no ×0.5, move, × air drag
///   0.95F), leaving x ≈ 0.38 (or 0); with no player on it, stock `tick
///   freeze` then keeps it frozen. The console `/ride A mount` (forced:
///   `RideCommand.mount` → `startRiding(force)` → `positionRider`, no
///   attack-ticker reset) runs at the end of a driven tick (after the
///   player tick). `Player.tick` clears `onGround` for passengers, so A is
///   on ground only until its next player tick: an attack handled in the
///   packet gap right after the mount (`wait` 1) sees `onGround = true`
///   (from standing; `startRiding`/`teleportSetPosition` keep it) and the
///   cart's motion as it was (it has not ticked with A yet); one tick later
///   (`wait` 2) A is airborne → never a sweep. `isPassenger()` rules out
///   the crit in every row.
///   wait 1, moving cart: 0.38² ≥ 0.0625 → no sweep → `[strong]`.
///   wait 1, resting cart: 0 → sweep → `[sweep]`.
///   wait 2, resting cart: not on ground → `[strong]`.
///   Diamond sword 7 on D in every row.
/// EXPECT: precondition SetPassengers(cart, [A]); D at 13; sounds as
///   listed per row. No crit animation.
/// LIMITS: the exact cart speed after its one step tick is not asserted;
///   the rows only need it on the right side of 0.25 (0.38 vs 0).
/// DETECTS: sweep speed taken from the rider's own (zero) motion instead of
///   the vehicle's, the vehicle's motion ignored, riders kept on ground
///   (sweeping) while riding, or treated as airborne at once.
async fn sweep_riding_cart(b: &Backend, moving: bool, wait: u64) {
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(HOTBAR0, "diamond_sword", 1)]),
        p(B_POS, YAW_NEG_X, &[]),
        None,
    )
    .await;
    let motion = if moving { "0.4d" } else { "0.0d" };
    let (v, _) = summon(
        b,
        &f.a,
        "minecart",
        [0.5, 64.5, -1.5],
        &format!("{{NoGravity:1b,Motion:[{motion},0.0d,0.0d]}}"),
    )
    .await;
    let cmd = format!("ride {NA} mount @e[type=minecraft:minecart,limit=1]");
    if let Backend::SmolMc(_) = b {
        op(
            b,
            &f.a,
            &cmd,
            "started riding",
            "commands.ride.mount.success[",
        )
        .await;
    }
    let m = f.a.mark();
    let console = match b {
        Backend::Stock(s) => Some(s.mark()),
        Backend::SmolMc(_) => None,
    };
    begin_exact(b).await;
    if let Backend::Stock(s) = b {
        s.command(&cmd);
    }
    ticks_exact(b, wait).await;
    send_exact(b, &f.a, atk(f.d.entity())).await;
    ticks_exact(b, 2).await;
    settle_exact(b).await;
    end_exact(b).await;
    if let (Backend::Stock(s), Some(c)) = (b, console) {
        s.wait_line(
            c,
            |l| l.contains("started riding"),
            std::time::Duration::from_secs(5),
            "ride feedback",
        )
        .await;
    }
    let ev = f.a.events_since(m);
    let aid = f.a.entity();
    assert!(
        passengers(&ev)
            .iter()
            .any(|(veh, ps)| *veh == v && *ps == vec![aid]),
        "PRECONDITION: A mounted the cart:\n{}",
        quiet(&ev)
    );
    assert_health(&f.d, 13.0, "diamond sword from a passenger (no crit)");
    let want = if moving || wait > 1 { STRONG } else { SWEEP };
    assert_eq!(
        attack_sounds(&ev),
        s(&[want]),
        "cart moving: {moving}, attack {wait} tick(s) after the mount"
    );
    assert_eq!(
        animations(&ev, f.d.entity(), CRIT_ANIM),
        0,
        "no crit for a passenger"
    );
    f.a.assert_healthy();
}

dual_cases! {
    boat_fist_hit_damage_10_decays: fist_hit("oak_boat");
    minecart_fist_hit_damage_10_decays: fist_hit("minecart");
    boat_wooden_sword_40_survives: sword_hit("oak_boat", "wooden_sword", false, "oak_boat");
    boat_stone_sword_50_breaks_with_item: sword_hit("oak_boat", "stone_sword", true, "oak_boat");
    minecart_wooden_sword_40_survives: sword_hit("minecart", "wooden_sword", false, "minecart");
    minecart_stone_sword_50_breaks_with_item: sword_hit("minecart", "stone_sword", true, "minecart");
    boat_damage_decays_and_accumulates: accumulate();
    creative_discards_boat_without_item: creative_discard("{}");
    creative_discards_invulnerable_boat: creative_discard("{Invulnerable:1b}");
    invulnerable_boat_nodamage_in_survival: invulnerable_survival();
    falling_hit_on_boat_is_not_critical: no_crit_on_boat();
    sprint_hit_pushes_boat: sprint_push();
    boat_rider_takes_knockback_and_stays_mounted: rider_knockback();
    punching_own_boat_damages_it: own_vehicle(None);
    breaking_own_boat_ejects_rider: own_vehicle(Some("stone_sword"));
    passenger_falling_hit_is_not_critical: passenger_crit(true);
    falling_hit_without_ride_crits_control: passenger_crit(false);
    sword_from_moving_minecart_does_not_sweep: sweep_riding_cart(true, 1);
    sword_right_after_mounting_resting_minecart_sweeps: sweep_riding_cart(false, 1);
    sword_one_tick_after_mounting_minecart_does_not_sweep: sweep_riding_cart(false, 2);
}
