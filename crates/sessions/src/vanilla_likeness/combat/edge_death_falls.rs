//! Fall death messages: CombatTracker fall variants, climbable fall
//! locations, assisted and finished falls, and kill-credit expiry.
//! Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/damagesource/CombatTracker.java`:
//!   `recordDamage` stores `CombatEntry(source, damage,
//!   FallLocation.getCurrentFallLocation(mob), (float) mob.fallDistance)`
//!   after `recheckStatus` (entries cleared when not in combat and
//!   `tickCount - lastDamageTime > 100`, or > 300 in combat).
//!   `getDeathMessage`: killing source with FALL_VARIANTS and a non-null
//!   `getMostSignificantFall()` → `getFallMessage`.
//!   `getMostSignificantFall`: for each entry that `is(IS_FALL)` or
//!   `is(ALWAYS_MOST_SIGNIFICANT_FALL)` (fall distance `Float.MAX_VALUE`)
//!   with fall distance > 0 and greater than the best so far, the candidate
//!   is the PREVIOUS entry (or the entry itself at index 0). Returned only
//!   if `bestFall > 5.0F`; else the entry with a fall location and the
//!   largest damage if that damage > 5.0F; else null.
//!   `getFallMessage(knockOff, killer)`: knock-off source is a fall (or
//!   always-most-significant) → `death.fell.accident.<location>` (null →
//!   generic). Otherwise attacker = knock-off causing entity: attacker named
//!   and different from the killer → `death.fell.assist[.item]`
//!   (victim, attacker[, attacker main-hand display name]); else killer
//!   non-null → `death.fell.finish[.item]`; else `death.fell.killer`.
//! - `world/damagesource/FallLocation.java` `blockToFallLocation`: ladder or
//!   trapdoor → ladder; vine → vines; weeping vines (plant) →
//!   weeping_vines; twisting vines (plant) → twisting_vines; scaffolding →
//!   scaffolding; any other climbable → other_climbable.
//!   `getCurrentFallLocation`: `lastClimbablePos` present → that block's
//!   location; else in water → water; else null.
//! - `world/entity/LivingEntity.java` `onClimbable` (sets
//!   `lastClimbablePos` when the feet block is in `#climbable`),
//!   `checkFallDamage` (clears it on ground AFTER the fall damage),
//!   `calculateFallDamage` (`floor(fd + 1e-6 - 3)`), `getKillCredit`,
//!   `baseTick` (`lastHurtByPlayerMemoryTime` 100 → 0, then the reference is
//!   dropped; `lastHurtByMob` dropped when `tickCount - timestamp > 100`).
//! - `server/network/ServerGamePacketListenerImpl.java` `handleMovePlayer`:
//!   for a packet not on ground, `player.onClimbable()` is evaluated (and
//!   `checkMovementStatistics` evaluates it too), so a client position
//!   inside a climbable block records it; upward packets reset the fall
//!   distance.
//! - `data/minecraft/damage_type/fall.json` (`death_message_type`
//!   `fall_variants`), `data/minecraft/tags/damage_type/
//!   always_most_significant_fall.json` (`out_of_world`),
//!   `data/minecraft/tags/block/climbable.json`.

