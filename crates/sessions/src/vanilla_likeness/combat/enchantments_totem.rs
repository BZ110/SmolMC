//! Totem of Undying (`DataComponents.DEATH_PROTECTION`) and enchantment parity.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/` and `unz/data/minecraft/`):
//! - `world/entity/LivingEntity.java`: `checkTotemDeathProtection` (1510-1547),
//!   `getDamageAfterMagicAbsorb` (2034-2081), `decreaseAirSupply` (596-607),
//!   `igniteForTicks` (4343), `getKnockback` (1676-1685).
//! - `world/item/component/DeathProtection.java`: `TOTEM_OF_UNDYING` (24).
//! - `world/entity/EntityEvent.java`: `PROTECTED_FROM_DEATH = 35` (41).
//! - `world/damagesource/CombatRules.java`: `getDamageAfterAbsorb`,
//!   `getDamageAfterMagicAbsorb` (20-52).
//! - `world/entity/player/Player.java`: `attack` (919-980), `getDestroySpeed` (591-619),
//!   `causeExtraKnockback` (1089-1111).
//! - `world/item/enchantment/EnchantmentHelper.java`, `LevelBasedValue.java`,
//!   `effects/{Ignite,DamageEntity,RemoveBinomial}.java`.
//! - `server/commands/EnchantCommand.java` (50-91).
//! - `data/minecraft/enchantment/{sharpness,knockback,fire_aspect,protection,
//!   feather_falling,fire_protection,thorns,efficiency,unbreaking,respiration}.json`.
use super::formulas::*;
use super::*;
use crate::vanilla_likeness::blocks::reference::{self, Mods};
use crate::vanilla_likeness::blocks::util as block_util;

/// Starts a controlled duel (enables `Service` control before players join).
async fn controlled_duel(a_items: &[(usize, &str, i32)], b_items: &[(usize, &str, i32)]) -> Fight {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let ca = s.join("A").await;
    let cb = s.join("B").await;
    s.tick(2).await;
    for _ in 0..2 {
        place(&ca, A_POS, YAW_POS_X, true);
        place(&cb, B_POS, YAW_NEG_X, true);
        s.tick(1).await;
    }
    s.fixture_inventory(&ca, a_items).await;
    s.fixture_inventory(&cb, b_items).await;
    for c in [&ca, &cb] {
        s.fixture_vitals(c, 20.0, 17, 0.0, 0.0).await;
    }
    s.tick(CHARGE).await;
    Fight {
        s,
        a: ca,
        b: cb,
        c: None,
    }
}

fn bogus_pred() -> out::Predicted {
    out::Predicted {
        item: vanilla::item_id("bedrock"),
        count: 77,
    }
}

async fn inv_click(s: &Server, c: &Client, slot: i16) {
    let state = c.st().inventory_state;
    let preds: Vec<(i16, Option<out::Predicted>)> =
        (0..46).map(|i| (i, Some(bogus_pred()))).collect();
    c.send(out::container_click(
        0,
        state,
        slot,
        0,
        out::PICKUP,
        &preds,
        Some(bogus_pred()),
    ));
    s.tick(2).await;
}

/// Enchants the item currently in `HOTBAR0` of operator `c` with `/enchant`,
/// sent by `c` itself and verified by `commands.enchant.success.single`
/// (`EnchantCommand.java:43`). Any failure key (incompatible, level too high,
/// itemless) fails the setup loudly. `c` must already have passed
/// `Server::grant_operator`; `/enchant` is gamemaster level
/// (`EnchantCommand.java:51`).
async fn enchant_mainhand(s: &Server, c: &Client, enchantment: &str, level: u8) {
    let name = c.st().name.clone();
    s.command_feedback(
        c,
        &format!("enchant {name} {enchantment} {level}"),
        "commands.enchant.success.single[",
        5,
    )
    .await;
}

fn damage_type_names(c: &Client, ev: &[Event], victim: i32) -> Vec<(u64, String)> {
    let table = c
        .st()
        .registries
        .get("minecraft:damage_type")
        .cloned()
        .unwrap_or_default();
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::DamageEvent {
                id, source_type, ..
            } if id == victim => Some((
                e.tick,
                table
                    .get(source_type as usize)
                    .cloned()
                    .unwrap_or_else(|| format!("<unknown:{source_type}>")),
            )),
            _ => None,
        })
        .collect()
}

fn step(c: &Client, pos: [f64; 3], on_ground: bool) {
    c.st().position = Some(pos);
    c.send_all(vec![out::move_pos(pos, on_ground), out::client_tick_end()]);
}

// ============================================================================
// 1. Totem of Undying (`checkTotemDeathProtection`)
// ============================================================================

