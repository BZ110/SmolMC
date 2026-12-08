#!/usr/bin/env python3
"""Derive vanilla block facts for the vanilla-likeness `blocks` area.

Reads ONLY the decompiled vanilla 26.3 sources and data under `unz/`:
- unz/net/minecraft/world/level/block/Blocks.java  (hardness = destroyTime,
  requiresCorrectToolForDrops, SoundType per block; helper property
  functions logProperties/leavesProperties, ofLegacyCopy/ofFullCopy and the
  registerLegacyStair/registerStair/registerSlab/registerWall helpers)
- unz/net/minecraft/world/level/block/SoundType.java (volume, pitch, sounds)
- unz/net/minecraft/sounds/SoundEvents.java (sound event identifiers)
- unz/data/minecraft/tags/block/*.json (mineable/*, incorrect_for_*_tool,
  sword_*, shears_*), resolved recursively
- unz/data/minecraft/loot_table/blocks/*.json + predicate/tool/*.json

Writes crates/sessions/src/vanilla_likeness/blocks/generated.rs.

The loot evaluator covers only the deterministic subset of
`world/level/storage/loot/**` for a player break without enchantments and
without an explosion; anything else yields "nondeterministic" and no drop
test is generated for it. Semantics ported (cited per function below).
"""
import json
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
UNZ = os.path.join(ROOT, "unz")
SRC = os.path.join(UNZ, "net", "minecraft")
DATA = os.path.join(UNZ, "data", "minecraft")
OUT = os.path.join(ROOT, "crates", "sessions", "src", "vanilla_likeness", "blocks", "generated.rs")

# ---------------------------------------------------------------- Blocks.java
blocks_java = open(os.path.join(SRC, "world/level/block/Blocks.java")).read()
stmts = {}
# A statement runs from one 4-space-indented `public static final` /
# `private static` declaration to the next one.
for m in re.finditer(r"\n    public static final (Block|ColorCollection<Block>) ([A-Z0-9_]+) = (.*?)(?=\n    (?:public|private) static|\n    static|\n\})", blocks_java, re.S):
    name = m.group(2).lower()
    if m.group(1) == "Block":
        stmts[name] = m.group(3).strip().rstrip(";")
    else:
        # ColorCollection.registerBlocks(..., (color) -> Properties): the
        # properties lambda is identical for every colour; tests use white.
        stmts["white_" + name] = m.group(3).strip().rstrip(";")
helpers = {}
for m in re.finditer(r"private static BlockBehaviour\.Properties (\w+)\((.*?)\) \{\n(.*?)\n    \}", blocks_java, re.S):
    params = [p.split()[-1] for p in m.group(2).split(",") if p.strip()]
    helpers[m.group(1)] = (params, m.group(3))


def apply_chain(text, facts):
    """Apply Properties setters in textual order (BlockBehaviour.Properties)."""
    for m in re.finditer(r"\.(strength|instabreak|destroyTime|requiresCorrectToolForDrops|sound)\(([^()]*)\)", text):
        k, a = m.group(1), m.group(2)
        if k == "strength":
            facts["hardness"] = a.split(",")[0].strip()  # strength(destroyTime[, res])
        elif k == "instabreak":
            facts["hardness"] = "0.0F"  # instabreak() = strength(0.0F)
        elif k == "destroyTime":
            facts["hardness"] = a.strip()
        elif k == "requiresCorrectToolForDrops":
            facts["requires_tool"] = True
        elif k == "sound":
            mm = re.match(r"SoundType\.([A-Z0-9_]+)$", a.strip())
            if mm:
                facts["sound"] = mm.group(1)
    return facts


