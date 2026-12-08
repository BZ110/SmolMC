//! World border: every `/worldborder` subcommand's feedback, bounds and
//! same-value failures (with Java formatting and float-conversion quirks),
//! lerp interaction with `add`/`set`, border packets, movement when already
//! outside, damage boundary and 10-tick cadence, entity interaction,
//! respawn clamping and ender pearls. Status: **Awaiting validation**.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/`)
//! - `server/commands/WorldBorderCommand.java`: `set <distance> [time]`,
//!   `add <distance> [time]` (`time = getLerpTime() + time`, `distance =
//!   getSize() + distance`), `center <Vec2>`, `damage amount|buffer <float>`,
//!   `warning distance <int>|time <TimeArgument>`, `get`. `setSize` checks
//!   same size -> `set.failed.nochange`, `< 1.0` -> `set.failed.small`,
//!   `> 5.9999968E7` -> `set.failed.big[5.9999968E7]`; feedback formats
//!   `String.format(Locale.ROOT, "%.1f" / "%.2f" / "%.0f")` (Java HALF_UP).
//!   `setCenter` compares/stores the **float** `Vec2` (so `29999985.0`
//!   becomes `29999984.0F`), limit `|c| <= 2.9999984E7` else
//!   `set.failed.far[2.9999984E7]`. Damage amount/buffer compare
//!   `(double) floatArg` with the stored double: the default `0.2` differs
//!   from `(double) 0.2F`.
//! - `world/level/border/WorldBorder.java`: `Settings.DEFAULT` (damage 0.2,
//!   safe zone 5, warning 5 blocks / 300 ticks), `MovingBorderExtent`
//!   (`calculateSize` = `Mth.lerp((duration - progress) / duration, from,
//!   to)`; becomes static silently at the end), `isWithinBounds(BlockPos)`.
//! - `server/players/PlayerList.java` `addWorldborderListener`: packets for
//!   size, lerp, center, warning time, warning blocks; **none** for damage
//!   amount or safe zone.
//! - `world/entity/LivingEntity.java` `baseTick`: for players outside the
//!   box, `dist = distanceToBorder + safeZone`, damage only when `dist <
//!   0` and `damagePerBlock > 0`: `max(1, floor(-dist * damagePerBlock))`;
//!   `hurtServer` cooldown: hit sets `damageCooldownTime = 20`, which
//!   `ServerPlayer.tick` lowers once per tick; equal damage is refused while
//!   it is > 10, so constant border damage lands every 10 ticks.
//! - `world/entity/Entity.java` `collectAllColliders` (border shape only
//!   when `isInsideCloseToBorder`), `world/level/Level.java`
//!   `getWorldBorderAdjustedRespawnData`, `server/MinecraftServer.java`
//!   `updateEffectiveRespawnData` (every tick), `world/level/
//!   CollisionGetter.java` `clipIncludingBorder`,
//!   `world/entity/projectile/throwableitemprojectile/ThrownEnderpearl.java`
//!   `onHit` (owner moved to `oldPosition()`),
//!   `server/network/ServerGamePacketListenerImpl.java` `handleInteract`
//!   (`isWithinBounds(target.blockPosition())`).

use super::edge_env_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::play_cb as cb;

#[derive(Clone, Debug, PartialEq)]
enum Bp {
    Size(f64),
    Lerp(f64, f64, i64),
    Center(f64, f64),
    WarnDelay(i32),
    WarnDist(i32),
}

/// Border packets in arrival order (codecs: `ClientboundSetBorder*Packet`
/// `write`: doubles, varlong lerp time, varint warning values).
fn border_packets(ev: &[Event]) -> Vec<Bp> {
    ev.iter()
        .filter_map(|e| {
            let Cb::Other { id, .. } = e.pkt else {
                return None;
            };
            let mut r = Rd::new(&e.raw);
            let p = if id == cb::SET_BORDER_SIZE {
                Bp::Size(r.f64().ok()?)
            } else if id == cb::SET_BORDER_LERP_SIZE {
                Bp::Lerp(r.f64().ok()?, r.f64().ok()?, r.varlong().ok()?)
            } else if id == cb::SET_BORDER_CENTER {
                Bp::Center(r.f64().ok()?, r.f64().ok()?)
            } else if id == cb::SET_BORDER_WARNING_DELAY {
                Bp::WarnDelay(r.varint().ok()?)
            } else if id == cb::SET_BORDER_WARNING_DISTANCE {
                Bp::WarnDist(r.varint().ok()?)
            } else {
                return None;
            };
            r.finish().ok()?;
            Some(p)
        })
        .collect()
}

