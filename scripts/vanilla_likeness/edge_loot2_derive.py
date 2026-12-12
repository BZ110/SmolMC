#!/usr/bin/env python3
"""edge_loot2 derive: entity loot-table oracle matrix from unz/ (MC 26.3).

Reads every `unz/data/minecraft/loot_table/entities/**/*.json` file and emits
`crates/sessions/src/vanilla_likeness/entities/edge_loot2_rows.rs` — one row
per table with the fields the matrix tests re-verify at runtime against the
live JSON (path, random_sequence, param set, pools, rolls, pool condition,
entries, set_count ranges, looting, other modifiers, alternatives children,
tag references).

Schema facts encoded here (all verified against unz/net/minecraft):
- LootTable.DIRECT_CODEC: `type` = LootContextParamSets id
  (world/level/storage/loot/LootTable.java:40-53; "entity" registered at
  world/level/storage/loot/parameters/LootContextParamSets.java:51-53),
  `random_sequence` optional (:44-46), `pools` optional default [] (:46-48),
  table-level `modifier` optional (:48-51).
- LootPool.CODEC: `entries` required list, `condition` optional singular,
  `modifier` optional singular, `rolls` required, `bonus_rolls` optional
  (world/level/storage/loot/LootPool.java:32-44).
- Entry common fields: `weight` default 1, `quality` default 0, `condition`
  optional, `modifier` optional (UniformContainerBase.java:35-43);
  LootItem `name` (LootItem.java:17-21); NestedLootTable `value`
  (NestedLootTable.java:19-21); TagEntry `items` + `expand` (TagEntry.java:22-24).
- set_count: `count` provider, `add` default false
  (SetItemCountFunction.java:18-24,45-51); uniform ints are INCLUSIVE both
  ends (providers/number/ints/UniformGenerator.java:19-21 ->
  util/Mth.java:140-141 `nextInt(random, minInclusive, maxInclusive)`).
- enchanted_count_increase: `enchantment`, `count` float provider, optional
  `limit` default 0 = NO_LIMIT (EnchantedCountIncreaseFunction.java:27-35,
  :64-88: addition = round(level * count.getFloat), grow, limitSize when
  limit > 0).
- random_chance_with_enchanted_bonus: `unenchanted_chance`,
  `enchanted_chance` (LevelBasedValue), `enchantment`
  (LootItemRandomChanceWithEnchantedBonusCondition.java:19-23,35-49);
  Linear value = base + per_level_above_first * (level - 1)
  (world/item/enchantment/LevelBasedValue.java:122-131).
- EntityType default loot table = "entities/" + registry path
  (world/entity/EntityType.java:522-524), sheep colours registered as
  "entities/sheep/<color>" (world/level/storage/loot/BuiltInLootTables.java:79-81).

Do not hand-edit the emitted file; rerun this script instead.
"""

import json
import os
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
SRC = os.path.join(ROOT, "unz", "data", "minecraft", "loot_table", "entities")
OUT = os.path.join(
    ROOT,
    "crates",
    "sessions",
    "src",
    "vanilla_likeness",
    "entities",
    "edge_loot2_rows.rs",
)

PREFIX = "minecraft:"


def strip(v):
    return v[len(PREFIX):] if isinstance(v, str) and v.startswith(PREFIX) else v


def die(msg):
    print(f"edge_loot2_derive: {msg}", file=sys.stderr)
    sys.exit(1)


def num_provider(v, what):
    """Return (kind, min, max) for an int/float number provider node."""
    if isinstance(v, (int, float)) and not isinstance(v, bool):
        return ("constant", v, v)
    if not isinstance(v, dict):
        die(f"{what}: provider is neither a number nor an object: {v!r}")
    t = strip(v.get("type", ""))
    if t == "uniform":
        return ("uniform", v["min"], v["max"])
    die(f"{what}: unsupported number provider type {t!r}")


def int_range(v, what):
    kind, lo, hi = num_provider(v, what)
    if not isinstance(lo, int) or not isinstance(hi, int):
        die(f"{what}: int provider with non-int bounds {lo!r}/{hi!r}")
    if lo > hi:
        die(f"{what}: uniform min {lo} > max {hi}")
    return kind, int(lo), int(hi)


def float_range(v, what):
    kind, lo, hi = num_provider(v, what)
    if kind == "uniform":
        return kind, float(lo), float(hi)
    return kind, float(lo), float(hi)


