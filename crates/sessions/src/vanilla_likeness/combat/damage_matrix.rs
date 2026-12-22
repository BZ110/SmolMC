//! Data-driven damage-type parity matrix and cross-source damage pipeline tests.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/` and `unz/data/minecraft/`):
//! - `data/minecraft/damage_type/*.json` (51 damage types) and
//!   `data/minecraft/tags/damage_type/*.json` (36 tags), generated into
//!   `generated_damage_types.rs` via `scripts/vanilla_likeness/damage_derive.py`.
//! - `world/damagesource/DamageTypes.java`, `CombatRules.java`.
//! - `world/entity/LivingEntity.java`: `hurtServer` (cooldown 20, partial window
//!   `> 10`, `tookFullDamage`, `checkTotemDeathProtection`, `IS_FIRE` +
//!   `FIRE_RESISTANCE`), `getDamageAfterArmorAbsorb` (`BYPASSES_ARMOR`),
//!   `getDamageAfterMagicAbsorb` (`BYPASSES_EFFECTS`, `RESISTANCE` +
//!   `BYPASSES_RESISTANCE`), `onBelowWorld`, `isInvertedHealAndHarm`.
//! - `world/entity/Entity.java`: `checkBelowWorld` (`y < minY - 64`), `baseTick`
//!   (`onFire` every 20 ticks).
//! - `world/entity/player/Player.java`: `hurtServer` (`abilities.invulnerable`
//!   except `BYPASSES_INVULNERABILITY`), `attack` (`Attributes.ATTACK_DAMAGE`
//!   read before `baseDamageScaleFactor` and `1.5F` crit multiplier),
//!   `actuallyHurt` (`causeFoodExhaustion(source.getFoodExhaustion())`).
//! - `world/effect/MobEffects.java`: `STRENGTH` (`+3.0 * (amp + 1)`), `WEAKNESS`
//!   (`-4.0 * (amp + 1)`), `RESISTANCE` (`25 - 5*(amp+1)` over 25);
//!   `PoisonMobEffect.java` (`25 >> amp`, `health > 1.0F`); `WitherMobEffect.java`
//!   (`40 >> amp`, lethal); `HealOrHarmMobEffect.java` (`4 << amp` / `6 << amp`,
//!   `isInvertedHealAndHarm`); `ClearAllStatusEffectsConsumeEffect.java` (milk).
use super::formulas::*;
use super::generated_damage_types as dt;
use super::*;
use crate::vanilla_likeness::harness::codec::Wr;
use crate::vanilla_likeness::harness::packets::{AttributeSnapshot, MetaValue};
use crate::vanilla_likeness::vanilla::play_sb as sb;

fn send_step(c: &Client, pos: [f64; 3], on_ground: bool) {
    c.st().position = Some(pos);
    c.send_all(vec![out::move_pos(pos, on_ground), out::client_tick_end()]);
}

