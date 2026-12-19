//! `edge_loot2` data-driven generator matrix (scout row I1): every one of the
//! 109 vanilla 26.3 entity loot tables (`unz/data/minecraft/loot_table/entities/**/*.json`,
//! incl. `sheep/` x16 colour variants) as a generated oracle row
//! (`edge_loot2_rows.rs`, produced by `scripts/vanilla_likeness/edge_loot2_derive.py`),
//! re-verified at runtime against the live JSON.
//!
//! These are PURE data tests (no server): they pin the vanilla loot oracle the
//! behavioural tests in `edge_loot2_scenarios.rs` cite, extend the 9-species
//! `loot_xp_matrix.rs` coverage to the remaining ~100 tables, and assert the
//! JSON schema against the 26.3 codec registries.
//!
//! VANILLA SOURCES (relative to `unz/`):
//! - `data/minecraft/loot_table/entities/*.json` — the 109 tables (source of
//!   every expected value below; row regeneration: `edge_loot2_derive.py`).
//! - `net/minecraft/world/level/storage/loot/LootTable.java:40-53` —
//!   `DIRECT_CODEC`: `type` = `LootContextParamSets` id, `random_sequence`
//!   optional, `pools` optional (default `[]`), table-level `modifier` optional.
//! - `net/minecraft/world/level/storage/loot/parameters/LootContextParamSets.java:51-53`
//!   — `"entity"` param set: required THIS_ENTITY/ORIGIN/DAMAGE_SOURCE,
//!   optional ATTACKING_ENTITY/DIRECT_ATTACKING_ENTITY/LAST_DAMAGE_PLAYER.
//! - `net/minecraft/world/level/storage/loot/LootPool.java:32-44` — pool codec:
//!   `entries` (required), `condition` (optional, SINGULAR), `modifier`
//!   (optional, singular), `rolls` (required), `bonus_rolls` (optional);
//!   weighted entry selection `:59-102`, roll loop `:104-114`.
//! - `net/minecraft/world/level/storage/loot/entries/UniformContainerBase.java:35-43`
//!   — entry fields `weight` (default 1), `quality` (default 0), `condition`,
//!   `modifier`; `LootItem.java:17-21` `name`; `NestedLootTable.java:19-21`
//!   `value`; `TagEntry.java:22-24` `items` + `expand`;
//!   `LootPoolEntries.java:17-25` the entry-type registry.
//! - `net/minecraft/world/level/storage/loot/functions/LootItemFunctions.java:45,52,53,72,84`
//!   — `set_count`, `furnace_smelt`, `enchanted_count_increase`, `set_potion`,
//!   `set_ominous_bottle_amplifier` registrations.
//! - `net/minecraft/world/level/storage/loot/functions/SetItemCountFunction.java:18-24,45-51`
//!   — `count` provider + `add` (default false => SET semantics);
//!   `providers/number/ints/UniformGenerator.java:19-21` ->
//!   `util/Mth.java:140-141` — uniform ints are INCLUSIVE both ends.
//! - `net/minecraft/world/level/storage/loot/functions/EnchantedCountIncreaseFunction.java:27-35,64-88`
//!   — `enchantment`, `count` float provider, optional `limit` (0 = NO_LIMIT);
//!   run: addition = `Math.round(level * count.getFloat(ctx))` via `grow`,
//!   `limitSize(limit)` when limit > 0; level 0 => unchanged.
//! - `net/minecraft/world/level/storage/loot/predicates/LootItemConditionTypes.java:11-30`
//!   — the condition-type registry (20 ids).
//! - `net/minecraft/world/item/enchantment/LevelBasedValue.java:122-131` —
//!   `Linear.calculate(level) = base + per_level_above_first * (level - 1)`.
//! - `net/minecraft/world/entity/EntityType.java:522-524` — the default loot
//!   table of every EntityType is `entities/<registry path>`;
//!   `world/level/storage/loot/BuiltInLootTables.java:79-81` — the 16 sheep
//!   colour tables `entities/sheep/<color>` (DyeColor.NAMES order,
//!   `world/item/DyeColor.java:33`).
//!
//! Status: Awaiting validation.
//!
//! DEDUP: `loot_xp_matrix.rs` pins the 9-species BEHAVIOURAL drop ranges and
//! gated-pool negatives on the wire; nothing here re-asserts wire behaviour —
//! this file pins the DATA oracle (structure, ranges, families) those rows
//! cite, and `edge_loot2_scenarios.rs` adds only complementary behavioural
//! facts (count-distribution bounds, gate pairs, looting application).

use super::edge_loot2_rows::{LOOT2_TABLE_COUNT, LOOT2_TABLES};
use serde_json::Value;
use std::collections::BTreeSet;

/// `unz/data/minecraft/loot_table/entities` via the read-only reference tree
/// (the `edge_evt_catalog.rs::all_trigger_sites_exist_in_unz` precedent:
/// CARGO_MANIFEST_DIR = <root>/crates/sessions, so `unz/` is two levels up).
fn entities_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../unz/data/minecraft/loot_table/entities")
}

fn strip(v: &str) -> String {
    v.strip_prefix("minecraft:").unwrap_or(v).to_string()
}

fn load(rel: &str) -> Value {
    // `rel` is a row path ("entities/<file>"); the entities dir already ends
    // at `.../loot_table/entities`, so strip the prefix before joining.
    let file = rel.strip_prefix("entities/").unwrap_or(rel);
    let path = entities_dir().join(format!("{file}.json"));
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("source table {rel} does not exist: {e}"));
    serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("source table {rel} is not valid JSON: {e}"))
}

/// Every `*.json` under the entities dir, as row paths (`entities/<rel>`).
fn source_paths() -> Vec<String> {
    fn walk(dir: &std::path::Path, acc: &mut Vec<String>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
            .map(|r| r.unwrap().path())
            .collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                walk(&p, acc);
            } else if p.extension().is_some_and(|e| e == "json") {
                let rel = p
                    .strip_prefix(entities_dir())
                    .unwrap()
                    .with_extension("")
                    .to_string_lossy()
                    .replace('\\', "/");
                acc.push(format!("entities/{rel}"));
            }
        }
    }
    let mut acc = Vec::new();
    walk(&entities_dir(), &mut acc);
    acc.sort();
    acc
}

/// Number-provider node -> ("constant", v, v) | ("uniform", min, max) | panic.
fn num(v: &Value, what: &str) -> (&'static str, f64, f64) {
    if let Some(n) = v.as_f64() {
        return ("constant", n, n);
    }
    let t = v
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("{what}: provider without a type: {v}"));
    match strip(t).as_str() {
        "uniform" => (
            "uniform",
            v["min"]
                .as_f64()
                .unwrap_or_else(|| panic!("{what}: uniform min")),
            v["max"]
                .as_f64()
                .unwrap_or_else(|| panic!("{what}: uniform max")),
        ),
        other => panic!("{what}: unhandled provider type {other}"),
    }
}

fn int_num(v: &Value, what: &str) -> (&'static str, i64, i64) {
    let (kind, lo, hi) = num(v, what);
    (kind, lo as i64, hi as i64)
}

/// Flatten a condition tree into its leaf type ids (through `terms`/`term`).
fn leaves(c: &Value) -> Vec<String> {
    let t = strip(
        c["type"]
            .as_str()
            .unwrap_or_else(|| panic!("condition without type: {c}")),
    );
    let mut out = Vec::new();
    for key in ["terms", "term"] {
        if let Some(v) = c.get(key) {
            let terms = if let Some(arr) = v.as_array() {
                arr.clone()
            } else {
                vec![v.clone()]
            };
            for term in &terms {
                out.extend(leaves(term));
            }
        }
    }
    if out.is_empty() {
        out.push(t);
    }
    out
}

