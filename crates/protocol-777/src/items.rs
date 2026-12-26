//! Bounded default-component items with authoritative count and damage patches.
use crate::login::Encoder;
/// One item's static facts, assembled by value from the compact generated tables.
#[derive(Clone, Copy, Debug)]
pub struct ItemInfo {
    pub id: i32,
    pub name: &'static str,
    pub max_count: u8,
    pub max_damage: u16,
    /// Inventory-menu armor slot (5 head .. 8 feet) of the `equippable` component, or 0.
    pub armor_slot: u8,
    pub armor: f32,
    pub toughness: f32,
    pub resistance: f64,
    /// `1 + attack_damage` main-hand modifier.
    pub attack: f32,
    /// `attack_speed` main-hand modifier.
    pub speed: f32,
    /// `Tool.damagePerBlock`.
    pub mine_cost: u16,
    /// `Weapon.itemDamagePerAttack`.
    pub attack_cost: u16,
    /// Default state of the `BlockItem`'s block, or -1.
    pub state: i32,
    pub sword: bool,
    pub pickaxe: bool,
    pub axe: bool,
    pub shovel: bool,
    pub hoe: bool,
    /// `equippable.swappable`: use-item equips it.
    pub swappable: bool,
    /// `equippable.damage_on_hurt`.
    pub damage_on_hurt: bool,
    /// Index into the `Tool` component table (0 = no `tool` component).
    pub tool: u8,
}
/// Interned numeric facts shared by many items.
pub(crate) struct Profile {
    max_count: u8,
    max_damage: u16,
    armor_slot: u8,
    armor: f32,
    toughness: f32,
    resistance: f64,
    attack: f32,
    speed: f32,
    mine_cost: u16,
    attack_cost: u16,
    flags: u8,
    tool: u8,
}
const SWORD: u8 = 1;
const PICKAXE: u8 = 2;
const AXE: u8 = 4;
const SHOVEL: u8 = 8;
const HOE: u8 = 16;
const SWAPPABLE: u8 = 32;
const DAMAGE_ON_HURT: u8 = 64;
/// One `Tool` component rule over a block set (a bit of the world crate's `TOOL_SETS`).
#[derive(Debug)]
pub struct ToolRule {
    pub set: u8,
    /// Mining speed, or 0 when the rule does not set one (vanilla speeds are positive).
    pub speed: f32,
    /// `correct_for_drops`: -1 unset, 0 false, 1 true.
    pub correct: i8,
}
/// A `Tool` data component: first matching rule wins, as in vanilla.
#[derive(Debug)]
pub struct ToolInfo {
    pub default_speed: f32,
    pub rules: &'static [ToolRule],
}
impl ToolInfo {
    /// Mining speed against a block whose tool-set membership bits are `sets`.
    pub fn speed(&self, sets: u32) -> f32 {
        self.rules
            .iter()
            .find(|r| r.speed > 0. && sets & (1 << r.set) != 0)
            .map_or(self.default_speed, |r| r.speed)
    }
    /// Whether the tool is correct for drops of a block whose membership bits are `sets`.
    pub fn correct_for_drops(&self, sets: u32) -> bool {
        self.rules
            .iter()
            .find(|r| r.correct >= 0 && sets & (1 << r.set) != 0)
            .is_some_and(|r| r.correct == 1)
    }
}
include!("item_catalog.rs");
const ITEM_NAME_MASK: usize = ITEM_NAME_TABLE.len() - 1;
fn fnv1a(s: &str) -> u32 {
    s.bytes().fold(0x811C_9DC5, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}
/// Registry id of a namespaced item name (including `minecraft:air` = 0).
pub fn item_id(name: &str) -> Option<i32> {
    let mut slot = fnv1a(name) as usize & ITEM_NAME_MASK;
    // The table is at most half full, so an empty slot always ends the probe.
    loop {
        let entry = ITEM_NAME_TABLE[slot];
        if entry == 0 {
            return None;
        }
        let id = usize::from(entry - 1);
        if item_name(id) == name {
            return Some(id as i32);
        }
        slot = (slot + 1) & ITEM_NAME_MASK;
    }
}
/// The registry name of an item id (`Item.builtInRegistryHolder` name);
/// `""` for unknown ids.
pub fn item_name(id: usize) -> &'static str {
    match (ITEM_NAME_END.get(id), ITEM_NAME_END.get(id + 1)) {
        (Some(&a), Some(&b)) => ITEM_NAME_POOL.get(a as usize..b as usize).unwrap_or(""),
        _ => "",
    }
}
/// An item stack: registry id, count, the `damage` component inline and a
/// handle to its other data components ([`crate::components`]); 8 bytes,
/// `Copy`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Item {
    id: u16,
    damage: u16,
    patch: u16,
    count: u8,
}
const _: () = assert!(std::mem::size_of::<Item>() == 8);
#[allow(non_upper_case_globals)]
impl Item {
    pub const Empty: Self = Self {
        id: 0,
        count: 0,
        damage: 0,
        patch: 0,
    };
    pub const Torch: Self = Self {
        id: 395,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Chest: Self = Self {
        id: 404,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const OakDoor: Self = Self {
        id: 889,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const CoalBlock: Self = Self {
        id: 112,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const IronBlock: Self = Self {
        id: 119,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const CopperBlock: Self = Self {
        id: 120,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const GoldBlock: Self = Self {
        id: 128,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const DiamondBlock: Self = Self {
        id: 129,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const WoodenSword: Self = Self {
        id: 1025,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const WoodenShovel: Self = Self {
        id: 1026,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const WoodenPickaxe: Self = Self {
        id: 1027,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const WoodenAxe: Self = Self {
        id: 1028,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const StoneSword: Self = Self {
        id: 1035,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const StoneShovel: Self = Self {
        id: 1036,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const StonePickaxe: Self = Self {
        id: 1037,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const StoneAxe: Self = Self {
        id: 1038,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const IronSword: Self = Self {
        id: 1045,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const IronShovel: Self = Self {
        id: 1046,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const IronPickaxe: Self = Self {
        id: 1047,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const IronAxe: Self = Self {
        id: 1048,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const DiamondSword: Self = Self {
        id: 1050,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const DiamondShovel: Self = Self {
        id: 1051,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const DiamondPickaxe: Self = Self {
        id: 1052,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const DiamondAxe: Self = Self {
        id: 1053,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const IronHelmet: Self = Self {
        id: 1080,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const IronChestplate: Self = Self {
        id: 1081,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const IronLeggings: Self = Self {
        id: 1082,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const IronBoots: Self = Self {
        id: 1083,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const DiamondHelmet: Self = Self {
        id: 1084,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const DiamondChestplate: Self = Self {
        id: 1085,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const DiamondLeggings: Self = Self {
        id: 1086,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const DiamondBoots: Self = Self {
        id: 1087,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Furnace: Self = Self {
        id: 407,
        count: 1,
        damage: 0,
        patch: 0,
    };
    /// `minecraft:campfire` (registry index 1527).
    pub const Campfire: Self = Self {
        id: 1527,
        count: 1,
        damage: 0,
        patch: 0,
    };
    /// `minecraft:soul_campfire` (registry index 1528).
    pub const SoulCampfire: Self = Self {
        id: 1528,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Gravel: Self = Self {
        id: 92,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Glass: Self = Self {
        id: 231,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const OakSlab: Self = Self {
        id: 341,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const StoneSlab: Self = Self {
        id: 355,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const CobblestoneSlab: Self = Self {
        id: 360,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Ladder: Self = Self {
        id: 408,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const CobblestoneStairs: Self = Self {
        id: 409,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const OakFence: Self = Self {
        id: 417,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const OakStairs: Self = Self {
        id: 515,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Tnt: Self = Self {
        id: 853,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const OakTrapdoor: Self = Self {
        id: 911,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const OakFenceGate: Self = Self {
        id: 932,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const FlintAndSteel: Self = Self {
        id: 1005,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Apple: Self = Self {
        id: 1007,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Bow: Self = Self {
        id: 1008,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Arrow: Self = Self {
        id: 1009,
        count: 1,
        damage: 0,
        patch: 0,
    };
    /// `Items.SPECTRAL_ARROW` (`SpectralArrowItem`).
    pub const SpectralArrow: Self = Self {
        id: 1443,
        count: 1,
        damage: 0,
        patch: 0,
    };
    /// `Items.TIPPED_ARROW` (`TippedArrowItem`).
    pub const TippedArrow: Self = Self {
        id: 1444,
        count: 1,
        damage: 0,
        patch: 0,
    };
    /// `Items.FIREWORK_ROCKET` (`FireworkRocketItem`).
    pub const FireworkRocket: Self = Self {
        id: 1393,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const StringItem: Self = Self {
        id: 1062,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Feather: Self = Self {
        id: 1063,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Gunpowder: Self = Self {
        id: 1064,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Wheat: Self = Self {
        id: 1066,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Bread: Self = Self {
        id: 1067,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Flint: Self = Self {
        id: 1096,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const GoldenApple: Self = Self {
        id: 1100,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const WhiteBed: Self = Self {
        id: 1219,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Beef: Self = Self {
        id: 1260,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const CookedBeef: Self = Self {
        id: 1261,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Potato: Self = Self {
        id: 1379,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Bucket: Self = Self {
        id: 1128,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const WaterBucket: Self = Self {
        id: 1129,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const LavaBucket: Self = Self {
        id: 1130,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Snowball: Self = Self {
        id: 1132,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const MilkBucket: Self = Self {
        id: 1134,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Shears: Self = Self {
        id: 1255,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Leather: Self = Self {
        id: 1133,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Egg: Self = Self {
        id: 1148,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const FishingRod: Self = Self {
        id: 1186,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const BoneMeal: Self = Self {
        id: 1215,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Bone: Self = Self {
        id: 1216,
        count: 1,
        damage: 0,
        patch: 0,
    };
    /// `Items.ARMOR_STAND` (`ArmorStand.brokenByPlayer` drops it).
    pub const ArmorStand: Self = Self {
        id: 1405,
        count: 1,
        damage: 0,
        patch: 0,
    };
    /// `Items.ITEM_FRAME`.
    pub const ItemFrame: Self = Self {
        id: 1375,
        count: 1,
        damage: 0,
        patch: 0,
    };
    /// `Items.GLOW_ITEM_FRAME`.
    pub const GlowItemFrame: Self = Self {
        id: 1376,
        count: 1,
        damage: 0,
        patch: 0,
    };
    /// `Items.PAINTING`.
    pub const Painting: Self = Self {
        id: 1099,
        count: 1,
        damage: 0,
        patch: 0,
    };
    /// `Items.LEAD` (a leash knot itself holds none; the untie sound plays).
    pub const Lead: Self = Self {
        id: 1412,
        count: 1,
        damage: 0,
        patch: 0,
    };
    /// `Items.OAK_BOAT` (`VehicleEntity.getDropItem`).
    pub const OakBoat: Self = Self {
        id: 975,
        count: 1,
        damage: 0,
        patch: 0,
    };
    /// `Items.MINECART` (`VehicleEntity.getDropItem`).
    pub const Minecart: Self = Self {
        id: 966,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const RottenFlesh: Self = Self {
        id: 1264,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const EnderPearl: Self = Self {
        id: 1265,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Potion: Self = Self {
        id: 1271,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const SplashPotion: Self = Self {
        id: 1442,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const FireCharge: Self = Self {
        id: 1369,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const EnchantedGoldenApple: Self = Self {
        id: 1101,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const WheatSeeds: Self = Self {
        id: 1065,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const OakSapling: Self = Self {
        id: 77,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Porkchop: Self = Self {
        id: 1097,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const CookedPorkchop: Self = Self {
        id: 1098,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Mutton: Self = Self {
        id: 1415,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const CookedMutton: Self = Self {
        id: 1416,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const WhiteWool: Self = Self {
        id: 250,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const WoodenHoe: Self = Self {
        id: 1029,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const StoneHoe: Self = Self {
        id: 1039,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const IronHoe: Self = Self {
        id: 1049,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const DiamondHoe: Self = Self {
        id: 1054,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const CowSpawnEgg: Self = Self {
        id: 1281,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const PigSpawnEgg: Self = Self {
        id: 1282,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const SheepSpawnEgg: Self = Self {
        id: 1283,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const ZombieSpawnEgg: Self = Self {
        id: 1333,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const SkeletonSpawnEgg: Self = Self {
        id: 1328,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const CreeperSpawnEgg: Self = Self {
        id: 1341,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const BakedPotato: Self = Self {
        id: 1380,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Shield: Self = Self {
        id: 1446,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const IronNugget: Self = Self {
        id: 1456,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub const Lantern: Self = Self {
        id: 1515,
        count: 1,
        damage: 0,
        patch: 0,
    };
    pub fn new(id: i32, count: u8, damage: u16) -> Option<Self> {
        if count == 0 {
            return (id == 0 && damage == 0).then_some(Self::Empty);
        }
        let info = Self::info_id(id)?;
        (count <= info.max_count && (damage == 0 || damage < info.max_damage)).then_some(Self {
            id: id as u16,
            count,
            damage,
            patch: 0,
        })
    }
    /// A stack with a component patch (`components::intern` handle). The
    /// patch's `max_stack_size` and `max_damage` bound count and damage.
    pub fn with_components(id: i32, count: u8, damage: u16, patch: u16) -> Option<Self> {
        if count == 0 {
            return (id == 0 && damage == 0 && patch == 0).then_some(Self::Empty);
        }
        let info = Self::info_id(id)?;
        let p = crate::components::get(patch);
        if patch != 0 && p.is_none() {
            return None;
        }
        let max_count = p.and_then(|p| p.max_stack_size()).unwrap_or(info.max_count);
        let max_damage = p.and_then(|p| p.max_damage()).unwrap_or(info.max_damage);
        (count <= max_count && (damage == 0 || damage < max_damage)).then_some(Self {
            id: id as u16,
            count,
            damage,
            patch,
        })
    }
    /// The component patch handle (0: default components only).
    pub fn patch_handle(self) -> u16 {
        self.patch
    }
    /// The component patch, if any.
    #[inline]
    pub fn patch(self) -> Option<&'static crate::components::Patch> {
        crate::components::get(self.patch)
    }
    /// `minecraft:enchantments` (registry id, level); empty without one.
    pub fn enchantments(self) -> &'static [(u8, u8)] {
        self.patch().map_or(&[], |p| p.enchantments())
    }
    /// Level of enchantment `id` on this stack (0 when absent).
    pub fn enchantment_level(self, id: u8) -> u8 {
        self.enchantments()
            .iter()
            .find(|(e, _)| *e == id)
            .map_or(0, |(_, l)| *l)
    }
    /// `minecraft:custom_name` as network NBT.
    pub fn custom_name(self) -> Option<&'static [u8]> {
        self.patch().and_then(|p| p.custom_name())
    }
    /// `DataComponents.UNBREAKABLE`.
    pub fn unbreakable(self) -> bool {
        self.patch().is_some_and(|p| p.unbreakable())
    }
    /// `DataComponents.DAMAGE_RESISTANT`: the decoded holder set
    /// (`DamageResistant.STREAM_CODEC`); membership is resolved by the
    /// sessions crate's damage catalog (tag tables live there).
    pub fn damage_resistant(self) -> Option<&'static crate::components::HolderSetIds> {
        self.patch().and_then(|p| p.damage_resistant())
    }
    /// `max_damage`, with the patch's override.
    pub fn max_damage(self) -> u16 {
        self.patch()
            .and_then(|p| p.max_damage())
            .or_else(|| self.info().map(|i| i.max_damage))
            .unwrap_or(0)
    }
    /// O(1): every registry id except air (0) has facts.
    #[inline]
    pub fn info_id(id: i32) -> Option<ItemInfo> {
        let i = usize::try_from(id)
            .ok()
            .filter(|&i| i != 0 && i < ITEM_COUNT)?;
        let p = ITEM_PROFILES.get(usize::from(*ITEM_PROFILE.get(i)?))?;
        let state = ITEM_STATE.get(i).copied().unwrap_or(u16::MAX);
        Some(ItemInfo {
            id,
            name: item_name(i),
            max_count: p.max_count,
            max_damage: p.max_damage,
            armor_slot: p.armor_slot,
            armor: p.armor,
            toughness: p.toughness,
            resistance: p.resistance,
            attack: p.attack,
            speed: p.speed,
            mine_cost: p.mine_cost,
            attack_cost: p.attack_cost,
            state: if state == u16::MAX {
                -1
            } else {
                i32::from(state)
            },
            sword: p.flags & SWORD != 0,
            pickaxe: p.flags & PICKAXE != 0,
            axe: p.flags & AXE != 0,
            shovel: p.flags & SHOVEL != 0,
            hoe: p.flags & HOE != 0,
            swappable: p.flags & SWAPPABLE != 0,
            damage_on_hurt: p.flags & DAMAGE_ON_HURT != 0,
            tool: p.tool,
        })
    }
    /// Facts for every item except air, in id order.
    pub fn all_infos() -> impl Iterator<Item = ItemInfo> {
        (1..ITEM_COUNT as i32).filter_map(Self::info_id)
    }
    pub fn named(name: &str, count: u8) -> Option<Self> {
        Self::new(item_id(name)?, count, 0)
    }
    #[inline]
    pub fn info(self) -> Option<ItemInfo> {
        Self::info_id(self.id())
    }
    /// The item's `Tool` component, if any.
    pub fn tool(self) -> Option<&'static ToolInfo> {
        let tool = self.info()?.tool;
        (tool != 0).then(|| &TOOLS[usize::from(tool)])
    }
    pub fn id(self) -> i32 {
        i32::from(self.id)
    }
    pub fn count(self) -> u8 {
        self.count
    }
    pub fn damage(self) -> u16 {
        self.damage
    }
    pub fn max_count(self) -> u8 {
        self.patch()
            .and_then(|p| p.max_stack_size())
            .or_else(|| self.info().map(|i| i.max_count))
            .unwrap_or(0)
    }
    /// `ItemStack.isSameItemSameComponents`.
    pub fn compatible(self, other: Self) -> bool {
        self.id != 0
            && self.id == other.id
            && self.damage == other.damage
            && self.patch == other.patch
    }
    pub fn with_count(self, count: u8) -> Self {
        if count == 0 {
            Self::Empty
        } else {
            Self::with_components(self.id(), count, self.damage, self.patch)
                .expect("bounded server count")
        }
    }
    pub fn take(&mut self, count: u8) -> Self {
        let n = count.min(self.count);
        let out = self.with_count(n);
        *self = self.with_count(self.count - n);
        out
    }
    pub fn wear(&mut self, amount: u16) -> bool {
        let max = self.max_damage();
        // `ItemStack.isDamageableItem`: `unbreakable` stops wear.
        if max == 0 || amount == 0 || self.unbreakable() {
            return false;
        }
        if self.damage.saturating_add(amount) >= max {
            *self = Self::Empty;
            true
        } else {
            self.damage += amount;
            false
        }
    }
    pub fn sword(self) -> bool {
        self.info().is_some_and(|i| i.sword)
    }
    pub fn is_axe(self) -> bool {
        self.info().is_some_and(|i| i.axe)
    }
    pub fn is_hoe(self) -> bool {
        self.info().is_some_and(|i| i.hoe)
    }
    pub fn spawn_egg_entity(self) -> Option<i32> {
        match self.id {
            1281 => Some(crate::pvp::ENTITY_COW),
            1282 => Some(crate::pvp::ENTITY_PIG),
            1283 => Some(crate::pvp::ENTITY_SHEEP),
            1333 => Some(crate::pvp::ENTITY_ZOMBIE),
            1328 => Some(crate::pvp::ENTITY_SKELETON),
            1341 => Some(crate::pvp::ENTITY_CREEPER),
            _ => None,
        }
    }
    /// `FoodConstants.saturationByModifier`: `(float) nutrition * modifier * 2.0F`
    /// — left-to-right f32 multiplication exactly as the decompiled builder
    /// evaluates it. Saturation must be computed this way, never stored as a
    /// decimal literal: e.g. beef computes 1.8000000715255737 while the
    /// literal `1.8f32` is 1.7999999523162842, and the catalog tests compare
    /// against `model::saturation` within 1e-3.
    fn food_saturation(nutrition: i32, modifier: f32) -> f32 {
        (nutrition as f32 * modifier) * 2.0
    }
    /// Vanilla FOOD-component table: `(nutrition, saturation, canAlwaysEat)`
    /// for every item whose registration carries `.food(Foods.X)` (Items.java),
    /// which also adds `Consumables.DEFAULT_FOOD` (`Item.Properties.food`,
    /// Item.java:428-434). Saturation via `food_saturation` =
    /// `FoodConstants.saturationByModifier`. `canAlwaysEat` = the Foods.java
    /// `.alwaysEdible()` set (lines 13, 24, 25, 27, 41): chorus fruit, golden
    /// apple, enchanted golden apple, honey bottle, suspicious stew.
    /// Fish buckets are deliberately ABSENT: they are `MobBucketItem`s
    /// carrying `DataComponents.FOOD` only (Items.java:1469-1480, no
    /// CONSUMABLE); the `BucketItem.use` override (BucketItem.java:48-111)
    /// ignores FOOD/CONSUMABLE and PASSes on MISS/non-BLOCK hits, and
    /// `getUseDuration` is 0 (Item.java:346-350) — not edible in vanilla.
    pub fn food_stats(self) -> Option<(i32, f32, bool)> {
        match self.id {
            1007 => Some((4, Self::food_saturation(4, 0.3), false)), // apple
            1061 => Some((6, Self::food_saturation(6, 0.6), false)), // mushroom_stew (stew(6))
            1067 => Some((5, Self::food_saturation(5, 0.6), false)), // bread
            1097 => Some((3, Self::food_saturation(3, 0.3), false)), // porkchop
            1098 => Some((8, Self::food_saturation(8, 0.8), false)), // cooked_porkchop
            1100 => Some((4, Self::food_saturation(4, 1.2), true)),  // golden_apple (alwaysEdible)
            1101 => Some((4, Self::food_saturation(4, 1.2), true)), // enchanted_golden_apple (alwaysEdible)
            1190 => Some((2, Self::food_saturation(2, 0.1), false)), // cod
            1191 => Some((2, Self::food_saturation(2, 0.1), false)), // salmon
            1192 => Some((1, Self::food_saturation(1, 0.1), false)), // tropical_fish
            1193 => Some((1, Self::food_saturation(1, 0.1), false)), // pufferfish
            1194 => Some((5, Self::food_saturation(5, 0.6), false)), // cooked_cod
            1195 => Some((6, Self::food_saturation(6, 0.8), false)), // cooked_salmon
            1236 => Some((2, Self::food_saturation(2, 0.1), false)), // cookie
            1256 => Some((2, Self::food_saturation(2, 0.3), false)), // melon_slice
            1257 => Some((1, Self::food_saturation(1, 0.3), false)), // dried_kelp
            1260 => Some((3, Self::food_saturation(3, 0.3), false)), // beef
            1261 => Some((8, Self::food_saturation(8, 0.8), false)), // cooked_beef
            1262 => Some((2, Self::food_saturation(2, 0.3), false)), // chicken
            1263 => Some((6, Self::food_saturation(6, 0.6), false)), // cooked_chicken
            1264 => Some((4, Self::food_saturation(4, 0.1), false)), // rotten_flesh
            1272 => Some((2, Self::food_saturation(2, 0.8), false)), // spider_eye
            1378 => Some((3, Self::food_saturation(3, 0.6), false)), // carrot
            1379 => Some((1, Self::food_saturation(1, 0.3), false)), // potato
            1380 => Some((5, Self::food_saturation(5, 0.6), false)), // baked_potato
            1381 => Some((2, Self::food_saturation(2, 0.3), false)), // poisonous_potato
            1383 => Some((6, Self::food_saturation(6, 1.2), false)), // golden_carrot
            1392 => Some((8, Self::food_saturation(8, 0.3), false)), // pumpkin_pie
            1400 => Some((3, Self::food_saturation(3, 0.3), false)), // rabbit
            1401 => Some((5, Self::food_saturation(5, 0.6), false)), // cooked_rabbit
            1402 => Some((10, Self::food_saturation(10, 0.6), false)), // rabbit_stew (stew(10))
            1415 => Some((2, Self::food_saturation(2, 0.3), false)), // mutton
            1416 => Some((6, Self::food_saturation(6, 0.8), false)), // cooked_mutton
            1434 => Some((4, Self::food_saturation(4, 0.3), true)), // chorus_fruit (alwaysEdible)
            1438 => Some((1, Self::food_saturation(1, 0.6), false)), // beetroot
            1440 => Some((6, Self::food_saturation(6, 0.6), false)), // beetroot_soup (stew(6))
            1492 => Some((6, Self::food_saturation(6, 0.6), true)), // suspicious_stew (stew(6), alwaysEdible)
            1525 => Some((2, Self::food_saturation(2, 0.1), false)), // sweet_berries
            1526 => Some((2, Self::food_saturation(2, 0.1), false)), // glow_berries
            1533 => Some((6, Self::food_saturation(6, 0.1), true)), // honey_bottle (alwaysEdible)
            _ => None,
        }
    }
    pub fn speed_modifier(self) -> Option<f32> {
        self.info().and_then(|i| (i.speed != 0.).then_some(i.speed))
    }
    pub fn block_state(self) -> Option<i32> {
        self.info().and_then(|i| (i.state >= 0).then_some(i.state))
    }
    pub fn armor_slot(self) -> Option<usize> {
        self.info()
            .and_then(|i| (i.armor_slot != 0).then_some(i.armor_slot as usize))
    }
    /// Armor slot that using (right-clicking) the item equips into, honouring
    /// `equippable.swappable` (carved pumpkins and heads are not swapped on use).
    pub fn use_equip_slot(self) -> Option<usize> {
        self.info()
            .and_then(|i| (i.armor_slot != 0 && i.swappable).then_some(i.armor_slot as usize))
    }
}
pub fn stack(out: &mut Encoder, item: Item) {
    out.varint(item.count as i32);
    if item.count == 0 {
        return;
    }
    out.varint(item.id());
    let patch = item.patch();
    let added = i32::from(item.damage != 0) + patch.map_or(0, |p| p.added_len() as i32);
    out.varint(added);
    out.varint(patch.map_or(0, |p| p.removed().len() as i32));
    if item.damage != 0 {
        out.varint(DAMAGE_COMPONENT);
        out.varint(item.damage as i32);
    }
    if let Some(p) = patch {
        for (t, v) in p.added() {
            out.varint(i32::from(t));
            out.raw(v);
        }
        for &t in p.removed() {
            out.varint(i32::from(t));
        }
    }
}
pub fn equipment(id: i32, items: [Item; 6]) -> Vec<u8> {
    let mut out = Encoder::new(0x68);
    out.varint(id);
    for (slot, item) in items.into_iter().enumerate() {
        out.byte(slot as u8 | if slot != 5 { 128 } else { 0 });
        stack(&mut out, item);
    }
    out.finish()
}
/// Base armor and resistance attributes are authoritative.
pub fn attributes(id: i32, main: Item, armor: f32, toughness: f32, resistance: f64) -> Vec<u8> {
    let mut out = Encoder::new(0x86);
    out.varint(id);
    out.varint(5);
    // attack_damage (registry 3): base 1.0 plus the item's main-hand
    // modifier; `ItemInfo.attack` stores `1 + attack_damage`.
    out.varint(3);
    out.raw(&1f64.to_be_bytes());
    if let Some(attack) = main.info().map(|i| i.attack).filter(|a| *a != 1.0) {
        out.varint(1);
        out.string("minecraft:base_attack_damage");
        out.raw(&((attack - 1.0) as f64).to_be_bytes());
        out.varint(0);
    } else {
        out.varint(0);
    }
    out.varint(5);
    out.raw(&4f64.to_be_bytes());
    if let Some(speed) = main.speed_modifier() {
        out.varint(1);
        out.string("minecraft:base_attack_speed");
        out.raw(&(speed as f64).to_be_bytes());
        out.varint(0);
    } else {
        out.varint(0);
    }
    for (key, value) in [
        (1, armor as f64),
        (2, toughness as f64),
        (KNOCKBACK_ATTRIBUTE, resistance),
    ] {
        out.varint(key);
        out.raw(&value.to_be_bytes());
        out.varint(0);
    }
    out.finish()
}
pub fn spawn(id: i32, position: [f64; 3], velocity: [f64; 3]) -> Vec<u8> {
    let mut out = Encoder::new(1);
    out.varint(id);
    out.raw(&[0x53, 0x4d, 0x4f, 0x4c, 0x4d, 0x43, 0x40, 0, 0x80, 0, 0, 0]);
    out.raw(&id.to_be_bytes());
    out.varint(ITEM_ENTITY);
    for v in position {
        out.raw(&v.to_be_bytes());
    }
    crate::pvp::write_lp(&mut out, velocity);
    out.raw(&[0, 0, 0]);
    out.varint(0);
    out.finish()
}
pub fn metadata(id: i32, item: Item) -> Vec<u8> {
    metadata_at(id, 8, item)
}
/// Entity data at an arbitrary accessor index (frames keep their content at
/// `ItemFrame.DATA_ITEM` = 9, after `HangingEntity.DATA_DIRECTION` = 8).
pub fn metadata_at(id: i32, index: u8, item: Item) -> Vec<u8> {
    let mut out = Encoder::new(0x65);
    out.varint(id);
    out.byte(index);
    out.varint(ITEM_SERIALIZER);
    stack(&mut out, item);
    out.byte(255);
    out.finish()
}
pub fn take(id: i32, player: i32, count: u8) -> Vec<u8> {
    let mut out = Encoder::new(0x7f);
    out.varint(id);
    out.varint(player);
    out.varint(count as i32);
    out.finish()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dense_registry_names_and_tools() {
        assert_eq!(Item::all_infos().count(), ITEM_COUNT - 1);
        assert!(Item::info_id(0).is_none() && Item::info_id(-1).is_none());
        assert!(Item::info_id(ITEM_COUNT as i32).is_none());
        for (i, info) in Item::all_infos().enumerate() {
            assert_eq!(info.id, i as i32 + 1);
            assert_eq!(item_id(info.name), Some(info.id), "{}", info.name);
            assert!(info.name.starts_with("minecraft:"));
            assert!(info.max_count >= 1);
            assert!(usize::from(info.tool) < TOOLS.len());
        }
        assert_eq!(item_id("minecraft:air"), Some(0));
        assert_eq!(item_id("minecraft:not_an_item"), None);
        assert_eq!(Item::named("minecraft:stone", 64).unwrap().id(), 1);
        // Previously unrepresentable gear carries vanilla facts.
        let netherite = Item::named("minecraft:netherite_pickaxe", 1).unwrap();
        let info = netherite.info().unwrap();
        assert!(info.pickaxe && info.max_damage == 2031 && info.attack == 6.);
        let tool = netherite.tool().unwrap();
        assert_eq!(tool.rules.len(), 2);
        assert_eq!(tool.rules[1].speed, 9.);
        let golden = Item::named("minecraft:golden_hoe", 1).unwrap();
        assert!(golden.is_hoe() && golden.tool().unwrap().rules[1].speed == 12.);
        let trident = Item::named("minecraft:trident", 1).unwrap().info().unwrap();
        assert_eq!((trident.attack, trident.attack_cost), (9., 1));
        assert!((trident.speed + 2.9).abs() < 1e-6);
        let mace = Item::named("minecraft:mace", 1).unwrap();
        assert!(mace.tool().unwrap().rules.is_empty() && mace.info().unwrap().attack == 6.);
        assert!(
            Item::named("minecraft:wooden_spear", 1)
                .unwrap()
                .tool()
                .is_none()
        );
        let elytra = Item::named("minecraft:elytra", 1).unwrap();
        assert_eq!(elytra.use_equip_slot(), Some(6));
        assert!(!elytra.info().unwrap().damage_on_hurt);
        let pumpkin = Item::named("minecraft:carved_pumpkin", 1).unwrap();
        assert_eq!(pumpkin.armor_slot(), Some(5));
        assert_eq!(pumpkin.use_equip_slot(), None);
        assert!(pumpkin.block_state().is_some());
        assert_eq!(
            Item::named("minecraft:honeycomb", 64).unwrap().max_count(),
            64
        );
        assert_eq!(
            Item::named("minecraft:wheat_seeds", 1)
                .unwrap()
                .block_state(),
            Some(6867)
        );
        // Behaviour of previously supported items is unchanged.
        assert_eq!(Item::Torch.block_state(), Some(4926));
        assert_eq!(Item::IronChestplate.armor_slot(), Some(6));
        assert_eq!(Item::IronChestplate.use_equip_slot(), Some(6));
        assert!(Item::DiamondSword.sword() && Item::WoodenHoe.is_hoe());
    }
}