/// VANILLA: `LivingEntity.checkTotemDeathProtection` (`LivingEntity.java:1510-1547`)
/// + `DeathProtection.TOTEM_OF_UNDYING` (`DeathProtection.java:24`):
/// holding `totem_of_undying` in `MAIN_HAND` when taking lethal melee damage
/// consumes 1 totem, sets health to `1.0F`, clears all existing effects
/// (`ClearAllStatusEffectsConsumeEffect`), applies `Regeneration II` (900t),
/// `Absorption II` (100t, absorption `8.0F`), and `FireResistance I` (800t),
/// and broadcasts `EntityEvent.PROTECTED_FROM_DEATH` (`35`, `EntityEvent.java:41`).
/// EXPECT: totem in `HOTBAR0` is consumed, `speed` is removed, B receives
///   `Regeneration II` (900t), `Absorption II` (100t), `FireResistance I` (800t),
///   absorption data `8.0`, no `PlayerCombatKill`, and `EntityEvent(35)` on both
///   victim and attacker; health stays `>= 1.0` (1.0 on hit, 2.0 if Regen II
///   heals at `rem = 900`).
/// DETECTS: totem ignored on melee death, wrong effect amplifiers/durations,
///   pre-existing effects not cleared, missing `EntityEvent(35)`.
#[tokio::test(start_paused = true)]
async fn totem_saves_from_lethal_melee_hit_in_mainhand() {
    let f = controlled_duel(
        &[(HOTBAR0, "diamond_sword", 1)],
        &[(HOTBAR0, "totem_of_undying", 1)],
    )
    .await;
    f.s.fixture_effect(&f.b, "speed", 0, 600).await;
    f.s.fixture_vitals(&f.b, 4.0, 17, 0.0, 0.0).await;
    f.s.tick(2).await;

    let ma = f.a.mark();
    let mb = f.b.mark();
    f.a_hits(f.b.entity()).await;
    let eva = f.a.events_since(ma);
    let evb = f.b.events_since(mb);

    assert!(
        f.b.st().inventory[HOTBAR0].is_empty(),
        "totem in mainhand must be consumed on activation: {}",
        slot_show(&f.b, HOTBAR0)
    );
    assert!(
        !evb.iter()
            .any(|e| matches!(e.pkt, Cb::PlayerCombatKill { .. })),
        "totem activation must prevent death:\n{}",
        quiet(&evb)
    );
    let hp = health(&f.b);
    assert!(
        hp == 1.0 || hp == 2.0,
        "totem sets health to 1.0F (and Regen II rem=900 may heal +1.0 on tick 1); got {hp}\n{}",
        quiet(&evb)
    );
    let bid = f.b.entity();
    assert!(
        entity_events(&eva, bid).contains(&35),
        "attacker must see EntityEvent(35):\n{}",
        quiet(&eva)
    );
    assert!(
        entity_events(&evb, bid).contains(&35),
        "victim must see EntityEvent(35):\n{}",
        quiet(&evb)
    );

    let speed_id = vanilla::mob_effect("speed");
    let regen_id = vanilla::mob_effect("regeneration");
    let abs_id = vanilla::mob_effect("absorption");
    let fres_id = vanilla::mob_effect("fire_resistance");

    assert!(
        evb.iter().any(|e| matches!(e.pkt, Cb::RemoveMobEffect { id, effect } if id == bid && effect == speed_id)),
        "totem must clear existing speed effect:\n{}",
        quiet(&evb)
    );
    let effs = f.b.st().effects.clone();
    assert!(
        !effs.contains_key(&speed_id),
        "speed must not remain active: {effs:?}"
    );
    let regen = effs
        .get(&regen_id)
        .copied()
        .expect("Regeneration must be active");
    let abs = effs
        .get(&abs_id)
        .copied()
        .expect("Absorption must be active");
    let fres = effs
        .get(&fres_id)
        .copied()
        .expect("FireResistance must be active");
    assert_eq!(regen.0, 1, "Regeneration must be amp 1 (II): {regen:?}");
    assert_eq!(regen.1, 900, "Regeneration packet must advertise 900 ticks");
    assert_eq!(abs.0, 1, "Absorption must be amp 1 (II): {abs:?}");
    assert_eq!(abs.1, 100, "Absorption packet must advertise 100 ticks");
    assert_eq!(fres.0, 0, "FireResistance must be amp 0 (I): {fres:?}");
    assert_eq!(
        fres.1, 800,
        "Fire Resistance packet must advertise 800 ticks"
    );

    // Player declares absorption after the eight Entity (0-7), seven
    // LivingEntity (8-14) and two Avatar (15-16) fields: `DATA_PLAYER_ABSORPTION_ID`
    // is index 17 (`world/entity/{Entity,LivingEntity,Avatar,player/Player}.java`
    // defineId order; `Player.java:140`, `AbsorptionMobEffect.onEffectStarted`
    // sets `max(current, 4 * (1 + amplifier))` = 8.0 for Absorption II,
    // `world/effect/AbsorptionMobEffect.java:23-25`; same index as
    // `edge_defense_support::own_absorption`, stock-witnessed by
    // `edge_defense_totem::stock_exactly_lethal_hit_pops_totem_and_first_health_is_two`).
    let abs_meta = f.b.st().self_meta.get(&17).cloned();
    assert_eq!(
        abs_meta,
        Some(MetaValue::Float(8.0)),
        "Absorption II must set DATA_PLAYER_ABSORPTION_ID = 8.0"
    );
    f.a.assert_healthy();
    f.b.assert_healthy();
}

