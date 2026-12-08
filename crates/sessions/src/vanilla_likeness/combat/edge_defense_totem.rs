//! Totem of Undying edge cases: the exact lethality boundary after the whole
//! mitigation pipeline, what the first synced health is, the absorption
//! metadata index, the protection the effects give afterwards, and the
//! damage window it leaves behind. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/LivingEntity.java` `hurtServer` (`isDeadOrDying()` after
//!   `actuallyHurt`, then `checkTotemDeathProtection`), `checkTotemDeathProtection`
//!   (hands in `InteractionHand.values()` order; `itemStack.shrink(1)`;
//!   `setHealth(1.0F)`; `protection.applyEffects`; entity event 35),
//!   `isDeadOrDying` (`getHealth() <= 0.0F`), `tickEffects`.
//! - `world/item/component/DeathProtection.java` `TOTEM_OF_UNDYING`:
//!   ClearAllStatusEffects, then Regeneration 900 amp 1, Absorption 100
//!   amp 1, Fire Resistance 800 amp 0.
//! - `world/effect/RegenerationMobEffect.java` (`50 >> amp`; heals when
//!   `duration % 25 == 0`, true for 900 on the first effect tick),
//!   `world/effect/AbsorptionMobEffect.java` `onEffectStarted`
//!   (`max(current, 4 * (1 + amp))` = 8).
//! - `server/level/ServerPlayer.java` `doTick`: `super.tick()` (effects)
//!   runs before the `lastSentHealth` comparison that sends SetHealth.
//! - `world/entity/{Entity,LivingEntity,Avatar,player/Player}.java` entity
//!   data order: Player absorption is index 17.
use super::edge_defense_support::*;
use super::formulas::after_armor;
use super::pvp_layers::{hit, prepare};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// VANILLA: health 7.0 minus a 7.0 diamond sword hit is exactly 0.0;
///   `isDeadOrDying` is `health <= 0` → the off-hand totem pops. The pop
///   happens while the attack packet is handled; at the next player tick
///   `tickEffects` applies Regeneration II (duration 900, `900 % 25 == 0`,
///   heal 1.0) before `ServerPlayer.doTick` compares `lastSentHealth`, so
///   the first SetHealth after the hit carries 2.0 and none carries 1.0 or
///   0.0. Absorption II sets `DATA_PLAYER_ABSORPTION_ID` (17) to 8.0.
/// EXPECT: off-hand slot empty; entity event 35 at both clients; no
///   PlayerCombatKill; first post-hit SetHealth exactly 2.0; absorption
///   (index 17) 8.0.
/// DETECTS: `< 0` instead of `<= 0`; a SetHealth 1.0 sent before effects
///   tick; Regeneration not healing on its first tick; absorption synced at
///   the wrong entity-data index.
async fn exact_lethal_pops(b: &Backend) {
    let (a, d) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "diamond_sword", 1)],
        &[(OFFHAND, "totem_of_undying", 1)],
    )
    .await;
    set_health(b, &d, DEFENDER, 7.0).await;
    let dm = d.mark();
    let (ae, _) = hit(b, &a, &d).await;
    b.tick(2).await;
    let de = d.events_since(dm);
    assert!(
        entity_events(&ae, d.entity()).contains(&35),
        "attacker sees totem event 35: {}",
        quiet(&ae)
    );
    assert!(
        entity_events(&de, d.entity()).contains(&35),
        "defender sees totem event 35: {}",
        quiet(&de)
    );
    assert!(
        !de.iter()
            .any(|e| matches!(e.pkt, Cb::PlayerCombatKill { .. })),
        "totem prevents death"
    );
    let after = health_values(&de);
    b.refresh_inventory(&d).await;
    assert!(
        d.st().inventory[OFFHAND].is_empty(),
        "off-hand totem consumed: {}",
        slot_show(&d, OFFHAND)
    );
    assert_eq!(
        after.first().copied(),
        Some(2.0),
        "first SetHealth after the pop (Regeneration II healed before sync): {after:?}"
    );
    assert!(
        !after.contains(&1.0) && !after.contains(&0.0),
        "no SetHealth 1.0 or 0.0 after the pop: {after:?}"
    );
    assert_eq!(
        own_absorption(&d),
        Some(8.0),
        "Absorption II amount at Player absorption index 17"
    );
    a.assert_healthy();
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn exactly_lethal_hit_pops_totem_and_first_health_is_two() {
    let b = Backend::smolmc(Spec::survival()).await;
    exact_lethal_pops(&b).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_exactly_lethal_hit_pops_totem_and_first_health_is_two() {
    let b = Backend::stock("smolmc-flat").await;
    exact_lethal_pops(&b).await;
}

/// VANILLA: `isDeadOrDying` is `health <= 0.0F` on the float health after
///   `setHealth(getHealth() - dmg)`. Health one ulp above 7.0
///   (7.0000005) minus 7.0 is 4.7683716e-7 > 0: no totem.
/// EXPECT: health exactly `next_up(7.0) - 7.0`, totem still in the off hand,
///   no entity event 35.
/// DETECTS: rounding health before the lethality test; totem popping on
///   low but positive health.
#[tokio::test(start_paused = true)]
async fn hit_leaving_one_ulp_does_not_pop_totem() {
    let b = Backend::smolmc(Spec::survival()).await;
    let (a, d) = prepare(
        &b,
        YAW_NEG_X,
        &[(HOTBAR0, "diamond_sword", 1)],
        &[(OFFHAND, "totem_of_undying", 1)],
    )
    .await;
    let h = f32::from_bits(7.0f32.to_bits() + 1);
    set_health(&b, &d, DEFENDER, h).await;
    let (_ae, de) = hit(&b, &a, &d).await;
    assert_health(&d, h - 7.0, "one ulp of health survives");
    assert!(
        !entity_events(&de, d.entity()).contains(&35),
        "no totem: {}",
        quiet(&de)
    );
    b.refresh_inventory(&d).await;
    assert_eq!(
        d.st().inventory[OFFHAND].name(),
        "totem_of_undying",
        "totem kept"
    );
    d.assert_healthy();
}

/// VANILLA: lethality is judged after `getDamageAfterArmorAbsorb`: with full
///   diamond armor the 7.0 sword hit deals `after_armor(7, 20, 8)`. Health
///   equal to that value reaches exactly 0 → totem; one ulp more survives.
/// EXPECT: `exact` → event 35, totem consumed; `exact + 1 ulp` → health
///   exactly the ulp difference, totem kept, no event 35.
/// DETECTS: totem decision taken on the pre-armor damage.
async fn lethal_after_armor(extra_ulp: bool) {
    let b = Backend::smolmc(Spec::survival()).await;
    let mut items = DIAMOND_SET.to_vec();
    items.push((OFFHAND, "totem_of_undying", 1));
    let (a, d) = prepare(&b, YAW_NEG_X, &[(HOTBAR0, "diamond_sword", 1)], &items).await;
    let dmg = after_armor(7.0, 20.0, 8.0);
    let h = if extra_ulp {
        f32::from_bits(dmg.to_bits() + 1)
    } else {
        dmg
    };
    set_health(&b, &d, DEFENDER, h).await;
    let (_ae, de) = hit(&b, &a, &d).await;
    b.refresh_inventory(&d).await;
    if extra_ulp {
        assert_health(&d, h - dmg, "one ulp above the armored damage survives");
        assert!(
            !entity_events(&de, d.entity()).contains(&35),
            "no totem: {}",
            quiet(&de)
        );
        assert_eq!(
            d.st().inventory[OFFHAND].name(),
            "totem_of_undying",
            "totem kept"
        );
    } else {
        assert!(
            entity_events(&de, d.entity()).contains(&35),
            "armored damage equal to health pops the totem: {}",
            quiet(&de)
        );
        assert!(d.st().inventory[OFFHAND].is_empty(), "totem consumed");
    }
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn armored_damage_equal_to_health_pops_totem() {
    lethal_after_armor(false).await;
}
#[tokio::test(start_paused = true)]
async fn armored_damage_one_ulp_below_health_keeps_totem() {
    lethal_after_armor(true).await;
}

/// VANILLA: Fire Resistance I (800 ticks) from the totem makes every later
///   `is_fire` hurtServer return false (`lava`, `on_fire`). A lava hit of
///   4.0 at health 3.0 pops the totem; the player stays in lava.
/// EXPECT: event 35 within 10 ticks of entering; then for 40 ticks in lava
///   no further DamageEvent for the defender and no SetHealth lower than
///   the one before it (Regeneration only raises health).
/// DETECTS: totem effects not applied, Fire Resistance not gating lava.
async fn totem_then_lava(b: &Backend) {
    let (_a, d) = prepare(b, YAW_NEG_X, &[], &[(OFFHAND, "totem_of_undying", 1)]).await;
    set_health(b, &d, DEFENDER, 3.0).await;
    b.set_block([4, 63, 0], "lava", &[("level", "0")]).await;
    b.tick_bulk(2).await;
    let m = d.mark();
    step(b, &d, [3.5, 64.0, 0.5], true).await;
    step(b, &d, [4.5, 64.0, 0.5], false).await;
    step(b, &d, [4.5, 63.0, 0.5], true).await;
    b.until(&d, 10, "totem pops in lava", |st| {
        st.events[m..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 35 } if id == st.entity))
    })
    .await;
    let m2 = d.mark();
    for _ in 0..40 {
        step(b, &d, [4.5, 63.0, 0.5], true).await;
    }
    let ev = d.events_since(m2);
    assert!(
        damage_events(&ev, d.entity()).is_empty(),
        "no lava/on_fire damage under totem Fire Resistance: {}",
        quiet(&ev)
    );
    let hs = health_values(&ev);
    assert!(
        hs.windows(2).all(|w| w[1] >= w[0]),
        "health never decreases after the pop: {hs:?}"
    );
    assert!(health(&d) > 0.0, "alive");
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn totem_fire_resistance_blocks_further_lava() {
    let b = Backend::smolmc(Spec::survival()).await;
    totem_then_lava(&b).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_totem_fire_resistance_blocks_further_lava() {
    let b = Backend::stock("smolmc-flat").await;
    totem_then_lava(&b).await;
}

/// VANILLA: a fully shield-blocked hit leaves `damage = 0`; `actuallyHurt(0)`
///   does not change health, so `isDeadOrDying` stays false at health 1.0
///   and `checkTotemDeathProtection` never runs.
/// EXPECT: health 1.0, totem (main hand) kept, no event 35, block sound.
/// DETECTS: totem consumed by a blocked lethal-sized hit.
#[tokio::test(start_paused = true)]
async fn blocked_lethal_sized_hit_keeps_totem() {
    let b = Backend::smolmc(Spec::survival()).await;
    let (a, d) = prepare(
        &b,
        YAW_NEG_X,
        &[(HOTBAR0, "diamond_sword", 1)],
        &[(HOTBAR0, "totem_of_undying", 1), (OFFHAND, "shield", 1)],
    )
    .await;
    set_health(&b, &d, DEFENDER, 1.0).await;
    raise_shield(&b, &a, &d, OFFHAND, YAW_NEG_X).await;
    let (ae, de) = hit(&b, &a, &d).await;
    assert!(
        has_sound(&ae, "item.shield.block"),
        "PRECONDITION: blocked: {}",
        quiet(&ae)
    );
    assert_health(&d, 1.0, "blocked hit at 1 health");
    assert!(
        !entity_events(&de, d.entity()).contains(&35),
        "no totem: {}",
        quiet(&de)
    );
    b.refresh_inventory(&d).await;
    assert_eq!(
        d.st().inventory[HOTBAR0].name(),
        "totem_of_undying",
        "totem kept"
    );
    d.assert_healthy();
}

/// VANILLA: the lethal hit took the first-hit branch (`lastHurt = 7`,
///   `damageCooldownTime = 20`); the totem does not reset either. A second
///   7.0 sword hit from another player 5 ticks later (14 > 10) is rejected
///   (`7 <= lastHurt`), so health stays at the 2.0 Regeneration left it at
///   (next heal only at duration 875, 25 ticks after the first).
/// EXPECT: health 2.0 after the second hit; exactly one DamageEvent (the
///   lethal one) for the defender; the second attacker hears
///   `entity.player.attack.nodamage`.
/// DETECTS: totem resetting the damage window; follow-up hits landing.
#[tokio::test(start_paused = true)]
async fn equal_hit_after_totem_pop_is_rejected_by_window() {
    let f = fight_with(
        Spec::survival(),
        at(A_POS, YAW_POS_X, &[(HOTBAR0, "diamond_sword", 1)]),
        at(B_POS, YAW_NEG_X, &[(OFFHAND, "totem_of_undying", 1)]),
        Some(at(
            [4.5, 64.0, 0.5],
            YAW_NEG_X,
            &[(HOTBAR0, "diamond_sword", 1)],
        )),
    )
    .await;
    f.s.fixture_vitals(&f.b, 5.0, 17, 0.0, 0.0).await;
    let bm = f.b.mark();
    f.a.send(out::attack(f.b.entity()));
    f.s.tick(5).await;
    assert!(
        entity_events(&f.b.events_since(bm), f.b.entity()).contains(&35),
        "PRECONDITION: totem popped"
    );
    let cm = f.c().mark();
    f.c().send(out::attack(f.b.entity()));
    f.s.tick(2).await;
    let ev = f.b.events_since(bm);
    assert_health(
        &f.b,
        2.0,
        "second equal hit inside the window after the pop",
    );
    assert_eq!(
        damage_events(&ev, f.b.entity()).len(),
        1,
        "only the lethal hit sent a DamageEvent: {}",
        quiet(&ev)
    );
    assert!(
        has_sound(&f.c().events_since(cm), "entity.player.attack.nodamage"),
        "rejected hit plays nodamage for C"
    );
    f.b.assert_healthy();
}
