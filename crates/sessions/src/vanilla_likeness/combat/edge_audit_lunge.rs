//! Lunge `post_piercing_attack` effects and requirements not covered by
//! `edge_audit_enchant` (sound, item damage, off hand, rejected hit): the
//! exhaustion and impulse effects and the food / creative / water / vehicle
//! requirements. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/` and `unz/data/minecraft/`):
//! - `enchantment/lunge.json` `post_piercing_attack`: `apply_exhaustion`
//!   `linear(4, 4)` (4·level), `apply_impulse` direction (0, 0, 1),
//!   coordinate_scale (1, 0, 1), magnitude `linear(0.458, 0.458)`;
//!   requirements: not `minecraft:vehicle`, not `is_fall_flying`, not
//!   `is_in_water`, and (not a player, or game mode creative, or
//!   `food.level >= 7`).
//! - `world/item/enchantment/effects/ApplyExhaustion.java`:
//!   `causeFoodExhaustion(amount(level))`.
//! - `world/item/enchantment/effects/ApplyEntityImpulse.java`:
//!   `getLookQuaternion().transform(direction) * scale * magnitude` added to
//!   the delta movement, then `ClientboundSetEntityMotionPacket` to the
//!   player itself. `world/entity/Entity.java` `calculateViewQuaternion`:
//!   `rotationY(-yRot · 0.017453292F).rotateX(xRot · ...)`; for yaw -90
//!   (facing +x), pitch 0, (0, 0, 1) maps to (1, 0, 0) up to float
//!   quaternion rounding.
//! - `world/entity/player/Player.java` `attack`: `causeFoodExhaustion(0.1F)`
//!   for the attack, `postPiercingAttack()` after the hurt attempt.
//! - `world/food/FoodData.java` `tick`: at most one decrement per tick
//!   (`exhaustion > 4` → `-4`, saturation first, then food), so 4·L + 0.1
//!   gives exactly L decrements over L ticks.
//! - `world/effect/HungerMobEffect.java` `applyEffectTick`:
//!   `causeFoodExhaustion(0.005F * (amplifier + 1))` every tick (used only
//!   to bring the attacker's food to 7 or 6).
//! - The resting server player's motion is (0, -0.0784000015258789, 0)
//!   (wave-1 stock witnesses), so the impulse's y component (scale 0)
//!   leaves y at that value.
use super::edge_audit_support::*;
use super::edge_death_common::{ATTACKER, damage, duelists};
use super::edge_defense_support::{give_effect, wear};
use super::edge_mobs_support::dual;
use super::pvp_layers::hit;
use super::pvp_support::{equip, op_command};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// Resting server-player y motion (wave-1 stock witnesses): -0.08 · 0.98F.
const RESTING_Y: f64 = -0.0784000015258789;

fn lunge_sword(level: i32) -> String {
    format!("diamond_sword[enchantments={{\"minecraft:lunge\":{level}}}]")
}
fn lunge_sounds(ev: &[Event]) -> Vec<String> {
    sounds(ev)
        .into_iter()
        .map(|s| s.name)
        .filter(|n| n.starts_with("item.spear.lunge"))
        .collect()
}
/// `LevelBasedValue.Linear.calculate`: `base + perLevelAboveFirst * (float) (level - 1)`.
fn magnitude(level: i32) -> f32 {
    0.458f32 + 0.458f32 * (level - 1) as f32
}
/// One `FoodData.tick` decrement applied to (food, saturation).
fn decrement(food: i32, saturation: f32) -> (i32, f32) {
    if saturation > 0.0 {
        (food, (saturation - 1.0f32).max(0.0))
    } else {
        ((food - 1).max(0), saturation)
    }
}

/// Duel with a Lunge `level` diamond sword in the attacker's main hand,
/// charged.
async fn lunge_duel(b: &Backend, level: i32) -> (Client, Client) {
    let (a, d) = duelists(b, &[], &[]).await;
    let spec = lunge_sword(level);
    equip(b, &a, ATTACKER, &[(HOTBAR0, spec.as_str(), 1)]).await;
    b.tick_bulk(CHARGE).await;
    (a, d)
}