/// VANILLA: `LivingEntity.checkTotemDeathProtection` checks both `MAIN_HAND`
/// and `OFF_HAND` (`InteractionHand.values()`, `LivingEntity.java:1516-1529`).
/// A 25-block fall deals `floor(25 + 1e-6 - 3) = 22 >= 20` fatal fall damage.
/// EXPECT: holding `totem_of_undying` in `OFFHAND` (slot 45) saves the falling
///   player, consumes the offhand totem, grants Regeneration II / Absorption II /
///   FireResistance I, and emits `EntityEvent(35)`.
/// DETECTS: offhand not checked for totem protection or fall death bypassing totem.
#[tokio::test(start_paused = true)]
async fn totem_saves_from_fatal_fall_in_offhand() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("FallTotem").await;
    s.fixture_inventory(&a, &[(OFFHAND, "totem_of_undying", 1)])
        .await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    s.tick(2).await;

    let p = a.position();
    step(&a, p, false);
    s.tick(1).await;
    let mut y = p[1];
    let peak = p[1] + 25.0;
    while y < peak {
        y = (y + 4.0).min(peak);
        step(&a, [p[0], y, p[2]], false);
        s.tick(1).await;
    }
    let m = a.mark();
    while y > p[1] + 1.0 {
        y -= 1.0;
        step(&a, [p[0], y, p[2]], false);
        s.tick(1).await;
    }
    step(&a, p, true);
    s.tick(2).await;

    let ev = a.events_since(m);
    assert!(
        a.st().inventory[OFFHAND].is_empty(),
        "offhand totem must be consumed"
    );
    assert!(
        !ev.iter()
            .any(|e| matches!(e.pkt, Cb::PlayerCombatKill { .. })),
        "offhand totem must prevent fatal fall death:\n{}",
        quiet(&ev)
    );
    assert!(
        entity_events(&ev, a.entity()).contains(&35),
        "expected EntityEvent(35):\n{}",
        quiet(&ev)
    );
    let hp = health(&a);
    assert!(
        hp == 1.0 || hp == 2.0,
        "expected saved health 1.0 (or 2.0 after Regen II tick), got {hp}"
    );
    let effs = a.st().effects.clone();
    assert!(effs.contains_key(&vanilla::mob_effect("regeneration")));
    assert!(effs.contains_key(&vanilla::mob_effect("absorption")));
    assert!(effs.contains_key(&vanilla::mob_effect("fire_resistance")));
    a.assert_healthy();
}

/// VANILLA: `LivingEntity.checkTotemDeathProtection` inspects only
/// `InteractionHand.values()` (`LivingEntity.java:1516-1522`), NEVER arbitrary
/// inventory slots such as slot `9`.
/// EXPECT: B with `totem_of_undying` in slot `9` dies to a lethal punch
///   (`health == 0.0`, `PlayerCombatKill`, `EntityEvent(3)`), with NO `EntityEvent(35)`.
/// DETECTS: scanning the whole inventory instead of mainhand + offhand only.
#[tokio::test(start_paused = true)]
async fn totem_in_inventory_slot_9_does_not_activate() {
    let f = controlled_duel(&[], &[(9, "totem_of_undying", 1)]).await;
    f.s.fixture_vitals(&f.b, 1.0, 17, 0.0, 0.0).await;
    f.s.tick(1).await;
    assert_eq!(
        f.b.st().inventory[9].name(),
        "totem_of_undying",
        "totem in storage before the hit"
    );

    let mb = f.b.mark();
    f.a_hits(f.b.entity()).await;
    let evb = f.b.events_since(mb);

    assert_health(&f.b, 0.0, "totem in slot 9 must not save victim");
    assert!(
        evb.iter()
            .any(|e| matches!(e.pkt, Cb::PlayerCombatKill { .. })),
        "expected PlayerCombatKill when totem is in slot 9"
    );
    assert!(
        entity_events(&evb, f.b.entity()).contains(&3),
        "expected player death event"
    );
    assert!(
        !entity_events(&evb, f.b.entity()).contains(&35),
        "totem in slot 9 must not emit EntityEvent(35):\n{}",
        quiet(&evb)
    );
    f.a.assert_healthy();
    f.b.assert_healthy();
}

/// VANILLA: `LivingEntity.checkTotemDeathProtection` (`LivingEntity.java:1511`):
/// `if (killingDamage.is(DamageTypeTags.BYPASSES_INVULNERABILITY)) return false;`.
/// `out_of_world` is in `#minecraft:bypasses_invulnerability`.
/// EXPECT: survival player in void holding `totem_of_undying` in offhand
///   descends below `y = -128` and dies (`health == 0.0`, `minecraft:out_of_world`,
///   `PlayerCombatKill`, NO `EntityEvent(35)`).
/// DETECTS: totem protecting against `out_of_world` (`bypasses_invulnerability`).
#[tokio::test(start_paused = true)]
async fn out_of_world_bypasses_totem_of_undying() {
    let s = Server::start(Spec::void()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("VoidTotem").await;
    s.fixture_inventory(&a, &[(OFFHAND, "totem_of_undying", 1)])
        .await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    s.tick(2).await;
    assert_eq!(
        a.st().inventory[OFFHAND].name(),
        "totem_of_undying",
        "offhand totem before the descent"
    );

    step(&a, [4.5, 64.0, 0.5], false);
    s.tick(1).await;
    step(&a, [8.5, 64.0, 0.5], false);
    s.tick(1).await;
    let m = a.mark();
    let mut y = 64.0f64;
    while y > -130.0 {
        y = (y - 4.0).max(-130.0);
        step(&a, [8.5, y, 0.5], false);
        s.tick(1).await;
    }
    s.until(&a, 80, "void kills survival player despite totem", |st| {
        st.health.is_some_and(|(h, ..)| h <= 0.0)
    })
    .await;
    s.tick(2).await;

    let ev = a.events_since(m);
    assert_health(&a, 0.0, "out_of_world must kill despite offhand totem");
    assert!(
        damage_type_names(&a, &ev, a.entity())
            .iter()
            .any(|(_, k)| k == "minecraft:out_of_world"),
        "expected minecraft:out_of_world DamageEvent:\n{}",
        quiet(&ev)
    );
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::PlayerCombatKill { .. }))
    );
    assert!(
        !entity_events(&ev, a.entity()).contains(&35),
        "totem must NOT activate on out_of_world"
    );
    a.assert_healthy();
}

