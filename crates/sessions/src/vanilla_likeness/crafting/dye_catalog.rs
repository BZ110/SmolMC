//! Generated vanilla 26.3 16-color armor dyeing exact RGB catalog (`Awaiting validation`).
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
    kit.give(&[(9, "leather_chestplate", 1), (10, dye, 1)])
        .await;
    let inv = Win::inventory();
    kit.move_stack(&inv, inv.inv(9), inv.cell(0)).await;
    kit.move_stack(&inv, inv.inv(10), inv.cell(1)).await;
    let res = kit.slot(&inv, 0);
    assert_eq!(
        (res.name(), res.count),
        ("leather_chestplate", 1),
        "{dye}: expected dyed chestplate, got {}",
        res.show()
    );
    let cid = vanilla::component_id("dyed_color");
    let got_rgb = res.components.iter().find_map(|(id, c)| match c {
        Component::DyedColor(rgb) if *id == cid => Some(*rgb & 0x00FF_FFFF),
        _ => None,
    });
    assert_eq!(
        got_rgb,
        Some(want_rgb),
        "{dye}: expected dyed_color {want_rgb:#08x}, got {got_rgb:?}"
    );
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
    dye_white: ("white_dye", 16383998i32),
    dye_orange: ("orange_dye", 16351261i32),
    dye_magenta: ("magenta_dye", 13061821i32),
    dye_light_blue: ("light_blue_dye", 3847130i32),
    dye_yellow: ("yellow_dye", 16701501i32),
    dye_lime: ("lime_dye", 8439583i32),
    dye_pink: ("pink_dye", 15961002i32),
    dye_gray: ("gray_dye", 4673362i32),
    dye_light_gray: ("light_gray_dye", 10329495i32),
    dye_cyan: ("cyan_dye", 1481884i32),
    dye_purple: ("purple_dye", 8991416i32),
    dye_blue: ("blue_dye", 3949738i32),
    dye_brown: ("brown_dye", 8606770i32),
    dye_green: ("green_dye", 6192150i32),
    dye_red: ("red_dye", 11546150i32),
    dye_black: ("black_dye", 1908001i32),
}
