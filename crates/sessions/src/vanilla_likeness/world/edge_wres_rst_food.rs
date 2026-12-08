//! Food exhaustion persistence (`FoodData.foodExhaustionLevel`) across a
//! same-world server restart. Status: awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/food/FoodData.java`: starts at food 20, saturation 5.0,
//!   exhaustion 0; `addExhaustion(a)`: `exhaustion = min(exhaustion + a,
//!   40)`; `tick`: if `exhaustion > 4.0F` (strict) then `exhaustion -= 4`
//!   and saturation `max(sat - 1, 0)` if `sat > 0`, else (not PEACEFUL)
//!   food `max(food - 1, 0)`; at most one step per tick. Natural regen
//!   needs `isHurt()` and the starvation branch food <= 0, neither occurs
//!   here. `addAdditionalSaveData` saves `foodLevel`, `foodTickTimer`,
//!   `foodSaturationLevel`, `foodExhaustionLevel`; `readAdditionalSaveData`
//!   restores them (`Player.addAdditionalSaveData` / `readAdditionalSaveData`).
//! - The only exhaustion source used: `ServerGamePacketListenerImpl
//!   .handleMovePlayer` → `ServerPlayer.checkMovementStatistics(dx, dy,
//!   dz)`: on ground and sprinting, `h = Math.round((float) sqrt(dx² + dz²)
//!   * 100F)`, `causeFoodExhaustion(0.1F * (float) h * 0.01F)`
//!   (`Player.causeFoodExhaustion` → `FoodData.addExhaustion`). Sprinting
//!   is set by `ServerboundPlayerCommandPacket` START_SPRINTING
//!   (`handlePlayerCommand`). Under `tick freeze`
//!   (`tickRateManager().runsNormally()` false) the move-speed check is
//!   skipped; 5-block steps are inside it anyway (25 < 100).
//! - `ServerPlayer.doTick`: after `super.tick()` (which runs
//!   `FoodData.tick`) sends `ClientboundSetHealthPacket(health, food,
//!   saturation)` when health or food changed or `saturation == 0` flipped
//!   (the first `doTick` after a join always sends one).
//! - Difficulty is the default EASY (not PEACEFUL).
use super::edge_wres_rst_support::*;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::{Client, backend::Backend, fmt_events};

const P: &str = "WresFood";
/// Horizontal step of every move (blocks).
const STEP: f64 = 5.0;

/// Bit-faithful port of the `FoodData` fields used here.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Food {
    food: i32,
    sat: f32,
    exh: f32,
}
impl Food {
    fn fresh() -> Self {
        Self {
            food: 20,
            sat: 5.0,
            exh: 0.0,
        }
    }
    /// `addExhaustion`.
    fn add(&mut self, a: f32) {
        self.exh = (self.exh + a).min(40.0);
    }
    /// `FoodData.tick` (EASY, no regeneration or starvation branch).
    fn tick(&mut self) {
        if self.exh > 4.0 {
            self.exh -= 4.0;
            if self.sat > 0.0 {
                self.sat = (self.sat - 1.0).max(0.0);
            } else {
                self.food = (self.food - 1).max(0);
            }
        }
    }
}

/// `checkMovementStatistics` sprinting on ground for a horizontal move of
/// `d` blocks: `0.1F * (float) Math.round((float) d * 100F) * 0.01F`.
fn sprint_exhaustion(d: f64) -> f32 {
    let h = ((d as f32) * 100.0f32).round() as i32;
    0.1f32 * h as f32 * 0.01f32
}

/// One sprinting step: alternates between `base` and `base + STEP` in x.
/// Returns the SetHealth packets that arrived during the following player
/// ticks.
async fn step(b: &Backend, c: &Client, base: [f64; 3], i: usize) -> Vec<(f32, i32, f32)> {
    let x = if i % 2 == 0 { base[0] + STEP } else { base[0] };
    let pos = [x, base[1], base[2]];
    let m = c.mark();
    c.st().position = Some(pos);
    c.send_all(vec![out::move_pos(pos, true), out::client_tick_end()]);
    player_ticks(b, 3).await;
    healths(&c.events_since(m))
}