def block_facts(name, depth=0):
    if depth > 8:
        raise RuntimeError("copy chain too deep for " + name)
    s = stmts[name]
    # Properties defaults: destroyTime 0.0F, requiresCorrectToolForDrops
    # false, soundType STONE (BlockBehaviour.Properties field initialisers).
    facts = {"hardness": "0.0F", "requires_tool": False, "sound": "STONE"}
    base = None
    m = re.search(r"of(?:Legacy|Full)Copy\(Blocks\.([A-Z0-9_]+)\)", s)
    if m:
        base = m.group(1).lower()
    m2 = re.match(r"register(LegacyStair|Stair|Slab|Wall)\(BlockItemIds\.\w+, Blocks\.([A-Z0-9_]+)(.*)\)$", s.strip(), re.S)
    if m2:
        base = m2.group(2).lower()
    if base:
        # ofLegacyCopy/ofFullCopy copy destroyTime, explosionResistance,
        # soundType and requiresCorrectToolForDrops.
        facts = dict(block_facts(base, depth + 1))
    if m2 and m2.group(1) == "Slab" and m2.group(3).strip():
        args = [a.strip() for a in m2.group(3).strip(", ").split(",")]
        facts["hardness"] = args[0]
    for h, (params, body) in helpers.items():
        hm = re.search(r"\b" + h + r"\(([^()]*)\)", s)
        if hm:
            args = [a.strip() for a in hm.group(1).split(",")]
            for p, a in zip(params, args):
                body = re.sub(r"\b%s\b" % p, a, body)  # substitute helper arguments
            apply_chain(body, facts)
    apply_chain(re.sub(r"of(?:Legacy|Full)Copy\(Blocks\.[A-Z0-9_]+\)", "", s), facts)
    # DoorBlock/TrapDoorBlock constructors: properties.sound(type.soundType());
    # FenceGateBlock: properties.sound(type.soundType()). BlockSetType("oak")
    # and WoodType("oak", ...) default soundType = SoundType.WOOD.
    if re.search(r"new (Door|TrapDoor)Block\(BlockSetType\.OAK,|new FenceGateBlock\(WoodType\.OAK,", s):
        facts["sound"] = "WOOD"
    return facts


# --------------------------------------------------------------- SoundType
sound_java = open(os.path.join(SRC, "world/level/block/SoundType.java")).read()
sound_events = {}
for m in re.finditer(r"public static final SoundEvent ([A-Z0-9_]+) = register\(\"([a-z0-9_.]+)\"\)", open(os.path.join(SRC, "sounds/SoundEvents.java")).read()):
    sound_events[m.group(1)] = m.group(2)
sound_types = {}
for m in re.finditer(r"public static final SoundType ([A-Z0-9_]+) = new SoundType\(([-0-9.F]+), ([-0-9.F]+), SoundEvents\.(\w+), SoundEvents\.(\w+), SoundEvents\.(\w+), SoundEvents\.(\w+), SoundEvents\.(\w+)\)", sound_java):
    sound_types[m.group(1)] = {
        "volume": m.group(2), "pitch": m.group(3),
        "break": sound_events.get(m.group(4)), "place": sound_events.get(m.group(6)),
    }

# -------------------------------------------------------------------- tags
_tag_cache = {}


def tag(name):
    if name in _tag_cache:
        return _tag_cache[name]
    path = os.path.join(DATA, "tags", "block", name + ".json")
    out = set()
    for v in json.load(open(path))["values"]:
        if isinstance(v, dict):
            v = v["id"]
        if v.startswith("#"):
            out |= tag(v[1:].replace("minecraft:", ""))
        else:
            out.add(v.replace("minecraft:", ""))
    _tag_cache[name] = out
    return out


TAGS = [
    "mineable/pickaxe", "mineable/axe", "mineable/shovel", "mineable/hoe",
    "incorrect_for_wooden_tool", "incorrect_for_stone_tool", "incorrect_for_copper_tool",
    "incorrect_for_iron_tool", "incorrect_for_gold_tool", "incorrect_for_diamond_tool",
    "incorrect_for_netherite_tool", "sword_efficient", "sword_instantly_mines",
    "shears_extreme_breaking_speed", "shears_major_breaking_speed", "shears_minor_breaking_speed",
]

