#!/usr/bin/env python3
"""Derive the crafting/smelting/fuel case tables for the vanilla-likeness
`crafting` area from vanilla 26.3 data only.

Inputs (read-only):
  unz/data/minecraft/recipe/*.json        recipes
  unz/data/minecraft/tags/item/*.json     item tags (tag ingredients)
  unz/data/minecraft/context_int_provider/cooking/*.json   fuel burn times
  unz/net/minecraft/world/item/Items.java craftRemainder / stacksTo /
                                          durability / cookingFuel
  unz/net/minecraft/references/{ItemIds,BlockItemIds}.java  item IDs
  crates/sessions/src/vanilla_likeness/generated/ids.rs     item registry
                                          (itself generated from the vanilla
                                          data generator by derive.py)
Output: crates/sessions/src/vanilla_likeness/crafting/generated_recipes.rs

Every expectation emitted here is a direct transcription of the data above;
no SmolMC code or data is read. Matching semantics re-implemented here (only
to detect inputs that vanilla would resolve ambiguously, which are then
skipped and listed) follow world/item/crafting/ShapedRecipePattern.java
(`shrink`, `matches` with xFlip), CraftingInput.ofPositioned (trim to the
bounding box), ShapelessRecipe.matches (ingredient count + bipartite
assignment) and TransmuteRecipe.matches.
"""
import argparse, json, re, sys
from pathlib import Path

p = argparse.ArgumentParser()
p.add_argument("--unz", type=Path, default=Path("unz"))
p.add_argument("--ids", type=Path, default=Path("crates/sessions/src/vanilla_likeness/generated/ids.rs"))
p.add_argument("--out", type=Path, default=Path("crates/sessions/src/vanilla_likeness/crafting/generated_recipes.rs"))
p.add_argument("--report", type=Path, default=None, help="optional JSON summary of skipped cases")
a = p.parse_args()

DATA = a.unz / "data/minecraft"
SRC = a.unz / "net/minecraft"

# ---- vanilla item registry (ids.rs ITEMS, from registries.json) ----------
ids = a.ids.read_text()
ITEMS = re.findall(r'"([^"]+)"', re.search(r"pub static ITEMS: &\[&str\] = &\[(.*?)\];", ids, re.S).group(1))
ITEM_SET = set(ITEMS)

def strip(n):
    return n.split(":", 1)[1] if ":" in n else n

# ---- Items.java facts -------------------------------------------------------
def id_table(path, block):
    t = {}
    for m in re.finditer(r"public static final [\w<>]+ (\w+) = (?:\w+\.)?create\(\"([^\"]+)\"(?:,\s*\"([^\"]+)\")?\)", path.read_text()):
        t[m.group(1)] = m.group(3) if (block and m.group(3)) else m.group(2)
    return t
ITEM_IDS = id_table(SRC / "references/ItemIds.java", False)
BLOCK_ITEM_IDS = id_table(SRC / "references/BlockItemIds.java", True)
items_java = (SRC / "world/item/Items.java").read_text()
const_to_item = {}
remainder = {}      # item -> remainder item  (Item.Properties.craftRemainder)
max_stack = {}      # item -> max stack size when not 64 (stacksTo / durability)
fuel_key = {}       # item -> cooking provider key (Item.Properties.cookingFuel)
DURABLE = re.compile(r"\.(durability|sword|pickaxe|axe|shovel|hoe|spear|humanoidArmor|wolfArmor|horseArmor|nautilusArmor)\(")
for chunk in items_java.split("public static final Item ")[1:]:
    stmt = chunk.split("\n    public static final", 1)[0].split("\n    private static", 1)[0].split("\n    public static ", 1)[0]
    const = re.match(r"(\w+)", stmt).group(1)
    k = re.search(r"\b(ItemIds|BlockItemIds)\.(\w+)", stmt)
    if not k:
        continue
    name = (ITEM_IDS if k.group(1) == "ItemIds" else BLOCK_ITEM_IDS).get(k.group(2))
    if name is None or name not in ITEM_SET:
        continue
    const_to_item[const] = name
    r = re.search(r"craftRemainder\(Items\.(\w+)\)", stmt)
    if r:
        remainder[name] = r.group(1)
    s = re.search(r"stacksTo\((\d+)\)", stmt)
    if s:
        max_stack[name] = int(s.group(1))
    elif DURABLE.search(stmt):
        max_stack[name] = 1
    f = re.search(r"cookingFuel\(ContextIntProviders\.(\w+)\)", stmt)
    if f:
        fuel_key[name] = f.group(1)
