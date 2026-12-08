//! Sweep attacks on bystander mobs with Smite / Bane of Arthropods, and
//! Density IV on a mace smash (awaiting independent validation).
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `world/entity/player/Player.java` `isSweepAttack` (full strength, no
//!   crit, no sprint knockback, on ground, slow known movement, a sword) and
//!   `doSweepAttack`: `sweepDamage = 1 + SWEEPING_DAMAGE_RATIO (0) · base`;
//!   every LivingEntity in the target's box inflated by (1, 0.25, 1), other
//!   than the attacker and the target, not allied, and closer than 3 blocks
//!   (`distanceToSqr < 9`) takes `getEnchantedDamage(nearby, sweepDamage,
//!   source) · strengthScale` (Smite / Bane add their bonus for the
//!   *bystander's* type), and on success `EnchantmentHelper
//!   .doPostAttackEffects(level, nearby, source)` (Bane's slowness; the
//!   source is the player's direct `player_attack`, so `is_direct` holds).
//! - `data/minecraft/enchantment/{smite,bane_of_arthropods}.json`: damage
//!   add linear(2.5, 2.5) for `#sensitive_to_smite` / `#sensitive_to_bane_of_
//!   arthropods`; Bane post_attack slowness amplifier 3, duration
//!   `round(randomBetween(1.5, linear(1.5, 0.5))·20)` ticks.
//! - `world/damagesource/CombatRules.java` `getDamageAfterAbsorb` (zombie
//!   armour 2, `Zombie.createAttributes`).
//! - `world/item/MaceItem.java` `getAttackDamageBonus`: fall ≤ 3 →
//!   `4·fall + modifyFallBasedDamage(0)·fall`;
//!   `data/minecraft/enchantment/density.json`
//!   `smash_damage_per_fallen_block` linear(0.5, 0.5): level IV = 2.0.
use super::edge_enchant_support::*;
use super::edge_mobs_support::dual;
use super::formulas::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// Bystander positions (target mob at `B_POS`, box z ≤ 0.95 for a cow; the
/// sweep box reaches z 1.95): zombie (0.6 wide) at z 1.5, cow (0.9) at
/// z 1.6, spider (1.4) at z 1.99 (not 2.0: `/summon` centre-corrects an
/// integer x/z by +0.5, `WorldCoordinates.parseDouble`); distance² to A =
/// 4 + dz² < 9; no box overlaps the target's.
const BY_ZOMBIE: [f64; 3] = [2.5, 64.0, 1.5];
const BY_COW: [f64; 3] = [2.5, 64.0, 1.6];
const BY_SPIDER: [f64; 3] = [2.5, 64.0, 1.99];

fn slowness_snapshots(ev: &[Event], id: i32) -> Vec<(u64, Option<(f64, i32)>)> {
    let speed = vanilla::attribute("movement_speed");
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::UpdateAttributes { id: i, values } if *i == id => {
                values.iter().find(|v| v.attribute == speed).map(|v| {
                    (
                        e.tick,
                        v.modifiers
                            .iter()
                            .find(|m| m.0 == "minecraft:effect.slowness")
                            .map(|m| (m.1, m.2)),
                    )
                })
            }
            _ => None,
        })
        .collect()
}

async fn bystander(b: &Backend, ar: &Arena, kind: &str, pos: [f64; 3], health: f32) -> i32 {
    let id = b.summon_mob(&ar.a, kind, pos).await;
    b.until(
        &ar.a,
        10,
        "PRECONDITION: bystander tracked with health",
        move |st| {
            st.entities
                .get(&id)
                .is_some_and(|e| matches!(e.meta.get(&9), Some(MetaValue::Float(_))))
        },
    )
    .await;
    assert_eq!(
        tracked_health(&ar.a, id),
        Some(health),
        "PRECONDITION: fresh {kind}"
    );
    id
}

