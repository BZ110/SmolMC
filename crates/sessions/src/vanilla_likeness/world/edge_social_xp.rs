//! Experience edge cases beyond `experience_boundaries.rs` (per-level
//! limits and single-step carry/borrow): int overflow and saturation,
//! multi-level borrows, the float-precision runaway of a huge point grant,
//! commands that change nothing (no SetExperience), argument limits, and the
//! level-up sound (multiples of 5, 100-tick cooldown, volume). Awaiting
//! independent validation.
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `world/entity/player/Player.java` `giveExperiencePoints` 1487-1510
//!   (float progress, `Mth.clamp(total + i, 0, MAX)` on a wrapping int sum,
//!   borrow and carry loops), `giveExperienceLevels` 1527-1542
//!   (`IntMath.saturatedAdd`; below zero resets level, progress and total;
//!   for `amount > 0` at a multiple of 5 with `lastLevelUpTime < tickCount -
//!   100` plays `entity.player.levelup` from the player's sound source
//!   PLAYERS at volume `min(level, 30) / 30 * 0.75`, pitch 1),
//!   `getXpNeededForNextLevel` 1544-1546.
//! - `server/level/ServerPlayer.java`: `giveExperiencePoints`/
//!   `giveExperienceLevels` ignore 0; `setExperiencePoints` 601-610 and
//!   `setExperienceLevels` 612-617 only mark the packet dirty on a change;
//!   `doTick` 811-814 sends `ClientboundSetExperiencePacket(progress, total,
//!   level)` when `totalExperience != lastSentExp`.
//! - `server/commands/ExperienceCommand.java`: `add` takes any int, `set`
//!   `integer(0)`; query points = `Mth.floor(progress * needed)`.
//! - Java `float`/`int` arithmetic is IEEE-754 single precision and two's
//!   complement wrapping; the port below uses Rust `f32` and wrapping or
//!   saturating `i32` operations to match bit for bit.
use super::edge_social_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Xp {
    level: i32,
    total: i32,
    progress: f32,
}

/// `Player.getXpNeededForNextLevel` (int arithmetic wraps).
fn need(level: i32) -> i32 {
    if level >= 30 {
        112i32.wrapping_add(level.wrapping_sub(30).wrapping_mul(9))
    } else if level >= 15 {
        37 + (level - 15) * 5
    } else {
        7 + level * 2
    }
}

/// `Player.giveExperienceLevels` (state part).
fn give_levels(x: &mut Xp, amount: i32) {
    x.level = x.level.saturating_add(amount);
    if x.level < 0 {
        x.level = 0;
        x.progress = 0.0;
        x.total = 0;
    }
}

/// `ServerPlayer.giveExperiencePoints` → `Player.giveExperiencePoints`.
fn give_points(x: &mut Xp, i: i32) {
    if i == 0 {
        return;
    }
    x.progress += i as f32 / need(x.level) as f32;
    x.total = x.total.wrapping_add(i).clamp(0, i32::MAX);
    let mut guard = 0u64;
    while x.progress < 0.0 {
        let remaining = x.progress * need(x.level) as f32;
        if x.level > 0 {
            give_levels(x, -1);
            x.progress = 1.0 + remaining / need(x.level) as f32;
        } else {
            give_levels(x, -1);
            x.progress = 0.0;
        }
        guard += 1;
        assert!(guard < 2_000_000_000, "port borrow loop bound");
    }
    while x.progress >= 1.0 {
        x.progress = (x.progress - 1.0) * need(x.level) as f32;
        give_levels(x, 1);
        x.progress /= need(x.level) as f32;
        guard += 1;
        assert!(guard < 2_000_000_000, "port carry loop bound");
    }
}

/// `Mth.floor(progress * (float) needed)`.
fn query_points(x: &Xp) -> i32 {
    (x.progress * need(x.level) as f32).floor() as i32
}

fn last_xp(ev: &[Event]) -> Option<Xp> {
    ev.iter().rev().find_map(|e| match e.pkt {
        Cb::Experience {
            progress,
            level,
            total,
        } => Some(Xp {
            level,
            total,
            progress,
        }),
        _ => None,
    })
}

async fn query(b: &Backend, op: &Client, kind: &str) -> i32 {
    let key = format!("commands.experience.query.{kind}");
    let ev = cmd(b, op, &format!("xp query SocialOp {kind}"), &key).await;
    int_arg(&feedback(&ev, &key), 1)
}

