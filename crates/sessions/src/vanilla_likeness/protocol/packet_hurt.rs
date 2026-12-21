//! `ClientboundHurtAnimationPacket` positive parity (`Awaiting validation`).
//!
//! VANILLA SOURCES (paths relative to `unz/net/minecraft/`):
//! - `network/protocol/game/ClientboundHurtAnimationPacket.java`: record
//!   `(int id, float yaw)`; `write` = VarInt id + Float yaw; built from a
//!   `LivingEntity` as `(entity.getId(), entity.getHurtDir())`. Registered as
//!   `CLIENTBOUND_HURT_ANIMATION = createClientbound("hurt_animation")`
//!   (`GamePacketTypes.java:50`); harness type id `0x2b`
//!   (`generated/ids.rs` play_cb::HURT_ANIMATION, decoded by
//!   `harness/packets.rs` as `Cb::HurtAnimation { id, yaw }`).
//! - `server/level/ServerPlayer.java:2312-2315` `indicateDamage(xd, zd)`:
//!   `hurtDir = (float)(Mth.atan2(zd, xd) * 57.2957763671875D -
//!   (double) getYRot())`, then `this.connection.send(new
//!   ClientboundHurtAnimationPacket(this))` — the damaged player's OWN
//!   connection only. This is the ONLY construction site of the packet in
//!   `unz/` (verified by tree-wide grep): `LivingEntity.indicateDamage`
//!   (LivingEntity.java:1769) is a no-op, so non-player entities never
//!   produce one, and no observer/attacker/other player ever receives one.
//! - `world/entity/LivingEntity.java` `dealDefaultKnockback`
//!   (:1379-1398): xd/zd = −(projectile deltaMovement x/z) for a projectile
//!   direct entity, else `sourcePosition − self` (0,0 when absent);
//!   `knockback(0.4, ...)` then `if (!blocked) indicateDamage(xd, zd)` — a
//!   blocked hit (any `damageBlocked > 0`) produces NO packet.
//! - `LivingEntity.hurtServer` (:1254+): early returns (invulnerable, dead,
//!   fire resistance, `damageCooldownTime > 10 && !BYPASSES_COOLDOWN` with
//!   `damage <= lastHurt`) send nothing; the knockback/indicateDamage block
//!   runs only when `tookFullDamage && !NO_KNOCKBACK(source) &&
//!   !(blocked && damage <= 0)`.
//! - `unz/data/minecraft/tags/damage_type/no_knockback.json` lists the
//!   suppressed types (fall, drown, starve, lava/on_fire, generic, magic,
//!   freeze, cactus, ...). `player_attack.json` and `arrow.json` carry no
//!   such tag → melee and arrows animate.
//! - `util/Mth.java:401-451` `atan2` is a table-based approximation (static
//!   init :794-801 builds `ASIN_TAB[i] = Math.asin(i/256)`, `COS_TAB[i] =
//!   Math.cos(...)`); `combat/formulas.rs::hurt_dir` ports it exactly
//!   (re-verified line-by-line here; axis inputs are exact, diagonal
//!   boundary margins checked by `mth_atan2_matrix_anchors`).
//!
//! Existing coverage (dedup): `combat/feedback.rs` asserts one melee yaw
//! geometry (atan2(0,−2), victim yaw 90) and attacker exclusion;
//! `survival/{fall,food,fire}.rs` assert absence for no_knockback types;
//! `combat/shield.rs` asserts no DamageEvent/motion when blocked (not the
//! packet); `combat/cooldown.rs` asserts rejection by health; `combat/crit.rs`
//! asserts the ANIMATE packet (a different packet: `ClientboundAnimatePacket`,
//! actions WAKE_UP/CRITICAL_HIT/MAGIC_CRITICAL_HIT, trackers+self — never the
//! hurt animation); `entities/*` use `DamageEvent | HurtAnimation` OR-patterns
//! without pinning which packet a mob hit emits. This slice adds the yaw
//! matrix, the third-party recipient rule, the mob/packet-kind rule, the
//! shield/cooldown/crit packet gates, and a dual-backend stock witness.
//!
//! Status: every test is NEWLY AUTHORED and AWAITING INDEPENDENT VALIDATION.

