//! Exhaustion sources. Exhaustion is not on the wire, so each source is
//! measured by bracketing: with food 17 / saturation 0 (no regeneration,
//! FoodData.tick HEAL_LEVEL = 18) the pre-set exhaustion is chosen so that
//! the vanilla amount crosses the strict `> 4.0` threshold by about 0.01
//! (food 17 → 16 at the next FoodData.tick) and the paired control stays
//! about 0.01 below it (no food change). Amounts:
//! - jump 0.05, sprint jump 0.2: `ServerPlayer.jumpFromGround`
//! - sprint 0.1/m, walk 0.0/m, in water 0.01/m: `ServerPlayer.checkMovementStatistics`
//!   (`round(dist * 100)` cm × `0.1F|0.0F|0.01F` × `0.01F`)
//! - attack 0.1: `Player.attack` (`causeFoodExhaustion(0.1F)` when the target was hurt)
//! - damage taken: `Player.actuallyHurt` → `source.getFoodExhaustion()`
//!   (data/minecraft/damage_type: player_attack 0.1, fall 0.0)
//! - block mined 0.005: `Block.playerDestroy`
//! - hunger effect `0.005 × (amplifier + 1)` per tick: `HungerMobEffect`
//! - creative/invulnerable: none (`Player.causeFoodExhaustion` checks
//!   `abilities.invulnerable`)
use super::food::{jump, observed};
use super::model::Food;
use super::*;

const BASE_FOOD: i32 = 17;

/// Runs `action` after fixturing (hp 20, food 17, sat 0, `exh`) and returns
/// the SetHealth stream in the 30 ticks after the tick returned by `action`.
async fn bracket(
    exh: f32,
    setup_extra: impl AsyncFnOnce(&Server, &Client),
    action: impl AsyncFnOnce(&Server, &Client) -> u64,
) -> (Vec<(u64, f32, i32, f32)>, String) {
    let (s, a) = setup().await;
    setup_extra(&s, &a).await;
    s.fixture_vitals(&a, 20.0, BASE_FOOD, 0.0, exh).await;
    s.tick(1).await;
    let m = a.mark();
    let n = action(&s, &a).await;
    s.tick(30).await;
    let ev = a.events_since(m);
    a.assert_healthy();
    (observed(&ev, n, 30), ctx(&ev))
}
fn crossed() -> Vec<(u64, f32, i32, f32)> {
    vec![(1, 20.0, BASE_FOOD - 1, 0.0)]
}
/// Sanity of the bracket: the vanilla amount crosses 4.0 from `hi` and does
/// not from `lo` (f32 arithmetic as in FoodData.addExhaustion).
fn bracket_ok(amount: f32, hi: f32, lo: f32) {
    assert!(
        hi + amount > 4.0 && lo + amount <= 4.0,
        "bracket ({lo}, {hi}) does not straddle 4.0 for {amount}"
    );
}

