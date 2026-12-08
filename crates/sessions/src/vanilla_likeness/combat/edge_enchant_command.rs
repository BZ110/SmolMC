//! `/enchant` item-tag and exclusive-set boundaries for the offensive
//! enchantments. Awaiting validation.
//!
//! VANILLA: `server/commands/EnchantCommand.java` `enchant` (61-91): level >
//!   max → `commands.enchant.failed.level`; for the single target's main
//!   hand: empty → `commands.enchant.failed.itemless`; otherwise
//!   `enchantment.canEnchant(item)` (`Enchantment.canEnchant`:
//!   `supported_items` contains the item) and
//!   `EnchantmentHelper.isEnchantmentCompatible(existing, holder)` (every
//!   existing enchantment `Enchantment.areCompatible`: not the same holder
//!   and neither lists the other in its `exclusive_set`), else
//!   `commands.enchant.failed.incompatible`; success →
//!   `ItemStack.enchant` → `ItemEnchantments.Mutable.upgrade` (ignores level
//!   0) and `commands.enchant.success.single`.
//! TAGS (`data/minecraft/tags/item/enchantable/`): sharp_weapon = swords,
//!   spears, axes; weapon = sharp_weapon + mace; melee_weapon = swords +
//!   spears; fire_aspect = melee_weapon + mace; sweeping = swords; mace;
//!   trident. `tags/enchantment/exclusive_set/damage.json`: sharpness, smite,
//!   bane_of_arthropods, impaling, density, breach.
//! EXPECT: per row the exact outcome key, and the main-hand enchantment set
//!   afterwards (unchanged on failure; level 0 succeeds without change).
//! DETECTS: missing exclusive-set checks, same-enchantment re-application
//!   allowed, wrong supported-item tags (axe with Knockback / Fire Aspect /
//!   Sweeping Edge / Looting, mace with Sharpness, trident with Sharpness),
//!   level 0 adding an enchantment.
use super::edge_enchant_support::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Component;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Out {
    Success,
    Incompatible,
    Itemless,
}
impl Out {
    fn key(self) -> &'static str {
        match self {
            Out::Success => "commands.enchant.success.single",
            Out::Incompatible => "commands.enchant.failed.incompatible",
            Out::Itemless => "commands.enchant.failed.itemless",
        }
    }
    /// Console (stock) English text from `assets/minecraft/lang/en_us.json`.
    fn console(self) -> &'static str {
        match self {
            Out::Success => "Applied enchantment",
            Out::Incompatible => "cannot support that enchantment",
            Out::Itemless => "is not holding any item",
        }
    }
}

fn held_enchantments(c: &Client) -> Vec<(i32, i32)> {
    let st = c.st();
    let mut v: Vec<(i32, i32)> = st.inventory[HOTBAR0]
        .components
        .iter()
        .filter_map(|(id, comp)| match comp {
            Component::Enchantments(e) if *id == vanilla::component_id("enchantments") => {
                Some(e.clone())
            }
            _ => None,
        })
        .flatten()
        .collect();
    v.sort();
    v
}

/// Equips `start` (None = empty hand), runs each `/enchant` step expecting
/// its outcome, then checks the final enchantment set.
pub(super) async fn enchant_case(
    b: &Backend,
    ar: &Arena,
    start: Option<Kit>,
    steps: &[(&str, i32, Out)],
    end: &[(&str, i32)],
) {
    let items: Vec<(usize, Kit)> = start.map(|k| vec![(HOTBAR0, k)]).unwrap_or_default();
    equip(b, &ar.a, ATK, &items).await;
    for &(name, level, outcome) in steps {
        let cmd = format!("enchant {ATK} minecraft:{name} {level}");
        op(b, &ar.a, &cmd, outcome.console(), outcome.key()).await;
        b.tick_bulk(1).await;
    }
    b.refresh_inventory(&ar.a).await;
    let mut want: Vec<(i32, i32)> = end
        .iter()
        .map(|&(n, l)| (ench_index(&ar.a, n), l))
        .collect();
    want.sort();
    assert_eq!(
        held_enchantments(&ar.a),
        want,
        "main-hand enchantments after {steps:?} (names {end:?}): {}",
        slot_show(&ar.a, HOTBAR0)
    );
    ar.a.assert_healthy();
}

type Row = (
    Option<Kit>,
    &'static [(&'static str, i32, Out)],
    &'static [(&'static str, i32)],
);

