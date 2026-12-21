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
//!
//! F6 coverage-gap group (2026-12-20, gate-1 follow-up; appended tests only):
//! the projectile `−deltaMovement` knockback direction (bounded by the
//! vanilla triangle-spread support, since every player-fired projectile
//! carries RNG spread), the `tookFullDamage == false` partial-damage branch
//! (fist then sword within the cooldown window), and the dual-backend stock
//! twins for both. The third F6 item — `blocked && damage > 0`
//! (partially-blocked) — is UNREACHABLE in vanilla 26.3 and is recorded as
//! an exclusion, not a test: the shield is the only `BLOCKS_ATTACKS` item
//! (`Items.java:1759-1760`) and its single `DamageReduction(90°, base 0,
//! factor 1)` (`BlocksAttacks.java:118-124`, clamped to `[0, dealt]` at
//! `:86-95`) makes `damageBlocked` either 0 or the full dealt damage, so
//! `blocked` implies `damage == 0` implies `fullyBlocked`.

use crate::vanilla_likeness::combat::formulas::{hurt_dir, mth_atan2};
use crate::vanilla_likeness::combat::motions;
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

// ---- F6 coverage-gap group: projectile direction + partial damage --------

/// Spread-derived yaw window for the full-charge arrow row below.
///
/// VANILLA inputs: triangle spread bound `0.0172275 * uncertainty`
/// (`Projectile.getMovementToShoot`, Projectile.java:169-171, uncertainty
/// 1.0 from BowItem.java:47); launch power `pow * 3.0F` with `pow == 1.0`
/// at >= 20 ticks of draw (BowItem.java:36-47); direction from
/// `shootFromRotation` (Projectile.java:186-194) at yRot −4°, xRot 0°.
/// Knockback xd/zd = −(launch v.x/z) (LivingEntity.java:1385-1389 with
/// Projectile.java:437-442); yaw = atan2(zd, xd)·57.2957763671875 − 0
/// (ServerPlayer.indicateDamage, victim yRot 0). Edges widened by 2e-4°
/// for: normalize() drift <= 1e-5°, f32 quantisation <= 4e-6°, the
/// 57.2957763671875 constant <= 5e-6° from 180/π, Mth table vs true
/// trig <= 1e-5° — all derived, total < 1e-4°.
const PROJ_WINDOW_LO: f32 = -95.0707;
const PROJ_WINDOW_HI: f32 = -92.9630;