# ------------------------------------------------------------- tool model
# world/item/ToolMaterial.java: (incorrect tag, durability, speed).
MATERIALS = {
    "wooden": ("incorrect_for_wooden_tool", 59, "2.0"),
    "stone": ("incorrect_for_stone_tool", 131, "4.0"),
    "copper": ("incorrect_for_copper_tool", 190, "5.0"),
    "iron": ("incorrect_for_iron_tool", 250, "6.0"),
    "diamond": ("incorrect_for_diamond_tool", 1561, "8.0"),
    "golden": ("incorrect_for_gold_tool", 32, "12.0"),
    "netherite": ("incorrect_for_netherite_tool", 2031, "9.0"),
}
KINDS = {"pickaxe": "mineable/pickaxe", "axe": "mineable/axe", "shovel": "mineable/shovel", "hoe": "mineable/hoe"}


def tool_rules(tool):
    """Tool.Rule list (blocks, speed, correct) for an item, or None (no TOOL
    component: Item.getDestroySpeed = 1.0F, isCorrectToolForDrops false)."""
    if tool in ("hand", None):
        return None
    if tool == "shears":  # ShearsItem.createToolProperties
        return [({"cobweb"}, 15.0, True), (tag("shears_extreme_breaking_speed"), 15.0, None),
                (tag("shears_major_breaking_speed"), 5.0, None), (tag("shears_minor_breaking_speed"), 2.0, None)]
    mat, kind = tool.split("_", 1)
    if kind == "sword":  # ToolMaterial.applySwordProperties
        return [({"cobweb"}, 15.0, True), (tag("sword_instantly_mines"), 3.4028235e38, None),
                (tag("sword_efficient"), 1.5, None)]
    inc, _, speed = MATERIALS[mat]
    # ToolMaterial.applyToolProperties: deniesDrops(incorrect), minesAndDrops(mineable, speed)
    return [(tag(inc), None, False), (tag(KINDS[kind]), float(speed), True)]


def correct_for_drops(tool, block):
    """Tool.isCorrectForDrops: first rule with correct_for_drops present."""
    rules = tool_rules(tool)
    if rules is None:
        return False
    for blocks, _, correct in rules:
        if correct is not None and block in blocks:
            return correct
    return False


# --------------------------------------------------------------- loot model
class Nondet(Exception):
    pass


def load_predicate(ref):
    ns, path = ref.split(":", 1)
    return json.load(open(os.path.join(DATA, "predicate", path + ".json")))


def item_matches(pred_items, tool):
    if isinstance(pred_items, str):
        pred_items = [pred_items]
    for it in pred_items:
        if it.startswith("#"):
            raise Nondet("item tag predicate")
        if it.replace("minecraft:", "") == tool:
            return True
    return False


def cond(c, ctx):
    if isinstance(c, str):
        return cond(load_predicate(c), ctx)
    t = c["type"].replace("minecraft:", "")
    if t == "survives_explosion":
        # ExplosionCondition: passes when no EXPLOSION_RADIUS param (player break).
        return True
    if t == "match_tool":
        p = c.get("predicate", {})
        tool = ctx["tool"]
        ok = True
        if "items" in p:
            ok = ok and tool != "hand" and item_matches(p["items"], tool)
        if "predicates" in p:
            ench = p["predicates"].get("minecraft:enchantments")
            if ench is not None:
                ok = False  # no tool in these tests carries enchantments
            if set(p["predicates"]) - {"minecraft:enchantments"}:
                raise Nondet("other item sub-predicate")
        if set(p) - {"items", "predicates"}:
            raise Nondet("match_tool fields " + str(set(p)))
        return ok
    if t == "inverted":
        return not cond(c["term"], ctx)
    if t == "any_of":
        return any(cond(x, ctx) for x in c["terms"])
    if t == "all_of":
        return all(cond(x, ctx) for x in c["terms"])
    if t == "match_block":
        blocks = c["blocks"]
        if isinstance(blocks, str):
            blocks = [blocks]
        if ctx["block"] not in [b.replace("minecraft:", "") for b in blocks]:
            return False
        for k, v in c.get("state", {}).items():
            if not isinstance(v, str):
                raise Nondet("ranged state predicate")
            if ctx["props"].get(k, ctx["defaults"].get(k)) != v:
                return False
        return True
    if t == "table_bonus":
        ch = c["chances"][0]  # enchantment level 0 -> chances[0]
        if ch >= 1.0:
            return True
        if ch <= 0.0:
            return False
        raise Nondet("table_bonus %s" % ch)
    if t == "random_chance":
        raise Nondet("random_chance")
    raise Nondet("condition " + t)