use super::edge_death_common::*;
use super::pvp_support::{begin_exact, end_exact, equip, send_exact, settle_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const BLADE: &str = "diamond_sword[custom_name=\"Blade\"]";

/// Kill message (victim CombatKill) and the attacker's death chat after a
/// scenario.
fn messages(a_ev: &[Event], d_ev: &[Event]) -> (Vec<String>, Vec<String>) {
    (
        kill_messages(d_ev).into_iter().map(|(_, p)| p).collect(),
        death_chat(a_ev),
    )
}

fn assert_message(a: &Client, d: &Client, am: usize, dm: usize, want: &str, what: &str) {
    let (a_ev, d_ev) = (a.events_since(am), d.events_since(dm));
    let (kill, chat) = messages(&a_ev, &d_ev);
    assert_eq!(
        health(d),
        0.0,
        "{what}: the victim must be dead; events:\n{}",
        quiet(&d_ev)
    );
    assert_eq!(
        kill,
        vec![want.to_owned()],
        "{what}: victim CombatKill; events:\n{}",
        quiet(&d_ev)
    );
    assert_eq!(chat, vec![want.to_owned()], "{what}: attacker death chat");
    a.assert_healthy();
    d.assert_healthy();
}

/// Weakened victim falls from `peak` onto its own spot.
async fn plain_fall(b: &Backend, hp: f32, peak: f64, want: &str) {
    let (a, d) = duelists(b, &[], &[]).await;
    weaken(b, &a, &d, DEFENDER, hp).await;
    let (am, dm) = (a.mark(), d.mark());
    fall(b, &d, peak, None, B_POS).await;
    assert_message(&a, &d, am, dm, want, "fall");
}

/// VANILLA: 5-block fall: damage floor(5 + 1e-6 - 3) = 2 kills a 2-HP
///   victim; the only entry has fall distance 5.0, not > 5.0F, and no fall
///   location → `getMostSignificantFall` null → `getLocalizedDeathMessage`
///   (no entity, no kill credit).
/// EXPECT: `death.attack.fall[PvpDefender]` in CombatKill and in chat.
/// DETECTS: `>=` instead of `>` at the 5-block threshold, a fall-variant
///   message for short falls.
async fn five_block_fall(b: &Backend) {
    plain_fall(b, 2.0, B_POS[1] + 5.0, "death.attack.fall[PvpDefender]").await;
}
/// VANILLA: 6-block fall (damage 3) kills a 3-HP victim; bestFall 6.0 > 5,
///   index 0 → the fall entry itself, a fall → `death.fell.accident` with
///   location null → generic.
/// EXPECT: `death.fell.accident.generic[PvpDefender]`.
/// DETECTS: no fall variants ("hit the ground too hard" for every fall).
async fn six_block_fall(b: &Backend) {
    plain_fall(
        b,
        3.0,
        B_POS[1] + 6.0,
        "death.fell.accident.generic[PvpDefender]",
    )
    .await;
}

/// Victim at `hp` is hit by A (punch or the held weapon), then, 12 player
/// ticks later (outside the damage-cooldown window, inside the kill-credit
/// window), falls from `peak`. Exact player-tick driver: on stock the
/// players are not frozen, and a slow fall would let the 100-tick kill
/// credit expire.
async fn hit_then_fall(
    b: &Backend,
    a_items: &[(usize, &str, i32)],
    hp: f32,
    after_hit: f32,
    peak: f64,
    want: &str,
) {
    let (a, d) = duelists(b, &[], &[]).await;
    if !a_items.is_empty() {
        equip(b, &a, ATTACKER, a_items).await;
        b.tick_bulk(CHARGE).await;
    }
    weaken(b, &a, &d, DEFENDER, hp).await;
    let (am, dm) = (a.mark(), d.mark());
    begin_exact(b).await;
    send_exact(b, &a, vec![out::attack(d.entity()), out::client_tick_end()]).await;
    ticks_exact(b, 12).await;
    fall_exact(b, &d, peak, 3).await;
    settle_exact(b).await;
    end_exact(b).await;
    let first = d.events_since(dm).iter().find_map(|e| match e.pkt {
        Cb::Health { health, .. } => Some(health),
        _ => None,
    });
    assert_eq!(first, Some(after_hit), "PRECONDITION knock-off hit landed");
    assert_message(&a, &d, am, dm, want, "hit then fall");
}
/// VANILLA: entries [player_attack (A), fall 6]: the fall at index 1 makes
///   the previous entry (A's punch) the knock-off; not a fall, attacker A
///   named, killer (fall source entity) null → `death.fell.assist`.
/// EXPECT: `death.fell.assist[PvpDefender,PvpAttacker]`.
/// DETECTS: ignoring the knock-off entry, crediting A with a melee message.
async fn punch_then_six_block_fall(b: &Backend) {
    hit_then_fall(
        b,
        &[],
        4.0,
        3.0,
        B_POS[1] + 6.0,
        "death.fell.assist[PvpDefender,PvpAttacker]",
    )
    .await;
}
/// VANILLA: entries [player_attack (A), fall 5]: bestFall 5 is not > 5 and
///   no entry has a fall location → null → sourceless fall message with
///   kill credit A (hit < 100 ticks ago) → `death.attack.fall.player`.
/// EXPECT: `death.attack.fall.player[PvpDefender,PvpAttacker]`.
/// DETECTS: assist messages below the threshold, losing kill credit.
async fn punch_then_five_block_fall(b: &Backend) {
    hit_then_fall(
        b,
        &[],
        3.0,
        2.0,
        B_POS[1] + 5.0,
        "death.attack.fall.player[PvpDefender,PvpAttacker]",
    )
    .await;
}
/// VANILLA: as the assist case, A holds a diamond sword named "Blade"
///   (7 damage): `getMessageForAssistedFall` reads A's main hand at death →
///   `death.fell.assist.item[victim, A, chat.square_brackets[Blade]]`.
/// EXPECT: that text.
/// DETECTS: missing `.item` variant for assisted falls.
async fn named_sword_then_six_block_fall(b: &Backend) {
    hit_then_fall(
        b,
        &[(HOTBAR0, BLADE, 1)],
        10.0,
        3.0,
        B_POS[1] + 6.0,
        "death.fell.assist.item[PvpDefender,PvpAttacker,chat.square_brackets[Blade]]",
    )
    .await;
}

/// Climbable fixtures: blocks at the climb height `y` and `y + 1` in column
/// (4, *, 0), plus support so every block can survive. Returns the block
/// list `(pos, name, props)`.
fn climbable(
    kind: &str,
    y: i32,
) -> Vec<([i32; 3], &'static str, Vec<(&'static str, &'static str)>)> {
    let (lo, hi) = ([4, y, 0], [4, y + 1, 0]);
    match kind {
        // LadderBlock FACING north: shape z 13..16, attached to z + 1.
        "ladder" => vec![
            ([4, y, 1], "stone", vec![]),
            ([4, y + 1, 1], "stone", vec![]),
            (lo, "ladder", vec![("facing", "north")]),
            (hi, "ladder", vec![("facing", "north")]),
        ],
        "vine" => vec![
            ([4, y, -1], "stone", vec![]),
            ([4, y + 1, -1], "stone", vec![]),
            (lo, "vine", vec![("north", "true")]),
            (hi, "vine", vec![("north", "true")]),
        ],
        "weeping_vines" => vec![
            ([4, y + 2, 0], "stone", vec![]),
            (hi, "weeping_vines_plant", vec![]),
            (lo, "weeping_vines", vec![]),
        ],
        "twisting_vines" => vec![
            ([4, y - 1, 0], "stone", vec![]),
            (lo, "twisting_vines_plant", vec![]),
            (hi, "twisting_vines", vec![]),
        ],
        "cave_vines" => vec![
            ([4, y + 2, 0], "stone", vec![]),
            (hi, "cave_vines_plant", vec![]),
            (lo, "cave_vines", vec![]),
        ],
        "scaffolding" => vec![
            ([4, y - 1, 0], "stone", vec![]),
            (
                lo,
                "scaffolding",
                vec![("distance", "0"), ("bottom", "false")],
            ),
            (
                hi,
                "scaffolding",
                vec![("distance", "0"), ("bottom", "false")],
            ),
        ],
        _ => panic!("unknown climbable {kind}"),
    }
}

/// Victim rises beside the column to `peak`, steps into the climbable at
/// the peak (client position inside the block, not on ground), steps back
/// and falls to its spot.
async fn climbable_fall(b: &Backend, kind: &str, hp: f32, drop: f64, want: &str) {
    let (a, d) = duelists(b, &[], &[]).await;
    let peak = B_POS[1] + drop;
    for (pos, name, props) in climbable(kind, peak as i32) {
        b.set_block(pos, name, &props).await;
    }
    b.tick_bulk(2).await;
    weaken(b, &a, &d, DEFENDER, hp).await;
    let (am, dm) = (a.mark(), d.mark());
    fall(b, &d, peak, Some([4.5, peak, 0.5]), B_POS).await;
    assert_message(&a, &d, am, dm, want, kind);
}

/// VANILLA: `FallLocation.blockToFallLocation` for the last climbable
///   touched (the 8-block fall, damage 5, kills a 5-HP victim; bestFall 8
///   > 5, entry at index 0 is the fall itself; `checkFallDamage` records
///   the damage before clearing `lastClimbablePos` on landing).
/// EXPECT: `death.fell.accident.<location>[PvpDefender]` with location
///   ladder / vines / weeping_vines / twisting_vines / other_climbable
///   (cave vines) / scaffolding.
/// DETECTS: no fall locations, wrong mapping (cave vines are
///   other_climbable, both vine plants map to the vine family),
///   clearing the climbable before the damage is recorded.
/// LIMITS: the climbable is touched only at the peak, two blocks to the
///   side of the fall column.
async fn ladder_fall(b: &Backend) {
    climbable_fall(
        b,
        "ladder",
        5.0,
        8.0,
        "death.fell.accident.ladder[PvpDefender]",
    )
    .await;
}
async fn vine_fall(b: &Backend) {
    climbable_fall(
        b,
        "vine",
        5.0,
        8.0,
        "death.fell.accident.vines[PvpDefender]",
    )
    .await;
}
async fn weeping_vines_fall(b: &Backend) {
    climbable_fall(
        b,
        "weeping_vines",
        5.0,
        8.0,
        "death.fell.accident.weeping_vines[PvpDefender]",
    )
    .await;
}
async fn twisting_vines_fall(b: &Backend) {
    climbable_fall(
        b,
        "twisting_vines",
        5.0,
        8.0,
        "death.fell.accident.twisting_vines[PvpDefender]",
    )
    .await;
}
async fn cave_vines_fall(b: &Backend) {
    climbable_fall(
        b,
        "cave_vines",
        5.0,
        8.0,
        "death.fell.accident.other_climbable[PvpDefender]",
    )
    .await;
}
async fn scaffolding_fall(b: &Backend) {
    climbable_fall(
        b,
        "scaffolding",
        5.0,
        8.0,
        "death.fell.accident.scaffolding[PvpDefender]",
    )
    .await;
}
/// VANILLA: a 5-block fall off a ladder (damage 2 kills a 2-HP victim):
///   bestFall 5 not > 5; the entry has location ladder but damage 2 is not
///   > 5 → null → plain `death.attack.fall`.
/// EXPECT: `death.attack.fall[PvpDefender]`.
/// DETECTS: location messages for any fall that touched a climbable.
async fn ladder_five_block_fall(b: &Backend) {
    climbable_fall(b, "ladder", 2.0, 5.0, "death.attack.fall[PvpDefender]").await;
}

/// VANILLA: entries [generic (no entity, 17 damage), fall 6 (lethal)]: the
///   knock-off is the generic entry (not a fall, no attacker), killer null
///   → `death.fell.killer` ("was doomed to fall"). Both entries are within
///   100 ticks, so `recheckStatus` keeps the first; the fall lands after the
///   10-tick damage-cooldown threshold so it deals its full 3.
/// EXPECT: `death.fell.killer[PvpDefender]`.
/// DETECTS: ignoring a sourceless knock-off.
async fn generic_then_fall_is_doomed(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    let (am, dm) = (a.mark(), d.mark());
    damage(b, &a, DEFENDER, 17.0, "generic", None).await;
    // Exact driver: the fall must land within 100 player ticks of the
    // generic hit (not in combat), which stock's real-time players would
    // not guarantee with ordinary stepping.
    begin_exact(b).await;
    ticks_exact(b, 12).await;
    fall_exact(b, &d, B_POS[1] + 6.0, 3).await;
    settle_exact(b).await;
    end_exact(b).await;
    let hs: Vec<f32> = d
        .events_since(dm)
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::Health { health, .. } => Some(health),
            _ => None,
        })
        .collect();
    assert_eq!(
        hs.first(),
        Some(&3.0),
        "PRECONDITION generic knock-off: {hs:?}"
    );
    assert_message(
        &a,
        &d,
        am,
        dm,
        "death.fell.killer[PvpDefender]",
        "generic then fall",
    );
}
/// VANILLA: entries [generic 10, fall 6 (3 damage, survived), fall by A
///   (lethal, fall distance 0)]: bestFall 6 at index 1 → knock-off generic;
///   killer = A (killing source entity), attacker null → `death.fell.finish`
///   (`.item` when A's main hand is named).
/// EXPECT: `death.fell.finish[PvpDefender,PvpAttacker]`, and
///   `death.fell.finish.item[PvpDefender,PvpAttacker,chat.square_brackets[Blade]]`
///   with the named sword.
/// DETECTS: missing finish variants, using the killing blow instead of the
///   most significant fall.
async fn generic_fall_then_finished_by(b: &Backend, named: bool) {
    let (a, d) = duelists(b, &[], &[]).await;
    if named {
        equip(b, &a, ATTACKER, &[(HOTBAR0, BLADE, 1)]).await;
    }
    let (am, dm) = (a.mark(), d.mark());
    damage(b, &a, DEFENDER, 10.0, "generic", None).await;
    begin_exact(b).await;
    ticks_exact(b, 12).await;
    fall_exact(b, &d, B_POS[1] + 6.0, 12).await;
    settle_exact(b).await;
    end_exact(b).await;
    let hs: Vec<f32> = d
        .events_since(dm)
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::Health { health, .. } => Some(health),
            _ => None,
        })
        .collect();
    assert_eq!(
        hs,
        vec![10.0, 7.0],
        "PRECONDITION generic knock-off, then a survived 6-block fall"
    );
    damage(b, &a, DEFENDER, 1000.0, "fall", Some(ATTACKER)).await;
    b.tick_bulk(2).await;
    let want = if named {
        "death.fell.finish.item[PvpDefender,PvpAttacker,chat.square_brackets[Blade]]"
    } else {
        "death.fell.finish[PvpDefender,PvpAttacker]"
    };
    assert_message(&a, &d, am, dm, want, "finished fall");
}
/// VANILLA: `out_of_world` is in `#always_most_significant_fall` (fall
///   distance `Float.MAX_VALUE`). Entries [out_of_world 1, fall 1000 (no
///   fall distance)]: index 0 → the out_of_world entry itself, which is
///   always-most-significant → `death.fell.accident.generic` although the
///   victim never fell. With a generic entry before it, the knock-off is the
///   generic entry → `death.fell.killer`.
/// EXPECT: `death.fell.accident.generic[PvpDefender]` and
///   `death.fell.killer[PvpDefender]` respectively.
/// DETECTS: treating out_of_world as an ordinary damage entry.
async fn out_of_world_counts_as_fall(b: &Backend, generic_first: bool) {
    let (a, d) = duelists(b, &[], &[]).await;
    let (am, dm) = (a.mark(), d.mark());
    if generic_first {
        damage(b, &a, DEFENDER, 1.0, "generic", None).await;
        b.tick_bulk(12).await;
    }
    damage(b, &a, DEFENDER, 1.0, "out_of_world", None).await;
    b.tick_bulk(12).await;
    damage(b, &a, DEFENDER, 1000.0, "fall", None).await;
    b.tick_bulk(2).await;
    let want = if generic_first {
        "death.fell.killer[PvpDefender]"
    } else {
        "death.fell.accident.generic[PvpDefender]"
    };
    assert_message(&a, &d, am, dm, want, "out_of_world knock-off");
}