/// Shared scenario: a full-charge arrow hits the victim 3.0 blocks away on
/// an aim 4° off the shooter→victim axis, so the projectile knockback
/// direction (−deltaMovement) is distinguishable from the sourcePosition
/// branch (which would yield exactly −90° here).
async fn scenario_hurt_animation_projectile_window(b: &Backend) {
    const AIM: f32 = -4.0;
    let a = b.join("Actor").await;
    let v = b.join("Victim").await;
    b.freeze().await;
    b.move_player(&a, "Actor", [0.5, 64.0, 0.5], Some((AIM, 0.0)))
        .await;
    b.move_player(&v, "Victim", [0.5, 64.0, 3.5], Some((0.0, 0.0)))
        .await;
    b.set_hotbar_slots(&a, "Actor", &[(0, "bow", 1), (1, "arrow", 1)])
        .await;
    b.tick(1).await;
    // Full draw: 30 >= 20 ticks (BowItem pow == 1.0 -> power 3.0, crit).
    a.send_all(vec![out::use_item(0, 1, AIM, 0.0), out::client_tick_end()]);
    b.quiet().await;
    b.tick_bulk(30).await;
    let vm = v.mark();
    a.send_all(vec![
        out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick(6).await;
    let ev = v.events_since(vm);
    let got = hurt_animations(&ev);
    let ctx = fmt_events(&ev);
    assert_eq!(
        got.len(),
        1,
        "exactly one HurtAnimation at the victim; got {got:?}\n{ctx}"
    );
    assert_eq!(got[0].1, v.entity(), "packet id\n{ctx}");
    assert!(
        got[0].2 >= PROJ_WINDOW_LO && got[0].2 <= PROJ_WINDOW_HI,
        "vanilla yaw window [{PROJ_WINDOW_LO}, {PROJ_WINDOW_HI}] \
         (spread-derived; the sourcePosition branch would give exactly \
         -90, +deltaMovement about +87); got {}\n{ctx}",
        got[0].2
    );
    // Precondition: the arrow actually hit (same tick, health dropped).
    assert_eq!(
        damage_events(&ev, v.entity()).len(),
        1,
        "precondition: arrow DamageEvent\n{ctx}"
    );
    assert_eq!(
        got[0].0,
        damage_ticks(&ev, v.entity())[0],
        "HurtAnimation shares the DamageEvent tick\n{ctx}"
    );
    assert!(
        health(&v) < 20.0,
        "precondition: arrow landed, health {}\n{ctx}",
        health(&v)
    );
    a.assert_healthy();
    v.assert_healthy();
}

/// VANILLA: `LivingEntity.dealDefaultKnockback` (LivingEntity.java:1380-1400)
/// takes the projectile branch (:1385-1389) for a `Projectile` direct entity:
/// xd/zd = −`calculateHorizontalHurtKnockbackDirection` = −(projectile
/// deltaMovement.x/.z) (`Projectile.java:437-442` returns
/// `(getDeltaMovement().x, .z)`), then `knockback(0.4, ...)` (:1395) and
/// `if (!blocked) indicateDamage(xd, zd)` (:1396-1398);
/// `ServerPlayer.indicateDamage` (:2312-2315) sends HurtAnimation
/// (yaw = atan2(zd, xd)·57.2957763671875 − victim yRot) to the victim only.
/// Launch velocity: `BowItem.releaseUsing` (:36-47; pow 1.0 at >= 20 ticks
/// of draw → power 3.0, uncertainty 1.0) → `BowItem.shootProjectile`
/// (:62-64) → `Projectile.shootFromRotation` (:186-194) →
/// `getMovementToShoot` (:169-171): (dir + triangle(0, 0.0172275)/axis) × 3.
/// `AbstractArrow.tick` (:175-273): the entity-hit scan (`stepMoveAndHit`,
/// :255-257) runs BEFORE air drag (:264 `applyInertia(0.99)`) and gravity
/// (:268), so the knockback direction reads the LAUNCH velocity exactly.
/// PATH: A (bow, 30-tick draw, yRot −4°) releases; the arrow spawns at
/// A's eye −0.1 (`AbstractArrow` ctor :121-124) and crosses B's box
/// (B 3.0 blocks +z; the 4° aim keeps the shot direction ≠ sourcePosition−
/// victim) on its first tick; B's hurtServer (tookFullDamage, arrow ∉
/// no_knockback.json) → dealDefaultKnockback projectile branch →
/// HurtAnimation at B.
/// EXPECT: B receives exactly one HurtAnimation with yaw inside the
/// spread-derived window [−95.0707, −92.9630] (constants above); one
/// DamageEvent at B at the same tick; health < 20.
/// WHY: v = (sin4° + sx, 0, cos4° + sz)×3, sx, sz ∈ [−0.0172275,
/// +0.0172275] (triangle support); xd = −v.x ∈ [−0.26095, −0.15759],
/// zd = −v.z ∈ [−3.04437, −2.94101]; atan2 ∈ [−π + atan(2.94101/0.26095),
/// −π + atan(3.04437/0.15759)] = [−95.0705°, −92.9632°] at
/// 57.2957763671875°/rad. The window excludes the sourcePosition branch
/// (xd 0, zd −3 → exactly −90°, 2.96° clear) and a +deltaMovement sign
/// flip (≈ +87°). RNG is bounded, not seed-controlled, so the assertion is
/// the proven window, not an exact f32.
/// DETECTS: knockback direction from sourcePosition−victim instead of
/// −deltaMovement, +deltaMovement sign flip, atan2 axis swap, drag/gravity
/// applied before the hit scan changing the direction, duplicated or
/// missing packet.
/// LIMITS: single arrow, stationary shooter, flat world; B's yRot 0 is the
/// only subtracted rotation; the window is one spread sample wide by
/// construction (vanilla RNG).
#[tokio::test(start_paused = true)]
async fn hurt_animation_projectile_arrow_minus_delta_movement() {
    let b = Backend::smolmc(Spec::survival()).await;
    scenario_hurt_animation_projectile_window(&b).await;
}

#[tokio::test]
#[ignore = "needs the stock 26.3 reference server"]
async fn stock_witness_hurt_animation_projectile_window_stock() {
    let b = Backend::stock("smolmc-flat").await;
    scenario_hurt_animation_projectile_window(&b).await;
}

/// LpVec3 half-step at scale 1: `LpVec3.write` (LpVec3.java:46-75) packs
/// each component as `round((v/s·0.5 + 0.5)·32766)` (`pack`, :77-79; s =
/// ceil of the max |component| = 1 for the 0.4 knockback velocity), so the
/// maximum wire rounding error is s/32766 = 1/32766 ≈ 3.05e-5 per component.
const LPV_HALF_STEP: f64 = 1.0 / 32766.0;

/// Health values carried by `Cb::Health` packets in a client's window, in
/// arrival order (`Cb::Health`, harness packets.rs:1367; applied to the
/// client state at harness mod.rs:1872-1875).
fn window_healths(ev: &[Event]) -> Vec<f32> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Health { health, .. } => Some(*health),
            _ => None,
        })
        .collect()
}