# ColorCollection registrations (`public static final ColorCollection<Item>`):
# one item per DyeColor, named `<color>_<base>` (ColorCollection.prefixWithColor
# over references `createSimpleColored(base)`).
COLORS = re.findall(r"[A-Z_]+\(\d+, \"([a-z_]+)\"", (SRC / "world/item/DyeColor.java").read_text())
assert len(COLORS) == 16, COLORS
COLOR_BASE = {}
for f, kind in ((SRC / "references/BlockItemIds.java", "BlockItemIds"), (SRC / "references/ItemIds.java", "ItemIds")):
    for m in re.finditer(r"public static final ColorCollection<[^>]+>+ (\w+) = createSimpleColored\(\"([a-z_]+)\"\)", f.read_text()):
        COLOR_BASE[(kind, m.group(1))] = m.group(2)
for chunk in items_java.split("public static final ColorCollection<Item> ")[1:]:
    stmt = chunk.split("\n    public static final", 1)[0]
    k = re.search(r"\b(ItemIds|BlockItemIds)\.(\w+)", stmt)
    base = COLOR_BASE.get((k.group(1), k.group(2)))
    assert base, stmt[:120]
    for color in COLORS:
        name = f"{color}_{base}"
        if name not in ITEM_SET:
            continue
        s = re.search(r"stacksTo\((\d+)\)", stmt)
        if s:
            max_stack[name] = int(s.group(1))
        f = re.search(r"cookingFuel\(ContextIntProviders\.(\w+)\)", stmt)
        if f:
            fuel_key[name] = f.group(1)
        assert "craftRemainder" not in stmt
remainder = {k: const_to_item[v] for k, v in remainder.items()}

# ContextIntProviders constant -> provider file (createKey("cooking/time_x")).
cip = (SRC / "world/level/storage/loot/providers/number/ints/ContextIntProviders.java").read_text()
CIP_KEYS = dict(re.findall(r"ResourceKey<ContextIntProvider> (\w+) = createKey\(\"([^\"]+)\"\)", cip))

def provider(key):
    return json.loads((DATA / "context_int_provider" / (key + ".json")).read_text())

