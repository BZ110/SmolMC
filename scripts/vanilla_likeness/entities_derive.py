#!/usr/bin/env python3
"""Derive vanilla mob facts for the vanilla-likeness `entities` area.

Reads ONLY the decompiled vanilla 26.3 sources and data under `unz/`:
- unz/net/minecraft/world/entity/EntityTypes.java
- unz/net/minecraft/world/entity/EntityType.java (builder defaults: clientTrackingRange=5, allowedInPeaceful=true, summon=true, fireImmune=false)
- unz/net/minecraft/world/entity/ai/attributes/Attributes.java
- unz/net/minecraft/world/entity/ai/attributes/DefaultAttributes.java
- unz/net/minecraft/world/entity/**/*.java (`create*Attributes()` builders)
- unz/data/minecraft/loot_table/entities/**/*.json

Writes crates/sessions/src/vanilla_likeness/entities/generated_mobs.rs.
"""
import json
import os
import re

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
UNZ = os.path.join(ROOT, "unz")
SRC = os.path.join(UNZ, "net", "minecraft", "world", "entity")
DATA = os.path.join(UNZ, "data", "minecraft")
OUT = os.path.join(
    ROOT,
    "crates",
    "sessions",
    "src",
    "vanilla_likeness",
    "entities",
    "generated_mobs.rs",
)

# 1. Parse Attributes.java for default attribute values.
attr_java = open(os.path.join(SRC, "ai/attributes/Attributes.java")).read()
ATTR_DEFAULTS = {}
for m in re.finditer(
    r'public static final Holder<Attribute> ([A-Z0-9_]+) = register\("[^"]+",\s*\(?new RangedAttribute\("[^"]+",\s*([0-9.eE+-]+)D',
    attr_java,
):
    ATTR_DEFAULTS[m.group(1)] = float(m.group(2))

# 2. Index all Java classes under world/entity/ so we know class names, superclasses,
#    and static AttributeSupplier.Builder methods.
class_info = {}  # simple_name -> {"super": str|None, "methods": {name: body}, "path": str}
for dirpath, _, filenames in os.walk(SRC):
    for fn in filenames:
        if not fn.endswith(".java"):
            continue
        p = os.path.join(dirpath, fn)
        txt = open(p).read()
        cm = re.search(
            r"public\s+(?:abstract\s+)?class\s+(\w+)(?:<[^>]+>)?(?:\s+extends\s+(\w+))?",
            txt,
        )
        if not cm:
            continue
        cname = cm.group(1)
        sup = cm.group(2)
        methods = {}
        for mm in re.finditer(
            r"(?:public|protected|private)\s+static\s+AttributeSupplier\.Builder\s+(\w+)\(\)\s*\{(.*?)\n    \}",
            txt,
            re.S,
        ):
            methods[mm.group(1)] = mm.group(2)
        class_info[cname] = {"super": sup, "methods": methods, "path": p}


def is_mob_class(cname):
    cur = cname
    seen = set()
    while cur and cur not in seen:
        if cur == "Mob":
            return True
        seen.add(cur)
        cur = class_info.get(cur, {}).get("super")
    return False


def resolve_attributes(cname, mname, depth=0):
    if depth > 12:
        raise RuntimeError(f"attribute chain too deep: {cname}.{mname}")
    body = class_info[cname]["methods"].get(mname)
    if body is None:
        # Check superclass if static method inherited
        sup = class_info[cname].get("super")
        if sup and sup in class_info:
            return resolve_attributes(sup, mname, depth + 1)
        raise RuntimeError(f"missing {cname}.{mname}()")
    # Base expression: either AttributeSupplier.builder(), Class.method(), or method()
    attrs = {}
    bm = re.search(r"return\s+(?:(\w+)\.)?(\w+)\(\)", body)
    if bm:
        base_cls = bm.group(1) or cname
        base_m = bm.group(2)
        if not (base_cls == "AttributeSupplier" and base_m == "builder"):
            attrs = resolve_attributes(base_cls, base_m, depth + 1)
    # Apply .add(Attributes.X[, val])
    for am in re.finditer(r"\.add\(Attributes\.([A-Z0-9_]+)(?:,\s*([^)]+))?\)", body):
        attr_name = am.group(1)
        val_expr = am.group(2)
        if val_expr is None:
            val = ATTR_DEFAULTS[attr_name]
        else:
            v = val_expr.strip().rstrip("DFdf")
            # Strip casts like (double) 0.2F
            v = re.sub(r"\(double\)\s*", "", v)
            val = float(v.rstrip("DFdf"))
        attrs[attr_name] = val
    return attrs


