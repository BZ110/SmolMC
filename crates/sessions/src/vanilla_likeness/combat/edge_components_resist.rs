//! `damage_resistant` on armor (wear skipped, damage still reduced),
//! `death_protection` on non-totem items and a totem without it, and the
//! positive Blast / Projectile Protection cases with deterministic
//! `/damage` sources. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/item/component/DamageResistant.java` `isResistantTo`
//!   (`types.contains(source.typeHolder())`), `world/item/ItemStack.java`
//!   `canBeHurtBy`, `world/entity/LivingEntity.java` `doHurtEquipment`
//!   (`(int) max(1, damage / 4)` per piece unless `!canBeHurtBy`),
//!   `getDamageAfterArmorAbsorb` (armor reduction independent of wear),
//!   `world/damagesource/CombatRules.java`.
//! - `world/entity/LivingEntity.java` `checkTotemDeathProtection` (hands
//!   in `InteractionHand.values()` order MAIN_HAND, OFF_HAND; first stack
//!   with DEATH_PROTECTION: `copy`, `shrink(1)`, `setHealth(1.0F)`,
//!   `applyEffects`, entity event 35; no component → death),
//!   `world/item/component/DeathProtection.java` (`death_effects`, default
//!   empty), `world/item/consume_effects/{ApplyStatusEffectsConsumeEffect,
//!   ClearAllStatusEffectsConsumeEffect}.java` (`nextFloat() >= probability`
//!   skips; probability 0 always skips), `world/effect/MobEffectInstance.java`
//!   `Details.create` (`show_icon` defaults to `show_particles`),
//!   `network/protocol/game/ClientboundUpdateMobEffectPacket.java` flags
//!   (ambient 1, visible 2, icon 4, blend 8; `ServerPlayer.onEffectAdded`
//!   blend true), `LivingEntity.updateSynchronizedMobEffectParticles`
//!   (DATA_EFFECT_AMBIENCE_ID index 11 = `areAllEffectsAmbient`).
//! - `data/minecraft/enchantment/{blast,projectile}_protection.json`
//!   (EPF `2 * level` for `#is_explosion` / `#is_projectile`),
//!   `LivingEntity.getDamageAfterMagicAbsorb`,
//!   `CombatRules.getDamageAfterMagicAbsorb`.
//! - `world/entity/player/Player.java` `hurtServer` (EASY: `min(d/2 + 1,
//!   d)` when `scalesWithDifficulty`), `data/minecraft/damage_type/
//!   {explosion,arrow}.json` (`always` / `when_caused_by_living_non_player`).
//! - `server/commands/DamageCommand.java` (`by <entity>`: causing and direct
//!   entity).
use super::edge_components_support::*;
use super::edge_death_common::weaken;
use super::edge_defense_support::{health_values, own_absorption, removed, wear};
use super::edge_effects_support::effect_packets;
use super::edge_melee_support::{arena, dual_cases, p};
use super::formulas::after_armor;
use super::pvp_support::combat_kills;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Component, HolderSetRef};

/// VANILLA: a diamond chestplate (8 armor, 2 toughness) with
///   `damage_resistant={types:"minecraft:player_attack"}`: the 7.0 sword
///   hit is still reduced by its armor, but `doHurtEquipment` skips it.
/// EXPECT: health `20 - after_armor(7, 8, 2)`; chestplate damage 0.
/// DETECTS: resistance treated as damage immunity, or ignored for wear.
async fn resistant_to_melee(b: &Backend) {
    let chest = "diamond_chestplate[damage_resistant={types:\"minecraft:player_attack\"}]";
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(HOTBAR0, "diamond_sword", 1)]),
        p(B_POS, YAW_NEG_X, &[(CHEST, chest, 1)]),
        None,
    )
    .await;
    expect_component(
        b,
        &f.d,
        CHEST,
        "damage_resistant",
        |c| matches!(c, Component::DamageResistant(HolderSetRef::Direct(v)) if v.len() == 1),
    )
    .await;
    hit(b, &f.a, &f.d).await;
    assert_health(
        &f.d,
        20.0f32 - after_armor(7.0, 8.0, 2.0),
        "armor still reduces the hit",
    );
    assert_eq!(
        wear(b, &f.d, &[CHEST]).await,
        vec![Some(0)],
        "resistant chestplate not worn"
    );
    f.d.assert_healthy();
}