async fn step(s: &Server, c: &Client, pos: [f64; 3], on_ground: bool) {
    send_step(c, pos, on_ground);
    s.tick(1).await;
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

/// Exact synced `minecraft:damage_type` registry ID; panics if absent.
fn damage_type_id(c: &Client, entry: &str) -> i32 {
    c.st()
        .registry_index("minecraft:damage_type", entry)
        .unwrap_or_else(|| panic!("synced minecraft:damage_type registry missing {entry}"))
}

fn potion_id(name: &str) -> i32 {
    vanilla::POTIONS
        .iter()
        .position(|p| *p == name)
        .unwrap_or_else(|| panic!("unknown vanilla potion {name:?}")) as i32
}

/// `ServerboundSetCreativeModeSlotPacket` (`ItemStack.OPTIONAL_UNTRUSTED_STREAM_CODEC`
/// -> `DataComponentPatch.DELIMITED_STREAM_CODEC`): every data component is
/// `registryFriendlyLengthPrefixed` (VarInt byte count + bytes), so the
/// `potion_contents` payload carries its own length prefix.
fn creative_splash_potion(slot: i16, potion: &str) -> Vec<u8> {
    let mut payload = Wr::default();
    payload.bool(true).varint(potion_id(potion)); // Optional<Holder<Potion>>
    payload.bool(false); // Optional<Integer> custom_color
    payload.varint(0); // List<MobEffectInstance> custom_effects
    payload.bool(false); // Optional<String> custom_name

    let mut w = Wr::packet(sb::SET_CREATIVE_MODE_SLOT);
    w.i16(slot)
        .varint(1)
        .varint(vanilla::item_id("splash_potion"))
        .varint(1)
        .varint(0)
        .varint(vanilla::component_id("potion_contents"))
        .varint(payload.0.len() as i32)
        .raw(&payload.0);
    w.finish()
}

fn full_diamond_armor() -> [(usize, &'static str, i32); 4] {
    [
        (HEAD, "diamond_helmet", 1),
        (CHEST, "diamond_chestplate", 1),
        (LEGS, "diamond_leggings", 1),
        (FEET, "diamond_boots", 1),
    ]
}

// ============================================================================
// 1. Data-driven damage type & tag consistency checks
// ============================================================================

/// VANILLA: `data/minecraft/damage_type/*.json` (51 entries) and
/// `data/minecraft/tags/damage_type/*.json` (36 tags, recursively resolved).
/// EXPECT: all 51 damage types and key tag/exhaustion invariants match `unz/`.
/// DETECTS: missing damage types, stale exhaustion values, broken tag expansion.
#[test]
fn generated_damage_types_table_matches_vanilla_51_and_tags() {
    assert_eq!(dt::DAMAGE_TYPE_COUNT, 51);
    assert_eq!(dt::DAMAGE_TYPES.len(), 51);
    assert_eq!(dt::DAMAGE_TYPE_TAG_COUNT, 36);

    let oow = dt::damage_type("out_of_world").expect("out_of_world");
    assert!(oow.bypasses_armor, "out_of_world bypasses_armor");
    assert!(
        oow.bypasses_invulnerability,
        "out_of_world bypasses_invulnerability"
    );
    assert!(oow.bypasses_resistance, "out_of_world bypasses_resistance");
    assert_eq!(oow.exhaustion, 0.0);

    let gk = dt::damage_type("generic_kill").expect("generic_kill");
    assert!(gk.bypasses_armor);
    assert!(gk.bypasses_invulnerability);
    assert!(gk.bypasses_resistance);

    let starve = dt::damage_type("starve").expect("starve");
    assert!(starve.bypasses_armor);
    assert!(starve.bypasses_effects);
    assert_eq!(starve.exhaustion, 0.0);

    for name in [
        "fall",
        "drown",
        "starve",
        "magic",
        "wither",
        "sonic_boom",
        "on_fire",
        "out_of_world",
    ] {
        let spec = dt::damage_type(name).unwrap_or_else(|| panic!("missing {name}"));
        assert!(spec.bypasses_armor, "{name} must have bypasses_armor");
    }

    for (name, want_exh) in [
        ("in_fire", 0.1f32),
        ("lava", 0.1f32),
        ("campfire", 0.1f32),
        ("on_fire", 0.0f32),
        ("player_attack", 0.1f32),
        ("fall", 0.0f32),
        ("drown", 0.0f32),
        ("starve", 0.0f32),
    ] {
        let spec = dt::damage_type(name).unwrap_or_else(|| panic!("missing {name}"));
        assert_eq!(spec.exhaustion, want_exh, "{name} exhaustion");
        if matches!(name, "in_fire" | "lava" | "campfire" | "on_fire") {
            assert!(spec.is_fire, "{name} must be in #minecraft:is_fire");
        }
    }

    // `bypasses_shield.json` recursively includes `#minecraft:bypasses_armor`.
    for member in dt::tag_members("bypasses_armor").expect("bypasses_armor tag") {
        assert!(
            dt::has_tag(member, "bypasses_shield"),
            "{member} in bypasses_armor must also be in bypasses_shield"
        );
    }
}

/// VANILLA: Server sends all 51 `minecraft:damage_type` entries in
/// `ClientboundRegistryDataPacket` during configuration.
/// EXPECT: every one of the 51 `DAMAGE_TYPES` is present in the client's
/// `minecraft:damage_type` registry.
/// DETECTS: omitted or renamed damage types in protocol registry sync.
#[tokio::test(start_paused = true)]
async fn synced_damage_type_registry_contains_all_51_vanilla_types() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("RegistryCheck").await;
    let synced = {
        let st = a.st();
        st.registries
            .get("minecraft:damage_type")
            .cloned()
            .expect("minecraft:damage_type registry must be synced")
    };
    for spec in dt::DAMAGE_TYPES {
        let key = format!("minecraft:{}", spec.id);
        assert!(
            synced.contains(&key),
            "synced minecraft:damage_type registry missing {key}; got {} entries",
            synced.len()
        );
    }
    a.assert_healthy();
}

// ============================================================================
// 2. Armor bypass vs armor-reduced damage sources
// ============================================================================

/// VANILLA: `fall` is in `#minecraft:bypasses_armor` (`LivingEntity.getDamageAfterArmorAbsorb`).
/// A 7-block fall onto grass deals `floor(7 + 1e-6 - 3) = 4` damage even in
/// full diamond armor (20 armor, 8 toughness), and wears no armor durability.
/// EXPECT: health 16.0 and all four diamond pieces remain at damage 0.
/// DETECTS: armor reducing fall damage or wearing on bypassed fall hits.
#[tokio::test(start_paused = true)]
async fn fall_damage_bypasses_full_diamond_armor() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Faller").await;
    s.fixture_inventory(&a, &full_diamond_armor()).await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    let p = a.position();
    step(&s, &a, p, false).await;
    for y in [67.0, 71.0] {
        step(&s, &a, [p[0], y, p[2]], false).await;
    }
    for y in [70.0, 69.0, 68.0, 67.0, 66.0, 65.0] {
        step(&s, &a, [p[0], y, p[2]], false).await;
    }
    let m = a.mark();
    step(&s, &a, p, true).await;
    s.tick(2).await;
    let ev = a.events_since(m);
    assert_health(&a, 16.0, "7-block fall in full diamond armor");
    assert!(
        damage_type_names(&a, &ev, a.entity())
            .iter()
            .any(|(_, k)| k == "minecraft:fall"),
        "expected minecraft:fall DamageEvent:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        [HEAD, CHEST, LEGS, FEET]
            .iter()
            .map(|slot| slot_damage(&a, *slot))
            .collect::<Vec<_>>(),
        vec![Some(0); 4],
        "armor must not wear on fall damage"
    );
    a.assert_healthy();
}

/// VANILLA: `drown` is in `#minecraft:bypasses_armor`; underwater tick 320
/// (`air <= -20`) deals `2.0` unreduced damage without wearing diamond armor.
/// EXPECT: health 18.0, `minecraft:drown` DamageEvent, armor damage 0.
/// DETECTS: armor absorbing drowning damage.
#[tokio::test(start_paused = true)]
async fn drowning_bypasses_full_diamond_armor() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Diver").await;
    s.fixture_inventory(&a, &full_diamond_armor()).await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    for y in 61..=63 {
        s.fixture_block([0, y, 0], "water", &[("level", "0")]).await;
    }
    s.tick(2).await;

    let m = a.mark();
    step(&s, &a, [0.5, 61.0, 0.5], true).await;
    s.tick(322).await;
    let ev = a.events_since(m);
    assert_health(&a, 18.0, "drowning in full diamond armor");
    assert!(
        damage_type_names(&a, &ev, a.entity())
            .iter()
            .any(|(_, k)| k == "minecraft:drown"),
        "expected minecraft:drown DamageEvent:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        [HEAD, CHEST, LEGS, FEET]
            .iter()
            .map(|slot| slot_damage(&a, *slot))
            .collect::<Vec<_>>(),
        vec![Some(0); 4]
    );
    a.assert_healthy();
}