/// Chance-like numbers + entity targets of a condition tree, in document order.
fn cond_params(c: &Value, nums: &mut Vec<f64>, ents: &mut Vec<String>) {
    let t = strip(c["type"].as_str().unwrap_or(""));
    if t == "random_chance" {
        let (kind, v, _) = num(&c["chance"], "random_chance.chance");
        assert_eq!(kind, "constant", "random_chance.chance must be constant");
        nums.push(v);
    } else if t == "random_chance_with_enchanted_bonus" {
        nums.push(
            c["unenchanted_chance"]
                .as_f64()
                .expect("unenchanted_chance"),
        );
        let eb = &c["enchanted_chance"];
        assert_eq!(
            strip(eb["type"].as_str().expect("enchanted_chance type")),
            "linear",
            "enchanted_chance must be linear"
        );
        nums.push(eb["base"].as_f64().expect("base"));
        nums.push(eb["per_level_above_first"].as_f64().expect("per_level"));
    }
    if t == "entity_properties" {
        ents.push(c["entity"].as_str().unwrap_or("").to_string());
    }
    for key in ["terms", "term"] {
        if let Some(v) = c.get(key) {
            let terms = if let Some(arr) = v.as_array() {
                arr.clone()
            } else {
                vec![v.clone()]
            };
            for term in &terms {
                cond_params(&term, nums, ents);
            }
        }
    }
}

fn mods_of(e: &Value) -> Vec<Value> {
    match e.get("modifier") {
        None => Vec::new(),
        Some(Value::Array(a)) => a.clone(),
        Some(one) => vec![one.clone()],
    }
}

// ============================================================================
// 1. Coverage: the row set IS the source directory.
// ============================================================================

/// VANILLA: `unz/data/minecraft/loot_table/entities/**/*.json` holds exactly
///   109 tables (93 top-level + 16 `sheep/` colours); the generated matrix has
///   one row per file.
/// EXPECT: the source-dir file set equals the row set exactly, and
///   `LOOT2_TABLE_COUNT == LOOT2_TABLES.len() == 109`.
/// WHY: a drift guard in both directions — a table added or removed in `unz/`
///   without regenerating the rows fails here (the derive script refuses to run
///   on any other count).
/// DETECTS: stale rows after an `unz/` refresh, a silently dropped table,
///   duplicate rows.
/// LIMITS: reads the read-only `unz/` tree at test time (the
///   `edge_evt_catalog.rs` precedent); a missing tree fails the test loudly.
#[test]
fn matrix_covers_exactly_the_109_source_tables() {
    let dir = source_paths();
    let rows: Vec<&str> = LOOT2_TABLES.iter().map(|t| t.path).collect();
    assert_eq!(
        rows.len(),
        LOOT2_TABLE_COUNT,
        "LOOT2_TABLE_COUNT disagrees with the row count"
    );
    assert_eq!(LOOT2_TABLE_COUNT, 109, "the scout row I1 counts 109 tables");
    let dir_set: BTreeSet<&str> = dir.iter().map(|s| s.as_str()).collect();
    let row_set: BTreeSet<&str> = rows.iter().copied().collect();
    assert_eq!(row_set.len(), rows.len(), "duplicate rows in the matrix");
    for missing in dir_set.difference(&row_set) {
        panic!("source table {missing} has no generated row");
    }
    for extra in row_set.difference(&dir_set) {
        panic!("row {extra} has no source table");
    }
}

// ============================================================================
// 2. Row <-> JSON field equality (independent Rust re-derivation).
// ============================================================================