/// The SetHealth `doTick` sends after a step that changed `before` into
/// `after` (see module docs), if any.
fn expected_health(before: &Food, after: &Food) -> Vec<(f32, i32, f32)> {
    if before.food != after.food || (before.sat == 0.0) != (after.sat == 0.0) {
        vec![(20.0, after.food, after.sat)]
    } else {
        Vec::new()
    }
}

fn sprinting(c: &Client) {
    c.send(out::player_command(c.entity(), out::START_SPRINTING, 0));
}

/// VANILLA: module docs.
/// PATH: 47 sprinting 5-block steps (0.5 exhaustion each:
///   `sprint_exhaustion(5.0)`), one player tick at least after each →
///   saturation 5 → 0 at step 41 (the only SetHealth before the restart,
///   (20, 20, 0.0)), exhaustion 3.5 after step 47 → restart → rejoin →
///   sprinting steps again.
/// EXPECT: before the restart, the per-step SetHealth packets follow the
///   `FoodData` model exactly (only step 41 sends one). After the restart
///   the join SetHealth is (20.0, 20, 0.0) and, with the saved exhaustion
///   3.5, step 1 (exhaustion 4.0: not > 4) sends nothing and step 2
///   (4.5 > 4) drops the food to 19: SetHealth (20.0, 19, 0.0).
/// WHY: 0.1F * 500 * 0.01F rounds to exactly 0.5F, so the sums are exact;
///   the strict `> 4.0F` makes 4.0 the boundary.
/// DETECTS: `foodExhaustionLevel` not saved or not loaded (a reset to 0
///   needs 9 steps), saturation not persisted, `>=` instead of `>`, sprint
///   exhaustion with another formula.
async fn exhaustion(r: &mut Rr) {
    let a = sprint_exhaustion(STEP);
    let mut model = Food::fresh();
    let c = r.join(P).await;
    {
        let b = r.b();
        let base = c.position();
        sprinting(&c);
        player_ticks(b, 2).await;
        for i in 0..47 {
            let before = model;
            model.add(a);
            model.tick();
            let got = step(b, &c, base, i).await;
            let want = expected_health(&before, &model);
            assert_eq!(
                got,
                want,
                "before the restart, SetHealth after sprint step {} (model {model:?}):\n{}",
                i + 1,
                fmt_events(&c.events_since(c.mark().saturating_sub(12)))
            );
        }
        assert_eq!(
            model,
            Food {
                food: 20,
                sat: 0.0,
                exh: 3.5
            },
            "model state before the restart (scenario arithmetic)"
        );
    }
    let c = r.restart(vec![c], &[P]).await.remove(0);
    let b = r.b();
    let join = healths(&c.events_since(0));
    assert_eq!(
        join.first(),
        Some(&(20.0, 20, 0.0)),
        "first SetHealth after the restart (saturation 0 persisted): {join:?}"
    );
    let base = c.position();
    sprinting(&c);
    player_ticks(b, 2).await;
    let mut after = Vec::new();
    for i in 0..2 {
        let before = model;
        model.add(a);
        model.tick();
        let got = step(b, &c, base, i).await;
        after.push((got, expected_health(&before, &model)));
    }
    assert_eq!(
        after[0].0,
        Vec::<(f32, i32, f32)>::new(),
        "step 1 after the restart: saved exhaustion 3.5 + 0.5 = 4.0 is not > 4, no food change"
    );
    assert_eq!(
        after[1].0,
        vec![(20.0, 19, 0.0)],
        "step 2 after the restart: 4.5 > 4 must drop the food to 19 (saved exhaustion 3.5)"
    );
    assert_eq!(after[1].1, after[1].0, "model agrees");
    c.assert_healthy();
}

#[test]
fn edge_wres_rst_food_model_anchor() {
    assert_eq!(sprint_exhaustion(5.0), 0.5);
    let mut f = Food::fresh();
    let mut zero_at = None;
    for i in 1..=47 {
        f.add(0.5);
        f.tick();
        if f.sat == 0.0 && zero_at.is_none() {
            zero_at = Some(i);
        }
    }
    assert_eq!(zero_at, Some(41));
    assert_eq!(
        f,
        Food {
            food: 20,
            sat: 0.0,
            exh: 3.5
        }
    );
}

dual_rst! {
    food_exhaustion_persists_across_restart => exhaustion;
}