/// Shared scenario: fist (full damage) then diamond sword within the
/// cooldown window pins the `tookFullDamage == false` partial branch.
///
/// WHY THE SWITCH NEEDS A DETECT-TICK GATE BEFORE HIT 2: the held item's
/// attribute modifiers are NOT registered synchronously with
/// `handleSetCarriedItem` (ServerGamePacketListenerImpl.java:1721-1733 —
/// only `setSelectedSlot`). They register per ENTITY TICK by
/// `LivingEntity.detectEquipmentUpdates` (tick path :2943 →
/// `collectEquipmentChanges` :3139-3146: `forEachModifier` →
/// `instance.addTransientModifier`), and `Player.attack` reads
/// `baseDamage = getAttributeValue(ATTACK_DAMAGE)` (:921) from those live
/// instances. A same-batch hit 2 (stock evidence: shard-c7vsu3gq) read the
/// stale bare-hand 1.0 → damage 0.20128 ≤ lastHurt 1.0 → rejected
/// (NODAMAGE 1308). So flush 1 = [attack-1, switch] (FIFO queue,
/// PacketProcessor.java:14, :33-38, drained by `processPacketsAndTick`,
/// MinecraftServer.java:1095-1108, every ~50 ms regardless of freeze),
/// then WAIT for V's SetEquipment — sent by `handleEquipmentChanges`
/// (LivingEntity.java:3180-3194) on the SAME `collectEquipmentChanges`
/// call that registered the modifiers (:3139-3146 run BEFORE the packet
/// send at :3193), so its arrival proves the detect tick ran and hit 2
/// will read 7.0 — then send attack-2.
///
/// WHY THE WAIT IS A LIGHT POLL, NOT quiet()/step BARRIERS: a frozen stock
/// server free-runs PLAYER ticks in real time (`tickConnection` ungated,
/// MinecraftServer.java:1234, :1274-1276 → listener `tick()` → `tickPlayer`
/// → `doTick` (ServerGamePacketListenerImpl.java :308-331) →
/// `ServerPlayer.tick` cooldown decrement :669-670), while `time query
/// gametime` (WORLD time) stays frozen. DIAG run test-r5u0iexi: quiet()
/// barriers let ~20-25 PLAYER ticks pass (two 5/6 FoodData regen chunks,
/// FoodData.java:50-58; wall 1225 ms ≈ 24.5 ticks) while receipt stamps
/// spanned 2 WORLD ticks — cooldown decayed to ≤ 10, hit 2 landed FULL.
/// Every stock step/quiet costs ≥ 150 ms ≈ 3 player ticks, so the gate
/// polls V's stream with 15 ms real sleeps (stock) — the witness lands
/// ~2-4 player ticks after hit 1, keeping the cooldown gate (20−n > 10,
/// LivingEntity.java:1293) and the strict (17.0, 19.0) band (damage_2 =
/// 7×(0.2+s²×0.8) < 2 needs ticker ≤ 3, s = (ticker+0.5)/12.5,
/// Player.java:1801-1802) intact. SmolMC applies the switch
/// synchronously (same-flush run test-l_ny4u5d dealt damage_2 = 1.40896 =
/// sword base), so its poll advances one server tick per iteration.
async fn scenario_hurt_animation_partial_damage(b: &Backend) {
    let a = b.join("Actor").await;
    let v = b.join("Victim").await;
    b.freeze().await;
    // Explicit empty inventories BEFORE the charge window: SmolMC joins with
    // a starter kit (a separate POLICY defect per combat/mod.rs) while
    // vanilla joins empty-handed; the diamond sword goes into hotbar slot 1
    // (selection stays slot 0 = bare hands for hit 1), and every inventory
    // op's stock overhead is absorbed by the saturated charge below.
    b.set_hotbar_slots(&a, "Actor", &[(1, "diamond_sword", 1)])
        .await;
    b.set_hotbar0(&v, "Victim", None).await;
    b.move_player(&a, "Actor", [0.5, 64.0, 0.5], Some((YAW_POS_X, 0.0)))
        .await;
    b.move_player(&v, "Victim", [2.5, 64.0, 0.5], Some((YAW_NEG_X, 0.0)))
        .await;
    // CHARGE = 40 ticks (combat/mod.rs): saturates attack strength — fist
    // delay = 1/4.0×20 = 5 ticks and getAttackStrengthScale clamps
    // (ticker+0.5)/delay to 1.0 (Player.java:1796, :1801-1802) — so hit 1
    // deals 1.0 × (0.2 + 1.0²×0.8) = 1.0 exactly on both backends.
    b.tick_bulk(40).await;
    let (am1, vm1) = (a.mark(), v.mark());
    // Flush 1: hit 1 (bare hands, full strength s = 1.0) + the switch to
    // the pre-placed hotbar-slot-1 sword (handleSetCarriedItem :1721-1733 —
    // a mid-window set_hotbar0 is unusable: stock's clear/give console
    // waits spend ~15 player ticks, so the `> 10` cooldown gate
    // (LivingEntity.java:1293) never opens).
    a.send_all(vec![out::attack(v.entity()), out::set_carried_item(1)]);
    // Detect-tick witness gate: V's stream carries SetEquipment for A's
    // main-hand slot 0 = diamond sword (item 1050, generated/ids.rs ITEMS
    // index 1345−295 = 1050). Its arrival proves `collectEquipmentChanges`
    // (LivingEntity.java:3139-3146) ran — attack-2 below reads 7.0, not the
    // stale 1.0 (shard-c7vsu3gq). The poll is deliberately LIGHT: stock
    // player ticks free-run ~20/s and the witness lands ~2-4 ticks after
    // hit 1, so 15 ms sleeps keep the cooldown gate and the strict
    // (17.0, 19.0) band intact (a step/quiet would cost ≥ 3 player ticks
    // each); SmolMC applies the switch synchronously, so one server tick
    // per iteration suffices there.
    let want_id = a.entity();
    let mut seen = false;
    for _ in 0..8 {
        seen = v.st().events[vm1..].iter().any(|e| {
            matches!(
                &e.pkt,
                Cb::Equipment { id, slots }
                    if *id == want_id
                        && slots
                            .iter()
                            .any(|(slot, it)| *slot == 0 && it.item == 1050)
            )
        });
        if seen {
            break;
        }
        if b.is_stock() {
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        } else {
            b.tick(1).await;
        }
    }
    assert!(
        seen,
        "switch took effect: V's stream carries SetEquipment for A's \
         main-hand slot 0 = diamond sword (item 1050) — tracker broadcast \
         of the held-item change AND proof the detect tick registered the \
         sword's attribute modifiers before attack-2 (LivingEntity.java \
         :2943, :3139-3146, :3180-3194, :3193)\n{}",
        fmt_events(&v.events_since(vm1))
    );
    // Hit 2: sword 7.0 > lastHurt 1.0 with damageCooldownTime > 10 →
    // partial branch (LivingEntity.java:1293-1300). Ticker: hit 1's
    // onAttack reset it (Player.java:928, :1815-1817) and the switch's
    // held-item change reset it again at the detect tick (:267-276); the
    // light poll above keeps s ≤ ~0.24 → damage_2 ∈ [1.40896, ~1.945] > 1.0.
    a.send(out::attack(v.entity()));
    b.tick(2).await;
    let ev_b1 = v.events_since(vm1);
    let ev_a1 = a.events_since(am1);
    // The window covers BOTH hits: hit 1 (full) contributes
    // exactly one HurtAnimation, DamageEvent, motion packet and hurt sound
    // each; hit 2 (partial) contributes NONE of them — the whole feedback
    // block (broadcastDamageEvent, markHurt, dealDefaultKnockback →
    // syncVelocity, playHurtSound) sits inside `if (tookFullDamage)`
    // (LivingEntity.java:1311-1329, :1340-1343). So each count being 1
    // proves both roles at once: a full-branch hit 2 would double the
    // counts and fail here; a rejection would keep them at 1 but then the
    // WEAK sound and the hit-2 health sync (below) are missing.
    assert_eq!(
        hurt_animations(&ev_b1).len(),
        1,
        "hit 1 precondition: one HurtAnimation\n{}",
        fmt_events(&ev_b1)
    );
    assert_eq!(
        damage_events(&ev_b1, v.entity()).len(),
        1,
        "hit 1 precondition: DamageEvent\n{}",
        fmt_events(&ev_b1)
    );
    // Knockback velocity: dealDefaultKnockback → knockback(0.4000000059604645,
    // −2, 0) (LivingEntity.java:1380-1400). knockback (:1748-1763) reads the
    // EXISTING deltaMovement: x = 0/2 − normalize(−2,0,0).x·power = power;
    // onGround y = min(0.4, existing.y/2 + power); z = 0. A grounded,
    // stationary player rests at the travelInAir fixed point
    // vy = −(gravity 0.08 × verticalFriction) where verticalFriction =
    // computeModifiedFriction(0.98F, AIR_DRAG_MODIFIER 1.0) = 0.98F
    // (LivingEntity.java:2603-2633, :515-517; Attributes.java:11,29;
    // Entity.java:944-946 omnidirectionalAirMover false; Player.java:1358-1382
    // delegates to super.travel) → vy = −0.08 × 0.98F = −0.0784000015258789,
    // so y = min(0.4, −0.03920000076293945 + 0.4000000059604645) =
    // 0.3608000051975250. The motion packet is sent by
    // Player.causeExtraKnockback's syncVelocity path (markHurt set the flag;
    // getKnockback = 0 without enchantments, LivingEntity.java:1676-1685).
    const POWER: f64 = 0.4000000059604645; // 0.4F widened (:1395)
    const RESTING_VY: f64 = -(0.08 * 0.9800000190734863); // 0.98F widened
    let want_vel: [f64; 3] = [POWER, 0.4f64.min(RESTING_VY / 2.0 + POWER), 0.0];
    let got_vel = motions(&ev_b1, v.entity());
    assert_eq!(
        got_vel.len(),
        1,
        "hit 1 precondition: exactly one knockback motion packet; got \
         {got_vel:?}\n{}",
        fmt_events(&ev_b1)
    );
    for (got, want) in got_vel[0].iter().zip(want_vel) {
        assert!(
            (got - want).abs() <= LPV_HALF_STEP,
            "hit 1 motion component {got} vs vanilla {want} (LpVec3 \
             scale-1 half-step {})\n{}",
            LPV_HALF_STEP,
            fmt_events(&ev_b1)
        );
    }
    assert!(
        has_sound(&ev_a1, "entity.player.hurt"),
        "hit 1 precondition: hurt sound at A\n{}",
        fmt_events(&ev_a1)
    );
    // Health is read from the hit-window's own health syncs, not the last
    // SetHealth: stock passive regen (FoodData.java:50-58 — naturalRegen,
    // saturation 5 > 0, isHurt, food 20 → heal min(saturation, 6)/6 = 5/6
    // per 10 ticks, exhaustion churn saturation 5→4) restores V toward 20
    // within 1-2 ticks of the hit (stock evidence: 19.0 → 19.833334 → 20.0).
    // A 19.0 sync exists iff hit 1 dealt exactly 1.0 (V starts at 20; regen
    // chunks are 5/6 and cannot land on 19.0 from below).
    let h1 = window_healths(&ev_b1);
    assert!(
        h1.contains(&19.0),
        "hit 1: fist damage 1.0 (window healths {h1:?})\n{}",
        fmt_events(&ev_b1)
    );
    // Switch-take-effect witness (TRACKER side): A's MAINHAND equipment slot
    // changed empty→sword, so `LivingEntity.detectEquipmentUpdates`
    // (:3093-3100, per entity tick) → `handleEquipmentChanges` (:3180-3194)
    // → `ChunkMap.sendToTrackingPlayers(A, SetEquipment[(0, sword)])` —
    // trackers only, self excluded (`TrackedEntity.updatePlayer`
    // :1605-1606 `player != this.entity`; the equipment send site
    // LivingEntity.java:3193 is `sendToTrackingPlayers`, not `…AndSelf`;
    // self-exclusion is separately asserted by the existing approved
    // items/hands.rs::equipment_not_sent_to_self — not duplicated here).
    // Stock evidence: V received `Equipment { id: 1, slots: [(0, Stack {
    // item: 1050 })] }` at the switch's first player tick (DIAG run
    // test-r5u0iexi, t=111). Its absence in V's window would mean the
    // switch never processed server-side (FIFO ordering proof); item 1050 =
    // diamond_sword (generated/ids.rs ITEMS index 1345−295 = 1050).
    assert!(
        ev_b1.iter().any(|e| matches!(
            &e.pkt,
            Cb::Equipment { id, slots }
                if *id == a.entity()
                    && slots
                        .iter()
                        .any(|(slot, st)| *slot == 0 && st.item == 1050)
        )),
        "switch took effect: V's stream carries SetEquipment for A's \
         main-hand slot 0 = diamond sword (item 1050) — tracker broadcast \
         of the held-item change (LivingEntity.java:3093-3100, :3180-3194, \
         :3193)\n{}",
        fmt_events(&ev_b1)
    );
    // Hit-2 positive evidence: WEAK plays only inside wasHurt when
    // scale <= 0.9 (Player.java:931, :961-973, :1022-1029; the partial
    // branch keeps hurtServer's success return, LivingEntity.java:1376).
    assert!(
        has_sound(&ev_a1, "entity.player.attack.weak"),
        "partial hit was hurt-processed at reduced strength: WEAK present\n{}",
        fmt_events(&ev_a1)
    );
    // Hit-2 silence: exactly one hurt sound in the window — hit 1's; a
    // full-branch hit 2 would add a second (playHurtSound gate,
    // LivingEntity.java:1340-1343).
    let hurt_sounds = sounds(&ev_a1)
        .iter()
        .filter(|s| s.name == "entity.player.hurt")
        .count();
    assert_eq!(
        hurt_sounds,
        1,
        "partial hit plays no hurt sound: exactly one (hit 1's) in the \
         window\n{}",
        fmt_events(&ev_a1)
    );
    // Hit-2 damage = 7.0 × (0.2 + s²×0.8) (Player.java:924-929,
    // :1167-1172) with s = clamp((ticker+0.5)/12.5, 0, 1) (:1801-1802);
    // the detect-tick gate above bounds ticker to ~1-3 player ticks after
    // the switch (light 15 ms poll, not steps) → s ≤ 0.28 → damage_2 ≤
    // 1.839. The partial sync = base − (damage_2 − lastHurt) = base −
    // damage_2 + 1.0 (lastHurt = 1.0 from hit 1): strict phase (base
    // 19.0, no regen chunk yet) → sync ∈ [18.161, 18.591], inside
    // (17.0, 19.0). The regen bases need ticker ≥ 3 (19.8333) / ≥ 4
    // (20.0) for sync < 19.0 — unreachable in this ~1-3-tick window
    // (a landed regen chunk needs 10 hurt player ticks, FoodData:50-58).
    // The band excludes hit 1's 19.0, the regen churn (19.83/20.0) and a
    // rejection (no second sync at all); the FULL-vs-PARTIAL discrimination
    // is carried by the counts above (a full-branch hit 2 doubles
    // HurtAnimation, DamageEvent, motion and hurt sound; a full-branch
    // sync ≈ 20 − 7.0×(0.2+s²×0.8) ≤ 17.0 for the saturated scales that
    // produce it also lands outside the band).
    let h2 = window_healths(&ev_b1);
    assert!(
        h2.iter().any(|h| *h > 17.0 && *h < 19.0),
        "partial hit applies damage − lastHurt: a window health sync \
         inside (17.0, 19.0) (LivingEntity.java:1298); window healths \
         {h2:?}\n{}",
        fmt_events(&ev_b1)
    );
    a.assert_healthy();
    v.assert_healthy();
}