def conds_ok(o, ctx):
    if "condition" in o and not cond(o["condition"], ctx):
        return False
    for c in o.get("conditions", []):
        if not cond(c, ctx):
            return False
    return True


def number(n):
    if isinstance(n, (int, float)):
        return n
    t = n.get("type", "minecraft:uniform").replace("minecraft:", "")
    if t == "constant":
        return n["value"]
    if t == "uniform" and number(n["min"]) == number(n["max"]):
        return number(n["min"])
    raise Nondet("number provider " + t)


def fns(o):
    """`modifier` (26.x name of `functions`) may be one object or a list."""
    out = []
    for k in ("modifier", "functions"):
        v = o.get(k, [])
        out += v if isinstance(v, list) else [v]
    return out


def apply_fn(f, count, ctx):
    if not conds_ok(f, ctx):
        return count
    t = f["type"].replace("minecraft:", "")
    if t == "set_count":
        v = int(number(f["count"]))
        return count + v if f.get("add") else v
    if t == "explosion_decay":
        return count  # ApplyExplosionDecay: no explosion radius -> unchanged
    if t == "apply_bonus":
        form = f["formula"].replace("minecraft:", "")
        if form in ("ore_drops", "uniform_bonus_count"):
            return count  # level 0: OreDrops returns count; Uniform adds nextInt(1)=0
        if form == "binomial_with_bonus_count" and f["parameters"]["extra"] == 0:
            return count
        raise Nondet("apply_bonus " + form)
    if t in ("copy_components", "copy_state", "copy_name", "set_components", "set_contents", "copy_custom_data"):
        return count  # component-only functions
    if t == "limit_count":
        lim = f["limit"]
        lo = number(lim["min"]) if "min" in lim else None
        hi = number(lim["max"]) if "max" in lim else None
        if lo is not None:
            count = max(count, lo)
        if hi is not None:
            count = min(count, hi)
        return count
    raise Nondet("function " + t)


def expand(e, ctx):
    if not conds_ok(e, ctx):
        return None  # entry does not expand
    t = e["type"].replace("minecraft:", "")
    if t == "item":
        count = 1
        for f in fns(e):
            count = apply_fn(f, count, ctx)
        return [(e["name"].replace("minecraft:", ""), count)]
    if t == "alternatives":
        for ch in e["children"]:
            r = expand(ch, ctx)
            if r is not None:
                return r
        return None
    if t in ("group", "sequence"):
        out = []
        for ch in e["children"]:
            r = expand(ch, ctx)
            if r is None and t == "sequence":
                break
            out += r or []
        return out
    if t == "empty":
        return []
    raise Nondet("entry " + t)


def loot(block, props, tool, defaults):
    path = os.path.join(DATA, "loot_table", "blocks", block + ".json")
    if not os.path.exists(path):
        return []
    table = json.load(open(path))
    ctx = {"block": block, "props": props, "tool": tool, "defaults": defaults}
    out = []
    for pool in table.get("pools", []):
        if not conds_ok(pool, ctx):
            continue
        if number(pool.get("rolls", 1)) != 1:
            raise Nondet("rolls")
        entries = [e for e in pool["entries"]]
        expanded = [r for r in (expand(e, ctx) for e in entries) if r is not None]
        if len(expanded) > 1:
            # LootPool picks one weighted entry among expanded ones -> random.
            raise Nondet("weighted choice")
        for r in expanded:
            for f in fns(pool):
                r = [(i, apply_fn(f, c, ctx)) for i, c in r]
            out += r
    return [(i, c) for i, c in out if c > 0]


