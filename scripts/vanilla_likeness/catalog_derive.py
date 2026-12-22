#!/usr/bin/env python3
"""Generate source-grounded behavioral parity matrices from official vanilla
26.3 datagen reports (/tmp/vl-reports/out/reports/minecraft/components/item/*.json)
and ExtractCatalog26_3.java (target/vl-recovered/catalog-blocks-potions-26.3.json).

Generates:
  - crates/sessions/src/vanilla_likeness/combat/weapons_catalog.rs   (88 tests)
  - crates/sessions/src/vanilla_likeness/combat/armor_catalog.rs     (87 tests)
  - crates/sessions/src/vanilla_likeness/items/stack_limits_catalog.rs (316 tests)
  - crates/sessions/src/vanilla_likeness/survival/potions_catalog.rs (42 tests)
  - crates/sessions/src/vanilla_likeness/blocks/families_catalog.rs  (187 tests)
"""
import glob, json, os, sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
VL = os.path.join(ROOT, "crates/sessions/src/vanilla_likeness")
ITEMS_DIR = os.environ.get("VL_COMPONENT_REPORTS", "/tmp/vl-reports/out/reports/minecraft/components/item")
CAT_JSON = os.path.join(ROOT, "target/vl-recovered/catalog-blocks-potions-26.3.json")

item_reports = sorted(glob.glob(f"{ITEMS_DIR}/*.json"))
if not item_reports:
    sys.exit(f"No vanilla item component reports at {ITEMS_DIR}; refusing to regenerate catalogs")
cat = json.load(open(CAT_JSON))

weapons, armor, stack16, stack1 = [], [], [], []
for p in item_reports:
    name = os.path.basename(p)[:-5]
    c = json.load(open(p))["components"]
    ms = c.get("minecraft:max_stack_size", 64)
    if ms == 16:
        stack16.append(name)
    elif ms == 1:
        stack1.append(name)
    mods = c.get("minecraft:attribute_modifiers", [])
    atk = next((m["amount"] for m in mods if m["type"] == "minecraft:attack_damage" and m["slot"] == "mainhand"), None)
    if atk is not None:
        spd = next((m["amount"] for m in mods if m["type"] == "minecraft:attack_speed" and m["slot"] == "mainhand"), 0.0)
        weapons.append((name, float(atk), float(spd), int(c.get("minecraft:max_damage", 0))))
    eq = c.get("minecraft:equippable", {})
    slot = eq.get("slot")
    if slot in ("head", "chest", "legs", "feet"):
        arm = sum(float(m["amount"]) for m in mods if m["type"] == "minecraft:armor")
        if arm > 0.0:
            tough = sum(float(m["amount"]) for m in mods if m["type"] == "minecraft:armor_toughness")
            kb = sum(float(m["amount"]) for m in mods if m["type"] == "minecraft:knockback_resistance")
            armor.append((name, slot, arm, tough, kb, int(c.get("minecraft:max_damage", 0))))


def write(rel, text):
    out = os.path.join(VL, rel)
    open(out, "w").write(text)
    print(f"wrote {rel} ({len(text.splitlines())} lines)")


# 1. combat/weapons_catalog.rs
rows = []
for name, atk, spd, max_dmg in weapons:
    rows.append(f'    {name}: ("{name}", {atk!r}_f64, {spd!r}_f64, {max_dmg}i32),')