const ROWS: &[(&str, Row)] = &[
    (
        "smite_on_sharpness_sword",
        (
            Some(kit("diamond_sword", &[("sharpness", 5)])),
            &[("smite", 5, Out::Incompatible)],
            &[("sharpness", 5)],
        ),
    ),
    (
        "bane_on_smite_sword",
        (
            Some(kit("diamond_sword", &[("smite", 1)])),
            &[("bane_of_arthropods", 1, Out::Incompatible)],
            &[("smite", 1)],
        ),
    ),
    (
        "sharpness_again_on_sharpness_sword",
        (
            Some(kit("diamond_sword", &[("sharpness", 3)])),
            &[("sharpness", 5, Out::Incompatible)],
            &[("sharpness", 3)],
        ),
    ),
    (
        "knockback_on_sharpness_sword",
        (
            Some(kit("diamond_sword", &[("sharpness", 5)])),
            &[("knockback", 2, Out::Success)],
            &[("sharpness", 5), ("knockback", 2)],
        ),
    ),
    (
        "sharpness_on_axe",
        (
            Some(kit("diamond_axe", &[])),
            &[("sharpness", 5, Out::Success)],
            &[("sharpness", 5)],
        ),
    ),
    (
        "smite_on_axe",
        (
            Some(kit("diamond_axe", &[])),
            &[("smite", 5, Out::Success)],
            &[("smite", 5)],
        ),
    ),
    (
        "knockback_on_axe",
        (
            Some(kit("diamond_axe", &[])),
            &[("knockback", 1, Out::Incompatible)],
            &[],
        ),
    ),
    (
        "fire_aspect_on_axe",
        (
            Some(kit("diamond_axe", &[])),
            &[("fire_aspect", 1, Out::Incompatible)],
            &[],
        ),
    ),
    (
        "sweeping_edge_on_axe",
        (
            Some(kit("diamond_axe", &[])),
            &[("sweeping_edge", 1, Out::Incompatible)],
            &[],
        ),
    ),
    (
        "looting_on_axe",
        (
            Some(kit("diamond_axe", &[])),
            &[("looting", 1, Out::Incompatible)],
            &[],
        ),
    ),
    (
        "sharpness_on_mace",
        (
            Some(kit("mace", &[])),
            &[("sharpness", 1, Out::Incompatible)],
            &[],
        ),
    ),
    (
        "smite_on_mace",
        (
            Some(kit("mace", &[])),
            &[("smite", 5, Out::Success)],
            &[("smite", 5)],
        ),
    ),
    (
        "fire_aspect_on_mace",
        (
            Some(kit("mace", &[])),
            &[("fire_aspect", 2, Out::Success)],
            &[("fire_aspect", 2)],
        ),
    ),
    (
        "density_on_breach_mace",
        (
            Some(kit("mace", &[("breach", 4)])),
            &[("density", 5, Out::Incompatible)],
            &[("breach", 4)],
        ),
    ),
    (
        "smite_on_density_mace",
        (
            Some(kit("mace", &[("density", 1)])),
            &[("smite", 1, Out::Incompatible)],
            &[("density", 1)],
        ),
    ),
    (
        "sharpness_on_trident",
        (
            Some(kit("trident", &[])),
            &[("sharpness", 1, Out::Incompatible)],
            &[],
        ),
    ),
    (
        "sharpness_on_impaling_trident",
        (
            Some(kit("trident", &[("impaling", 1)])),
            &[("sharpness", 1, Out::Incompatible)],
            &[("impaling", 1)],
        ),
    ),
    (
        "sharpness_on_stick",
        (
            Some(kit("stick", &[])),
            &[("sharpness", 1, Out::Incompatible)],
            &[],
        ),
    ),
    (
        "empty_hand_is_itemless",
        (None, &[("sharpness", 1, Out::Itemless)], &[]),
    ),
    (
        "level_zero_succeeds_without_change",
        (
            Some(kit("diamond_sword", &[])),
            &[("sharpness", 0, Out::Success)],
            &[],
        ),
    ),
    (
        "full_compatible_sword",
        (
            Some(kit("diamond_sword", &[])),
            &[
                ("sharpness", 5, Out::Success),
                ("knockback", 2, Out::Success),
                ("fire_aspect", 2, Out::Success),
                ("looting", 3, Out::Success),
                ("sweeping_edge", 3, Out::Success),
                ("unbreaking", 3, Out::Success),
                ("mending", 1, Out::Success),
            ],
            &[
                ("sharpness", 5),
                ("knockback", 2),
                ("fire_aspect", 2),
                ("looting", 3),
                ("sweeping_edge", 3),
                ("unbreaking", 3),
                ("mending", 1),
            ],
        ),
    ),
];

async fn row(b: &Backend, ar: &Arena, name: &str) {
    let (_, (start, steps, end)) = ROWS
        .iter()
        .find(|r| r.0 == name)
        .unwrap_or_else(|| panic!("no row {name}"));
    enchant_case(b, ar, *start, steps, end).await;
}

macro_rules! cases {
    ($($name:ident,)*) => {$(
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let b = Backend::smolmc(Spec::survival()).await;
            let ar = arena(&b, false, false).await;
            row(&b, &ar, stringify!($name)).await;
        }
    )*};
}
cases! {
    smite_on_sharpness_sword,
    bane_on_smite_sword,
    sharpness_again_on_sharpness_sword,
    knockback_on_sharpness_sword,
    sharpness_on_axe,
    smite_on_axe,
    knockback_on_axe,
    fire_aspect_on_axe,
    sweeping_edge_on_axe,
    looting_on_axe,
    sharpness_on_mace,
    smite_on_mace,
    fire_aspect_on_mace,
    density_on_breach_mace,
    smite_on_density_mace,
    sharpness_on_trident,
    sharpness_on_impaling_trident,
    sharpness_on_stick,
    empty_hand_is_itemless,
    level_zero_succeeds_without_change,
    full_compatible_sword,
}

#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_enchant_command_matrix() {
    let b = Backend::stock("smolmc-flat").await;
    let ar = arena(&b, false, false).await;
    for (name, _) in ROWS {
        row(&b, &ar, name).await;
    }
}