/// Runs a `/worldborder` command and checks its feedback and packets.
async fn wb(b: &Backend, c: &Client, cmd: &str, want: Tr, packets: Vec<Bp>) {
    let ev = expect_fb(b, c, &format!("worldborder {cmd}"), want).await;
    assert_eq!(
        border_packets(&ev),
        packets,
        "`/worldborder {cmd}` border packets"
    );
}

fn get(size: &str) -> Tr {
    tr("commands.worldborder.get", &[s(size)])
}

/// Moves `c` with client movement packets in steps of at most 2 blocks.
async fn walk(b: &Backend, c: &Client, to: [f64; 3]) {
    let mut p = c.position();
    for _ in 0..64 {
        if (p[0] - to[0]).abs() < 1e-9 && (p[2] - to[2]).abs() < 1e-9 {
            break;
        }
        p[0] += (to[0] - p[0]).clamp(-2.0, 2.0);
        p[2] += (to[2] - p[2]).clamp(-2.0, 2.0);
        p[1] = to[1];
        c.st().position = Some(p);
        c.send_all(vec![out::move_pos(p, true), out::client_tick_end()]);
        b.quiet().await;
        if !b.is_stock() {
            b.tick(1).await;
        }
    }
}

/// VANILLA: `WorldBorderCommand.setSize` / `getSize` formats with
///   `Locale.ROOT` `%.1f`, `%.2f` (seconds = ticks / 20) and `%.0f`; Java's
///   `Formatter` rounds HALF_UP, so 10.25 -> "10.3" and 20.5 -> "21".
///   `ticks > 0` -> `lerpSizeBetween(current, distance, ticks)` with
///   `set.grow` / `set.shrink`; `ticks == 0` (`0` or `0s`) -> immediate.
///   The lerp packet carries `(getSize(), getLerpTarget(), getLerpTime())`.
/// EXPECT (frozen, no ticks between commands): `set 10.25` ->
///   `immediate["10.3"]`, Size(10.25); `get` -> "10"; `set 20.5` ->
///   `immediate["20.5"]`; `get` -> "21"; `set 30 20` ->
///   `grow["30.0","1.00"]`, Lerp(20.5, 30, 20); `set 5 30` (still at 20.5)
///   -> `shrink["5.0","1.50"]`, Lerp(20.5, 5, 30); `set 5 0` ->
///   `immediate["5.0"]`, Size(5); `set 7 0.5s` -> `grow["7.0","0.50"]`,
///   Lerp(5, 7, 10).
/// DETECTS: half-even rounding, seconds vs ticks confusion, a zero time
///   treated as a lerp, grow/shrink swapped, wrong lerp packet fields.
async fn set_feedback_formats_and_lerp_packets(b: &Backend) {
    let op = op_join(b, "BorderFormat").await;
    let imm = |v: &str| tr("commands.worldborder.set.immediate", &[s(v)]);
    wb(b, &op, "set 10.25", imm("10.3"), vec![Bp::Size(10.25)]).await;
    wb(b, &op, "get", get("10"), vec![]).await;
    wb(b, &op, "set 20.5", imm("20.5"), vec![Bp::Size(20.5)]).await;
    wb(b, &op, "get", get("21"), vec![]).await;
    wb(
        b,
        &op,
        "set 30 20",
        tr("commands.worldborder.set.grow", &[s("30.0"), s("1.00")]),
        vec![Bp::Lerp(20.5, 30.0, 20)],
    )
    .await;
    wb(
        b,
        &op,
        "set 5 30",
        tr("commands.worldborder.set.shrink", &[s("5.0"), s("1.50")]),
        vec![Bp::Lerp(20.5, 5.0, 30)],
    )
    .await;
    wb(b, &op, "set 5 0", imm("5.0"), vec![Bp::Size(5.0)]).await;
    wb(
        b,
        &op,
        "set 7 0.5s",
        tr("commands.worldborder.set.grow", &[s("7.0"), s("0.50")]),
        vec![Bp::Lerp(5.0, 7.0, 10)],
    )
    .await;
    op.assert_healthy();
}