write("combat/weapons_catalog.rs", """//! Generated vanilla 26.3 melee weapon & tool attribute + combat damage catalog (`Awaiting validation`).
//! Derived from official 26.3 datagen `components/item/*.json` (`DataComponents.ATTRIBUTE_MODIFIERS`).
//! VANILLA: `world/entity/player/Player.java` (`attack`), `Attributes.ATTACK_DAMAGE` (base 1.0),
//!   `Attributes.ATTACK_SPEED` (base 4.0).
//! EXPECT: holding each tool/weapon in hotbar 0 syncs its exact `attack_damage` and
//!   `attack_speed` attribute modifiers and deals exact full-charge melee damage `1.0 + mod`.
//! DETECTS: missing weapon/tool registrations (e.g. copper tools, spears, mace, trident),
//!   wrong damage/speed tables, or missing `UpdateAttributes`.

use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

async fn check_weapon_attributes(item: &str, dmg_mod: f64, spd_mod: f64) {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Wielder").await;
    let m = a.mark();
    s.fixture_inventory(&a, &[(36, item, 1)]).await;
    s.tick(2).await;
    let ev = a.events_since(m);
    let atk_attr = vanilla::attribute("attack_damage");
    let spd_attr = vanilla::attribute("attack_speed");
    let mut got_dmg = None;
    let mut got_spd = None;
    for e in &ev {
        if let Cb::UpdateAttributes { id, values } = &e.pkt
            && *id == a.entity()
        {
            for v in values {
                if v.attribute == atk_attr {
                    got_dmg = Some(v.base + v.modifiers.iter().filter(|m| m.2 == 0).map(|m| m.1).sum::<f64>());
                }
                if v.attribute == spd_attr {
                    got_spd = Some(v.base + v.modifiers.iter().filter(|m| m.2 == 0).map(|m| m.1).sum::<f64>());
                }
            }
        }
    }
    let want_dmg = 1.0 + dmg_mod;
    let want_spd = 4.0 + spd_mod;
    assert!(
        got_dmg.is_some_and(|g| (g - want_dmg).abs() < 1e-3),
        "{item}: expected attack_damage={want_dmg}, got {got_dmg:?}; events:\n{}",
        fmt_events(&ev)
    );
    assert!(
        got_spd.is_some_and(|g| (g - want_spd).abs() < 1e-3),
        "{item}: expected attack_speed={want_spd}, got {got_spd:?}; events:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

async fn check_weapon_melee_damage(item: &str, dmg_mod: f64, spd_mod: f64) {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Attacker").await;
    let b = s.join("Target").await;
    let bid = b.entity();
    s.until(&a, 10, "target paired", |st| st.entities.contains_key(&bid)).await;
    a.move_to([0.5, 64.0, 0.5], true);
    b.move_to([2.0, 64.0, 0.5], true);
    s.fixture_inventory(&a, &[(36, item, 1)]).await;
    let atk_speed = (4.0 + spd_mod).max(0.1);
    let charge_ticks = (20.0 / atk_speed).ceil() as u64 + 3;
    s.tick(charge_ticks).await;
    let m = b.mark();
    a.send(out::attack(bid));
    s.tick(2).await;
    let want_hp = (20.0 - (1.0 + dmg_mod) as f32).max(0.0);
    let got_hp = b.st().health.map(|h| h.0);
    assert!(
        got_hp.is_some_and(|hp| (hp - want_hp).abs() < 1e-3),
        "{item}: full-charge hit expected target hp={want_hp}, got {got_hp:?};\n{}",
        fmt_events(&b.events_since(m))
    );
    a.assert_healthy();
    b.assert_healthy();
}

macro_rules! weapon_cases {
    ($($mod_name:ident: ($item:literal, $dmg:expr, $spd:expr, $_md:expr),)*) => {$(
        mod $mod_name {
            use super::*;
            #[tokio::test(start_paused = true)]
            async fn mainhand_attributes_sync() {
                check_weapon_attributes($item, $dmg, $spd).await;
            }
            #[tokio::test(start_paused = true)]
            async fn full_charge_melee_damage() {
                check_weapon_melee_damage($item, $dmg, $spd).await;
            }
        }
    )*};
}

weapon_cases! {
""" + "\n".join(rows) + "\n}\n")

# 2. combat/armor_catalog.rs
slot_idx = {"head": 5, "chest": 6, "legs": 7, "feet": 8}
wrong_slot = {"head": 6, "chest": 7, "legs": 8, "feet": 5}
rows = []
for name, slot, arm, tough, kb, max_dmg in armor:
    rows.append(
        f'    {name}: ("{name}", {slot_idx[slot]}usize, {wrong_slot[slot]}i16, {arm!r}_f64, {tough!r}_f64, {kb!r}_f64),'
    )
