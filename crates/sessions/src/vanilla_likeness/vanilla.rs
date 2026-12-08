//! Name/ID lookups over the generated vanilla tables, plus vanilla constants
//! shared by many tests. Each constant cites its source in `/unz`.
pub use super::generated::ids::*;

/// `data/minecraft/dimension_type/overworld.json`: min_y -64, height 384.
pub const OVERWORLD_MIN_Y: i32 = -64;
pub const OVERWORLD_HEIGHT: i32 = 384;
pub const OVERWORLD_SECTIONS: usize = (OVERWORLD_HEIGHT / 16) as usize;
/// `SharedConstants.TICKS_PER_SECOND` = 20 → 50 ms per tick.
pub const TICK_MS: u64 = 50;

fn index_of(table: &[&str], name: &str, what: &str) -> i32 {
    let n = name.strip_prefix("minecraft:").unwrap_or(name);
    table
        .iter()
        .position(|e| *e == n)
        .unwrap_or_else(|| panic!("vanilla {what} registry has no entry {name:?}")) as i32
}
pub fn item_id(name: &str) -> i32 {
    index_of(ITEMS, name, "item")
}
pub fn item_name(id: i32) -> &'static str {
    ITEMS
        .get(id as usize)
        .copied()
        .unwrap_or("<invalid item id>")
}
pub fn entity_type(name: &str) -> i32 {
    index_of(ENTITY_TYPES, name, "entity_type")
}
pub fn entity_type_name(id: i32) -> &'static str {
    ENTITY_TYPES
        .get(id as usize)
        .copied()
        .unwrap_or("<invalid entity type>")
}
pub fn sound(name: &str) -> i32 {
    index_of(SOUND_EVENTS, name, "sound_event")
}
pub fn sound_name(id: i32) -> &'static str {
    SOUND_EVENTS
        .get(id as usize)
        .copied()
        .unwrap_or("<invalid sound>")
}
pub fn particle(name: &str) -> i32 {
    index_of(PARTICLE_TYPES, name, "particle_type")
}
pub fn mob_effect(name: &str) -> i32 {
    index_of(MOB_EFFECTS, name, "mob_effect")
}
pub fn menu(name: &str) -> i32 {
    index_of(MENUS, name, "menu")
}
pub fn attribute(name: &str) -> i32 {
    index_of(ATTRIBUTES, name, "attribute")
}
pub fn component_id(name: &str) -> i32 {
    index_of(DATA_COMPONENT_TYPES, name, "data_component_type")
}
pub fn block_id(name: &str) -> i32 {
    index_of(BLOCKS, name, "block")
}

/// Block state ID for `name` with the given property overrides (others at
/// their default). Formula verified for every state by derive.py.
pub fn state(name: &str, props: &[(&str, &str)]) -> i32 {
    let n = name.strip_prefix("minecraft:").unwrap_or(name);
    let (_, first, default, properties) = BLOCK_STATES
        .iter()
        .find(|b| b.0 == n)
        .unwrap_or_else(|| panic!("vanilla has no block {name:?}"));
    // Decode default's indices, then apply overrides.
    let mut idx: Vec<usize> = Vec::with_capacity(properties.len());
    let mut rem = (default - first) as usize;
    for (_, values) in properties.iter().rev() {
        idx.push(rem % values.len());
        rem /= values.len();
    }
    idx.reverse();
    for (k, v) in props {
        let (pi, (_, values)) = properties
            .iter()
            .enumerate()
            .find(|(_, (p, _))| p == k)
            .unwrap_or_else(|| panic!("block {name} has no property {k}"));
        idx[pi] = values
            .iter()
            .position(|x| x == v)
            .unwrap_or_else(|| panic!("block {name} property {k} has no value {v}"));
    }
    let mut id = 0usize;
    for (pi, (_, values)) in properties.iter().enumerate() {
        id = id * values.len() + idx[pi];
    }
    (*first as usize + id) as i32
}
pub fn default_state(name: &str) -> i32 {
    state(name, &[])
}
/// Inverse of `state`: block name and property assignment for a state ID.
pub fn describe_state(id: i32) -> String {
    let id = id as u32;
    let Some((name, first, _, props)) = BLOCK_STATES.iter().rev().find(|b| b.1 <= id) else {
        return format!("<invalid state {id}>");
    };
    let mut rem = (id - first) as usize;
    let mut parts = Vec::new();
    for (p, values) in props.iter().rev() {
        let v = values.get(rem % values.len()).copied().unwrap_or("?");
        parts.push(format!("{p}={v}"));
        rem /= values.len();
    }
    if rem != 0 {
        return format!("<invalid state {id}>");
    }
    parts.reverse();
    if parts.is_empty() {
        format!("{name}")
    } else {
        format!("{name}[{}]", parts.join(","))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Anchors cross-checked by hand against blocks.json/registries.json.
    #[test]
    fn harness_vanilla_tables_anchor_values() {
        assert_eq!(default_state("air"), 0);
        assert_eq!(default_state("stone"), 1);
        assert_eq!(default_state("chest"), 5544);
        assert_eq!(state("chest", &[("type", "left")]), 5546);
        // blocks.json: oak_door default 7254; north/lower/left/open/powered 7251.
        assert_eq!(default_state("oak_door"), 7254);
        assert_eq!(
            state("oak_door", &[("open", "true"), ("powered", "true")]),
            7251
        );
        assert_eq!(
            describe_state(5546),
            "chest[facing=north,type=left,waterlogged=false]"
        );
        assert_eq!(item_id("air"), 0);
        assert_eq!(item_name(item_id("diamond_sword")), "diamond_sword");
        assert_eq!(
            entity_type("item"),
            ENTITY_TYPES.iter().position(|e| *e == "item").unwrap() as i32
        );
    }
}