use crate::vanilla_likeness::combat::formulas::{hurt_dir, mth_atan2};
use crate::vanilla_likeness::combat::{
    A_POS, B_POS, OFFHAND, YAW_NEG_X, YAW_POS_X, at, damage_events, duel, fight_with, has_sound,
    health, place, sounds, tracked_health, trio,
};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Event, Server, Spec, fmt_events};

fn hurt_animations(ev: &[Event]) -> Vec<(u64, i32, f32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::HurtAnimation { id, yaw } => Some((e.tick, id, yaw)),
            _ => None,
        })
        .collect()
}

fn damage_ticks(ev: &[Event], victim: i32) -> Vec<u64> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::DamageEvent { id, .. } if id == victim => Some(e.tick),
            _ => None,
        })
        .collect()
}

/// One melee geometry row: attacker offset from the victim, the resulting
/// `dealDefaultKnockback` xd/zd (`sourcePosition − victim`) and the victim's
/// yRot subtracted by `indicateDamage`.
struct Row {
    name: &'static str,
    attacker: [f64; 3],
    xd: f64,
    zd: f64,
    victim_yaw: f32,
}

/// VANILLA: `ServerPlayer.indicateDamage` yaw for every attacker direction:
/// victim at (0.5, 64, 0.5); attacker due W/E/S/N (xd/zd on one axis →
/// `Mth.atan2` returns exactly 0/±π/2) and two diagonals (all sign/steep
/// branches), victim yRot ∈ {0, 90, −90}, plus an unwrapped result
/// (yRot −170, west → ~350°, vanilla does NOT normalize into [−180, 180]).
/// PATH: handleAttack → Player.attack → LivingEntity.hurtServer (tookFullDamage,
/// player_attack ∉ no_knockback) → dealDefaultKnockback(xd = A.x − B.x,
/// zd = A.z − B.z) → ServerPlayer.indicateDamage → connection.send.
/// EXPECT: B receives exactly one HurtAnimation(id = B, yaw =
/// `hurt_dir(xd, zd, yRotB)`) at the DamageEvent's tick; B's health drops.
/// WHY: yaw = (float)(Mth.atan2(zd, xd)·57.2957763671875 − yRot); the ported
/// fast atan2 is exact on the axes (self-check below) and the diagonal f32
/// values sit ≥8.4e-7° from any f32 rounding boundary (anchor self-check), so
/// exact f32 equality
/// is sound.
/// DETECTS: wrong formula (sin/cos swap, +yRot instead of −, missing the
/// float cast), yaw normalized to [−180, 180], yaw relative to the ATTACKER's
/// rotation, packet duplicated or missing per direction.
#[tokio::test(start_paused = true)]
async fn hurt_animation_yaw_matrix_melee() {
    const V: [f64; 3] = [0.5, 64.0, 0.5];
    let rows = [
        Row {
            name: "west/yaw0",
            attacker: [-2.5, 64.0, 0.5],
            xd: -3.0,
            zd: 0.0,
            victim_yaw: 0.0,
        },
        Row {
            name: "west/yaw90",
            attacker: [-2.5, 64.0, 0.5],
            xd: -3.0,
            zd: 0.0,
            victim_yaw: 90.0,
        },
        Row {
            name: "west/yaw-90",
            attacker: [-2.5, 64.0, 0.5],
            xd: -3.0,
            zd: 0.0,
            victim_yaw: -90.0,
        },
        Row {
            name: "east/yaw0",
            attacker: [3.5, 64.0, 0.5],
            xd: 3.0,
            zd: 0.0,
            victim_yaw: 0.0,
        },
        Row {
            name: "east/yaw90",
            attacker: [3.5, 64.0, 0.5],
            xd: 3.0,
            zd: 0.0,
            victim_yaw: 90.0,
        },
        Row {
            name: "east/yaw-90",
            attacker: [3.5, 64.0, 0.5],
            xd: 3.0,
            zd: 0.0,
            victim_yaw: -90.0,
        },
        Row {
            name: "south/yaw0",
            attacker: [0.5, 64.0, 3.5],
            xd: 0.0,
            zd: 3.0,
            victim_yaw: 0.0,
        },
        Row {
            name: "south/yaw90",
            attacker: [0.5, 64.0, 3.5],
            xd: 0.0,
            zd: 3.0,
            victim_yaw: 90.0,
        },
        Row {
            name: "south/yaw-90",
            attacker: [0.5, 64.0, 3.5],
            xd: 0.0,
            zd: 3.0,
            victim_yaw: -90.0,
        },
        Row {
            name: "north/yaw0",
            attacker: [0.5, 64.0, -2.5],
            xd: 0.0,
            zd: -3.0,
            victim_yaw: 0.0,
        },
        Row {
            name: "north/yaw90",
            attacker: [0.5, 64.0, -2.5],
            xd: 0.0,
            zd: -3.0,
            victim_yaw: 90.0,
        },
        Row {
            name: "north/yaw-90",
            attacker: [0.5, 64.0, -2.5],
            xd: 0.0,
            zd: -3.0,
            victim_yaw: -90.0,
        },
        Row {
            name: "NE/yaw0",
            attacker: [3.5, 64.0, 3.5],
            xd: 3.0,
            zd: 3.0,
            victim_yaw: 0.0,
        },
        Row {
            name: "SW/yaw90",
            attacker: [-2.5, 64.0, -2.5],
            xd: -3.0,
            zd: -3.0,
            victim_yaw: 90.0,
        },
        Row {
            name: "west/yaw-170-unwrapped",
            attacker: [-2.5, 64.0, 0.5],
            xd: -3.0,
            zd: 0.0,
            victim_yaw: -170.0,
        },
    ];
    for row in rows {
        let f = fight_with(
            Spec::survival(),
            at(row.attacker, YAW_POS_X, &[]),
            at(V, row.victim_yaw, &[]),
            None,
        )
        .await;
        let m = f.b.mark();
        f.a_hits(f.b.entity()).await;
        let ev = f.b.events_since(m);
        let got = hurt_animations(&ev);
        let ctx = fmt_events(&ev);
        let want = hurt_dir(row.xd, row.zd, row.victim_yaw);
        assert_eq!(
            got.len(),
            1,
            "row {}: exactly one HurtAnimation at the victim; got {got:?}\n{ctx}",
            row.name
        );
        assert_eq!(got[0].1, f.b.entity(), "row {}: packet id\n{ctx}", row.name);
        assert_eq!(
            got[0].2, want,
            "row {}: vanilla yaw {} (atan2({}, {})*57.2957763671875 - {}); got {}\n{ctx}",
            row.name, want, row.zd, row.xd, row.victim_yaw, got[0].2,
        );
        // Precondition + tick stamp: the hit landed (DamageEvent, same tick —
        // both packets are created inside one hurtServer pass) and health moved.
        assert_eq!(
            damage_events(&ev, f.b.entity()).len(),
            1,
            "row {}: precondition DamageEvent\n{ctx}",
            row.name
        );
        assert_eq!(
            got[0].0,
            damage_ticks(&ev, f.b.entity())[0],
            "row {}: HurtAnimation shares the DamageEvent tick\n{ctx}",
            row.name
        );
        assert!(
            health(&f.b) < 20.0,
            "row {}: precondition hit landed, health {}\n{ctx}",
            row.name,
            health(&f.b)
        );
        f.b.assert_healthy();
    }
}

