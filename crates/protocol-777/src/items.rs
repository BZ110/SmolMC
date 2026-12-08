//! Bounded default-component items with authoritative count and damage patches.
use crate::login::Encoder;
#[derive(Debug)]
pub struct ItemInfo {
    pub id: i32,
    pub name: &'static str,
    pub max_count: u8,
    pub max_damage: u16,
    pub armor_slot: u8,
    pub armor: f32,
    pub toughness: f32,
    pub resistance: f64,
    pub attack: f32,
    pub speed: f32,
    pub mine_cost: u16,
    pub attack_cost: u16,
    pub state: i32,
    pub sword: bool,
    pub pickaxe: bool,
    pub axe: bool,
    pub shovel: bool,
}
include!("item_catalog.rs");
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Item {
    id: i32,
    count: u8,
    damage: u16,
}
#[allow(non_upper_case_globals)]
impl Item {
    pub const Empty: Self = Self {
        id: 0,
        count: 0,
        damage: 0,
    };
    pub const Torch: Self = Self {
        id: 395,
        count: 1,
        damage: 0,
    };
    pub const Chest: Self = Self {
        id: 404,
        count: 1,
        damage: 0,
    };
    pub const OakDoor: Self = Self {
        id: 889,
        count: 1,
        damage: 0,
    };
    pub const CoalBlock: Self = Self {
        id: 112,
        count: 1,
        damage: 0,
    };
    pub const IronBlock: Self = Self {
        id: 119,
        count: 1,
        damage: 0,
    };
    pub const CopperBlock: Self = Self {
        id: 120,
        count: 1,
        damage: 0,
    };
    pub const GoldBlock: Self = Self {
        id: 128,
        count: 1,
        damage: 0,
    };
    pub const DiamondBlock: Self = Self {
        id: 129,
        count: 1,
        damage: 0,
    };
    pub const WoodenSword: Self = Self {
        id: 1025,
        count: 1,
        damage: 0,
    };
    pub const WoodenShovel: Self = Self {
        id: 1026,
        count: 1,
        damage: 0,
    };
    pub const WoodenPickaxe: Self = Self {
        id: 1027,
        count: 1,
        damage: 0,
    };
    pub const WoodenAxe: Self = Self {
        id: 1028,
        count: 1,
        damage: 0,
    };
    pub const StoneSword: Self = Self {
        id: 1035,
        count: 1,
        damage: 0,
    };
    pub const StoneShovel: Self = Self {
        id: 1036,
        count: 1,
        damage: 0,
    };
    pub const StonePickaxe: Self = Self {
        id: 1037,
        count: 1,
        damage: 0,
    };
    pub const StoneAxe: Self = Self {
        id: 1038,
        count: 1,
        damage: 0,
    };
    pub const IronSword: Self = Self {
        id: 1045,
        count: 1,
        damage: 0,
    };
    pub const IronShovel: Self = Self {
        id: 1046,
        count: 1,
        damage: 0,
    };
    pub const IronPickaxe: Self = Self {
        id: 1047,
        count: 1,
        damage: 0,
    };
    pub const IronAxe: Self = Self {
        id: 1048,
        count: 1,
        damage: 0,
    };
    pub const DiamondSword: Self = Self {
        id: 1050,
        count: 1,
        damage: 0,
    };
    pub const DiamondShovel: Self = Self {
        id: 1051,
        count: 1,
        damage: 0,
    };
    pub const DiamondPickaxe: Self = Self {
        id: 1052,
        count: 1,
        damage: 0,
    };
    pub const DiamondAxe: Self = Self {
        id: 1053,
        count: 1,
        damage: 0,
    };
    pub const IronHelmet: Self = Self {
        id: 1080,
        count: 1,
        damage: 0,
    };
    pub const IronChestplate: Self = Self {
        id: 1081,
        count: 1,
        damage: 0,
    };
    pub const IronLeggings: Self = Self {
        id: 1082,
        count: 1,
        damage: 0,
    };
    pub const IronBoots: Self = Self {
        id: 1083,
        count: 1,
        damage: 0,
    };
    pub const DiamondHelmet: Self = Self {
        id: 1084,
        count: 1,
        damage: 0,
    };
    pub const DiamondChestplate: Self = Self {
        id: 1085,
        count: 1,
        damage: 0,
    };
    pub const DiamondLeggings: Self = Self {
        id: 1086,
        count: 1,
        damage: 0,
    };
    pub const DiamondBoots: Self = Self {
        id: 1087,
        count: 1,
        damage: 0,
    };
    pub const Furnace: Self = Self {
        id: 407,
        count: 1,
        damage: 0,
    };
    pub const Gravel: Self = Self {
        id: 92,
        count: 1,
        damage: 0,
    };
    pub const Glass: Self = Self {
        id: 231,
        count: 1,
        damage: 0,
    };
    pub const OakSlab: Self = Self {
        id: 341,
        count: 1,
        damage: 0,
    };
    pub const StoneSlab: Self = Self {
        id: 355,
        count: 1,
        damage: 0,
    };
    pub const CobblestoneSlab: Self = Self {
        id: 360,
        count: 1,
        damage: 0,
    };
    pub const Ladder: Self = Self {
        id: 408,
        count: 1,
        damage: 0,
    };
    pub const CobblestoneStairs: Self = Self {
        id: 409,
        count: 1,
        damage: 0,
    };
    pub const OakFence: Self = Self {
        id: 417,
        count: 1,
        damage: 0,
    };
    pub const OakStairs: Self = Self {
        id: 515,
        count: 1,
        damage: 0,
    };
    pub const Tnt: Self = Self {
        id: 853,
        count: 1,
        damage: 0,
    };
    pub const OakTrapdoor: Self = Self {
        id: 911,
        count: 1,
        damage: 0,
    };
    pub const OakFenceGate: Self = Self {
        id: 932,
        count: 1,
        damage: 0,
    };
    pub const FlintAndSteel: Self = Self {
        id: 1005,
        count: 1,
        damage: 0,
    };
    pub const Apple: Self = Self {
        id: 1007,
        count: 1,
        damage: 0,
    };
    pub const Bow: Self = Self {
        id: 1008,
        count: 1,
        damage: 0,
    };
    pub const Arrow: Self = Self {
        id: 1009,
        count: 1,
        damage: 0,
    };
    pub const StringItem: Self = Self {
        id: 1062,
        count: 1,
        damage: 0,
    };
    pub const Feather: Self = Self {
        id: 1063,
        count: 1,
        damage: 0,
    };
    pub const Gunpowder: Self = Self {
        id: 1064,
        count: 1,
        damage: 0,
    };
    pub const Wheat: Self = Self {
        id: 1066,
        count: 1,
        damage: 0,
    };
    pub const Bread: Self = Self {
        id: 1067,
        count: 1,
        damage: 0,
    };
    pub const Flint: Self = Self {
        id: 1096,
        count: 1,
        damage: 0,
    };
    pub const GoldenApple: Self = Self {
        id: 1100,
        count: 1,
        damage: 0,
    };
    pub const WhiteBed: Self = Self {
        id: 1219,
        count: 1,
        damage: 0,
    };
    pub const Beef: Self = Self {
        id: 1260,
        count: 1,
        damage: 0,
    };
    pub const CookedBeef: Self = Self {
        id: 1261,
        count: 1,
        damage: 0,
    };
    pub const Potato: Self = Self {
        id: 1379,
        count: 1,
        damage: 0,
    };
    pub const Bucket: Self = Self {
        id: 1128,
        count: 1,
        damage: 0,
    };
    pub const WaterBucket: Self = Self {
        id: 1129,
        count: 1,
        damage: 0,
    };
    pub const LavaBucket: Self = Self {
        id: 1130,
        count: 1,
        damage: 0,
    };
    pub const Snowball: Self = Self {
        id: 1132,
        count: 1,
        damage: 0,
    };
    pub const MilkBucket: Self = Self {
        id: 1134,
        count: 1,
        damage: 0,
    };
    pub const Shears: Self = Self {
        id: 1255,
        count: 1,
        damage: 0,
    };
    pub const Leather: Self = Self {
        id: 1133,
        count: 1,
        damage: 0,
    };
    pub const Egg: Self = Self {
        id: 1148,
        count: 1,
        damage: 0,
    };
    pub const FishingRod: Self = Self {
        id: 1186,
        count: 1,
        damage: 0,
    };
    pub const BoneMeal: Self = Self {
        id: 1215,
        count: 1,
        damage: 0,
    };
    pub const Bone: Self = Self {
        id: 1216,
        count: 1,
        damage: 0,
    };
    pub const RottenFlesh: Self = Self {
        id: 1264,
        count: 1,
        damage: 0,
    };
    pub const EnderPearl: Self = Self {
        id: 1265,
        count: 1,
        damage: 0,
    };
    pub const Potion: Self = Self {
        id: 1271,
        count: 1,
        damage: 0,
    };
    pub const SplashPotion: Self = Self {
        id: 1442,
        count: 1,
        damage: 0,
    };
    pub const FireCharge: Self = Self {
        id: 1369,
        count: 1,
        damage: 0,
    };
    pub const EnchantedGoldenApple: Self = Self {
        id: 1101,
        count: 1,
        damage: 0,
    };
    pub const WheatSeeds: Self = Self {
        id: 1065,
        count: 1,
        damage: 0,
    };
    pub const OakSapling: Self = Self {
        id: 77,
        count: 1,
        damage: 0,
    };
    pub const Porkchop: Self = Self {
        id: 1097,
        count: 1,
        damage: 0,
    };
    pub const CookedPorkchop: Self = Self {
        id: 1098,
        count: 1,
        damage: 0,
    };
    pub const Mutton: Self = Self {
        id: 1415,
        count: 1,
        damage: 0,
    };
    pub const CookedMutton: Self = Self {
        id: 1416,
        count: 1,
        damage: 0,
    };
    pub const WhiteWool: Self = Self {
        id: 250,
        count: 1,
        damage: 0,
    };
    pub const WoodenHoe: Self = Self {
        id: 1029,
        count: 1,
        damage: 0,
    };
    pub const StoneHoe: Self = Self {
        id: 1039,
        count: 1,
        damage: 0,
    };
    pub const IronHoe: Self = Self {
        id: 1049,
        count: 1,
        damage: 0,
    };
    pub const DiamondHoe: Self = Self {
        id: 1054,
        count: 1,
        damage: 0,
    };
    pub const CowSpawnEgg: Self = Self {
        id: 1281,
        count: 1,
        damage: 0,
    };
    pub const PigSpawnEgg: Self = Self {
        id: 1282,
        count: 1,
        damage: 0,
    };
    pub const SheepSpawnEgg: Self = Self {
        id: 1283,
        count: 1,
        damage: 0,
    };
    pub const ZombieSpawnEgg: Self = Self {
        id: 1333,
        count: 1,
        damage: 0,
    };
    pub const SkeletonSpawnEgg: Self = Self {
        id: 1328,
        count: 1,
        damage: 0,
    };
    pub const CreeperSpawnEgg: Self = Self {
        id: 1341,
        count: 1,
        damage: 0,
    };
    pub const BakedPotato: Self = Self {
        id: 1380,
        count: 1,
        damage: 0,
    };
    pub const Shield: Self = Self {
        id: 1446,
        count: 1,
        damage: 0,
    };
    pub const IronNugget: Self = Self {
        id: 1456,
        count: 1,
        damage: 0,
    };
    pub const Lantern: Self = Self {
        id: 1515,
        count: 1,
        damage: 0,
    };
    pub fn new(id: i32, count: u8, damage: u16) -> Option<Self> {
        if count == 0 {
            return (id == 0 && damage == 0).then_some(Self::Empty);
        }
        let info = Self::info_id(id)?;
        (count <= info.max_count && (damage == 0 || damage < info.max_damage)).then_some(Self {
            id,
            count,
            damage,
        })
    }
    pub fn info_id(id: i32) -> Option<&'static ItemInfo> {
        ITEMS
            .binary_search_by_key(&id, |i| i.id)
            .ok()
            .map(|i| &ITEMS[i])
    }
    pub fn named(name: &str, count: u8) -> Option<Self> {
        let info = ITEMS.iter().find(|i| i.name == name)?;
        Self::new(info.id, count, 0)
    }
    pub fn info(self) -> Option<&'static ItemInfo> {
        Self::info_id(self.id)
    }
    pub fn id(self) -> i32 {
        self.id
    }
    pub fn count(self) -> u8 {
        self.count
    }
    pub fn damage(self) -> u16 {
        self.damage
    }
    pub fn max_count(self) -> u8 {
        self.info().map_or(0, |i| i.max_count)
    }
    pub fn compatible(self, other: Self) -> bool {
        self.id != 0 && self.id == other.id && self.damage == other.damage
    }
    pub fn with_count(self, count: u8) -> Self {
        if count == 0 {
            Self::Empty
        } else {
            Self::new(self.id, count, self.damage).expect("bounded server count")
        }
    }
    pub fn take(&mut self, count: u8) -> Self {
        let n = count.min(self.count);
        let out = self.with_count(n);
        *self = self.with_count(self.count - n);
        out
    }
    pub fn wear(&mut self, amount: u16) -> bool {
        let max = self.info().map_or(0, |i| i.max_damage);
        if max == 0 || amount == 0 {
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
        matches!(self.id, 1029 | 1039 | 1049 | 1054)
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
    pub fn food_stats(self) -> Option<(i32, f32, bool)> {
        match self.id {
            1007 => Some((4, 2.4, false)),  // apple
            1067 => Some((5, 6.0, false)),  // bread
            1097 => Some((3, 1.8, false)),  // porkchop
            1098 => Some((8, 12.8, false)), // cooked_porkchop
            1100 => Some((4, 9.6, true)),   // golden_apple
            1101 => Some((4, 9.6, true)),   // enchanted_golden_apple
            1260 => Some((3, 1.8, false)),  // raw beef
            1261 => Some((8, 12.8, false)), // steak
            1264 => Some((4, 0.8, false)),  // rotten_flesh
            1379 => Some((1, 0.6, false)),  // potato
            1380 => Some((5, 6.0, false)),  // baked_potato
            1415 => Some((2, 1.2, false)),  // mutton
            1416 => Some((6, 9.6, false)),  // cooked_mutton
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
}
pub fn stack(out: &mut Encoder, item: Item) {
    out.varint(item.count as i32);
    if item.count == 0 {
        return;
    }
    out.varint(item.id);
    out.varint(i32::from(item.damage != 0));
    out.varint(0);
    if item.damage != 0 {
        out.varint(DAMAGE_COMPONENT);
        out.varint(item.damage as i32);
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
    out.varint(4);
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
    let mut out = Encoder::new(0x65);
    out.varint(id);
    out.byte(8);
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