write("combat/armor_catalog.rs", """//! Generated vanilla 26.3 armor catalog (`Awaiting validation`).
//! Derived from official 26.3 datagen `components/item/*.json` (`EQUIPPABLE`, `ATTRIBUTE_MODIFIERS`).
//! VANILLA: `world/damagesource/CombatRules.java` (`getDamageAfterAbsorb`),
//!   `world/inventory/ArmorSlot.java` (`mayPlace`), `Attributes.{ARMOR,ARMOR_TOUGHNESS,KNOCKBACK_RESISTANCE}`.
//! EXPECT: each armor piece syncs exact armor/toughness/knockback_resistance attributes when worn,
//!   is rejected from mismatched armor slots, and reduces a 7.0 `diamond_sword` melee hit by the
//!   exact vanilla `CombatRules.getDamageAfterAbsorb` formula.
//! DETECTS: missing armor sets (copper, netherite, turtle), wrong defense/toughness/KB values,
//!   or broken armor slot validation.

use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

fn vanilla_after_armor(damage: f32, armor: f32, toughness: f32) -> f32 {
    let f = 2.0 + toughness / 4.0;
    let g = (armor - damage / f).clamp(armor * 0.2, 20.0);
    damage * (1.0 - g / 25.0)
}

async fn check_armor_attributes(item: &str, slot: usize, arm: f64, tough: f64, kb: f64) {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Armored").await;
    let m = a.mark();
    s.fixture_inventory(&a, &[(slot, item, 1)]).await;
    s.tick(2).await;
    let ev = a.events_since(m);
    let arm_id = vanilla::attribute("armor");
    let tough_id = vanilla::attribute("armor_toughness");
    let kb_id = vanilla::attribute("knockback_resistance");
    let mut got_arm = None;
    let mut got_tough = None;
    let mut got_kb = None;
    for e in &ev {
        if let Cb::UpdateAttributes { id, values } = &e.pkt
            && *id == a.entity()
        {
            for v in values {
                let total = v.base + v.modifiers.iter().filter(|m| m.2 == 0).map(|m| m.1).sum::<f64>();
                if v.attribute == arm_id { got_arm = Some(total); }
                if v.attribute == tough_id { got_tough = Some(total); }
                if v.attribute == kb_id { got_kb = Some(total); }
            }
        }
    }
    assert!(got_arm.is_some_and(|g| (g - arm).abs() < 1e-3), "{item}: armor want {arm}, got {got_arm:?}");
    if tough > 0.0 {
        assert!(got_tough.is_some_and(|g| (g - tough).abs() < 1e-3), "{item}: toughness want {tough}, got {got_tough:?}");
    }
    if kb > 0.0 {
        assert!(got_kb.is_some_and(|g| (g - kb).abs() < 1e-3), "{item}: knockback_resistance want {kb}, got {got_kb:?}");
    }
    a.assert_healthy();
}

async fn check_armor_wrong_slot_rejected(item: &str, bad_slot: i16) {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("SlotCheck").await;
    s.fixture_inventory(&a, &[(36, item, 1)]).await;
    s.tick(1).await;
    // Pick up from slot 36 onto cursor, then click mismatched armor slot.
    let st1 = a.st().inventory_state;
    a.send(out::container_click(0, st1, 36, 0, out::PICKUP, &[], None));
    s.tick(1).await;
    let st2 = a.st().inventory_state;
    a.send(out::container_click(0, st2, bad_slot, 0, out::PICKUP, &[], None));
    s.tick(1).await;
    // Force authoritative resync.
    let stale = a.st().inventory_state.wrapping_add(1);
    a.send(out::container_click(0, stale, -1, 0, out::PICKUP, &[], None));
    s.tick(1).await;
    assert!(a.st().inventory[bad_slot as usize].is_empty(), "{item} must be rejected from slot {bad_slot}");
    assert_eq!(a.st().cursor.name(), item, "{item} must stay on cursor after wrong-slot click");
    a.assert_healthy();
}

async fn check_armor_reduction(item: &str, slot: usize, arm: f64, tough: f64) {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Attacker").await;
    let b = s.join("Defender").await;
    let bid = b.entity();
    s.until(&a, 10, "defender paired", |st| st.entities.contains_key(&bid)).await;
    a.move_to([0.5, 64.0, 0.5], true);
    b.move_to([2.0, 64.0, 0.5], true);
    s.fixture_inventory(&a, &[(36, "diamond_sword", 1)]).await;
    s.fixture_inventory(&b, &[(slot, item, 1)]).await;
    s.tick(15).await;
    let m = b.mark();
    a.send(out::attack(bid));
    s.tick(2).await;
    let want_hp = 20.0 - vanilla_after_armor(7.0, arm as f32, tough as f32);
    let got_hp = b.st().health.map(|h| h.0);
    assert!(
        got_hp.is_some_and(|hp| (hp - want_hp).abs() < 1e-3),
        "{item} (arm={arm}, tough={tough}): expected hp={want_hp}, got {got_hp:?};\n{}",
        fmt_events(&b.events_since(m))
    );
    a.assert_healthy();
    b.assert_healthy();
}

macro_rules! armor_cases {
    ($($mod_name:ident: ($item:literal, $slot:expr, $bad:expr, $arm:expr, $tough:expr, $kb:expr),)*) => {$(
        mod $mod_name {
            use super::*;
            #[tokio::test(start_paused = true)]
            async fn equip_syncs_armor_attributes() {
                check_armor_attributes($item, $slot, $arm, $tough, $kb).await;
            }
            #[tokio::test(start_paused = true)]
            async fn wrong_armor_slot_rejected() {
                check_armor_wrong_slot_rejected($item, $bad).await;
            }
            #[tokio::test(start_paused = true)]
            async fn reduces_diamond_sword_damage_by_vanilla_formula() {
                check_armor_reduction($item, $slot, $arm, $tough).await;
            }
        }
    )*};
}

armor_cases! {
""" + "\n".join(rows) + "\n}\n")