/// VANILLA: every field of every row, re-derived here from the live JSON with
///   an independent Rust parse (the generator is Python; this is the
///   reproducibility cross-check required by AGENT_DEBRIEF §3).
/// EXPECT: for all 109 tables: `type == "minecraft:entity"`
///   (LootTable.java:42-43 + LootContextParamSets.java:51-53),
///   `random_sequence == "minecraft:" + path` (EntityType.java:522-524), the
///   pool count, and per pool: rolls kind/min/max, condition top kind,
///   flattened leaf kinds, chance numbers, entity targets, pool-level mods and
///   their constant set_count, and per entry: kind, name/value/items, weight,
///   condition + leaves, `set_count` kind/min/max (Mth.java:140-141 inclusive),
///   looting limit/kind/min/max, every modifier type in order, alternatives
///   children values + condition kinds + sheep colours, `expand`.
/// WHY: the behavioural tests cite these rows; a row that disagrees with the
///   source would silently poison every downstream expectation.
/// DETECTS: generator bugs, `unz/` data drift, wrong inclusivity assumptions,
///   missed fields (e.g. ghast's pool-level set_count, sheep child colours).
/// LIMITS: structural equality only — runtime semantics (when a condition
///   fires) are asserted by `edge_loot2_scenarios.rs` witnesses, not here.
#[test]
fn every_generated_row_matches_its_source_json() {
    let mut checked_pools = 0usize;
    let mut checked_entries = 0usize;
    for row in LOOT2_TABLES {
        let d = load(row.path);
        let what = format!("table {}", row.path);
        assert_eq!(
            d["type"].as_str(),
            Some("minecraft:entity"),
            "{what}: param set must be minecraft:entity"
        );
        let want_seq = format!("minecraft:{}", row.path);
        assert_eq!(
            d["random_sequence"].as_str(),
            Some(want_seq.as_str()),
            "{what}: random_sequence must be minecraft:<path> (EntityType.java:522-524)"
        );
        assert!(
            d.get("modifier").is_none(),
            "{what}: table-level modifier appeared (none exists in 26.3 data)"
        );
        let pools: &[Value] = match d["pools"].as_array() {
            Some(p) => p,
            None => &[],
        };
        assert_eq!(
            pools.len(),
            row.pools.len(),
            "{what}: pool count {} != row {}",
            pools.len(),
            row.pools.len()
        );
        for (pi, (p, rp)) in pools.iter().zip(row.pools).enumerate() {
            let what = format!("{what} pool{pi}");
            assert!(
                p.get("bonus_rolls").is_none(),
                "{what}: bonus_rolls appeared (none exists in 26.3 data)"
            );
            assert_eq!(
                p.get("modifier").is_some(),
                !rp.mods.is_empty(),
                "{what}: pool-level modifier presence disagrees with the row"
            );
            let (rolls_kind, rmin, rmax) = int_num(&p["rolls"], &format!("{what} rolls"));
            assert_eq!(rolls_kind, rp.rolls_kind, "{what}: rolls kind");
            assert_eq!(rmin as i32, rp.rolls_min, "{what}: rolls min");
            assert_eq!(rmax as i32, rp.rolls_max, "{what}: rolls max");
            // pool condition
            let (cond, leaf_list, nums, ents): (String, Vec<String>, Vec<f64>, Vec<String>) =
                match p.get("condition") {
                    None => (String::new(), Vec::new(), Vec::new(), Vec::new()),
                    Some(c) => {
                        let mut nums = Vec::new();
                        let mut ents = Vec::new();
                        cond_params(c, &mut nums, &mut ents);
                        (
                            strip(c["type"].as_str().expect("cond type")),
                            leaves(c),
                            nums,
                            ents,
                        )
                    }
                };
            assert_eq!(cond, rp.condition, "{what}: condition kind");
            assert_eq!(
                leaf_list.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
                rp.cond_leaves,
                "{what}: condition leaves"
            );
            assert_eq!(
                nums.len(),
                rp.cond_numbers.len(),
                "{what}: cond numbers count"
            );
            for (a, b) in nums.iter().zip(rp.cond_numbers) {
                assert_eq!(
                    *a, *b,
                    "{what}: cond number differs from the row (same JSON literal must parse identically)"
                );
            }
            assert_eq!(ents, rp.cond_entities, "{what}: cond entity targets");
            // pool-level modifier (ghast pool2: set_count 1) — `mods_of`
            // does the `.get("modifier")` itself (dict or array).
            let pmods = mods_of(p);
            assert_eq!(
                pmods
                    .iter()
                    .map(|m| strip(m["type"].as_str().unwrap()))
                    .collect::<Vec<_>>(),
                rp.mods,
                "{what}: pool modifier kinds"
            );
            if rp.mods.is_empty() {
                assert_eq!(rp.mod_count, -1, "{what}: mod_count sentinel");
            } else {
                let (kind, lo, hi) = int_num(&pmods[0]["count"], &format!("{what} pool mod"));
                assert_eq!(kind, "constant", "{what}: pool set_count must be constant");
                assert_eq!(lo, hi, "{what}: pool set_count constant");
                assert_eq!(lo as i32, rp.mod_count, "{what}: pool set_count value");
            }
            // entries
            let entries = p["entries"].as_array().expect("pool entries array");
            assert_eq!(entries.len(), rp.entries.len(), "{what}: entry count");
            for (ei, (e, re)) in entries.iter().zip(rp.entries).enumerate() {
                let ewhat = format!("{what} entry{ei}");
                let kind = strip(e["type"].as_str().expect("entry type"));
                assert_eq!(kind, re.kind, "{ewhat}: entry kind");
                assert!(
                    e.get("quality").is_none(),
                    "{ewhat}: quality appeared (defaults to 0, unused in 26.3 data)"
                );
                let weight = e.get("weight").and_then(Value::as_i64).unwrap_or(1);
                assert_eq!(weight as i32, re.weight, "{ewhat}: weight");
                let econd = e.get("condition");
                let (ekind, eleaves) = match econd {
                    None => (String::new(), Vec::new()),
                    Some(c) => (
                        strip(c["type"].as_str().expect("entry condition type")),
                        leaves(c),
                    ),
                };
                assert_eq!(ekind, re.condition, "{ewhat}: entry condition");
                assert_eq!(
                    eleaves.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
                    re.cond_leaves,
                    "{ewhat}: entry condition leaves"
                );
                let mods = mods_of(e);
                assert_eq!(
                    mods.iter()
                        .map(|m| strip(m["type"].as_str().unwrap()))
                        .collect::<Vec<_>>(),
                    re.mods,
                    "{ewhat}: modifier kinds"
                );
                // set_count + looting
                let mut count_seen = false;
                let mut loot_seen = false;
                for m in &mods {
                    let mt = strip(m["type"].as_str().unwrap());
                    if mt == "set_count" {
                        assert!(!count_seen, "{ewhat}: two set_count");
                        count_seen = true;
                        assert!(
                            m.get("add").is_none(),
                            "{ewhat}: set_count add=true (default false = SET)"
                        );
                        let (ck, cmin, cmax) = int_num(&m["count"], &format!("{ewhat} set_count"));
                        assert_eq!(ck, re.count_kind, "{ewhat}: count kind");
                        assert_eq!(cmin as i32, re.count_min, "{ewhat}: count min");
                        assert_eq!(cmax as i32, re.count_max, "{ewhat}: count max");
                    } else if mt == "enchanted_count_increase" {
                        assert!(!loot_seen, "{ewhat}: two looting modifiers");
                        loot_seen = true;
                        assert_eq!(
                            strip(m["enchantment"].as_str().expect("enchantment")),
                            "looting",
                            "{ewhat}: looting enchantment"
                        );
                        let limit = m.get("limit").and_then(Value::as_i64).unwrap_or(0);
                        assert_eq!(limit as i32, re.loot_limit, "{ewhat}: looting limit");
                        let (lk, lmin, lmax) = num(&m["count"], &format!("{ewhat} looting count"));
                        assert_eq!(lk, re.loot_kind, "{ewhat}: looting count kind");
                        assert!(
                            lmin == re.loot_min && lmax == re.loot_max,
                            "{ewhat}: looting count [{lmin},{lmax}] != row [{},{}]",
                            re.loot_min,
                            re.loot_max
                        );
                    }
                }
                assert_eq!(
                    count_seen,
                    !re.count_kind.is_empty(),
                    "{ewhat}: set_count presence"
                );
                assert_eq!(loot_seen, re.loot_limit != -1, "{ewhat}: looting presence");
                // kind-specific fields
                match re.kind {
                    "item" => {
                        assert_eq!(
                            strip(e["name"].as_str().expect("item name")),
                            re.name,
                            "{ewhat}: item name"
                        );
                    }
                    "empty" => assert!(e.get("name").is_none(), "{ewhat}: empty with a name"),
                    "loot_table" => {
                        let v = e["value"].as_str().expect("loot_table value");
                        assert_eq!(strip(v), re.name, "{ewhat}: nested table ref");
                        assert_eq!(
                            e.get("expand").and_then(Value::as_bool).unwrap_or(false),
                            re.expand,
                            "{ewhat}: expand"
                        );
                    }
                    "tag" => {
                        let items = e["items"].as_str().expect("tag items");
                        assert_eq!(items, re.items, "{ewhat}: tag ref");
                        assert!(items.starts_with('#'), "{ewhat}: tag ref must be a # tag");
                        assert_eq!(
                            e.get("expand").and_then(Value::as_bool).unwrap_or(false),
                            re.expand,
                            "{ewhat}: expand"
                        );
                    }
                    "alternatives" => {
                        let children = e["children"].as_array().expect("children");
                        assert_eq!(children.len(), re.alt_values.len(), "{ewhat}: child count");
                        for (ci, (ch, av)) in children.iter().zip(re.alt_values).enumerate() {
                            let cwhat = format!("{ewhat} child{ci}");
                            assert_eq!(
                                strip(ch["type"].as_str().expect("child type")),
                                "loot_table",
                                "{cwhat}: child kind"
                            );
                            assert_eq!(
                                strip(ch["value"].as_str().expect("child value")).as_str(),
                                *av,
                                "{cwhat}: child value"
                            );
                            let ck = match ch.get("condition") {
                                None => String::new(),
                                Some(c) => strip(c["type"].as_str().expect("child condition type")),
                            };
                            assert_eq!(ck, re.alt_cond_kinds[ci], "{cwhat}: cond kind");
                            // sheep colour component value, "" when absent.
                            // Nested `get`, NOT a JSON pointer: the token
                            // `minecraft:sheep/color` contains a `/`, which
                            // pointer syntax would require escaping as `~1`.
                            let color = ch
                                .get("condition")
                                .and_then(|c| c.get("predicate"))
                                .and_then(|p| p.get("minecraft:components"))
                                .and_then(|comp| comp.get("minecraft:sheep/color"))
                                .and_then(Value::as_str)
                                .map(strip)
                                .unwrap_or_default();
                            assert_eq!(color, re.alt_colors[ci], "{cwhat}: sheep colour");
                        }
                    }
                    other => panic!("{ewhat}: unhandled entry kind {other}"),
                }
                checked_entries += 1;
            }
            checked_pools += 1;
        }
    }
    assert_eq!(
        (checked_pools, checked_entries),
        (123, 144),
        "the derive script counted 123 pools / 144 entries over the 109 tables"
    );
}

// ============================================================================
// 3. Every type id used is registered in the 26.3 codecs.
// ============================================================================

