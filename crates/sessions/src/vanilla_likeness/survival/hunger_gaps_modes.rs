//! Hunger/food coverage gaps, part 2: FoodData persistence across restart
//! (`FoodData.readAdditionalSaveData`/`addAdditionalSaveData`), the
//! NORMAL/HARD starvation gates, and the swimming / underwater-walking
//! exhaustion branches of `ServerPlayer.checkMovementStatistics`.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/`):
//! - `world/food/FoodData.java` (persistence keys `foodLevel`,
//!   `foodTickTimer`, `foodSaturationLevel`, `foodExhaustionLevel`;
//!   starvation gate; exhaustion threshold), `world/entity/player/Player.java`
//!   `readAdditionalSaveData` (line 641) / `addAdditionalSaveData` (line 664)
//! - `world/Difficulty.java` (`PEACEFUL(0), EASY(1), NORMAL(2), HARD(3)`)
//! - `server/level/ServerPlayer.java` `checkMovementStatistics`
//!   (`isSwimming` / `isEyeInFluid(WATER)` / `isInWater` branches,
//!   0.01F per cm), `world/entity/Entity.java` `updateSwimming` (line 1763,
//!   called from `baseTick` line 578): the SWIMMING shared flag needs
//!   `isSprinting() && isUnderWater() && !isPassenger()` (feet fluid water).
//!
//! STATUS: every test is newly authored and awaiting independent validation.
use super::food::observed;
use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

static SAVE_SEQ: AtomicU64 = AtomicU64::new(1);