# 3. items/stack_limits_catalog.rs
rows16 = [f'    {n}: ("{n}", 16i32),' for n in stack16]
rows1 = [f'    {n}: ("{n}", 1i32),' for n in stack1]
write("items/stack_limits_catalog.rs", """//! Generated vanilla 26.3 non-64 item stack-size limit catalog (`Awaiting validation`).
//! Derived from official 26.3 datagen `components/item/*.json` (`minecraft:max_stack_size`).
//! VANILLA: `world/inventory/Slot.java` (`getMaxStackSize(ItemStack)`),
//!   `world/inventory/AbstractContainerMenu.java` (`doClick` PICKUP merge cap).
//! EXPECT: attempting to merge 1 additional item onto a full stack (`16` or `1`)
//!   in slot 9 never exceeds `max_stack_size` and leaves the extra item on the cursor.
//! DETECTS: items wrongly defaulting to max stack 64 or missing from item catalog.

use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::{Server, Spec};

async fn check_stack_cap(item: &str, max_stack: i32) {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Stacker").await;
    s.fixture_inventory(&a, &[(9, item, max_stack), (10, item, 1)]).await;
    s.tick(1).await;
    // Pick up slot 10 (1 item) onto cursor, then left-click full slot 9.
    let st1 = a.st().inventory_state;
    a.send(out::container_click(0, st1, 10, 0, out::PICKUP, &[], None));
    s.tick(1).await;
    let st2 = a.st().inventory_state;
    a.send(out::container_click(0, st2, 9, 0, out::PICKUP, &[], None));
    s.tick(1).await;
    let stale = a.st().inventory_state.wrapping_add(1);
    a.send(out::container_click(0, stale, -1, 0, out::PICKUP, &[], None));
    s.tick(1).await;
    let slot9 = a.st().inventory[9].clone();
    let cur = a.st().cursor.clone();
    assert_eq!(
        (slot9.name(), slot9.count),
        (item, max_stack),
        "{item} slot 9 must stay capped at max_stack_size={max_stack}, got {}x{}",
        slot9.count,
        slot9.name()
    );
    assert_eq!(
        (cur.name(), cur.count),
        (item, 1),
        "{item} cursor must retain 1 overflow item, got {}x{}",
        cur.count,
        cur.name()
    );
    a.assert_healthy();
}

macro_rules! stack_cap_cases {
    ($mod_ns:ident { $($name:ident: ($item:literal, $cap:expr),)* }) => {
        mod $mod_ns {
            use super::*;
            $(
                #[tokio::test(start_paused = true)]
                async fn $name() {
                    check_stack_cap($item, $cap).await;
                }
            )*
        }
    };
}

stack_cap_cases! {
    stack16 {
""" + "\n".join(rows16) + """
    }
}

stack_cap_cases! {
    stack1 {
""" + "\n".join(rows1) + """
    }
}
""")

# 4. survival/potions_catalog.rs
rows = []
for p in cat["potions"]:
    pname = p["potion"]
    effs = ", ".join(
        f'("{e["effect"]}", {e["duration"]}i32, {e["amplifier"]}i32, {"true" if e["instant"] else "false"})'
        for e in p["effects"]
    )
    # strong_harming's instant damage II (12) is lethal at the 10.0 default
    # (vanilla clamps to 0 -> death -> loot drop, LivingEntity.java:1241-1247
    # + ServerPlayer.java:994-1033), which would invalidate the glass-bottle
    # remainder; 20.0 keeps the row non-lethal (8.0 HP) while still
    # witnessing `6 << amp`.
    health = "20.0" if pname == "strong_harming" else "10.0"
    rows.append(f'    drink_{pname}: ("{pname}", {health}, &[{effs}]),')