/// VANILLA: A's punch sets `lastHurtByPlayer` with memory 100 and
///   `lastHurtByMob` with timestamp = tickCount. Each player tick
///   (`commonTick` increments tickCount, then `baseTick`) decrements the
///   memory; on the tick it is already 0 the reference is dropped (tick
///   101), and `lastHurtByMob` is dropped when `tickCount - timestamp > 100`
///   (also tick 101). A 4-block fall (1 damage, bestFall 4 → no fall
///   variant) that lands 100 ticks after the punch is credited; 101 ticks
///   after, it is not.
/// EXPECT: `death.attack.fall.player[PvpDefender,PvpAttacker]` at 100,
///   `death.attack.fall[PvpDefender]` at 101.
/// DETECTS: kill-credit windows off by one tick, credit that never expires,
///   credit measured in wall time.
/// LIMITS: stock uses the exact player-tick driver (`pvp_support`).
async fn credit_window(b: &Backend, ticks: u64) {
    let (a, d) = duelists(b, &[], &[]).await;
    weaken(b, &a, &d, DEFENDER, 2.0).await;
    let (am, dm) = (a.mark(), d.mark());
    let y0 = B_POS[1];
    let peak = y0 + 4.0;
    let before = fall_ticks_before_landing(y0, peak);
    begin_exact(b).await;
    send_exact(b, &a, vec![out::attack(d.entity()), out::client_tick_end()]).await;
    ticks_exact(b, ticks - before).await;
    // Same movement as `edge_death_common::fall`, one packet per tick.
    let mut ys = vec![y0];
    let mut y = y0;
    while y < peak {
        y = (y + 4.0).min(peak);
        ys.push(y);
    }
    while y - 1.0 > y0 {
        y -= 1.0;
        ys.push(y);
    }
    for &yy in &ys {
        let p = [B_POS[0], yy, B_POS[2]];
        d.st().position = Some(p);
        send_exact(b, &d, vec![out::move_pos(p, false), out::client_tick_end()]).await;
        ticks_exact(b, 1).await;
    }
    assert_eq!(ys.len() as u64, before, "fall schedule");
    d.st().position = Some(B_POS);
    send_exact(
        b,
        &d,
        vec![out::move_pos(B_POS, true), out::client_tick_end()],
    )
    .await;
    ticks_exact(b, 2).await;
    end_exact(b).await;
    let want = if ticks <= 100 {
        "death.attack.fall.player[PvpDefender,PvpAttacker]"
    } else {
        "death.attack.fall[PvpDefender]"
    };
    assert_message(
        &a,
        &d,
        am,
        dm,
        want,
        &format!("fall {ticks} ticks after the punch"),
    );
}
async fn credit_after_100_ticks(b: &Backend) {
    credit_window(b, 100).await;
}
async fn credit_expired_after_101_ticks(b: &Backend) {
    credit_window(b, 101).await;
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $f:ident $(, $arg:expr)*)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            let b = Backend::smolmc(Spec::survival()).await;
            $f(&b $(, $arg)*).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            $f(&b $(, $arg)*).await;
        }
    )*};
}