# --------------------------------------------------------------- case lists
blocks_report = os.path.join(ROOT, "crates", "sessions", "src", "vanilla_likeness", "generated", "ids.rs")
ids_rs = open(blocks_report).read()


def defaults_of(block):
    """Default property values from generated/ids.rs BLOCK_STATES (derived
    from the vanilla blocks.json report)."""
    m = re.search(r'\n\s*\("%s", (\d+), (\d+), &\[(.*)\]\),\s*\n' % re.escape(block), ids_rs)
    if not m:
        raise RuntimeError("no block states for " + block)
    first, default = int(m.group(1)), int(m.group(2))
    props = re.findall(r'\("(\w+)", &\[(.*?)\]\)', m.group(3))
    props = [(k, re.findall(r'"([^"]+)"', v)) for k, v in props]
    idx = default - first
    vals = {}
    for k, values in reversed(props):
        vals[k] = values[idx % len(values)]
        idx //= len(values)
    return vals


PICK = ["stone", "cobblestone", "deepslate", "cobbled_deepslate", "stone_bricks", "bricks", "andesite",
        "granite", "diorite", "sandstone", "netherrack", "end_stone", "terracotta", "white_concrete",
        "smooth_stone", "basalt", "blackstone", "calcite", "tuff", "amethyst_block", "coal_ore", "iron_ore",
        "copper_ore", "gold_ore", "diamond_ore", "emerald_ore", "lapis_ore", "redstone_ore",
        "deepslate_iron_ore", "deepslate_diamond_ore", "coal_block", "iron_block", "gold_block",
        "diamond_block", "emerald_block", "lapis_block", "obsidian", "netherite_block",
        "furnace", "stone_slab", "cobblestone_stairs", "mossy_cobblestone", "polished_andesite",
        "quartz_block", "lantern"]
AXE = ["oak_log", "oak_planks", "oak_wood", "stripped_oak_log", "spruce_log", "birch_planks",
       "crafting_table", "chest", "oak_door", "oak_trapdoor", "oak_fence", "oak_fence_gate", "oak_stairs",
       "oak_slab", "ladder"]
SHOVEL = ["dirt", "grass_block", "coarse_dirt", "podzol", "mycelium", "rooted_dirt", "sand", "red_sand",
          "gravel", "clay", "farmland", "snow_block"]
HOE = ["oak_leaves", "hay_block", "moss_block", "sculk"]
OTHER = ["white_wool", "cobweb", "glass", "tnt", "torch", "short_grass", "dandelion", "oak_sapling",
         "bedrock", "white_bed"]
MATS = ["wooden", "stone", "copper", "iron", "golden", "diamond", "netherite"]


def tools_for(block):
    fam = ("pickaxe" if block in PICK else "axe" if block in AXE else "shovel" if block in SHOVEL
           else "hoe" if block in HOE else None)
    tools = ["hand"]
    if fam:
        tools += ["%s_%s" % (m, fam) for m in MATS]
    if block in ("oak_leaves", "white_wool", "cobweb"):
        tools += ["shears", "wooden_sword", "iron_sword"]
    if block in ("stone", "dirt", "oak_log"):
        tools += ["wooden_sword"]  # sword on a non-sword block: default speed 1.0
    if block in ("stone", "obsidian"):
        tools += ["golden_shovel"]  # wrong family: speed 1.0, not correct
    if block in ("dirt", "oak_planks"):
        tools += ["diamond_pickaxe"]  # wrong family
    if block == "bedrock":
        tools += ["netherite_pickaxe"]
    return tools


ALL = PICK + AXE + SHOVEL + HOE + OTHER
# Two-part blocks (doors, beds) are covered by hand-written tests that place
# both halves; a lone half would be removed by DoorBlock/BedBlock.updateShape.
TWO_PART = {"oak_door", "white_bed"}
# Fixture properties per block: leaves persistent=true so LeavesBlock random
# ticks cannot decay them during the test (LeavesBlock.isRandomlyTicking).
FIXTURE_PROPS = {"oak_leaves": {"persistent": "true"}}
facts = {b: block_facts(b) for b in ALL}
tags = {t: tag(t) for t in TAGS}


