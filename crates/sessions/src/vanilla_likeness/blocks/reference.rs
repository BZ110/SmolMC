//! Vanilla mining formulas, ported line by line (Java `float` = Rust `f32`).
//!
//! - `world/item/component/Tool.java` `getMiningSpeed`, `isCorrectForDrops`
//! - `world/item/ToolMaterial.java` (`applyToolProperties`: rules
//!   `deniesDrops(incorrect_for_<tier>)`, `minesAndDrops(mineable/<kind>, speed)`;
//!   `applySwordProperties`: cobweb 15 + drops, `sword_instantly_mines`
//!   `Float.MAX_VALUE`, `sword_efficient` 1.5, damage_per_block 2)
//! - `world/item/ShearsItem.java` `createToolProperties`
//! - `world/item/Item.java` `getDestroySpeed` (no TOOL component -> 1.0F)
//! - `world/entity/player/Player.java` `getDestroySpeed`, `hasCorrectToolForDrops`
//! - `world/level/block/state/BlockBehaviour.java` `getDestroyProgress`
//! - `server/level/ServerPlayerGameMode.java` STOP_DESTROY_BLOCK tolerance 0.7F
//!
//! They compute expected values from vanilla data only; they never call
//! implementation code.
use super::generated::{FACTS, Facts, TAGS};

pub fn facts(name: &str) -> &'static Facts {
    FACTS
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no generated facts for {name}"))
}
fn tag_bit(tag: &str) -> u32 {
    1 << TAGS
        .iter()
        .position(|t| *t == tag)
        .unwrap_or_else(|| panic!("tag {tag} not generated"))
}
pub fn in_tag(f: &Facts, tag: &str) -> bool {
    f.tags & tag_bit(tag) != 0
}