/// VANILLA: `setSize` failure order: same size, `< 1.0`, `> MAX_SIZE`; the
///   distance argument is `doubleArg(-5.9999968E7, 5.9999968E7)`, so
///   `set 60000000` fails in parsing (`argument.double.big[max, found]`)
///   and `set.failed.big` is reachable only through `add`. Failures send no
///   border packet.
/// EXPECT: at the default size `set 59999968` -> `set.failed.nochange`,
///   `add 0` -> nochange, `add 1` -> `set.failed.big[5.9999968E7]`, `set
///   60000000` -> `argument.double.big[5.9999968E7, 6.0E7]`, `set 0.5` and
///   `set -3` -> `set.failed.small`; `set 1` succeeds (`immediate["1.0"]`),
///   repeating it -> nochange, `set 0.99` -> small.
/// DETECTS: an off-by-one minimum, an exclusive 1.0, accepting negative
///   sizes, missing same-value failure, packets on failure.
async fn set_and_add_bounds(b: &Backend) {
    let op = op_join(b, "BorderBounds").await;
    let nochange = tr("commands.worldborder.set.failed.nochange", &[]);
    let small = tr("commands.worldborder.set.failed.small", &[]);
    wb(b, &op, "set 59999968", nochange.clone(), vec![]).await;
    wb(b, &op, "add 0", nochange.clone(), vec![]).await;
    wb(
        b,
        &op,
        "add 1",
        tr("commands.worldborder.set.failed.big", &[n(5.9999968E7)]),
        vec![],
    )
    .await;
    wb(
        b,
        &op,
        "set 60000000",
        tr("argument.double.big", &[n(5.9999968E7), n(6.0E7)]),
        vec![],
    )
    .await;
    wb(b, &op, "set 0.5", small.clone(), vec![]).await;
    wb(b, &op, "set -3", small.clone(), vec![]).await;
    wb(
        b,
        &op,
        "set 1",
        tr("commands.worldborder.set.immediate", &[s("1.0")]),
        vec![Bp::Size(1.0)],
    )
    .await;
    wb(b, &op, "set 1", nochange, vec![]).await;
    wb(b, &op, "set 0.99", small, vec![]).await;
    op.assert_healthy();
}

/// VANILLA: `add <d> [t]` uses the *current* (interpolated) size and adds
///   the *remaining* lerp time: `getSize() + d`, `getLerpTime() + t`.
///   `MovingBorderExtent.update` (one per level tick) lowers `lerpProgress`;
///   after 10 of 20 ticks from 30 to 25 the size is `lerp(0.5, 30, 25)` =
///   27.5 and 10 ticks remain.
/// EXPECT: from `set 20`: `add 10` -> `immediate["30.0"]`, Size(30); `add -5
///   20` -> `shrink["25.0","1.00"]`, Lerp(30, 25, 20); 10 ticks; `get` ->
///   "28" (27.5 HALF_UP); `add 5 10` -> `grow["32.5","1.00"]`, Lerp(27.5,
///   32.5, 20).
/// DETECTS: `add` based on the lerp target, the new time not including the
///   remaining time, a lerp that does not advance per tick.
async fn add_during_lerp_uses_current_size_and_remaining_time(b: &Backend) {
    let op = op_join(b, "BorderAdd").await;
    wb(
        b,
        &op,
        "set 20",
        tr("commands.worldborder.set.immediate", &[s("20.0")]),
        vec![Bp::Size(20.0)],
    )
    .await;
    wb(
        b,
        &op,
        "add 10",
        tr("commands.worldborder.set.immediate", &[s("30.0")]),
        vec![Bp::Size(30.0)],
    )
    .await;
    wb(
        b,
        &op,
        "add -5 20",
        tr("commands.worldborder.set.shrink", &[s("25.0"), s("1.00")]),
        vec![Bp::Lerp(30.0, 25.0, 20)],
    )
    .await;
    b.tick(10).await;
    wb(b, &op, "get", get("28"), vec![]).await;
    wb(
        b,
        &op,
        "add 5 10",
        tr("commands.worldborder.set.grow", &[s("32.5"), s("1.00")]),
        vec![Bp::Lerp(27.5, 32.5, 20)],
    )
    .await;
    op.assert_healthy();
}