cases! {
    (fall_5_blocks_hit_the_ground, stock_fall_5_blocks_hit_the_ground, five_block_fall),
    (fall_6_blocks_fell_from_high_place, stock_fall_6_blocks_fell_from_high_place, six_block_fall),
    (punch_then_6_block_fall_assist, stock_punch_then_6_block_fall_assist, punch_then_six_block_fall),
    (punch_then_5_block_fall_credited, stock_punch_then_5_block_fall_credited, punch_then_five_block_fall),
    (named_sword_then_fall_assist_item, stock_named_sword_then_fall_assist_item, named_sword_then_six_block_fall),
    (ladder_8_block_fall, stock_ladder_8_block_fall, ladder_fall),
    (vine_8_block_fall, stock_vine_8_block_fall, vine_fall),
    (weeping_vines_8_block_fall, stock_weeping_vines_8_block_fall, weeping_vines_fall),
    (twisting_vines_8_block_fall, stock_twisting_vines_8_block_fall, twisting_vines_fall),
    (cave_vines_8_block_fall_other_climbable, stock_cave_vines_8_block_fall_other_climbable, cave_vines_fall),
    (scaffolding_8_block_fall, stock_scaffolding_8_block_fall, scaffolding_fall),
    (ladder_5_block_fall_plain, stock_ladder_5_block_fall_plain, ladder_five_block_fall),
    (generic_then_fall_doomed, stock_generic_then_fall_doomed, generic_then_fall_is_doomed),
    (fall_finished_by_player, stock_fall_finished_by_player, generic_fall_then_finished_by, false),
    (fall_finished_by_named_item, stock_fall_finished_by_named_item, generic_fall_then_finished_by, true),
    (out_of_world_is_most_significant_fall, stock_out_of_world_is_most_significant_fall, out_of_world_counts_as_fall, false),
    (generic_before_out_of_world_doomed, stock_generic_before_out_of_world_doomed, out_of_world_counts_as_fall, true),
    (fall_kill_credit_kept_at_100_ticks, stock_fall_kill_credit_kept_at_100_ticks, credit_after_100_ticks),
    (fall_kill_credit_lost_at_101_ticks, stock_fall_kill_credit_lost_at_101_ticks, credit_expired_after_101_ticks),
}