/// VANILLA: see module doc. A cow at B_POS is the target; the bystander is
///   swept. Smite V on a diamond sword: cow 10 − 7 = 3 (no bonus); bystander
///   zombie (undead) 20 − after_armor(1 + 12.5, 2, 0); bystander cow
///   10 − 1 = 9 (no bonus).
/// EXPECT: the exact bystander health and the cow at 3; Animate magic-crit
///   is not required for bystanders and not asserted.
/// DETECTS: sweep damage that ignores the bystander's type, applies the
///   target's bonus to bystanders, or skips armour.
/// LIMITS: SmolMC sweeps mobs only if it can spawn them (zombie/cow: yes).
async fn smite_sweep(b: &Backend, by_kind: &'static str) {
    let ar = arena(b, false, false).await;
    arm(b, &ar, kit("diamond_sword", &[("smite", 5)]), &[]).await;
    let t = target_id(b, &ar, Tgt::Mob(COW)).await;
    let (pos, max) = if by_kind == "zombie" {
        (BY_ZOMBIE, 20.0)
    } else {
        (BY_COW, 10.0)
    };
    let by = bystander(b, &ar, by_kind, pos, max).await;
    let ev = strike(b, &ar.a, t).await;
    assert_eq!(
        tracked_health(&ar.a, t),
        Some(3.0),
        "target cow after a 7.0 hit:\n{}",
        quiet(&ev)
    );
    let want = if by_kind == "zombie" {
        20.0 - after_armor(1.0 + linear(2.5, 2.5, 5), 2.0, 0.0)
    } else {
        9.0
    };
    assert_eq!(
        tracked_health(&ar.a, by),
        Some(want),
        "swept {by_kind} with Smite V:\n{}",
        quiet(&ev)
    );
    assert!(
        has_sound(&ev, "entity.player.attack.sweep"),
        "PRECONDITION: a sweep attack; sounds {:?}",
        sound_names(&ev)
    );
    ar.a.assert_healthy();
}

/// VANILLA: see module doc. Wooden sword Bane L, target cow (10 − 4 = 6),
///   bystander spider (`#arthropod`): 16 − (1 + 2.5 + 2.5·(L − 1)), and
///   slowness amplifier 3 (`movement_speed` modifier
///   `minecraft:effect.slowness` −0.15000000596046448·4, operation
///   ADD_MULTIPLIED_TOTAL = 2) whose add/remove snapshots are exactly the
///   duration apart (mob ticks, stepped on stock): L = 1 → 30, L = 5 → [30, 70].
/// EXPECT: as stated.
/// DETECTS: post-attack effects skipped for swept mobs, Bane bonus missing
///   on bystanders.
/// LIMITS: SmolMC cannot spawn a spider (MISSING fixture).
async fn bane_sweep(b: &Backend, level: i32) {
    static LEVELS: [&[(&str, i32)]; 2] =
        [&[("bane_of_arthropods", 1)], &[("bane_of_arthropods", 5)]];
    let ar = arena(b, false, false).await;
    arm(
        b,
        &ar,
        kit("wooden_sword", LEVELS[usize::from(level == 5)]),
        &[],
    )
    .await;
    let t = target_id(b, &ar, Tgt::Mob(COW)).await;
    let sp = bystander(b, &ar, "spider", BY_SPIDER, 16.0).await;
    let m = ar.a.mark();
    ar.a.send_all(vec![out::attack(t), out::client_tick_end()]);
    b.quiet().await;
    let max_d = 30 + 10 * (level as u64 - 1);
    for _ in 0..max_d + 4 {
        b.tick(1).await;
    }
    let ev = ar.a.events_since(m);
    assert!(
        has_sound(&ev, "entity.player.attack.sweep"),
        "PRECONDITION: a sweep attack; sounds {:?}",
        sound_names(&ev)
    );
    assert_eq!(tracked_health(&ar.a, t), Some(6.0), "target cow");
    assert_eq!(
        tracked_health(&ar.a, sp),
        Some(16.0 - (1.0 + linear(2.5, 2.5, level))),
        "swept spider with Bane {level}"
    );
    let snaps = slowness_snapshots(&ev, sp);
    let added = snaps.iter().find(|s| s.1.is_some());
    let Some(&(t_add, Some(modifier))) = added else {
        panic!(
            "swept spider not slowed by Bane {level}: {snaps:?}\n{}",
            quiet(&ev)
        )
    };
    assert_eq!(
        modifier,
        (-0.15000000596046448 * 4.0, 2),
        "slowness amplifier 3 modifier"
    );
    let removed = snaps
        .iter()
        .find(|s| s.0 > t_add && s.1.is_none())
        .map(|s| s.0)
        .unwrap_or_else(|| panic!("slowness never removed: {snaps:?}"));
    let d = removed - t_add;
    if level == 1 {
        assert_eq!(d, 30, "Bane I slowness on a swept spider: {snaps:?}");
    } else {
        assert!(
            (30..=max_d).contains(&d),
            "Bane {level} slowness {d} outside [30, {max_d}]: {snaps:?}"
        );
    }
    ar.a.assert_healthy();
}