def resolve_xp(cname, depth=0):
    """`Mob.xpReward` is set by a `this.xpReward = <literal>;` in the class
    constructor (e.g. `Blaze`: 10, `Ghast`: 5). Walk up the superclass chain
    for the first literal; babies/modifiers are not modelled here."""
    if depth > 12 or cname not in class_info:
        return None
    body_txt = open(class_info[cname]["path"]).read()
    m = re.search(r"this\.xpReward\s*=\s*(\d+)\s*;", body_txt)
    if m:
        return int(m.group(1))
    sup = class_info[cname].get("super")
    if sup:
        return resolve_xp(sup, depth + 1)
    return None


# 3. Parse DefaultAttributes.java: EntityTypes.XYZ -> (ClassName, methodName)
def_attr_java = open(os.path.join(SRC, "ai/attributes/DefaultAttributes.java")).read()
DEFAULT_ATTR_CALL = {}
for m in re.finditer(
    r"\.put\(EntityTypes\.([A-Z0-9_]+),\s*(\w+)\.(\w+)\(\)\.build\(\)\)",
    def_attr_java,
):
    DEFAULT_ATTR_CALL[m.group(1)] = (m.group(2), m.group(3))

# 4. Parse EntityTypes.java
# `network_id` is the 0-based registration index (the `ENTITY_TYPES` registry
# ordinal MC assigns on the wire), verified against crates/protocol-777/src/
# pvp.rs constants (COW 30, PIG 101, SHEEP 114, SKELETON 118, BLAZE 14,
# ZOMBIE 154, WITHER 149, WARDEN 146).
et_java = open(os.path.join(SRC, "EntityTypes.java")).read()
ENTITY_TYPES = {}
for network_id, m in enumerate(
    re.finditer(
        r"public static final EntityType<([\w.]+)>\s+([A-Z0-9_]+)\s*=\s*register\(EntityTypeIds\.([A-Z0-9_]+),\s*(.*?)\);",
        et_java,
        re.S,
    )
):
    java_type = m.group(1).split(".")[-1]
    const_name = m.group(2)
    expr = m.group(4)
    cat_m = re.search(r"MobCategory\.([A-Z_]+)", expr)
    category = cat_m.group(1) if cat_m else "MISC"
    summon = ".noSummon()" not in expr
    fire_immune = ".fireImmune()" in expr
    allowed_peaceful = ".notInPeaceful()" not in expr
    no_loot = ".noLootTable()" in expr
    ctr_m = re.search(r"\.clientTrackingRange\((\d+)\)", expr)
    # EntityType.Builder constructor sets clientTrackingRange = 5
    client_tracking_range = int(ctr_m.group(1)) if ctr_m else 5
    sized_m = re.search(r"\.sized\(([0-9.eE+F]+)F?,\s*([0-9.eE+F]+)F?\)", expr)
    width = float(sized_m.group(1).rstrip("Ff")) if sized_m else 0.6
    height = float(sized_m.group(2).rstrip("Ff")) if sized_m else 1.8
    eye_m = re.search(r"\.eyeHeight\(([0-9.eE+F]+)F?\)", expr)
    eye_height = float(eye_m.group(1).rstrip("Ff")) if eye_m else height * 0.85
    ENTITY_TYPES[const_name] = {
        "id": const_name.lower(),
        "java_type": java_type,
        "category": category,
        "summon": summon,
        "fire_immune": fire_immune,
        "allowed_in_peaceful": allowed_peaceful,
        "no_loot": no_loot,
        "client_tracking_range": client_tracking_range,
        "network_id": network_id,
        "width": width,
        "height": height,
        "eye_height": eye_height,
    }