/// VANILLA: `MovingBorderExtent.update` returns a new `StaticBorderExtent`
///   when `lerpProgress <= 0` without notifying listeners (no packet). A
///   mid-lerp `set` compares against the interpolated size: after 5 of 10
///   ticks from 20 to 30 the size is exactly 25.0, so `set 25` is
///   `nochange`, while `set 26` replaces the lerp with a static 26.
/// EXPECT: `set 40`, `set 20 20`, 5 ticks, `get` "35", 15 more ticks with no
///   border packet, `get` "20", `set 20` nochange; `set 30 10`, 5 ticks,
///   `set 25` nochange, `set 26` -> Size(26), 10 ticks, `get` "26".
/// DETECTS: a completion packet, a lerp that never ends, mid-lerp `set`
///   compared to the target, a cancelled lerp that keeps moving.
async fn lerp_completion_and_midway_set(b: &Backend) {
    let op = op_join(b, "BorderLerp").await;
    let imm = |v: &str| tr("commands.worldborder.set.immediate", &[s(v)]);
    let nochange = tr("commands.worldborder.set.failed.nochange", &[]);
    wb(b, &op, "set 40", imm("40.0"), vec![Bp::Size(40.0)]).await;
    wb(
        b,
        &op,
        "set 20 20",
        tr("commands.worldborder.set.shrink", &[s("20.0"), s("1.00")]),
        vec![Bp::Lerp(40.0, 20.0, 20)],
    )
    .await;
    b.tick(5).await;
    wb(b, &op, "get", get("35"), vec![]).await;
    let m = op.mark();
    b.tick(15).await;
    assert_eq!(
        border_packets(&op.events_since(m)),
        vec![],
        "no packet when a lerp completes"
    );
    wb(b, &op, "get", get("20"), vec![]).await;
    wb(b, &op, "set 20", nochange.clone(), vec![]).await;
    wb(
        b,
        &op,
        "set 30 10",
        tr("commands.worldborder.set.grow", &[s("30.0"), s("0.50")]),
        vec![Bp::Lerp(20.0, 30.0, 10)],
    )
    .await;
    b.tick(5).await;
    wb(b, &op, "set 25", nochange, vec![]).await;
    wb(b, &op, "set 26", imm("26.0"), vec![Bp::Size(26.0)]).await;
    b.tick(10).await;
    wb(b, &op, "get", get("26"), vec![]).await;
    op.assert_healthy();
}

/// VANILLA: `Vec2Argument` (`centerCorrect`: integer input + 0.5) then
///   `getVec2` casts to **float**; `setCenter` compares the float pair with
///   the stored doubles (`center.failed`), then checks `|x|, |z| <=
///   2.9999984E7` (`set.failed.far[2.9999984E7]`), and replies
///   `center.success` with `%.2f` of the floats.
/// EXPECT: `center 10 -12` -> `success["10.50","-11.50"]`, Center(10.5,
///   -11.5); `center 10.5 -11.5` -> `center.failed`; `center 29999984 0` ->
///   float(29999984.5) = 29999984 -> `success["29999984.00","0.50"]`;
///   `center 29999985.0 0.5` -> float 29999984 (tie to even) -> same centre
///   -> `center.failed`; `center 29999986.0 0` -> `set.failed.far`; `center
///   0 -29999986.0` -> far. Only the two successes send packets.
/// DETECTS: double instead of float centres, a missing same-centre failure,
///   an exclusive limit, a far check that ignores Z.
async fn center_float_conversion_and_limits(b: &Backend) {
    let op = op_join(b, "BorderCenter").await;
    let ok = |x: &str, z: &str| tr("commands.worldborder.center.success", &[s(x), s(z)]);
    let same = tr("commands.worldborder.center.failed", &[]);
    let far = tr("commands.worldborder.set.failed.far", &[n(2.9999984E7)]);
    wb(
        b,
        &op,
        "center 10 -12",
        ok("10.50", "-11.50"),
        vec![Bp::Center(10.5, -11.5)],
    )
    .await;
    wb(b, &op, "center 10.5 -11.5", same.clone(), vec![]).await;
    wb(
        b,
        &op,
        "center 29999984 0",
        ok("29999984.00", "0.50"),
        vec![Bp::Center(29_999_984.0, 0.5)],
    )
    .await;
    wb(b, &op, "center 29999985.0 0.5", same, vec![]).await;
    wb(b, &op, "center 29999986.0 0", far.clone(), vec![]).await;
    wb(b, &op, "center 0 -29999986.0", far, vec![]).await;
    op.assert_healthy();
}

