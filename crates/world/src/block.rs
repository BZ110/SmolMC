//! Protocol-777 static terrain facts for every block state; no simulation implied by a state.
//!
//! All tables are generated (`scripts/generate_terrain_catalog.py`) and indexed directly
//! by state id or block index: lookups are O(1) and never allocate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Material(u16);
/// Per-block facts shared by every state of one vanilla block.
#[derive(Debug)]
pub struct BlockRow {
    pub name: &'static str,
    /// First (lowest) state id of the block's contiguous range.
    pub first: u16,
    /// Default state id.
    pub default: u16,
    pub hardness: f32,
    /// Registry id of `Block.asItem()` (0 = air).
    pub item: u16,
    pub(crate) schema: u8,
    pub(crate) flags: u8,
    /// Membership bits in [`TOOL_SETS`] (tool-rule block sets).
    pub tools: u32,
}
const REQUIRES_TOOL: u8 = 1;
const REPLACEABLE: u8 = 2;
const BLOCK_ENTITY: u8 = 4;
impl BlockRow {
    pub fn requires_tool(&self) -> bool {
        self.flags & REQUIRES_TOOL != 0
    }
    pub fn replaceable(&self) -> bool {
        self.flags & REPLACEABLE != 0
    }
    /// Vanilla attaches a block entity to (some) states of this block.
    pub fn block_entity(&self) -> bool {
        self.flags & BLOCK_ENTITY != 0
    }
    /// Property names and value order; the last property varies fastest in state ids.
    pub fn properties(&self) -> impl Iterator<Item = (&'static str, &'static [&'static str])> {
        SCHEMAS[self.schema as usize]
            .iter()
            .map(|&p| PROPERTY_DEFS[p as usize])
    }
}
/// A state's static facts, assembled from the compact tables by value.
#[derive(Clone, Copy, Debug)]
pub struct StateInfo {
    pub id: u16,
    /// Block registry index.
    pub block: u16,
    pub hardness: f32,
    pub requires_tool: bool,
    pub replaceable: bool,
    pub pickaxe: bool,
    pub axe: bool,
    pub shovel: bool,
    pub hoe: bool,
    pub iron_correct: bool,
    pub sword_speed: f32,
    /// Tool-rule block-set membership bits ([`TOOL_SETS`]).
    pub tools: u32,
    pub name: &'static str,
    /// The `key=value,...` assignment; resolved to a string only when read.
    pub properties: Properties,
    pub solid: bool,
    pub opacity: u8,
    pub emission: u8,
    pub item: i32,
    pub default: bool,
    pub block_entity: bool,
    pub boxes: &'static [[f64; 6]],
}
/// A state's interned `key=value,...` property string (sorted keys; empty when the
/// block has no properties). Dereferences to `str`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Properties(u16);
impl Properties {
    pub fn as_str(self) -> &'static str {
        let i = usize::from(self.0);
        &PROP_POOL[PROP_END[i] as usize..PROP_END[i + 1] as usize]
    }
}
impl std::ops::Deref for Properties {
    type Target = str;
    fn deref(&self) -> &'static str {
        self.as_str()
    }
}
impl std::fmt::Debug for Properties {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self.as_str(), f)
    }
}
impl std::fmt::Display for Properties {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
impl PartialEq<str> for Properties {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}
impl PartialEq<&str> for Properties {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}
include!("block_catalog.rs");
const NAME_MASK: usize = NAME_TABLE.len() - 1;
fn fnv1a(s: &str) -> u32 {
    s.bytes().fold(0x811C_9DC5, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}
/// Block registry index for a namespaced block name.
pub fn block_index(name: &str) -> Option<usize> {
    let mut slot = fnv1a(name) as usize & NAME_MASK;
    // The table is at most half full, so an empty slot always ends the probe.
    loop {
        let entry = NAME_TABLE[slot];
        if entry == 0 {
            return None;
        }
        let block = usize::from(entry - 1);
        if BLOCKS[block].name == name {
            return Some(block);
        }
        slot = (slot + 1) & NAME_MASK;
    }
}
/// Parses a `key=value[,key=value...]` assignment (any order, every property exactly once).
fn property_offset(block: &BlockRow, properties: &str) -> Option<u16> {
    let schema = SCHEMAS[block.schema as usize];
    let mut values = [u8::MAX; 8];
    if !properties.is_empty() {
        for pair in properties.split(',') {
            let (key, value) = pair.split_once('=')?;
            let slot = schema
                .iter()
                .position(|&p| PROPERTY_DEFS[p as usize].0 == key)?;
            let index = PROPERTY_DEFS[schema[slot] as usize]
                .1
                .iter()
                .position(|&v| v == value)?;
            if values[slot] != u8::MAX {
                return None;
            }
            values[slot] = index as u8;
        }
    }
    let mut offset = 0u32;
    for (slot, &p) in schema.iter().enumerate() {
        if values[slot] == u8::MAX {
            return None;
        }
        offset = offset * PROPERTY_DEFS[p as usize].1.len() as u32 + u32::from(values[slot]);
    }
    u16::try_from(offset).ok()
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlabKind {
    Oak,
    Cobblestone,
    Stone,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlabHalf {
    Bottom,
    Top,
    Double,
}

#[allow(non_upper_case_globals)]
impl Material {
    pub const Air: Self = Self(0);
    pub const Stone: Self = Self(1);
    pub const GrassBlock: Self = Self(9);
    pub const Dirt: Self = Self(10);
    pub const Cobblestone: Self = Self(14);
    pub const OakPlanks: Self = Self(15);
    pub const Sand: Self = Self(121);
    pub const RedSand: Self = Self(126);
    pub const Gravel: Self = Self(127);
    pub const Anvil: Self = Self(12962);
    pub const ChippedAnvil: Self = Self(12966);
    pub const DamagedAnvil: Self = Self(12970);
    pub const OakLog: Self = Self(140);
    pub const OakLeaves: Self = Self(294);
    pub const Glass: Self = Self(661);
    pub const Tnt: Self = Self(3834);
    pub const Torch: Self = Self(4926);
    pub const WallTorchNorth: Self = Self(4927);
    pub const WallTorchSouth: Self = Self(4928);
    pub const WallTorchWest: Self = Self(4929);
    pub const WallTorchEast: Self = Self(4930);
    pub const StorageChest: Self = Self(5544);
    pub const CraftingTable: Self = Self(6866);
    pub const Furnace: Self = Self(6884);
    pub const Fire: Self = Self(4962);
    pub const FarmlandDry: Self = Self(6875);
    pub const FarmlandWet: Self = Self(6882);
    pub const OakSapling: Self = Self(30);
    pub const HangingLantern: Self = Self(24195);
    pub const Lantern: Self = Self(24197);
    pub fn water(level: u8) -> Self {
        Self(89 + u16::from(level.min(8)))
    }
    pub fn lava(level: u8) -> Self {
        Self(105 + u16::from(level.min(8)))
    }
    pub fn wheat(age: u8) -> Self {
        Self(6867 + u16::from(age.min(7)))
    }
    pub fn is_water(self) -> bool {
        (89..=104).contains(&self.0)
    }
    pub fn is_lava(self) -> bool {
        (105..=120).contains(&self.0)
    }
    pub fn is_fluid(self) -> bool {
        self.is_water() || self.is_lava()
    }
    pub fn water_level(self) -> Option<u8> {
        self.is_water().then(|| ((self.0 - 89) as u8).min(8))
    }
    pub fn lava_level(self) -> Option<u8> {
        self.is_lava().then(|| ((self.0 - 105) as u8).min(8))
    }
    pub fn has_fluid_state(self) -> bool {
        self.is_fluid()
            || self.property("waterlogged") == Some("true")
            || matches!(
                self.info().name,
                "minecraft:bubble_column"
                    | "minecraft:kelp"
                    | "minecraft:kelp_plant"
                    | "minecraft:seagrass"
                    | "minecraft:tall_seagrass"
            )
    }
    pub fn is_fire(self) -> bool {
        self.0 == 4962
    }
    pub fn is_farmland(self) -> bool {
        matches!(self.0, 6875 | 6882)
    }
    pub fn is_wheat(self) -> bool {
        (6867..=6874).contains(&self.0)
    }
    pub fn wheat_age(self) -> Option<u8> {
        self.is_wheat().then(|| (self.0 - 6867) as u8)
    }
    pub fn is_oak_sapling(self) -> bool {
        self.0 == 30
    }
    pub fn is_fragile_for_fluid(self) -> bool {
        self.is_torch()
            || self.is_wheat()
            || self.is_oak_sapling()
            || self.is_fire()
            || matches!(
                self.info().name,
                "minecraft:short_grass"
                    | "minecraft:tall_grass"
                    | "minecraft:fern"
                    | "minecraft:dandelion"
                    | "minecraft:poppy"
                    | "minecraft:blue_orchid"
                    | "minecraft:allium"
                    | "minecraft:azure_bluet"
                    | "minecraft:red_tulip"
                    | "minecraft:orange_tulip"
                    | "minecraft:white_tulip"
                    | "minecraft:pink_tulip"
                    | "minecraft:oxeye_daisy"
                    | "minecraft:cornflower"
                    | "minecraft:lily_of_the_valley"
                    | "minecraft:wither_rose"
            )
    }
    pub fn is_chest(self) -> bool {
        (5544..=5566).contains(&self.0) && self.0.is_multiple_of(2)
    }
    pub fn chest_facing(dir: u8) -> Self {
        Self::chest_with_type(dir, 0)
    }
    /// `chest_type`: `0 = single`, `1 = left`, `2 = right`.
    pub fn chest_with_type(dir: u8, chest_type: u8) -> Self {
        let base = [5550u16, 5556, 5544, 5562][(dir & 3) as usize];
        Self(base + u16::from(chest_type.min(2)) * 2)
    }
    /// Returns `(dir, chest_type)` where `dir` is `0=S,1=W,2=N,3=E` and `chest_type` is `0=single,1=left,2=right`.
    pub fn chest_type_dir(self) -> Option<(u8, u8)> {
        let dir = match self.0 {
            5550..=5555 => 0u8,
            5556..=5561 => 1,
            5544..=5549 => 2,
            5562..=5567 => 3,
            _ => return None,
        };
        if !self.is_chest() {
            return None;
        }
        let base = [5550u16, 5556, 5544, 5562][dir as usize];
        Some((dir, ((self.0 - base) / 2) as u8))
    }
    pub fn chest_partner_offset(self) -> Option<[i32; 3]> {
        let (dir, ty) = self.chest_type_dir()?;
        if ty == 0 {
            return None;
        }
        // In vanilla ChestBlock.getConnectedDirection: LEFT connects clockwise, RIGHT counter-clockwise.
        let (cw, ccw) = match dir {
            0 => ([-1, 0, 0], [1, 0, 0]), // south: cw=west, ccw=east
            1 => ([0, 0, -1], [0, 0, 1]), // west: cw=north, ccw=south
            2 => ([1, 0, 0], [-1, 0, 0]), // north: cw=east, ccw=west
            _ => ([0, 0, 1], [0, 0, -1]), // east: cw=south, ccw=north
        };
        Some(if ty == 1 { cw } else { ccw })
    }
    pub fn is_furnace(self) -> bool {
        // Furnace (6883..=6890: facing x lit), smoker (24111..=24118) and
        // blast_furnace (24119..=24126) — the block_catalog ranges (first
        // ..= first + 7, lit = unlit - 1 for all three families).
        (6883..=6890).contains(&self.0) || (24111..=24126).contains(&self.0)
    }
    /// `CampfireBlock` / `SoulCampfireBlock` (`Blocks.java:1426-1429`).
    pub fn is_campfire(self) -> bool {
        self.info().name == "minecraft:campfire" || self.info().name == "minecraft:soul_campfire"
    }
    /// The furnace bench of a furnace-type state: 0 furnace, 1
    /// blast_furnace, 2 smoker (`AbstractFurnaceBlockEntity` subclasses).
    pub fn furnace_type(self) -> Option<u8> {
        match self.info().name {
            "minecraft:furnace" => Some(0),
            "minecraft:blast_furnace" => Some(1),
            "minecraft:smoker" => Some(2),
            _ => None,
        }
    }
    pub fn furnace_facing(dir: u8) -> Self {
        [Self(6886), Self(6888), Self(6884), Self(6890)][(dir & 3) as usize]
    }
    pub fn furnace_lit_state(self) -> i32 {
        if self.is_furnace() {
            i32::from(self.0 - 1)
        } else {
            self.state()
        }
    }
    pub fn is_oak_door(self) -> bool {
        (7244..=7306).contains(&self.0) && self.0.is_multiple_of(2)
    }
    pub fn is_oak_door_lower(self) -> bool {
        self.is_oak_door() && ((self.0 - 7244) & 8) != 0
    }
    pub fn is_oak_door_open(self) -> bool {
        self.is_oak_door() && ((self.0 - 7244) & 2) == 0
    }
    pub fn oak_door(dir: u8, lower: bool, right_hinge: bool, open: bool) -> Self {
        let base = [7260u16, 7276, 7244, 7292][(dir & 3) as usize];
        Self(
            base + if lower { 8 } else { 0 }
                + if right_hinge { 4 } else { 0 }
                + if open { 0 } else { 2 },
        )
    }
    pub fn oak_door_toggle(self) -> Self {
        if self.is_oak_door() {
            Self(7244 + ((self.0 - 7244) ^ 2))
        } else {
            self
        }
    }
    pub fn is_oak_trapdoor(self) -> bool {
        (8787..=8847).contains(&self.0) && (self.0 - 8787).is_multiple_of(4)
    }
    pub fn oak_trapdoor(dir: u8, top: bool, open: bool) -> Self {
        let base = [8803u16, 8819, 8787, 8835][(dir & 3) as usize];
        Self(base + if top { 0 } else { 8 } + if open { 0 } else { 4 })
    }
    pub fn is_oak_trapdoor_open(self) -> bool {
        self.is_oak_trapdoor() && ((self.0 - 8787) & 4) == 0
    }
    pub fn oak_trapdoor_toggle(self) -> Self {
        if self.is_oak_trapdoor() {
            Self(8787 + ((self.0 - 8787) ^ 4))
        } else {
            self
        }
    }
    pub fn is_ladder(self) -> bool {
        matches!(self.0, 7308 | 7310 | 7312 | 7314)
    }
    pub fn ladder_facing(dir: u8) -> Self {
        [Self(7310), Self(7312), Self(7308), Self(7314)][(dir & 3) as usize]
    }
    pub fn is_lantern(self) -> bool {
        matches!(self.0, 24195 | 24197)
    }
    pub fn is_oak_fence(self) -> bool {
        matches!(
            self.0,
            8637 | 8638
                | 8641
                | 8642
                | 8645
                | 8646
                | 8649
                | 8650
                | 8653
                | 8654
                | 8657
                | 8658
                | 8661
                | 8662
                | 8665
                | 8666
        )
    }
    pub fn oak_fence(north: bool, east: bool, south: bool, west: bool) -> Self {
        let id = match (north, east, south, west) {
            (true, true, true, true) => 8637,
            (true, true, true, false) => 8638,
            (true, true, false, true) => 8641,
            (true, true, false, false) => 8642,
            (false, true, true, true) => 8645,
            (false, true, true, false) => 8646,
            (false, true, false, true) => 8649,
            (false, true, false, false) => 8650,
            (true, false, true, true) => 8653,
            (true, false, true, false) => 8654,
            (true, false, false, true) => 8657,
            (true, false, false, false) => 8658,
            (false, false, true, true) => 8661,
            (false, false, true, false) => 8662,
            (false, false, false, true) => 8665,
            (false, false, false, false) => 8666,
        };
        Self(id)
    }
    pub fn is_oak_fence_gate(self) -> bool {
        matches!(
            self.0,
            10385 | 10387 | 10393 | 10395 | 10401 | 10403 | 10409 | 10411
        )
    }
    pub fn oak_fence_gate(dir: u8, open: bool) -> Self {
        let base = [10393u16, 10401, 10385, 10409][(dir & 3) as usize];
        Self(base + if open { 0 } else { 2 })
    }
    pub fn is_oak_fence_gate_open(self) -> bool {
        self.is_oak_fence_gate() && (self.0 & 2) == 0
    }
    pub fn oak_fence_gate_toggle(self) -> Self {
        if self.is_oak_fence_gate() {
            Self(self.0 ^ 2)
        } else {
            self
        }
    }
    pub fn oak_fence_gate_connects(self, dx: i32, dz: i32) -> bool {
        match self.0 {
            10385 | 10387 | 10393 | 10395 => dx != 0 && dz == 0,
            10401 | 10403 | 10409 | 10411 => dz != 0 && dx == 0,
            _ => false,
        }
    }
    /// Any `AbstractBedBlock` state with the vanilla bed properties:
    /// `(facing, occupied, head)`, facing as a horizontal unit offset
    /// `[dx, dz]` (`HorizontalDirectionalBlock.FACING`).
    pub fn bed(self) -> Option<([i32; 2], bool, bool)> {
        if !self.block().name.ends_with("_bed") {
            return None;
        }
        let facing = match self.property("facing")? {
            "north" => [0, -1],
            "south" => [0, 1],
            "west" => [-1, 0],
            "east" => [1, 0],
            _ => return None,
        };
        let occupied = self.property("occupied")? == "true";
        let head = self.property("part")? == "head";
        Some((facing, occupied, head))
    }
    /// The same bed state with `occupied` set (`BedBlock.OCCUPIED`).
    pub fn bed_with_occupied(self, occupied: bool) -> Self {
        let Some((_, was, _)) = self.bed() else {
            return self;
        };
        if was == occupied {
            return self;
        }
        let row = self.block();
        let facing = self.property("facing");
        let part = self.property("part");
        (row.first..STATE_COUNT as u16)
            .map(Self)
            .take_while(|m| m.block().name == row.name)
            .find(|m| {
                m.property("facing") == facing
                    && m.property("part") == part
                    && m.property("occupied") == Some(if occupied { "true" } else { "false" })
            })
            .unwrap_or(self)
    }
    /// `Block` class membership for the sign-editor flow: any `SignBlock`
    /// state (`minecraft:*_sign` floor, `minecraft:*_wall_sign` wall).
    /// `HangingSignBlock` (`*_hanging_sign`) is a separate vanilla class
    /// with no text editor, so it is excluded.
    pub fn is_sign(self) -> bool {
        let name = self.block().name;
        name.ends_with("_sign") && !name.ends_with("_hanging_sign")
    }
    /// `BlockState.isSuffocating` for the common case: a full opaque cube.
    pub fn suffocating(self) -> bool {
        // Vanilla `isSuffocating`: `Blocks.SOUL_SAND` overrides to always
        // (its 14/16 collision shape would fail the default
        // `blocksMotion && full shape` predicate); `solid && opacity 15`
        // approximates the default for the rest (glass/leaves stay out
        // through opacity, slabs through `solid`).
        self.block().name == "minecraft:soul_sand" || (self.solid() && self.opacity() == 15)
    }
    pub fn is_white_bed(self) -> bool {
        matches!(
            self.0,
            2032 | 2033 | 2036 | 2037 | 2040 | 2041 | 2044 | 2045
        )
    }
    /// `HayBlock.fallOn` — damage modifier 0.2.
    pub fn is_hay_block(self) -> bool {
        self.block().name == "minecraft:hay_block"
    }
    /// `SlimeBlock.fallOn` (not sneaking) — damage modifier 0.0.
    pub fn is_slime_block(self) -> bool {
        self.block().name == "minecraft:slime_block"
    }
    /// Any colored bed state EXCEPT straw beds: vanilla `Blocks.BED`
    /// registers `fallDistanceReduction(0.5F)` on the 16-color bed family
    /// (`Blocks.java:286-290`); `STRAW_BED` (`:291`) has NO reduction, so
    /// the bare `ends_with("_bed")` match must exclude it.
    pub fn is_bed(self) -> bool {
        let name = self.block().name;
        name.ends_with("_bed") && name != "minecraft:straw_bed"
    }
    /// `minecraft:respawn_anchor` (any charge level; `CHARGE` is a state
    /// property, the protocol ids shift with it).
    pub fn is_respawn_anchor(self) -> bool {
        self.block().name == "minecraft:respawn_anchor"
    }
    pub fn white_bed(dir: u8, head: bool) -> Self {
        let base = [2036u16, 2040, 2032, 2044][(dir & 3) as usize];
        Self(base + u16::from(!head))
    }
    pub fn white_bed_partner_offset(self) -> Option<[i32; 3]> {
        match self.0 {
            2032 => Some([0, 0, 1]),
            2033 => Some([0, 0, -1]),
            2036 => Some([0, 0, -1]),
            2037 => Some([0, 0, 1]),
            2040 => Some([1, 0, 0]),
            2041 => Some([-1, 0, 0]),
            2044 => Some([-1, 0, 0]),
            2045 => Some([1, 0, 0]),
            _ => None,
        }
    }
    pub fn slab_kind(self) -> Option<(SlabKind, SlabHalf)> {
        match self.0 {
            15178 | 15177 => Some((SlabKind::Oak, SlabHalf::Top)),
            15180 | 15179 => Some((SlabKind::Oak, SlabHalf::Bottom)),
            15182 => Some((SlabKind::Oak, SlabHalf::Double)),
            15250 | 15249 => Some((SlabKind::Stone, SlabHalf::Top)),
            15252 | 15251 => Some((SlabKind::Stone, SlabHalf::Bottom)),
            15254 => Some((SlabKind::Stone, SlabHalf::Double)),
            15274 | 15273 => Some((SlabKind::Cobblestone, SlabHalf::Top)),
            15276 | 15275 => Some((SlabKind::Cobblestone, SlabHalf::Bottom)),
            15278 => Some((SlabKind::Cobblestone, SlabHalf::Double)),
            _ => None,
        }
    }
    pub fn waterlog_slab(self) -> Option<Self> {
        match self.0 {
            15178 | 15180 | 15250 | 15252 | 15274 | 15276 => Some(Self(self.0 - 1)),
            _ => None,
        }
    }

    pub fn drain_slab(self) -> Option<Self> {
        match self.0 {
            15177 | 15179 | 15249 | 15251 | 15273 | 15275 => Some(Self(self.0 + 1)),
            _ => None,
        }
    }

    pub fn slab_state(kind: SlabKind, half: SlabHalf) -> Self {
        let base = match kind {
            SlabKind::Oak => 15178u16,
            SlabKind::Stone => 15250,
            SlabKind::Cobblestone => 15274,
        };
        let off = match half {
            SlabHalf::Top => 0,
            SlabHalf::Bottom => 2,
            SlabHalf::Double => 4,
        };
        Self(base + off)
    }
    pub fn stairs_state(oak: bool, dir: u8, top: bool) -> Self {
        let bases = if oak {
            [5484u16, 5504, 5464, 5524]
        } else {
            [7356u16, 7376, 7336, 7396]
        };
        Self(bases[(dir & 3) as usize] + if top { 0 } else { 10 })
    }
    pub fn is_gravity_block(self) -> bool {
        // `data/minecraft/tags/block/falling.json`: the sand family, the
        // three anvil states, `dragon_egg` (state 11212) and the sixteen
        // concrete powders (18403-18418).
        matches!(
            self,
            Self::Sand
                | Self::RedSand
                | Self::Gravel
                | Self::Anvil
                | Self::ChippedAnvil
                | Self::DamagedAnvil
        ) || self.0 == 11212
            || (18403..=18418).contains(&self.0)
    }
    /// `BlockTags.ANVIL` (`data/minecraft/tags/block/anvil.json`: anvil,
    /// chipped_anvil, damaged_anvil).
    pub fn is_anvil(self) -> bool {
        matches!(self, Self::Anvil | Self::ChippedAnvil | Self::DamagedAnvil)
    }
    pub fn is_torch(self) -> bool {
        matches!(
            self,
            Self::Torch
                | Self::WallTorchNorth
                | Self::WallTorchSouth
                | Self::WallTorchWest
                | Self::WallTorchEast
        )
    }
    pub fn attached_offset(self) -> Option<[i32; 3]> {
        match self {
            Self::Torch | Self::Lantern => Some([0, -1, 0]),
            Self::HangingLantern => Some([0, 1, 0]),
            Self::WallTorchNorth => Some([0, 0, 1]),
            Self::WallTorchSouth => Some([0, 0, -1]),
            Self::WallTorchWest => Some([1, 0, 0]),
            Self::WallTorchEast => Some([-1, 0, 0]),
            Self(7308) => Some([0, 0, 1]),
            Self(7310) => Some([0, 0, -1]),
            Self(7312) => Some([1, 0, 0]),
            Self(7314) => Some([-1, 0, 0]),
            _ => None,
        }
    }
    pub(crate) fn known(id: i32) -> Self {
        Self(id as u16)
    }
    pub fn from_state(id: i32) -> Option<Self> {
        let n = u16::try_from(id).ok()?;
        (usize::from(n) < STATE_COUNT).then_some(Self(n))
    }
    /// Every block state, in id order.
    pub fn all() -> impl Iterator<Item = Self> {
        (0..STATE_COUNT as u16).map(Self)
    }
    pub fn state(self) -> i32 {
        i32::from(self.0)
    }
    #[inline]
    pub fn block(self) -> &'static BlockRow {
        &BLOCKS[usize::from(STATE_BLOCK[usize::from(self.0)])]
    }
    #[inline]
    pub fn opacity(self) -> u8 {
        STATE_LIGHT[usize::from(self.0)] >> 4
    }
    #[inline]
    pub fn emission(self) -> u8 {
        STATE_LIGHT[usize::from(self.0)] & 15
    }
    #[inline]
    pub fn boxes(self) -> &'static [[f64; 6]] {
        let shape = usize::from(STATE_SHAPE[usize::from(self.0)]);
        &BOXES[usize::from(SHAPE_START[shape])..usize::from(SHAPE_START[shape + 1])]
    }
    /// The `key=value,...` assignment (sorted keys), empty for property-less blocks.
    pub fn properties(self) -> &'static str {
        let block = self.block();
        Properties(SCHEMA_START[block.schema as usize] + (self.0 - block.first)).as_str()
    }
    /// Value of one property, if the block has it.
    pub fn property(self, key: &str) -> Option<&'static str> {
        let block = self.block();
        let mut rem = usize::from(self.0 - block.first);
        for &p in SCHEMAS[block.schema as usize].iter().rev() {
            let (name, values) = PROPERTY_DEFS[p as usize];
            if name == key {
                return Some(values[rem % values.len()]);
            }
            rem /= values.len();
        }
        None
    }
    /// All facts for this state. Every table access here is non-panicking, so after
    /// inlining the optimiser drops the loads for fields a caller does not read.
    #[inline]
    pub fn info(self) -> StateInfo {
        let i = usize::from(self.0);
        let index = STATE_BLOCK.get(i).copied().unwrap_or(0);
        let block = BLOCKS.get(usize::from(index)).unwrap_or(&BLOCKS[0]);
        let shape = usize::from(STATE_SHAPE.get(i).copied().unwrap_or(0));
        let light = STATE_LIGHT.get(i).copied().unwrap_or(0);
        let boxes = match (SHAPE_START.get(shape), SHAPE_START.get(shape + 1)) {
            (Some(&a), Some(&b)) => BOXES.get(usize::from(a)..usize::from(b)).unwrap_or(&[]),
            _ => &[],
        };
        // In range by construction (generator-checked); wrapping keeps this panic-free.
        let properties = Properties(
            SCHEMA_START
                .get(block.schema as usize)
                .map_or(0, |&s| s.wrapping_add(self.0.wrapping_sub(block.first))),
        );
        let tools = block.tools;
        let pickaxe = tools & tool_set::MINEABLE_PICKAXE != 0;
        StateInfo {
            id: self.0,
            block: index,
            hardness: block.hardness,
            requires_tool: block.requires_tool(),
            replaceable: block.replaceable(),
            pickaxe,
            axe: tools & tool_set::MINEABLE_AXE != 0,
            shovel: tools & tool_set::MINEABLE_SHOVEL != 0,
            hoe: tools & tool_set::MINEABLE_HOE != 0,
            iron_correct: pickaxe && tools & tool_set::INCORRECT_FOR_IRON_TOOL == 0,
            sword_speed: if tools & tool_set::SWORD_INSTANTLY_MINES != 0 {
                f32::MAX
            } else if tools & tool_set::SWORD_EFFICIENT != 0 {
                1.5
            } else {
                1.
            },
            tools,
            name: block.name,
            properties,
            solid: shape == 1,
            opacity: light >> 4,
            emission: light & 15,
            item: i32::from(block.item),
            default: self.0 == block.default,
            block_entity: block.block_entity(),
            boxes,
        }
    }
    #[inline]
    pub fn solid(self) -> bool {
        STATE_SHAPE[usize::from(self.0)] == 1
    }
    pub fn air(self) -> bool {
        matches!(
            self.block().name,
            "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
        )
    }
    /// Exact state for a block name and an optional complete property assignment
    /// (`None` selects the default state).
    pub fn parse(name: &str, properties: Option<&str>) -> Option<Self> {
        let block = &BLOCKS[block_index(name)?];
        match properties {
            None => Some(Self(block.default)),
            Some(p) => property_offset(block, p).map(|o| Self(block.first + o)),
        }
    }
    pub fn placeable(self) -> bool {
        let block = self.block();
        self.solid() && self.0 == block.default && self.opacity() == 15 && block.item > 0
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supported_roundtrip_and_bounds() {
        assert_eq!(Material::from_state(0), Some(Material::Air));
        assert_eq!(Material::from_state(-1), None);
        assert_eq!(Material::from_state(STATE_COUNT as i32), None);
        assert_eq!(
            Material::parse("minecraft:stone", None),
            Some(Material::Stone)
        );
        let mut defaults = 0;
        for m in Material::all() {
            let info = m.info();
            assert_eq!(Material::from_state(m.state()), Some(m));
            assert_eq!(info.id as i32, m.state());
            assert_eq!(
                Material::parse(info.name, Some(&info.properties)),
                Some(m),
                "{} [{}]",
                info.name,
                info.properties
            );
            for pair in info.properties.split(',').filter(|p| !p.is_empty()) {
                let (k, v) = pair.split_once('=').unwrap();
                assert_eq!(m.property(k), Some(v));
            }
            assert_eq!(info.solid, info.boxes == [[0., 0., 0., 1., 1., 1.]]);
            defaults += usize::from(info.default);
            assert!(
                info.boxes
                    .iter()
                    .flatten()
                    .all(|n| n.is_finite() && *n >= -0.25 && *n <= 1.5)
            );
        }
        assert_eq!(defaults, BLOCK_COUNT);
        for (i, b) in BLOCKS.iter().enumerate() {
            assert_eq!(block_index(b.name), Some(i));
            assert_eq!(
                Material::parse(b.name, None).unwrap().state(),
                i32::from(b.default)
            );
        }
        assert_eq!(
            Material::parse("minecraft:water", None),
            Some(Material::water(0))
        );
        assert!(Material::parse("minecraft:not_a_block", None).is_none());
        assert!(Material::parse("minecraft:stone", Some("axis=y")).is_none());
        // Property order is free, but every property must be assigned exactly once.
        let stairs = "facing=west,half=top,shape=inner_left,waterlogged=false";
        let m = Material::parse("minecraft:deepslate_brick_stairs", Some(stairs)).unwrap();
        assert_eq!(m.state(), 35053);
        assert_eq!(m.info().properties, stairs);
        assert_eq!(
            Material::parse(
                "minecraft:deepslate_brick_stairs",
                Some("waterlogged=false,shape=inner_left,half=top,facing=west")
            ),
            Some(m)
        );
        assert!(
            Material::parse(
                "minecraft:deepslate_brick_stairs",
                Some("facing=west,half=top,shape=inner_left")
            )
            .is_none()
        );
        assert!(
            Material::parse(
                "minecraft:deepslate_brick_stairs",
                Some("facing=west,facing=west,half=top,shape=inner_left,waterlogged=false")
            )
            .is_none()
        );
    }

    #[test]
    fn previously_unrepresentable_blocks_have_vanilla_facts() {
        let glowstone = Material::parse("minecraft:glowstone", None).unwrap();
        assert!(glowstone.solid() && glowstone.placeable());
        assert_eq!((glowstone.opacity(), glowstone.emission()), (15, 15));
        let cobweb = Material::parse("minecraft:cobweb", None).unwrap();
        assert!(cobweb.info().boxes.is_empty() && cobweb.info().requires_tool);
        assert_ne!(cobweb.info().tools & tool_set::COBWEB, 0);
        let magma = Material::parse("minecraft:magma_block", None).unwrap();
        assert_eq!(magma.emission(), 3);
        let cauldron = Material::parse("minecraft:water_cauldron", Some("level=3")).unwrap();
        assert!(!cauldron.solid() && cauldron.info().boxes.len() > 1);
        let campfire = Material::parse("minecraft:campfire", None).unwrap();
        assert!(campfire.info().block_entity && campfire.emission() == 15);
        assert_eq!(campfire.property("lit"), Some("true"));
        let note = Material::parse(
            "minecraft:note_block",
            Some("instrument=harp,note=11,powered=false"),
        )
        .unwrap();
        assert_eq!(note.property("note"), Some("11"));
        let frame = Material::parse("minecraft:end_portal_frame", None).unwrap();
        assert_eq!(frame.info().hardness, -1.);
        assert!(
            !Material::parse("minecraft:white_stained_glass", None)
                .unwrap()
                .placeable()
        );
        assert!(Material::parse("minecraft:cave_air", None).unwrap().air());
        assert!(
            !Material::parse("minecraft:oak_sign", None)
                .unwrap()
                .has_fluid_state()
        );
        assert!(
            Material::parse("minecraft:oak_sign", Some("rotation=0,waterlogged=true"))
                .unwrap()
                .has_fluid_state()
        );
    }

    #[test]
    fn directional_containers_and_oak_door_states_match_catalog() {
        let faces = ["south", "west", "north", "east"];
        for (dir, face) in faces.into_iter().enumerate() {
            let chest = Material::chest_facing(dir as u8);
            assert!(chest.is_chest());
            assert_eq!(chest.info().name, "minecraft:chest");
            assert!(chest.info().properties.contains(&format!("facing={face}")));

            let furnace = Material::furnace_facing(dir as u8);
            assert!(furnace.is_furnace());
            assert_eq!(furnace.info().name, "minecraft:furnace");
            assert!(
                furnace
                    .info()
                    .properties
                    .contains(&format!("facing={face}"))
            );
            assert_eq!(furnace.furnace_lit_state(), furnace.state() - 1);

            for lower in [false, true] {
                for right_hinge in [false, true] {
                    for open in [false, true] {
                        let door = Material::oak_door(dir as u8, lower, right_hinge, open);
                        assert!(door.is_oak_door());
                        assert_eq!(door.is_oak_door_lower(), lower);
                        assert_eq!(door.is_oak_door_open(), open);
                        assert_eq!(door.oak_door_toggle().is_oak_door_open(), !open);
                        assert_eq!(door.oak_door_toggle().oak_door_toggle(), door);
                        let props = door.info().properties;
                        assert!(props.contains(&format!("facing={face}")));
                        assert!(props.contains(if lower { "half=lower" } else { "half=upper" }));
                        assert!(props.contains(if right_hinge {
                            "hinge=right"
                        } else {
                            "hinge=left"
                        }));
                        assert!(props.contains(if open { "open=true" } else { "open=false" }));
                    }
                }
            }
            for top in [false, true] {
                for open in [false, true] {
                    let td = Material::oak_trapdoor(dir as u8, top, open);
                    assert!(td.is_oak_trapdoor());
                    assert_eq!(td.is_oak_trapdoor_open(), open);
                    assert_eq!(td.oak_trapdoor_toggle().is_oak_trapdoor_open(), !open);
                    assert!(td.info().properties.contains(&format!("facing={face}")));
                    assert!(td.info().properties.contains(if top {
                        "half=top"
                    } else {
                        "half=bottom"
                    }));
                }
                let ost = Material::stairs_state(true, dir as u8, top);
                assert_eq!(ost.info().name, "minecraft:oak_stairs");
                assert!(ost.info().properties.contains(&format!("facing={face}")));
                let cst = Material::stairs_state(false, dir as u8, top);
                assert_eq!(cst.info().name, "minecraft:cobblestone_stairs");
                assert!(cst.info().properties.contains(&format!("facing={face}")));
            }
            for open in [false, true] {
                let gate = Material::oak_fence_gate(dir as u8, open);
                assert!(gate.is_oak_fence_gate());
                assert_eq!(gate.is_oak_fence_gate_open(), open);
                assert_eq!(gate.oak_fence_gate_toggle().is_oak_fence_gate_open(), !open);
                assert!(gate.info().properties.contains(&format!("facing={face}")));
                let connects_x = matches!(dir, 0 | 2);
                assert_eq!(gate.oak_fence_gate_connects(1, 0), connects_x);
                assert_eq!(gate.oak_fence_gate_connects(-1, 0), connects_x);
                assert_eq!(gate.oak_fence_gate_connects(0, 1), !connects_x);
                assert_eq!(gate.oak_fence_gate_connects(0, -1), !connects_x);
            }
            assert!(Material::ladder_facing(dir as u8).is_ladder());
            for head in [false, true] {
                let bed = Material::white_bed(dir as u8, head);
                assert!(bed.is_white_bed());
                assert!(bed.info().properties.contains(&format!("facing={face}")));
                assert!(bed.white_bed_partner_offset().is_some());
            }
        }
        assert!(Material::Lantern.is_lantern());
        assert_eq!(Material::Lantern.info().emission, 15);
        assert_eq!(Material::HangingLantern.info().emission, 15);
        assert!(Material::oak_fence(true, false, true, false).is_oak_fence());
        assert_eq!(
            Material::slab_state(SlabKind::Oak, SlabHalf::Double).slab_kind(),
            Some((SlabKind::Oak, SlabHalf::Double))
        );
        for lvl in 0..=8 {
            assert_eq!(Material::water(lvl).water_level(), Some(lvl));
            assert_eq!(Material::lava(lvl).lava_level(), Some(lvl));
            assert_eq!(Material::lava(lvl).info().emission, 15);
        }
        assert!(Material::Fire.is_fire());
        assert_eq!(Material::Fire.info().emission, 15);
        assert!(Material::FarmlandDry.is_farmland() && Material::FarmlandWet.is_farmland());
        for age in 0..=7 {
            assert_eq!(Material::wheat(age).wheat_age(), Some(age));
        }
        assert!(Material::OakSapling.is_oak_sapling());
        for dir in 0..4u8 {
            for ty in 0..=2u8 {
                let c = Material::chest_with_type(dir, ty);
                assert_eq!(c.chest_type_dir(), Some((dir, ty)));
                assert_eq!(c.chest_partner_offset().is_some(), ty != 0);
            }
        }
    }
}