write("survival/potions_catalog.rs", """//! Generated vanilla 26.3 potion effect catalog (`Awaiting validation`).
//! Derived from bootstrapped `BuiltInRegistries.POTION` in 26.3 (`ExtractCatalog26_3.java`).
//! VANILLA: `world/item/alchemy/Potions.java`, `PotionContents.java` (`applyToLivingEntity`),
//!   `Consumables.DEFAULT_DRINK` (`consumeSeconds = 1.6F` = 32 ticks).
//! EXPECT: drinking a `potion` with `potion_contents = <potion>` completes in 32 ticks,
//!   leaves a `glass_bottle` in hotbar 0, and emits exact `UpdateMobEffect(effect, amp, dur)`
//!   for every duration effect (or changes health immediately for instant healing/harming).
//! FIXTURE NOTE: saturation 0 keeps vanilla natural regeneration (`FoodData.java:48-58`
//!   requires `saturation > 0`) out of the 32-tick window, so the instant-health/damage
//!   hp assertions measure exactly the potion's instant amount (heal `4 << amp`,
//!   harm `6 << amp`, `HealOrHarmMobEffect.java:18-44`) with no regen term.
//!   Each row pins its own fixture health (default 10.0). `strong_harming` uses 20.0:
//!   instant damage II (12) at 10 HP is lethal in vanilla — health clamps to 0, the
//!   player dies and drops its loot (`LivingEntity.java:1241-1247`,
//!   `ServerPlayer.java:994-1033`) — so the glass-bottle remainder would not hold;
//!   20.0 keeps the row non-lethal (8.0 HP) while still witnessing `6 << amp`.
//! DETECTS: missing potion registry entries, wrong durations/amplifiers, or missing bottle remainder.

use crate::vanilla_likeness::harness::codec::Wr;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::{self, play_sb as sb};

fn creative_potion_slot(slot: i16, potion: &str) -> Vec<u8> {
    let pid = vanilla::POTIONS
        .iter()
        .position(|&p| p == potion)
        .unwrap_or_else(|| panic!("unknown potion {potion}")) as i32;
    let mut payload = Wr::default();
    payload.u8(1).varint(pid).u8(0).varint(0).u8(0);
    let mut w = Wr::packet(sb::SET_CREATIVE_MODE_SLOT);
    w.i16(slot)
        .varint(1)
        .varint(vanilla::item_id("potion"))
        .varint(1)
        .varint(0)
        .varint(vanilla::component_id("potion_contents"))
        .varint(payload.0.len() as i32)
        .raw(&payload.0);
    w.finish()
}

async fn check_drink_potion(potion: &str, health: f32, expected: &[(&str, i32, i32, bool)]) {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Drinker").await;
    s.fixture_vitals(&a, health, 20, 0.0, 0.0).await;
    s.fixture_game_mode(&a, 1).await;
    a.send(creative_potion_slot(36, potion));
    s.tick(2).await;
    s.fixture_game_mode(&a, 0).await;
    s.tick(1).await;

    let m = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    s.tick(36).await;
    let ev = a.events_since(m);

    for &(eff_name, dur, amp, instant) in expected {
        if instant {
            let hp = a.st().health.map(|h| h.0).unwrap_or(health);
            if eff_name == "instant_health" {
                let want = (health + (4 << amp) as f32).min(20.0);
                assert!((hp - want).abs() < 1e-3, "{potion}: instant_health want hp={want}, got {hp}");
            } else if eff_name == "instant_damage" {
                let want = (health - (6 << amp) as f32).max(0.0);
                assert!((hp - want).abs() < 1e-3, "{potion}: instant_damage want hp={want}, got {hp}");
            }
        } else {
            let eid = vanilla::mob_effect(eff_name);
            let saw = ev.iter().any(|e| matches!(
                e.pkt,
                Cb::UpdateMobEffect { id, effect, amplifier, duration, .. }
                    if id == a.entity() && effect == eid && amplifier == amp && duration == dur
            ));
            assert!(
                saw,
                "{potion}: expected UpdateMobEffect({eff_name}#{eid}, amp={amp}, dur={dur});\n{}",
                fmt_events(&ev)
            );
        }
    }
    let stale = a.st().inventory_state.wrapping_add(1);
    a.send(out::container_click(0, stale, -1, 0, out::PICKUP, &[], None));
    s.tick(1).await;
    assert_eq!(a.st().inventory[36].name(), "glass_bottle", "{potion}: must leave glass_bottle");
    a.assert_healthy();
}

macro_rules! potion_cases {
    ($($fn_name:ident: ($potion:literal, $health:literal, $effs:expr),)*) => {$(
        #[tokio::test(start_paused = true)]
        async fn $fn_name() {
            check_drink_potion($potion, $health, $effs).await;
        }
    )*};
}

potion_cases! {
""" + "\n".join(rows) + "\n}\n")