// ============================================================================
// 2. Weapon & Armor & Tool Enchantments via `/enchant`
// ============================================================================

/// VANILLA: `data/minecraft/enchantment/sharpness.json`:
/// `damage` add `linear(base: 1.0, per_level_above_first: 0.5)` ->
/// Sharpness I = `+1.0`, Sharpness V = `1.0 + 0.5 * 4 = +3.0`.
/// `Player.attack` (`Player.java:925-948`): `magicBoost` is added AFTER
/// the `1.5F` critical-hit multiplier:
/// - non-crit `diamond_sword` (7.0) + Sharpness V = `7.0 + 3.0 = 10.0` (B at `10.0`)
/// - crit `diamond_sword` (7.0 * 1.5) + Sharpness V = `10.5 + 3.0 = 13.5` (B at `6.5`).
/// EXPECT: exact float health `10.0` on non-crit and `6.5` on crit.
/// DETECTS: legacy `0.5 * level + 0.5` (+3.5) formula, sharpness multiplied by 1.5 on crit.
#[tokio::test(start_paused = true)]
async fn sharpness_v_adds_exact_three_damage() {
    let f = controlled_duel(&[(HOTBAR0, "diamond_sword", 1)], &[]).await;
    f.s.grant_operator(&f.a).await;
    enchant_mainhand(&f.s, &f.a, "sharpness", 5).await;
    f.s.tick(2).await;

    f.a_hits(f.b.entity()).await;
    assert_health(
        &f.b,
        10.0,
        "diamond_sword + Sharpness V non-crit (7 + 3 = 10)",
    );

    f.s.fixture_vitals(&f.b, 20.0, 17, 0.0, 0.0).await;
    f.s.tick(CHARGE).await;
    place(&f.a, [A_POS[0], A_POS[1] + 1.0, A_POS[2]], YAW_POS_X, false);
    f.s.tick(1).await;
    place(&f.a, [A_POS[0], A_POS[1] + 0.5, A_POS[2]], YAW_POS_X, false);
    f.s.tick(1).await;
    f.a_hits(f.b.entity()).await;
    assert_health(
        &f.b,
        6.5,
        "diamond_sword + Sharpness V crit (7 * 1.5 + 3 = 13.5)",
    );

    f.a.assert_healthy();
    f.b.assert_healthy();
}

/// VANILLA: `data/minecraft/enchantment/knockback.json`:
/// `knockback` add `linear(base: 1.0, per_level_above_first: 1.0)` -> +2.0 at level II.
/// `LivingEntity.getKnockback` (`LivingEntity.java:1681`) divides by `2.0F` -> `+1.0F`.
/// `Player.attack` (`Player.java:962`) passes `1.0F` to `causeExtraKnockback`
/// after `hurtOrSimulate`'s default `0.4000000059604645D` knockback.
/// EXPECT: B receives `SetEntityMotion` matching `knockback(default_kb, 1.0, sin(-90), -cos(-90))`
///   passed through `lp_vec3_roundtrip`.
/// DETECTS: Knockback II ignored, wrong per-level scaling, missing `causeExtraKnockback`.
#[tokio::test(start_paused = true)]
async fn knockback_ii_adds_horizontal_velocity() {
    let f = controlled_duel(&[(HOTBAR0, "diamond_sword", 1)], &[]).await;
    f.s.grant_operator(&f.a).await;
    enchant_mainhand(&f.s, &f.a, "knockback", 2).await;
    f.s.tick(2).await;

    let m = f.b.mark();
    f.a_hits(f.b.entity()).await;
    let base = knockback(
        [0.0; 3],
        DEFAULT_KNOCKBACK,
        A_POS[0] - B_POS[0],
        A_POS[2] - B_POS[2],
        0.0,
        true,
    );
    let r = yaw_rad(YAW_POS_X);
    let want = lp_vec3_roundtrip(knockback(
        base,
        1.0,
        f64::from(mth_sin(r)),
        -f64::from(mth_cos(r)),
        0.0,
        true,
    ));
    let got = motions(&f.b.events_since(m), f.b.entity());
    assert_eq!(got, vec![want], "Knockback II SetEntityMotion mismatch");
    f.a.assert_healthy();
    f.b.assert_healthy();
}