/// VANILLA: `starve` is in `#minecraft:bypasses_armor` and `#minecraft:bypasses_effects`.
/// At food 0, `FoodData.tick` deals `1.0` starvation damage every 80 ticks.
/// EXPECT: health 19.0 in full diamond armor, `minecraft:starve` DamageEvent, armor damage 0.
/// DETECTS: armor reducing starvation damage.
#[tokio::test(start_paused = true)]
async fn starvation_bypasses_full_diamond_armor() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Hungry").await;
    s.fixture_inventory(&a, &full_diamond_armor()).await;
    s.fixture_vitals(&a, 20.0, 0, 0.0, 0.0).await;
    let m = a.mark();
    // Trigger FoodData tick with a small jump (adds 0.05 exhaustion, harmless landing).
    let p = a.position();
    step(&s, &a, p, true).await;
    step(&s, &a, [p[0], p[1] + 0.41999998688697815, p[2]], false).await;
    step(&s, &a, p, true).await;
    // `FoodData.tick`: food 0 -> `tickTimer >= 80` starve hit. A fixed
    // `tick(82)` slips under load; wait bounded for the first drop instead.
    s.until(&a, 100, "starvation drop", |st| {
        st.health.is_some_and(|h| h.0 < 20.0)
    })
    .await;
    let ev = a.events_since(m);
    assert_health(&a, 19.0, "starvation in full diamond armor");
    assert!(
        damage_type_names(&a, &ev, a.entity())
            .iter()
            .any(|(_, k)| k == "minecraft:starve"),
        "expected minecraft:starve DamageEvent:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        [HEAD, CHEST, LEGS, FEET]
            .iter()
            .map(|slot| slot_damage(&a, *slot))
            .collect::<Vec<_>>(),
        vec![Some(0); 4]
    );
    a.assert_healthy();
}