dual! {
    /// Smite V sweep on a bystander zombie.
    smite_5_sweep_hurts_bystander_zombie_with_bonus / stock_smite_5_sweep_hurts_bystander_zombie_with_bonus => smite_sweep("zombie");
    /// Smite V sweep on a bystander cow: 1.0 only.
    smite_5_sweep_bystander_cow_no_bonus / stock_smite_5_sweep_bystander_cow_no_bonus => smite_sweep("cow");
    /// Bane I sweep slows a bystander spider for exactly 30 ticks.
    bane_1_sweep_slows_bystander_spider_30_ticks / stock_bane_1_sweep_slows_bystander_spider_30_ticks => bane_sweep(1);
    /// Bane V sweep: bonus and bounded slowness on the bystander spider.
    bane_5_sweep_bystander_spider_bonus_and_slowness / stock_bane_5_sweep_bystander_spider_bonus_and_slowness => bane_sweep(5);
}

// ---- Density IV ------------------------------------------------------------

use super::pvp_layers::{equip_enchantment, hit, prepare};

/// Same fall path as `pvp_mace` (ascend to 68, fall to 66: fall distance 2),
/// sprinting so the airborne crit multiplier is off.
async fn fall_two_blocks(b: &Backend, a: &Client, d: &Client) {
    for y in [66.0, 68.0, 67.0, 66.0] {
        a.send_all(vec![
            out::move_pos_rot([0.5, y, 0.5], YAW_POS_X, 0.0, false),
            out::client_tick_end(),
        ]);
        b.quiet().await;
        b.tick(1).await;
    }
    a.send(out::player_command(a.entity(), out::START_SPRINTING, 0));
    b.quiet().await;
    b.tick(1).await;
    let id = a.entity();
    let pos = d.st().entities.get(&id).map(|e| e.pos);
    assert_eq!(
        pos,
        Some([0.5, 66.0, 0.5]),
        "PRECONDITION: attacker airborne at y 66"
    );
}

/// VANILLA: see module doc. Mace attack 6 (1 + 5) + smash bonus at fall
///   distance 2: 4·2 + 2.0·2 = 12 → 18 `mace_smash` damage.
/// EXPECT: defender health 2.0; one DamageEvent(mace_smash, attacker,
///   attacker).
/// DETECTS: Density IV missing from the per-level table or applied flat.
/// LIMITS: SmolMC: `/enchant` needs the operator gate (MISSING).
async fn density_four(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "mace", 1)], &[]).await;
    equip_enchantment(b, &a, "density", 4).await;
    fall_two_blocks(b, &a, &d).await;
    let (_, de) = hit(b, &a, &d).await;
    assert_health(&d, 2.0, "Density IV smash after 2 blocks");
    let smash = d
        .st()
        .registry_index("minecraft:damage_type", "minecraft:mace_smash")
        .expect("mace_smash");
    assert_eq!(
        damage_events(&de, d.entity()),
        vec![(smash, a.entity(), a.entity(), None)],
        "DamageEvent:\n{}",
        quiet(&de)
    );
    a.assert_healthy();
    d.assert_healthy();
}

dual! {
    /// Density IV: 18 damage after a 2-block fall.
    density_four_at_two_blocks / stock_density_four_at_two_blocks => density_four();
}