/// VANILLA: `data/minecraft/enchantment/fire_aspect.json` + `Ignite.java:21`:
/// `ignite` duration `linear(base: 4.0, per_level_above_first: 4.0)` ->
/// level 1 = `4.0s` (`80` ticks), level 2 = `8.0s` (`160` ticks).
/// `Entity.baseTick` (`Entity.java:582-604`) deals `1.0` `on_fire` every 20 ticks
/// while `remainingFireTicks > 0` (`140, 120, 100, 80, 60, 40, 20` -> 7 hits;
/// `160` is inside the melee hit's 20-tick cooldown).
/// EXPECT: B gets shared flag `0x01` (`FLAG_ONFIRE`), stays burning past tick 85,
///   takes `7` `minecraft:on_fire` hits (1.0 each), and ends at `20 - 4 - 7 = 9.0` HP
///   with `FLAG_ONFIRE` cleared after 165 ticks.
/// DETECTS: Fire Aspect II using Fire Aspect I duration (80t), missing fire ticks/damage.
#[tokio::test(start_paused = true)]
async fn fire_aspect_ii_ignites_target_for_160_ticks() {
    let f = controlled_duel(&[(HOTBAR0, "wooden_sword", 1)], &[]).await;
    f.s.grant_operator(&f.a).await;
    enchant_mainhand(&f.s, &f.a, "fire_aspect", 2).await;
    f.s.tick(2).await;

    let mb = f.b.mark();
    f.a_hits(f.b.entity()).await;
    assert_eq!(
        own_flags(&f.b).map(|b| b & 1),
        Some(1),
        "B must have FLAG_ONFIRE immediately after hit"
    );

    f.s.tick(85).await;
    assert_eq!(
        own_flags(&f.b).map(|b| b & 1),
        Some(1),
        "Fire Aspect II (160t) must still burn past tick 85"
    );

    f.s.tick(80).await;
    let ev = f.b.events_since(mb);
    let fire_hits: Vec<u64> = damage_type_names(&f.b, &ev, f.b.entity())
        .into_iter()
        .filter(|(_, k)| k == "minecraft:on_fire")
        .map(|(t, _)| t)
        .collect();
    assert_eq!(
        fire_hits.len(),
        7,
        "expected 7 on_fire ticks over 160t burn: {fire_hits:?}"
    );
    assert_health(
        &f.b,
        9.0,
        "wooden_sword (4) + 7 on_fire ticks (7) from Fire Aspect II",
    );
    assert_eq!(
        own_flags(&f.b).map(|b| b & 1),
        Some(0),
        "FLAG_ONFIRE must clear after 160t burn"
    );
    f.a.assert_healthy();
    f.b.assert_healthy();
}

/// VANILLA: `data/minecraft/enchantment/protection.json`:
/// `damage_protection` add `linear(1.0, 1.0)` -> `4` EPF per piece; 4 pieces = `16` EPF.
/// `LivingEntity.getDamageAfterMagicAbsorb` -> `CombatRules.getDamageAfterMagicAbsorb`:
/// `damage * (1.0 - 16.0 / 25.0) = damage * 0.36` (`64%` reduction after armor).
/// EXPECT: `diamond_sword` (7.0) vs full diamond + Protection IV deals
///   `after_armor(7.0, 20.0, 8.0) * (1.0 - 16.0 / 25.0)`.
/// DETECTS: Protection EPF ignored, capped below 16, or applied before armor.
#[tokio::test(start_paused = true)]
async fn protection_iv_full_set_reduces_damage_by_64_percent() {
    let b_items = [
        (HOTBAR0, "diamond_helmet", 1),
        (HOTBAR0 + 1, "diamond_chestplate", 1),
        (HOTBAR0 + 2, "diamond_leggings", 1),
        (HOTBAR0 + 3, "diamond_boots", 1),
    ];
    let f = controlled_duel(&[(HOTBAR0, "diamond_sword", 1)], &b_items).await;

    f.s.grant_operator(&f.b).await;
    enchant_mainhand(&f.s, &f.b, "protection", 4).await;
    f.s.tick(1).await;
    inv_click(&f.s, &f.b, HOTBAR0 as i16).await;
    inv_click(&f.s, &f.b, HEAD as i16).await;

    for (src, dst) in [
        (HOTBAR0 + 1, CHEST),
        (HOTBAR0 + 2, LEGS),
        (HOTBAR0 + 3, FEET),
    ] {
        inv_click(&f.s, &f.b, src as i16).await;
        inv_click(&f.s, &f.b, HOTBAR0 as i16).await;
        enchant_mainhand(&f.s, &f.b, "protection", 4).await;
        f.s.tick(1).await;
        inv_click(&f.s, &f.b, HOTBAR0 as i16).await;
        inv_click(&f.s, &f.b, dst as i16).await;
    }
    f.s.tick(CHARGE).await;

    f.a_hits(f.b.entity()).await;
    let after_arm = after_armor(7.0, 20.0, 8.0);
    let after_prot = after_arm * (1.0f32 - 16.0f32 / 25.0f32);
    assert_health(
        &f.b,
        20.0 - after_prot,
        "diamond sword vs full diamond Protection IV (16 EPF)",
    );
    f.a.assert_healthy();
    f.b.assert_healthy();
}

/// VANILLA: `data/minecraft/enchantment/feather_falling.json`:
/// `damage_protection` add `linear(3.0, 3.0)` = `12` EPF for `#minecraft:is_fall` only.
/// 13-block fall deals `10.0` raw fall damage -> `10.0 * (1.0 - 12.0 / 25.0) = 5.2`
/// (`20.0 - 5.2 = 14.8` HP). Melee punch does NOT match `#minecraft:is_fall`.
/// EXPECT: 13-block fall leaves `14.8` HP; melee punch vs `diamond_boots` (3 armor, 2 tough)
///   deals full `after_armor(1.0, 3.0, 2.0)` without Feather Falling reduction.
/// DETECTS: wrong Feather Falling EPF (not 12), Feather Falling reducing non-fall damage.
#[tokio::test(start_paused = true)]
async fn feather_falling_iv_reduces_fall_damage_only() {
    let f = controlled_duel(&[], &[(HOTBAR0, "diamond_boots", 1)]).await;
    f.s.grant_operator(&f.b).await;
    enchant_mainhand(&f.s, &f.b, "feather_falling", 4).await;
    f.s.tick(1).await;
    inv_click(&f.s, &f.b, HOTBAR0 as i16).await;
    inv_click(&f.s, &f.b, FEET as i16).await;
    f.s.tick(CHARGE).await;

    // 1. Punch B first: Feather Falling must NOT reduce melee damage.
    f.a_hits(f.b.entity()).await;
    assert_health(
        &f.b,
        20.0 - after_armor(1.0, 3.0, 2.0),
        "punch vs diamond_boots Feather Falling IV",
    );

    // 2. Reset B to 20 HP and perform a 13-block fall (10 raw fall dmg -> 5.2).
    f.s.fixture_vitals(&f.b, 20.0, 17, 0.0, 0.0).await;
    f.s.tick(25).await;
    let p = B_POS;
    step(&f.b, p, false);
    f.s.tick(1).await;
    let mut y = p[1];
    let peak = p[1] + 13.0;
    while y < peak {
        y = (y + 4.0).min(peak);
        step(&f.b, [p[0], y, p[2]], false);
        f.s.tick(1).await;
    }
    while y > p[1] + 1.0 {
        y -= 1.0;
        step(&f.b, [p[0], y, p[2]], false);
        f.s.tick(1).await;
    }
    step(&f.b, p, true);
    f.s.tick(2).await;

    let want = 20.0f32 - 10.0f32 * (1.0f32 - 12.0f32 / 25.0f32);
    assert_health(&f.b, want, "13-block fall with Feather Falling IV (12 EPF)");
    f.a.assert_healthy();
    f.b.assert_healthy();
}