/// Runs `/xp <verb> SocialOp <amount> <kind>` for every step, applying the
/// port to `model`, and after each step requires a new SetExperience equal
/// to the model (progress bit for bit) and matching `query` replies.
async fn xp_steps(b: &Backend, steps: &[(&str, i32, &str)]) {
    let op = op_join(b, OP).await;
    let mut model = Xp {
        level: 0,
        total: 0,
        progress: 0.0,
    };
    for &(verb, amount, kind) in steps {
        match (verb, kind) {
            ("add", "points") => give_points(&mut model, amount),
            ("add", "levels") => {
                if amount != 0 {
                    give_levels(&mut model, amount)
                }
            }
            ("set", "levels") => model.level = amount,
            _ => unreachable!("step {verb} {kind}"),
        }
        let m = op.mark();
        cmd(
            b,
            &op,
            &format!("xp {verb} SocialOp {amount} {kind}"),
            &format!("commands.experience.{verb}.{kind}.success.single"),
        )
        .await;
        b.tick(2).await;
        let ev = op.events_since(m);
        let got = last_xp(&ev).unwrap_or_else(|| {
            panic!(
                "no SetExperience after {verb} {amount} {kind}:\n{}",
                fmt_events(&ev)
            )
        });
        assert_eq!(
            (got.level, got.total, got.progress.to_bits()),
            (model.level, model.total, model.progress.to_bits()),
            "after `xp {verb} {amount} {kind}`: got {got:?}, vanilla {model:?}"
        );
        assert_eq!(query(b, &op, "levels").await, model.level, "query levels");
        assert_eq!(
            query(b, &op, "points").await,
            query_points(&model),
            "query points"
        );
    }
    op.assert_healthy();
}

/// VANILLA: `Player.giveExperiencePoints` (module doc). The first grant of
///   2147483647 points makes the progress ≈ 3.07e8, too large for `- 1.0F`
///   to change it, so the carry loop runs until `getXpNeededForNextLevel`
///   exceeds the remaining float progress (a level in the hundreds of
///   millions, computed by the port); total experience becomes
///   2147483647. One more point wraps the int sum to MIN_VALUE, which
///   `Mth.clamp` turns into total 0.
/// EXPECT: SetExperience and `xp query` equal to the port after each step.
/// DETECTS: exact-integer level arithmetic, saturating instead of wrapping
///   the total, i64 totals, a different loop order.
async fn points_overflow(b: &Backend) {
    xp_steps(b, &[("add", i32::MAX, "points"), ("add", 1, "points")]).await;
}

/// VANILLA: `IntMath.saturatedAdd` in `giveExperienceLevels`; a level sum
///   below zero resets level, progress and total.
/// EXPECT: +2147483647 levels → level 2147483647; +1 → still 2147483647 (a
///   SetExperience is still sent: `lastSentExp = -1`); then
///   −2147483648 levels → level 0, total 0, progress 0.
/// DETECTS: wrapping level overflow, clamping only the level.
async fn levels_saturate_and_reset(b: &Backend) {
    xp_steps(
        b,
        &[
            ("add", i32::MAX, "levels"),
            ("add", 1, "levels"),
            ("add", i32::MIN, "levels"),
        ],
    )
    .await;
}

/// VANILLA: the borrow loop of `giveExperiencePoints` across several levels
///   and at level 0, and the total clamp at 0.
/// EXPECT: `set 20 levels`, `add -100 points` borrows down through levels
///   19 and 18 (port); then `set 0 levels`, `add 3 points`, `add -10 points`
///   ends at level 0, progress 0, total 0.
/// DETECTS: single-level borrow, negative totals, negative levels.
async fn negative_points(b: &Backend) {
    xp_steps(
        b,
        &[
            ("set", 20, "levels"),
            ("add", -100, "points"),
            ("set", 0, "levels"),
            ("add", 3, "points"),
            ("add", -10, "points"),
        ],
    )
    .await;
}