/// VANILLA: `/damage PvpDefender 10 minecraft:explosion` at EASY →
///   `min(10/2 + 1, 10)` = 6 (`always` scaling); explosion is not in
///   `bypasses_armor`. Armor: resistant diamond chestplate (8, 2) + plain
///   diamond leggings (6, 2) = (14, 4). `hurtArmor(6)` wears each eligible
///   piece `(int) max(1, 1.5)` = 1; the chestplate (`#is_explosion`) is
///   skipped.
/// EXPECT: health `20 - after_armor(6, 14, 4)`; chestplate 0, leggings 1.
/// DETECTS: tag sets not resolved, resistance on one piece skipping all.
async fn resistant_to_explosion(b: &Backend) {
    let chest = "diamond_chestplate[damage_resistant={types:\"#minecraft:is_explosion\"}]";
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[]),
        p(
            B_POS,
            YAW_NEG_X,
            &[(CHEST, chest, 1), (LEGS, "diamond_leggings", 1)],
        ),
        None,
    )
    .await;
    expect_component(b, &f.d, CHEST, "damage_resistant", |c| {
        *c == Component::DamageResistant(HolderSetRef::Tag("minecraft:is_explosion".into()))
    })
    .await;
    assert_easy(&f.d);
    damage_cmd(b, &f.d, &format!("{D_NAME} 10 minecraft:explosion")).await;
    b.tick_bulk(2).await;
    assert_health(
        &f.d,
        20.0f32 - after_armor(6.0, 14.0, 4.0),
        "explosion 6.0 through 14 armor / 4 toughness",
    );
    assert_eq!(
        wear(b, &f.d, &[CHEST, LEGS]).await,
        vec![Some(0), Some(1)],
        "chest skipped, leggings worn 1"
    );
    f.d.assert_healthy();
}

/// Weakens the defender to 7.0 and lands a 7.0 diamond sword hit (exactly
/// lethal: `isDeadOrDying` is `health <= 0`). Returns the defender's and
/// attacker's events from the hit on, after 3 more ticks.
async fn lethal_hit(b: &Backend, f: &super::edge_melee_support::Arena) -> (Vec<Event>, Vec<Event>) {
    weaken(b, &f.d, &f.d, D_NAME, 7.0).await;
    let dm = f.d.mark();
    let am = f.a.mark();
    hit(b, &f.a, &f.d).await;
    b.tick(3).await;
    (f.d.events_since(dm), f.a.events_since(am))
}

/// VANILLA: `stick[death_protection={}]` x2 in the off hand: the lethal hit
///   finds the component, shrinks the stack to 1, sets health 1.0, applies
///   no effects and broadcasts event 35. Nothing heals, so the first
///   SetHealth after the hit is 1.0.
/// EXPECT: event 35 at both clients; no PlayerCombatKill; first SetHealth
///   1.0; one stick left; no UpdateMobEffect for the defender.
/// DETECTS: death protection only for totems, the totem's effects applied
///   for any protector, the whole stack consumed.
async fn empty_protection(b: &Backend) {
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(HOTBAR0, "diamond_sword", 1)]),
        p(
            B_POS,
            YAW_NEG_X,
            &[(OFFHAND, "stick[death_protection={}]", 2)],
        ),
        None,
    )
    .await;
    expect_component(b, &f.d, OFFHAND, "death_protection", |c| {
        *c == Component::DeathProtection(vec![])
    })
    .await;
    let (de, ae) = lethal_hit(b, &f).await;
    let did = f.d.entity();
    assert!(
        entity_events(&de, did).contains(&35) && entity_events(&ae, did).contains(&35),
        "event 35 to self and tracker: {}",
        quiet(&de)
    );
    assert!(combat_kills(&de).is_empty(), "no death");
    assert_eq!(
        health_values(&de).first().copied(),
        Some(1.0),
        "first SetHealth after the pop: {:?}",
        health_values(&de)
    );
    assert!(
        de.iter()
            .all(|e| !matches!(e.pkt, Cb::UpdateMobEffect { id, .. } if id == did)),
        "no death effects: {}",
        quiet(&de)
    );
    b.refresh_inventory(&f.d).await;
    let st = f.d.st();
    assert_eq!(
        (st.inventory[OFFHAND].name(), st.inventory[OFFHAND].count),
        ("stick", 1),
        "one protector consumed"
    );
    drop(st);
    f.d.assert_healthy();
}

