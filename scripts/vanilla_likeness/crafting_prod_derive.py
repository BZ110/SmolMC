#!/usr/bin/env python3
"""Derive the PRODUCTION crafting/smelting/fuel tables from vanilla 26.3 data.

Same inputs as `crafting_derive.py` (which derives the TEST tables); this
script emits the authoritative production recipe database consumed by
`crates/sessions/src/crafting.rs` and `crates/sessions/src/furnace.rs`.

Inputs (read-only):
  unz/data/minecraft/recipe/*.json        recipes
  unz/data/minecraft/tags/item/*.json     item tags (resolved to members here)
  unz/data/minecraft/context_int_provider/cooking/*.json   fuel burn times
  unz/data/minecraft/context_float_provider/cooking/*.json cook speed multipliers
  unz/data/minecraft/predicate/block/fast_cooking.json     fast-cooking blocks
  unz/net/minecraft/world/item/Items.java craftRemainder / cookingFuel
  unz/net/minecraft/references/{ItemIds,BlockItemIds}.java
  crates/sessions/src/vanilla_likeness/generated/ids.rs    item/effect registries

Output: crates/sessions/src/crafting_db.rs

Tags are expanded to concrete item ids at derivation time (the production
matcher therefore never needs tag data). Ingredient lists preserve the
vanilla Ingredient.CODEC order (ids, then #tag members, then list members).
Transmute recipes with an input-dependent result (no `result.id`, e.g.
map_cloning) are skipped: their behaviour needs the filled-map component,
which is outside the recipe-data subset (see areas/crafting.md).
"""
import argparse, json, re
from pathlib import Path

p = argparse.ArgumentParser()
p.add_argument("--unz", type=Path, default=Path("unz"))
p.add_argument("--ids", type=Path, default=Path("crates/sessions/src/vanilla_likeness/generated/ids.rs"))
p.add_argument("--out", type=Path, default=Path("crates/sessions/src/crafting_db.rs"))
a = p.parse_args()

DATA = a.unz / "data/minecraft"
SRC = a.unz / "net/minecraft"

ids = a.ids.read_text()
ITEMS = re.findall(r'"([^"]+)"', re.search(r"pub static ITEMS: &\[&str\] = &\[(.*?)\];", ids, re.S).group(1))
EFFECTS = re.findall(r'"([^"]+)"', re.search(r"pub static MOB_EFFECTS: &\[&str\] = &\[(.*?)\];", ids, re.S).group(1))
ITEM_SET = set(ITEMS)
ITEM_IDX = {n: i for i, n in enumerate(ITEMS)}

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
remainder = {}      # item -> remainder item (Item.Properties.craftRemainder)
fuel_key = {}       # item -> cooking provider key (Item.Properties.cookingFuel)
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
    f = re.search(r"cookingFuel\(ContextIntProviders\.(\w+)\)", stmt)
    if f:
        fuel_key[name] = f.group(1)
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
        f = re.search(r"cookingFuel\(ContextIntProviders\.(\w+)\)", stmt)
        if f:
            fuel_key[name] = f.group(1)
        assert "craftRemainder" not in stmt
remainder = {k: const_to_item[v] for k, v in remainder.items()}
for k, v in remainder.items():
    assert k in ITEM_SET and v in ITEM_SET, (k, v)

cip = (SRC / "world/level/storage/loot/providers/number/ints/ContextIntProviders.java").read_text()
CIP_KEYS = dict(re.findall(r"ResourceKey<ContextIntProvider> (\w+) = createKey\(\"([^\"]+)\"\)", cip))

def provider(key):
    return json.loads((DATA / "context_int_provider" / (key + ".json")).read_text())

def eval_int(v, fast):
    """cooking int providers: constant, div (Java int division), conditional
    on predicate/block/fast_cooking (smoker, blast_furnace)."""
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

# ---- tags (resolved to concrete members, vanilla Ingredient.CODEC order) ----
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
        r["mc"] = (mc, mc) if isinstance(mc, int) else (mc.get("min", 1), mc.get("max", 8))
        res = j["result"]
        r["result"] = (strip(res["id"]) if "id" in res else None, res.get("count", 1))
        r["add_mc"] = j.get("add_material_count_to_result", False)
    elif t == "crafting_dye":
        r["target"] = ingredient(j["target"])
        r["dye"] = ingredient(j["dye"])
        res = j["result"]
        r["result"] = (strip(res["id"]), res.get("count", 1))
    elif t in ("smelting", "blasting", "smoking", "campfire_cooking"):
        r["ing"] = ingredient(j["ingredient"])
        r["cook"] = j["cookingtime"]
        r["xp"] = j.get("experience", 0.0)
        r["result"] = (strip(j["result"]["id"]), j["result"].get("count", 1))
    else:
        continue
    recipes[f.stem] = r