/// VANILLA: `setDamageAmount` / `setDamageBuffer` compare `(double) float`
///   with the stored double and send no packet (`PlayerList` listener
///   methods are empty); the default amount `0.2` (double) is not equal to
///   `(double) 0.2F`, so the first `damage amount 0.2` succeeds and only a
///   second one fails. `%.2f` HALF_UP: 0.125 -> "0.13". `floatArg(0)` ->
///   `argument.float.low[0.0, found]`. Warnings: `warning distance
///   <int>=0..>` (`argument.integer.low[0, found]`), `warning time
///   <TimeArgument>` in ticks, feedback `%.2f` seconds; default 5 blocks /
///   300 ticks (= `15s`).
/// EXPECT: amount 0.2 -> `success["0.20"]`; 0.2 again -> `amount.failed`;
///   0.125 -> "0.13"; -1 -> float low; buffer 5 -> `buffer.failed`; buffer
///   2.5 -> "2.50"; none sends a border packet. Warning distance 5 ->
///   failed; 0 -> `success[0]` + WarnDist(0); -1 -> integer low; time 300
///   and time 15s -> failed; time 16s -> `success["16.00"]` +
///   WarnDelay(320); time 0.5s -> "0.50" + WarnDelay(10).
/// DETECTS: double parsing of the float arguments, packets for damage
///   settings, warning time in seconds instead of ticks, unit handling.
async fn damage_and_warning_settings(b: &Backend) {
    let op = op_join(b, "BorderSettings").await;
    let amount = |v: &str| tr("commands.worldborder.damage.amount.success", &[s(v)]);
    wb(b, &op, "damage amount 0.2", amount("0.20"), vec![]).await;
    wb(
        b,
        &op,
        "damage amount 0.2",
        tr("commands.worldborder.damage.amount.failed", &[]),
        vec![],
    )
    .await;
    wb(b, &op, "damage amount 0.125", amount("0.13"), vec![]).await;
    wb(
        b,
        &op,
        "damage amount -1",
        tr("argument.float.low", &[n(0.0), n(-1.0)]),
        vec![],
    )
    .await;
    wb(
        b,
        &op,
        "damage buffer 5",
        tr("commands.worldborder.damage.buffer.failed", &[]),
        vec![],
    )
    .await;
    wb(
        b,
        &op,
        "damage buffer 2.5",
        tr("commands.worldborder.damage.buffer.success", &[s("2.50")]),
        vec![],
    )
    .await;
    wb(
        b,
        &op,
        "warning distance 5",
        tr("commands.worldborder.warning.distance.failed", &[]),
        vec![],
    )
    .await;
    wb(
        b,
        &op,
        "warning distance 0",
        tr("commands.worldborder.warning.distance.success", &[n(0.0)]),
        vec![Bp::WarnDist(0)],
    )
    .await;
    wb(
        b,
        &op,
        "warning distance -1",
        tr("argument.integer.low", &[n(0.0), n(-1.0)]),
        vec![],
    )
    .await;
    let tfail = tr("commands.worldborder.warning.time.failed", &[]);
    wb(b, &op, "warning time 300", tfail.clone(), vec![]).await;
    wb(b, &op, "warning time 15s", tfail, vec![]).await;
    wb(
        b,
        &op,
        "warning time 16s",
        tr("commands.worldborder.warning.time.success", &[s("16.00")]),
        vec![Bp::WarnDelay(320)],
    )
    .await;
    wb(
        b,
        &op,
        "warning time 0.5s",
        tr("commands.worldborder.warning.time.success", &[s("0.50")]),
        vec![Bp::WarnDelay(10)],
    )
    .await;
    op.assert_healthy();
}

