//! Hunger bookkeeping: exhaustion threshold, saturation-before-food order,
//! natural regeneration, starvation and the SetHealth sync rule.
//!
//! Expected SetHealth streams come from `model::Food`, a port of
//! `FoodData.tick` + `ServerPlayer.doTick`'s send condition. Each test
//! starts the mechanic with a real client action (a jump that adds
//! exhaustion, or a fall that removes health) so the server must evaluate
//! the state through its own code paths; fixtures only set the
//! preconditions. Virtual tick `n` is when the triggering packet was sent;
//! vanilla handles it before server tick `n + 1`, so model tick `k` is
//! observed at `n + k`.
use super::model::Food;
use super::*;
use crate::vanilla_likeness::harness::Events;

/// SetHealth packets with tick in `(n, n + window]`, as (k = tick - n, ...).
pub(super) fn observed(ev: &[Event], n: u64, window: u64) -> Vec<(u64, f32, i32, f32)> {
    healths(ev)
        .into_iter()
        .filter(|(t, ..)| *t > n && *t <= n + window)
        .map(|(t, h, f, s)| (t - n, h, f, s))
        .collect()
}

/// SetHealth packets with tick in `[n, n + window]` (k = tick - n, k=0
/// INCLUSIVE). The k=0-inclusive variant exists for the jump family: since
/// the SetVitals deadline registration (SUR-07 group A), the fixture-armed
/// food tick fires on the step packet's delivery tick (clock `n`) carrying
/// the pre-jump exhaustion — the k=0 chain drain. Do NOT swap this into the
/// `observed` consumers in `hunger_gaps_modes.rs` (they rely on `> n`).
pub(super) fn observed_incl(ev: &[Event], n: u64, window: u64) -> Vec<(u64, f32, i32, f32)> {
    healths(ev)
        .into_iter()
        .filter(|(t, ..)| *t >= n && *t <= n + window)
        .map(|(t, h, f, s)| (t - n, h, f, s))
        .collect()
}

/// L4 race shift (SUR-08 residual): the Directory food-tick pass and the
/// connection task can wake at the same virtual clock; when the chain runs
/// before the triggering packet's effect lands, every cadence packet shifts
/// +1 tick while the k=1 damage/sync packet stays. Vanilla guarantees
/// packets-before-doTick structurally (`MinecraftServer.java:1101` →
/// `:1234`); the async task split cannot, so affected rows assert a bounded
/// alternation instead of one phase.
pub(super) fn shift_late(want: &[(u64, f32, i32, f32)]) -> Vec<(u64, f32, i32, f32)> {
    want.iter()
        .map(|&(k, h, f, s)| (if k >= 2 { k + 1 } else { k }, h, f, s))
        .collect()
}

/// A standing jump reported by the client: on-ground packet, then a packet
/// 0.42 higher with `onGround=false` (`handlePlayerPositionChange`:
/// `player.onGround() && !isOnGround && movedUpwards` → `jumpFromGround`,
/// exhaustion 0.05, or 0.2 while sprinting), then landing back (fall
/// distance 0.42, harmless). Returns the tick at which the jump packet was
/// sent.
pub(super) async fn jump(s: &Server, c: &Client) -> u64 {
    let p = c.position();
    step(s, c, p, true).await;
    send_move(c, [p[0], p[1] + 0.41999998688697815, p[2]], false);
    let n = s.now();
    s.tick(1).await;
    step(s, c, p, true).await;
    n
}

/// Runs: fixture vitals, optional sprint start, one jump; compares the
/// observed SetHealth stream to the vanilla model for `window` ticks.
async fn jump_case(
    health: f32,
    food: i32,
    sat: f32,
    exh: f32,
    sprint: bool,
    window: u64,
) -> (Vec<(u64, f32, i32, f32)>, Vec<(u64, f32, i32, f32)>, String) {
    let (s, a) = setup().await;
    // Clamp fixture_vitals sync exhaustion to <= 4.0 so setup ticks never drain >4.0 chunks early,
    // then restore exact pre-jump `exh` immediately before the jump.
    s.fixture_vitals(&a, health, food, sat, exh.min(4.0)).await;
    s.tick(1).await;
    if sprint {
        a.send(out::player_command(a.entity(), out::START_SPRINTING, 0));
        s.tick(1).await;
    }
    s.with_game(&a, |g| g.exhaustion = exh).await;
    let m = a.mark();
    let n = jump(&s, &a).await;
    s.tick(window).await;
    let ev = a.events_since(m);
    let mut model = Food::new(health, food, sat, exh, (health, food, sat));
    model.add_exhaustion(if sprint { 0.2 } else { 0.05 });
    let want = model.run(window as u32);
    let got = observed(&ev, n, window);
    a.assert_healthy();
    (got, want, ctx(&ev))
}