/// Unique temp save directory, removed on drop (same pattern as
/// `world/persistence.rs`).
struct TempSaveDir(PathBuf);
impl TempSaveDir {
    fn new(tag: &str) -> Self {
        let n = SAVE_SEQ.fetch_add(1, Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "smolmc_vl_hunger_gaps_{tag}_{}_{}",
            std::process::id(),
            n
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp save dir");
        Self(dir)
    }
}
impl Drop for TempSaveDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// ---- G6: FoodData persistence across restart ------------------------------

/// VANILLA: `Player.addAdditionalSaveData` (Player.java:664) calls
///   `FoodData.addAdditionalSaveData`, which stores `foodExhaustionLevel`
///   (FoodData.java); `Player.readAdditionalSaveData` (Player.java:641) calls
///   `FoodData.readAdditionalSaveData`, restoring it (default 0.0).
///   Exhaustion is server-only state (never on the wire), so persistence is
///   observed behaviourally: persisted 3.95 + sprint move 0.1
///   (`ServerPlayer.checkMovementStatistics` onGround && isSprinting,
///   0.1F per m — the one exhaustion source proven working in the current
///   production, `exhaustion::sprint_one_metre_exhaustion_crosses_threshold`)
///   = 4.05 > 4.0 consumes one food on the next `FoodData.tick`. The jump
///   bracket used by food.rs is deliberately NOT used: jump exhaustion does
///   not cross the threshold in current production and would mask the
///   persistence hop.
/// PATH: phase A fixture_vitals(exh 3.95) + sprint move (positive trigger in
///   this scenario) → re-fixture → checkpoint → restart → rejoin → phase B
///   START_SPRINTING + 1 m move → FoodData.tick.
/// EXPECT: exactly one SetHealth (20.0, 16, 0.0) at n+1 after the move (food
///   17 → 16). A lost exhaustion level would yield an empty stream.
/// WHY: exhaustion.rs proves 3.91 + 0.1 > 4.0 consumes within one server
///   lifetime; only the save/load hop and the 3.95 pre-value are new here.
/// DETECTS: foodExhaustionLevel not saved, not loaded, or loaded as the 0.0
///   default.
/// LIMITS: uses `WorldSave::checkpoint` + `Server::start_with_save` (the
///   pattern proven by `world::persistence`); the client is dropped and
///   re-joined under the same name/UUID.
#[tokio::test(start_paused = true)]
async fn food_exhaustion_persists_across_restart() {
    let dir = TempSaveDir::new("exh");
    {
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        let a = s.join("Hunger").await;
        // Phase A (positive trigger in the same scenario): the same fixture +
        // sprint bracket must consume inside this lifetime first, so an empty
        // phase-B stream can only mean the exhaustion level did not survive
        // the save/load hop.
        s.fixture_vitals(&a, 20.0, 17, 0.0, 3.95).await;
        s.tick(1).await;
        a.send(out::player_command(a.entity(), out::START_SPRINTING, 0));
        s.tick(1).await;
        let p = a.position();
        step(&s, &a, p, true).await;
        let m = a.mark();
        send_move(&a, [p[0] + 1.0, p[1], p[2]], true);
        let n = s.now();
        s.tick(20).await;
        let ev = a.events_since(m);
        assert_eq!(
            observed(&ev, n, 20),
            vec![(1, 20.0, 16, 0.0)],
            "phase A: 3.95 + sprint 0.1 must consume one food pre-checkpoint; context:\n{}",
            ctx(&ev)
        );
        // Restore food 17 / exhaustion 3.95 (phase A consumed both) and save.
        s.fixture_vitals(&a, 20.0, 17, 0.0, 3.95).await;
        s.tick(1).await;
        save.checkpoint(&s.service).await.expect("checkpoint");
        drop(a);
        s.shutdown().await;
    }
    let (s2, _save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
    let a2 = s2.join("Hunger").await;
    s2.tick(1).await;
    a2.send(out::player_command(a2.entity(), out::START_SPRINTING, 0));
    s2.tick(1).await;
    let p = a2.position();
    step(&s2, &a2, p, true).await;
    let m = a2.mark();
    send_move(&a2, [p[0] + 1.0, p[1], p[2]], true);
    let n = s2.now();
    s2.tick(20).await;
    let ev = a2.events_since(m);
    assert_eq!(
        observed(&ev, n, 20),
        vec![(1, 20.0, 16, 0.0)],
        "phase B: persisted exhaustion 3.95 + sprint 0.1 must consume one food at n+1; context:\n{}",
        ctx(&ev)
    );
    a2.assert_healthy();
    s2.shutdown().await;
}

/// VANILLA: `FoodData.addAdditionalSaveData` stores `foodTickTimer` and
///   `readAdditionalSaveData` restores it (default 0); `FoodData.tick`'s
///   starvation branch (`foodLevel <= 0`) increments `tickTimer` every tick
///   and hits at `>= 80`. A player saved with food 0 and timer 79 must take
///   the 80th tick's hit on the FIRST tick after rejoin (EASY gate
///   `health > 10` passes at 20 HP).
/// PATH: fixture_vitals(food 0) → 78 ticks (timer 79, no hit yet) →
///   checkpoint → restart → rejoin → first doTick.
/// EXPECT: exactly one `minecraft:starve` DamageEvent within 5 ticks of
///   rejoin. A lost timer would delay the hit by ~80 ticks (empty stream).
/// WHY: food.rs `starvation_on_easy_stops_at_ten_health` proves the 80-tick
///   cadence and hit timing within one lifetime; only the save/load hop is
///   new here.
/// DETECTS: foodTickTimer not saved, not loaded, or reset to the 0 default.
/// LIMITS: same save/restart pattern as above; EASY is the dedicated default.
#[tokio::test(start_paused = true)]
async fn food_starvation_timer_persists_across_restart() {
    let dir = TempSaveDir::new("timer");
    {
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        let a = s.join("Starve").await;
        s.fixture_vitals(&a, 20.0, 0, 0.0, 0.0).await;
        let m = a.mark();
        s.tick(78).await;
        let ev = a.events_since(m);
        assert!(
            damage_events(&a, &ev, a.entity()).is_empty(),
            "precondition: the 80-tick starvation timer must not have fired \
             within 78 more ticks of food 0 (timer reaches 79 at the \
             checkpoint); context:\n{}",
            ctx(&ev)
        );
        save.checkpoint(&s.service).await.expect("checkpoint");
        drop(a);
        s.shutdown().await;
    }
    let (s2, _save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
    let a2 = s2.join("Starve").await;
    let m = a2.mark();
    s2.tick(5).await;
    let ev = a2.events_since(m);
    let dmg = damage_events(&a2, &ev, a2.entity());
    assert_eq!(
        dmg.len(),
        1,
        "the persisted foodTickTimer=79 must make the first post-rejoin tick \
         the 80th (one minecraft:starve hit within 5 ticks); got {dmg:?}; \
         context:\n{}",
        ctx(&ev)
    );
    assert_eq!(
        dmg[0].1,
        "minecraft:starve",
        "starvation damage type; context:\n{}",
        ctx(&ev)
    );
    a2.assert_healthy();
    s2.shutdown().await;
}

// ---- G7: NORMAL/HARD starvation rules -------------------------------------

/// Sets food to 0 directly through the vitals fixture (a precondition, not
/// the behaviour under test: the gate below). The food.rs jump bracket is
/// deliberately NOT used: starvation requires food already at 0 for the whole
/// window, which jump exhaustion cannot reach. (An older note here claimed
/// `exhaustion::jump_exhaustion_crosses_threshold` fails red; that row is
/// green — shard-dolfb2v5 — the exclusion rests only on the food-level
/// precondition.)
///
/// PHASE DERIVATION: `fixture_vitals` applies food 0 between ticks and its
/// internal `tick(1)` runs the first `FoodData.tick` with food ≤ 0 →
/// `tickTimer = 1` (FoodData.java:66-74 `++this.tickTimer`); the test's own
/// `tick(1)` before the mark makes it 2, so the 80th consecutive tick — the
/// first hit — lands at `n + 78` (2 + 78 = 80), and every later hit exactly
/// 80 ticks after the previous one (`tickTimer = 0` after each hit).
async fn starve_difficulty_case(
    hp: f32,
    diff_name: &str,
    diff_id: u8,
    window: u64,
    alive: bool,
) -> (Vec<(u64, f32, i32, f32)>, Vec<(u64, String)>, u64) {
    let (s, a) = setup().await;
    s.set_difficulty(&a, diff_name, diff_id).await;
    s.fixture_vitals(&a, hp, 0, 0.0, 0.0).await;
    s.tick(1).await;
    let m = a.mark();
    let n = s.now();
    s.tick(window).await;
    let ev = a.events_since(m);
    let out = (
        observed(&ev, n, window),
        damage_events(&a, &ev, a.entity()),
        n,
    );
    if alive {
        a.assert_healthy();
    }
    out
}

/// VANILLA: `FoodData.tick` starvation gate (FoodData.java:66-74):
///   `player.getHealth() > 10.0F || difficulty == Difficulty.HARD ||
///   player.getHealth() > 1.0F && difficulty == Difficulty.NORMAL`. On NORMAL
///   the clause `health > 1 && NORMAL` keeps damaging below 10 HP (EASY stops
///   at 10 — food.rs `starvation_on_easy_stops_at_ten_health`), from 5 HP
///   down: hits at n+78 (→4) and n+158 (→3) inside 200 ticks.
/// EXPECT: SetHealth [(78, 4.0, 0, 0), (158, 3.0, 0, 0)] and DamageEvents
///   `minecraft:starve` at n+78, n+158.
/// WHY: 1 hit per 80 ticks (timer resets), damage exactly 1.0
///   (`damageSources().starve()`, no difficulty scaling — no causing entity);
///   the phase n+78 is derived in the helper doc.
/// DETECTS: EASY-only starvation on a NORMAL server, wrong floor, wrong
///   interval.
/// LIMITS: requires the SUR-09 SetVitals deadline registration — before the
///   fix, food 0 applied through the `SetVitals` control op never armed the
///   starvation timer/chain (`FoodData.tick` runs every tick regardless of
///   how food hit 0, `ServerPlayer.java:750`, no such distinction); the
///   mutation gate re-verifies this with the registration-removal mutant.
#[tokio::test(start_paused = true)]
async fn normal_starvation_from_five_hits_below_ten() {
    let (got, dmg, n) = starve_difficulty_case(5.0, "normal", 2, 200, true).await;
    assert_eq!(
        got,
        vec![(78, 4.0, 0, 0.0), (158, 3.0, 0, 0.0)],
        "NORMAL starvation SetHealth stream"
    );
    assert_eq!(
        dmg,
        vec![
            (n + 78, "minecraft:starve".to_string()),
            (n + 158, "minecraft:starve".to_string())
        ],
        "NORMAL starvation hits"
    );
}

/// VANILLA: same gate, NORMAL floor: `health > 1.0F && difficulty == NORMAL`
///   is false at exactly 1 HP, so from 2 HP the hit at n+78 (→1) is the last.
/// EXPECT: SetHealth [(78, 1.0, 0, 0)], one DamageEvent at n+78, nothing else
///   in 200 ticks.
/// DETECTS: `>=`/`> 0` instead of `> 1` at the NORMAL floor (an extra hit at
///   n+158 killing the player).
#[tokio::test(start_paused = true)]
async fn normal_starvation_from_two_stops_at_one() {
    let (got, dmg, n) = starve_difficulty_case(2.0, "normal", 2, 200, true).await;
    assert_eq!(got, vec![(78, 1.0, 0, 0.0)], "NORMAL floor stream");
    assert_eq!(
        dmg,
        vec![(n + 78, "minecraft:starve".to_string())],
        "exactly one hit before the 1 HP floor"
    );
}

/// VANILLA: same gate at exactly 1 HP on NORMAL: `1 > 10` false, not HARD,
///   `1 > 1` false → no damage ever (food.rs `starvation_at_one_health_...`
///   covers the EASY case; this pins the NORMAL clause boundary).
/// EXPECT: no SetHealth and no DamageEvent in 200 ticks.
/// DETECTS: NORMAL starvation killing a 1 HP player. Positive trigger for
///   the timer: food has been 0 for the whole window (fixture) and the
///   companion rows above are the positive trigger — under the current
///   SetVitals-arming gap they are red, so this negative is VACUOUS until
///   that fix lands (it passes without any damage path proving itself);
///   do not count it as validated boundary coverage before then.
#[tokio::test(start_paused = true)]
async fn normal_starvation_at_one_health_deals_no_damage() {
    let (got, dmg, _n) = starve_difficulty_case(1.0, "normal", 2, 200, true).await;
    assert!(
        got.is_empty(),
        "no starvation at 1 HP on NORMAL; got {got:?}"
    );
    assert!(dmg.is_empty(), "no DamageEvents expected; got {dmg:?}");
}

/// VANILLA: same gate, HARD clause: `health > 10.0F || difficulty == HARD` is
///   true at EVERY health, so from 12 HP starvation continues below the EASY
///   floor: hits at n+78 (→11), n+158 (→10), n+238 (→9) inside 300 ticks.
/// EXPECT: SetHealth [(78, 11.0, 0, 0), (158, 10.0, 0, 0), (238, 9.0, 0, 0)]
///   and three DamageEvents.
/// WHY: EASY would stop after the hit that reaches 10 (two hits); the third
///   hit at n+238 is the HARD-specific branch. The 4th hit (n+318, →8) falls
///   outside the 300-tick window by design — the window must stay <= 317 or
///   the stream grows a fourth entry the expectation does not carry.
/// DETECTS: HARD treated as EASY/NORMAL (missing `|| HARD` clause), wrong
///   floor.
#[tokio::test(start_paused = true)]
async fn hard_starvation_from_twelve_continues_below_ten() {
    let (got, dmg, n) = starve_difficulty_case(12.0, "hard", 3, 300, true).await;
    assert_eq!(
        got,
        vec![(78, 11.0, 0, 0.0), (158, 10.0, 0, 0.0), (238, 9.0, 0, 0.0)],
        "HARD starvation stream below the EASY floor"
    );
    assert_eq!(
        dmg,
        vec![
            (n + 78, "minecraft:starve".to_string()),
            (n + 158, "minecraft:starve".to_string()),
            (n + 238, "minecraft:starve".to_string())
        ],
        "HARD starvation hits"
    );
}

/// VANILLA: same gate, HARD at the lowest health: `|| HARD` holds even at
///   1 HP (unlike NORMAL's `health > 1`), so from 2 HP the hits at n+78 (→1)
///   and n+158 (→0) kill the player by starvation.
/// EXPECT: exactly two `minecraft:starve` DamageEvents at n+78 and n+158 and
///   final health 0.0 in the 170-tick window (the n+238 timer would fire
///   again on a dead player — outside the window).
/// DETECTS: HARD starvation stopping at 1 HP (NORMAL rule leaking), wrong
///   lethality.
/// LIMITS: the player is DEAD at the end (health 0); `assert_healthy` is
///   omitted following the death-test precedent in `world/protocol_edge.rs`
///   (a dead client stays connected; the world bed-respawn test only
///   re-asserts health after an explicit respawn).
#[tokio::test(start_paused = true)]
async fn hard_starvation_at_two_health_kills() {
    let (got, dmg, n) = starve_difficulty_case(2.0, "hard", 3, 170, false).await;
    assert_eq!(
        dmg,
        vec![
            (n + 78, "minecraft:starve".to_string()),
            (n + 158, "minecraft:starve".to_string())
        ],
        "HARD starvation must kill from 2 HP"
    );
    assert_eq!(
        got.last().map(|x| x.1),
        Some(0.0),
        "final health must be 0.0; stream: {got:?}"
    );
}

// ---- G8: swim / underwater-walking exhaustion ------------------------------

/// Bracket driver, identical shape to `exhaustion::bracket`: food 17 /
/// saturation 0, pre-set exhaustion `exh`, then `action`; the vanilla amount
/// must cross the strict `> 4.0` threshold from `hi` and not from `lo`.
async fn bracket(
    exh: f32,
    setup_extra: impl AsyncFnOnce(&Server, &Client),
    action: impl AsyncFnOnce(&Server, &Client) -> u64,
) -> (Vec<(u64, f32, i32, f32)>, String) {
    let (s, a) = setup().await;
    setup_extra(&s, &a).await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, exh).await;
    s.tick(1).await;
    let m = a.mark();
    let n = action(&s, &a).await;
    s.tick(30).await;
    let ev = a.events_since(m);
    a.assert_healthy();
    (observed(&ev, n, 30), ctx(&ev))
}
fn crossed() -> Vec<(u64, f32, i32, f32)> {
    vec![(1, 20.0, 16, 0.0)]
}
fn bracket_ok(amount: f32, hi: f32, lo: f32) {
    assert!(
        hi + amount > 4.0 && lo + amount <= 4.0,
        "bracket ({lo}, {hi}) does not straddle 4.0 for {amount}"
    );
}

/// One on-ground horizontal move of `dx` blocks (after an on-ground packet).
async fn ground_move(s: &Server, a: &Client, dx: f64) -> u64 {
    let p = a.position();
    step(s, a, p, true).await;
    send_move(a, [p[0] + dx, p[1], p[2]], true);
    let n = s.now();
    s.tick(1).await;
    n
}

/// Swim setup: water at the feet block AND at eye height (65.62 → block
/// [0,65,0]), plus the destination column ([1,64,0]/[1,65,0]) so the fluid
/// state also holds after the 1 m move (exhaustion.rs's water tests place
/// both columns for the same reason), then START_SPRINTING so
///   `Entity.updateSwimming` (baseTick) sets the SWIMMING shared flag
///   (`isSprinting && isUnderWater && !isPassenger`, feet fluid water).
async fn swim_setup(s: &Server, a: &Client) {
    s.fixture_block([0, 64, 0], "water", &[("level", "0")])
        .await;
    s.fixture_block([0, 65, 0], "water", &[("level", "0")])
        .await;
    s.fixture_block([1, 64, 0], "water", &[("level", "0")])
        .await;
    s.fixture_block([1, 65, 0], "water", &[("level", "0")])
        .await;
    s.tick(3).await;
    a.send(out::player_command(a.entity(), out::START_SPRINTING, 0));
    s.tick(1).await;
    let p = a.position();
    step(s, a, p, true).await;
    s.tick(3).await;
}

/// Underwater-walking setup: water ONLY at eye height (feet blocks stay air)
///   for both the source and destination column, no sprint → `updateSwimming`
///   never sets the flag; the player stands on-ground with eyes in water.
async fn eye_in_water_setup(s: &Server, a: &Client) {
    s.fixture_block([0, 65, 0], "water", &[("level", "0")])
        .await;
    s.fixture_block([1, 65, 0], "water", &[("level", "0")])
        .await;
    s.tick(3).await;
    let p = a.position();
    step(s, a, p, true).await;
    s.tick(3).await;
}

/// VANILLA: `ServerPlayer.checkMovementStatistics` (ServerPlayer.java:1624):
///   the FIRST branch `isSwimming()` →
///   `causeFoodExhaustion(0.01F * cm * 0.01F)` with
///   `cm = round(sqrt(dx²+dy²+dz²) * 100)` (3-D distance, stat SWIM_ONE_CM).
///   The SWIMMING shared flag is set server-side by `Entity.updateSwimming`
///   each baseTick when sprinting with eyes under water and feet in water.
///   3.995 + 0.01 = 4.005 > 4.0 consumes one food on the next FoodData.tick.
/// EXPECT: SetHealth (20, 16, 0) at n+1 after a 1 m swim move.
/// DETECTS: swimming exhaustion missing, treated as walking (0.0), or charged
///   at the sprint rate (0.1/m).
/// LIMITS: exhaustion.rs `in_water_one_metre_exhaustion_crosses_threshold`
///   covers the `isInWater()` branch (feet in water, eyes out); this pins the
///   distinct `isSwimming()` branch. Water spreads (source at y=65 falls and
///   flows), matching exhaustion.rs's water fixtures.
#[tokio::test(start_paused = true)]
async fn swimming_one_metre_exhaustion_crosses_threshold() {
    let cost = 0.01f32 * 100.0f32 * 0.01f32;
    bracket_ok(cost, 3.995, 3.985);
    let (got, c) = bracket(3.995, swim_setup, async |s, a| ground_move(s, a, 1.0).await).await;
    assert_eq!(got, crossed(), "{c}");
}

/// VANILLA: same branch, control: 3.985 + 0.01 = 3.995 is NOT > 4.0.
/// EXPECT: no SetHealth within 30 ticks of the swim move.
/// DETECTS: swimming exhaustion above 0.01/m.
#[tokio::test(start_paused = true)]
async fn swimming_one_metre_exhaustion_control_below_threshold() {
    let (got, c) = bracket(3.985, swim_setup, async |s, a| ground_move(s, a, 1.0).await).await;
    assert_eq!(got, vec![], "{c}");
}

/// VANILLA: `checkMovementStatistics` second branch: not swimming but
///   `isEyeInFluid(FluidTags.WATER)` → `causeFoodExhaustion(0.01F * cm *
///   0.01F)` (stat WALK_UNDER_WATER_ONE_CM), 3-D distance. Eyes at y≈65.62 in
///   the water block [0,65,0], standing on-ground, not sprinting. 3.995 +
///   0.01 > 4.0.
/// EXPECT: SetHealth (20, 16, 0) at n+1 after a 1 m move.
/// DETECTS: underwater-walking exhaustion missing or charged at the sprint
///   rate.
/// LIMITS: the falling water may also make the feet block water (the
///   `isInWater()` branch costs the same 0.01/m, so the asserted amount is
///   robust either way); exhaustion.rs covers neither branch for the
///   eyes-in-water case.
#[tokio::test(start_paused = true)]
async fn underwater_walking_one_metre_exhaustion_crosses_threshold() {
    let cost = 0.01f32 * 100.0f32 * 0.01f32;
    bracket_ok(cost, 3.995, 3.985);
    let (got, c) = bracket(3.995, eye_in_water_setup, async |s, a| {
        ground_move(s, a, 1.0).await
    })
    .await;
    assert_eq!(got, crossed(), "{c}");
}

/// VANILLA: same branch, control: 3.985 + 0.01 = 3.995.
/// EXPECT: no SetHealth within 30 ticks.
/// DETECTS: underwater-walking exhaustion above 0.01/m.
#[tokio::test(start_paused = true)]
async fn underwater_walking_one_metre_exhaustion_control_below_threshold() {
    let (got, c) = bracket(3.985, eye_in_water_setup, async |s, a| {
        ground_move(s, a, 1.0).await
    })
    .await;
    assert_eq!(got, vec![], "{c}");
}

// ---- G9: move-path starvation sync ordering (F1b follow-up) ---------------

/// Drives the contrived F1b subcase state and returns `(server, client, n)`
/// with `n` the current virtual tick: food already 0 with the starvation
/// timer at 79, saturation 0.5 (the doTick compare's saturation-zero flag
/// recorded FALSE by the fixture's own health packet — the drain's
/// sat 0.5 → 0 must FLIP it for `food_sync` to emit) and exhaustion 4.05.
///
/// PHASE DERIVATION: `fixture_vitals(food 0, sat 0.5, exh 4.0)` applies
/// the state and its internal `tick(1)` runs the first chain
/// `FoodData.tick` with food ≤ 0 → `tickTimer = 1` (`FoodData.java:66-74`);
/// the fixture's exhaustion stays ≤ 4.0 (the `food.rs` `jump_case` clamp
/// precedent) so that tick cannot drain; the test's own `tick(78)` brings
/// the timer to 79 (the same derivation
/// `food_starvation_timer_persists_across_restart` relies on: after
/// fixture + 78 ticks the 80th tick has NOT happened). The precondition
/// assert below proves no hit fired. `with_game` (documented escape
/// hatch) then raises exhaustion to 4.05 with NO tick in between:
/// `fixture_vitals` cannot set it directly because the fixture's internal
/// `tick(1)` would run a chain `FoodData.tick` that drains the >4.0 chunk
/// (sat 0.5 → 0) and takes the timer 79 → 80, firing the starve damage
/// through the correctly-ordered chain branch before the trigger packet
/// exists. With the clock frozen (`settle`) the chain deadline sits at
/// the next boundary, so nothing consumes the state before the trigger.
async fn starve_subcase_setup() -> (Server, Client, u64) {
    let (s, a) = setup().await;
    s.fixture_vitals(&a, 20.0, 0, 0.5, 4.0).await;
    let m = a.mark();
    s.tick(78).await;
    let ev = a.events_since(m);
    assert!(
        damage_events(&a, &ev, a.entity()).is_empty(),
        "precondition: the 80-tick starvation timer must not have fired \
         within 78 ticks of food 0 (timer reaches 79 here); context:\n{}",
        ctx(&ev)
    );
    s.with_game(&a, |g| {
        g.exhaustion = 4.05;
    })
    .await;
    s.settle().await;
    let n = s.now();
    (s, a, n)
}

/// VANILLA: `ServerPlayer.doTick` runs `foodData.tick(this)`
/// (ServerPlayer.java:750) BEFORE the SetHealth compare/send
/// (ServerPlayer.java:774-779), and `FoodData.tick` applies the starvation
/// damage INSIDE the tick (`FoodData.java:66-74`: `tickTimer >= 80` →
/// `player.hurtServer(level, player.damageSources().starve(), 1.0F)`). The
/// exhaustion-drain half (`FoodData.java:39-46`, strict `> 4.0`,
/// saturation first) runs in the SAME call, before the starvation branch.
/// Contrived subcase: food 0, timer 79, sat 0.5, exhaustion 4.05. The
/// trigger packet's jump hook (`ServerPlayer.jumpFromGround` →
/// `causeFoodExhaustion(0.05F)`, rising ground departure) arms the
/// move-path `FoodData.tick`; that single call drains sat 0.5 → 0 AND
/// takes the timer 79 → 80 → starve 1.0 (EASY gate `health > 10.0F` at
/// 20 HP — the first clause of FoodData.java:69 holds at any difficulty).
/// Vanilla's one doTick compare then sends exactly ONE SetHealth carrying
/// the POST-damage vitals (19.0, 0, 0.0); a pre-damage (20.0, 0, 0.0) is
/// never produced. The saturation flip is load-bearing: the fixture's own
/// health packet records `lastFoodSaturationZero = false` (sat 0.5), so
/// the drain's sat 0.5 → 0 flips the compare's third clause
/// (`ServerPlayer.java:774`) and `food_sync` MUST emit — exactly the
/// delta the move path leaks pre-damage.
/// PATH: move packet → `pose_survival` jump hook → `add_exhaustion` →
///   move-path `food_tick` (starve 1.0) → async `survival_damage` → the
///   damage path's own SetHealth (post-damage vitals).
/// EXPECT: SetHealth stream in (n, n+6] = exactly one packet
///   (19.0, 0, 0.0); exactly one `minecraft:starve` DamageEvent; no
///   (20.0, 0, 0.0) anywhere in the window.
/// WHY: doTick ordering — the damage precedes the vitals sync within one
///   tick, so the pre-damage packet is the extra packet the single
///   doTick compare never emits.
/// DETECTS: the move path building/sending its `food_sync` BEFORE the
///   async starve damage is applied (the recorded F1b ordering
///   asymmetry): an extra pre-damage (20.0, 0, 0.0) followed by
///   (19.0, 0, 0.0).
/// LIMITS: the post-damage packet's tick phase is the async damage-path
///   delivery (the documented L4 residual class: the async task split
///   cannot guarantee vanilla's packets-before-doTick phase; the control
///   row pins the same state through the correctly-ordered chain branch).
///   Two precondition manipulations are REQUIRED for determinism (both
///   documented in the body): the on-ground packet first (the jump hook
///   reads the PREVIOUS packet's ground state, `setOnGroundWithMovement`)
///   and the chain-deadline push past the delivery boundary (the L4
///   same-clock wake would otherwise let the chain branch consume the
///   subcase first and the move path never runs — observed vacuous
///   passes 2/2 before the push). Residual (SUR-13 row + the lib.rs fix
///   comment): a blocked starve hit (full absorption, `item_active=false`)
///   while a food delta exists defers the delta one tick to the re-armed
///   chain `food_sync` — self-healing, vs vanilla's same-tick send; a
///   contrived corner with no fixture here.
#[tokio::test(start_paused = true)]
async fn move_path_starvation_emits_single_post_damage_sync() {
    let (s, a, _n) = starve_subcase_setup().await;
    // Push the chain deadline TWO boundaries (100 ms) past the delivery
    // boundary: the step packet below consumes the tick at +1, the jump
    // packet is delivered at +2, and the chain (re-registered from the
    // pushed deadline) can only fire at +3 — inside the observation
    // window, where the subcase state (timer reset at the hit, exhaustion
    // 0.10 ≤ 4.0) produces nothing. Without the push the chain pass at
    // the delivery boundary races the packet (observed chain-first 2/2,
    // vacuous); the push is a precondition phase shift, not a behaviour
    // stand-in: the chain still ticks every boundary.
    s.with_game(&a, |g| {
        if let Some(t) = g.food_tick_at {
            g.food_tick_at = Some(t + std::time::Duration::from_millis(100));
        }
    })
    .await;
    // On-ground packet first: the jump hook fires only on a rising
    // departure whose PREVIOUS packet reported ground (`ground_before` =
    // `motion_ground`, `setOnGroundWithMovement`); its tick consumes the
    // +1 boundary (chain pass there skips: deadline pushed).
    let p = a.position();
    step(&s, &a, p, true).await;
    let m = a.mark();
    let n = s.now();
    // Rising departure from the ground: the jump hook adds 0.05
    // exhaustion and arms the move-path FoodData.tick at the +2 boundary.
    send_move(&a, [p[0], p[1] + 0.41999998688697815, p[2]], false);
    s.tick(6).await;
    let ev = a.events_since(m);
    assert_eq!(
        observed(&ev, n, 6),
        vec![(1, 19.0, 0, 0.0)],
        "move-path starvation must emit exactly the post-damage SetHealth \
         (one packet), never a pre-damage (20.0, 0, 0.0); context:\n{}",
        ctx(&ev)
    );
    let dmg = damage_events(&a, &ev, a.entity());
    assert_eq!(
        dmg.len(),
        1,
        "exactly one starve hit for the subcase; context:\n{}",
        ctx(&ev)
    );
    assert_eq!(dmg[0].1, "minecraft:starve", "starvation damage type");
    a.assert_healthy();
}

/// Control for `move_path_starvation_emits_single_post_damage_sync`: the
/// SAME contrived subcase state (food 0, timer 79, sat 0.5 with the
/// last-sent saturation-zero flag FALSE, exhaustion 4.05) driven through
/// the CHAIN food tick instead of a move packet — no jump, no move packet,
/// no deadline push: `starve_subcase_setup` ends settled with the chain
/// deadline at the next boundary, so the first tick after the mark is the
/// chain's own `FoodData.tick`.
/// VANILLA: `ServerPlayer.doTick` runs `foodData.tick(this)`
/// (ServerPlayer.java:750) BEFORE the single SetHealth compare/send
/// (ServerPlayer.java:774-779). The chain tick takes the exhaustion drain
/// FIRST (`FoodData.java:39-46`: strict `> 4.0` → `-= 4.0`, one food unit
/// saturation-first — sat 0.5 → `max(0.5 − 1, 0)` = 0, flipping the
/// compare's saturation-zero clause), THEN the starvation branch
/// (`FoodData.java:66-74`: `tickTimer` 79 → 80 → gate `health > 10.0F` at
/// 20 HP → `hurtServer(starve, 1.0F)` → health 19, timer reset in the same
/// tick). The one doTick compare then sees health 19 ≠ last-sent 20 and
/// emits exactly ONE SetHealth carrying the POST-damage vitals
/// (19.0, 0, 0.0); a pre-damage (20.0, 0, 0.0) is never produced.
/// PATH: chain deadline at the first boundary → `FoodData.tick` (drain
///   flips sat 0.5 → 0; timer 80 → starve 1.0 applied INSIDE the tick) →
///   the damage path's own SetHealth (post-damage vitals).
/// EXPECT: SetHealth stream in (n, n+6] = exactly one packet
///   (19.0, 0, 0.0) at k=1; exactly one `minecraft:starve` DamageEvent.
/// WHY: doTick ordering — damage precedes the vitals sync within one
///   tick; the chain branch's sync is the correctly-ordered counterpart
///   the move path must match (the move-path row's defect class).
/// DETECTS: a chain-path regression that syncs pre-damage vitals or emits
///   the extra pre-damage packet — this row is the mutation control
///   (41xfm74s M5) for the move-path row's ordering assertion.
/// LIMITS: k=1 is the chain-delivery phase (deadline at the settled next
///   boundary; `observed` counts ticks after the mark). Residual (SUR-13
///   row + the lib.rs fix comment): a blocked starve hit (full
///   absorption, `item_active=false`) while a food delta exists defers
///   the delta one tick to the re-armed chain `food_sync` — self-healing,
///   vs vanilla's same-tick send; a contrived corner with no fixture
///   here.
#[tokio::test(start_paused = true)]
async fn chain_starvation_sat_flip_syncs_post_damage() {
    let (s, a, n) = starve_subcase_setup().await;
    let m = a.mark();
    // No push, no packets: the settled chain deadline sits at the next
    // boundary, so the chain consumes the subcase alone at k=1.
    s.tick(6).await;
    let ev = a.events_since(m);
    assert_eq!(
        observed(&ev, n, 6),
        vec![(1, 19.0, 0, 0.0)],
        "chain-driven starvation sync must carry the post-damage vitals \
         (one packet), never a pre-damage (20.0, 0, 0.0); context:\n{}",
        ctx(&ev)
    );
    let dmg = damage_events(&a, &ev, a.entity());
    assert_eq!(
        dmg.len(),
        1,
        "exactly one starve hit for the subcase; context:\n{}",
        ctx(&ev)
    );
    assert_eq!(dmg[0].1, "minecraft:starve", "starvation damage type");
    a.assert_healthy();
}