BENCH = {"smelting": 0, "blasting": 1, "smoking": 2, "campfire_cooking": 3}

def stew_effects(j):
    comps = j.get("result", {}).get("components", {})
    eff = comps.get("minecraft:suspicious_stew_effects")
    if eff is None:
        return []
    out = []
    for e in eff:
        eid = strip(e["id"])
        assert eid in EFFECTS, eid
        out.append((EFFECTS.index(eid), e["duration"]))
    return out

# ---- emit --------------------------------------------------------------------
o = []
w = o.append
w("// @generated by scripts/vanilla_likeness/crafting_prod_derive.py from vanilla 26.3")
w("// data (unz/data/minecraft/recipe, tags/item, context_int_provider/cooking).")
w("// Do not edit by hand. Item/effect ids index generated/ids.rs registries.")
w("#![allow(dead_code)]")
w("")
w(f"/// Cook speed multipliers (context_float_provider/cooking): normal {float(SPEED_NORMAL)!r},")
w(f"/// fast {float(SPEED_FAST)!r} for the blocks in predicate/block/fast_cooking.json ({', '.join(FAST_BLOCKS)}).")
w(f"pub const SPEED_NORMAL: f32 = {float(SPEED_NORMAL)!r};")
w(f"pub const SPEED_FAST: f32 = {float(SPEED_FAST)!r};")
w("")
w("/// One crafting recipe. `cells` (shaped): per-pattern-cell ingredient ids,")
w("/// empty slice = empty cell, row-major in `w` columns after `ShapedRecipePattern.shrink`.")
w("/// `ings` (shapeless): per-ingredient id lists; (transmute): [input, material].")
w("/// `result` 0 marks an input-dependent transmute result (not generated).")
w("pub struct Recipe {")
w("    pub shaped: bool,")
w("    pub transmute: bool,")
w("    pub w: u8,")
w("    pub h: u8,")
w("    pub cells: &'static [&'static [i32]],")
w("    pub ings: &'static [&'static [i32]],")
w("    pub result: i32,")
w("    pub count: i32,")
w("    pub mc: (u8, u8),")
w("    pub add_mc: bool,")
w("    /// `minecraft:suspicious_stew_effects` pairs (effect registry id, duration).")
w("    pub stew: &'static [(i32, i32)],")
w("}")
w("")
w("pub static CRAFTING: &[Recipe] = &[")
n_craft = 0
skipped = []
for rid in sorted(recipes):
    r = recipes[rid]
    if r["type"] not in ("crafting_shaped", "crafting_shapeless", "crafting_transmute"):
        continue
    if r["type"] == "crafting_transmute" and r["result"][0] is None:
        skipped.append((rid, "transmute with input-dependent result"))
        continue
    shaped = r["type"] == "crafting_shaped"
    transmute = r["type"] == "crafting_transmute"
    mc = "(0, 0)"
    cells = "&[]"
    ings = "&[]"
    if shaped:
        cells = "&[" + ", ".join("&[]" if c is None else "&[" + ", ".join(str(ITEM_IDX[x]) for x in c) + "]" for c in r["cells"]) + "]"
        wv, hv = r["w"], r["h"]
    else:
        wv = hv = 0
        if transmute:
            ings = "&[&[" + ", ".join(str(ITEM_IDX[x]) for x in r["input"]) + "], &[" + ", ".join(str(ITEM_IDX[x]) for x in r["material"]) + "]]"
            lo, hi = r["mc"]
            mc = f"({lo}, {hi})"
        else:
            ings = "&[" + ", ".join("&[" + ", ".join(str(ITEM_IDX[x]) for x in g) + "]" for g in r["ings"]) + "]"
    stew = "&[]"
    eff = stew_effects(r["json"])
    if eff:
        stew = "&[" + ", ".join(f"({e}, {d})" for e, d in eff) + "]"
    res_id = ITEM_IDX[r["result"][0]] if r["result"][0] else 0
    w(f"    Recipe {{ shaped: {str(shaped).lower()}, transmute: {str(transmute).lower()}, w: {wv}, h: {hv}, cells: {cells}, ings: {ings}, result: {res_id}, count: {r['result'][1]}, mc: {mc}, add_mc: {str(r.get('add_mc', False)).lower()}, stew: {stew} }},")
    n_craft += 1
