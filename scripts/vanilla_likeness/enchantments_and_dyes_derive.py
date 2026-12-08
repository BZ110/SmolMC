#!/usr/bin/env python3
"""Generate source-grounded vanilla 26.3 matrices from unz/data/minecraft/:
  1. combat/enchantments_catalog.rs         (43 enchantments x 2 = 86 tests)
  2. crafting/dye_catalog.rs                (16 DyeColor single-dye exact RGB = 16 tests)
  3. blocks/terracotta_and_falling_catalog.rs (16 glazed terracotta + 20 falling blocks = 36 tests)
"""
import glob, json, os, re

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
VL = os.path.join(ROOT, "crates/sessions/src/vanilla_likeness")

# Resolve item tags recursively from unz/data/minecraft/tags/item/
TAGS_DIR = os.path.join(ROOT, "unz/data/minecraft/tags/item")
tag_cache = {}
def resolve_item_tag(tag_ref: str) -> list[str]:
    if not tag_ref.startswith("#"):
        return [tag_ref.removeprefix("minecraft:")]
    rel = tag_ref.removeprefix("#minecraft:")
    if rel in tag_cache:
        return tag_cache[rel]
    path = os.path.join(TAGS_DIR, rel + ".json")
    out = []
    if os.path.exists(path):
        for v in json.load(open(path)).get("values", []):
            if isinstance(v, dict):
                v = v["id"]
            out.extend(resolve_item_tag(v))
    tag_cache[rel] = out
    return out

# 1. Enchantments (all 43 JSONs in unz/data/minecraft/enchantment/*.json)
ench_rows = []
for p in sorted(glob.glob(os.path.join(ROOT, "unz/data/minecraft/enchantment/*.json"))):
    name = os.path.basename(p)[:-5]
    data = json.load(open(p))
    max_lvl = int(data["max_level"])
    sup = data["supported_items"]
    items = resolve_item_tag(sup) if isinstance(sup, str) else [x.removeprefix("minecraft:") for x in sup]
    # Pick a concrete supported item (prefer diamond_* or first item).
    sample = next((i for i in items if i.startswith("diamond_")), items[0] if items else "diamond_sword")
    ench_rows.append(f'    {name}: ("{name}", {max_lvl}i32, "{sample}"),')

def write(rel, text):
    out = os.path.join(VL, rel)
    open(out, "w").write(text)
    print(f"wrote {rel} ({len(text.splitlines())} lines)")

write("combat/enchantments_catalog.rs", """//! Generated vanilla 26.3 enchantment registry & `/enchant` max-level boundary catalog (`Awaiting validation`).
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
        a.st().registry_index("minecraft:enchantment", &key).is_some(),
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
""" + "\n".join(ench_rows) + "\n}\n")

# 2. All 16 DyeColor exact RGB values from unz/net/minecraft/world/item/DyeColor.java
dye_src = open(os.path.join(ROOT, "unz/net/minecraft/world/item/DyeColor.java")).read()
dye_matches = re.findall(r'[A-Z_]+\(\d+,\s*"([a-z_]+)",\s*(\d+),', dye_src)
assert len(dye_matches) == 16, f"expected 16 DyeColors, found {len(dye_matches)}"
dye_rows = [f'    dye_{name}: ("{name}_dye", {int(rgb)}i32),' for name, rgb in dye_matches]

write("crafting/dye_catalog.rs", """//! Generated vanilla 26.3 16-color armor dyeing exact RGB catalog (`Awaiting validation`).
//! Derived from `unz/net/minecraft/world/item/DyeColor.java` (`textureDiffuseColor`) and
//! `DyedItemColor.java` (`applyDyes` on undyed `leather_chestplate`).
//! EXPECT: crafting `leather_chestplate` + each of the 16 dyes produces a `leather_chestplate`
//!   with exact `dyed_color` RGB matching `DyeColor.getTextureDiffuseColor() & 0xFFFFFF`.
//! DETECTS: missing dyes, wrong RGB table, or dropped `dyed_color` component patch.

use super::kit::{Kit, Win};
use crate::vanilla_likeness::harness::packets::Component;
use crate::vanilla_likeness::vanilla;

async fn check_single_dye_rgb(dye: &str, want_rgb: i32) {
    let kit = Kit::new().await;
    kit.give(&[(9, "leather_chestplate", 1), (10, dye, 1)]).await;
    let inv = Win::inventory();
    kit.move_stack(&inv, inv.inv(9), inv.cell(0)).await;
    kit.move_stack(&inv, inv.inv(10), inv.cell(1)).await;
    let res = kit.slot(&inv, 0);
    assert_eq!((res.name(), res.count), ("leather_chestplate", 1), "{dye}: expected dyed chestplate, got {}", res.show());
    let cid = vanilla::component_id("dyed_color");
    let got_rgb = res.components.iter().find_map(|(id, c)| match c {
        Component::DyedColor(rgb) if *id == cid => Some(*rgb & 0x00FF_FFFF),
        _ => None,
    });
    assert_eq!(got_rgb, Some(want_rgb), "{dye}: expected dyed_color {want_rgb:#08x}, got {got_rgb:?}");
    kit.c.assert_healthy();
}

macro_rules! dye_rgb_cases {
    ($($fn_name:ident: ($dye:literal, $rgb:expr),)*) => {$(
        #[tokio::test(start_paused = true)]
        async fn $fn_name() {
            check_single_dye_rgb($dye, $rgb).await;
        }
    )*};
}

dye_rgb_cases! {
""" + "\n".join(dye_rows) + "\n}\n")

