//! Original bounded collision/mining corpus for the operator-owned reference runtime.
use smolmc_protocol_777::pvp::Item;
use smolmc_world::{Material, collision};
fn main() {
    let mut collisions = Vec::new();
    for x in [15.25, 15.5, 15.69] {
        for y in [0., 0.125, 1., 2.] {
            for z in [-1.5, 0.5] {
                for d in [[1., -0.2, 0.], [1., 0.3, 0.4], [-0.3, -1.5, 1.]] {
                    let p = [x, y, z];
                    let r = collision::resolve(p, d, false, false, |p| {
                        if p[1] == -1 || p[0] == 16 && (-1..3).contains(&p[1]) {
                            Material::Stone
                        } else {
                            Material::Air
                        }
                    })
                    .unwrap();
                    collisions.push(serde_json::json!({"position":p,"wanted":d,"result":r.delta}));
                }
            }
        }
    }
    let mut mining = Vec::new();
    for name in [
        "stone",
        "oak_planks",
        "oak_log",
        "chest",
        "sand",
        "white_wool",
        "dirt",
        "snow",
        "snow_block",
        "oak_leaves",
        "obsidian",
        "bedrock",
        "short_grass",
        "torch",
        "wall_torch",
        "oak_door",
        "netherite_block",
        "diamond_ore",
        "furnace",
        "iron_ore",
        "cobweb",
        "glowstone",
        "vine",
        "hay_block",
        "sculk",
        "magma_block",
        "pumpkin",
        "gold_block",
        "ancient_debris",
        "deepslate",
        "end_portal_frame",
        "scaffolding",
        "note_block",
        "red_wool",
        "copper_ore",
        "lapis_ore",
    ] {
        let Some(m) = Material::parse(&format!("minecraft:{name}"), None) else {
            continue;
        };
        for item in [
            Item::Empty,
            Item::WoodenSword,
            Item::StoneSword,
            Item::IronSword,
            Item::DiamondSword,
            Item::WoodenShovel,
            Item::StoneShovel,
            Item::IronShovel,
            Item::DiamondShovel,
            Item::WoodenPickaxe,
            Item::StonePickaxe,
            Item::IronPickaxe,
            Item::DiamondPickaxe,
            Item::WoodenAxe,
            Item::StoneAxe,
            Item::IronAxe,
            Item::DiamondAxe,
        ]
        .into_iter()
        .chain(
            [
                "golden_pickaxe",
                "copper_pickaxe",
                "netherite_pickaxe",
                "golden_axe",
                "netherite_shovel",
                "copper_sword",
                "netherite_sword",
                "wooden_hoe",
                "golden_hoe",
                "netherite_hoe",
                "shears",
                "trident",
                "mace",
                "iron_spear",
            ]
            .map(|n| Item::named(&format!("minecraft:{n}"), 1).expect("vanilla item")),
        ) {
            for grounded in [true, false] {
                // No active effects: the attribute terms use their vanilla
                // defaults (`mining_progress` doc).
                let effects = smolmc_sessions::effects::ActiveEffects::default();
                let progress =
                    smolmc_sessions::gameplay::mining_progress(m, item, grounded, &effects, None);
                mining.push(serde_json::json!({"block":m.state(),"item":item.id(),"grounded":grounded,"progress":if progress.is_finite(){progress as f64}else{-1.}}));
            }
        }
    }
    let mut fall = Vec::new();
    for height in [
        0.0f64, 1.0, 2.0, 3.0, 3.5, 3.9, 3.99, 4.0, 4.1, 5.0, 6.0, 7.9375, 8.0, 10.0, 12.0, 23.0,
    ] {
        for bed in [false, true] {
            let eff = if bed { height * 0.5 } else { height };
            let dmg = (((eff + 1.0e-6) - 3.0).floor() as i32).max(0);
            fall.push(serde_json::json!({"height": height, "bed": bed, "damage": dmg}));
        }
    }
    println!(
        "{}",
        serde_json::json!({"collisions":collisions,"mining":mining,"fall":fall})
    );
}