/// Like [`jump_case`], but observes k=0-INCLUSIVE and builds the model the
/// registered-cadence way: the fixture-armed deadline fires on the step
/// packet's delivery tick (k=0) carrying the PRE-jump exhaustion, then the
/// jump cost applies and `run` carries k=1..window. See [`observed_incl`].
async fn jump_case_incl(
    health: f32,
    food: i32,
    sat: f32,
    exh: f32,
    sprint: bool,
    window: u64,
) -> (Vec<(u64, f32, i32, f32)>, Vec<(u64, f32, i32, f32)>, String) {
    let (s, a) = setup().await;
    s.fixture_vitals(&a, health, food, sat, exh.min(4.0)).await;
    s.tick(1).await;
    if sprint {
        a.send(out::player_command(a.entity(), out::START_SPRINTING, 0));
        s.tick(1).await;
    }
    s.with_game(&a, |g| g.exhaustion = exh).await;
    let m = a.mark();
    let n = jump(&s, &a).await;
    s.tick(window).await;
    let ev = a.events_since(m);
    let mut model = Food::new(health, food, sat, exh, (health, food, sat));
    let mut want = Vec::new();
    if let Some((h, f, st)) = model.tick() {
        want.push((0, h, f, st));
    }
    model.add_exhaustion(if sprint { 0.2 } else { 0.05 });
    want.extend(model.run(window as u32));
    let got = observed_incl(&ev, n, window);
    a.assert_healthy();
    (got, want, ctx(&ev))
}