# 3. All 16 glazed terracotta directional placements + 20 falling blocks
colors = [name for name, _ in dye_matches]
terra_rows = [f'    {c}_glazed_terracotta: "{c}_glazed_terracotta",' for c in colors]
falling_blocks = [
    "sand", "red_sand", "gravel", "anvil", "chipped_anvil", "damaged_anvil", "dragon_egg",
    "white_concrete_powder", "orange_concrete_powder", "magenta_concrete_powder",
    "light_blue_concrete_powder", "yellow_concrete_powder", "lime_concrete_powder",
    "pink_concrete_powder", "gray_concrete_powder", "light_gray_concrete_powder",
    "cyan_concrete_powder", "purple_concrete_powder", "blue_concrete_powder",
    "brown_concrete_powder", "green_concrete_powder", "red_concrete_powder", "black_concrete_powder",
]
fall_rows = [f'    {b}: "{b}",' for b in falling_blocks]

write("blocks/terracotta_and_falling_catalog.rs", """//! Generated vanilla 26.3 glazed terracotta facing & falling-block gravity catalog (`Awaiting validation`).
//! Derived from `GlazedTerracottaBlock.java` (`getStateForPlacement`: `facing = horizontalDirection.getOpposite()`)
//! and `FallingBlock.java` (`getDelayAfterPlace = 2`, spawns `FallingBlockEntity` when unsupported).
//! EXPECT:
//! - Placing each of the 16 `*_glazed_terracotta` blocks while facing east (`yaw = -90`)
//!   sets `facing=west` (opposite of player facing).
//! - Placing each of the 23 gravity blocks 2 blocks above solid ground (`y+2`) spawns
//!   `falling_block` and lands it on `[2, y, 0]` within 20 ticks.

use super::util::*;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Server, Spec};
use crate::vanilla_likeness::vanilla;

async fn check_glazed_terracotta(block: &str) {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Tiler").await;
    s.fixture_inventory(&a, &[(36, block, 1)]).await;
    let y = a.position()[1].floor() as i32;
    // Face east (yaw = -90) -> GlazedTerracottaBlock.getStateForPlacement sets facing=west.
    a.send_all(vec![out::move_pos_rot([0.5, f64::from(y), 0.5], -90.0, 0.0, true), out::client_tick_end()]);
    s.tick(1).await;
    use_on(&a, [2, y - 1, 0], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    let got = describe(block_at(&a, [2, y, 0]));
    assert!(got.starts_with(&format!("{block}[")) && got.contains("facing=west"), "{block} facing east expected facing=west, got {got}");
    a.assert_healthy();
}

async fn check_falling_block(block: &str) {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Dropper").await;
    s.fixture_inventory(&a, &[(36, block, 1)]).await;
    let y = a.position()[1].floor() as i32;
    a.move_to([0.5, f64::from(y), 0.5], true);
    // Support pillar at [3, y+2, 0] so we can place the falling block against its west face at [2, y+2, 0].
    s.fixture_block([3, y + 2, 0], "stone", &[]).await;
    s.tick(1).await;
    let m = a.mark();
    use_on(&a, [3, y + 2, 0], WEST, face_center(WEST), 1);
    s.settle().await;
    s.tick(20).await;
    let ev = a.events_since(m);
    assert!(
        ev.iter().any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == vanilla::entity_type("falling_block"))),
        "{block} placed over air must spawn falling_block entity"
    );
    assert_eq!(block_at(&a, [2, y + 2, 0]), vanilla::default_state("air"), "{block} origin must vacate");
    assert!(
        describe(block_at(&a, [2, y, 0])).starts_with(block),
        "{block} must land at [2, {y}, 0], got {}",
        describe(block_at(&a, [2, y, 0]))
    );
    a.assert_healthy();
}

macro_rules! terracotta_cases { ($($n:ident: $b:literal,)*) => { mod glazed_terracotta { use super::*; $(#[tokio::test(start_paused = true)] async fn $n() { check_glazed_terracotta($b).await; })* } }; }
macro_rules! falling_cases { ($($n:ident: $b:literal,)*) => { mod falling_blocks { use super::*; $(#[tokio::test(start_paused = true)] async fn $n() { check_falling_block($b).await; })* } }; }

terracotta_cases! {
""" + "\n".join(terra_rows) + "\n}\n\nfalling_cases! {\n" + "\n".join(fall_rows) + "\n}\n")

print("TOTAL generated tests:", len(ench_rows)*2 + len(dye_rows) + len(terra_rows) + len(fall_rows))