/// VANILLA: `LivingEntity.hurtServer` partial-damage branch
/// (:1292-1300): with `damageCooldownTime > 10` and `damage > lastHurt`,
/// `actuallyHurt(damage − lastHurt)` runs and `tookFullDamage = false`;
/// the whole feedback block (:1311-1329: `broadcastDamageEvent`,
/// `markHurt`, `dealDefaultKnockback` → `indicateDamage`) is inside
/// `if (tookFullDamage)`, and `playHurtSound` (:1340-1343) likewise — so a
/// partial hit applies only the delta health, with NO DamageEvent, NO
/// HurtAnimation, NO knockback motion and NO hurt sound. Rejection
/// (`damage <= lastHurt`, :1294-1296) returns false before `actuallyHurt`,
/// so `hurtOrSimulate` is false and Player.attack takes the nodamage path
/// (:973: NODAMAGE sound, NO weak sound). Cooldown state: hit 1 sets
/// `damageCooldownTime = 20` (:1303); players decrement it per tick
/// (ServerPlayer.java:669-670) — and a frozen stock server free-runs player
/// ticks in real time (tickConnection ungated, MinecraftServer.java:1234,
/// :1274-1276). The switch's attribute modifiers register per entity tick
/// (detectEquipmentUpdates :2943 → collectEquipmentChanges :3139-3146),
/// NOT synchronously with handleSetCarriedItem (:1721-1733), so the flow is:
/// ONE flush [attack-1, switch] (FIFO, PacketProcessor.java:14, :33-38;
/// MinecraftServer.java:1095-1108 every ~50 ms regardless of freeze) →
/// light-poll wait for V's SetEquipment (proof the detect tick ran —
/// stock evidence shard-c7vsu3gq: same-batch hit 2 read the stale 1.0 and
/// was rejected, NODAMAGE 1308) → attack-2. Cooldown 20−n > 10 (:1293)
/// and the ticker (reset by hit 1's onAttack, Player.java:928, :1815-1817,
/// and again by the held-item change at the detect tick, :267-276) stays
/// ≤ ~3 → s ≤ 0.28 (:1801-1802; sword delay 20/1.6, :1790-1792) →
/// damage_2 = 7.0×(0.2+s²×0.8) ≤ 1.839 > lastHurt 1.0 → partial.
/// PATH: duel geometry (A fist at (0.5,64,0.5) → V at (2.5,64,0.5)); both
/// inventories explicitly cleared (SmolMC joins with a starter kit);
/// CHARGE 40 ticks saturates the fist strength scale (delay 5, clamp 1.0);
/// flush 1 sends attack-1 (bare hands, full: fist 1.0 × (0.2 + 1.0²×0.8)
/// = 1.0) + ServerboundSetCarriedItem to the pre-placed hotbar-slot-1 sword
/// (a mid-window set_hotbar0 spends ~15 stock player ticks on clear/give,
/// so the `> 10` cooldown gate never opens). DIAG evidence for the light
/// poll instead of quiet()/step barriers (run test-r5u0iexi): `time query
/// gametime` stayed 111 across a 306 ms quiet (world frozen) while ~20-25
/// PLAYER ticks free-ran (two 5/6 FoodData regen chunks, FoodData.java
/// :50-58 — one per 10 player ticks; wall 1225 ms ≈ 24.5 ticks), decaying
/// the cooldown to ≤ 10 and landing hit 2 FULL (−7.0, sweep 1310) with
/// receipt stamps spanning only 2 ticks — stamps count WORLD ticks, never
/// player ticks.
/// EXPECT: ONE window covers both hits: exactly one HurtAnimation, one
/// DamageEvent, one motion packet (0.4000000059604645, 0.3608000051975250,
/// 0) within one LpVec3 half-step — the y component is knockback's
/// onGround branch over the grounded player's resting vy = −0.08 × 0.98F
/// travelInAir fixed point (LivingEntity.java:1758-1761, :2603-2633), not
/// a naive 0.4 — exactly one hurt sound at A (hit 1's; hit 2 adds none),
/// a SetEquipment for A's main-hand slot 0 = diamond sword (item 1050) in
/// V's stream (tracker broadcast of the held-item change,
/// LivingEntity.java:3093-3100/:3180-3194/:3193 — self excluded,
/// ChunkMap.java:1605-1606; stock DIAG t=111), `entity.player.attack.weak`
/// at A (WEAK requires wasHurt ∧ scale ≤ 0.9, Player.java:931, :1029; sweep
/// needs fullStrength, :1009-1011, so s ≤ 0.9 also excludes it), health
/// syncs containing 19.0 (hit 1) and a hit-2 sync inside (17.0, 19.0).
/// WHY: the quadruple counts prove hit 1 full AND hit 2 silent in one
/// window (a full-branch hit 2 doubles HurtAnimation, DamageEvent, motion
/// and hurt sound; a rejection keeps them but then WEAK — which requires
/// wasHurt, Player.java:973 — and the hit-2 sync are missing). The
/// (17.0, 19.0) band carries rejection/gross-delta: partial sync
/// base − (damage_2 − lastHurt) = base − damage_2 + 1.0 (lastHurt = 1.0),
/// damage_2 ∈ [1.40896, 1.839] (ticker ≤ 3); strict-phase base 19.0 →
/// sync ∈ [18.161, 18.591]; the regen bases 19.83/20.0 need ticker ≥ 3/≥ 4
/// for sync < 19.0 — unreachable in this window (regen needs 10 hurt player
/// ticks per chunk). Hit 1's 19.0 sits outside the open band and the regen
/// churn (19.83/20.0) only ever appears with a pre-hit base.
/// The hit-1 y component pins knockback's existing-velocity/2 term and the
/// onGround min(0.4, ·) branch: an engine that zeroed resting velocity or
/// skipped the /2 would report 0.4 and fail.
/// DETECTS: animating/damage-eventing/knockback/sounding on a partial hit,
/// applying the full sword damage (doubled counts), rejecting the hit (no
/// second sync + no WEAK + Equipment witness missing), wrong partial delta,
/// a cooldown/ticker that leaked a player tick between the hits (full
/// branch + no WEAK).
/// LIMITS: no armour/absorption (inventories explicitly cleared), default
/// food 20/saturation 5 — stock saturation regen (FoodData.java:50-58)
/// cannot land inside this window (needs 10 player ticks; the hits share
/// one batch), so health is asserted from window syncs, not the last one;
/// diamond sword base 7.0 proven by the crit row's 10.5 = 7 × 1.5.
#[tokio::test(start_paused = true)]
async fn hurt_animation_partial_damage_no_feedback() {
    let b = Backend::smolmc(Spec::survival()).await;
    scenario_hurt_animation_partial_damage(&b).await;
}

#[tokio::test]
#[ignore = "needs the stock 26.3 reference server"]
async fn stock_witness_hurt_animation_partial_damage_stock() {
    let b = Backend::stock("smolmc-flat").await;
    scenario_hurt_animation_partial_damage(&b).await;
}