/// VANILLA: the registry id lists below are copied from
///   `unz/net/minecraft/world/level/storage/loot/entries/LootPoolEntries.java:17-25`,
///   `.../predicates/LootItemConditionTypes.java:11-30`,
///   `.../functions/LootItemFunctions.java:45-86`,
///   `.../providers/number/ints/ContextIntProviderTypes.java:11-33`,
///   `.../providers/number/floats/ContextFloatProviderTypes.java:11-38`,
///   `.../parameters/LootContextParamSets.java` (the `"entity"` id at :51-53).
/// EXPECT: every entry kind, condition kind (top and leaf), modifier kind and
///   number-provider kind appearing in the 109 rows is in the matching
///   registry list, and every table's param set is `entity`.
/// WHY: a table referencing an id the 26.3 loader does not register could
///   never load — the data/code cross-reference is what makes the JSON a
///   behavioural oracle rather than inert text.
/// DETECTS: an `unz/` data refresh introducing an unknown id (the oracle would
///   be silently wrong), a typo in the rows, a registry rename.
/// LIMITS: membership only — the registry lists are frozen from the 26.3
///   sources cited; rerun the derive script + this test after any `unz/` swap.
#[test]
fn every_type_id_in_the_matrix_is_registered_in_26_3() {
    // LootPoolEntries.java:17-25 (empty, item, loot_table, dynamic, tag,
    // slots, alternatives, sequence, group).
    const ENTRY_KINDS: &[&str] = &[
        "empty",
        "item",
        "loot_table",
        "dynamic",
        "tag",
        "slots",
        "alternatives",
        "sequence",
        "group",
    ];
    // LootItemConditionTypes.java:11-30.
    const COND_KINDS: &[&str] = &[
        "inverted",
        "any_of",
        "all_of",
        "random_chance",
        "random_chance_with_enchanted_bonus",
        "entity_properties",
        "killed_by_player",
        "entity_scores",
        "match_block",
        "match_tool",
        "table_bonus",
        "survives_explosion",
        "damage_source_properties",
        "location_check",
        "weather_check",
        "time_check",
        "int_value_check",
        "float_value_check",
        "enchantment_active_check",
        "environment_attribute_check",
    ];
    // LootItemFunctions.java:45-86 (the ids the 109 tables actually use are a
    // subset; the full list keeps the guard honest against new ids).
    const MOD_KINDS: &[&str] = &[
        "set_count",
        "set_item",
        "enchant_with_levels",
        "enchant_randomly",
        "set_enchantments",
        "set_custom_data",
        "set_components",
        "furnace_smelt",
        "enchanted_count_increase",
        "set_damage",
        "set_attributes",
        "set_name",
        "exploration_map",
        "set_stew_effect",
        "copy_name",
        "set_contents",
        "modify_contents",
        "filtered",
        "limit_count",
        "apply_bonus",
        "set_loot_table",
        "explosion_decay",
        "set_lore",
        "fill_player_head",
        "copy_custom_data",
        "copy_state",
        "set_banner_pattern",
        "set_potion",
        "set_random_dyes",
        "set_random_potion",
        "set_instrument",
        "sequence",
        "copy_components",
        "set_fireworks",
        "set_firework_explosion",
        "set_book_cover",
        "set_written_book_pages",
        "set_writable_book_pages",
        "toggle_tooltips",
        "set_ominous_bottle_amplifier",
        "set_custom_model_data",
        "discard",
    ];
    // ContextIntProviderTypes.java:11-33 / ContextFloatProviderTypes.java:11-38
    // (shared ids; the union covers both registries).
    const NUM_KINDS: &[&str] = &[
        "abs",
        "avg",
        "binomial",
        "conditional",
        "constant",
        "cos",
        "sub",
        "ceil",
        "enchantment_level",
        "environment_attribute",
        "from_float",
        "from_int",
        "max",
        "min",
        "floor_mod",
        "floor_div",
        "floor",
        "mod",
        "div",
        "negate",
        "number_dispatcher",
        "pow",
        "mul",
        "score",
        "storage",
        "add",
        "weighted_list",
        "uniform",
        "length",
        "round",
        "sin",
        "sqrt",
        "truncate",
    ];
    let registered = |list: &'static [&'static str], id: &str, what: String| {
        assert!(
            list.contains(&id),
            "{what}: id {id:?} is not registered in the 26.3 codec registry"
        );
    };
    let mut pools_walked = 0usize;
    for row in LOOT2_TABLES {
        for p in row.pools {
            pools_walked += 1;
            if !p.condition.is_empty() {
                registered(
                    COND_KINDS,
                    p.condition,
                    format!("{} pool condition", row.path),
                );
            }
            for leaf in p.cond_leaves {
                registered(
                    COND_KINDS,
                    leaf,
                    format!("{} pool condition leaf", row.path),
                );
            }
            registered(
                NUM_KINDS,
                p.rolls_kind,
                format!("{} rolls provider", row.path),
            );
            for m in p.mods {
                registered(MOD_KINDS, m, format!("{} pool modifier", row.path));
            }
            for e in p.entries {
                registered(ENTRY_KINDS, e.kind, format!("{} entry", row.path));
                if !e.condition.is_empty() {
                    registered(
                        COND_KINDS,
                        e.condition,
                        format!("{} entry condition", row.path),
                    );
                }
                for leaf in e.cond_leaves {
                    registered(
                        COND_KINDS,
                        leaf,
                        format!("{} entry condition leaf", row.path),
                    );
                }
                if !e.count_kind.is_empty() {
                    registered(
                        NUM_KINDS,
                        e.count_kind,
                        format!("{} set_count provider", row.path),
                    );
                }
                if !e.loot_kind.is_empty() {
                    registered(
                        NUM_KINDS,
                        e.loot_kind,
                        format!("{} looting provider", row.path),
                    );
                }
                for m in e.mods {
                    registered(MOD_KINDS, m, format!("{} modifier", row.path));
                }
                for ck in e.alt_cond_kinds {
                    if !ck.is_empty() {
                        registered(
                            COND_KINDS,
                            ck,
                            format!("{} alternatives child condition", row.path),
                        );
                    }
                }
            }
        }
    }
    assert_eq!(pools_walked, 123, "walked pools");
}

// ============================================================================
// 4. random_sequence + sheep colour tables follow the registries.
// ============================================================================

/// VANILLA: `EntityType.Builder`'s default `lootTable` DependantName is
///   `ResourceKey.create(LOOT_TABLE, idx.identifier().withPrefix("entities/"))`
///   (`unz/net/minecraft/world/entity/EntityType.java:522-524`), and
///   `BuiltInLootTables.SHEEP` registers the 16 colour tables
///   `entities/sheep/<color>` over `ColorCollection.NAMES`
///   (`unz/net/minecraft/world/level/storage/loot/BuiltInLootTables.java:79-81`;
///   DyeColor order white..black, `world/item/DyeColor.java:33`).
/// EXPECT: every row's table path is `entities/<file>` and every source file's
///   `random_sequence` equals `minecraft:` + that path; the 16 `sheep/*` tables
///   are exactly the DyeColor NAMES list.
/// WHY: `random_sequence` seeds the table's RNG namespace
///   (`LootTable.java:44-46` + `:88-89`); a mismatch would mean the file is
///   not the table the EntityType resolves to.
/// DETECTS: a renamed/moved table, a sheep colour file added or dropped, a
///   wrong `random_sequence` in the data.
/// LIMITS: the sheep colour list is frozen from DyeColor.java:33 (26.3).
#[test]
fn random_sequence_and_sheep_colour_tables_follow_the_registries() {
    let sheep_expected = [
        "white",
        "orange",
        "magenta",
        "light_blue",
        "yellow",
        "lime",
        "pink",
        "gray",
        "light_gray",
        "cyan",
        "purple",
        "blue",
        "brown",
        "green",
        "red",
        "black",
    ];
    let mut sheep_seen: Vec<&str> = Vec::new();
    for row in LOOT2_TABLES {
        assert!(
            row.path.starts_with("entities/"),
            "{}: path outside entities/",
            row.path
        );
        let d = load(row.path);
        let want = format!("minecraft:{}", row.path);
        assert_eq!(
            d["random_sequence"].as_str(),
            Some(want.as_str()),
            "{}: random_sequence must be minecraft:{}",
            row.path,
            row.path
        );
        if let Some(color) = row.path.strip_prefix("entities/sheep/") {
            sheep_seen.push(color);
        }
    }
    sheep_seen.sort();
    let mut expected = sheep_expected.to_vec();
    expected.sort();
    assert_eq!(
        sheep_seen, expected,
        "the sheep colour tables must be exactly the 16 DyeColor NAMES"
    );
}

// ============================================================================
// 5. Numeric-provider semantics invariants.
// ============================================================================