/// Port anchor self-check (not a parity test): the axes used by the matrix
/// are exact under `Mth.atan2`, and the diagonal f32 wire values keep a
/// margin ≥ 1e-9° to every f32 rounding boundary (actual minimum across the
/// matrix rows: ~8.5e-7°, SW/yrot0). The port's only cross-platform residual
/// is the table construction: Java `Math.asin/cos` vs Rust `f64::asin/cos`
/// may differ by ≤1 ulp per entry (fastInvSqrt itself is pure bit math),
/// which propagates to ≤ ~2e-14° in the final degrees — the 1e-9 threshold
/// keeps >5 orders of magnitude of safety, so exact f32 equality in the
/// matrix cannot flip on a different libm.
#[test]
fn mth_atan2_matrix_anchors() {
    assert_eq!(mth_atan2(0.0, -3.0), std::f64::consts::PI);
    assert_eq!(mth_atan2(0.0, 3.0), 0.0);
    assert_eq!(mth_atan2(3.0, 0.0), std::f64::consts::FRAC_PI_2);
    assert_eq!(mth_atan2(-3.0, 0.0), -std::f64::consts::FRAC_PI_2);
    for (y, x) in [(3.0f64, 3.0), (-3.0, -3.0)] {
        let approx = mth_atan2(y, x);
        let exact = y.atan2(x);
        assert!(
            (approx - exact).abs() < 1e-7,
            "atan2({y}, {x}): port {approx} vs exact {exact}"
        );
        for yrot in [0.0f64, 90.0] {
            let v = approx * 57.2957763671875 - yrot;
            // Distance in magnitude space: the f32 grid is symmetric around 0
            // for these normal values, so |v| against the |f| boundaries is
            // the exact rounding-boundary distance.
            let m = v.abs();
            let fa = (v as f32).abs();
            let fa_bits = fa.to_bits();
            let bu = f32::from_bits(fa_bits + 1) as f64;
            let bd = f32::from_bits(fa_bits - 1) as f64;
            let margin = (m - (f64::from(fa) + bu) / 2.0)
                .abs()
                .min((m - (f64::from(fa) + bd) / 2.0).abs());
            assert!(
                margin > 1e-9,
                "atan2({y}, {x}) yrot {yrot}: f32 boundary margin {margin} too small"
            );
        }
    }
}