import struct


def f32(x):
    """Round to IEEE binary32 (Java float); f64 ops then rounding to f32 are
    correctly rounded for + - * / (f64 has > 2*24+2 significand bits)."""
    return struct.unpack("<f", struct.pack("<f", x))[0]


def mining_speed(tool, block):
    """Tool.getMiningSpeed / Item.getDestroySpeed (no TOOL -> 1.0F)."""
    rules = tool_rules(tool)
    if rules is None:
        return f32(1.0)
    for blocks, speed, _ in rules:
        if speed is not None and block in blocks:
            return f32(speed)
    return f32(1.0)  # Tool.defaultMiningSpeed = 1.0F for every tool here


def progress(tool, block):
    """BlockBehaviour.getDestroyProgress with Player.getDestroySpeed for a
    player on ground, out of water, no effects, default attributes."""
    h = f32(float(facts[block]["hardness"].rstrip("F")))
    if h == -1.0:
        return 0.0
    speed = mining_speed(tool, block)
    # Player.getDestroySpeed: speed > 1 -> += MINING_EFFICIENCY (0.0); *= BLOCK_BREAK_SPEED (1.0)
    if speed > 1.0:
        speed = f32(speed + 0.0)
    speed = f32(speed * 1.0)
    correct = (not facts[block]["requires_tool"]) or correct_for_drops(tool, block)
    modifier = 30.0 if correct else 100.0
    if h == 0.0:
        return float("inf")
    return f32(f32(speed / h) / modifier)


def stop_ticks(p):
    """Smallest k with p * (float)(k + 1) >= 0.7F (STOP_DESTROY_BLOCK)."""
    k = 0
    while f32(p * f32(float(k + 1))) < f32(0.7):
        k += 1
    return k


def rs_f32(s):
    s = s.strip().rstrip("F").rstrip("f")
    if "." not in s and "E" not in s:
        s += ".0"
    return s + "f32"


lines = []
w = lines.append
w("// @generated by scripts/vanilla_likeness/blocks_derive.py from unz/ (Blocks.java,")
w("// SoundType.java, SoundEvents.java, tags/block, loot_table/blocks). Do not edit;")
w("// regenerate and diff. Each row cites its origin in the comment.")
w("#![allow(dead_code)]")
w("")
w("/// One vanilla block: `destroyTime` (`Properties.strength`/`instabreak`/")
w("/// `destroyTime`), `requiresCorrectToolForDrops`, the bitmask of block tags")
w("/// relevant to `Tool.Rule`s (bit order = `TAGS`), and its `SoundType`.")
w("pub struct Facts {")
w("    pub name: &'static str,")
w("    pub hardness: f32,")
w("    pub requires_tool: bool,")
w("    pub tags: u32,")
w("    pub sound_type: &'static str,")
w("    pub place_sound: &'static str,")
w("    pub break_sound: &'static str,")
w("    pub sound_volume: f32,")
w("    pub sound_pitch: f32,")
w("}")
w("pub const TAGS: &[&str] = &[%s];" % ", ".join('"%s"' % t for t in TAGS))
w("pub const FACTS: &[Facts] = &[")
for b in ALL:
    f = facts[b]
    mask = sum(1 << i for i, t in enumerate(TAGS) if b in tags[t])
    st = sound_types[f["sound"]]
    w('    // Blocks.%s: %s' % (b.upper(), re.sub(r"\s+", " ", stmts[b])[:150].replace("*/", "")))
    w('    Facts { name: "%s", hardness: %s, requires_tool: %s, tags: 0x%x, sound_type: "%s", place_sound: "%s", break_sound: "%s", sound_volume: %s, sound_pitch: %s },'
      % (b, rs_f32(f["hardness"]), "true" if f["requires_tool"] else "false", mask, f["sound"], st["place"], st["break"],
         rs_f32(st["volume"]), rs_f32(st["pitch"])))