/// VANILLA: uniform ints are inclusive (`util/Mth.java:140-141`
///   `nextInt(random, minInclusive, maxInclusive)`; degenerate
///   `min >= max` returns `min`); the looting addition is
///   `Math.round(level * U[min,max])` and can never be negative for
///   `min >= 0` (`EnchantedCountIncreaseFunction.java:79,81`); a `limit` caps
///   the stack (`:82-83`, `ItemStack.limitSize`); chances are probabilities in
///   [0,1] (`LootItemRandomChanceCondition.java:21-25` compares
///   `nextFloat() < probability`); entries with `weight <= 0` never drop
///   (`LootPool.java:69-74`).
/// EXPECT: across all rows: `rolls_min <= rolls_max` and `rolls_min >= 0`;
///   every `set_count` uniform/constant has `min <= max`; every looting
///   provider is uniform with `0 <= min <= max` and every `loot_limit >= 0`;
///   every `random_chance` chance and `random_chance_with_enchanted_bonus`
///   unenchanted/base/per_level number obeys its domain (chance in [0,1],
///   base/per_level >= 0); every weight >= 0; every pool has at least one
///   entry that could drop (weight > 0) — the `minecraft:empty` rows have
///   weight >= 1 but produce nothing by construction (asserted exactly in
///   `special_entries_and_modifiers_are_exact`).
/// WHY: these are the degeneracy guards that make the recorded ranges mean
///   what the Java code computes; e.g. a `min > max` set_count would silently
///   always yield `min` (Mth.java:141), not an error.
/// DETECTS: an inverted range, a negative looting multiplier, a chance > 1, a
///   zero-weight single-entry pool that could never roll.
/// LIMITS: data-level only; per-kill realised values are RNG (the scenario
///   witnesses assert bounds/bands, never single outcomes).
#[test]
fn numeric_provider_invariants_hold_for_every_row() {
    for row in LOOT2_TABLES {
        for (pi, p) in row.pools.iter().enumerate() {
            let what = format!("{} pool{pi}", row.path);
            assert!(p.rolls_min <= p.rolls_max, "{what}: rolls min > max");
            assert!(p.rolls_min >= 0, "{what}: negative rolls");
            assert!(
                p.entries.iter().any(|e| e.weight > 0),
                "{what}: no entry can ever drop (all weights 0)"
            );
            for (ei, e) in p.entries.iter().enumerate() {
                let ewhat = format!("{what} entry{ei}");
                assert!(e.weight >= 0, "{ewhat}: negative weight");
                if e.count_kind == "uniform" || e.count_kind == "constant" {
                    assert!(
                        e.count_min <= e.count_max,
                        "{ewhat}: set_count min {} > max {}",
                        e.count_min,
                        e.count_max
                    );
                }
                if e.loot_limit != -1 {
                    assert!(e.loot_limit >= 0, "{ewhat}: negative looting limit");
                    assert_eq!(e.loot_kind, "uniform", "{ewhat}: looting count not uniform");
                    assert!(
                        e.loot_min >= 0.0 && e.loot_min <= e.loot_max,
                        "{ewhat}: looting range [{}, {}] out of semantics",
                        e.loot_min,
                        e.loot_max
                    );
                }
            }
            // Chance-like numbers: exactly the two random_chance families.
            match p.condition {
                "random_chance" => {
                    assert_eq!(p.cond_numbers.len(), 1, "{what}: one chance");
                    assert!(
                        (0.0..=1.0).contains(&p.cond_numbers[0]),
                        "{what}: chance {} outside [0,1]",
                        p.cond_numbers[0]
                    );
                }
                "random_chance_with_enchanted_bonus" => {
                    assert_eq!(
                        p.cond_numbers.len(),
                        3,
                        "{what}: unenchanted+base+per_level"
                    );
                    assert!(
                        (0.0..=1.0).contains(&p.cond_numbers[0]),
                        "{what}: unenchanted_chance {} outside [0,1]",
                        p.cond_numbers[0]
                    );
                    assert!(p.cond_numbers[1] >= 0.0, "{what}: base < 0");
                    assert!(p.cond_numbers[2] >= 0.0, "{what}: per_level < 0");
                }
                _ => {}
            }
            // Nested families: every leaf number collected belongs to one of
            // the two families; re-walk the leaves to bound them.
            for leaf in p.cond_leaves {
                if *leaf == "random_chance" || *leaf == "random_chance_with_enchanted_bonus" {
                    for n in p.cond_numbers {
                        assert!(
                            n.is_finite() && *n >= 0.0,
                            "{what}: nested chance {n} out of domain"
                        );
                    }
                }
            }
        }
    }
}

// ============================================================================
// 6. Condition-family membership is exact (frozen oracle lists).
// ============================================================================