/// VANILLA: `ServerPlayer.giveExperiencePoints`/`giveExperienceLevels`
///   (0 ignored), `setExperienceLevels`/`setExperiencePoints` (dirty only on
///   a change), `ExperienceCommand` (`set` takes `integer(0)`; feedback even
///   when nothing changed).
/// EXPECT: `add 0 points` and `add 0 levels` reply success and send no
///   SetExperience within 3 ticks; `set 3 levels` sends one, repeating it
///   sends none; `set 2 points` sends one, repeating it sends none; `set -1
///   levels` fails `argument.integer.low`.
/// DETECTS: SetExperience spam on no-op commands, negative set accepted.
async fn noop_commands(b: &Backend) {
    let op = op_join(b, OP).await;
    for (c, key, sends) in [
        (
            "xp add SocialOp 0 points",
            "commands.experience.add.points.success.single",
            false,
        ),
        (
            "xp add SocialOp 0 levels",
            "commands.experience.add.levels.success.single",
            false,
        ),
        (
            "xp set SocialOp 3 levels",
            "commands.experience.set.levels.success.single",
            true,
        ),
        (
            "xp set SocialOp 3 levels",
            "commands.experience.set.levels.success.single",
            false,
        ),
        (
            "xp set SocialOp 2 points",
            "commands.experience.set.points.success.single",
            true,
        ),
        (
            "xp set SocialOp 2 points",
            "commands.experience.set.points.success.single",
            false,
        ),
        ("xp set SocialOp -1 levels", "argument.integer.low", false),
    ] {
        let m = op.mark();
        cmd(b, &op, c, key).await;
        b.tick(3).await;
        let ev = op.events_since(m);
        let n = ev
            .iter()
            .filter(|e| matches!(e.pkt, Cb::Experience { .. }))
            .count();
        assert_eq!(
            n,
            usize::from(sends),
            "`/{c}` SetExperience count:\n{}",
            fmt_events(&ev)
        );
    }
    op.assert_healthy();
}

/// Level-up sounds (`entity.player.levelup`) in `ev`: (source, volume, pitch).
fn levelups(ev: &[Event]) -> Vec<(i32, f32, f32)> {
    let id = vanilla::sound("entity.player.levelup");
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Sound {
                sound,
                source,
                volume,
                pitch,
                ..
            } if *sound == id => Some((*source, *volume, *pitch)),
            _ => None,
        })
        .collect()
}

/// VANILLA: `Player.giveExperienceLevels` 1535-1540 (module doc);
///   `sounds/SoundSource.java` PLAYERS ordinal 7.
/// EXPECT (after more than 100 player ticks): +5 levels → one levelup sound
///   (source 7, volume 5/30 × 0.75, pitch 1); +5 (level 10) at once → none
///   (cooldown); −5 → none (negative); after 105 more ticks +4 (level 9) →
///   none (not a multiple of 5); +26 (level 35) → volume 0.75 (level capped
///   at 30); +5 at once (40) → none.
/// DETECTS: sounds on every level, no cooldown, uncapped or linear volume,
///   sounds on level loss.
/// LIMITS: the exact 100-tick cooldown edge is not asserted: stock players
///   tick in real time while the server is frozen.
async fn levelup_sound(b: &Backend) {
    let op = op_join(b, OP).await;
    b.tick_bulk(110).await;
    let steps: [(i32, bool, Option<f32>); 6] = [
        (5, false, Some(5.0f32 / 30.0f32 * 0.75f32)),
        (5, false, None),
        (-5, false, None),
        (4, true, None),
        (26, false, Some(1.0f32 * 0.75f32)),
        (5, false, None),
    ];
    for (amount, wait, vol) in steps {
        if wait {
            b.tick_bulk(105).await;
        }
        let m = op.mark();
        cmd(
            b,
            &op,
            &format!("xp add SocialOp {amount} levels"),
            "commands.experience.add.levels.success.single",
        )
        .await;
        b.tick(1).await;
        let got = levelups(&op.events_since(m));
        let want: Vec<(i32, f32, f32)> = vol.map(|v| vec![(7, v, 1.0)]).unwrap_or_default();
        assert_eq!(got, want, "levelup sound after `xp add {amount} levels`");
    }
    op.assert_healthy();
}

social_cases! {
    xp_max_points_float_runaway_then_total_wraps_to_zero: points_overflow();
    xp_levels_saturate_at_max_and_min_resets: levels_saturate_and_reset();
    xp_negative_points_borrow_levels_and_clamp_total: negative_points();
    xp_noop_commands_send_no_set_experience: noop_commands();
    xp_levelup_sound_multiples_of_five_with_cooldown: levelup_sound();
}

#[test]
fn port_self_check() {
    // Port sanity (not a vanilla expectation): one level of points carries.
    let mut x = Xp {
        level: 0,
        total: 0,
        progress: 0.0,
    };
    give_points(&mut x, 7);
    assert_eq!((x.level, x.total, x.progress), (1, 7, 0.0));
}