w("];")
w("")
w("/// Generated per block x tool mining cases. `$instant!(fn, block, props, tool)`:")
w("/// progress >= 1 on START. `$timed!(fn, block, props, tool, n)`: STOP accepted")
w("/// after exactly n ticks (p*(n+1) >= 0.7F), rejected after n-1. `$never!`:")
w("/// destroyTime -1 (progress 0).")
w("macro_rules! for_each_mining_case { ($instant:ident, $timed:ident, $never:ident) => {")
cases = []
def props_rs(props):
    return "&[%s]" % ", ".join('("%s", "%s")' % kv for kv in props.items())
for b in ALL:
    if b in TWO_PART:
        continue
    for t in tools_for(b):
        cases.append((b, t))
        p = progress(t, b)
        pr = props_rs(FIXTURE_PROPS.get(b, {}))
        if p == 0.0:
            w('    $never!(%s__%s, "%s", %s, "%s");' % (b, t, b, pr, t))
        elif p >= 1.0:
            w('    $instant!(%s__%s, "%s", %s, "%s");' % (b, t, b, pr, t))
        else:
            w('    $timed!(%s__%s, "%s", %s, "%s", %d);' % (b, t, b, pr, t, stop_ticks(p)))
w("} }")
w("pub(crate) use for_each_mining_case;")
w("")
# Drops: every case above, plus slab/door/bed state variants.
w("/// Generated drop cases from loot_table/blocks/<block>.json evaluated for a")
w("/// player break without enchantments and without explosion:")
w("/// `drop_case!(fn, block, &[(prop, value)], tool, n, &[(item, count)])` where n is")
w("/// the STOP tick count (-1: breaks on START).")
w("/// Blocks whose table is not deterministic under those conditions are omitted")
w("/// (listed in NONDETERMINISTIC).")
w("macro_rules! for_each_drop_case { ($m:ident) => {")
nondet = []
drop_cases = []
variants = {"stone_slab": [{"type": "double"}], "oak_slab": [{"type": "double"}, {"type": "top"}]}
for b in ALL:
    if b == "bedrock" or b in TWO_PART:
        continue  # unbreakable (destroyTime -1) / two-part blocks (hand-written)
    dflt = defaults_of(b)
    for props in [FIXTURE_PROPS.get(b, {})] + variants.get(b, []):
        for t in tools_for(b):
            try:
                drops = loot(b, props, t, dflt)
            except Nondet as e:
                nondet.append((b, t, str(e)))
                continue
            f = facts[b]
            if f["requires_tool"] and not correct_for_drops(t, b):
                # ServerPlayerGameMode.destroyBlock: playerDestroy only if hasCorrectToolForDrops.
                drops = []
            sfx = "".join("_%s_%s" % (k, v) for k, v in props.items())
            name = "%s%s__%s" % (b, sfx, t)
            drop_cases.append(name)
            p = progress(t, b)
            n = -1 if p >= 1.0 else stop_ticks(p)
            w('    $m!(%s, "%s", &[%s], "%s", %d, &[%s]);' % (
                name, b, ", ".join('("%s", "%s")' % kv for kv in props.items()), t, n,
                ", ".join('("%s", %d)' % d for d in drops)))
w("} }")
w("pub(crate) use for_each_drop_case;")
w("")
w("/// (block, tool, reason) pairs without a drop test: loot not deterministic.")
w("pub const NONDETERMINISTIC: &[(&str, &str, &str)] = &[")
for b, t, r in nondet:
    w('    ("%s", "%s", "%s"),' % (b, t, r))
w("];")
w("")
# Durability per tool: ToolMaterial durability (max_damage)
w("/// `ToolMaterial` durability (max_damage) per material prefix.")
w("pub const MATERIAL_DURABILITY: &[(&str, i32)] = &[%s];" % ", ".join('("%s", %d)' % (m, v[1]) for m, v in MATERIALS.items()))
open(OUT, "w").write("\n".join(lines) + "\n")
print("facts", len(ALL), "mining cases", len(cases), "drop cases", len(drop_cases), "nondet", len(nondet), file=sys.stderr)
for b in ALL:
    print(b, facts[b], file=sys.stderr)
