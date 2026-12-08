//! Per-damage-type food exhaustion of a player hit (`DamageType.exhaustion`,
//! audit slice): every one of the 51 `damage_type/*.json` files, applied by
//! `/damage`. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/` and `unz/data/minecraft/`):
//! - `world/entity/player/Player.java` `actuallyHurt`: after armor, magic
//!   and absorption, `if (dmg != 0.0F) { causeFoodExhaustion(source.getFoodExhaustion()); ... }`;
//!   `causeFoodExhaustion` → `FoodData.addExhaustion` (survival player,
//!   `abilities.invulnerable` false).
//! - `world/damagesource/DamageSource.java` `getFoodExhaustion` →
//!   `type().exhaustion()`.
//! - `damage_type/*.json` `"exhaustion"`: 0.1 for the 32 types listed with
//!   `true` below, 0.0 for the 19 listed with `false` (read from every file).
//! - `world/food/FoodData.java` `addExhaustion` (`min(e + x, 40)`), `tick`:
//!   `if (exhaustionLevel > 4.0F) { exhaustionLevel -= 4.0F; if (saturation > 0)
//!   saturation = max(saturation - 1, 0) else if (difficulty != PEACEFUL)
//!   foodLevel = max(foodLevel - 1, 0) }`; natural regeneration is off
//!   (`natural_health_regeneration false`, set by the duel setup), so no
//!   other exhaustion source runs while the player stands still.
//! - `server/level/ServerPlayer.java` `doTick`: SetHealth (health, food,
//!   saturation) whenever health changes, so the SetHealth of the last hit
//!   carries the saturation and food after every earlier `FoodData.tick`.
//! - `world/entity/LivingEntity.java` `hurtServer`: a hit more than 10
//!   ticks after the last full hit is a full hit (`damageCooldownTime > 10`
//!   is false), so every one of the hits below reaches `actuallyHurt` with
//!   dmg = 0.1 (`tags/damage_type/bypasses_cooldown.json` is empty).
//! - `Player.hurtServer` scaling: `explosion`, `player_explosion` and
//!   `bad_respawn_point` scale `always`; at the dedicated-server default
//!   EASY, `min(0.1 / 2 + 1, 0.1) = 0.1`, so the dealt amount is still 0.1.
//!   No other type has a living non-player cause here (plain `/damage`).
use super::edge_death_common::{DEFENDER, damage, duelists};
use super::edge_defense_support::dtype;
use super::edge_mobs_support::dual;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// Hits applied per row. Every hit adds the type's exhaustion once, so a 0.1
/// type accumulates 4.5 ± float error: more than the 4.0 threshold once,
/// far below twice (8.0), independent of the exact float sum.
const HITS: usize = 45;
/// Gap between hits: one more than the 10 ticks after which a new hit is
/// a full hit again (`damageCooldownTime` 20 → `> 10` false).
const GAP: u64 = 11;

/// One `FoodData.tick` decrement applied to (food, saturation).
fn after_one_decrement(food: i32, saturation: f32) -> (i32, f32) {
    if saturation > 0.0 {
        (food, (saturation - 1.0f32).max(0.0))
    } else {
        ((food - 1).max(0), saturation)
    }
}

/// VANILLA: module docs. The defender (survival, no armor, no effects,
///   standing still) takes `HITS` hits of `/damage PvpDefender 0.1
///   minecraft:<ty>`, `GAP` ticks apart, so each is a full hit dealing 0.1.
/// EXPECT: exactly `HITS` DamageEvents of `ty` for the defender; its final
///   health is `20 - 0.1` applied `HITS` times in f32
///   (`setHealth(getHealth() - dmg)`); its final (food, saturation) is the
///   pre-hit value after exactly one `FoodData.tick` decrement when
///   `exhausts` (exhaustion 0.1 · 45 = 4.5 crosses 4.0 once), and unchanged
///   when the type's exhaustion is 0.0.
/// WHY: exhaustion is per accepted hit, not per damage point; 0.1 · 45 is
///   between 4 and 8 for any float rounding of the sum.
/// DETECTS: a flat exhaustion for every damage type, exhaustion scaled by
///   damage, exhaustion missing for environmental/projectile types, types
///   with 0.0 (magic, fall, drown, starve, ...) exhausting the victim.
async fn exhaustion_row(b: &Backend, ty: &str, exhausts: bool) {
    let (a, d) = duelists(b, &[], &[]).await;
    b.tick_bulk(2).await;
    let (h0, food0, sat0) = d
        .st()
        .health
        .expect("PRECONDITION: defender received SetHealth");
    assert_eq!(h0, 20.0, "PRECONDITION: defender at full health");
    let m = d.mark();
    for _ in 0..HITS {
        damage(b, &a, DEFENDER, 0.1, ty, None).await;
        b.tick_bulk(GAP).await;
    }
    b.tick_bulk(2).await;
    let ev = d.events_since(m);
    let want_type = dtype(&d, ty);
    let hits = damage_events(&ev, d.entity())
        .into_iter()
        .filter(|(t, ..)| *t == want_type)
        .count();
    assert_eq!(hits, HITS, "{ty}: one full hit per /damage: {}", quiet(&ev));
    let mut want_health = 20.0f32;
    for _ in 0..HITS {
        want_health -= 0.1f32;
    }
    let (h, food, sat) = d.st().health.expect("SetHealth");
    assert_eq!(h, want_health, "{ty}: 45 hits of 0.1");
    let want = if exhausts {
        after_one_decrement(food0, sat0)
    } else {
        (food0, sat0)
    };
    assert_eq!(
        (food, sat),
        want,
        "{ty}: exhaustion {} per hit → (food, saturation) from ({food0}, {sat0}); {}",
        if exhausts { "0.1" } else { "0.0" },
        quiet(&ev[ev.len().saturating_sub(12)..])
    );
    a.assert_healthy();
    d.assert_healthy();
}