/// VANILLA: `data/minecraft/enchantment/fire_protection.json`:
/// `damage_protection` add `linear(2.0, 2.0)` = `8` EPF for `#minecraft:is_fire`,
/// plus `Attributes.BURNING_TIME` `-0.15 * level` (`-0.60` at level IV).
/// `on_fire` (`1.0` dmg, `bypasses_armor`) is reduced to `1.0 * (1.0 - 8.0 / 25.0) = 0.68`,
/// and `LivingEntity.igniteForTicks` (`LivingEntity.java:4343`) scales a 160-tick fire
/// (`Fire Aspect II`) down to `ceil(160 * 0.4) = 64` ticks!
/// EXPECT: with `diamond_chestplate` (`fire_protection 4`) and a `wooden_sword` (`fire_aspect 2`) hit,
///   `FLAG_ONFIRE` clears well before 100 ticks (burned ~64t, only `40` and `20` fire hits)
///   and each `on_fire` hit deals `0.68` instead of `1.0`.
/// DETECTS: Fire Protection IV EPF wrong, or `burning_time` attribute not reducing burn duration.
#[tokio::test(start_paused = true)]
async fn fire_protection_iv_reduces_fire_damage_and_burn_time() {
    let f = controlled_duel(
        &[(HOTBAR0, "wooden_sword", 1)],
        &[(HOTBAR0, "diamond_chestplate", 1)],
    )
    .await;
    f.s.grant_operator(&f.a).await;
    f.s.grant_operator(&f.b).await;
    enchant_mainhand(&f.s, &f.a, "fire_aspect", 2).await;
    enchant_mainhand(&f.s, &f.b, "fire_protection", 4).await;
    f.s.tick(1).await;
    inv_click(&f.s, &f.b, HOTBAR0 as i16).await;
    inv_click(&f.s, &f.b, CHEST as i16).await;
    f.s.tick(CHARGE).await;

    let mb = f.b.mark();
    f.a_hits(f.b.entity()).await;
    let melee_dmg = after_armor(4.0, 8.0, 2.0);
    let hp_after_melee = health(&f.b);
    assert_eq!(
        hp_after_melee,
        20.0 - melee_dmg,
        "Fire Protection must not reduce melee hit"
    );
    assert_eq!(
        own_flags(&f.b).map(|flags| flags & 1),
        Some(1),
        "Fire Aspect ignites the target"
    );

    // 160 * 0.4 = 64 ticks -> burn ends by tick 70 (much shorter than 160t).
    f.s.tick(75).await;
    let ev = f.b.events_since(mb);
    assert_eq!(
        own_flags(&f.b).map(|b| b & 1),
        Some(0),
        "Fire Protection IV must extinguish 160t fire by tick 75"
    );
    let fire_hits = damage_type_names(&f.b, &ev, f.b.entity())
        .into_iter()
        .filter(|(_, k)| k == "minecraft:on_fire")
        .count();
    // The fire attempt at 60 remaining ticks falls within the melee hit's
    // cooldown. The next two attempts, at 40 and 20, both deal damage.
    assert_eq!(
        fire_hits, 2,
        "expected two on_fire hits during a 64-tick burn"
    );
    let per_hit = 1.0f32 * (1.0f32 - 8.0f32 / 25.0f32);
    let want_hp = (0..fire_hits).fold(hp_after_melee, |hp, _| hp - per_hit);
    assert_health(
        &f.b,
        want_hp,
        "on_fire damage reduced by Fire Protection IV (8 EPF)",
    );
    f.a.assert_healthy();
    f.b.assert_healthy();
}