def eval_int(v, fast):
    """Evaluates the cooking int providers used by fuels: constant, `div`
    (Quotient: Java int division) and `conditional` on block/fast_cooking
    (predicate/block/fast_cooking.json: smoker, blast_furnace)."""
    if isinstance(v, int):
        return v
    if isinstance(v, str):
        return eval_int(provider(strip(v)), fast)
    t = strip(v["type"])
    if t == "div":
        l, r = eval_int(v["left"], fast), eval_int(v["right"], fast)
        return int(l / r) if l * r >= 0 else -(abs(l) // abs(r))
    if t == "conditional":
        assert strip(v["condition"]) == "block/fast_cooking", v
        return eval_int(v["on_true"] if fast else v["on_false"], fast)
    raise SystemExit(f"unsupported int provider {v}")

fast_pred = json.loads((DATA / "predicate/block/fast_cooking.json").read_text())
FAST_BLOCKS = sorted(strip(b) for b in fast_pred["blocks"])
assert FAST_BLOCKS == ["blast_furnace", "smoker"], FAST_BLOCKS
speed = json.loads((DATA / "context_float_provider/cooking/speed_default.json").read_text())
SPEED_FAST = json.loads((DATA / "context_float_provider/cooking/fast_speed_multiplier.json").read_text())
SPEED_NORMAL = json.loads((DATA / "context_float_provider/cooking/normal_speed_multiplier.json").read_text())

# ---- tags --------------------------------------------------------------------
tag_cache = {}
def tag(name):
    name = strip(name)
    if name in tag_cache:
        return tag_cache[name]
    j = json.loads((DATA / "tags/item" / (name + ".json")).read_text())
    out = []
    for v in j["values"]:
        req = True
        if isinstance(v, dict):
            req = v.get("required", True)
            v = v["id"]
        if v.startswith("#"):
            vals = tag(v[1:])
        else:
            vals = [strip(v)] if strip(v) in ITEM_SET else ([] if not req else None)
            assert vals is not None, (name, v)
        for x in vals:
            if x not in out:
                out.append(x)
    tag_cache[name] = out
    return out

def ingredient(v):
    """Ingredient.CODEC: item id, #tag, or list of ids (HolderSet)."""
    if isinstance(v, list):
        out = []
        for x in v:
            for y in ingredient(x):
                if y not in out:
                    out.append(y)
        return out
    if v.startswith("#"):
        return tag(v[1:])
    n = strip(v)
    assert n in ITEM_SET, v
    return [n]

# ---- recipes -----------------------------------------------------------------
def shrink(pattern):
    """ShapedRecipePattern.shrink."""
    left, right, top, bottom = 1 << 30, 0, 0, 0
    for i, line in enumerate(pattern):
        fne = len(line) - len(line.lstrip(" "))
        left = min(left, fne)
        lne = len(line.rstrip(" ")) - 1
        right = max(right, lne)
        if lne < 0:
            if top == i:
                top += 1
            bottom += 1
        else:
            bottom = 0
    if len(pattern) == bottom:
        return []
    return [pattern[i + top][left:right + 1] for i in range(len(pattern) - bottom - top)]

recipes = {}
for f in sorted((DATA / "recipe").glob("*.json")):
    j = json.loads(f.read_text())
    t = strip(j["type"])
    r = {"id": f.stem, "type": t, "json": j}
    if t == "crafting_shaped":
        pat = shrink(j["pattern"])
        r["w"], r["h"] = len(pat[0]), len(pat)
        r["cells"] = [None if ch == " " else ingredient(j["key"][ch]) for line in pat for ch in line]
        r["result"] = (strip(j["result"]["id"]), j["result"].get("count", 1))
    elif t == "crafting_shapeless":
        r["ings"] = [ingredient(x) for x in j["ingredients"]]
        r["result"] = (strip(j["result"]["id"]), j["result"].get("count", 1))
    elif t == "crafting_transmute":
        r["input"] = ingredient(j["input"])
        r["material"] = ingredient(j["material"])
        mc = j.get("material_count", 1)
        if isinstance(mc, int):
            r["mc"] = (mc, mc)
        else:
            r["mc"] = (mc.get("min", 1), mc.get("max", 8))
        res = j["result"]
        r["result"] = (strip(res["id"]) if "id" in res else None, res.get("count", 1))
        r["add_mc"] = j.get("add_material_count_to_result", False)
    elif t in ("smelting", "blasting", "smoking", "campfire_cooking"):
        r["ing"] = ingredient(j["ingredient"])
        # AbstractCookingRecipe codec: `cookingtime` required, `experience`
        # optional with default 0.0F.
        r["cook"] = j["cookingtime"]
        r["xp"] = j.get("experience", 0.0)
        r["result"] = (strip(j["result"]["id"]), j["result"].get("count", 1))
    recipes[f.stem] = r

# ---- matching (to detect ambiguity) -----------------------------------------
def trim(grid, w, h):
    """CraftingInput.ofPositioned: crop to non-empty bounding box."""
    xs = [x for y in range(h) for x in range(w) if grid[x + y * w]]
    ys = [y for y in range(h) for x in range(w) if grid[x + y * w]]
    if not xs:
        return [], 0, 0
    l, r, t, b = min(xs), max(xs), min(ys), max(ys)
    nw, nh = r - l + 1, b - t + 1
    return [grid[x + l + (y + t) * w] for y in range(nh) for x in range(nw)], nw, nh

def bipartite(items, ings):
    n = len(items)
    match = [-1] * len(ings)
    def try_(i, seen):
        for j, ing in enumerate(ings):
            if items[i] in ing and j not in seen:
                seen.add(j)
                if match[j] < 0 or try_(match[j], seen):
                    match[j] = i
                    return True
        return False
    return all(try_(i, set()) for i in range(n))

def matches(r, grid, w, h):
    """Returns the result (item, count) if recipe r matches the grid."""
    g, gw, gh = trim(grid, w, h)
    items = [x for x in g if x]
    t = r["type"]
    if t == "crafting_shaped":
        if len(items) != sum(1 for c in r["cells"] if c) or (gw, gh) != (r["w"], r["h"]):
            return None
        for flip in (True, False):
            ok = True
            for y in range(gh):
                for x in range(gw):
                    exp = r["cells"][(r["w"] - x - 1 if flip else x) + y * r["w"]]
                    act = g[x + y * gw]
                    if (exp is None) != (act is None) or (exp is not None and act not in exp):
                        ok = False
            if ok:
                return r["result"]
        return None
    if t == "crafting_shapeless":
        if len(items) != len(r["ings"]):
            return None
        return r["result"] if bipartite(items, r["ings"]) else None
    if t == "crafting_transmute":
        lo, hi = r["mc"]
        if not (lo + 1 <= len(items) <= hi + 1):
            return None
        found, mcount = None, 0
        for x in items:
            if x in r["input"]:
                if found is not None:
                    return None
                found = x
            elif x in r["material"]:
                mcount += 1
            else:
                return None
        if found is None or not (lo <= mcount <= hi):
            return None
        res_item = r["result"][0] or found
        cnt = r["result"][1] + (mcount if r["add_mc"] else 0)
        if cnt == 1 and res_item == found:
            return None
        return (res_item, cnt)
    return None

CRAFTING = [r for r in recipes.values() if r["type"] in ("crafting_shaped", "crafting_shapeless", "crafting_transmute")]
by_item = {}
for r in CRAFTING:
    pool = set()
    if r["type"] == "crafting_shaped":
        for c in r["cells"]:
            if c:
                pool |= set(c)
    elif r["type"] == "crafting_shapeless":
        for c in r["ings"]:
            pool |= set(c)
    else:
        pool |= set(r["input"]) | set(r["material"])
    for x in pool:
        by_item.setdefault(x, []).append(r)

def all_matches(grid, w, h):
    first = next((x for x in grid if x), None)
    if first is None:
        return []
    out = []
    for r in by_item.get(first, []):
        m = matches(r, grid, w, h)
        if m:
            out.append((r["id"], m))
    return out

# ---- case construction -------------------------------------------------------
def place(r, pick, gw):
    """Grid of width gw (3 table, 2 inventory) with the recipe placed at the
    top-left, choosing one item per ingredient with `pick`."""
    grid = [None] * (gw * gw)
    if r["type"] == "crafting_shaped":
        if r["w"] > gw or r["h"] > gw:
            return None
        for y in range(r["h"]):
            for x in range(r["w"]):
                c = r["cells"][x + y * r["w"]]
                if c:
                    grid[x + y * gw] = pick(c)
        return grid
    if r["type"] == "crafting_shapeless":
        ings = r["ings"]
    else:
        lo = r["mc"][0]
        res = r["result"][0]
        inp = [x for x in r["input"] if x != res] or r["input"]
        ings = [inp] + [r["material"]] * lo
    if len(ings) > gw * gw:
        return None
    for i, c in enumerate(ings):
        grid[i] = pick(c)
    return grid

def expected(r, grid):
    if r["type"] == "crafting_transmute":
        return matches(r, grid, int(len(grid) ** 0.5), int(len(grid) ** 0.5))
    return r["result"]

skipped = []
cases = []   # (test name, recipe id, variant, grid width, grid, result, count, remainders, after, components)
def add(r, variant, gw, pick):
    grid = place(r, pick, gw)
    if grid is None:
        return False
    res = expected(r, grid)
    if res is None or res[0] is None:
        skipped.append((r["id"], variant, "representative input does not match its own recipe"))
        return False
    others = [(i, m) for i, m in all_matches(grid, gw, gw) if i != r["id"] and m != res]
    if others:
        skipped.append((r["id"], variant, f"input also matches {others} (vanilla resolution order not derivable)"))
        return False
    rem = [remainder.get(x) if x else None for x in grid]
    after = all_matches(rem, gw, gw) if any(rem) else []
    after_res = None
    if after:
        rs = {m for _, m in after}
        if len(rs) != 1:
            skipped.append((r["id"], variant, f"remainder grid ambiguous {after}"))
            return False
        after_res = rs.pop()
    comps = []
    if "components" in r["json"].get("result", {}):
        comps = sorted(strip(k) for k in r["json"]["result"]["components"])
    cases.append((f"{variant}_{r['id']}", r["id"], variant, gw, grid, res[0], res[1], rem, after_res, comps))
    return True

first = lambda c: c[0]
last = lambda c: c[-1]
special_skipped = sorted(r["id"] for r in recipes.values() if r["type"].startswith("crafting_") and r["type"] not in ("crafting_shaped", "crafting_shapeless", "crafting_transmute"))
for r in sorted(CRAFTING, key=lambda r: r["id"]):
    if r["type"] == "crafting_transmute" and r["result"][0] is None:
        skipped.append((r["id"], "table", "transmute with input-dependent result and component-bearing input (map_cloning needs a filled map with map_id)"))
        continue
    add(r, "table", 3, first)
    add(r, "inv", 2, first)
    g1, g2 = place(r, first, 3), place(r, last, 3)
    if g1 != g2:
        add(r, "table_alt", 3, last)

# ---- smelting ----------------------------------------------------------------
FURNACE_OF = {"smelting": "furnace", "blasting": "blast_furnace", "smoking": "smoker"}
smelt = []
for r in sorted(recipes.values(), key=lambda r: r["id"]):
    if r["type"] not in FURNACE_OF:
        continue
    blk = FURNACE_OF[r["type"]]
    # Ambiguity: another recipe of the same type accepting the same input.
    for variant, item in (("smelt", r["ing"][0]), ("smelt_alt", r["ing"][-1])):
        if variant == "smelt_alt" and len(r["ing"]) == 1:
            continue
        others = [o["id"] for o in recipes.values() if o["type"] == r["type"] and o["id"] != r["id"] and item in o["ing"] and o["result"] != r["result"]]
        if others:
            skipped.append((r["id"], variant, f"input {item} also cooked by {others}"))
            continue
        smelt.append((f"{variant}_{r['id']}", r["id"], blk, item, r["result"][0], r["result"][1], r["cook"], r["xp"]))

# ---- fuels -------------------------------------------------------------------
fuels = []
for item in ITEMS:
    if item in fuel_key:
        key = CIP_KEYS[fuel_key[item]]
        fuels.append((item, key, eval_int(provider(key), False), eval_int(provider(key), True), remainder.get(item)))

# ---- emit --------------------------------------------------------------------
def rs(s):
    return "None" if s is None else f'Some("{s}")'
o = []
w = o.append
w("// @generated by scripts/vanilla_likeness/crafting_derive.py from vanilla 26.3")
w("// data (unz/data/minecraft/recipe, tags/item, context_int_provider/cooking)")
w("// and unz/net/minecraft/world/item/Items.java. Do not edit by hand.")
w("#![allow(dead_code)]")
w("use super::{CraftCase, SmeltCase, FuelCase};")
w("")
w("/// `Item.Properties.craftRemainder` (Items.java).")
w("pub static REMAINDERS: &[(&str, &str)] = &[")
for k in sorted(remainder):
    w(f'    ("{k}", "{remainder[k]}"),')
w("];")
w("/// Max stack sizes other than Item.DEFAULT_MAX_STACK_SIZE (64): `stacksTo(n)`,")
w("/// or 1 for `durability(..)` and the tool/armor helpers that call it.")
w("pub static MAX_STACK: &[(&str, i32)] = &[")
for k in sorted(max_stack):
    if max_stack[k] != 64:
        w(f'    ("{k}", {max_stack[k]}),')
w("];")
w(f"/// Speed multipliers: context_float_provider/cooking/normal_speed_multiplier.json = {SPEED_NORMAL},")
w(f"/// fast_speed_multiplier.json = {SPEED_FAST} (blocks in predicate/block/fast_cooking.json: {FAST_BLOCKS}).")
w(f"pub const SPEED_NORMAL: f32 = {float(SPEED_NORMAL)!r};")
w(f"pub const SPEED_FAST: f32 = {float(SPEED_FAST)!r};")
w("")
w("pub static CRAFT: &[CraftCase] = &[")
for (name, rid, variant, gw, grid, res, cnt, rem, after, comps) in cases:
    cells = ", ".join(f'"{x}"' if x else '""' for x in grid)
    rems = ", ".join(f'"{x}"' if x else '""' for x in rem)
    aft = "None" if after is None else f'Some(("{after[0]}", {after[1]}))'
    cs = ", ".join(f'"{c}"' for c in comps)
    w(f'    CraftCase {{ recipe: "{rid}", variant: "{variant}", width: {gw}, grid: &[{cells}], result: "{res}", count: {cnt}, remainders: &[{rems}], after: {aft}, components: &[{cs}] }},')
w("];")
w("pub static SMELT: &[SmeltCase] = &[")
for (name, rid, blk, item, res, cnt, cook, xp) in smelt:
    w(f'    SmeltCase {{ recipe: "{rid}", block: "{blk}", input: "{item}", result: "{res}", count: {cnt}, cook: {cook}, xp: {float(xp)!r} }},')
w("];")
w("pub static FUELS: &[FuelCase] = &[")
for (item, key, n, fst, rem) in fuels:
    w(f'    FuelCase {{ item: "{item}", provider: "{key}", burn: {n}, burn_fast: {fst}, remainder: {rs(rem)} }},')
w("];")
w("")
def ident(s):
    return re.sub(r"[^a-z0-9_]", "_", s.lower())
w("super::craft_tests! {")
for i, c in enumerate(cases):
    w(f"    {ident(c[0])} => {i};")
w("}")
w("super::smelt_tests! {")
for i, c in enumerate(smelt):
    w(f"    {ident(c[0])} => {i};")
w("}")
w("super::fuel_tests! {")
for i, (item, *_rest) in enumerate(fuels):
    w(f"    fuel_furnace_{ident(item)} => {i}, \"furnace\";")
# Fast-cooking blocks: one case per distinct provider (first item using it).
seen = set()
for i, (item, key, *_rest) in enumerate(fuels):
    if key in seen:
        continue
    seen.add(key)
    for blk in FAST_BLOCKS:
        w(f"    fuel_{blk}_{ident(key.split('/')[-1])} => {i}, \"{blk}\";")
w("}")
a.out.write_text("\n".join(o) + "\n")
summary = {
    "craft_cases": len(cases), "smelt_cases": len(smelt), "fuels": len(fuels),
    "skipped": skipped, "special_types_not_generated": special_skipped,
    "campfire_not_generated": sorted(r["id"] for r in recipes.values() if r["type"] == "campfire_cooking"),
}
if a.report:
    a.report.write_text(json.dumps(summary, indent=1))
print(json.dumps({k: (v if isinstance(v, int) else len(v)) for k, v in summary.items()}))
for s in skipped:
    print("SKIP", s, file=sys.stderr)