/// VANILLA: `on_fire` IS in `#minecraft:bypasses_armor` (1.0 per 20 burn ticks,
/// `Entity.baseTick` `remainingFireTicks % 20 == 0`), whereas `player_attack`
/// IS NOT (`CombatRules.getDamageAfterAbsorb(7, 20, 8)` = 1.89: attack 1.0 +
/// diamond sword 6.0 = raw 7.0 vs armor 20 / toughness 8).
/// EXPECT: after the `CHARGE` wait clamps the attack-strength scale to 1.0
/// (`Player.attack`'s `0.2 + s^2 * 0.8` factor), melee FIRST on a clean 20.0
/// victim deals exactly `18.11`; the burn phase then drops exactly `1.0` per
/// landed `minecraft:on_fire` DamageEvent (`LivingEntity.hurt` cooldown window
/// `> 10` swallows the first candidates while `1.0 <= last_damage`).
/// DETECTS: `on_fire` reduced by armor, melee bypassing armor, or an
/// uncharged attack landing under the strength-scaled raw (7.0 * factor).
#[tokio::test(start_paused = true)]
async fn on_fire_bypasses_armor_while_melee_is_reduced_by_diamond_armor() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Attacker").await;
    let b = s.join("Armored").await;
    s.fixture_block([0, 64, 2], "fire", &[]).await;
    s.fixture_inventory(&a, &[(HOTBAR0, "diamond_sword", 1)])
        .await;
    s.fixture_inventory(&b, &full_diamond_armor()).await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    s.fixture_vitals(&b, 20.0, 17, 0.0, 0.0).await;
    step(&s, &a, A_POS, true).await;
    step(&s, &b, B_POS, true).await;

    // Full charge first: `Player.attack` scales the ATTACK_DAMAGE attribute
    // by `baseDamageScaleFactor()` (`Player.java:924-927` -> `:1169-1171`:
    // `0.2 + s^2 * 0.8`, `s = getAttackStrengthScale(0.5) = (ticker + 0.5) /
    // delay`, `Player.java:1800-1803`), the ticker starts at 0 on join
    // (`LivingEntity.java:236`) and increments once per tick
    // (`Player.java:267`); the diamond sword's delay is `1 / (4.0 - 2.4) * 20
    // = 12.5` ticks (speed modifier `-2.4`, `Items.java:1322`). `CHARGE = 40`
    // clamps `s` to 1.0, so the hit lands at the exact attribute raw 7.0.
    s.tick(CHARGE).await;

    // Melee FIRST on the clean victim: raw 7.0 vs armor 20 / toughness 8.
    a.send(out::attack(b.entity()));
    s.tick(2).await;
    let after_melee = 20.0 - after_armor(7.0, 20.0, 8.0);
    assert_health(&b, after_melee, "diamond sword vs full diamond armor");

    // Then ignite: step into the fire block (`fire_ticks = max(fire_ticks,
    // 160)`), step out onto dry grass so only `on_fire` ticks run. The
    // contact `in_fire` hit is swallowed by the melee cooldown window
    // (`1.0 <= last_damage 1.89` inside 10 ticks).
    let m_burn = b.mark();
    step(&s, &b, [0.5, 64.0, 2.5], true).await;
    step(&s, &b, B_POS, true).await;
    s.until(&b, 110, "on_fire burn drops", |st| {
        st.health.is_some_and(|h| h.0 < after_melee - 1.5)
    })
    .await;

    let ev = b.events_since(m_burn);
    let burns: Vec<u64> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::DamageEvent { id, source_type, .. }
                if id == b.entity()
                    && source_type
                        == damage_type_id(&b, "minecraft:on_fire") =>
            {
                Some(e.tick)
            }
            _ => None,
        })
        .collect();
    assert!(
        burns.len() >= 2,
        "expected >= 2 minecraft:on_fire DamageEvents (1.0 each, bypasses_armor):\n{}",
        quiet(&ev)
    );
    let all: Vec<_> = damage_events(&ev, b.entity());
    assert_eq!(
        all.len(),
        burns.len(),
        "every post-melee DamageEvent must be on_fire (in_fire is cooldown-swallowed):\n{}",
        quiet(&ev)
    );
    // Exact per-tick drops: each landed on_fire event removes exactly 1.0
    // (`bypasses_armor`), subtracted sequentially from the melee health.
    let mut want = after_melee;
    for _ in 0..burns.len() {
        want -= 1.0;
    }
    assert_health(&b, want, "on_fire bypasses armor: 1.0 per landed tick");
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `explosion` is NOT in `#minecraft:bypasses_armor` (`CombatRules.getDamageAfterAbsorb`
/// reduces TNT damage and wears armor via `doHurtEquipment`).
/// EXPECT: standing 2 blocks from TNT `[2, 64, 0]`, an unarmored player takes
/// strictly more damage than a full-diamond player, and the diamond armor wears.
/// DETECTS: explosions bypassing armor or missing armor wear on blast hits.
#[tokio::test(start_paused = true)]
async fn explosion_damage_is_reduced_by_diamond_armor() {
    async fn blast_damage(armored: bool) -> (f32, Vec<Option<i32>>) {
        let s = Server::start(Spec::survival()).await;
        s.service.enable_control().expect("enable_control");
        let a = s.join("Bomber").await;
        if armored {
            s.fixture_inventory(
                &a,
                &[
                    (HOTBAR0, "flint_and_steel", 1),
                    (HEAD, "diamond_helmet", 1),
                    (CHEST, "diamond_chestplate", 1),
                    (LEGS, "diamond_leggings", 1),
                    (FEET, "diamond_boots", 1),
                ],
            )
            .await;
        } else {
            s.fixture_inventory(&a, &[(HOTBAR0, "flint_and_steel", 1)])
                .await;
        }
        s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
        s.fixture_block([2, 64, 0], "tnt", &[("unstable", "false")])
            .await;
        step(&s, &a, [0.5, 64.0, 0.5], true).await;
        a.send(out::use_item_on(
            0,
            [2, 64, 0],
            4,
            [0.0, 0.5, 0.5],
            false,
            1,
        ));
        s.tick(85).await;
        let hp = health(&a);
        let dmg = [HEAD, CHEST, LEGS, FEET]
            .iter()
            .map(|slot| slot_damage(&a, *slot))
            .collect();
        a.assert_healthy();
        (20.0 - hp, dmg)
    }

    let (unarmored_dmg, _) = blast_damage(false).await;
    let (armored_dmg, armor_wear) = blast_damage(true).await;
    assert!(
        unarmored_dmg > 0.0,
        "precondition: TNT must hurt unarmored player, got {unarmored_dmg}"
    );
    assert!(
        armored_dmg < unarmored_dmg,
        "diamond armor must reduce TNT explosion damage: unarmored={unarmored_dmg}, armored={armored_dmg}"
    );
    assert!(
        armor_wear.iter().all(|d| d.unwrap_or(0) >= 1),
        "diamond armor must wear on explosion: {armor_wear:?}"
    );
}

/// VANILLA: `AbstractArrow.onHitEntity` uses `arrow` damage type (NOT in
/// `bypasses_armor`); full diamond armor reduces arrow damage via `CombatRules`.
/// EXPECT: full-draw arrow hit at close range deals less damage to a full-diamond
/// player than the minimum unarmored full-draw damage (`6.0`).
/// DETECTS: projectile damage bypassing armor.
#[tokio::test(start_paused = true)]
async fn arrow_damage_is_reduced_by_diamond_armor() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Archer").await;
    let b = s.join("Target").await;
    s.fixture_inventory(&a, &[(HOTBAR0, "bow", 1), (9, "arrow", 1)])
        .await;
    s.fixture_inventory(&b, &full_diamond_armor()).await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    s.fixture_vitals(&b, 20.0, 17, 0.0, 0.0).await;
    a.send_all(vec![
        out::move_pos_rot([0.5, 64.0, 0.5], -90.0, 0.0, true),
        out::client_tick_end(),
    ]);
    b.send_all(vec![
        out::move_pos_rot([3.5, 64.0, 0.5], 90.0, 0.0, true),
        out::client_tick_end(),
    ]);
    s.tick(2).await;

    let m = b.mark();
    a.send(out::use_item(0, 1, -90.0, 0.0));
    s.tick(21).await;
    a.send(out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2));
    s.until(&b, 30, "arrow hits armored target", |st| {
        st.health.is_some_and(|(h, ..)| h < 20.0)
    })
    .await;
    s.tick(2).await;
    let ev = b.events_since(m);
    let dealt = 20.0 - health(&b);
    assert!(
        dealt > 0.0 && dealt < 6.0,
        "full-draw arrow (base 6..10) must be reduced below 6.0 by full diamond armor; dealt={dealt}, events:\n{}",
        quiet(&ev)
    );
    assert!(
        damage_type_names(&b, &ev, b.entity())
            .iter()
            .any(|(_, k)| k == "minecraft:arrow"),
        "expected minecraft:arrow DamageEvent:\n{}",
        quiet(&ev)
    );
    a.assert_healthy();
    b.assert_healthy();
}

// ============================================================================
// 3. Void (`out_of_world`) bypasses Creative, Resistance V, and Totem
// ============================================================================

