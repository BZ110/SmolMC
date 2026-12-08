//! Generated vanilla 26.3 enchantment registry & `/enchant` max-level boundary catalog (`Awaiting validation`).
//! Derived from all 43 JSONs under `unz/data/minecraft/enchantment/*.json` and `unz/data/minecraft/tags/item/enchantable/*.json`.
//! VANILLA: `server/commands/EnchantCommand.java` (`enchant`: checks `level > enchantment.getMaxLevel()` ->
//!   `commands.enchant.failed.level`), Configuration `REGISTRY_DATA` (`minecraft:enchantment`).
//! EXPECT: each enchantment is present in the synced `minecraft:enchantment` registry; operator
//!   `/enchant` accepts `max_level` on a supported item and rejects `max_level + 1`.
//! DETECTS: missing enchantment registry entries, wrong `max_level` caps, or broken item-tag compatibility.

use crate::vanilla_likeness::harness::{Server, Spec};

async fn check_enchantment_registry(name: &str) {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Enchanter").await;
    let key = format!("minecraft:{name}");
    assert!(
        a.st()
            .registry_index("minecraft:enchantment", &key)
            .is_some(),
        "minecraft:enchantment registry missing {key}"
    );
    a.assert_healthy();
}

async fn check_enchant_max_level(name: &str, max_level: i32, sample_item: &str) {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Enchanter").await;
    s.grant_operator(&a).await;
    s.fixture_inventory(&a, &[(36, sample_item, 1)]).await;
    s.tick(1).await;

    // max_level + 1 must fail with commands.enchant.failed.level.
    let over = max_level + 1;
    s.command_feedback(
        &a,
        &format!("enchant Enchanter minecraft:{name} {over}"),
        "commands.enchant.failed.level",
        5,
    )
    .await;

    // max_level must succeed with commands.enchant.success.single.
    s.command_feedback(
        &a,
        &format!("enchant Enchanter minecraft:{name} {max_level}"),
        "commands.enchant.success.single",
        5,
    )
    .await;
    a.assert_healthy();
}

macro_rules! enchantment_cases {
    ($($mod_name:ident: ($name:literal, $max_lvl:expr, $item:literal),)*) => {$(
        mod $mod_name {
            use super::*;
            #[tokio::test(start_paused = true)]
            async fn synced_in_enchantment_registry() {
                check_enchantment_registry($name).await;
            }
            #[tokio::test(start_paused = true)]
            async fn enchant_command_accepts_max_level_and_rejects_max_plus_1() {
                check_enchant_max_level($name, $max_lvl, $item).await;
            }
        }
    )*};
}

enchantment_cases! {
    aqua_affinity: ("aqua_affinity", 1i32, "diamond_helmet"),
    bane_of_arthropods: ("bane_of_arthropods", 5i32, "diamond_sword"),
    binding_curse: ("binding_curse", 1i32, "diamond_boots"),
    blast_protection: ("blast_protection", 4i32, "diamond_boots"),
    breach: ("breach", 4i32, "mace"),
    channeling: ("channeling", 1i32, "trident"),
    density: ("density", 5i32, "mace"),
    depth_strider: ("depth_strider", 3i32, "diamond_boots"),
    efficiency: ("efficiency", 5i32, "diamond_axe"),
    feather_falling: ("feather_falling", 4i32, "diamond_boots"),
    fire_aspect: ("fire_aspect", 2i32, "diamond_sword"),
    fire_protection: ("fire_protection", 4i32, "diamond_boots"),
    flame: ("flame", 1i32, "bow"),
    fortune: ("fortune", 3i32, "diamond_axe"),
    frost_walker: ("frost_walker", 2i32, "diamond_boots"),
    impaling: ("impaling", 5i32, "trident"),
    infinity: ("infinity", 1i32, "bow"),
    knockback: ("knockback", 2i32, "diamond_sword"),
    looting: ("looting", 3i32, "diamond_sword"),
    loyalty: ("loyalty", 3i32, "trident"),
    luck_of_the_sea: ("luck_of_the_sea", 3i32, "fishing_rod"),
    lunge: ("lunge", 3i32, "diamond_spear"),
    lure: ("lure", 3i32, "fishing_rod"),
    mending: ("mending", 1i32, "diamond_boots"),
    multishot: ("multishot", 1i32, "crossbow"),
    piercing: ("piercing", 4i32, "crossbow"),
    power: ("power", 5i32, "bow"),
    projectile_protection: ("projectile_protection", 4i32, "diamond_boots"),
    protection: ("protection", 4i32, "diamond_boots"),
    punch: ("punch", 2i32, "bow"),
    quick_charge: ("quick_charge", 3i32, "crossbow"),
    respiration: ("respiration", 3i32, "diamond_helmet"),
    riptide: ("riptide", 3i32, "trident"),
    sharpness: ("sharpness", 5i32, "diamond_sword"),
    silk_touch: ("silk_touch", 1i32, "diamond_axe"),
    smite: ("smite", 5i32, "diamond_sword"),
    soul_speed: ("soul_speed", 3i32, "diamond_boots"),
    sweeping_edge: ("sweeping_edge", 3i32, "diamond_sword"),
    swift_sneak: ("swift_sneak", 3i32, "diamond_leggings"),
    thorns: ("thorns", 3i32, "diamond_boots"),
    unbreaking: ("unbreaking", 3i32, "diamond_boots"),
    vanishing_curse: ("vanishing_curse", 1i32, "diamond_boots"),
    wind_burst: ("wind_burst", 3i32, "mace"),
}