def cond_leaves(c):
    """Flatten a condition tree into its leaf condition type ids."""
    if not isinstance(c, dict):
        die(f"condition is not an object: {c!r}")
    t = strip(c.get("type", ""))
    out = []
    for key in ("terms", "term"):
        if key in c:
            terms = c[key]
            if not isinstance(terms, list):
                terms = [terms]
            for term in terms:
                out.extend(cond_leaves(term)[1])
    if not out:
        out.append(t)
    return t, out


def cond_numbers(c, acc, entities):
    """Collect (in stable document order) the chance-like numbers and the
    entity targets of a condition tree."""
    if not isinstance(c, dict):
        return
    t = strip(c.get("type", ""))
    if t == "random_chance":
        kind, v, _ = float_range(c["chance"], "random_chance.chance")
        if kind != "constant":
            die(f"random_chance.chance is not constant: {c['chance']!r}")
        acc.append(float(v))
    elif t == "random_chance_with_enchanted_bonus":
        acc.append(float(c["unenchanted_chance"]))
        eb = c.get("enchanted_chance")
        if isinstance(eb, dict) and strip(eb.get("type", "")) == "linear":
            acc.append(float(eb["base"]))
            acc.append(float(eb["per_level_above_first"]))
        elif eb is not None:
            die(f"enchanted_chance is not linear: {eb!r}")
    if t == "entity_properties":
        entities.append(str(c.get("entity", "")))
    for key in ("terms", "term"):
        if key in c:
            terms = c[key]
            if not isinstance(terms, list):
                terms = [terms]
            for term in terms:
                cond_numbers(term, acc, entities)


def sheep_color_of(chcond):
    """The `minecraft:sheep/color` component value of an alternatives-child
    condition ("" when the child has none). sheep.json's 16 children pair each
    colour with its `entities/sheep/<colour>` table."""
    if not isinstance(chcond, dict):
        return ""
    pred = chcond.get("predicate")
    if not isinstance(pred, dict):
        return ""
    comps = pred.get("minecraft:components")
    if not isinstance(comps, dict):
        return ""
    v = comps.get("minecraft:sheep/color")
    return strip(v) if isinstance(v, str) else ""