# 5. blocks/families_catalog.rs
door_rows = [f'    {d["block"]}: ("{d["block"]}", {"true" if d["can_open_by_hand"] else "false"}),' for d in cat["doors"]]
gate_rows = [f'    {g}: "{g}",' for g in cat["fence_gates"]]
btn_rows = [f'    {b["block"]}: ("{b["block"]}", {b["ticks"]}u64),' for b in cat["buttons"]]
plate_rows = [f'    {p["block"]}: ("{p["block"]}", {"true" if p["kind"] == "EVERYTHING" else "false"}),' for p in cat["pressure_plates"]]
cp_rows = [f'    {c["powder"]}: ("{c["powder"]}", "{c["concrete"]}"),' for c in cat["concrete_powders"]]
bed_rows = [f'    {b}: "{b}",' for b in cat["beds"]]
candle_rows = [f'    {c}: "{c}",' for c in cat["candles"]]
shulker_rows = [f'    {s}: "{s}",' for s in cat["shulker_boxes"]]
light_rows = [f'    {l["block"]}: ("{l["block"]}", {l["light"]}u8),' for l in cat["light_blocks"]]

write("blocks/families_catalog.rs", """//! Generated vanilla 26.3 block-family behavioral matrices (`Awaiting validation`).
//! Derived from bootstrapped `BuiltInRegistries.BLOCK` in 26.3 (`ExtractCatalog26_3.java`):
//! 22 doors, 13 fence gates, 15 buttons, 15 pressure plates, 16 concrete powders,
//! 16 beds, 17 candles, 17 shulker boxes, and 56 default light-emitting blocks.
//! VANILLA: `DoorBlock.java`, `FenceGateBlock.java`, `ButtonBlock.java`,
//!   `PressurePlateBlock.java`, `ConcretePowderBlock.java`, `BedBlock.java`,
//!   `CandleBlock.java`, `ShulkerBoxBlock.java`, `BlockLightEngine.java`.

use super::util::*;
use crate::vanilla_likeness::harness::packets::{Cb, Component, MetaValue, out};
use crate::vanilla_likeness::harness::{Server, Spec};
use crate::vanilla_likeness::vanilla;

async fn setup_flat(tool: &str) -> (Server, crate::vanilla_likeness::harness::Client, i32) {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Builder").await;
    if tool != "hand" {
        s.fixture_inventory(&a, &[(36, tool, 16)]).await;
    }
    let y = a.position()[1].floor() as i32;
    a.move_to([0.5, f64::from(y), 0.5], true);
    s.tick(1).await;
    (s, a, y)
}

async fn check_door(block: &str, can_open_by_hand: bool) {
    let (s, a, y) = setup_flat("hand").await;
    let lo = [2, y, 0];
    let hi = [2, y + 1, 0];
    s.fixture_block(lo, block, &[("facing", "east"), ("half", "lower"), ("hinge", "left"), ("open", "false")]).await;
    s.fixture_block(hi, block, &[("facing", "east"), ("half", "upper"), ("hinge", "left"), ("open", "false")]).await;
    s.tick(1).await;
    use_on(&a, lo, WEST, face_center(WEST), 1);
    s.settle().await;
    s.tick(1).await;
    let want = if can_open_by_hand { "open=true" } else { "open=false" };
    assert!(describe(block_at(&a, lo)).contains(want), "{block} lower expected {want}, got {}", describe(block_at(&a, lo)));
    assert!(describe(block_at(&a, hi)).contains(want), "{block} upper expected {want}, got {}", describe(block_at(&a, hi)));
    a.assert_healthy();
}

async fn check_fence_gate(block: &str) {
    let (s, a, y) = setup_flat("hand").await;
    let pos = [2, y, 0];
    s.fixture_block(pos, block, &[("facing", "north"), ("open", "false")]).await;
    s.tick(1).await;
    use_on(&a, pos, WEST, face_center(WEST), 1);
    s.settle().await;
    s.tick(1).await;
    assert!(describe(block_at(&a, pos)).contains("open=true"), "{block} must open on interact");
    use_on(&a, pos, WEST, face_center(WEST), 2);
    s.settle().await;
    s.tick(1).await;
    assert!(describe(block_at(&a, pos)).contains("open=false"), "{block} must close on second interact");
    a.assert_healthy();
}

async fn check_button(block: &str, pulse_ticks: u64) {
    let (s, a, y) = setup_flat("hand").await;
    let pos = [2, y, 0];
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.fixture_block(pos, block, &[("face", "floor"), ("facing", "north"), ("powered", "false")]).await;
    s.tick(1).await;
    use_on(&a, pos, UP, face_center(UP), 1);
    s.settle().await;
    assert!(describe(block_at(&a, pos)).contains("powered=true"), "{block} pressed");
    s.tick(pulse_ticks - 1).await;
    assert!(describe(block_at(&a, pos)).contains("powered=true"), "{block} still powered at tick {}", pulse_ticks - 1);
    s.tick(1).await;
    assert!(describe(block_at(&a, pos)).contains("powered=false"), "{block} released at exact tick {pulse_ticks}");
    a.assert_healthy();
}

async fn check_pressure_plate(block: &str, reacts_to_items: bool) {
    let (s, a, y) = setup_flat("stone").await;
    let pos = [2, y, 0];
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.fixture_block(pos, block, &[("powered", "false")]).await;
    s.tick(1).await;
    a.send_all(vec![out::move_pos_rot([2.5, f64::from(y), 0.5], 0.0, 90.0, true), out::client_tick_end()]);
    s.tick(1).await;
    assert!(describe(block_at(&a, pos)).contains("powered=true"), "{block} must activate when player stands on it");
    a.send(out::player_action(out::DROP_ITEM, [0, 0, 0], DOWN, 0));
    s.settle().await;
    a.send_all(vec![out::move_pos([0.5, f64::from(y), 0.5], true), out::client_tick_end()]);
    s.tick(25).await;
    let want = if reacts_to_items { "powered=true" } else { "powered=false" };
    assert!(describe(block_at(&a, pos)).contains(want), "{block} item sensitivity expected {want}, got {}", describe(block_at(&a, pos)));
    a.assert_healthy();
}

async fn check_concrete_powder(powder: &str, concrete: &str) {
    let (s, a, y) = setup_flat(powder).await;
    s.fixture_block([3, y, 0], "water", &[("level", "0")]).await;
    s.tick(1).await;
    use_on(&a, [2, y - 1, 0], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(2).await;
    assert_eq!(block_at(&a, [2, y, 0]), vanilla::default_state(concrete), "{powder} placed next to water must solidify to {concrete}");
    a.assert_healthy();
}

async fn check_bed(block: &str) {
    let (s, a, y) = setup_flat(block).await;
    a.send_all(vec![out::move_pos_rot([0.5, f64::from(y), 0.5], -90.0, 0.0, true), out::client_tick_end()]);
    s.tick(1).await;
    use_on(&a, [2, y - 1, 0], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    assert!(describe(block_at(&a, [2, y, 0])).starts_with(&format!("{block}[")), "{block} foot placed");
    assert!(describe(block_at(&a, [3, y, 0])).starts_with(&format!("{block}[")), "{block} head placed");
    // Break foot -> head must also clear to air.
    a.send(out::player_action(out::START_DESTROY_BLOCK, [2, y, 0], WEST, 2));
    s.tick(8).await;
    a.send(out::player_action(out::STOP_DESTROY_BLOCK, [2, y, 0], WEST, 3));
    s.settle().await;
    s.tick(2).await;
    assert_eq!(block_at(&a, [2, y, 0]), vanilla::default_state("air"), "{block} foot broken");
    assert_eq!(block_at(&a, [3, y, 0]), vanilla::default_state("air"), "{block} head removed with foot");
    a.assert_healthy();
}

async fn check_candle(block: &str) {
    let (s, a, y) = setup_flat("flint_and_steel").await;
    let pos = [2, y, 0];
    s.fixture_block(pos, block, &[("candles", "1"), ("lit", "false"), ("waterlogged", "false")]).await;
    s.tick(1).await;
    use_on(&a, pos, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    assert!(describe(block_at(&a, pos)).contains("lit=true"), "{block} lit by flint_and_steel");
    a.assert_healthy();
}

async fn check_shulker_box(block: &str) {
    let (s, a, y) = setup_flat("diamond_pickaxe").await;
    let pos = [2, y, 0];
    s.fixture_block(pos, block, &[("facing", "up")]).await;
    s.fixture_inventory(&a, &[(36, "diamond_pickaxe", 1), (37, "stone", 4)]).await;
    s.tick(1).await;
    use_on(&a, pos, WEST, face_center(WEST), 1);
    s.settle().await;
    s.tick(1).await;
    let (win, menu) = a.st().window.expect("shulker box menu opened");
    assert_eq!(menu, vanilla::menu("shulker_box"), "{block} must open shulker_box menu");
    let st_id = a.st().window_state;
    // Hotbar slot 1 in a 27-slot container is menu slot 27 + 27 + 1 = 55.
    a.send(out::container_click(win, st_id, 55, 0, out::QUICK_MOVE, &[], None));
    s.tick(1).await;
    a.send(out::container_close(win));
    s.tick(1).await;
    let mark = a.mark();
    a.send(out::player_action(out::START_DESTROY_BLOCK, pos, WEST, 2));
    s.tick(10).await;
    a.send(out::player_action(out::STOP_DESTROY_BLOCK, pos, WEST, 3));
    s.settle().await;
    s.tick(2).await;
    let ev = a.events_since(mark);
    let container_cid = vanilla::component_id("container");
    let kept = ev.iter().any(|e| match &e.pkt {
        Cb::EntityData { values, .. } => values.iter().any(|(k, v)| match v {
            MetaValue::Stack(st) if *k == 8 && st.name() == block => {
                st.components.iter().any(|(cid, c)| *cid == container_cid && matches!(c, Component::Container(slots) if slots.iter().any(|o| o.as_ref().is_some_and(|i| i.name() == "stone" && i.count == 4))))
            }
            _ => false,
        }),
        _ => false,
    });
    assert!(kept, "{block} drop must preserve 4x stone in `container` component");
    a.assert_healthy();
}

async fn check_light_emitter(block: &str, emission: u8) {
    let (s, a, y) = setup_flat("hand").await;
    let pos = [2, y, 0];
    let mark = a.mark();
    s.fixture_block(pos, block, &[]).await;
    s.tick(2).await;
    assert_eq!(block_at(&a, pos), vanilla::default_state(block), "{block} placed");
    // Vanilla sends ClientboundLightUpdatePacket (play_cb::LIGHT_UPDATE) whenever block light changes.
    let ev = a.events_since(mark);
    let has_light_pkt = ev.iter().any(|e| e.id == vanilla::play_cb::LIGHT_UPDATE);
    assert!(has_light_pkt, "{block} (light={emission}) must emit LightUpdate on placement");
    a.assert_healthy();
}

macro_rules! door_cases { ($($n:ident: ($b:literal, $h:expr),)*) => { mod doors { use super::*; $(#[tokio::test(start_paused = true)] async fn $n() { check_door($b, $h).await; })* } }; }
macro_rules! gate_cases { ($($n:ident: $b:literal,)*) => { mod fence_gates { use super::*; $(#[tokio::test(start_paused = true)] async fn $n() { check_fence_gate($b).await; })* } }; }
macro_rules! button_cases { ($($n:ident: ($b:literal, $t:expr),)*) => { mod buttons { use super::*; $(#[tokio::test(start_paused = true)] async fn $n() { check_button($b, $t).await; })* } }; }
macro_rules! plate_cases { ($($n:ident: ($b:literal, $i:expr),)*) => { mod pressure_plates { use super::*; $(#[tokio::test(start_paused = true)] async fn $n() { check_pressure_plate($b, $i).await; })* } }; }
macro_rules! concrete_cases { ($($n:ident: ($p:literal, $c:literal),)*) => { mod concrete_powders { use super::*; $(#[tokio::test(start_paused = true)] async fn $n() { check_concrete_powder($p, $c).await; })* } }; }
macro_rules! bed_cases { ($($n:ident: $b:literal,)*) => { mod beds { use super::*; $(#[tokio::test(start_paused = true)] async fn $n() { check_bed($b).await; })* } }; }
macro_rules! candle_cases { ($($n:ident: $b:literal,)*) => { mod candles { use super::*; $(#[tokio::test(start_paused = true)] async fn $n() { check_candle($b).await; })* } }; }
macro_rules! shulker_cases { ($($n:ident: $b:literal,)*) => { mod shulker_boxes { use super::*; $(#[tokio::test(start_paused = true)] async fn $n() { check_shulker_box($b).await; })* } }; }
macro_rules! light_cases { ($($n:ident: ($b:literal, $l:expr),)*) => { mod light_emitters { use super::*; $(#[tokio::test(start_paused = true)] async fn $n() { check_light_emitter($b, $l).await; })* } }; }

door_cases! {\n""" + "\n".join(door_rows) + "\n}\n"
+ "gate_cases! {\n" + "\n".join(gate_rows) + "\n}\n"
+ "button_cases! {\n" + "\n".join(btn_rows) + "\n}\n"
+ "plate_cases! {\n" + "\n".join(plate_rows) + "\n}\n"
+ "concrete_cases! {\n" + "\n".join(cp_rows) + "\n}\n"
+ "bed_cases! {\n" + "\n".join(bed_rows) + "\n}\n"
+ "candle_cases! {\n" + "\n".join(candle_rows) + "\n}\n"
+ "shulker_cases! {\n" + "\n".join(shulker_rows) + "\n}\n"
+ "light_cases! {\n" + "\n".join(light_rows) + "\n}\n")

print("TOTAL generated tests:", len(weapons)*2 + len(armor)*3 + len(stack16) + len(stack1) + len(cat["potions"]) + len(cat["doors"]) + len(cat["fence_gates"]) + len(cat["buttons"]) + len(cat["pressure_plates"]) + len(cat["concrete_powders"]) + len(cat["beds"]) + len(cat["candles"]) + len(cat["shulker_boxes"]) + len(cat["light_blocks"]))