w("];")
w("")
w("/// One furnace recipe; bench: 0 furnace, 1 blast_furnace, 2 smoker, 3 campfire.")
w("pub struct SmeltRecipe {")
w("    pub bench: u8,")
w("    pub input: i32,")
w("    pub result: i32,")
w("    pub count: i32,")
w("    pub cook: i32,")
w("    pub xp: f32,")
w("}")
w("")
w("pub static SMELTING: &[SmeltRecipe] = &[")
n_smelt = 0
for rid in sorted(recipes):
    r = recipes[rid]
    if r["type"] not in BENCH:
        continue
    bench = BENCH[r["type"]]
    for x in r["ing"]:
        w(f"    SmeltRecipe {{ bench: {bench}, input: {ITEM_IDX[x]}, result: {ITEM_IDX[r['result'][0]]}, count: {r['result'][1]}, cook: {r['cook']}, xp: {float(r['xp'])!r} }},")
        n_smelt += 1
w("];")
w("")
w("/// One fuel: burn time in furnace/blast/smoker ticks and in a fast-cooking")
w("/// block; `remainder` is the craftRemainder item id (0 = none).")
w("pub struct Fuel {")
w("    pub item: i32,")
w("    pub burn: i32,")
w("    pub burn_fast: i32,")
w("    pub remainder: i32,")
w("}")
w("")
w("pub static FUELS: &[Fuel] = &[")
n_fuel = 0
for name in sorted(fuel_key):
    key = CIP_KEYS[fuel_key[name]]
    burn = eval_int(provider(key), False)
    fast = eval_int(provider(key), True)
    rem = ITEM_IDX[remainder[name]] if name in remainder else 0
    w(f"    Fuel {{ item: {ITEM_IDX[name]}, burn: {burn}, burn_fast: {fast}, remainder: {rem} }},")
    n_fuel += 1
w("];")
w("")
w("/// `Item.Properties.craftRemainder` (Items.java): item id -> remainder id.")
w("pub const REMAINDERS: &[(i32, i32)] = &[")
for k in sorted(remainder):
    w(f"    ({ITEM_IDX[k]}, {ITEM_IDX[remainder[k]]}),")
w("];")
w("")
w("/// Fixed item ids referenced by production code (wet-sponge drying in")
w("/// `AbstractFurnaceBlockEntity.burn`).")
w(f"pub const WET_SPONGE: i32 = {ITEM_IDX['wet_sponge']};")
w(f"pub const BUCKET: i32 = {ITEM_IDX['bucket']};")
w(f"pub const WATER_BUCKET: i32 = {ITEM_IDX['water_bucket']};")
w("/// Potion container items (`BrewingProvider.containers`).")
w(f"pub const POTION_ITEM: i32 = {ITEM_IDX['potion']};")
w(f"pub const SPLASH_POTION_ITEM: i32 = {ITEM_IDX['splash_potion']};")
w(f"pub const LINGERING_POTION_ITEM: i32 = {ITEM_IDX['lingering_potion']};")

# ---- Brewing (VanillaBrewingProvider) ---------------------------------------
POTIONS = re.findall(
    r'"([^"]+)"',
    re.search(r"pub static POTIONS: &\[&str\] = &\[(.*?)\];", ids, re.S).group(1),
)
POTION_IDX = {n: i for i, n in enumerate(POTIONS)}

prov = (SRC / "data/recipes/packs/VanillaBrewingProvider.java").read_text()
containers = re.findall(r"addContainer\(Items\.(\w+)\)", prov)
transformations = re.findall(
    r"addContainerTransformation\(Items\.(\w+), Items\.(\w+), Items\.(\w+)\)", prov
)
mixes = re.findall(r"buildMix\(Potions\.(\w+), Items\.(\w+), Potions\.(\w+)\)", prov)
starts = re.findall(r"buildStartMix\(Items\.(\w+), Potions\.(\w+)\)", prov)
assert containers and transformations and mixes, "brewing provider parse failed"

def brew_item(const):
    assert const in const_to_item, f"cannot resolve Items.{const}"
    return ITEM_IDX[strip(const_to_item[const])]