def rust_str(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def f64lit(v):
    s = repr(float(v))
    if "." not in s and "e" not in s and "inf" not in s:
        s += ".0"
    return s


def main():
    if not os.path.isdir(SRC):
        die(f"source directory missing: {SRC}")
    files = []
    for dirpath, _dirnames, filenames in os.walk(SRC):
        for fn in filenames:
            if fn.endswith(".json"):
                full = os.path.join(dirpath, fn)
                rel = os.path.relpath(full, SRC)
                files.append((rel, full))
    files.sort()
    if len(files) != 109:
        die(f"expected 109 entity loot tables, found {len(files)}")

    tables = []
    for rel, full in files:
        with open(full) as fh:
            d = json.load(fh)
        path = "entities/" + rel[: -len(".json")]
        if "modifier" in d:
            die(f"{rel}: unexpected table-level modifier")
        pset = strip(d.get("type", ""))
        if pset != "entity":
            die(f"{rel}: param set is {pset!r}, expected 'entity'")
        seq = d.get("random_sequence")
        if seq != PREFIX + path:
            die(f"{rel}: random_sequence {seq!r} != {PREFIX + path!r}")
        pool_rows = []
        for pi, p in enumerate(d.get("pools", [])):
            if "bonus_rolls" in p:
                die(f"{rel} pool{pi}: unexpected bonus_rolls")
            pmods = p.get("modifier", [])
            if isinstance(pmods, dict):
                pmods = [pmods]
            pmod_kinds = [strip(m.get("type", "")) for m in pmods]
            pmod_count = -1
            for m in pmods:
                mt = strip(m.get("type", ""))
                if mt != "set_count":
                    die(f"{rel} pool{pi}: pool-level modifier {mt!r} is not set_count")
                kind, lo, hi = int_range(m["count"], f"{rel} pool{pi} pool modifier set_count")
                if kind != "constant" or lo != hi:
                    die(f"{rel} pool{pi}: pool set_count is not constant")
                pmod_count = lo
            rolls_kind, rmin, rmax = int_range(p["rolls"], f"{rel} pool{pi} rolls")
            if rmin < 0:
                die(f"{rel} pool{pi}: negative rolls min {rmin}")
            cond = p.get("condition")
            if cond is None:
                cond_kind, cond_leaves_, nums, ents = "", [], [], []
            else:
                cond_kind, cond_leaves_ = cond_leaves(cond)
                nums, ents = [], []
                cond_numbers(cond, nums, ents)
            entry_rows = []
            for ei, e in enumerate(p.get("entries", [])):
                kind = strip(e.get("type", ""))
                weight = e.get("weight", 1)
                if not isinstance(weight, int) or weight < 0:
                    die(f"{rel} pool{pi} entry{ei}: bad weight {weight!r}")
                if "quality" in e:
                    die(f"{rel} pool{pi} entry{ei}: unexpected quality field")
                if kind == "item":
                    name = strip(e.get("name", ""))
                    if not name:
                        die(f"{rel} pool{pi} entry{ei}: item without name")
                elif kind == "empty":
                    name = ""
                elif kind == "loot_table":
                    name = e.get("value", "")
                    if isinstance(name, list):
                        die(f"{rel} pool{pi} entry{ei}: list-valued loot_table ref")
                    name = strip(name)
                elif kind == "tag":
                    name = ""
                elif kind == "alternatives":
                    name = ""
                else:
                    die(f"{rel} pool{pi} entry{ei}: entry kind {kind!r}")
                econd = e.get("condition")
                if econd is None:
                    econd_kind, econd_leaves_ = "", []
                else:
                    econd_kind, econd_leaves_ = cond_leaves(econd)
                mods = e.get("modifier", [])
                if isinstance(mods, dict):
                    mods = [mods]
                mod_kinds = [strip(m.get("type", "")) for m in mods]
                count_kind, count_min, count_max = "", -1, -1
                loot_limit = -1
                loot_kind, loot_min, loot_max = "", 0.0, 0.0
                loot_ench = ""
                for m in mods:
                    mt = strip(m.get("type", ""))
                    if mt == "set_count":
                        if count_kind:
                            die(f"{rel} pool{pi} entry{ei}: two set_count modifiers")
                        count_kind, count_min, count_max = int_range(
                            m["count"], f"{rel} pool{pi} entry{ei} set_count"
                        )
                        if m.get("add", False):
                            die(f"{rel} pool{pi} entry{ei}: set_count add=true")
                    elif mt == "enchanted_count_increase":
                        if loot_limit != -1:
                            die(f"{rel} pool{pi} entry{ei}: two looting modifiers")
                        loot_ench = strip(m.get("enchantment", ""))
                        if loot_ench != "looting":
                            die(f"{rel} pool{pi} entry{ei}: looting enchantment {loot_ench!r}")
                        loot_limit = int(m.get("limit", 0))
                        loot_kind, loot_min, loot_max = float_range(
                            m["count"], f"{rel} pool{pi} entry{ei} looting count"
                        )
                alt_values = []
                alt_cond_kinds = []
                alt_colors = []
                if kind == "alternatives":
                    for ch in e.get("children", []):
                        if strip(ch.get("type", "")) != "loot_table":
                            die(f"{rel} pool{pi} entry{ei}: alternatives child {ch.get('type')!r}")
                        alt_values.append(strip(ch.get("value", "")))
                        chcond = ch.get("condition")
                        if chcond is None:
                            alt_cond_kinds.append("")
                        else:
                            alt_cond_kinds.append(strip(chcond.get("type", "")))
                        # sheep colour mapping: the components predicate value
                        color = sheep_color_of(chcond)
                        if alt_values[-1].startswith("entities/sheep/"):
                            want = alt_values[-1][len("entities/sheep/"):]
                            if color != want:
                                die(f"{rel} pool{pi} entry{ei}: alternatives child colour {color!r} != table {want!r}")
                        alt_colors.append(color)
                if kind == "tag" and not e.get("items"):
                    die(f"{rel} pool{pi} entry{ei}: tag entry without items")
                entry_rows.append(
                    dict(
                        kind=kind,
                        name=name,
                        weight=weight,
                        condition=econd_kind,
                        cond_leaves=econd_leaves_,
                        count_kind=count_kind,
                        count_min=count_min,
                        count_max=count_max,
                        loot_limit=loot_limit,
                        loot_kind=loot_kind,
                        loot_min=loot_min,
                        loot_max=loot_max,
                        mods=mod_kinds,
                        alt_values=alt_values,
                        alt_cond_kinds=alt_cond_kinds,
                        alt_colors=alt_colors,
                        expand=bool(e.get("expand", False)),
                        items=strip(e.get("items", "")) if kind == "tag" else "",
                    )
                )
            pool_rows.append(
                dict(
                    rolls_kind=rolls_kind,
                    rolls_min=rmin,
                    rolls_max=rmax,
                    condition=cond_kind,
                    cond_leaves=cond_leaves_,
                    cond_numbers=nums,
                    cond_entities=ents,
                    mods=pmod_kinds,
                    mod_count=pmod_count,
                    entries=entry_rows,
                )
            )
        tables.append(dict(path=path, pools=pool_rows))

    out = []
    out.append("// @generated by scripts/vanilla_likeness/edge_loot2_derive.py from unz/ (MC 26.3).")
    out.append("// Source: every unz/data/minecraft/loot_table/entities/**/*.json file (109 tables).")
    out.append("// Schema semantics: LootTable.java:40-53, LootPool.java:32-44, UniformContainerBase.java:35-43,")
    out.append("// SetItemCountFunction.java:16-48 (+ Mth.java:140-141 inclusive uniform ints),")
    out.append("// EnchantedCountIncreaseFunction.java:26-84, LevelBasedValue.java:122-131,")
    out.append("// EntityType.java:522-524 (default loot table = entities/<registry path>).")
    out.append("// Do not hand-edit; rerun the derive script instead.")
    out.append("")
    out.append("/// One `minecraft:item`/`empty`/`loot_table`/`tag`/`alternatives` pool entry.")
    out.append("#[derive(Debug, Clone, Copy, PartialEq)]")
    out.append("pub struct Loot2EntryRow {")
    out.append("    /// Entry type id without the `minecraft:` prefix (LootPoolEntries.java:17-25).")
    out.append("    pub kind: &'static str,")
    out.append("    /// `name` (item id) or the tag/loot-table reference text; \"\" for empty/alternatives.")
    out.append("    pub name: &'static str,")
    out.append("    /// `weight` field, default 1 (UniformContainerBase.java:36-37).")
    out.append("    pub weight: i32,")
    out.append("    /// Entry-level `condition` top type id, \"\" when absent.")
    out.append("    pub condition: &'static str,")
    out.append("    /// Leaf condition type ids of the entry condition (flattened through terms).")
    out.append("    pub cond_leaves: &'static [&'static str],")
    out.append("    /// `set_count` provider kind: \"\" (absent), \"constant\" or \"uniform\".")
    out.append("    pub count_kind: &'static str,")
    out.append("    /// `set_count` min (inclusive; -1 when count_kind is \"\").")
    out.append("    pub count_min: i32,")
    out.append("    /// `set_count` max (inclusive; -1 when count_kind is \"\").")
    out.append("    pub count_max: i32,")
    out.append("    /// `enchanted_count_increase` limit; -1 absent, 0 = NO_LIMIT")
    out.append("    /// (EnchantedCountIncreaseFunction.java:26).")
    out.append("    pub loot_limit: i32,")
    out.append("    /// Looting `count` provider kind (\"\" when no looting modifier).")
    out.append("    pub loot_kind: &'static str,")
    out.append("    /// Looting `count` provider min (float).")
    out.append("    pub loot_min: f64,")
    out.append("    /// Looting `count` provider max (float).")
    out.append("    pub loot_max: f64,")
    out.append("    /// Every modifier type id of the entry, in document order.")
    out.append("    pub mods: &'static [&'static str],")
    out.append("    /// `alternatives` children: their `value` loot-table references in order.")
    out.append("    pub alt_values: &'static [&'static str],")
    out.append("    /// `alternatives` children: their condition top type ids in order (\"\" = none).")
    out.append("    pub alt_cond_kinds: &'static [&'static str],")
    out.append("    /// `alternatives` children: their `minecraft:sheep/color` component values")
    out.append("    /// in order (\"\" when the child condition carries none).")
    out.append("    pub alt_colors: &'static [&'static str],")
    out.append("    /// `expand` field (tag / loot_table entries).")
    out.append("    pub expand: bool,")
    out.append("    /// `items` tag reference of a `minecraft:tag` entry.")
    out.append("    pub items: &'static str,")
    out.append("}")
    out.append("")
    out.append("/// One `pools[]` element (LootPool.java:32-44).")
    out.append("#[derive(Debug, Clone, Copy, PartialEq)]")
    out.append("pub struct Loot2PoolRow {")
    out.append("    /// `rolls` provider kind: \"constant\" or \"uniform\".")
    out.append("    pub rolls_kind: &'static str,")
    out.append("    /// `rolls` min (inclusive; equal to max for a constant).")
    out.append("    pub rolls_min: i32,")
    out.append("    /// `rolls` max (inclusive).")
    out.append("    pub rolls_max: i32,")
    out.append("    /// Pool `condition` top type id, \"\" when absent.")
    out.append("    pub condition: &'static str,")
    out.append("    /// Leaf condition type ids of the pool condition (flattened).")
    out.append("    pub cond_leaves: &'static [&'static str],")
    out.append("    /// Chance-like numbers in stable order: random_chance -> [chance];")
    out.append("    /// random_chance_with_enchanted_bonus -> [unenchanted, base, per_level].")
    out.append("    pub cond_numbers: &'static [f64],")
    out.append("    /// `entity` targets of every entity_properties leaf, in order.")
    out.append("    pub cond_entities: &'static [&'static str],")
    out.append("    /// Pool-level `modifier` type ids (LootPool.java:37-38); empty when absent.")
    out.append("    pub mods: &'static [&'static str],")
    out.append("    /// The pool-level `set_count` constant when `mods` holds one; -1 otherwise.")
    out.append("    pub mod_count: i32,")
    out.append("    pub entries: &'static [Loot2EntryRow],")
    out.append("}")
    out.append("")
    out.append("/// One entity loot table file (LootTable.java:40-53).")
    out.append("#[derive(Debug, Clone, Copy, PartialEq)]")
    out.append("pub struct Loot2TableRow {")
    out.append("    /// Path under `loot_table/` without `.json`, e.g. `entities/cow`.")
    out.append("    pub path: &'static str,")
    out.append("    pub pools: &'static [Loot2PoolRow],")
    out.append("}")
    out.append("")
    out.append("/// All 109 `loot_table/entities` tables, sorted by path.")
    out.append("pub const LOOT2_TABLES: &[Loot2TableRow] = &[")
    for t in tables:
        out.append("    Loot2TableRow {")
        out.append(f"        path: {rust_str(t['path'])},")
        out.append("        pools: &[")
        for p in t["pools"]:
            out.append("            Loot2PoolRow {")
            out.append(f"                rolls_kind: {rust_str(p['rolls_kind'])},")
            out.append(f"                rolls_min: {p['rolls_min']},")
            out.append(f"                rolls_max: {p['rolls_max']},")
            out.append(f"                condition: {rust_str(p['condition'])},")
            out.append(f"                cond_leaves: &[{', '.join(rust_str(x) for x in p['cond_leaves'])}],")
            nums = ", ".join(f64lit(x) for x in p["cond_numbers"])
            out.append(f"                cond_numbers: &[{nums}],")
            out.append(f"                cond_entities: &[{', '.join(rust_str(x) for x in p['cond_entities'])}],")
            out.append(f"                mods: &[{', '.join(rust_str(x) for x in p['mods'])}],")
            out.append(f"                mod_count: {p['mod_count']},")
            out.append("                entries: &[")
            for e in p["entries"]:
                out.append("                    Loot2EntryRow {")
                out.append(f"                        kind: {rust_str(e['kind'])},")
                out.append(f"                        name: {rust_str(e['name'])},")
                out.append(f"                        weight: {e['weight']},")
                out.append(f"                        condition: {rust_str(e['condition'])},")
                out.append(f"                        cond_leaves: &[{', '.join(rust_str(x) for x in e['cond_leaves'])}],")
                out.append(f"                        count_kind: {rust_str(e['count_kind'])},")
                out.append(f"                        count_min: {e['count_min']},")
                out.append(f"                        count_max: {e['count_max']},")
                out.append(f"                        loot_limit: {e['loot_limit']},")
                out.append(f"                        loot_kind: {rust_str(e['loot_kind'])},")
                out.append(f"                        loot_min: {f64lit(e['loot_min'])},")
                out.append(f"                        loot_max: {f64lit(e['loot_max'])},")
                out.append(f"                        mods: &[{', '.join(rust_str(x) for x in e['mods'])}],")
                out.append(f"                        alt_values: &[{', '.join(rust_str(x) for x in e['alt_values'])}],")
                out.append(f"                        alt_cond_kinds: &[{', '.join(rust_str(x) for x in e['alt_cond_kinds'])}],")
                out.append(f"                        alt_colors: &[{', '.join(rust_str(x) for x in e['alt_colors'])}],")
                out.append(f"                        expand: {'true' if e['expand'] else 'false'},")
                out.append(f"                        items: {rust_str(e['items'])},")
                out.append("                    },")
            out.append("                ],")
            out.append("            },")
        out.append("        ],")
        out.append("    },")
    out.append("];")
    out.append("")
    out.append(f"/// The 109 generated tables (drift guard: the matrix test recounts the source dir).")
    out.append("pub const LOOT2_TABLE_COUNT: usize = 109;")
    out.append("")

    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w") as fh:
        fh.write("\n".join(out))
    n_pools = sum(len(t["pools"]) for t in tables)
    n_entries = sum(len(p["entries"]) for t in tables for p in t["pools"])
    print(
        f"wrote {os.path.relpath(OUT, ROOT)}: {len(tables)} tables, "
        f"{n_pools} pools, {n_entries} entries"
    )


if __name__ == "__main__":
    main()