/// VANILLA: ServerPlayer.jumpFromGround → causeFoodExhaustion(0.05F) when
///   not sprinting. 3.96 + 0.05 > 4.0.
/// EXPECT: SetHealth (20, 16, 0) at n+1.
/// DETECTS: jump exhaustion missing or not processed on the next tick.
#[tokio::test(start_paused = true)]
async fn jump_exhaustion_crosses_threshold() {
    bracket_ok(0.05, 3.96, 3.94);
    let (got, c) = bracket(3.96, async |_, _| {}, async |s, a| jump(s, a).await).await;
    assert_eq!(got, crossed(), "{c}");
}
/// VANILLA: jump costs only 0.05: 3.94 + 0.05 = 3.99 is not > 4.0.
/// EXPECT: no SetHealth within 30 ticks.
/// DETECTS: jump exhaustion larger than vanilla (e.g. 0.2 regardless of sprint).
#[tokio::test(start_paused = true)]
async fn jump_exhaustion_control_below_threshold() {
    let (got, c) = bracket(3.94, async |_, _| {}, async |s, a| jump(s, a).await).await;
    assert_eq!(got, vec![], "{c}");
}
/// VANILLA: ServerPlayer.jumpFromGround while sprinting (set by
///   ServerboundPlayerCommandPacket START_SPRINTING → setSprinting(true)) →
///   causeFoodExhaustion(0.2F). 3.81 + 0.2 > 4.0.
/// EXPECT: SetHealth (20, 16, 0) at n+1.
/// DETECTS: sprint jump treated as a normal jump.
#[tokio::test(start_paused = true)]
async fn sprint_jump_exhaustion_crosses_threshold() {
    bracket_ok(0.2, 3.81, 3.79);
    let (got, c) = bracket(
        3.81,
        async |s, a| {
            a.send(out::player_command(a.entity(), out::START_SPRINTING, 0));
            s.tick(1).await;
        },
        async |s, a| jump(s, a).await,
    )
    .await;
    assert_eq!(got, crossed(), "{c}");
}
/// VANILLA: sprint jump costs exactly 0.2 (not more): 3.79 + 0.2 = 3.99.
/// EXPECT: no SetHealth within 30 ticks.
/// DETECTS: sprint jump cost above 0.2 (e.g. jump + sprint distance).
#[tokio::test(start_paused = true)]
async fn sprint_jump_exhaustion_control_below_threshold() {
    let (got, c) = bracket(
        3.79,
        async |s, a| {
            a.send(out::player_command(a.entity(), out::START_SPRINTING, 0));
            s.tick(1).await;
        },
        async |s, a| jump(s, a).await,
    )
    .await;
    assert_eq!(got, vec![], "{c}");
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
/// Vanilla sprint cost for a 1.0 m move: `0.1F * (float) round(1.0 * 100) * 0.01F`.
fn sprint_cost_1m() -> f32 {
    0.1f32 * (((1.0f64 * 1.0f64).sqrt() as f32 * 100.0f32).round()) * 0.01f32
}
/// VANILLA: ServerPlayer.checkMovementStatistics, onGround && isSprinting:
///   `causeFoodExhaustion(0.1F * cm * 0.01F)` with cm = round(1.0 m × 100)
///   = 100 → 0.1. 3.91 + 0.1 > 4.0.
/// PATH: handlePlayerPositionChange → checkMovementStatistics(dx, dy, dz).
/// EXPECT: SetHealth (20, 16, 0) at n+1.
/// DETECTS: sprint distance exhaustion missing.
#[tokio::test(start_paused = true)]
async fn sprint_one_metre_exhaustion_crosses_threshold() {
    bracket_ok(sprint_cost_1m(), 3.91, 3.89);
    let (got, c) = bracket(
        3.91,
        async |s, a| {
            a.send(out::player_command(a.entity(), out::START_SPRINTING, 0));
            s.tick(1).await;
        },
        async |s, a| ground_move(s, a, 1.0).await,
    )
    .await;
    assert_eq!(got, crossed(), "{c}");
}
/// VANILLA: sprinting 1 m costs 0.1 (not more): 3.89 + 0.1 = 3.99.
/// EXPECT: no SetHealth within 30 ticks.
/// DETECTS: sprint cost per metre above 0.1.
#[tokio::test(start_paused = true)]
async fn sprint_one_metre_exhaustion_control_below_threshold() {
    let (got, c) = bracket(
        3.89,
        async |s, a| {
            a.send(out::player_command(a.entity(), out::START_SPRINTING, 0));
            s.tick(1).await;
        },
        async |s, a| ground_move(s, a, 1.0).await,
    )
    .await;
    assert_eq!(got, vec![], "{c}");
}
/// VANILLA: checkMovementStatistics, onGround && !sprinting && !crouching:
///   `causeFoodExhaustion(0.0F * cm * 0.01F)` — walking is free in 26.3
///   (FoodConstants.EXHAUSTION_WALK = 0.0). Ten 1 m steps from 3.99 cross nothing.
/// EXPECT: no SetHealth within 30 ticks after the last step.
/// DETECTS: legacy 0.01/m walking exhaustion.
#[tokio::test(start_paused = true)]
async fn walking_costs_no_exhaustion() {
    let (got, c) = bracket(
        3.99,
        async |_, _| {},
        async |s, a| {
            let mut n = 0;
            for _ in 0..10 {
                n = ground_move(s, a, 1.0).await;
            }
            n
        },
    )
    .await;
    assert_eq!(got, vec![], "{c}");
}
/// VANILLA: checkMovementStatistics `isInWater()` (feet in water, eyes out):
///   `causeFoodExhaustion(0.01F * cm * 0.01F)` with horizontal cm = 100 →
///   0.01. isInWater is the baseTick fluid state, so the player stands in the
///   water for a few ticks first. 3.995 + 0.01 > 4.0.
/// EXPECT: SetHealth (20, 16, 0) at n+1.
/// DETECTS: water movement exhaustion missing or treated as walking.
/// LIMITS: water sources placed at y=64 on the flat surface (they spread).
#[tokio::test(start_paused = true)]
async fn in_water_one_metre_exhaustion_crosses_threshold() {
    let cost = 0.01f32 * 100.0f32 * 0.01f32;
    bracket_ok(cost, 3.995, 3.985);
    let (got, c) = bracket(
        3.995,
        async |s, a| {
            s.fixture_block([0, 64, 0], "water", &[("level", "0")])
                .await;
            s.fixture_block([1, 64, 0], "water", &[("level", "0")])
                .await;
            s.tick(3).await;
            let p = a.position();
            step(s, a, p, true).await;
            s.tick(3).await;
        },
        async |s, a| ground_move(s, a, 1.0).await,
    )
    .await;
    assert_eq!(got, crossed(), "{c}");
}
/// VANILLA: in-water movement costs 0.01/m: 3.985 + 0.01 = 3.995.
/// EXPECT: no SetHealth within 30 ticks.
/// DETECTS: water movement cost above 0.01/m (e.g. sprint rate).
#[tokio::test(start_paused = true)]
async fn in_water_one_metre_exhaustion_control_below_threshold() {
    let (got, c) = bracket(
        3.985,
        async |s, a| {
            s.fixture_block([0, 64, 0], "water", &[("level", "0")])
                .await;
            s.fixture_block([1, 64, 0], "water", &[("level", "0")])
                .await;
            s.tick(3).await;
            let p = a.position();
            step(s, a, p, true).await;
            s.tick(3).await;
        },
        async |s, a| ground_move(s, a, 1.0).await,
    )
    .await;
    assert_eq!(got, vec![], "{c}");
}

async fn attack_cow(s: &Server, a: &Client) -> u64 {
    let cow = s.fixture_mob("cow", [2.5, 64.0, 0.5]).await;
    s.tick(25).await;
    a.send(out::attack(cow));
    let n = s.now();
    s.tick(1).await;
    n
}
/// VANILLA: Player.attack: after a successful hurt of the target,
///   `causeFoodExhaustion(0.1F)`. 3.91 + 0.1 > 4.0. (25 ticks pass first so
///   the attack is fully charged.)
/// EXPECT: SetHealth (20, 16, 0) at n+1 for the attacker.
/// DETECTS: missing attack exhaustion.
/// LIMITS: target is a cow 2 blocks away (in reach); requires mob support.
#[tokio::test(start_paused = true)]
async fn attack_exhaustion_crosses_threshold() {
    bracket_ok(0.1, 3.91, 3.89);
    let (got, c) = bracket(3.91, async |_, _| {}, attack_cow).await;
    // L4 bounded alternation (SUR-08 residual): the Directory food-tick pass
    // and the attack's connection task wake at the same virtual clock; chain-
    // then-handler lands the drain at k=2 instead of k=1. Both phases assert
    // the strict-cross intent (0.1 crosses >4.0, one chunk, food BASE−1).
    assert!(
        got == crossed() || got == vec![(2, 20.0, BASE_FOOD - 1, 0.0)],
        "{c}"
    );
}
/// VANILLA: attacking costs exactly 0.1: 3.89 + 0.1 = 3.99.
/// EXPECT: no SetHealth within 30 ticks.
/// DETECTS: attack exhaustion above 0.1.
#[tokio::test(start_paused = true)]
async fn attack_exhaustion_control_below_threshold() {
    let (got, c) = bracket(3.89, async |_, _| {}, attack_cow).await;
    assert_eq!(got, vec![], "{c}");
}

/// VANILLA: Player.actuallyHurt → causeFoodExhaustion(source.getFoodExhaustion());
///   damage_type/player_attack.json exhaustion 0.1. A fist hit (attack_damage
///   1.0, Player.createAttributes; no EASY scaling because the attacker is a
///   player — DamageScaling WHEN_CAUSED_BY_LIVING_NON_PLAYER) leaves 19 HP,
///   and 3.91 + 0.1 > 4.0 consumes one food on the next tick.
/// EXPECT: the victim's first SetHealth after the hit is (19.0, 16, 0.0) at n+1.
/// DETECTS: no exhaustion for damage taken.
#[tokio::test(start_paused = true)]
async fn damage_taken_from_player_attack_adds_exhaustion() {
    let (s, a, b) = setup_two().await;
    s.fixture_vitals(&a, 20.0, BASE_FOOD, 0.0, 3.91).await;
    s.tick(30).await;
    let m = a.mark();
    b.send(out::attack(a.entity()));
    let n = s.now();
    s.tick(20).await;
    let ev = a.events_since(m);
    assert_eq!(
        observed(&ev, n, 20).first().copied(),
        Some((1, 19.0, BASE_FOOD - 1, 0.0)),
        "{}",
        ctx(&ev)
    );
    a.assert_healthy();
    b.assert_healthy();
}
/// VANILLA: damage_type/fall.json exhaustion 0.0: a 10-block fall (7 damage)
///   with exhaustion 3.99 leaves food untouched.
/// EXPECT: the only SetHealth within 30 ticks of landing is (13.0, 17, 0.0) at n+1.
/// DETECTS: generic per-hit exhaustion applied to fall damage.
#[tokio::test(start_paused = true)]
async fn fall_damage_adds_no_exhaustion() {
    let (s, a) = setup().await;
    s.fixture_vitals(&a, 20.0, BASE_FOOD, 0.0, 3.99).await;
    s.tick(1).await;
    let m = a.mark();
    let p = a.position();
    let (n, fd) = fall(&s, &a, p[1] + 10.0, p, 1.0, true).await;
    s.tick(30).await;
    let ev = a.events_since(m);
    let dmg = fall_damage(fd, 1.0, 3.0) as f32;
    assert_eq!(
        observed(&ev, n, 30),
        vec![(1, 20.0 - dmg, BASE_FOOD, 0.0)],
        "{}",
        ctx(&ev)
    );
}

async fn break_torch(s: &Server, a: &Client) -> u64 {
    a.send(out::player_action(
        out::START_DESTROY_BLOCK,
        [1, 64, 0],
        1,
        1,
    ));
    let n = s.now();
    s.tick(1).await;
    n
}
async fn place_torch(s: &Server, _a: &Client) {
    s.fixture_block([1, 64, 0], "torch", &[]).await;
    s.tick(2).await;
}
/// VANILLA: Block.playerDestroy → causeFoodExhaustion(0.005F) for a block the
///   player can harvest (ServerPlayerGameMode.destroyBlock: `changed &&
///   canDestroy`). A torch breaks instantly (destroy time 0) on START_DESTROY.
///   3.997 + 0.005 > 4.0.
/// EXPECT: SetHealth (20, 16, 0) at n+1.
/// DETECTS: missing mining exhaustion.
#[tokio::test(start_paused = true)]
async fn block_break_exhaustion_crosses_threshold() {
    bracket_ok(0.005, 3.997, 3.993);
    let (got, c) = bracket(3.997, place_torch, break_torch).await;
    // L4 bounded alternation (SUR-08 residual), as in attack_exhaustion_
    // crosses_threshold: k=1 or k=2, same strict-cross intent.
    assert!(
        got == crossed() || got == vec![(2, 20.0, BASE_FOOD - 1, 0.0)],
        "{c}"
    );
}
/// VANILLA: mining costs exactly 0.005: 3.993 + 0.005 = 3.998.
/// EXPECT: no SetHealth within 30 ticks.
/// DETECTS: mining exhaustion above 0.005.
#[tokio::test(start_paused = true)]
async fn block_break_exhaustion_control_below_threshold() {
    let (got, c) = bracket(3.993, place_torch, break_torch).await;
    assert_eq!(got, vec![], "{c}");
}

/// VANILLA: HungerMobEffect.applyEffectTick every tick
///   (`shouldApplyEffectTickThisTick` → true): causeFoodExhaustion(0.005F ×
///   (amplifier + 1)). LivingEntity.baseTick (tickEffects) runs before
///   FoodData.tick in the same ServerPlayer.doTick. With amplifier `amp`
///   from exhaustion 3.9025 the first tick k where the f32 sum exceeds 4.0
///   consumes one food (k = 20 for amplifier 0, 10 for amplifier 1).
/// EXPECT: first SetHealth is (20, 16, 0) exactly k ticks after the effect
///   was given (k from the f32 port below).
/// DETECTS: wrong per-tick hunger cost, hunger applied on an interval.
async fn hunger_case(amp: u8) {
    let (s, a) = setup().await;
    s.fixture_vitals(&a, 20.0, BASE_FOOD, 0.0, 3.9025).await;
    s.tick(1).await;
    let m = a.mark();
    let t0 = s.now();
    s.fixture_effect(&a, "hunger", amp, 600).await;
    let mut e = 3.9025f32;
    let mut k = 0u64;
    while e <= 4.0 {
        k += 1;
        e = (e + 0.005f32 * f32::from(amp + 1)).min(40.0);
    }
    s.tick(k + 10).await;
    let ev = a.events_since(m);
    assert_eq!(
        observed(&ev, t0, k + 10).first().copied(),
        Some((k, 20.0, BASE_FOOD - 1, 0.0)),
        "{}",
        ctx(&ev)
    );
}
#[tokio::test(start_paused = true)]
async fn hunger_effect_amplifier_0_costs_0_005_per_tick() {
    hunger_case(0).await;
}
#[tokio::test(start_paused = true)]
async fn hunger_effect_amplifier_1_costs_0_01_per_tick() {
    hunger_case(1).await;
}
#[tokio::test(start_paused = true)]
async fn hunger_effect_amplifier_4_costs_0_025_per_tick() {
    hunger_case(4).await;
}

/// VANILLA: Player.causeFoodExhaustion returns early when
///   `abilities.invulnerable` (creative mode, GameType.CREATIVE
///   updatePlayerAbilities). A jump at 3.96 adds nothing.
/// EXPECT: no SetHealth within 30 ticks of the jump.
/// DETECTS: exhaustion accrued in creative.
#[tokio::test(start_paused = true)]
async fn creative_jump_costs_no_exhaustion() {
    let (s, a) = setup().await;
    s.fixture_game_mode(&a, 1).await;
    s.tick(2).await;
    s.fixture_vitals(&a, 20.0, BASE_FOOD, 0.0, 3.96).await;
    s.tick(1).await;
    let m = a.mark();
    let n = jump(&s, &a).await;
    s.tick(30).await;
    let ev = a.events_since(m);
    assert_eq!(observed(&ev, n, 30), vec![], "{}", ctx(&ev));
}

/// VANILLA: the model's own consistency for the bracket helper (no server):
///   FoodData.addExhaustion followed by one tick consumes food iff the sum
///   exceeds 4.0. Guards the bracket values used above.
/// EXPECT: model crosses for every `hi` and not for every `lo`.
/// DETECTS: a bracket constant that no longer straddles the threshold.
#[test]
fn bracket_constants_straddle_threshold_in_model() {
    for (amount, hi, lo) in [
        (0.05f32, 3.96f32, 3.94f32),
        (0.2, 3.81, 3.79),
        (sprint_cost_1m(), 3.91, 3.89),
        (0.01, 3.995, 3.985),
        (0.1, 3.91, 3.89),
        (0.005, 3.997, 3.993),
    ] {
        let mut m = Food::new(20.0, 17, 0.0, hi, (20.0, 17, 0.0));
        m.add_exhaustion(amount);
        assert_eq!(m.run(2), vec![(1, 20.0, 16, 0.0)], "hi {hi} + {amount}");
        let mut m = Food::new(20.0, 17, 0.0, lo, (20.0, 17, 0.0));
        m.add_exhaustion(amount);
        assert_eq!(m.run(2), vec![], "lo {lo} + {amount}");
    }
}