/// VANILLA: `Entity.checkBelowWorld` (`y < minY - 64` = -128) calls
/// `LivingEntity.onBelowWorld()` -> `hurt(outOfWorld, 4.0F)`.
/// `out_of_world` is in `bypasses_invulnerability` (skips Creative
/// `abilities.invulnerable` and `checkTotemDeathProtection`) and
/// `bypasses_resistance` (skips `MobEffects.RESISTANCE` V).
/// EXPECT: Creative player with Resistance V and a `totem_of_undying` in offhand
/// descends below `y = -128`, takes `minecraft:out_of_world` damage to `0.0`,
/// and does NOT trigger totem protection (no EntityEvent 35).
/// DETECTS: Creative or Resistance or Totem blocking void death.
#[tokio::test(start_paused = true)]
async fn void_out_of_world_bypasses_creative_resistance_and_totem() {
    let s = Server::start(Spec::void()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("VoidWalker").await;
    s.fixture_inventory(&a, &[(OFFHAND, "totem_of_undying", 1)])
        .await;
    s.fixture_game_mode(&a, 1).await; // Creative
    s.fixture_effect(&a, "resistance", 4, 2000).await; // Resistance V
    s.tick(2).await;

    // Step clear of any spawn platform and descend in <=4.0-block packets below y = -128.
    step(&s, &a, [4.5, 64.0, 0.5], false).await;
    step(&s, &a, [8.5, 64.0, 0.5], false).await;
    let m = a.mark();
    let mut y: f64 = 64.0;
    while y > -130.0 {
        y = (y - 4.0).max(-130.0);
        step(&s, &a, [8.5, y, 0.5], false).await;
    }
    s.until(&a, 80, "creative player dies in void", |st| {
        st.health.is_some_and(|(h, ..)| h <= 0.0)
    })
    .await;
    s.tick(2).await;

    let ev = a.events_since(m);
    assert_health(&a, 0.0, "void death in Creative with Resistance V + Totem");
    assert!(
        damage_type_names(&a, &ev, a.entity())
            .iter()
            .any(|(_, k)| k == "minecraft:out_of_world"),
        "expected minecraft:out_of_world DamageEvent:\n{}",
        quiet(&ev)
    );
    assert!(
        !entity_events(&ev, a.entity()).contains(&35),
        "totem of undying must NOT trigger on out_of_world (bypasses_invulnerability)"
    );
    a.assert_healthy();
}

// ============================================================================
// 4. Strength, Weakness, and Resistance modifiers
// ============================================================================

/// VANILLA: `MobEffects.STRENGTH` adds `3.0 * (amp + 1)` to `Attributes.ATTACK_DAMAGE`.
/// `Player.attack` reads `ATTACK_DAMAGE` FIRST, multiplies by `baseDamageScaleFactor()`,
/// and THEN multiplies by `1.5F` on a critical hit.
/// With `diamond_sword` (7.0) + Strength I (`amp=0`, +3.0) = `10.0`:
/// - non-crit deals `10.0` (victim at 10.0)
/// - crit deals `(7.0 + 3.0) * 1.5 = 15.0` (victim at 5.0), NOT `7.0 * 1.5 + 3.0 = 13.5`!
/// EXPECT: exact float health for non-crit and crit with Strength.
/// DETECTS: Strength applied after crit multiplier, wrong bonus per level.
#[tokio::test(start_paused = true)]
async fn strength_applies_flat_bonus_before_crit_multiplier() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("A").await;
    let b = s.join("B").await;
    s.fixture_inventory(&a, &[(HOTBAR0, "diamond_sword", 1)])
        .await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    s.fixture_vitals(&b, 20.0, 17, 0.0, 0.0).await;
    s.fixture_effect(&a, "strength", 0, 600).await;
    for _ in 0..2 {
        place(&a, A_POS, YAW_POS_X, true);
        place(&b, B_POS, YAW_NEG_X, true);
        s.tick(1).await;
    }
    s.tick(CHARGE).await;

    // Non-crit: 7.0 + 3.0 = 10.0 -> B at 10.0.
    a.send(out::attack(b.entity()));
    s.tick(2).await;
    assert_health(&b, 10.0, "diamond sword + Strength I non-crit");

    // Reset B, wait cooldown, then crit: (7.0 + 3.0) * 1.5 = 15.0 -> B at 5.0.
    s.fixture_vitals(&b, 20.0, 17, 0.0, 0.0).await;
    s.tick(CHARGE).await;
    place(&a, [A_POS[0], A_POS[1] + 1.0, A_POS[2]], YAW_POS_X, false);
    s.tick(1).await;
    place(&a, [A_POS[0], A_POS[1] + 0.5, A_POS[2]], YAW_POS_X, false);
    s.tick(1).await;
    a.send(out::attack(b.entity()));
    s.tick(2).await;
    assert_health(
        &b,
        5.0,
        "diamond sword + Strength I crit ((7 + 3) * 1.5 = 15.0)",
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `MobEffects.WEAKNESS` adds `-4.0 * (amp + 1)` to `Attributes.ATTACK_DAMAGE`
/// (`RangedAttribute` min `0.0` in `Attributes.java`).
/// - With `diamond_sword` (7.0) + Weakness I (`amp=0`, -4.0) = `3.0`; crit = `4.5`.
/// - With fist (1.0) + Weakness I (-4.0) = clamped `0.0` -> `baseDamage > 0.0F` false -> 0 dmg.
/// EXPECT: B at `15.5` after Weakness crit with diamond sword; B stays `20.0` on Weakness fist.
/// DETECTS: Weakness applied after crit, negative attack damage, unclamped fist healing.
#[tokio::test(start_paused = true)]
async fn weakness_subtracts_before_crit_and_clamps_fist_to_zero() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("A").await;
    let b = s.join("B").await;
    s.fixture_inventory(&a, &[(HOTBAR0, "diamond_sword", 1)])
        .await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    s.fixture_vitals(&b, 20.0, 17, 0.0, 0.0).await;
    s.fixture_effect(&a, "weakness", 0, 600).await;
    for _ in 0..2 {
        place(&a, A_POS, YAW_POS_X, true);
        place(&b, B_POS, YAW_NEG_X, true);
        s.tick(1).await;
    }
    s.tick(CHARGE).await;

    // Crit with diamond sword under Weakness I: (7.0 - 4.0) * 1.5 = 4.5.
    place(&a, [A_POS[0], A_POS[1] + 1.0, A_POS[2]], YAW_POS_X, false);
    s.tick(1).await;
    place(&a, [A_POS[0], A_POS[1] + 0.5, A_POS[2]], YAW_POS_X, false);
    s.tick(1).await;
    a.send(out::attack(b.entity()));
    s.tick(2).await;
    assert_health(
        &b,
        15.5,
        "diamond sword + Weakness I crit ((7 - 4) * 1.5 = 4.5)",
    );

    // Land, switch to empty slot 1 (fist = 1.0 - 4.0 -> 0.0), reset B, hit -> 0 damage.
    place(&a, A_POS, YAW_POS_X, true);
    s.fixture_vitals(&b, 20.0, 17, 0.0, 0.0).await;
    a.send(out::set_carried_item(1));
    s.tick(CHARGE).await;
    a.send(out::attack(b.entity()));
    s.tick(2).await;
    assert_health(&b, 20.0, "fist + Weakness I must deal 0 damage");
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `LivingEntity.getDamageAfterMagicAbsorb`:
/// `absorbValue = (amp + 1) * 5`, `damage = max(damage * (25 - absorbValue) / 25.0F, 0.0F)`.
/// - Resistance I (`amp=0`): `7.0 * 20.0 / 25.0 = 5.6` -> health `14.4`
/// - Resistance II (`amp=1`): `7.0 * 15.0 / 25.0 = 4.2` -> health `15.8`
/// - Resistance V (`amp=4`): `7.0 * 0.0 / 25.0 = 0.0` -> health `20.0`
/// EXPECT: exact float health for Resistance I, II, and V against a 7.0 sword hit.
/// DETECTS: integer rounding, Resistance capped below V, missing melee reduction.
#[tokio::test(start_paused = true)]
async fn resistance_scales_melee_damage_and_resistance_5_blocks_all() {
    for (amp, want) in [
        (0u8, 20.0f32 - 7.0 * 20.0 / 25.0),
        (1u8, 20.0f32 - 7.0 * 15.0 / 25.0),
        (4u8, 20.0f32),
    ] {
        let s = Server::start(Spec::survival()).await;
        s.service.enable_control().expect("enable_control");
        let a = s.join("A").await;
        let b = s.join("B").await;
        s.fixture_inventory(&a, &[(HOTBAR0, "diamond_sword", 1)])
            .await;
        s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
        s.fixture_vitals(&b, 20.0, 17, 0.0, 0.0).await;
        s.fixture_effect(&b, "resistance", amp, 600).await;
        for _ in 0..2 {
            place(&a, A_POS, YAW_POS_X, true);
            place(&b, B_POS, YAW_NEG_X, true);
            s.tick(1).await;
        }
        s.tick(CHARGE).await;
        a.send(out::attack(b.entity()));
        s.tick(2).await;
        assert_health(&b, want, &format!("diamond sword vs Resistance amp={amp}"));
        a.assert_healthy();
        b.assert_healthy();
    }
}

// ============================================================================
// 5. Poison vs Wither, InstantHealth / InstantDamage (living vs undead), Milk
// ============================================================================

/// VANILLA: `PoisonMobEffect`: interval `25 >> amp` (amp 2 -> 6 ticks),
/// `if (mob.getHealth() > 1.0F) mob.hurtServer(level, magic(), 1.0F)`.
/// EXPECT: from 3.0 HP with Poison III (`amp=2`, D=60), health drops to `2.0`,
/// then `1.0`, and never drops below `1.0` or kills the player.
/// DETECTS: poison killing the player or using wrong tick interval.
#[tokio::test(start_paused = true)]
async fn poison_ticks_at_vanilla_interval_and_never_kills() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Poisoned").await;
    s.fixture_vitals(&a, 3.0, 17, 0.0, 0.0).await;
    s.tick(2).await;
    let m = a.mark();
    let t0 = s.now();
    // amp 2 -> interval 25 >> 2 = 6; D = 60 -> ticks where rem % 6 == 0: k = 1, 7, 13, 19, ...
    // Damage cooldown 20 blocks k = 7 (cd 14 > 10), so hits land at k = 1 (rem 60 -> 2.0) and k = 13 (rem 48 -> 1.0).
    s.fixture_effect(&a, "poison", 2, 60).await;
    s.tick(65).await;
    let ev = a.events_since(m);
    assert_health(&a, 1.0, "poison clamps strictly at 1.0 health");
    assert!(
        !ev.iter()
            .any(|e| matches!(e.pkt, Cb::PlayerCombatKill { .. })),
        "poison must never kill:\n{}",
        quiet(&ev)
    );
    let hits: Vec<u64> = damage_type_names(&a, &ev, a.entity())
        .into_iter()
        .filter(|(_, k)| k == "minecraft:magic")
        .map(|(t, _)| t - t0)
        .collect();
    assert_eq!(hits, vec![1, 13], "poison damage ticks");
    a.assert_healthy();
}

/// VANILLA: `WitherMobEffect`: interval `40 >> amp` (amp 1 -> 20 ticks),
/// `hurtServer(level, wither(), 1.0F)` unconditionally (kills to `0.0`).
/// EXPECT: from 2.0 HP with Wither II (`amp=1`, D=60 -> hits at k=1 and k=21),
/// health drops to `1.0` then `0.0` with `minecraft:wither` DamageEvent and `PlayerCombatKill`.
/// DETECTS: wither clamping at 1.0 like poison or using poison's interval.
#[tokio::test(start_paused = true)]
async fn wither_ticks_at_vanilla_interval_and_kills_to_zero() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Withered").await;
    s.fixture_vitals(&a, 2.0, 17, 0.0, 0.0).await;
    s.tick(2).await;
    let m = a.mark();
    let t0 = s.now();
    s.fixture_effect(&a, "wither", 1, 60).await;
    s.tick(30).await;
    let ev = a.events_since(m);
    assert_health(&a, 0.0, "wither must kill down to 0.0");
    let hits: Vec<u64> = damage_type_names(&a, &ev, a.entity())
        .into_iter()
        .filter(|(_, k)| k == "minecraft:wither")
        .map(|(t, _)| t - t0)
        .collect();
    assert_eq!(hits, vec![1, 21], "wither II hits at k=1 and k=21");
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::PlayerCombatKill { .. })),
        "expected PlayerCombatKill on lethal wither:\n{}",
        quiet(&ev)
    );
    a.assert_healthy();
}