def brew_potion(const):
    # Java enum constant -> POTIONS registry name (WATER -> "water").
    name = const.lower()
    assert name in POTION_IDX, f"unknown potion {const}"
    return POTION_IDX[name]

brew = []
potions_used = set()
for inp, reagent, out in mixes:
    potions_used.update((inp, out))
    for c in containers:
        brew.append((brew_item(c), brew_potion(inp), brew_item(reagent), brew_item(c), brew_potion(out)))
for reagent, out in starts:
    # `buildStartMix`: water -> mundane, awkward -> the start potion.
    potions_used.update(("water", "awkward", out))
    for c in containers:
        brew.append((brew_item(c), POTION_IDX["water"], brew_item(reagent), brew_item(c), POTION_IDX["mundane"]))
        brew.append((brew_item(c), POTION_IDX["awkward"], brew_item(reagent), brew_item(c), brew_potion(out)))
for tc, tr, to in transformations:
    for p in sorted(potions_used):
        # `brewingContainerTransform`: same potion, transformed container.
        brew.append((brew_item(tc), brew_potion(p), brew_item(tr), brew_item(to), brew_potion(p)))
brew.sort(key=lambda r: (r[0], r[1], r[2]))
w("")
w("/// One brewing recipe (`VanillaBrewingProvider`): container item + input")
w("/// potion + reagent -> output container + output potion. Potions are")
w("/// `POTIONS` registry ids.")
w("pub struct BrewRecipe {")
w("    pub container: i32,")
w("    pub input_potion: i32,")
w("    pub reagent: i32,")
w("    pub out_container: i32,")
w("    pub out_potion: i32,")
w("}")
w("")
w("pub static BREWING: &[BrewRecipe] = &[")
for r in brew:
    w(f"    BrewRecipe {{ container: {r[0]}, input_potion: {r[1]}, reagent: {r[2]}, out_container: {r[3]}, out_potion: {r[4]} }},")
w("];")
w("")
uses_default = int((DATA / "context_int_provider/brewing/uses_default.json").read_text().strip())
w("/// Brewing fuel items and their uses per stack unit (`BREWING_FUEL`")
w("/// component, resolved through `context_int_provider/brewing`).")
w("pub static BREW_FUELS: &[(i32, i32)] = &[")
w(f"    ({ITEM_IDX['blaze_powder']}, {uses_default}),")
w("];")
print(json.dumps({"brewing": len(brew), "brew_fuel_uses": uses_default}))

# ---- crafting_dye (DyeRecipe) ------------------------------------------------
dye_src = (SRC / "world/item/DyeColor.java").read_text()
# Enum constants: NAME(id, "name", textureDiffuseColor, ...).
dye_constants = re.findall(r'\b([A-Z][A-Z_]+)\((\d+), "([a-z_]+)", (\d+),', dye_src)
assert len(dye_constants) == 16, "DyeColor parse failed"
dye_item = {}
dye_names = set()
for const, cid, name, rgb in dye_constants:
    item = f"{name}_dye"
    assert item in ITEM_SET, f"dye item {item} not in registry"
    dye_item[ITEM_IDX[item]] = int(rgb)
    dye_names.add(item)

dye_recipes = [(rid, r) for rid, r in sorted(recipes.items()) if r["type"] == "crafting_dye"]
dye_tag_set = set()
for _, r in dye_recipes:
    assert len(r["target"]) == 1, f"{r['id']}: dye target must be one item"
    tag_items = set(r["dye"])
    if not dye_tag_set:
        dye_tag_set = tag_items
    assert tag_items == dye_tag_set, f"{r['id']}: dye tag differs from first"
assert dye_tag_set == dye_names, "dye tag and DyeColor enum disagree"
# Ordering safety: a grid matching a DyeRecipe holds exactly one target plus
# only dye items. A standard recipe could compete only if it listed both a
# dye-recipe target and a dye item; assert none does, so trying standard
# recipes first can never shadow a DyeRecipe.
dye_targets = {ITEM_IDX[r["target"][0]] for _, r in dye_recipes}
for rid, r in recipes.items():
    if r["type"] not in ("crafting_shaped", "crafting_shapeless", "crafting_transmute"):
        continue
    listed = set()
    for c in r.get("cells", []):
        listed.update(c or [])
    for g in r.get("ings", []):
        listed.update(g)
    listed.update(r.get("input", []))
    listed.update(r.get("material", []))
    assert not (listed & dye_targets and listed & set(dye_item)), (
        f"{rid}: standard recipe mixes a dye target with a dye item"
    )