/// VANILLA: `ServerPlayer.indicateDamage` sends via `this.connection.send` —
/// the victim only; `broadcastDamageEvent` (DamageEvent) is the packet that
/// reaches trackers (`sendToTrackingPlayersAndSelf`).
/// PATH: trio fixture (A attacks B, C observes from (0.5, 64, 3)); A at
/// A_POS, B at B_POS facing YAW_NEG_X → xd = −2, zd = 0.
/// EXPECT: B receives exactly one HurtAnimation(B, hurt_dir(−2, 0, 90));
/// A and C receive none; C receives B's DamageEvent (positive tracking
/// evidence); B's health 19 (fist 1.0).
/// WHY: the hurt animation has no observer path in `unz/` (single send site,
/// self connection); observers animate from the DamageEvent instead.
/// DETECTS: broadcast to trackers (client-side double animation), missing
/// DamageEvent at the observer (fake exclusion), hit not landing.
#[tokio::test(start_paused = true)]
async fn hurt_animation_recipient_rule_third_party() {
    let f = trio(None).await;
    let (ma, mb, mc) = (f.a.mark(), f.b.mark(), f.c().mark());
    f.a_hits(f.b.entity()).await;
    let want = hurt_dir(A_POS[0] - B_POS[0], A_POS[2] - B_POS[2], YAW_NEG_X);
    let ev_b = f.b.events_since(mb);
    assert_eq!(
        hurt_animations(&ev_b),
        vec![(damage_ticks(&ev_b, f.b.entity())[0], f.b.entity(), want)],
        "victim gets exactly one HurtAnimation\n{}",
        fmt_events(&ev_b)
    );
    for (who, ev) in [("A", f.a.events_since(ma)), ("C", f.c().events_since(mc))] {
        let n = hurt_animations(&ev).len();
        assert_eq!(
            n,
            0,
            "no HurtAnimation at {who} (self-only)\n{}",
            fmt_events(&ev)
        );
    }
    // Positive evidence: the hit landed and C is tracking B (DamageEvent).
    assert_eq!(
        damage_ticks(&f.c().events_since(mc), f.b.entity()).len(),
        1,
        "observer C must receive B's DamageEvent"
    );
    assert_eq!(health(&f.b), 19.0, "fist damage 1.0");
    f.a.assert_healthy();
    f.b.assert_healthy();
    f.c().assert_healthy();
}