/// VANILLA: module docs (`apply_impulse`). The attacker faces +x (yaw -90,
///   pitch 0) and hits the defender at full charge with Lunge `level`,
///   40 ticks after the setup: a first stock run without that wait saw
///   x short by 1.5e-5 to 2.5e-5 (a residual server-side motion from the
///   setup teleports, decaying by the ground friction 0.6 · 0.91 per tick),
///   which 40 ticks reduce below 1e-10.
/// EXPECT: the attacker receives a SetEntityMotion for its own entity equal
///   to the `network/LpVec3.java` round trip (`formulas::lp_vec3_roundtrip`)
///   of (`0.458F + 0.458F·(level - 1)`, -0.0784000015258789, 0): the y
///   impulse is scaled by 0, so the resting y stays.
/// WHY: the float quaternion transform is off (1, 0, 0) by < 1e-6, far
///   inside one LpVec3 quantum (the anchor test checks that ±1e-6 does not
///   change the quantised value for both levels).
/// DETECTS: no Lunge impulse, an impulse along the wrong axis or not
///   scaled per level, a vertical component.
async fn impulse(b: &Backend, level: i32) {
    let (a, d) = lunge_duel(b, level).await;
    // Let any server-side horizontal motion left over from the setup
    // teleports decay (×0.546 per tick on the ground) far below 1e-6.
    b.tick_bulk(40).await;
    let (aev, _) = hit(b, &a, &d).await;
    assert_health(&d, 13.0, "PRECONDITION: full-strength diamond sword hit");
    let own = aev
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::EntityMotion { id, vel } if *id == a.entity() => Some(*vel),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "Lunge impulse sends the attacker its own motion: {}",
                quiet(&aev)
            )
        });
    let want = super::formulas::lp_vec3_roundtrip([magnitude(level) as f64, RESTING_Y, 0.0]);
    assert_eq!(
        own, want,
        "Lunge {level} impulse on the wire (LpVec3 of (magnitude, resting y, 0))"
    );
    a.assert_healthy();
}
async fn impulse_one(b: &Backend) {
    impulse(b, 1).await;
}
async fn impulse_three(b: &Backend) {
    impulse(b, 3).await;
}

/// VANILLA: module docs (`apply_exhaustion`). One full-charge hit with Lunge
///   `level` adds 0.1 + 4·level exhaustion (the initial exhaustion of a
///   standing player is below 3.9), so `FoodData.tick` decrements exactly
///   `level` times over the next ticks. Saturation changes alone send no
///   SetHealth, so after 6 ticks `/damage PvpAttacker 1 minecraft:generic`
///   (exhaustion 0.0) forces one.
/// EXPECT: that SetHealth carries health 19.0 and (food, saturation) equal
///   to the pre-attack value after `level` decrements.
/// DETECTS: Lunge exhaustion missing or not scaled per level.
async fn exhaustion(b: &Backend, level: i32) {
    let (a, d) = lunge_duel(b, level).await;
    let (_, food0, sat0) = a.st().health.expect("PRECONDITION: attacker SetHealth");
    hit(b, &a, &d).await;
    assert_health(&d, 13.0, "PRECONDITION: full-strength diamond sword hit");
    b.tick_bulk(6).await;
    damage(b, &a, ATTACKER, 1.0, "generic", None).await;
    b.tick_bulk(2).await;
    let mut want = (food0, sat0);
    for _ in 0..level {
        want = decrement(want.0, want.1);
    }
    let (h, food, sat) = a.st().health.expect("SetHealth");
    assert_eq!(h, 19.0, "PRECONDITION: 1.0 generic on the attacker");
    assert_eq!(
        (food, sat),
        want,
        "Lunge {level}: {level} FoodData decrements from ({food0}, {sat0})"
    );
    a.assert_healthy();
}
async fn exhaustion_one(b: &Backend) {
    exhaustion(b, 1).await;
}
async fn exhaustion_three(b: &Backend) {
    exhaustion(b, 3).await;
}

/// Drains the attacker's food with Hunger XX (0.1 exhaustion per tick, one
/// decrement per 40 ticks) until it is `food`, then removes the effect.
async fn starve_to(b: &Backend, a: &Client, food: i32) {
    give_effect(b, a, ATTACKER, "hunger", 19, 120, false).await;
    b.until(a, 1200, "PRECONDITION: attacker food drained", move |st| {
        st.health.is_some_and(|(_, f, _)| f <= food)
    })
    .await;
    op_command(
        b,
        a,
        &format!("effect clear {ATTACKER} minecraft:hunger"),
        "Removed effect",
        "commands.effect.clear.specific.success",
    )
    .await;
    b.tick_bulk(2).await;
    let (_, f, _) = a.st().health.expect("SetHealth");
    assert_eq!(f, food, "PRECONDITION: attacker food is exactly {food}");
}

/// VANILLA: module docs (requirements). The attacker's food is brought to
///   `food`; `creative` then switches it to creative (the predicate's
///   `gamemode: [creative]` alternative). It hits the defender with Lunge I.
/// EXPECT: food 7 (survival) and food 6 (creative): the defender hears
///   `item.spear.lunge_1`; food 6 (survival): no lunge sound. The hit
///   itself lands in every row (defender 13.0).
/// DETECTS: the food threshold off by one, the creative exemption missing.
async fn food_gate(b: &Backend, food: i32, creative: bool, fires: bool) {
    let (a, d) = lunge_duel(b, 1).await;
    starve_to(b, &a, food).await;
    if creative {
        game_mode(b, &a, ATTACKER, "creative", 1).await;
    }
    b.tick_bulk(CHARGE).await;
    let (_, dev) = hit(b, &a, &d).await;
    assert_health(&d, 13.0, "the hit lands regardless of Lunge");
    let want: Vec<String> = if fires {
        vec!["item.spear.lunge_1".into()]
    } else {
        vec![]
    };
    assert_eq!(
        lunge_sounds(&dev),
        want,
        "Lunge at food {food} (creative {creative}): {}",
        quiet(&dev)
    );
    a.assert_healthy();
}
async fn food_seven(b: &Backend) {
    food_gate(b, 7, false, true).await;
}
async fn food_six(b: &Backend) {
    food_gate(b, 6, false, false).await;
}
async fn food_six_creative(b: &Backend) {
    food_gate(b, 6, true, true).await;
}