/// VANILLA: the families below are read out of the 109 JSONs
///   (`unz/data/minecraft/loot_table/entities/*.json`, pool `condition` and
///   nested `all_of`/`any_of`/`inverted` terms; entry-level `condition` too) —
///   regenerate with `edge_loot2_derive.py` after any `unz/` swap.
/// EXPECT: the row-derived families equal these EXACT lists:
///   - 30 tables with zero pools (drop nothing from the table: allay,
///     armadillo, armor_stand, axolotl, bat, bee, camel, creaking,
///     ender_dragon, endermite, fox, frog, giant, goat, happy_ghast,
///     illusioner, mannequin, ocelot, piglin, piglin_brute, player, silverfish,
///     sniffer, sulfur_cube, tadpole, vex, villager, wandering_trader, wither,
///     wolf);
///   - `killed_by_player` as the pool condition top level in 12 tables; as a
///     leaf (inside `all_of`) in 22 tables total;
///   - `random_chance` top-level pools: exactly cod, pufferfish, salmon,
///     tropical_fish (all chance 0.05, bone_meal);
///   - `random_chance_with_enchanted_bonus`: top-level shulker only; leaf in
///     11 tables total;
///   - `entity_properties` pool conditions: creeper (attacker), pillager
///     (this), slime (this); entry-level in zombie (vehicle) + the 16 sheep
///     alternatives children;
///   - `damage_source_properties`: top-level turtle pool1 (#is_lightning bowl);
///     leaf in ghast (all_of with killed_by_player).
/// WHY: these lists are the slice's condition-pool coverage map (scout row I1
///   "condition-pool variants"); an exact membership assertion turns any future
///   data drift into a named failure instead of a silent gap.
/// DETECTS: a condition added/removed/retyped in `unz/` without regenerating
///   the rows; a family mis-parsed by the generator (e.g. counting nested
///   leaves as top-level).
/// LIMITS: membership only — whether a condition FIRES at runtime is asserted
///   by the scenario witnesses (breeze gate pair, shulker band) for the
///   stock-reachable representatives; the rest stay data-covered.
#[test]
fn condition_family_membership_is_exact() {
    fn short(t: &str) -> &str {
        t.strip_prefix("entities/").unwrap()
    }

    let mut empty_tables: Vec<&str> = LOOT2_TABLES
        .iter()
        .filter(|t| t.pools.is_empty())
        .map(|t| short(t.path))
        .collect();
    let expected_empty: &[&str] = &[
        "allay",
        "armadillo",
        "armor_stand",
        "axolotl",
        "bat",
        "bee",
        "camel",
        "creaking",
        "ender_dragon",
        "endermite",
        "fox",
        "frog",
        "giant",
        "goat",
        "happy_ghast",
        "illusioner",
        "mannequin",
        "ocelot",
        "piglin",
        "piglin_brute",
        "player",
        "silverfish",
        "sniffer",
        "sulfur_cube",
        "tadpole",
        "vex",
        "villager",
        "wandering_trader",
        "wither",
        "wolf",
    ];
    empty_tables.sort();
    let mut want = expected_empty.to_vec();
    want.sort();
    assert_eq!(empty_tables, want, "the 30 zero-pool tables drifted");

    let top_kbp: Vec<&str> = LOOT2_TABLES
        .iter()
        .filter(|t| t.pools.iter().any(|p| p.condition == "killed_by_player"))
        .map(|t| short(t.path))
        .collect();
    assert_eq!(
        top_kbp,
        [
            "blaze",
            "bogged",
            "breeze",
            "cave_spider",
            "elder_guardian",
            "evoker",
            "parched",
            "phantom",
            "spider",
            "stray",
            "vindicator",
            "zombie_nautilus"
        ],
        "top-level killed_by_player tables (12)"
    );

    let mut leaf_kbp: Vec<&str> = LOOT2_TABLES
        .iter()
        .filter(|t| {
            t.pools
                .iter()
                .any(|p| p.cond_leaves.contains(&"killed_by_player"))
        })
        .map(|t| short(t.path))
        .collect();
    let mut expected_leaf_kbp = vec![
        "blaze",
        "bogged",
        "breeze",
        "cave_spider",
        "drowned",
        "elder_guardian",
        "evoker",
        "ghast",
        "guardian",
        "husk",
        "nautilus",
        "parched",
        "phantom",
        "rabbit",
        "spider",
        "stray",
        "vindicator",
        "wither_skeleton",
        "zombie",
        "zombie_nautilus",
        "zombie_villager",
        "zombified_piglin",
    ];
    expected_leaf_kbp.sort();
    leaf_kbp.sort();
    assert_eq!(
        leaf_kbp, expected_leaf_kbp,
        "killed_by_player leaf tables (22)"
    );

    let mut rc: Vec<&str> = LOOT2_TABLES
        .iter()
        .filter(|t| t.pools.iter().any(|p| p.condition == "random_chance"))
        .map(|t| short(t.path))
        .collect();
    rc.sort();
    assert_eq!(
        rc,
        ["cod", "pufferfish", "salmon", "tropical_fish"],
        "random_chance fish tables"
    );
    for t in LOOT2_TABLES
        .iter()
        .filter(|t| t.pools.iter().any(|p| p.condition == "random_chance"))
    {
        for p in t.pools {
            if p.condition == "random_chance" {
                assert_eq!(p.cond_numbers, &[0.05], "{}: fish chance is 0.05", t.path);
            }
        }
    }

    let rce_top: Vec<&str> = LOOT2_TABLES
        .iter()
        .filter(|t| {
            t.pools
                .iter()
                .any(|p| p.condition == "random_chance_with_enchanted_bonus")
        })
        .map(|t| short(t.path))
        .collect();
    assert_eq!(
        rce_top,
        ["shulker"],
        "shulker is the only top-level enchanted-bonus condition"
    );
    let shulker = LOOT2_TABLES
        .iter()
        .find(|t| t.path == "entities/shulker")
        .unwrap();
    assert_eq!(
        shulker.pools[0].cond_numbers,
        &[0.5, 0.5625, 0.0625],
        "shulker: unenchanted 0.5, Linear(0.5625, 0.0625) (LevelBasedValue.java:122-131)"
    );
    let mut rce_leaf: Vec<&str> = LOOT2_TABLES
        .iter()
        .filter(|t| {
            t.pools.iter().any(|p| {
                p.cond_leaves
                    .contains(&"random_chance_with_enchanted_bonus")
            })
        })
        .map(|t| short(t.path))
        .collect();
    let mut expected_rce_leaf = vec![
        "drowned",
        "elder_guardian",
        "guardian",
        "husk",
        "nautilus",
        "rabbit",
        "shulker",
        "wither_skeleton",
        "zombie",
        "zombie_villager",
        "zombified_piglin",
    ];
    expected_rce_leaf.sort();
    rce_leaf.sort();
    assert_eq!(
        rce_leaf, expected_rce_leaf,
        "enchanted-bonus leaf tables (11)"
    );

    let ep: Vec<(&str, &str)> = LOOT2_TABLES
        .iter()
        .flat_map(|t| {
            t.pools.iter().filter_map(move |p| {
                (p.condition == "entity_properties").then(|| {
                    (
                        t.path.strip_prefix("entities/").unwrap(),
                        p.cond_entities.first().copied().unwrap_or(""),
                    )
                })
            })
        })
        .collect();
    assert_eq!(
        ep,
        vec![
            ("creeper", "attacker"),
            ("pillager", "this"),
            ("slime", "this")
        ],
        "entity_properties pool conditions and their entity targets"
    );
    let dsp: Vec<&str> = LOOT2_TABLES
        .iter()
        .filter(|t| {
            t.pools
                .iter()
                .any(|p| p.condition == "damage_source_properties")
        })
        .map(|t| short(t.path))
        .collect();
    assert_eq!(
        dsp,
        ["turtle"],
        "turtle is the only top-level damage_source_properties pool"
    );
    let mut dsp_leaf: Vec<&str> = LOOT2_TABLES
        .iter()
        .filter(|t| {
            t.pools
                .iter()
                .any(|p| p.cond_leaves.contains(&"damage_source_properties"))
        })
        .map(|t| short(t.path))
        .collect();
    let mut expected_dsp = vec!["ghast", "turtle"];
    expected_dsp.sort();
    dsp_leaf.sort();
    assert_eq!(
        dsp_leaf, expected_dsp,
        "damage_source_properties leaf tables"
    );

    // The zombie entry-level vehicle condition + the 16 sheep children.
    let zombie = LOOT2_TABLES
        .iter()
        .find(|t| t.path == "entities/zombie")
        .unwrap();
    assert_eq!(
        zombie.pools[1].entries[0].condition, "entity_properties",
        "zombie pool1 entry: the zombie_horse vehicle condition"
    );
    let sheep = LOOT2_TABLES
        .iter()
        .find(|t| t.path == "entities/sheep")
        .unwrap();
    let alt = &sheep.pools[1].entries[0];
    assert_eq!(alt.kind, "alternatives");
    assert_eq!(alt.alt_values.len(), 16, "16 colour children");
    assert!(
        alt.alt_cond_kinds.iter().all(|k| *k == "entity_properties"),
        "every sheep child is gated by an entity_properties condition"
    );
    assert_eq!(
        alt.alt_colors,
        [
            "white",
            "orange",
            "magenta",
            "light_blue",
            "yellow",
            "lime",
            "pink",
            "gray",
            "light_gray",
            "cyan",
            "purple",
            "blue",
            "brown",
            "green",
            "red",
            "black"
        ],
        "sheep child colours in DyeColor order (DyeColor.java:33)"
    );
    for (v, c) in alt.alt_values.iter().zip(alt.alt_colors) {
        assert_eq!(
            *v,
            format!("entities/sheep/{c}"),
            "child {c} must reference its own colour table"
        );
    }
}

// ============================================================================
// 7. Special entries and modifiers are exact.
// ============================================================================