fn state_tracked_health(
    st: &crate::vanilla_likeness::harness::ClientState,
    id: i32,
) -> Option<f32> {
    match st.entities.get(&id)?.meta.get(&9)? {
        MetaValue::Float(h) => Some(*h),
        _ => None,
    }
}

/// VANILLA: `HealOrHarmMobEffect`: `if (this.isHarm == mob.isInvertedHealAndHarm())`
/// heal `4 << amp` else hurt `6 << amp` (`magic`). `EntityTypeTags.INVERTED_HEALING_AND_HARM`
/// contains `#minecraft:undead` (`zombie`, `skeleton`, ...).
/// EXPECT:
/// - Living player: `instant_health` heals `10 -> 14`; `instant_damage` hurts `14 -> 8`.
/// - Undead (`zombie` & `skeleton`): splash potion of `healing` HURTS them below `20.0`,
///   and splash potion of `harming` HEALS an injured zombie back up!
/// DETECTS: inverted healing/harming missing for undead mobs.
#[tokio::test(start_paused = true)]
async fn instant_health_and_damage_invert_between_living_and_undead() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    s.fixture_time(18000, true).await; // night so zombie/skeleton do not burn in sunlight
    let a = s.join("Alchemist").await;

    // Living player: instant_health (+4) and instant_damage (-6).
    s.fixture_vitals(&a, 10.0, 17, 0.0, 0.0).await;
    s.fixture_effect(&a, "instant_health", 0, 1).await;
    s.tick(2).await;
    assert_health(&a, 14.0, "living player instant_health");
    s.fixture_effect(&a, "instant_damage", 0, 1).await;
    s.tick(2).await;
    assert_health(&a, 8.0, "living player instant_damage");

    // Prepare splash_potion(healing) in slot 36 and splash_potion(harming) in slot 37.
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    s.fixture_game_mode(&a, 1).await;
    s.tick(1).await;
    a.send(creative_splash_potion(36, "healing"));
    a.send(creative_splash_potion(37, "harming"));
    s.tick(2).await;
    s.fixture_game_mode(&a, 0).await;
    a.send_all(vec![
        out::move_pos_rot([0.5, 64.0, 0.5], 0.0, 60.0, true),
        out::client_tick_end(),
    ]);
    s.tick(2).await;

    // Undead zombie at [0.5, 64.0, 1.5]: splash_potion(healing) hurts it.
    let zombie = s.fixture_mob("zombie", [0.5, 64.0, 1.5]).await;
    s.tick(2).await;
    a.send(out::use_item(0, 1, 0.0, 60.0));
    s.until(&a, 30, "healing splash hurts zombie", |st| {
        state_tracked_health(st, zombie).is_some_and(|h| h < 20.0)
    })
    .await;
    let after_heal_splash = tracked_health(&a, zombie).expect("zombie health");
    assert!(
        after_heal_splash < 20.0,
        "splash_potion(healing) must hurt zombie; hp={after_heal_splash}"
    );

    // Switch to slot 1 (splash_potion harming): heals the injured zombie back up!
    a.send(out::set_carried_item(1));
    s.tick(1).await;
    a.send(out::use_item(0, 2, 0.0, 60.0));
    s.until(&a, 30, "harming splash heals injured zombie", |st| {
        state_tracked_health(st, zombie).is_some_and(|h| h > after_heal_splash)
    })
    .await;

    // Undead skeleton at [0.5, 64.0, -1.5] (north, yaw 180): splash_potion(healing) hurts it.
    s.fixture_game_mode(&a, 1).await;
    s.tick(1).await;
    a.send(creative_splash_potion(36, "healing"));
    s.tick(2).await;
    s.fixture_game_mode(&a, 0).await;
    a.send(out::set_carried_item(0));
    a.send_all(vec![
        out::move_pos_rot([0.5, 64.0, 0.5], 180.0, 60.0, true),
        out::client_tick_end(),
    ]);
    s.tick(2).await;
    let skeleton = s.fixture_mob("skeleton", [0.5, 64.0, -1.5]).await;
    s.tick(2).await;
    a.send(out::use_item(0, 3, 180.0, 60.0));
    s.until(&a, 30, "healing splash hurts skeleton", |st| {
        state_tracked_health(st, skeleton).is_some_and(|h| h < 20.0)
    })
    .await;
    a.assert_healthy();
}