/// A `Tool.Rule`: block set test, optional speed, optional correct_for_drops.
#[derive(Clone, Copy)]
enum Blocks {
    Tag(&'static str),
    Cobweb,
}
#[derive(Clone, Copy)]
struct Rule {
    blocks: Blocks,
    speed: Option<f32>,
    correct: Option<bool>,
}
/// `Tool` component (only the fields mining uses), `None` for items without it.
pub struct ToolComponent {
    rules: Vec<Rule>,
    pub default_speed: f32,
    pub damage_per_block: i32,
    pub can_destroy_in_creative: bool,
}

/// `ToolMaterial` constants: (prefix, incorrect tag, durability, speed).
pub const MATERIALS: &[(&str, &str, i32, f32)] = &[
    ("wooden", "incorrect_for_wooden_tool", 59, 2.0),
    ("stone", "incorrect_for_stone_tool", 131, 4.0),
    ("copper", "incorrect_for_copper_tool", 190, 5.0),
    ("iron", "incorrect_for_iron_tool", 250, 6.0),
    ("diamond", "incorrect_for_diamond_tool", 1561, 8.0),
    ("golden", "incorrect_for_gold_tool", 32, 12.0),
    ("netherite", "incorrect_for_netherite_tool", 2031, 9.0),
];

pub fn tool(item: &str) -> Option<ToolComponent> {
    if item == "hand" {
        return None;
    }
    if item == "shears" {
        // ShearsItem.createToolProperties: Tool(rules, 1.0F, 1, true); Items.SHEARS durability 238.
        return Some(ToolComponent {
            rules: vec![
                Rule {
                    blocks: Blocks::Cobweb,
                    speed: Some(15.0),
                    correct: Some(true),
                },
                Rule {
                    blocks: Blocks::Tag("shears_extreme_breaking_speed"),
                    speed: Some(15.0),
                    correct: None,
                },
                Rule {
                    blocks: Blocks::Tag("shears_major_breaking_speed"),
                    speed: Some(5.0),
                    correct: None,
                },
                Rule {
                    blocks: Blocks::Tag("shears_minor_breaking_speed"),
                    speed: Some(2.0),
                    correct: None,
                },
            ],
            default_speed: 1.0,
            damage_per_block: 1,
            can_destroy_in_creative: true,
        });
    }
    let (mat, kind) = item.split_once('_')?;
    let (_, incorrect, _, speed) = *MATERIALS.iter().find(|m| m.0 == mat)?;
    if kind == "sword" {
        return Some(ToolComponent {
            rules: vec![
                Rule {
                    blocks: Blocks::Cobweb,
                    speed: Some(15.0),
                    correct: Some(true),
                },
                Rule {
                    blocks: Blocks::Tag("sword_instantly_mines"),
                    speed: Some(f32::MAX),
                    correct: None,
                },
                Rule {
                    blocks: Blocks::Tag("sword_efficient"),
                    speed: Some(1.5),
                    correct: None,
                },
            ],
            default_speed: 1.0,
            damage_per_block: 2,
            can_destroy_in_creative: false,
        });
    }
    let mineable = match kind {
        "pickaxe" => "mineable/pickaxe",
        "axe" => "mineable/axe",
        "shovel" => "mineable/shovel",
        "hoe" => "mineable/hoe",
        _ => return None,
    };
    Some(ToolComponent {
        rules: vec![
            Rule {
                blocks: Blocks::Tag(incorrect),
                speed: None,
                correct: Some(false),
            },
            Rule {
                blocks: Blocks::Tag(mineable),
                speed: Some(speed),
                correct: Some(true),
            },
        ],
        default_speed: 1.0,
        damage_per_block: 1,
        can_destroy_in_creative: true,
    })
}
/// Max damage (durability) of a tool item (`ToolMaterial.durability`, shears 238).
pub fn durability(item: &str) -> Option<i32> {
    if item == "shears" {
        return Some(238);
    }
    let (mat, _) = item.split_once('_')?;
    MATERIALS.iter().find(|m| m.0 == mat).map(|m| m.2)
}

fn matches(r: &Rule, f: &Facts) -> bool {
    match r.blocks {
        Blocks::Tag(t) => in_tag(f, t),
        Blocks::Cobweb => f.name == "cobweb",
    }
}
/// `Item.getDestroySpeed` → `Tool.getMiningSpeed`.
pub fn item_speed(item: &str, f: &Facts) -> f32 {
    match tool(item) {
        None => 1.0,
        Some(t) => t
            .rules
            .iter()
            .find(|r| r.speed.is_some() && matches(r, f))
            .and_then(|r| r.speed)
            .unwrap_or(t.default_speed),
    }
}
/// `Player.hasCorrectToolForDrops`.
pub fn has_correct_tool(item: &str, f: &Facts) -> bool {
    !f.requires_tool
        || tool(item).is_some_and(|t| {
            t.rules
                .iter()
                .find(|r| r.correct.is_some() && matches(r, f))
                .and_then(|r| r.correct)
                .unwrap_or(false)
        })
}

/// Player-side modifiers of `Player.getDestroySpeed`.
#[derive(Clone, Copy, Default)]
pub struct Mods {
    /// Haste amplifier (`MobEffectUtil.getDigSpeedAmplification`).
    pub haste: Option<i32>,
    /// Mining fatigue amplifier.
    pub fatigue: Option<i32>,
    /// `isEyeInFluid(WATER)` without aqua affinity.
    pub eye_in_water: bool,
    /// `!onGround()`.
    pub airborne: bool,
}
/// `Player.getDestroySpeed` with default attributes (mining_efficiency 0,
/// block_break_speed 1.0, submerged_mining_speed 0.2; Attributes.java).
pub fn player_speed(item: &str, f: &Facts, m: Mods) -> f32 {
    let mut speed = item_speed(item, f);
    if speed > 1.0 {
        speed += 0.0f64 as f32;
    }
    if let Some(a) = m.haste {
        speed *= 1.0 + (a + 1) as f32 * 0.2;
    }
    if let Some(a) = m.fatigue {
        let scale = 0.3f64.powf(f64::from(a + 1)) as f32;
        speed *= scale;
    }
    speed *= 1.0f64 as f32;
    if m.eye_in_water {
        speed *= 0.2f64 as f32;
    }
    if m.airborne {
        speed /= 5.0;
    }
    speed
}
/// `BlockBehaviour.getDestroyProgress`.
pub fn progress(item: &str, f: &Facts, m: Mods) -> f32 {
    let destroy_speed = f.hardness;
    if destroy_speed == -1.0 {
        return 0.0;
    }
    let modifier = if has_correct_tool(item, f) { 30 } else { 100 };
    player_speed(item, f, m) / destroy_speed / modifier as f32
}
/// Smallest tick count k after START at which STOP is accepted:
/// `progress * (float)(k + 1) >= 0.7F`. `None` if progress is 0.
pub fn stop_ticks(p: f32) -> Option<u32> {
    if p <= 0.0 {
        return None;
    }
    let mut k = 0u32;
    while p * ((k + 1) as f32) < 0.7 {
        k += 1;
    }
    Some(k)
}
/// `(int)(progress * 10.0F)` sent by `incrementDestroyProgress` after t ticks.
pub fn stage(p: f32, ticks: u32) -> i32 {
    ((p * (ticks + 1) as f32) * 10.0) as i32
}