/// VANILLA: `data/minecraft/enchantment/thorns.json` + `DamageEntity.java:23`:
/// `post_attack` on victim armor with `random_chance(0.15 * level)` (`0.45` at III)
/// deals `minecraft:thorns` damage (`Mth.randomBetween(1.0, 5.0)`) to the attacker
/// and adds `2.0` item damage (`change_item_damage`).
/// EXPECT: across 20 punches against `diamond_chestplate` (`thorns 3`), at least one
///   `minecraft:thorns` `DamageEvent` (with `cause == b.entity()`) hits A, A's health
///   drops by `[1.0, 5.0]` on proc, and B's chestplate takes extra durability wear (> 20).
/// DETECTS: Thorns III never proccing, wrong damage type/cause, missing extra armor wear.
#[tokio::test(start_paused = true)]
async fn thorns_iii_recoils_damage_and_wears_armor() {
    let f = controlled_duel(&[], &[(HOTBAR0, "diamond_chestplate", 1)]).await;
    f.s.grant_operator(&f.b).await;
    enchant_mainhand(&f.s, &f.b, "thorns", 3).await;
    f.s.tick(1).await;
    inv_click(&f.s, &f.b, HOTBAR0 as i16).await;
    inv_click(&f.s, &f.b, CHEST as i16).await;
    f.s.tick(CHARGE).await;

    let ma = f.a.mark();
    for _ in 0..20 {
        f.s.fixture_vitals(&f.a, 20.0, 17, 0.0, 0.0).await;
        f.s.fixture_vitals(&f.b, 20.0, 17, 0.0, 0.0).await;
        f.s.tick(21).await;
        let pre = health(&f.a);
        let m_hit = f.a.mark();
        f.a_hits(f.b.entity()).await;
        let hit_ev = f.a.events_since(m_hit);
        if !damage_events(&hit_ev, f.a.entity()).is_empty() {
            let dmg = pre - health(&f.a);
            assert!(
                (1.0..=5.0).contains(&dmg),
                "Thorns damage must be in [1.0, 5.0], got {dmg}"
            );
        }
    }
    let eva = f.a.events_since(ma);
    let thorns_idx =
        f.a.st()
            .registry_index("minecraft:damage_type", "minecraft:thorns")
            .expect("thorns damage_type");
    let thorns_events: Vec<_> = damage_events(&eva, f.a.entity())
        .into_iter()
        .filter(|(ty, cause, ..)| *ty == thorns_idx && *cause == f.b.entity())
        .collect();
    assert!(
        !thorns_events.is_empty(),
        "expected at least one minecraft:thorns proc in 20 hits (p=0.45 -> miss prob 6e-6):\n{}",
        quiet(&eva)
    );
    let chest_dmg = slot_damage(&f.b, CHEST).expect("chestplate present");
    assert!(
        chest_dmg >= 20 + 2 * (thorns_events.len() as i32),
        "Thorns proc must wear chestplate by +2 extra durability per proc: chest_dmg={chest_dmg}, procs={}",
        thorns_events.len()
    );
    f.a.assert_healthy();
    f.b.assert_healthy();
}

/// VANILLA: `data/minecraft/enchantment/efficiency.json` + `LevelBasedValue.LevelsSquared`
/// (`LevelBasedValue.java:113`) + `Player.getDestroySpeed` (`Player.java:592-596`):
/// Efficiency V adds `5^2 + 1 = 26.0` to `Attributes.MINING_EFFICIENCY` when
/// `item_speed > 1.0F`:
/// - `deepslate` (`hardness = 3.0`, diamond pickaxe base `8.0`):
///   `(8.0 + 26.0) / 3.0 / 30 = 0.37777778` -> breaks at `k = 1` (`k = 0` rejected; unenchanted needs `k = 7`)
/// - `netherrack` (`hardness = 0.4`, diamond pickaxe base `8.0`):
///   `(8.0 + 26.0) / 0.4 / 30 = 2.8333333 >= 1.0` -> instant break on `START_DESTROY_BLOCK` alone!
/// EXPECT: with `diamond_pickaxe` + `efficiency 5`, `deepslate` rejects `k = 0` and breaks at `k = 1`,
///   and `netherrack` breaks instantly on `START_DESTROY_BLOCK`.
/// DETECTS: Efficiency V not adding `level^2 + 1 = 26.0`, missing timed speedup or instant-mine threshold.
#[tokio::test(start_paused = true)]
async fn efficiency_v_speeds_up_timed_and_enables_instant_mining() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("EffMiner").await;
    let observer = s.join("MineWatcher").await;
    s.fixture_inventory(&a, &[(HOTBAR0, "diamond_pickaxe", 1)])
        .await;
    a.move_to(block_util::STAND, true);
    s.tick(1).await;
    s.grant_operator(&a).await;
    enchant_mainhand(&s, &a, "efficiency", 5).await;
    s.tick(1).await;

    // Reference check: deepslate hardness 3.0, diamond pickaxe 8.0 + 26.0 = 34.0 -> p = 0.37777778 -> k = 1.
    let base_p = reference::progress(
        "diamond_pickaxe",
        reference::facts("deepslate"),
        Mods::default(),
    );
    let eff_p = base_p * (8.0 + 26.0) / 8.0;
    assert_eq!(reference::stop_ticks(eff_p), Some(1));
    let miner_id = a.entity();

    // 1. Inspect the same-tick STOP before the delayed destroy ticker can run.
    let early = block_util::P;
    s.fixture_block(early, "deepslate", &[]).await;
    s.tick(1).await;
    let ds = vanilla::default_state("deepslate");
    assert_eq!(
        block_util::block_at(&a, early),
        ds,
        "fresh deepslate for same-tick STOP"
    );
    let mark = observer.mark();
    block_util::start(&a, early, 1);
    s.settle().await;
    assert!(
        block_util::destruction(&observer.events_since(mark), early)
            .iter()
            .any(|&(_, id, stage)| id == miner_id && stage == (eff_p * 10.0) as i8),
        "START must report the initial Efficiency V crack stage"
    );
    let mark = observer.mark();
    block_util::stop(&a, early, 2);
    s.settle().await;
    assert!(
        !block_util::destruction(&observer.events_since(mark), early)
            .iter()
            .any(|&(_, id, stage)| id == miner_id && stage == -1),
        "same-tick STOP must leave the crack animation active"
    );

    // 2. Use a separate target so delayed destroy from the first STOP
    // cannot make the k=1 probe pass.
    let [x, y, z] = early;
    let timed = [x, y, z + 1];
    s.fixture_block(timed, "deepslate", &[]).await;
    s.tick(1).await;
    block_util::start(&a, timed, 3);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_util::block_at(&a, timed),
        ds,
        "deepslate must be intact before timed STOP"
    );
    let mark = observer.mark();
    block_util::stop(&a, timed, 4);
    s.settle().await;
    assert!(
        block_util::destruction(&observer.events_since(mark), timed)
            .iter()
            .any(|&(_, id, stage)| id == miner_id && stage == -1),
        "STOP at k=1 must clear the cracks immediately"
    );
    s.tick(1).await; // ServerChunkCache broadcasts block updates during its tick.
    assert_eq!(
        block_util::block_at(&a, timed),
        0,
        "deepslate must break at k=1 with Efficiency V"
    );

    // 3. Netherrack: instant mine on START alone.
    let instant = [x, y, z - 1];
    s.fixture_block(instant, "netherrack", &[]).await;
    s.tick(1).await;
    assert_eq!(
        block_util::block_at(&a, instant),
        vanilla::default_state("netherrack")
    );
    block_util::start(&a, instant, 5);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_util::block_at(&a, instant),
        0,
        "netherrack must insta-mine on START with Efficiency V"
    );
    a.assert_healthy();
    observer.assert_healthy();
}