/// VANILLA: `Entity.collectAllColliders` / `CollisionGetter.borderCollision`
///   add the border shape only when `isInsideCloseToBorder` (inside, within
///   `2 * max(bbWidth, 1)`); a player already outside therefore moves freely;
///   one inside is stopped at the wall on every side (`isWithinBounds` uses
///   `z >= minZ`).
/// EXPECT: standing at x 10.5 when `set 10` shrinks the border (max x 5),
///   moving to 12.5 and back to 9.5 gets no position correction; a player
///   at z -4.5 moving to -5.5 (min z -5) is teleported back to -4.5.
/// DETECTS: border collision for players outside, or a missing wall on the
///   negative Z side.
async fn outside_moves_freely_inside_blocked_on_negative_z(b: &Backend) {
    let op = op_join(b, "BorderWalker").await;
    walk(b, &op, [10.5, 64.0, 0.5]).await;
    wb(
        b,
        &op,
        "set 10",
        tr("commands.worldborder.set.immediate", &[s("10.0")]),
        vec![Bp::Size(10.0)],
    )
    .await;
    let m = op.mark();
    walk(b, &op, [12.5, 64.0, 0.5]).await;
    walk(b, &op, [9.5, 64.0, 0.5]).await;
    let ev = op.events_since(m);
    assert!(
        teleports(&ev).is_empty(),
        "outside the border movement is free:\n{}",
        fmt_events(&ev)
    );
    let inside = b.join("BorderInside").await;
    walk(b, &inside, [0.5, 64.0, -4.5]).await;
    let m = inside.mark();
    inside.st().position = Some([0.5, 64.0, -5.5]);
    inside.send_all(vec![
        out::move_pos([0.5, 64.0, -5.5], true),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick(2).await;
    let ev = inside.events_since(m);
    let back = teleports(&ev);
    assert!(
        back.last().is_some_and(|p| (p[2] + 4.5).abs() < 1e-3),
        "crossing min Z must be corrected back to z=-4.5, got {back:?}\n{}",
        fmt_events(&ev)
    );
    op.assert_healthy();
    inside.assert_healthy();
}

/// VANILLA: `LivingEntity.baseTick` border damage `max(1, floor(-dist *
///   damagePerBlock))` with `dist = distanceToBorder + safeZone`, only when
///   `dist < 0` and `damagePerBlock > 0`; `hurtServer` refuses equal damage
///   while `damageCooldownTime > 10` (set to 20 per hit, lowered once per
///   player tick by `ServerPlayer.tick`) -> one hit every 10 ticks.
///   `natural_health_regeneration false` keeps health monotonic.
/// EXPECT: player at x 10.5, `set 10` (max x 5, so distance -5.5) sent
///   between ticks, then exactly 40 ticks: `hits` DamageEvents and a health
///   loss of `hits * per_hit`: buffer 0 / amount 0.5 -> 4 x 2; buffer 5.4F
///   / amount 0.5 -> 4 x 1 (`max(1, 0)`); buffer 5.5 -> 0 (dist exactly 0);
///   amount 0 -> 0.
/// DETECTS: damage every tick or every 20 ticks, a missing `max(1, ...)`,
///   `<=` instead of `<`, damage with a zero amount.
async fn border_damage_boundary_and_cadence(
    b: &Backend,
    buffer: &str,
    amount: &str,
    hits: usize,
    per_hit: f32,
) {
    let op = op_join(b, "BorderHurt").await;
    let ev = run(b, &op, "gamerule natural_health_regeneration false").await;
    assert_eq!(
        feedback(&ev).first().map(|t| t.key.as_str()),
        Some("commands.gamerule.set")
    );
    walk(b, &op, [10.5, 64.0, 0.5]).await;
    // Fixture commands: their exact feedback is covered elsewhere.
    for cmd in [
        format!("worldborder damage buffer {buffer}"),
        format!("worldborder damage amount {amount}"),
    ] {
        let ev = run(b, &op, &cmd).await;
        let key = feedback(&ev)
            .first()
            .map(|t| t.key.clone())
            .unwrap_or_default();
        assert!(
            key.starts_with("commands.worldborder.damage."),
            "fixture `/{cmd}` failed: {key}"
        );
    }
    let h0 = op.st().health.map(|h| h.0).expect("health");
    let me = op.entity();
    let m = op.mark();
    begin_exact(b).await;
    send_exact(b, &op, vec![out::chat_command("worldborder set 10")]).await;
    ticks_exact(b, 40).await;
    settle_exact(b).await;
    // Read before leaving exact mode: player ticks continue in real time.
    let ev = op.events_since(m);
    let h1 = op.st().health.map(|h| h.0).expect("health");
    end_exact(b).await;
    assert!(
        feedback(&ev).contains(&tr("commands.worldborder.set.immediate", &[s("10.0")])),
        "precondition: border shrunk:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        (damage_events(&ev, me), h0 - h1),
        (hits, hits as f32 * per_hit),
        "buffer {buffer}, amount {amount}: (hits in 40 ticks, health lost)"
    );
    op.assert_healthy();
}

/// VANILLA: `Level.getWorldBorderAdjustedRespawnData`: a world spawn outside
///   the border is replaced by `getHeightmapPos(MOTION_BLOCKING,
///   containing(centerX, 0, centerZ))`, recomputed every tick by
///   `MinecraftServer.updateEffectiveRespawnData`; joiners receive it in
///   `SetDefaultSpawnPosition` (`ServerLevel.getRespawnData`). The *placement*
///   of a new player does not use it: `PrepareSpawnTask` passes the raw
///   `overworldData().getRespawnData().pos()` to `PlayerSpawnFinder.findSpawn`,
///   where `distToBorder = floor(distanceToBorder)` is negative, so the
///   radius becomes 1 (`distToBorder <= 1`) around the original spawn.
/// EXPECT: after `center 100 100` (100.5, 100.5) and `set 10`, a new player
///   receives spawn position (100, 64, 100) (flat surface top y 63) but is
///   placed within one block of the original spawn cell (|x - 0.5| <= 1,
///   |z - 0.5| <= 1), i.e. outside the border.
/// DETECTS: a spawn packet that ignores the border, or joiners moved to the
///   border centre (vanilla only adjusts the advertised spawn).
/// LIMITS: which of the 9 radius-1 cells is used depends on a thread-local
///   random offset; every cell satisfies the assertion.
async fn spawn_packet_follows_border_placement_does_not(b: &Backend) {
    let op = op_join(b, "SpawnMover").await;
    wb(
        b,
        &op,
        "center 100 100",
        tr(
            "commands.worldborder.center.success",
            &[s("100.50"), s("100.50")],
        ),
        vec![Bp::Center(100.5, 100.5)],
    )
    .await;
    wb(
        b,
        &op,
        "set 10",
        tr("commands.worldborder.set.immediate", &[s("10.0")]),
        vec![Bp::Size(10.0)],
    )
    .await;
    b.tick(1).await;
    let j = b.join("SpawnJoiner").await;
    let raw = j
        .events_since(0)
        .iter()
        .find(|e| e.id == cb::SET_DEFAULT_SPAWN_POSITION)
        .map(|e| e.raw.clone())
        .expect("SetDefaultSpawnPosition at join");
    let mut r = Rd::new(&raw);
    let (_dim, pos) = (
        r.identifier().expect("dimension"),
        r.block_pos().expect("pos"),
    );
    assert_eq!(pos, [100, 64, 100], "border-adjusted spawn position");
    let p = j.position();
    assert!(
        (p[0] - 0.5).abs() <= 1.0 && (p[2] - 0.5).abs() <= 1.0,
        "vanilla places the joiner within radius 1 of the original spawn (0, 0), got {p:?}"
    );
    op.assert_healthy();
    j.assert_healthy();
}

/// VANILLA: `ProjectileUtil.getHitResultOnMoveVector` ->
///   `clipIncludingBorder`: a pearl moving from inside to outside hits the
///   border plane; `ThrownEnderpearl.onHit` moves the owner to the pearl's
///   `oldPosition()` (inside the border).
/// EXPECT: border size 10 (max x 5), player at x 0.5 throwing east (yaw
///   -90): within 20 ticks the player is teleported to 0.5 < x < 5.0.
/// DETECTS: pearls crossing the border, or the pearl ignoring the border.
async fn ender_pearl_stops_at_border(b: &Backend) {
    let op = op_join(b, "PearlThrower").await;
    wb(
        b,
        &op,
        "set 10",
        tr("commands.worldborder.set.immediate", &[s("10.0")]),
        vec![Bp::Size(10.0)],
    )
    .await;
    b.set_hotbar0(&op, "PearlThrower", Some(("ender_pearl", 4)))
        .await;
    b.move_player(&op, "PearlThrower", [0.5, 64.0, 0.5], Some((-90.0, 0.0)))
        .await;
    let m = op.mark();
    op.send(out::use_item(0, 1, -90.0, 0.0));
    b.quiet().await;
    b.tick(20).await;
    let ev = op.events_since(m);
    let tps = teleports(&ev);
    assert!(
        tps.iter().any(|p| p[0] > 0.5 && p[0] < 5.0),
        "pearl must teleport the thrower to the inside of the border (0.5 < x < 5), got {tps:?}\n{}",
        fmt_events(&ev)
    );
    assert!(
        op.position()[0] < 5.0,
        "thrower ended outside at {:?}",
        op.position()
    );
    op.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleInteract` ignores targets
///   whose `blockPosition()` is outside the border (`isWithinBounds(x <
///   maxX)`): a pig at x 5.1 (block x 5, max x 5.0) cannot be hit, one at
///   4.9 (block x 4) can.
/// EXPECT: with `set 10`, attacking the pig at x 4.9 from x 3.5 produces a
///   DamageEvent for it; the pig at 5.1 gets none.
/// DETECTS: attacks through the border, or an inclusive max bound.
async fn attack_target_outside_border_ignored(b: &Backend, pig_x: f64, hit: bool) {
    let op = op_join(b, "BorderHitter").await;
    walk(b, &op, [3.5, 64.0, 0.5]).await;
    let pig = b.summon_mob(&op, "pig", [pig_x, 64.0, 0.5]).await;
    wb(
        b,
        &op,
        "set 10",
        tr("commands.worldborder.set.immediate", &[s("10.0")]),
        vec![Bp::Size(10.0)],
    )
    .await;
    let m = op.mark();
    op.send_all(vec![out::attack(pig), out::punch()]);
    b.quiet().await;
    b.tick(2).await;
    let ev = op.events_since(m);
    assert_eq!(
        damage_events(&ev, pig) > 0,
        hit,
        "pig at x={pig_x}: vanilla hit={hit}\n{}",
        fmt_events(&ev)
    );
    op.assert_healthy();
}

dual! {
    edge_env_border_set_feedback_formats_and_lerp_packets / edge_env_border_set_feedback_formats_and_lerp_packets_stock
        => set_feedback_formats_and_lerp_packets();
    edge_env_border_set_and_add_bounds / edge_env_border_set_and_add_bounds_stock
        => set_and_add_bounds();
    edge_env_border_add_during_lerp / edge_env_border_add_during_lerp_stock
        => add_during_lerp_uses_current_size_and_remaining_time();
    edge_env_border_lerp_completion_and_midway_set / edge_env_border_lerp_completion_and_midway_set_stock
        => lerp_completion_and_midway_set();
    edge_env_border_center_float_conversion_and_limits / edge_env_border_center_float_conversion_and_limits_stock
        => center_float_conversion_and_limits();
    edge_env_border_damage_and_warning_settings / edge_env_border_damage_and_warning_settings_stock
        => damage_and_warning_settings();
    edge_env_border_outside_moves_freely_inside_blocked_on_negative_z / edge_env_border_outside_moves_freely_inside_blocked_on_negative_z_stock
        => outside_moves_freely_inside_blocked_on_negative_z();
    edge_env_border_damage_buffer0_amount05 / edge_env_border_damage_buffer0_amount05_stock
        => border_damage_boundary_and_cadence("0", "0.5", 4, 2.0);
    edge_env_border_damage_just_beyond_buffer_min1 / edge_env_border_damage_just_beyond_buffer_min1_stock
        => border_damage_boundary_and_cadence("5.4", "0.5", 4, 1.0);
    edge_env_border_damage_exactly_at_buffer_none / edge_env_border_damage_exactly_at_buffer_none_stock
        => border_damage_boundary_and_cadence("5.5", "0.5", 0, 1.0);
    edge_env_border_damage_amount_zero_none / edge_env_border_damage_amount_zero_none_stock
        => border_damage_boundary_and_cadence("0", "0", 0, 1.0);
    edge_env_border_spawn_packet_follows_border_placement_does_not / edge_env_border_spawn_packet_follows_border_placement_does_not_stock
        => spawn_packet_follows_border_placement_does_not();
    edge_env_border_ender_pearl_stops_at_border / edge_env_border_ender_pearl_stops_at_border_stock
        => ender_pearl_stops_at_border();
    edge_env_border_attack_inside_block_hits / edge_env_border_attack_inside_block_hits_stock
        => attack_target_outside_border_ignored(4.9, true);
    edge_env_border_attack_outside_block_ignored / edge_env_border_attack_outside_block_ignored_stock
        => attack_target_outside_border_ignored(5.1, false);
}