w("")
w("/// `DyeColor.textureDiffuseColor` per dye item (`DyeColor.java` enum order).")
w("pub static DYE_COLORS: &[(i32, i32)] = &[")
for item in sorted(dye_item):
    w(f"    ({item}, {dye_item[item]}),")
w("];")
w("")
w("/// One `minecraft:crafting_dye` recipe (`DyeRecipe.java`): exactly one")
w("/// `target` plus >= 1 `#minecraft:dyes` items; result is the target with")
w("/// `dyed_color` = `DyedItemColor.applyDyes` blend of the dyes.")
w("pub struct DyeRecipeSpec {")
w("    pub target: i32,")
w("    pub result: i32,")
w("    pub count: i32,")
w("}")
w("")
w("pub static DYE_RECIPES: &[DyeRecipeSpec] = &[")
for rid, r in dye_recipes:
    tgt = ITEM_IDX[r["target"][0]]
    res = ITEM_IDX[r["result"][0]]
    w(f"    DyeRecipeSpec {{ target: {tgt}, result: {res}, count: {r['result'][1]} }},")
w("];")
print(json.dumps({"dye_recipes": len(dye_recipes), "dye_colors": len(dye_item)}))
print(json.dumps({"dye_recipes": len(dye_recipes), "dye_colors": len(dye_item)}))

# ---- douses_campfires tag (CampfireBlock douse gate) -------------------------
douses = tag("douses_campfires")
assert douses and all(x in ITEM_SET for x in douses), "douses_campfires tag parse failed"
w("")
w("/// `ItemTags.DOUSES_CAMPFIRES` (`#minecraft:shovels`,")
w("/// `tags/item/douses_campfires.json`) — items that douse a lit campfire.")
w("pub static DOUSES_CAMPFIRES: &[i32] = &[")
w("    " + ", ".join(str(ITEM_IDX[x]) for x in douses) + ",")
w("];")

# ---- special-recipe item ids (hardcoded matchers in crafting.rs) ------------
# `CustomRecipe` types (RecipeSerializers.java:10-31) carry ingredient
# semantics the id-only DB cannot express; their matchers live in
# `crafting::special_result` and reference these registry ids.
SPECIAL_ITEMS = {
    "SPECIAL_ARROW": "arrow",
    "SPECIAL_LINGERING_POTION": "lingering_potion",
    "SPECIAL_TIPPED_ARROW": "tipped_arrow",
    "SPECIAL_GUNPOWDER": "gunpowder",
    "SPECIAL_PAPER": "paper",
    "SPECIAL_FIREWORK_STAR": "firework_star",
    "SPECIAL_FIREWORK_ROCKET": "firework_rocket",
    "SPECIAL_SHIELD": "shield",
    "SPECIAL_WHITE_BANNER": "white_banner",
    "SPECIAL_WRITTEN_BOOK": "written_book",
    "SPECIAL_WRITABLE_BOOK": "writable_book",
}
w("")
w("/// Item ids referenced by `crafting::special_result` (special `CustomRecipe`")
w("/// matchers: `RepairItemRecipe`, `ImbueRecipe`, `FireworkStarRecipe`,")
w("/// `FireworkRocketRecipe`, `BannerDuplicateRecipe`, `ShieldDecorationRecipe`,")
w("/// `BookCloningRecipe`).")
for const, name in SPECIAL_ITEMS.items():
    assert name in ITEM_IDX, name
    w(f"pub const {const}: i32 = {ITEM_IDX[name]};")

# Banner ids: one per `*_banner_duplicate.json` data file (`{color}_banner`).
banner_names = sorted(
    p.stem.removesuffix("_duplicate")
    for p in (DATA / "recipe").glob("*_banner_duplicate.json")
)
assert len(banner_names) == 16 and all(n in ITEM_SET for n in banner_names), banner_names
w("")
w("/// Banner item ids (`{color}_banner`, one per")
w("/// `*_banner_duplicate.json` data file) — `BannerItem` color identity.")
w("pub static SPECIAL_BANNER_IDS: &[i32] = &[")
w("    " + ", ".join(str(ITEM_IDX[n]) for n in banner_names) + ",")
w("];")

a.out.write_text("\n".join(o) + "\n")
print(json.dumps({"crafting": n_craft, "smelting": n_smelt, "fuels": n_fuel, "skipped": skipped}))