/// VANILLA: the one-off structures in the 109 tables
///   (`unz/data/minecraft/loot_table/entities/*.json`):
///   - `minecraft:empty` entries: elder_guardian pool1 idx2, pool4 idx0
///     (weight 4), guardian pool1 idx2 (`entries/EmptyLootItem.java` via
///     `LootPoolEntries.java:17`);
///   - `minecraft:tag` entry: creeper pool1 `#minecraft:creeper_drop_music_discs`
///     expand=true (`entries/TagEntry.java:22-24`; the tag itself lists the 12
///     classic discs, `unz/data/minecraft/tags/item/creeper_drop_music_discs.json`);
///   - nested `minecraft:loot_table` refs: elder_guardian pool3 + guardian
///     pool2 -> `minecraft:gameplay/fishing/fish` (fishing loot is the
///     `edge_fish2` slice's surface, NOT re-asserted here);
///   - looting `limit: 1` on the three tipped-arrow pools (bogged poison,
///     parched weakness, stray slowness — `EnchantedCountIncreaseFunction.java:82-83`
///     `limitSize`);
///   - `set_potion` ids: bogged=poison, parched=weakness, stray=slowness
///     (`functions/SetPotionFunction.java`, registered `LootItemFunctions.java:72`);
///   - `set_ominous_bottle_amplifier` uniform [0,4]: pillager pool0, gated by
///     `entity_properties this type_specific/raider is_captain`
///     (`functions/SetOminousBottleAmplifierFunction.java`,
///     `LootItemFunctions.java:84`);
///   - the ONLY uniform `rolls`: witch pool0 uniform [1,3]
///     (`LootPool.java:39-40` `rolls` provider);
///   - weighted multi-entry pools: elder_guardian pool1 [3,2,1] + pool4 [4,1],
///     guardian pool1 [2,2,1], polar_bear pool0 [3,1], witch pool0 [1,1,1,1,1,2]
///     (weighted selection `LootPool.java:84-99`).
/// EXPECT: each structure above appears exactly where listed and nowhere else.
/// WHY: these are the rows whose semantics differ from the plain
///   "one item + count range" shape; freezing them keeps the generator honest
///   about the schema's full 26.3 surface.
/// DETECTS: a silently dropped special entry, a moved weight, a new potion id.
/// LIMITS: nested-table and tag CONTENTS (the fishing fish table, the disc
///   list) belong to their own slices; only the references are pinned here.
#[test]
fn special_entries_and_modifiers_are_exact() {
    let empties: Vec<(&str, usize, usize, i32)> = {
        let mut v = Vec::new();
        for row in LOOT2_TABLES {
            for (pi, p) in row.pools.iter().enumerate() {
                for (ei, e) in p.entries.iter().enumerate() {
                    if e.kind == "empty" {
                        v.push((row.path, pi, ei, e.weight));
                    }
                }
            }
        }
        v
    };
    assert_eq!(
        empties,
        vec![
            ("entities/elder_guardian", 1, 2, 1),
            ("entities/elder_guardian", 4, 0, 4),
            ("entities/guardian", 1, 2, 1),
        ],
        "the three minecraft:empty entries"
    );

    let tags: Vec<(&str, &str, bool)> = {
        let mut v = Vec::new();
        for row in LOOT2_TABLES {
            for p in row.pools {
                for e in p.entries {
                    if e.kind == "tag" {
                        v.push((row.path, e.items, e.expand));
                    }
                }
            }
        }
        v
    };
    assert_eq!(
        tags,
        vec![(
            "entities/creeper",
            "#minecraft:creeper_drop_music_discs",
            true
        )],
        "the single tag entry (creeper music discs)"
    );

    let nested: Vec<(&str, &str)> = {
        let mut v = Vec::new();
        for row in LOOT2_TABLES {
            for p in row.pools {
                for e in p.entries {
                    if e.kind == "loot_table" {
                        v.push((row.path, e.name));
                    }
                }
            }
        }
        v
    };
    assert_eq!(
        nested,
        vec![
            ("entities/elder_guardian", "gameplay/fishing/fish"),
            ("entities/guardian", "gameplay/fishing/fish"),
        ],
        "the nested fishing-table references"
    );

    let limited: Vec<(&str, i32)> = {
        let mut v = Vec::new();
        for row in LOOT2_TABLES {
            for p in row.pools {
                for e in p.entries {
                    if e.loot_limit == 1 {
                        v.push((row.path, e.loot_limit));
                    }
                }
            }
        }
        v
    };
    assert_eq!(
        limited,
        vec![
            ("entities/bogged", 1),
            ("entities/parched", 1),
            ("entities/stray", 1),
        ],
        "limit:1 only on the three tipped-arrow pools"
    );

    let potions: Vec<(&str, &str)> = {
        let mut v = Vec::new();
        for row in LOOT2_TABLES {
            for p in row.pools {
                for e in p.entries {
                    if e.mods.contains(&"set_potion") {
                        v.push((row.path, e.name));
                    }
                }
            }
        }
        v.sort();
        v
    };
    assert_eq!(
        potions,
        vec![
            ("entities/bogged", "tipped_arrow"),
            ("entities/parched", "tipped_arrow"),
            ("entities/stray", "tipped_arrow"),
        ],
        "set_potion only on the three tipped arrows (ids pinned in the doc)"
    );
    // The exact potion ids, straight from the source JSON (the rows do not
    // carry modifier payloads beyond the type ids).
    for (path, want) in [
        ("entities/bogged", "poison"),
        ("entities/parched", "weakness"),
        ("entities/stray", "slowness"),
    ] {
        let d = load(path);
        let mut found = Vec::new();
        for p in d["pools"].as_array().unwrap() {
            for e in p["entries"].as_array().unwrap() {
                for m in mods_of(e) {
                    if strip(m["type"].as_str().unwrap()) == "set_potion" {
                        found.push((
                            strip(e["name"].as_str().unwrap()),
                            strip(m["id"].as_str().expect("set_potion id")),
                        ));
                    }
                }
            }
        }
        assert_eq!(
            found,
            vec![("tipped_arrow".to_string(), want.to_string())],
            "{path}: the set_potion entry"
        );
    }

    let ominous: Vec<&str> = LOOT2_TABLES
        .iter()
        .flat_map(|row| {
            row.pools.iter().flat_map(|p| {
                p.entries
                    .iter()
                    .filter(|e| e.mods.contains(&"set_ominous_bottle_amplifier"))
                    .map(|_| row.path)
            })
        })
        .collect();
    assert_eq!(
        ominous,
        vec!["entities/pillager"],
        "ominous bottle: pillager captains only"
    );

    let uniform_rolls: Vec<(&str, i32, i32)> = LOOT2_TABLES
        .iter()
        .flat_map(|row| {
            row.pools.iter().enumerate().filter_map(move |(pi, p)| {
                let _ = pi;
                (p.rolls_kind == "uniform").then(|| (row.path, p.rolls_min, p.rolls_max))
            })
        })
        .collect();
    assert_eq!(
        uniform_rolls,
        vec![("entities/witch", 1, 3)],
        "witch is the only uniform-rolls pool (1..=3, Mth.java:140-141 inclusive)"
    );

    let weights = |path: &str, pi: usize| -> Vec<i32> {
        LOOT2_TABLES.iter().find(|t| t.path == path).unwrap().pools[pi]
            .entries
            .iter()
            .map(|e| e.weight)
            .collect()
    };
    assert_eq!(weights("entities/elder_guardian", 1), vec![3, 2, 1]);
    assert_eq!(weights("entities/elder_guardian", 4), vec![4, 1]);
    assert_eq!(weights("entities/guardian", 1), vec![2, 2, 1]);
    assert_eq!(weights("entities/polar_bear", 0), vec![3, 1]);
    assert_eq!(weights("entities/witch", 0), vec![1, 1, 1, 1, 1, 2]);

    // The ghast pool-level set_count (the only pool modifier in the data).
    let ghast = LOOT2_TABLES
        .iter()
        .find(|t| t.path == "entities/ghast")
        .unwrap();
    assert_eq!(ghast.pools[2].mods, ["set_count"], "ghast pool2 modifier");
    assert_eq!(ghast.pools[2].mod_count, 1, "ghast pool2 set_count 1");
    assert_eq!(
        ghast.pools[2].cond_leaves,
        vec!["damage_source_properties", "killed_by_player"],
        "ghast pool2 is all_of[damage_source_properties, killed_by_player] (music_disc_tears)"
    );
    assert_eq!(ghast.pools[2].entries[0].name, "music_disc_tears");
    // slime's inverted frog condition (entry level).
    let slime = LOOT2_TABLES
        .iter()
        .find(|t| t.path == "entities/slime")
        .unwrap();
    // Convention (enforced for all 109 tables by the equivalence test):
    // `cond_leaves` holds LEAF condition type ids only — wrapper nodes
    // (`all_of`, `inverted`, ...) are excluded. The slime_ball entry is
    // gated `inverted[damage_source_properties(source_entity = frog)]`
    // (slime.json pool0 entry0: drops WITHOUT a frog kill); the wrapper is
    // source-JSON structure, not a leaf.
    assert_eq!(
        slime.pools[0].entries[0].cond_leaves,
        vec!["damage_source_properties"],
        "slime_ball entry gated inverted[damage_source_properties(frog)]"
    );
}

// ============================================================================
// 8. The six SmolMC-summonable species: exact oracle rows.
// ============================================================================