# 5. Parse loot tables
def parse_count_modifier(mod, cond):
    lo, hi = 1, 1
    if isinstance(mod, dict):
        mods = [mod]
    elif isinstance(mod, list):
        mods = mod
    else:
        mods = []
    for fn in mods:
        if fn.get("type") == "minecraft:set_count":
            c = fn.get("count")
            if isinstance(c, (int, float)):
                lo = hi = max(0, int(c))
            elif isinstance(c, dict) and c.get("type") == "minecraft:uniform":
                lo = max(0, int(c.get("min", 0)))
                hi = max(0, int(c.get("max", 0)))
    if cond:
        lo = 0
    return lo, hi


def collect_loot_entries(lt_rel_path, conditional=False, depth=0):
    if depth > 4:
        return []
    path = os.path.join(DATA, "loot_table", f"{lt_rel_path}.json")
    if not os.path.exists(path):
        return []
    data = json.load(open(path))
    out = {}  # item -> [min, max]

    def add(item, lo, hi):
        if item not in out:
            out[item] = [lo, hi]
        else:
            out[item][0] = min(out[item][0], lo)
            out[item][1] = max(out[item][1], hi)

    def walk_entry(entry, cond):
        etype = entry.get("type", "")
        econd = cond or ("condition" in entry)
        if etype == "minecraft:item":
            name = entry["name"].removeprefix("minecraft:")
            lo, hi = parse_count_modifier(entry.get("modifier"), econd)
            add(name, lo, hi)
        elif etype == "minecraft:loot_table":
            val = entry.get("value", "")
            if isinstance(val, str) and val.startswith("minecraft:"):
                sub = val.removeprefix("minecraft:")
                for item, lo, hi in collect_loot_entries(sub, econd, depth + 1):
                    add(item, 0 if econd else lo, hi)
        elif etype in ("minecraft:alternatives", "minecraft:group", "minecraft:sequence"):
            for child in entry.get("children", []):
                walk_entry(child, True if etype == "minecraft:alternatives" else econd)

    for pool in data.get("pools", []):
        pcond = conditional or ("condition" in pool)
        rolls = pool.get("rolls", 1)
        r_min = rolls if isinstance(rolls, int) else int(rolls.get("min", 0)) if isinstance(rolls, dict) else 1
        r_max = rolls if isinstance(rolls, int) else int(rolls.get("max", 1)) if isinstance(rolls, dict) else 1
        for entry in pool.get("entries", []):
            # Track per-entry with pool rolls scaling
            sub_items = {}
            etype = entry.get("type", "")
            if etype == "minecraft:item":
                econd = pcond or ("condition" in entry)
                name = entry["name"].removeprefix("minecraft:")
                lo, hi = parse_count_modifier(entry.get("modifier"), econd)
                add(name, lo * r_min, hi * r_max)
            else:
                walk_entry(entry, pcond)
    return [(k, v[0], v[1]) for k, v in sorted(out.items())]


# 6. Collect all summonable mobs
mobs = []
for const_name in sorted(ENTITY_TYPES.keys()):
    et = ENTITY_TYPES[const_name]
    if not et["summon"]:
        continue
    if const_name not in DEFAULT_ATTR_CALL:
        continue
    if not is_mob_class(et["java_type"]):
        continue
    cls, method = DEFAULT_ATTR_CALL[const_name]
    attrs = resolve_attributes(cls, method)
    loot = [] if et["no_loot"] else collect_loot_entries(f"entities/{et['id']}")
    max_health = attrs.get("MAX_HEALTH", ATTR_DEFAULTS["MAX_HEALTH"])
    # Spawn-time randomized families (kept in sync with entity_specs_derive.py):
    # AbstractHorse rolls [15,30] (llama family too); AbstractCubeMob size^2.
    # SmolMC pins horse/llama 15, cube size 2 -> 4.
    _chain = []
    _cur = et["java_type"]
    while _cur and _cur in class_info and _cur not in _chain:
        _chain.append(_cur)
        _cur = class_info[_cur].get("super")
    if "AbstractHorse" in _chain or et["id"] in ("llama", "trader_llama"):
        max_health = 15.0
    if "AbstractCubeMob" in _chain:
        max_health = 4.0
    mobs.append(
        {
            "id": et["id"],
            "entity_type": f"minecraft:{et['id']}",
            "network_id": et["network_id"],
            "width": et["width"],
            "height": et["height"],
            "eye_height": et["eye_height"],
            "xp": resolve_xp(cls),
            "max_health": max_health,
            "attack_damage": attrs.get("ATTACK_DAMAGE", ATTR_DEFAULTS["ATTACK_DAMAGE"]),
            "movement_speed": attrs.get("MOVEMENT_SPEED", ATTR_DEFAULTS["MOVEMENT_SPEED"]),
            "armor": attrs.get("ARMOR", ATTR_DEFAULTS["ARMOR"]),
            "is_monster": et["category"] == "MONSTER",
            "fire_immune": et["fire_immune"],
            "allowed_in_peaceful": et["allowed_in_peaceful"],
            "client_tracking_range": et["client_tracking_range"],
            "loot": loot,
        }
    )