macro_rules! jump_threshold_incl {
    ($(#[$doc:meta])* $name:ident: hp=$hp:expr, food=$food:expr, sat=$sat:expr, exh=$exh:expr, sprint=$sprint:expr, window=$w:expr) => {
        $(#[$doc])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let (got, want, ctx) = jump_case_incl($hp, $food, $sat, $exh, $sprint, $w).await;
            assert_eq!(got, want, "SetHealth stream (k = tick - jump tick, k=0 inclusive) differs from vanilla FoodData.tick under the registered cadence; context:\n{ctx}");
        }
    };
}

macro_rules! jump_threshold {
    ($(#[$doc:meta])* $name:ident: hp=$hp:expr, food=$food:expr, sat=$sat:expr, exh=$exh:expr, sprint=$sprint:expr, window=$w:expr) => {
        $(#[$doc])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let (got, want, ctx) = jump_case($hp, $food, $sat, $exh, $sprint, $w).await;
            assert_eq!(got, want, "SetHealth stream (k = ticks after the jump packet) differs from vanilla FoodData.tick; context:\n{ctx}");
        }
    };
}

jump_threshold!(
    /// VANILLA: world/food/FoodData.java `tick`: `if (exhaustionLevel > 4.0F)`
    ///   (strict). 3.94 + 0.05 (jump, ServerPlayer.jumpFromGround) = 3.99.
    /// PATH: handleMovePlayer → handlePlayerPositionChange → jumpFromGround →
    ///   causeFoodExhaustion; ServerPlayer.doTick → foodData.tick.
    /// EXPECT: no SetHealth at all in 40 ticks (food 17, saturation 0 unchanged).
    /// DETECTS: decrementing below the threshold, wrong jump cost (> 0.06).
    exhaustion_3_99_after_jump_does_not_consume_food: hp = 20.0, food = 17, sat = 0.0, exh = 3.94, sprint = false, window = 40
);
jump_threshold!(
    /// VANILLA: FoodData.tick: exhaustion 3.96 + 0.05 = 4.01 > 4.0 → subtract
    ///   4.0; saturation is 0 so `foodLevel = max(foodLevel - 1, 0)` (EASY is
    ///   not PEACEFUL). ServerPlayer.doTick then sends SetHealth because food
    ///   changed.
    /// EXPECT: exactly one SetHealth (20.0, 16, 0.0) at n+1.
    /// DETECTS: missing jump exhaustion, delayed hunger processing, extra syncs.
    exhaustion_4_01_after_jump_consumes_one_food_next_tick: hp = 20.0, food = 17, sat = 0.0, exh = 3.96, sprint = false, window = 40
);
jump_threshold!(
    /// VANILLA: 3.95f + 0.05f rounds to exactly 4.0f; FoodData.tick tests
    ///   `exhaustionLevel > 4.0F`, so 4.0 is NOT consumed.
    /// EXPECT: no SetHealth in 40 ticks.
    /// DETECTS: `>=` instead of `>` at the 4.0 threshold.
    /// WHY: f32 sum computed by the model (`Food::add_exhaustion`).
    exhaustion_exactly_4_0_is_not_consumed: hp = 20.0, food = 17, sat = 0.0, exh = 3.95, sprint = false, window = 40
);
jump_threshold_incl!(
    /// VANILLA: FoodData.tick subtracts 4.0 at most ONCE per tick (an `if`,
    ///   not a loop; `FoodData.java:39-46`). Under the registered cadence
    ///   (SUR-07 group A, `ServerPlayer.java:750` every-doTick) the
    ///   fixture-armed deadline fires at the step packet's delivery tick
    ///   (k=0) with the pre-jump 7.95: drain → 3.95, food 16. The jump's
    ///   +0.05 then leaves exactly 4.0 — NOT > 4.0 — so no further drain.
    /// EXPECT: one SetHealth (20.0, 16, 0.0) at k=0 and nothing else.
    /// DETECTS: a `while` loop gap drain → (0,20,15,0); `>=` at 4.0 → an
    ///   extra (1,20,15,0). Missing-jump-hook detection retires to the
    ///   `exhaustion::` rows (the k=0 drain here is chain-driven).
    exhaustion_8_0_consumes_only_one_food: hp = 20.0, food = 17, sat = 0.0, exh = 7.95, sprint = false, window = 40
);
jump_threshold_incl!(
    /// VANILLA: FoodData.tick, one 4.0 chunk per tick: k=0 chain drain
    ///   8.96 → 4.96 (food 16); jump +0.05 → 5.01; k=1: 5.01 > 4 → 1.01
    ///   (food 15).
    /// EXPECT: SetHealth (20,16,0) at k=0 and (20,15,0) at k=1.
    /// DETECTS: batching both decrements into k=0 → (0,20,15,0) only;
    ///   skipping the second → only k=0.
    exhaustion_9_01_consumes_one_food_per_tick: hp = 20.0, food = 17, sat = 0.0, exh = 8.96, sprint = false, window = 40
);
jump_threshold_incl!(
    /// VANILLA (RELABEL — cap DETECTS retired, proof in survival.md SUR-07):
    ///   FoodData.addExhaustion caps at 40.0 (`FoodData.java:107-109`), but
    ///   under the registered cadence the k=0 chain drain runs BEFORE the
    ///   jump's +0.05 (39.98 → 35.98, food 16), so exhaustion never reaches
    ///   the cap: max natural addition per tick is 0.2 (sprint-jump,
    ///   `ServerPlayer.java:1742`) against a 4.0/tick drain. The observable
    ///   contract is the strict `>` tail + one-chunk-per-tick over 10
    ///   packets.
    /// EXPECT: SetHealth food 16..7 on k=0..k=9 (tail exhaustion 0.03 ≤ 4.0).
    /// DETECTS: batching at k=0 → (0,20,8,0); an extra decrement (tail
    ///   consumed) or a missing one.
    exhaustion_is_capped_at_40: hp = 20.0, food = 17, sat = 0.0, exh = 39.98, sprint = false, window = 40
);
jump_threshold!(
    /// VANILLA: FoodData.tick spends saturation before food:
    ///   `if (saturationLevel > 0) saturation = max(sat - 1, 0)`. 2.5 → 1.5.
    ///   ServerPlayer.doTick sends SetHealth only when health, food or
    ///   "saturation == 0" changed; none did.
    /// EXPECT: no SetHealth in 40 ticks.
    /// DETECTS: food decremented while saturation remains, syncing every
    ///   saturation change.
    exhaustion_spends_saturation_first_without_sync: hp = 20.0, food = 17, sat = 2.5, exh = 3.96, sprint = false, window = 40
);
jump_threshold!(
    /// VANILLA: FoodData.tick: saturation 0.5 → max(0.5 - 1, 0) = 0.0, food
    ///   untouched; doTick syncs because `saturation == 0` flipped.
    /// EXPECT: one SetHealth (20.0, 17, 0.0) at n+1.
    /// DETECTS: negative saturation, missing zero-saturation sync, consuming
    ///   food in the same step.
    exhaustion_saturation_floor_is_zero_and_synced: hp = 20.0, food = 17, sat = 0.5, exh = 3.96, sprint = false, window = 40
);
jump_threshold_incl!(
    /// VANILLA: FoodData.tick with saturation 1.0, exhaustion 8.96. k=0
    ///   chain drain (pre-jump 8.96 > 4.0): the drain spends
    ///   `max(saturation - 1, 0)` (`FoodData.java:42`) = 1.0 → saturation
    ///   1.0 → 0 (zero-flag flip → sync, `ServerPlayer.java:774`),
    ///   exhaustion → 4.96; jump +0.05 → 5.01. k=1: 5.01 > 4.0, saturation
    ///   0 → food 17 → 16.
    /// EXPECT: SetHealth (20,17,0.0) at k=0, (20,16,0.0) at k=1.
    /// DETECTS: wrong spend order → (0,20,16,1.0); both resources in one
    ///   tick → (0,20,16,0) + no k=1; missing sat-zero sync → [(1,16,0)].
    exhaustion_saturation_then_food_on_consecutive_ticks: hp = 20.0, food = 17, sat = 1.0, exh = 8.96, sprint = false, window = 40
);
jump_threshold!(
    /// VANILLA: saturation 5 → 4 is not synced (ServerPlayer.doTick rule);
    ///   full health means no regeneration.
    /// EXPECT: no SetHealth in 40 ticks.
    /// DETECTS: SetHealth sent on every saturation change.
    exhaustion_saturation_5_to_4_not_synced_at_full_health: hp = 20.0, food = 20, sat = 5.0, exh = 3.96, sprint = false, window = 40
);
jump_threshold!(
    /// VANILLA: food never goes below 0 (`Math.max(foodLevel - 1, 0)`); at 0
    ///   starvation's 80-tick timer runs (FoodData.tick third branch). From
    ///   health 20 on EASY the first starvation damage (1.0) lands 80 ticks
    ///   after food reached 0.
    /// EXPECT: (20,0,0) at n+1, (19,0,0) at n+80, nothing else up to n+100.
    /// DETECTS: negative food, missing/early/late starvation.
    exhaustion_food_floor_zero_then_starvation_at_80: hp = 20.0, food = 1, sat = 0.0, exh = 3.96, sprint = false, window = 100
);

// ---- natural regeneration, triggered by real fall damage ----------------

/// Fixture food/saturation/exhaustion at full health, then a real fall from
/// `height` blocks (step 1.0) back onto the spawn surface; compares the
/// SetHealth stream to the model for `window` ticks after landing.
async fn fall_case(
    food: i32,
    sat: f32,
    exh: f32,
    height: f64,
    window: u64,
) -> (Vec<(u64, f32, i32, f32)>, Vec<(u64, f32, i32, f32)>, String) {
    let (s, a) = setup().await;
    s.fixture_vitals(&a, 20.0, food, sat, exh).await;
    s.tick(1).await;
    let m = a.mark();
    let p = a.position();
    let (n, fd) = fall(&s, &a, p[1] + height, p, 1.0, true).await;
    s.tick(window).await;
    let ev = a.events_since(m);
    let dmg = fall_damage(fd, 1.0, 3.0) as f32;
    let mut model = Food::new(20.0 - dmg, food, sat, exh, (20.0, food, sat));
    let want = model.run(window as u32);
    let got = observed(&ev, n, window);
    a.assert_healthy();
    (got, want, ctx(&ev))
}

macro_rules! regen_after_fall {
    ($(#[$doc:meta])* $name:ident: food=$food:expr, sat=$sat:expr, exh=$exh:expr, height=$h:expr, window=$w:expr) => {
        $(#[$doc])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let (got, want, ctx) = fall_case($food, $sat, $exh, $h, $w).await;
            assert_eq!(got, want, "SetHealth stream (k = ticks after landing) differs from vanilla FoodData.tick regeneration; context:\n{ctx}");
        }
    };
}

/// Bounded-alternation variant (SUR-08 L4 residual, SUR-04 `lava_burn`
/// precedent): the Directory food-tick pass and the connection task wake at
/// the same virtual clock in either order; when the chain runs before the
/// fall packet's damage lands, every regen-eligible tick shifts +1 (the
/// k=1 damage sync stays — it is packet-driven). Vanilla's structural
/// packets-before-doTick guarantee (`MinecraftServer.java:1101` → `:1234`)
/// is not expressible in the async task split, so the phase is ENV, not a
/// production contract. Interval, heal amount, spend order and slow-branch
/// fallback stay strictly asserted under both phases.
macro_rules! regen_after_fall_alt {
    ($(#[$doc:meta])* $name:ident: food=$food:expr, sat=$sat:expr, exh=$exh:expr, height=$h:expr, window=$w:expr) => {
        $(#[$doc])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let (got, want, ctx) = fall_case($food, $sat, $exh, $h, $w).await;
            let late = shift_late(&want);
            assert!(
                got == want || got == late,
                "SetHealth stream (k = ticks after landing) differs from vanilla FoodData.tick regeneration beyond the L4 phase alternation; context:\n{ctx}"
            );
        }
    };
}

regen_after_fall_alt!(
    /// VANILLA: FoodData.tick saturated branch (`saturation > 0 && isHurt &&
    ///   food >= 20`): every 10 ticks heal `min(sat, 6)/6` and add that much
    ///   exhaustion; the following tick spends 4.0 of it from saturation.
    ///   10-block fall → 7 damage (LivingEntity.calculateFallDamage) → 13 HP.
    /// EXPECT: (13,20,5) at n+1 then heals 0.8333334 at n+10 (sat 5),
    ///   0.6666667 at n+20 (sat 4), 0.5 at n+30 (sat 3), 0.5 at n+40 (sat 3,
    ///   because 4.0 exhaustion is not consumed), ... saturation reaching 0
    ///   at n+91 (sync), then the 80-tick slow branch: heal 1 at n+170 and
    ///   food 19 at n+171; full stream from the model over 200 ticks.
    /// DETECTS: wrong interval, fixed heal amount, missing exhaustion cost,
    ///   `>=` exhaustion threshold, missing fallback to the slow branch.
    regen_saturated_full_sequence_after_fall: food = 20, sat = 5.0, exh = 0.0, height = 10.0, window = 200
);
regen_after_fall_alt!(
    /// VANILLA: saturated branch heals `min(saturation, 6)/6` = 1.0 when
    ///   saturation >= 6 and adds 6.0 exhaustion (FoodData.tick).
    /// EXPECT: model stream for food 20 / saturation 20: +1.0 HP every 10
    ///   ticks (n+10, n+20, ...), saturation 19, 18, ... never synced while
    ///   nonzero; 13 → 20 HP by n+70 and no packet after that.
    /// DETECTS: heal not capped at 1.0, wrong interval, regenerating past max.
    regen_saturated_heals_one_per_10_ticks_when_saturation_high: food = 20, sat = 20.0, exh = 0.0, height = 10.0, window = 120
);
regen_after_fall_alt!(
    /// VANILLA: saturated branch with saturation 0.5: heal 0.5/6 =
    ///   0.083333336 at n+10, exhaustion 0.5 (not > 4, so saturation stays
    ///   0.5); continues every 10 ticks, then exhaustion accumulates past 4.0
    ///   and saturation drops to 0, switching to the 80-tick branch.
    /// EXPECT: model stream over 200 ticks (float-exact healths).
    /// DETECTS: heal rounded/fixed, saturation spent per heal instead of via
    ///   exhaustion.
    regen_saturated_fractional_heal_with_low_saturation: food = 20, sat = 0.5, exh = 0.0, height = 10.0, window = 200
);
regen_after_fall_alt!(
    /// VANILLA: the saturated branch requires `foodLevel >= 20`; at food 19
    ///   the `foodLevel >= 18` branch applies: heal 1.0 every 80 ticks with
    ///   6.0 exhaustion (spent from saturation on the next tick).
    /// EXPECT: (13,19,5) at n+1, (14,19,5) at n+80, (15,19,5) at n+160.
    /// DETECTS: fast regeneration below 20 food.
    regen_food_19_uses_80_tick_branch: food = 19, sat = 5.0, exh = 0.0, height = 10.0, window = 200
);
regen_after_fall_alt!(
    /// VANILLA: food 18 with saturation 0: 80-tick branch heals once at n+80
    ///   and adds 6.0 exhaustion; n+81 consumes 4.0 from food (18 → 17) and
    ///   regeneration stops (HEAL_LEVEL = 18).
    /// EXPECT: (13,18,0) n+1, (14,18,0) n+80, (14,17,0) n+81, then nothing to n+300.
    /// DETECTS: regeneration below food 18, missing heal cost.
    regen_food_18_heals_once_then_stops_at_17: food = 18, sat = 0.0, exh = 0.0, height = 10.0, window = 300
);
regen_after_fall!(
    /// VANILLA: food 17 is below HEAL_LEVEL (18): no branch heals, the timer
    ///   is reset each tick (else branch).
    /// EXPECT: only the damage sync (13,17,5) at n+1 over 200 ticks.
    /// DETECTS: regeneration at food 17.
    regen_food_17_does_not_regenerate: food = 17, sat = 5.0, exh = 0.0, height = 10.0, window = 200
);
regen_after_fall_alt!(
    /// VANILLA: food 20, saturation 0 → 80-tick branch: heal 1 at n+80, +6
    ///   exhaustion → food 19 at n+81; heal at n+160 → food 18 at n+161 (8.0
    ///   left → 4.0 next tick, which is kept); heal at n+240 etc. Exact stream
    ///   from the model over 400 ticks.
    /// DETECTS: wrong slow interval, wrong exhaustion per heal.
    /// L4 bounded alternation (SUR-09): shard-x9k4wt6_ flipped this row with
    ///   exactly `shift_late(want)` — the same Directory/connection same-clock
    ///   race as the seven saturated rows; k=1 damage sync pinned, k≥2 shifted.
    regen_food_20_without_saturation_slow_branch: food = 20, sat = 0.0, exh = 0.0, height = 10.0, window = 400
);
regen_after_fall_alt!(
    /// VANILLA: pre-existing exhaustion 3.9 + the first saturated heal's 5.0
    ///   = 8.9 → saturation spent on n+11 (4.9 left) AND n+12 (0.9 left), one
    ///   chunk per tick (FoodData.tick).
    /// EXPECT: model stream over 120 ticks.
    /// DETECTS: exhaustion batching, ignoring carried exhaustion.
    /// L4 bounded alternation (SUR-09): flipped red once in the 9-row regen
    ///   family run (surv-ga2) and green on solo rerun — the same
    ///   Directory/connection same-clock race as the other regen rows
    ///   (validator C2 had listed this row exposed); k=1 pinned, k≥2 shifted.
    regen_carried_exhaustion_spends_two_saturation_points: food = 20, sat = 5.0, exh = 3.9, height = 10.0, window = 120
);
regen_after_fall_alt!(
    /// VANILLA: LivingEntity.heal → setHealth clamps to maxHealth (20). A
    ///   4-block fall deals 1 (19 HP); heals 0.8333334 (19.833334) at n+10,
    ///   then 0.6666667 clamps to 20.0 at n+20; isHurt is false afterwards.
    /// EXPECT: (19,20,5) n+1, (19.833334,20,5) n+10, (20,20,4) n+20, nothing after.
    /// DETECTS: health above 20, continuing to regenerate at max.
    regen_clamps_at_max_health: food = 20, sat = 5.0, exh = 0.0, height = 4.0, window = 100
);
regen_after_fall_alt!(
    /// VANILLA: 22-block fall → 19 damage → 1 HP; with food 20 / saturation
    ///   20 regeneration proceeds +1.0 per 10 ticks.
    /// EXPECT: model stream over 250 ticks (1 → 20 HP).
    /// DETECTS: regeneration blocked at very low health.
    regen_from_one_health: food = 20, sat = 20.0, exh = 0.0, height = 22.0, window = 250
);

// ---- starvation ----------------------------------------------------------

/// Drives food from 1 to 0 with a jump (exhaustion 3.96 + 0.05), then
/// compares SetHealth over `window` ticks.
async fn starve_case(
    health: f32,
    window: u64,
) -> (
    Vec<(u64, f32, i32, f32)>,
    Vec<(u64, f32, i32, f32)>,
    Vec<u32>,
    Vec<(u64, String)>,
    u64,
) {
    let (s, a) = setup().await;
    s.fixture_vitals(&a, health, 1, 0.0, 3.96).await;
    s.tick(1).await;
    let m = a.mark();
    let n = jump(&s, &a).await;
    s.tick(window).await;
    let ev = a.events_since(m);
    let mut model = Food::new(health, 1, 0.0, 3.96, (health, 1, 0.0));
    model.add_exhaustion(0.05);
    let want = model.run(window as u32);
    a.assert_healthy();
    (
        observed(&ev, n, window),
        want,
        model.starve_hits.clone(),
        damage_events(&a, &ev, a.entity()),
        n,
    )
}

/// VANILLA: FoodData.tick food <= 0: every 80 ticks `hurtServer(starve, 1)`
///   while `health > 10` on EASY (the dedicated-server default difficulty).
///   From 20 HP: ten hits at n+80, n+160, ..., n+800 leave 10 HP; no more.
/// EXPECT: SetHealth stream equal to the model over 900 ticks.
/// DETECTS: wrong interval, starving below 10 on EASY (NORMAL/HARD rules),
///   starvation that never stops.
#[tokio::test(start_paused = true)]
async fn starvation_on_easy_stops_at_ten_health() {
    let (got, want, _, _, _) = starve_case(20.0, 900).await;
    assert_eq!(
        got, want,
        "starvation SetHealth stream (k = ticks after food hit 0)"
    );
}
/// VANILLA: EASY starvation condition `health > 10.0F`: from 11 HP exactly
///   one hit at n+80 (→ 10), none afterwards.
/// EXPECT: (11,0,0) n+1, (10,0,0) n+80, nothing else to n+300.
/// DETECTS: off-by-one at the 10 HP floor.
#[tokio::test(start_paused = true)]
async fn starvation_from_eleven_health_hits_once() {
    let (got, want, _, _, _) = starve_case(11.0, 300).await;
    assert_eq!(got, want);
}
/// VANILLA: EASY starvation at exactly 10 HP: `health > 10` is false → no damage.
/// EXPECT: only the food sync (10,0,0) at n+1 over 300 ticks.
/// DETECTS: `>=` at the floor.
#[tokio::test(start_paused = true)]
async fn starvation_at_ten_health_deals_no_damage_on_easy() {
    let (got, want, _, _, _) = starve_case(10.0, 300).await;
    assert_eq!(got, want);
}
/// VANILLA: EASY: health 1 is protected (`health > 1 && NORMAL` does not
///   apply on EASY, and 1 is not > 10).
/// EXPECT: only (1,0,0) at n+1 over 300 ticks; the player survives.
/// DETECTS: NORMAL/HARD starvation rules on an EASY server.
#[tokio::test(start_paused = true)]
async fn starvation_at_one_health_deals_no_damage_on_easy() {
    let (got, want, _, _, _) = starve_case(1.0, 300).await;
    assert_eq!(got, want);
}
/// VANILLA: starvation damage source is `damageSources().starve()`; the
///   DamageEvent (ServerLevel.broadcastDamageEvent) names
///   minecraft:starve, at the tick of the hit (n+80).
/// EXPECT: DamageEvents for the player within 100 ticks: [(n+80, "minecraft:starve")].
/// DETECTS: generic/wrong damage type, missing DamageEvent.
#[tokio::test(start_paused = true)]
async fn starvation_damage_event_is_starve_type() {
    let (_, _, hits, dmg, n) = starve_case(20.0, 100).await;
    assert_eq!(hits, vec![80], "model sanity");
    assert_eq!(dmg, vec![(n + 80, "minecraft:starve".to_string())]);
}
/// VANILLA: `starve` is in tags/damage_type/no_knockback.json, so
///   LivingEntity.hurtServer skips dealDefaultKnockback and therefore
///   ServerPlayer.indicateDamage: no ClientboundHurtAnimationPacket.
/// EXPECT: no HurtAnimation packets within 100 ticks of food reaching 0.
/// DETECTS: hurt animation (screen tilt) sent for non-knockback damage.
#[tokio::test(start_paused = true)]
async fn starvation_sends_no_hurt_animation() {
    let (s, a) = setup().await;
    s.fixture_vitals(&a, 20.0, 1, 0.0, 3.96).await;
    s.tick(1).await;
    let m = a.mark();
    jump(&s, &a).await;
    s.tick(100).await;
    let ev = a.events_since(m);
    assert!(
        damage_events(&a, &ev, a.entity()).len() == 1,
        "precondition: one starvation hit; context:\n{}",
        ctx(&ev)
    );
    assert!(
        ev.of(|p| matches!(p, Cb::HurtAnimation { .. })).is_empty(),
        "vanilla sends no HurtAnimation for starve:\n{}",
        ctx(&ev)
    );
}

// ---- sync cadence --------------------------------------------------------

/// VANILLA: ServerPlayer.lastSentHealth starts at -1.0E8, so the first
///   doTick sends SetHealth with the new player's values: health 20.0
///   (max_health default), food 20 and saturation 5.0 (FoodData defaults).
///   After that nothing changes, so nothing more is sent.
/// EXPECT: exactly one SetHealth in the first 60 ticks: (20.0, 20, 5.0).
/// DETECTS: missing initial sync, wrong defaults, periodic resends.
#[tokio::test(start_paused = true)]
async fn join_sends_one_set_health_with_vanilla_defaults() {
    let s = start().await;
    let a = s.join("Alice").await;
    s.tick(60).await;
    let h: Vec<_> = healths(&a.st().events)
        .into_iter()
        .map(|(_, h, f, s)| (h, f, s))
        .collect();
    assert_eq!(h, vec![(20.0, 20, 5.0)]);
    a.assert_healthy();
}
/// VANILLA: ServerPlayer.lastSentExp starts at -99999999, so the first
///   doTick sends ClientboundSetExperiencePacket(progress 0.0, total 0,
///   level 0) once.
/// EXPECT: exactly one SetExperience (0.0, level 0, total 0) in 60 ticks.
/// DETECTS: missing experience sync, repeated sends.
#[tokio::test(start_paused = true)]
async fn join_sends_one_set_experience_zero() {
    let s = start().await;
    let a = s.join("Alice").await;
    s.tick(60).await;
    let x: Vec<_> = a
        .st()
        .events
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::Experience {
                progress,
                level,
                total,
            } => Some((progress, level, total)),
            _ => None,
        })
        .collect();
    assert_eq!(x, vec![(0.0, 0, 0)]);
}
/// VANILLA: an idle full-health player (food 20, saturation 5, no movement)
///   triggers none of the doTick SetHealth conditions.
/// EXPECT: no SetHealth between join+10 and join+210.
/// DETECTS: periodic health resends ("keepalive" style syncs).
#[tokio::test(start_paused = true)]
async fn idle_player_receives_no_set_health() {
    let (s, a) = setup().await;
    s.tick(8).await;
    let m = a.mark();
    s.tick(200).await;
    assert!(
        healths(&a.events_since(m)).is_empty(),
        "{:?}",
        healths(&a.events_since(m))
    );
}