/// VANILLA: a protector with `apply_effects` of Speed III (amplifier 2,
///   200 ticks, `ambient: true`, `show_icon: false`, particles default
///   true): `addEffect` → `ServerPlayer.onEffectAdded` sends UpdateMobEffect
///   flags ambient | visible | blend = 11. The next effect tick sets
///   DATA_EFFECT_AMBIENCE_ID (11) to true (all effects ambient; the pop
///   cleared nothing), seen by trackers.
/// EXPECT: own UpdateMobEffect (speed, 2, 200, 11); the attacker sees index
///   11 = true for the defender within 10 ticks; first SetHealth 1.0.
/// DETECTS: custom death effects ignored, ambient / icon flags lost.
async fn ambient_effect(b: &Backend) {
    let item = "stick[death_protection={death_effects:[{type:\"minecraft:apply_effects\",effects:[{id:\"minecraft:speed\",amplifier:2,duration:200,ambient:true,show_icon:false}]}]}]";
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(HOTBAR0, "diamond_sword", 1)]),
        p(B_POS, YAW_NEG_X, &[(OFFHAND, item, 1)]),
        None,
    )
    .await;
    expect_component(
        b,
        &f.d,
        OFFHAND,
        "death_protection",
        |c| matches!(c, Component::DeathProtection(v) if v.len() == 1),
    )
    .await;
    let (de, _) = lethal_hit(b, &f).await;
    let did = f.d.entity();
    let speed: Vec<_> = effect_packets(&de, did, "speed")
        .into_iter()
        .map(|(_, a, d, fl)| (a, d, fl))
        .collect();
    assert_eq!(
        speed,
        vec![(2, 200, 11)],
        "speed from the protector: (amplifier, duration, flags)"
    );
    assert_eq!(
        health_values(&de).first().copied(),
        Some(1.0),
        "health set to 1.0"
    );
    b.until(&f.a, 10, "tracker sees the ambient flag (index 11)", |st| {
        st.entities.get(&did).and_then(|e| e.meta.get(&11)) == Some(&MetaValue::Bool(true))
    })
    .await;
    f.d.assert_healthy();
}

/// VANILLA: `clear_all_effects` then `apply_effects` with probability 0.0:
///   `removeAllEffects` removes the pre-existing Strength (RemoveMobEffect),
///   and `nextFloat() >= 0.0` always skips the Speed.
/// EXPECT: one RemoveMobEffect strength; no UpdateMobEffect speed; first
///   SetHealth 1.0.
/// DETECTS: probability ignored, clear-all skipped for non-totems.
async fn clear_then_never(b: &Backend) {
    let item = "stick[death_protection={death_effects:[{type:\"minecraft:clear_all_effects\"},{type:\"minecraft:apply_effects\",effects:[{id:\"minecraft:speed\",duration:200}],probability:0.0f}]}]";
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(HOTBAR0, "diamond_sword", 1)]),
        p(B_POS, YAW_NEG_X, &[(OFFHAND, item, 1)]),
        None,
    )
    .await;
    expect_component(
        b,
        &f.d,
        OFFHAND,
        "death_protection",
        |c| matches!(c, Component::DeathProtection(v) if v.len() == 2),
    )
    .await;
    super::pvp_layers::effect(b, &f.d, D_NAME, "strength", 0).await;
    let (de, _) = lethal_hit(b, &f).await;
    let did = f.d.entity();
    assert_eq!(
        removed(&de, did, "strength"),
        1,
        "strength cleared: {}",
        quiet(&de)
    );
    assert!(
        effect_packets(&de, did, "speed").is_empty(),
        "probability 0 never applies"
    );
    assert_eq!(
        health_values(&de).first().copied(),
        Some(1.0),
        "health set to 1.0"
    );
    f.d.assert_healthy();
}

/// VANILLA: `totem_of_undying[!death_protection]` has no DEATH_PROTECTION,
///   so `checkTotemDeathProtection` returns false and the player dies.
/// EXPECT: PlayerCombatKill for the defender; no event 35; a SetHealth 0.0;
///   no absorption granted.
/// DETECTS: protection keyed on the totem item instead of the component.
async fn totem_without_component(b: &Backend) {
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(HOTBAR0, "diamond_sword", 1)]),
        p(
            B_POS,
            YAW_NEG_X,
            &[(OFFHAND, "totem_of_undying[!death_protection]", 1)],
        ),
        None,
    )
    .await;
    b.refresh_inventory(&f.d).await;
    let gone = f.d.st().inventory[OFFHAND]
        .removed
        .contains(&vanilla::component_id("death_protection"));
    assert!(
        gone,
        "PRECONDITION death_protection removed: {}",
        slot_show(&f.d, OFFHAND)
    );
    let (de, _) = lethal_hit(b, &f).await;
    let did = f.d.entity();
    assert_eq!(
        combat_kills(&de)
            .iter()
            .filter(|(id, _)| *id == did)
            .count(),
        1,
        "defender dies: {}",
        quiet(&de)
    );
    assert!(!entity_events(&de, did).contains(&35), "no totem event");
    assert!(
        health_values(&de).contains(&0.0),
        "SetHealth 0: {:?}",
        health_values(&de)
    );
    assert_ne!(own_absorption(&f.d), Some(8.0), "no totem absorption");
    f.d.assert_healthy();
}