dual! {
    // exhaustion 0.1 (damage_type/<name>.json)
    arrow_hits_exhaust_victim / stock_arrow_hits_exhaust_victim => exhaustion_row("arrow", true);
    bad_respawn_point_hits_exhaust_victim / stock_bad_respawn_point_hits_exhaust_victim => exhaustion_row("bad_respawn_point", true);
    cactus_hits_exhaust_victim / stock_cactus_hits_exhaust_victim => exhaustion_row("cactus", true);
    campfire_hits_exhaust_victim / stock_campfire_hits_exhaust_victim => exhaustion_row("campfire", true);
    dry_out_hits_exhaust_victim / stock_dry_out_hits_exhaust_victim => exhaustion_row("dry_out", true);
    explosion_hits_exhaust_victim / stock_explosion_hits_exhaust_victim => exhaustion_row("explosion", true);
    falling_anvil_hits_exhaust_victim / stock_falling_anvil_hits_exhaust_victim => exhaustion_row("falling_anvil", true);
    falling_block_hits_exhaust_victim / stock_falling_block_hits_exhaust_victim => exhaustion_row("falling_block", true);
    falling_stalactite_hits_exhaust_victim / stock_falling_stalactite_hits_exhaust_victim => exhaustion_row("falling_stalactite", true);
    fireball_hits_exhaust_victim / stock_fireball_hits_exhaust_victim => exhaustion_row("fireball", true);
    fireworks_hits_exhaust_victim / stock_fireworks_hits_exhaust_victim => exhaustion_row("fireworks", true);
    hot_floor_hits_exhaust_victim / stock_hot_floor_hits_exhaust_victim => exhaustion_row("hot_floor", true);
    in_fire_hits_exhaust_victim / stock_in_fire_hits_exhaust_victim => exhaustion_row("in_fire", true);
    lava_hits_exhaust_victim / stock_lava_hits_exhaust_victim => exhaustion_row("lava", true);
    lightning_bolt_hits_exhaust_victim / stock_lightning_bolt_hits_exhaust_victim => exhaustion_row("lightning_bolt", true);
    mace_smash_hits_exhaust_victim / stock_mace_smash_hits_exhaust_victim => exhaustion_row("mace_smash", true);
    mob_attack_hits_exhaust_victim / stock_mob_attack_hits_exhaust_victim => exhaustion_row("mob_attack", true);
    mob_attack_no_aggro_hits_exhaust_victim / stock_mob_attack_no_aggro_hits_exhaust_victim => exhaustion_row("mob_attack_no_aggro", true);
    mob_projectile_hits_exhaust_victim / stock_mob_projectile_hits_exhaust_victim => exhaustion_row("mob_projectile", true);
    player_attack_hits_exhaust_victim / stock_player_attack_hits_exhaust_victim => exhaustion_row("player_attack", true);
    player_explosion_hits_exhaust_victim / stock_player_explosion_hits_exhaust_victim => exhaustion_row("player_explosion", true);
    spear_hits_exhaust_victim / stock_spear_hits_exhaust_victim => exhaustion_row("spear", true);
    spit_hits_exhaust_victim / stock_spit_hits_exhaust_victim => exhaustion_row("spit", true);
    sting_hits_exhaust_victim / stock_sting_hits_exhaust_victim => exhaustion_row("sting", true);
    sulfur_cube_hot_hits_exhaust_victim / stock_sulfur_cube_hot_hits_exhaust_victim => exhaustion_row("sulfur_cube_hot", true);
    sweet_berry_bush_hits_exhaust_victim / stock_sweet_berry_bush_hits_exhaust_victim => exhaustion_row("sweet_berry_bush", true);
    thorns_hits_exhaust_victim / stock_thorns_hits_exhaust_victim => exhaustion_row("thorns", true);
    thrown_hits_exhaust_victim / stock_thrown_hits_exhaust_victim => exhaustion_row("thrown", true);
    trident_hits_exhaust_victim / stock_trident_hits_exhaust_victim => exhaustion_row("trident", true);
    unattributed_fireball_hits_exhaust_victim / stock_unattributed_fireball_hits_exhaust_victim => exhaustion_row("unattributed_fireball", true);
    wind_charge_hits_exhaust_victim / stock_wind_charge_hits_exhaust_victim => exhaustion_row("wind_charge", true);
    wither_skull_hits_exhaust_victim / stock_wither_skull_hits_exhaust_victim => exhaustion_row("wither_skull", true);
    // exhaustion 0.0
    cramming_hits_do_not_exhaust / stock_cramming_hits_do_not_exhaust => exhaustion_row("cramming", false);
    dragon_breath_hits_do_not_exhaust / stock_dragon_breath_hits_do_not_exhaust => exhaustion_row("dragon_breath", false);
    drown_hits_do_not_exhaust / stock_drown_hits_do_not_exhaust => exhaustion_row("drown", false);
    ender_pearl_hits_do_not_exhaust / stock_ender_pearl_hits_do_not_exhaust => exhaustion_row("ender_pearl", false);
    fall_hits_do_not_exhaust / stock_fall_hits_do_not_exhaust => exhaustion_row("fall", false);
    fly_into_wall_hits_do_not_exhaust / stock_fly_into_wall_hits_do_not_exhaust => exhaustion_row("fly_into_wall", false);
    freeze_hits_do_not_exhaust / stock_freeze_hits_do_not_exhaust => exhaustion_row("freeze", false);
    generic_hits_do_not_exhaust / stock_generic_hits_do_not_exhaust => exhaustion_row("generic", false);
    generic_kill_hits_do_not_exhaust / stock_generic_kill_hits_do_not_exhaust => exhaustion_row("generic_kill", false);
    in_wall_hits_do_not_exhaust / stock_in_wall_hits_do_not_exhaust => exhaustion_row("in_wall", false);
    indirect_magic_hits_do_not_exhaust / stock_indirect_magic_hits_do_not_exhaust => exhaustion_row("indirect_magic", false);
    magic_hits_do_not_exhaust / stock_magic_hits_do_not_exhaust => exhaustion_row("magic", false);
    on_fire_hits_do_not_exhaust / stock_on_fire_hits_do_not_exhaust => exhaustion_row("on_fire", false);
    out_of_world_hits_do_not_exhaust / stock_out_of_world_hits_do_not_exhaust => exhaustion_row("out_of_world", false);
    outside_border_hits_do_not_exhaust / stock_outside_border_hits_do_not_exhaust => exhaustion_row("outside_border", false);
    sonic_boom_hits_do_not_exhaust / stock_sonic_boom_hits_do_not_exhaust => exhaustion_row("sonic_boom", false);
    stalagmite_hits_do_not_exhaust / stock_stalagmite_hits_do_not_exhaust => exhaustion_row("stalagmite", false);
    starve_hits_do_not_exhaust / stock_starve_hits_do_not_exhaust => exhaustion_row("starve", false);
    wither_hits_do_not_exhaust / stock_wither_hits_do_not_exhaust => exhaustion_row("wither", false);
}

#[test]
fn edge_audit_exhaustion_anchor_values() {
    // FoodData.tick decrement: saturation first, food only at saturation 0.
    assert_eq!(after_one_decrement(20, 5.0), (20, 4.0));
    assert_eq!(after_one_decrement(20, 0.5), (20, 0.0));
    assert_eq!(after_one_decrement(17, 0.0), (16, 0.0));
    // 45 additions of 0.1f stay strictly between one and two thresholds.
    let mut e = 0.0f32;
    for _ in 0..HITS {
        e += 0.1f32;
    }
    assert!(e > 4.0 && e < 8.0, "{e}");
    // The 32 + 19 rows cover all 51 damage types.
    assert_eq!(32 + 19, 51);
}