/// VANILLA: module docs (requirements). `water`: a water source is set at
///   the attacker's feet block (0, 64, 0) two ticks before the hit
///   (`Entity.isInWater` from the server-side box). `vehicle`: an oak boat is
///   summoned at the attacker and `/ride PvpAttacker mount` puts it in.
/// EXPECT: no `item.spear.lunge_*` sound reaches the defender and the
///   sword is worn only by the hit (durability damage 1).
/// DETECTS: Lunge firing in water or while riding.
async fn blocked(b: &Backend, water: bool) {
    let (a, d) = lunge_duel(b, 1).await;
    if water {
        b.set_block([0, 64, 0], "water", &[]).await;
        b.tick_bulk(2).await;
    } else {
        summon_cmd(b, &a, &a, "oak_boat", A_POS, None).await;
        op_command(
            b,
            &a,
            &format!("ride {ATTACKER} mount @e[type=minecraft:oak_boat,limit=1]"),
            "started riding",
            "commands.ride.mount.success[",
        )
        .await;
        b.tick_bulk(2).await;
    }
    let (_, dev) = hit(b, &a, &d).await;
    assert!(
        damage_events(&dev, d.entity()).len() == 1,
        "PRECONDITION: the hit lands: {}",
        quiet(&dev)
    );
    assert_eq!(
        lunge_sounds(&dev),
        Vec::<String>::new(),
        "no Lunge (water {water}): {}",
        quiet(&dev)
    );
    assert_eq!(
        wear(b, &a, &[HOTBAR0]).await,
        vec![Some(1)],
        "sword worn by the hit only"
    );
    a.assert_healthy();
}
async fn blocked_in_water(b: &Backend) {
    blocked(b, true).await;
}
async fn blocked_riding(b: &Backend) {
    blocked(b, false).await;
}

dual! {
    lunge_one_impulse_pushes_attacker_forward / stock_lunge_one_impulse_pushes_attacker_forward => impulse_one();
    lunge_three_impulse_is_three_times_stronger / stock_lunge_three_impulse_is_three_times_stronger => impulse_three();
    lunge_one_adds_four_exhaustion / stock_lunge_one_adds_four_exhaustion => exhaustion_one();
    lunge_three_adds_twelve_exhaustion / stock_lunge_three_adds_twelve_exhaustion => exhaustion_three();
    lunge_fires_at_food_seven / stock_lunge_fires_at_food_seven => food_seven();
    lunge_blocked_at_food_six / stock_lunge_blocked_at_food_six => food_six();
    creative_lunge_fires_at_food_six / stock_creative_lunge_fires_at_food_six => food_six_creative();
    lunge_blocked_in_water / stock_lunge_blocked_in_water => blocked_in_water();
    lunge_blocked_while_riding / stock_lunge_blocked_while_riding => blocked_riding();
}

#[test]
fn edge_audit_lunge_anchor_values() {
    // magnitude linear(0.458, 0.458): level 1 → 0.458, level 3 ≈ 1.374 (float).
    assert_eq!(magnitude(1), 0.458f32);
    assert!((magnitude(3) - 1.374).abs() < 1e-6);
    // Quaternion rounding (< 1e-6) never moves the wire value.
    for level in [1, 3] {
        let m = magnitude(level) as f64;
        let w = super::formulas::lp_vec3_roundtrip([m, RESTING_Y, 0.0]);
        for e in [-1e-6, 1e-6] {
            assert_eq!(
                super::formulas::lp_vec3_roundtrip([m + e, RESTING_Y, e]),
                w,
                "level {level}, error {e}"
            );
        }
    }
    // Stock anchor (Lunge I): decoded x 0.4579747299029482, y -0.0783739241897089.
    assert_eq!(
        super::formulas::lp_vec3_roundtrip([magnitude(1) as f64, RESTING_Y, 0.0]),
        [0.4579747299029482, -0.0783739241897089, 0.0]
    );
    // Three decrements of a fresh stock player (20, 5.0).
    let mut v = (20, 5.0f32);
    for _ in 0..3 {
        v = decrement(v.0, v.1);
    }
    assert_eq!(v, (20, 2.0));
}