/// VANILLA: `Consumables.MILK_BUCKET` (`32` ticks) runs
/// `ClearAllStatusEffectsConsumeEffect` -> `LivingEntity.removeAllEffects()`,
/// sending `ClientboundRemoveMobEffectPacket` for EVERY active effect,
/// removing attribute modifiers, and converting `milk_bucket` -> `bucket`.
/// EXPECT: all 4 active effects (`speed`, `strength`, `poison`, `resistance`)
/// receive `RemoveMobEffect` at `n + 32`, `st.effects` is empty, `movement_speed`
/// loses `minecraft:effect.speed`, and slot 36 holds `bucket`.
/// DETECTS: partial clearing, stale HUD icons, leftover speed attribute modifier.
#[tokio::test(start_paused = true)]
async fn milk_bucket_clears_all_effects_and_syncs_removals() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Milker").await;
    s.fixture_inventory(&a, &[(HOTBAR0, "milk_bucket", 1)])
        .await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    for eff in ["speed", "strength", "poison", "resistance"] {
        s.fixture_effect(&a, eff, 0, 2000).await;
    }
    s.tick(2).await;
    assert_eq!(
        a.st().effects.len(),
        4,
        "precondition: all 4 effects active"
    );

    let m = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    let n = s.now();
    s.tick(36).await;
    let ev = a.events_since(m);
    let me = a.entity();

    for eff in ["speed", "strength", "poison", "resistance"] {
        let eid = vanilla::mob_effect(eff);
        let ticks: Vec<u64> = ev
            .iter()
            .filter_map(|e| match e.pkt {
                Cb::RemoveMobEffect { id, effect } if id == me && effect == eid => Some(e.tick),
                _ => None,
            })
            .collect();
        assert_eq!(
            ticks,
            vec![n + 32],
            "expected RemoveMobEffect({eff}) at n+32:\n{}",
            quiet(&ev)
        );
    }
    assert!(
        a.st().effects.is_empty(),
        "client effects map must be empty"
    );

    let speed_attr = vanilla::attribute("movement_speed");
    let last_speed = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::UpdateAttributes { id, values } if *id == me => {
                values.iter().find(|v| v.attribute == speed_attr).cloned()
            }
            _ => None,
        })
        .last();
    assert_eq!(
        last_speed,
        Some(AttributeSnapshot {
            attribute: speed_attr,
            base: 0.10000000149011612,
            modifiers: vec![],
        }),
        "speed modifier must be cleared after milk"
    );

    let slot36 = a.st().inventory.get(HOTBAR0).cloned().unwrap_or_default();
    assert_eq!((slot36.name(), slot36.count), ("bucket", 1));
    a.assert_healthy();
}