assert len(mobs) >= 35, f"expected >= 35 summonable mobs, got {len(mobs)}"

lines = [
    "// @generated by scripts/vanilla_likeness/entities_derive.py from unz/ (MC 26.3).",
    "// Do not hand-edit.",
    "",
    "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
    "pub struct LootBound {",
    "    pub item: &'static str,",
    "    pub min: i32,",
    "    pub max: i32,",
    "}",
    "",
    "#[derive(Debug, Clone, Copy)]",
    "pub struct MobSpec {",
    "    pub id: &'static str,",
    "    pub entity_type: &'static str,",
    "    pub network_id: i32,",
    "    pub width: f64,",
    "    pub height: f64,",
    "    pub eye_height: f64,",
    "    pub xp: Option<i32>,",
    "    pub max_health: f32,",
    "    pub attack_damage: f32,",
    "    pub movement_speed: f32,",
    "    pub armor: f32,",
    "    pub is_monster: bool,",
    "    pub fire_immune: bool,",
    "    pub allowed_in_peaceful: bool,",
    "    pub client_tracking_range: i32,",
    "    pub loot: &'static [LootBound],",
    "}",
    "",
    "pub const SUMMONABLE_MOBS: &[MobSpec] = &[",
]

for m in mobs:
    loot_str = ", ".join(
        f'LootBound {{ item: "{item}", min: {lo}, max: {hi} }}'
        for item, lo, hi in m["loot"]
    )
    lines.append("    MobSpec {")
    lines.append(f'        id: "{m["id"]}",')
    lines.append(f'        entity_type: "{m["entity_type"]}",')
    lines.append(f'        network_id: {m["network_id"]},')
    lines.append(f'        width: {m["width"]:.6},')
    lines.append(f'        height: {m["height"]:.6},')
    lines.append(f'        eye_height: {m["eye_height"]:.6},')
    xp = m["xp"]
    lines.append(f'        xp: {"None" if xp is None else f"Some({xp})"},')
    lines.append(f'        max_health: {m["max_health"]:.6f},')
    lines.append(f'        attack_damage: {m["attack_damage"]:.6f},')
    lines.append(f'        movement_speed: {m["movement_speed"]:.6f},')
    lines.append(f'        armor: {m["armor"]:.6f},')
    lines.append(f'        is_monster: {"true" if m["is_monster"] else "false"},')
    lines.append(f'        fire_immune: {"true" if m["fire_immune"] else "false"},')
    lines.append(f'        allowed_in_peaceful: {"true" if m["allowed_in_peaceful"] else "false"},')
    lines.append(f'        client_tracking_range: {m["client_tracking_range"]},')
    lines.append(f"        loot: &[{loot_str}],")
    lines.append("    },")

lines.append("];")
lines.append("")
lines.append("pub fn mob_spec(id: &str) -> &'static MobSpec {")
lines.append("    SUMMONABLE_MOBS")
lines.append("        .iter()")
lines.append("        .find(|m| m.id == id)")
lines.append('        .unwrap_or_else(|| panic!("no generated MobSpec for {id:?}"))')
lines.append("}")
lines.append("")

os.makedirs(os.path.dirname(OUT), exist_ok=True)
with open(OUT, "w") as f:
    f.write("\n".join(lines))

print(f"Generated {len(mobs)} summonable mobs -> {OUT}")
