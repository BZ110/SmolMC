//! Protocol-777 supported static terrain facts; no simulation implied by a state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Material(u16);
pub struct StateInfo {
    pub id: u16,
    pub hardness: f32,
    pub requires_tool: bool,
    pub replaceable: bool,
    pub pickaxe: bool,
    pub axe: bool,
    pub shovel: bool,
    pub iron_correct: bool,
    pub sword_speed: f32,
    pub name: &'static str,
    pub properties: &'static str,
    pub solid: bool,
    pub opacity: u8,
    pub emission: u8,
    pub item: i32,
    pub default: bool,
    pub boxes: &'static [[f64; 6]],
}
include!("block_catalog.rs");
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
    pub const Sand: Self = Self(121);
    pub const RedSand: Self = Self(126);
    pub const Gravel: Self = Self(127);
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
    pub const HangingLantern: Self = Self(24195);
    pub const Lantern: Self = Self(24197);
    pub fn is_chest(self) -> bool {
        matches!(self.0, 5544 | 5550 | 5556 | 5562)
    }
    pub fn chest_facing(dir: u8) -> Self {
        [Self(5550), Self(5556), Self(5544), Self(5562)][(dir & 3) as usize]
    }
    pub fn is_furnace(self) -> bool {
        matches!(self.0, 6884 | 6886 | 6888 | 6890)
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
    pub fn is_white_bed(self) -> bool {
        matches!(
            self.0,
            2032 | 2033 | 2036 | 2037 | 2040 | 2041 | 2044 | 2045
        )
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
            15178 => Some((SlabKind::Oak, SlabHalf::Top)),
            15180 => Some((SlabKind::Oak, SlabHalf::Bottom)),
            15182 => Some((SlabKind::Oak, SlabHalf::Double)),
            15250 => Some((SlabKind::Stone, SlabHalf::Top)),
            15252 => Some((SlabKind::Stone, SlabHalf::Bottom)),
            15254 => Some((SlabKind::Stone, SlabHalf::Double)),
            15274 => Some((SlabKind::Cobblestone, SlabHalf::Top)),
            15276 => Some((SlabKind::Cobblestone, SlabHalf::Bottom)),
            15278 => Some((SlabKind::Cobblestone, SlabHalf::Double)),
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
        matches!(self, Self::Sand | Self::RedSand | Self::Gravel)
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
        STATES
            .binary_search_by_key(&n, |s| s.id)
            .ok()
            .map(|_| Self(n))
    }
    pub fn state(self) -> i32 {
        i32::from(self.0)
    }
    pub fn info(self) -> &'static StateInfo {
        &STATES[STATES
            .binary_search_by_key(&self.0, |s| s.id)
            .expect("validated state")]
    }
    pub fn solid(self) -> bool {
        self.info().solid
    }
    pub fn air(self) -> bool {
        matches!(
            self.info().name,
            "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
        )
    }
    pub fn parse(name: &str, properties: Option<&str>) -> Option<Self> {
        STATES
            .iter()
            .find(|s| s.name == name && properties.map_or(s.default, |p| s.properties == p))
            .map(|s| Self(s.id))
    }
    pub fn placeable(self) -> bool {
        self.solid() && self.info().default && self.info().opacity == 15 && self.info().item > 0
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supported_roundtrip_and_bounds() {
        assert_eq!(Material::from_state(0), Some(Material::Air));
        assert_eq!(Material::from_state(-1), None);
        assert_eq!(
            Material::parse("minecraft:stone", None),
            Some(Material::Stone)
        );
        for s in STATES {
            assert_eq!(
                Material::from_state(s.id as i32).unwrap().info().name,
                s.name
            );
            assert!(
                s.boxes
                    .iter()
                    .flatten()
                    .all(|n| n.is_finite() && *n >= 0. && *n <= 1.5)
            );
        }
        assert!(Material::parse("minecraft:water", None).is_none());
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
    }
}