/// VANILLA: the packet is built only in `ServerPlayer.indicateDamage`;
/// `LivingEntity.indicateDamage` (:1769) is a no-op, so damaging a mob emits
/// DamageEvent to trackers but HurtAnimation to NOBODY.
/// PATH: A (fist) attacks a cow at (2.5, 64, 0.5); player_attack ∉
/// no_knockback → knockback runs → cow is not a ServerPlayer → no packet.
/// EXPECT: zero HurtAnimation at A; DamageEvent(cow) at A; cow tracked
/// health < 10 (hit landed).
/// WHY: tree-wide grep of `unz/` finds exactly one construction site
/// (ServerPlayer.java:2314); mobs have no connection to send to.
/// DETECTS: SmolMC emitting HurtAnimation for mob damage (its mobs.rs falls
/// back to `pvp::hurt(id, 0.0)`), or dropping the mob DamageEvent.
#[tokio::test(start_paused = true)]
async fn hurt_animation_absent_for_mob_damage() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("A").await;
    s.tick(2).await;
    for _ in 0..2 {
        place(&a, [0.5, 64.0, 0.5], YAW_POS_X, true);
        s.tick(1).await;
    }
    let cow = s.fixture_mob("cow", [2.5, 64.0, 0.5]).await;
    s.tick(2).await;
    let m = a.mark();
    a.send(out::attack(cow));
    s.tick(2).await;
    let ev = a.events_since(m);
    assert_eq!(
        damage_events(&ev, cow).len(),
        1,
        "precondition: cow DamageEvent\n{}",
        fmt_events(&ev)
    );
    assert!(
        matches!(tracked_health(&a, cow), Some(h) if h < 10.0),
        "precondition: cow damaged, tracked health {:?}\n{}",
        tracked_health(&a, cow),
        fmt_events(&ev)
    );
    assert_eq!(
        hurt_animations(&ev).len(),
        0,
        "vanilla sends HurtAnimation only from ServerPlayer.indicateDamage\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `dealDefaultKnockback` calls `indicateDamage` only `if (!blocked)`;
/// a raised frontal shield fully blocks the hit (`applyItemBlocking` →
/// damageBlocked = 7 > 0 → blocked), so no HurtAnimation.
/// PATH: B raises a shield 5 ticks (blockDelayTicks 5), A (diamond sword)
/// attacks from the front; `onBlocked` plays item.shield.block instead of
/// DamageEvent.
/// EXPECT: zero HurtAnimation at B; A hears exactly one item.shield.block
/// (positive block evidence); B stays at 20.
/// WHY: blocked ⇒ indicateDamage skipped (LivingEntity.java:1396); the block
/// sound is the source-backed proof the shield engaged.
/// DETECTS: hurt animation through a shield, knockback-then-animate on a
/// blocked hit.
#[tokio::test(start_paused = true)]
async fn hurt_animation_blocked_by_shield() {
    let f = duel(Some("diamond_sword"), &[(OFFHAND, "shield", 1)]).await;
    // B already faces YAW_NEG_X (towards A): raising without turning keeps
    // the hit frontal (angle 0 ≤ 90° → DamageReduction blocks everything).
    f.b.send(out::use_item(1, 1, YAW_NEG_X, 0.0));
    f.s.tick(5).await;
    let (ma, mb) = (f.a.mark(), f.b.mark());
    f.a_hits(f.b.entity()).await;
    let ev_a = f.a.events_since(ma);
    let ev_b = f.b.events_since(mb);
    assert!(
        has_sound(&ev_a, "item.shield.block"),
        "precondition: shield block sound at A\n{}",
        fmt_events(&ev_a)
    );
    assert_eq!(
        sounds(&ev_a)
            .iter()
            .filter(|s| s.name == "item.shield.block")
            .count(),
        1,
        "exactly one block sound\n{}",
        fmt_events(&ev_a)
    );
    assert!(
        hurt_animations(&ev_b).is_empty(),
        "blocked hit must not animate\n{}",
        fmt_events(&ev_b)
    );
    assert_eq!(health(&f.b), 20.0, "fully blocked");
    f.a.assert_healthy();
    f.b.assert_healthy();
}

/// VANILLA: `hurtServer` cooldown gate — the second fist 3 ticks later has
/// damage 1.0·factor(1.5/5) = 0.272 ≤ lastHurt 1.0 with
/// damageCooldownTime 17 > 10 → early return: no second DamageEvent and no
/// second HurtAnimation.
/// PATH: duel(None): hit 1 (lands), tick(1), hit 2 (rejected).
/// EXPECT: across both windows exactly one HurtAnimation and one DamageEvent
/// at B; health 19.
/// WHY: the rejection returns before `dealDefaultKnockback`
/// (LivingEntity.java:1290-1296), so both feedback packets are absent.
/// DETECTS: animate/damage-event on a rejected hit, duplicate animation on
/// the landing hit.
#[tokio::test(start_paused = true)]
async fn hurt_animation_cooldown_rejection_single_packet() {
    let f = duel(None, &[]).await;
    let m1 = f.b.mark();
    f.a.send(out::attack(f.b.entity()));
    f.s.tick(1).await;
    let m2 = f.b.mark();
    f.a_hits(f.b.entity()).await;
    let ev1 = f.b.events_since(m1);
    let ev2 = f.b.events_since(m2);
    assert_eq!(
        hurt_animations(&ev1).len(),
        1,
        "first hit animates once\n{}",
        fmt_events(&ev1)
    );
    assert_eq!(
        hurt_animations(&ev1)[0].0,
        damage_ticks(&ev1, f.b.entity())[0],
        "first hit: same tick as DamageEvent"
    );
    assert!(
        hurt_animations(&ev2).is_empty(),
        "rejected hit must not animate\n{}",
        fmt_events(&ev2)
    );
    assert_eq!(
        damage_events(&ev2, f.b.entity()).len(),
        0,
        "rejected hit sends no DamageEvent\n{}",
        fmt_events(&ev2)
    );
    assert_eq!(health(&f.b), 19.0, "fist 1.0 then rejected 0.272");
    f.b.assert_healthy();
}

/// VANILLA: a critical hit still runs the full `hurtServer` path —
/// `ServerPlayer.crit` (ANIMATE to trackers+self, a different packet) does
/// not replace `indicateDamage`; the yaw uses the same formula with the
/// victim's yRot.
/// PATH: A falls on B (diamond sword crit): ANIMATE(B, CRITICAL_HIT=1) to A;
/// HurtAnimation(B, hurt_dir(−2, 0, 90)) to B.
/// EXPECT: B receives exactly one HurtAnimation with the melee yaw; A
/// receives Animate(B, 1) (positive crit evidence); B at 9.5 (crit:
/// `Player.attack` `baseDamage *= 1.5F` → diamond sword 7 × 1.5 = 10.5).
/// WHY: `Player.attack` → `crit()` + `hurt()` are independent; crit only adds
/// the ANIMATE packet.
/// DETECTS: crit suppressing the hurt animation, ANIMATE/HURT_ANIMATION
/// confusion, yaw formula diverging on the crit path.
#[tokio::test(start_paused = true)]
async fn hurt_animation_crit_same_formula() {
    let f = duel(Some("diamond_sword"), &[]).await;
    place(&f.a, [0.5, 65.0, 0.5], YAW_POS_X, false);
    f.s.tick(1).await;
    place(&f.a, [0.5, 64.5, 0.5], YAW_POS_X, false);
    f.s.tick(1).await;
    let (ma, mb) = (f.a.mark(), f.b.mark());
    f.a_hits(f.b.entity()).await;
    let ev_a = f.a.events_since(ma);
    let ev_b = f.b.events_since(mb);
    assert!(
        ev_a.iter()
            .any(|e| matches!(e.pkt, Cb::Animate { id, action: 1 } if id == f.b.entity())),
        "precondition: crit ANIMATE(B, 1) at A\n{}",
        fmt_events(&ev_a)
    );
    let want = hurt_dir(A_POS[0] - B_POS[0], A_POS[2] - B_POS[2], YAW_NEG_X);
    assert_eq!(
        hurt_animations(&ev_b),
        vec![(damage_ticks(&ev_b, f.b.entity())[0], f.b.entity(), want)],
        "crit victim animates once with the melee yaw\n{}",
        fmt_events(&ev_b)
    );
    assert_eq!(health(&f.b), 9.5, "crit: 7 * 1.5 = 10.5 damage");
    f.a.assert_healthy();
    f.b.assert_healthy();
}

// ---- dual-backend stock witness -----------------------------------------

/// Shared scenario: runs the identical assertions on SmolMC and live stock.
async fn scenario_hurt_animation_positive_and_recipients(b: &Backend) {
    let a = b.join("Actor").await;
    let v = b.join("Victim").await;
    let o = b.join("Observer").await;
    b.freeze().await;
    b.move_player(&a, "Actor", [-2.5, 64.0, 0.5], Some((YAW_POS_X, 0.0)))
        .await;
    b.move_player(&v, "Victim", [0.5, 64.0, 0.5], Some((YAW_NEG_X, 0.0)))
        .await;
    b.move_player(&o, "Observer", [0.5, 64.0, 3.5], None).await;
    b.tick(1).await;
    let vid = v.entity();
    let (am, vm, om) = (a.mark(), v.mark(), o.mark());
    a.send(out::attack(vid));
    b.quiet().await;
    b.tick(2).await;
    let ev_v = v.events_since(vm);
    let ev_a = a.events_since(am);
    let ev_o = o.events_since(om);
    let want = hurt_dir(-3.0, 0.0, YAW_NEG_X);
    assert_eq!(
        hurt_animations(&ev_v),
        vec![(damage_ticks(&ev_v, vid)[0], vid, want)],
        "victim: exactly one HurtAnimation with yaw {}\n{}",
        want,
        fmt_events(&ev_v)
    );
    assert!(
        hurt_animations(&ev_a).is_empty(),
        "attacker: no HurtAnimation\n{}",
        fmt_events(&ev_a)
    );
    assert!(
        hurt_animations(&ev_o).is_empty(),
        "observer: no HurtAnimation\n{}",
        fmt_events(&ev_o)
    );
    assert_eq!(
        damage_ticks(&ev_o, vid).len(),
        1,
        "observer: DamageEvent proves tracking\n{}",
        fmt_events(&ev_o)
    );
    assert!(
        health(&v) < 20.0,
        "precondition: the hit landed, health {}",
        health(&v)
    );
    a.assert_healthy();
    v.assert_healthy();
    o.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn stock_witness_hurt_animation_positive_and_recipients() {
    let b = Backend::smolmc(Spec::survival()).await;
    scenario_hurt_animation_positive_and_recipients(&b).await;
}

#[tokio::test]
#[ignore = "needs the stock 26.3 reference server"]
async fn stock_witness_hurt_animation_positive_and_recipients_stock() {
    let b = Backend::stock("smolmc-flat").await;
    scenario_hurt_animation_positive_and_recipients(&b).await;
}