// ============================================================================
// 6. Mixed-source invulnerability frames (lava + weaker/stronger melee)
// ============================================================================

/// VANILLA: `LivingEntity.hurtServer` shares `damageCooldownTime` (20) and `lastHurt`
/// across ALL damage sources:
/// - `lava` deals `4.0` (`damageCooldownTime = 20`, `lastHurt = 4.0`).
/// - 4 ticks later (`damageCooldownTime = 16 > 10`), a `stone_pickaxe` (`3.0 <= 4.0`)
///   is rejected (health unchanged, A hears `entity.player.attack.nodamage`).
/// - With a `diamond_sword` (`7.0 > 4.0`) inside the same window (4 ticks after
///   `lava`), only the difference `7.0 - 4.0 = 3.0` is applied (`tookFullDamage = false`,
///   so NO `DamageEvent` for the partial hit).
/// EXPECT: weaker hit rejected (`16.0`), stronger hit deals `3.0` difference (`13.0`).
/// DETECTS: per-source cooldowns or full double-damage on mixed sources.
#[tokio::test(start_paused = true)]
async fn mixed_source_lava_followed_by_weaker_and_stronger_melee_in_iframes() {
    async fn run_after_lava(weapon: &str) -> (f32, Vec<Event>, Vec<Event>, i32, i32) {
        let s = Server::start(Spec::survival()).await;
        s.service.enable_control().expect("enable_control");
        let a = s.join("Attacker").await;
        let b = s.join("Victim").await;
        s.fixture_block([2, 63, 0], "lava", &[("level", "0")]).await;
        s.fixture_inventory(&a, &[(HOTBAR0, weapon, 1)]).await;
        s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
        s.fixture_vitals(&b, 20.0, 17, 0.0, 0.0).await;
        for _ in 0..2 {
            place(&a, A_POS, YAW_POS_X, true);
            place(&b, [2.5, 64.0, 0.5], YAW_NEG_X, true);
            s.tick(1).await;
        }
        s.tick(CHARGE).await;

        // B steps into lava pit at [2, 63, 0] -> takes 4.0 lava damage at next tick, then steps out.
        step(&s, &b, [2.5, 63.0, 0.5], true).await;
        assert_health(&b, 16.0, "lava 4.0 contact");
        step(&s, &b, [2.5, 64.0, 0.5], false).await;
        // Now 2 ticks elapsed since lava hit (damageCooldownTime = 18 > 10). Step 2 more -> 16 > 10.
        s.tick(2).await;

        let ma = a.mark();
        let mb = b.mark();
        a.send(out::attack(b.entity()));
        s.tick(2).await;
        let hp = health(&b);
        let eva = a.events_since(ma);
        let evb = b.events_since(mb);
        let aid = a.entity();
        let bid = b.entity();
        a.assert_healthy();
        b.assert_healthy();
        (hp, eva, evb, aid, bid)
    }

    // Weaker hit: stone_pickaxe (3.0 <= 4.0) -> rejected, B stays 16.0, A hears nodamage.
    let (hp_weak, eva_weak, _, _, _) = run_after_lava("stone_pickaxe").await;
    assert_eq!(
        hp_weak, 16.0,
        "3.0 melee inside 4.0 lava iframe must be rejected"
    );
    assert!(
        has_sound(&eva_weak, "entity.player.attack.nodamage"),
        "expected nodamage sound on rejected 3.0 hit; sounds={:?}",
        sound_names(&eva_weak)
    );

    // Stronger hit: diamond_sword (7.0 > 4.0) -> difference 7.0 - 4.0 = 3.0 applied -> 13.0, no DamageEvent.
    let (hp_strong, _, evb_strong, _, bid) = run_after_lava("diamond_sword").await;
    assert_eq!(
        hp_strong, 13.0,
        "7.0 sword inside 4.0 lava iframe must deal 3.0 difference (16 -> 13)"
    );
    assert!(
        damage_events(&evb_strong, bid).is_empty(),
        "difference hit (tookFullDamage=false) must emit no DamageEvent:\n{}",
        quiet(&evb_strong)
    );
}