/// VANILLA: `data/minecraft/enchantment/unbreaking.json` + `RemoveBinomial.java`:
/// for tools, `remove_binomial` skips durability damage with probability
/// `level / (level + 1)` -> `3 / 4 = 0.75` at Unbreaking III.
/// EXPECT: mining 40 `netherrack` blocks (instant mine) with `diamond_pickaxe`
///   (`efficiency 5` + `unbreaking 3`) yields `0 < damage < 40`.
/// DETECTS: Unbreaking III ignored (always 40 damage) or 100% unbreakable (0 damage).
#[tokio::test(start_paused = true)]
async fn unbreaking_iii_skips_tool_durability_damage() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Unbreaker").await;
    s.fixture_inventory(&a, &[(HOTBAR0, "diamond_pickaxe", 1)])
        .await;
    a.move_to(block_util::STAND, true);
    s.tick(1).await;
    s.grant_operator(&a).await;
    enchant_mainhand(&s, &a, "efficiency", 5).await;
    enchant_mainhand(&s, &a, "unbreaking", 3).await;
    s.tick(1).await;

    for i in 1..=40i32 {
        s.fixture_block(block_util::P, "netherrack", &[]).await;
        s.tick(1).await;
        block_util::start(&a, block_util::P, i);
        s.settle().await;
        s.tick(1).await;
        assert_eq!(
            block_util::block_at(&a, block_util::P),
            0,
            "netherrack #{i} must break"
        );
    }

    let dmg = slot_damage(&a, HOTBAR0).expect("pickaxe in hotbar 0");
    assert!(
        dmg > 0 && dmg < 40,
        "Unbreaking III (skip prob 0.75) over 40 blocks must yield 0 < damage < 40; got {dmg}"
    );
    a.assert_healthy();
}

/// VANILLA: `data/minecraft/enchantment/respiration.json` + `LivingEntity.decreaseAirSupply`
/// (`LivingEntity.java:596-607`):
/// Respiration III adds `3.0` to `Attributes.OXYGEN_BONUS`, so air decreases only when
/// `random.nextDouble() < 1.0 / (3.0 + 1.0) = 0.25` per underwater tick.
/// EXPECT: submerged for `325` ticks wearing `diamond_helmet` (`respiration 3`),
///   air loss is strictly slower than 1/tick (air stays `> 150`, vs `-20`/drowning without
///   Respiration) and ZERO `minecraft:drown` damage occurs.
/// DETECTS: Respiration III ignored, drowning at tick 320 despite Respiration III.
#[tokio::test(start_paused = true)]
async fn respiration_iii_delays_underwater_air_loss_and_drowning() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Diver").await;
    s.fixture_inventory(&a, &[(HOTBAR0, "diamond_helmet", 1)])
        .await;
    s.grant_operator(&a).await;
    enchant_mainhand(&s, &a, "respiration", 3).await;
    s.tick(1).await;
    inv_click(&s, &a, HOTBAR0 as i16).await;
    inv_click(&s, &a, HEAD as i16).await;
    for y in 61..=63 {
        s.fixture_block([0, y, 0], "water", &[("level", "0")]).await;
    }
    s.tick(2).await;

    let m = a.mark();
    step(&a, [0.5, 61.0, 0.5], true);
    s.tick(325).await;

    let ev = a.events_since(m);
    assert!(
        !damage_type_names(&a, &ev, a.entity())
            .iter()
            .any(|(_, k)| k == "minecraft:drown"),
        "Respiration III must prevent drowning within 325 ticks:\n{}",
        quiet(&ev)
    );
    let last_air = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == a.entity() => {
                values.iter().find_map(|(k, v)| match (k, v) {
                    (1, MetaValue::Int(air)) => Some(*air),
                    _ => None,
                })
            }
            _ => None,
        })
        .last()
        .expect("air supply updates while underwater");
    assert!(
        last_air > 150 && last_air < 300,
        "Respiration III (0.25 drain chance) over 325 ticks must leave 150 < air < 300; got {last_air}"
    );
    a.assert_healthy();
}