/// VANILLA: `unz/data/minecraft/loot_table/entities/{cow,pig,sheep,zombie,
///   skeleton,creeper}.json` — six of the species' tables whose kinds SmolMC can
///   `/summon` (21-kind roster `replication/mobs.rs:44-99` MobKind::from_name — the
///   slice scopes the six classic kinds; the hardcoded
///   drops at `replication/mobs.rs:140-180` are compared against these rows by
///   `edge_loot2_scenarios.rs` and the area doc's divergence table).
/// EXPECT (exact, from the JSON):
///   - cow: pool0 leather uniform [0,2] + looting[0,1] limit 0; pool1 beef
///     uniform [1,3] + furnace_smelt(any_of[this is_on_fire, direct_attacker
///     mainhand #minecraft:smelts_loot]) + looting[0,1];
///   - pig: pool0 porkchop uniform [1,3] + furnace_smelt + looting[0,1];
///   - sheep: pool0 mutton uniform [1,2] + furnace_smelt + looting[0,1];
///     pool1 the 16-colour alternatives (wool, UNGATED — not
///     killed_by_player);
///   - zombie: pool0 rotten_flesh uniform [0,2] + looting[0,1]; pool1 the
///     zombie_horse-vehicle entry; pool2 all_of[killed_by_player,
///     random_chance_with_enchanted_bonus(0.025, Linear(0.035, 0.01))] with
///     iron_ingot/carrot/potato(->smelt); pool3 all_of[killed_by_player,
///     entity_properties(this is_baby + vehicle chicken)] ->
///     music_disc_lava_chicken;
///   - skeleton: pool0 arrow uniform [0,2] + looting[0,1]; pool1 bone uniform
///     [0,2] + looting[0,1];
///   - creeper: pool0 gunpowder uniform [0,2] + looting[0,1]; pool1
///     entity_properties(attacker #minecraft:skeletons) -> tag
///     #creeper_drop_music_discs expand.
/// WHY: these exact rows are the oracle the behavioural divergence witnesses
///   cite (zombie/skeleton/creeper count lower bounds, looting application).
/// DETECTS: any drift in the six oracle tables; a wrong range that would
///   silently redefine what the scenario reds mean.
/// LIMITS: equipment drops (Mob.dropCustomDeathLoot, Mob.java:969-1006,
///   DropChances 0.085) are NOT part of these tables — they are covered by
///   `edge_spawn_nbt.rs::drop_chances_under_*` and not re-asserted here.
#[test]
fn the_six_smolmc_summonable_species_oracle_rows_are_exact() {
    let row = |path: &str| LOOT2_TABLES.iter().find(|t| t.path == path).unwrap();
    let entry = |path: &str, pi: usize, ei: usize| row(path).pools[pi].entries[ei];

    // cow
    assert_eq!(row("entities/cow").pools.len(), 2);
    assert_eq!(entry("entities/cow", 0, 0).name, "leather");
    assert_eq!(
        (
            entry("entities/cow", 0, 0).count_kind,
            entry("entities/cow", 0, 0).count_min,
            entry("entities/cow", 0, 0).count_max
        ),
        ("uniform", 0, 2)
    );
    assert_eq!(entry("entities/cow", 0, 0).loot_kind, "uniform");
    assert_eq!(
        (
            entry("entities/cow", 0, 0).loot_min,
            entry("entities/cow", 0, 0).loot_max
        ),
        (0.0, 1.0)
    );
    assert_eq!(entry("entities/cow", 1, 0).name, "beef");
    assert_eq!(
        (
            entry("entities/cow", 1, 0).count_min,
            entry("entities/cow", 1, 0).count_max
        ),
        (1, 3)
    );
    assert_eq!(
        entry("entities/cow", 1, 0).mods,
        ["set_count", "furnace_smelt", "enchanted_count_increase"],
        "cow beef carries the furnace_smelt branch"
    );

    // pig
    assert_eq!(row("entities/pig").pools.len(), 1);
    assert_eq!(entry("entities/pig", 0, 0).name, "porkchop");
    assert_eq!(
        (
            entry("entities/pig", 0, 0).count_min,
            entry("entities/pig", 0, 0).count_max
        ),
        (1, 3)
    );
    assert!(entry("entities/pig", 0, 0).mods.contains(&"furnace_smelt"));

    // sheep
    assert_eq!(row("entities/sheep").pools.len(), 2);
    assert_eq!(entry("entities/sheep", 0, 0).name, "mutton");
    assert_eq!(
        (
            entry("entities/sheep", 0, 0).count_min,
            entry("entities/sheep", 0, 0).count_max
        ),
        (1, 2)
    );
    assert!(
        entry("entities/sheep", 0, 0)
            .mods
            .contains(&"furnace_smelt")
    );
    assert_eq!(entry("entities/sheep", 1, 0).kind, "alternatives");
    assert_eq!(entry("entities/sheep", 1, 0).alt_values.len(), 16);
    // The wool pool is UNGATED (no pool condition): every unsheared sheep
    // drops its colour wool on any death.
    assert_eq!(row("entities/sheep").pools[1].condition, "");

    // zombie
    let zombie = row("entities/zombie");
    assert_eq!(zombie.pools.len(), 4);
    assert_eq!(entry("entities/zombie", 0, 0).name, "rotten_flesh");
    assert_eq!(
        (
            entry("entities/zombie", 0, 0).count_min,
            entry("entities/zombie", 0, 0).count_max
        ),
        (0, 2),
        "zombie rotten flesh floor is 0 — SmolMC's mobs.rs:173 (1 + rng[0]%2) never drops 0"
    );
    assert_eq!(zombie.pools[2].condition, "all_of");
    assert_eq!(
        zombie.pools[2].cond_numbers,
        &[0.025, 0.035, 0.01],
        "zombie rare: 2.5% unenchanted, Linear(0.035, 0.01) with looting"
    );
    let rare_names: Vec<&str> = zombie.pools[2].entries.iter().map(|e| e.name).collect();
    assert_eq!(rare_names, vec!["iron_ingot", "carrot", "potato"]);
    assert_eq!(
        zombie.pools[3].cond_leaves,
        vec!["killed_by_player", "entity_properties"]
    );
    assert_eq!(zombie.pools[3].entries[0].name, "music_disc_lava_chicken");
    assert_eq!(
        zombie.pools[1].entries[0].condition, "entity_properties",
        "zombie pool1: the zombie_horse vehicle entry condition"
    );

    // skeleton
    let skeleton = row("entities/skeleton");
    assert_eq!(skeleton.pools.len(), 2);
    assert_eq!(entry("entities/skeleton", 0, 0).name, "arrow");
    assert_eq!(entry("entities/skeleton", 1, 0).name, "bone");
    for pi in 0..2 {
        assert_eq!(
            (
                entry("entities/skeleton", pi, 0).count_min,
                entry("entities/skeleton", pi, 0).count_max
            ),
            (0, 2),
            "skeleton pool{pi} floor is 0 — SmolMC's mobs.rs:174 drops exactly 1 each"
        );
        assert_eq!(entry("entities/skeleton", pi, 0).loot_kind, "uniform");
    }

    // creeper
    let creeper = row("entities/creeper");
    assert_eq!(creeper.pools.len(), 2);
    assert_eq!(entry("entities/creeper", 0, 0).name, "gunpowder");
    assert_eq!(
        (
            entry("entities/creeper", 0, 0).count_min,
            entry("entities/creeper", 0, 0).count_max
        ),
        (0, 2),
        "creeper gunpowder floor is 0 — SmolMC's mobs.rs:175 drops exactly 1"
    );
    assert_eq!(creeper.pools[1].condition, "entity_properties");
    assert_eq!(creeper.pools[1].cond_entities, ["attacker"]);
    assert_eq!(creeper.pools[1].entries[0].kind, "tag");
    assert_eq!(
        creeper.pools[1].entries[0].items,
        "#minecraft:creeper_drop_music_discs"
    );
}