/// VANILLA: hands are checked MAIN_HAND first. A main-hand
///   `stick[death_protection={}]` is used even with a real totem in the
///   off hand: no effects (no Regeneration), health 1.0, totem kept.
/// EXPECT: main hand empty; off-hand totem still present; no
///   UpdateMobEffect; first SetHealth 1.0.
/// DETECTS: totem items preferred over the component, off hand first.
async fn mainhand_component_first(b: &Backend) {
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(HOTBAR0, "diamond_sword", 1)]),
        p(
            B_POS,
            YAW_NEG_X,
            &[
                (HOTBAR0, "stick[death_protection={}]", 1),
                (OFFHAND, "totem_of_undying", 1),
            ],
        ),
        None,
    )
    .await;
    expect_component(b, &f.d, HOTBAR0, "death_protection", |c| {
        *c == Component::DeathProtection(vec![])
    })
    .await;
    let (de, _) = lethal_hit(b, &f).await;
    let did = f.d.entity();
    assert!(entity_events(&de, did).contains(&35), "pop: {}", quiet(&de));
    assert!(
        de.iter()
            .all(|e| !matches!(e.pkt, Cb::UpdateMobEffect { id, .. } if id == did)),
        "no totem effects: {}",
        quiet(&de)
    );
    assert_eq!(
        health_values(&de).first().copied(),
        Some(1.0),
        "health 1.0, no regeneration"
    );
    b.refresh_inventory(&f.d).await;
    let st = f.d.st();
    assert!(
        st.inventory[HOTBAR0].is_empty(),
        "main-hand protector consumed: {}",
        st.inventory[HOTBAR0].show()
    );
    assert_eq!(
        st.inventory[OFFHAND].name(),
        "totem_of_undying",
        "off-hand totem kept"
    );
    drop(st);
    f.d.assert_healthy();
}

/// VANILLA: Blast Protection IV on a diamond chestplate (8, 2): EPF
///   `2 * 4` = 8 for `#is_explosion` (not `bypasses_invulnerability`).
///   `/damage ... 10 minecraft:explosion` at EASY → 6.0; armor first, then
///   `damage * (1 - 8/25)`.
/// EXPECT: health `20 - after_epf(after_armor(6, 8, 2), 8)`.
/// DETECTS: Blast Protection not applied to explosions, EPF before armor.
async fn blast_protection(b: &Backend) {
    let chest = "diamond_chestplate[enchantments={\"minecraft:blast_protection\":4}]";
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[]),
        p(B_POS, YAW_NEG_X, &[(CHEST, chest, 1)]),
        None,
    )
    .await;
    assert_easy(&f.d);
    damage_cmd(b, &f.d, &format!("{D_NAME} 10 minecraft:explosion")).await;
    b.tick_bulk(2).await;
    assert_health(
        &f.d,
        20.0f32 - after_epf(after_armor(6.0, 8.0, 2.0), 8.0),
        "explosion vs Blast Protection IV",
    );
    f.d.assert_healthy();
}

/// VANILLA: Projectile Protection IV (EPF 8 for `#is_projectile`);
///   `/damage PvpDefender 10 minecraft:arrow by PvpAttacker`: caused by a
///   player → no difficulty scaling (`when_caused_by_living_non_player`).
/// EXPECT: health `20 - after_epf(after_armor(10, 8, 2), 8)`; one `arrow`
///   DamageEvent.
/// DETECTS: Projectile Protection keyed on a projectile entity rather than
///   the damage type tag; scaling applied for a player cause.
async fn projectile_protection(b: &Backend) {
    let chest = "diamond_chestplate[enchantments={\"minecraft:projectile_protection\":4}]";
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[]),
        p(B_POS, YAW_NEG_X, &[(CHEST, chest, 1)]),
        None,
    )
    .await;
    let m = f.d.mark();
    damage_cmd(b, &f.d, &format!("{D_NAME} 10 minecraft:arrow by {A_NAME}")).await;
    b.tick_bulk(2).await;
    let de = f.d.events_since(m);
    assert_eq!(
        super::edge_defense_support::dtype_names(&f.d, &de, f.d.entity()),
        vec!["minecraft:arrow".to_string()],
        "arrow DamageEvent"
    );
    assert_health(
        &f.d,
        20.0f32 - after_epf(after_armor(10.0, 8.0, 2.0), 8.0),
        "arrow vs Projectile Protection IV",
    );
    f.d.assert_healthy();
}

dual_cases! {
    damage_resistant_player_attack_chestplate_reduces_but_is_not_worn: resistant_to_melee();
    damage_resistant_is_explosion_skips_only_that_piece: resistant_to_explosion();
    empty_death_protection_stick_pops_to_one_health_without_effects: empty_protection();
    death_protection_ambient_speed_effect_flags_and_tracker_ambience: ambient_effect();
    death_protection_clear_all_and_probability_zero: clear_then_never();
    totem_without_death_protection_component_dies: totem_without_component();
    mainhand_death_protection_component_used_before_offhand_totem: mainhand_component_first();
    blast_protection_iv_reduces_command_explosion: blast_protection();
    projectile_protection_iv_reduces_command_arrow: projectile_protection();
}
