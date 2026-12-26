#!/usr/bin/env python3
"""Derive the PRODUCTION entity spec table for the vanilla-likeness summon
roster.

Reads ONLY the decompiled vanilla 26.3 sources/data under `unz/` (same
sources `entities_derive.py` uses) and writes

    crates/sessions/src/replication/entity_specs.rs

a `pub const ENTITY_SPECS: &[EntitySpec]` table covering every summonable
mob class. `replication/mobs.rs` `MobKind::from_name` falls back to this
table (via `MobKind::Spec(&'static EntitySpec)`) so a `/summon <mob>` for
any registry mob spawns with vanilla attributes, dimensions, network id,
experience and loot bounds without a hand-written enum variant per mob.

`network_id` is the 0-based `EntityTypes.java` registration index (the
`ENTITY_TYPES` registry ordinal MC puts on the wire), verified against the
`crates/protocol-777/src/pvp.rs` ENTITY_* constants.
"""
import json
import os
import re

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
UNZ = os.path.join(ROOT, "unz")
SRC = os.path.join(UNZ, "net", "minecraft", "world", "entity")
DATA = os.path.join(UNZ, "data", "minecraft")
OUT = os.path.join(
    ROOT, "crates", "sessions", "src", "replication", "entity_specs.rs"
)

# 1. Attribute defaults from Attributes.java.
attr_java = open(os.path.join(SRC, "ai/attributes/Attributes.java")).read()
ATTR_DEFAULTS = {}
for m in re.finditer(
    r'public static final Holder<Attribute> ([A-Z0-9_]+) = register\("[^"]+",\s*\(?new RangedAttribute\("[^"]+",\s*([0-9.eE+-]+)D',
    attr_java,
):
    ATTR_DEFAULTS[m.group(1)] = float(m.group(2))

# 2. Index entity classes (name -> super, static AttributeSupplier methods, path).
class_info = {}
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
        class_info[cname] = {"super": sup, "methods": methods, "path": p, "text": txt}


def chain(cname):
    seen = []
    cur = cname
    while cur and cur in class_info and cur not in seen:
        seen.append(cur)
        cur = class_info[cur].get("super")
    return seen


def is_mob_class(cname):
    return "Mob" in chain(cname)


def is_undead(cname):
    return "Undead" in chain(cname) or any(
        c in ("Zombie", "Skeleton", "Stray", "WitherSkeleton", "ZombieVillager",
              "ZombifiedPiglin", "Husk", "Drowned", "Bogged")
        for c in chain(cname)
    )


def resolve_attributes(cname, mname, depth=0):
    if depth > 12:
        raise RuntimeError(f"attribute chain too deep: {cname}.{mname}")
    if cname not in class_info:
        return {}
    body = class_info[cname]["methods"].get(mname)
    if body is None:
        sup = class_info[cname].get("super")
        if sup and sup in class_info:
            return resolve_attributes(sup, mname, depth + 1)
        return {}
    attrs = {}
    bm = re.search(r"return\s+(?:(\w+)\.)?(\w+)\(\)", body)
    if bm:
        base_cls = bm.group(1) or cname
        base_m = bm.group(2)
        if not (base_cls == "AttributeSupplier" and base_m == "builder"):
            attrs = resolve_attributes(base_cls, base_m, depth + 1)
    for am in re.finditer(r"\.add\(Attributes\.([A-Z0-9_]+)(?:,\s*([^)]+))?\)", body):
        attr_name = am.group(1)
        val_expr = am.group(2)
        if val_expr is None:
            val = ATTR_DEFAULTS.get(attr_name, 0.0)
        else:
            v = re.sub(r"\(double\)\s*", "", val_expr.strip().rstrip("DFdf"))
            val = float(v.rstrip("DFdf"))
        attrs[attr_name] = val
    return attrs


def resolve_xp(cname):
    for c in chain(cname):
        m = re.search(r"this\.xpReward\s*=\s*(\d+)\s*;", class_info[c]["text"])
        if m:
            return int(m.group(1))
    return None


# 3. DefaultAttributes.java: EntityTypes.XYZ -> (ClassName, methodName).
def_attr_java = open(os.path.join(SRC, "ai/attributes/DefaultAttributes.java")).read()
DEFAULT_ATTR_CALL = {}
for m in re.finditer(
    r"\.put\(EntityTypes\.([A-Z0-9_]+),\s*(\w+)\.(\w+)\(\)\.build\(\)\)",
    def_attr_java,
):
    DEFAULT_ATTR_CALL[m.group(1)] = (m.group(2), m.group(3))

# 4. EntityTypes.java (registration order = network id).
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
    sized_m = re.search(r"\.sized\(([0-9.eE+F]+)F?,\s*([0-9.eE+F]+)F?\)", expr)
    width = float(sized_m.group(1).rstrip("Ff")) if sized_m else 0.6
    height = float(sized_m.group(2).rstrip("Ff")) if sized_m else 1.8
    eye_m = re.search(r"\.eyeHeight\(([0-9.eE+F]+)F?\)", expr)
    eye_height = float(eye_m.group(1).rstrip("Ff")) if eye_m else height * 0.85
    ENTITY_TYPES[const_name] = {
        "id": const_name.lower(),
        "java_type": java_type,
        "category": category,
        "summon": ".noSummon()" not in expr,
        "fire_immune": ".fireImmune()" in expr,
        "allowed_in_peaceful": ".notInPeaceful()" not in expr,
        "no_loot": ".noLootTable()" in expr,
        "network_id": network_id,
        "width": width,
        "height": height,
        "eye_height": eye_height,
    }


# 5. Loot tables (same logic as entities_derive.py).
def parse_count_modifier(mod, cond):
    lo, hi = 1, 1
    mods = [mod] if isinstance(mod, dict) else (mod if isinstance(mod, list) else [])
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
    path = os.path.join(DATA, "loot_table", "entities", lt_rel_path + ".json")
    if not os.path.exists(path):
        return []
    data = json.load(open(path))
    out = {}

    def add(name, lo, hi):
        cur = out.get(name, (lo, hi))
        out[name] = (min(cur[0], lo), max(cur[1], hi))

    def walk_entry(entry, econd):
        etype = entry.get("type", "")
        if etype == "minecraft:item":
            name = entry["name"].removeprefix("minecraft:")
            lo, hi = parse_count_modifier(entry.get("modifier"), econd)
            add(name, lo, hi)
        elif etype == "minecraft:loot_table":
            sub = entry.get("name", "").removeprefix("minecraft:")
            for item, lo, hi in collect_loot_entries(sub, econd, depth + 1):
                add(item, 0 if econd else lo, hi)
        elif etype in ("minecraft:alternatives", "minecraft:group", "minecraft:sequence"):
            for child in entry.get("children", []):
                walk_entry(child, True if etype == "minecraft:alternatives" else econd)

    for pool in data.get("pools", []):
        pcond = conditional or ("condition" in pool)
        rolls = pool.get("rolls", 1)
        r_min = rolls if isinstance(rolls, int) else (int(rolls.get("min", 0)) if isinstance(rolls, dict) else 1)
        r_max = rolls if isinstance(rolls, int) else (int(rolls.get("max", 0)) if isinstance(rolls, dict) else 1)
        for entry in pool.get("entries", []):
            sub = {}
            etype = entry.get("type", "")
            if etype == "minecraft:item":
                econd = pcond or ("condition" in entry)
                name = entry["name"].removeprefix("minecraft:")
                lo, hi = parse_count_modifier(entry.get("modifier"), econd)
                add(name, lo * r_min, hi * r_max)
            else:
                walk_entry(entry, pcond)
    return [(k, v[0], v[1]) for k, v in sorted(out.items())]


# 6. Collect summonable mob specs.
mobs = []
for const_name in sorted(ENTITY_TYPES.keys()):
    et = ENTITY_TYPES[const_name]
    if not et["summon"]:
        continue
    if const_name not in DEFAULT_ATTR_CALL:
        continue
    cls = et["java_type"]
    if not is_mob_class(cls):
        continue
    method = DEFAULT_ATTR_CALL[const_name][1]
    attrs = resolve_attributes(cls, method)
    loot = [] if et["no_loot"] else collect_loot_entries(f"entities/{et['id']}")
    max_health = attrs.get("MAX_HEALTH", ATTR_DEFAULTS.get("MAX_HEALTH", 1.0))
    # Spawn-time randomized families: vanilla rolls MAX_HEALTH at spawn, not
    # in `createAttributes`. `AbstractHorse.randomizeAttributes` rolls [15,30]
    # (llama family too); `AbstractCubeMob.setSpawnSize` picks size 1/2/4 ->
    # size^2. SmolMC pins the documented base (horse/llama 15, cube size 2 ->
    # 4), matching the explicit `Horse`/`Slime` variants and the
    # `attributes_matrix` accepted sets.
    chain_set = set(chain(cls))
    if "AbstractHorse" in chain_set or et["id"] in ("llama", "trader_llama"):
        max_health = 15.0
    if "AbstractCubeMob" in chain_set:
        max_health = 4.0
    mobs.append(
        {
            "id": et["id"],
            "network_id": et["network_id"],
            "xp": resolve_xp(cls),
            "max_health": max_health,
            "attack_damage": attrs.get("ATTACK_DAMAGE", ATTR_DEFAULTS.get("ATTACK_DAMAGE", 0.0)),
            "movement_speed": attrs.get("MOVEMENT_SPEED", ATTR_DEFAULTS.get("MOVEMENT_SPEED", 0.0)),
            "armor": attrs.get("ARMOR", ATTR_DEFAULTS.get("ARMOR", 0.0)),
            "width": et["width"],
            "height": et["height"],
            "eye_height": et["eye_height"],
            "is_monster": et["category"] == "MONSTER",
            "undead": is_undead(cls),
            "fire_immune": et["fire_immune"],
            "allowed_in_peaceful": et["allowed_in_peaceful"],
            "loot": loot,
        }
    )

assert len(mobs) >= 80, f"expected >= 80 summonable mobs, got {len(mobs)}"

lines = [
    "// @generated by scripts/vanilla_likeness/entity_specs_derive.py from unz/ (MC 26.3).",
    "// Do not hand-edit. Production-side entity facts for the summon roster",
    "// (`MobKind::Spec` fallback). `network_id` is the EntityTypes registration index.",
    "",
    "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
    "pub struct LootBound {",
    "    pub item: &'static str,",
    "    pub min: i32,",
    "    pub max: i32,",
    "}",
    "",
    "#[derive(Debug, Clone, Copy)]",
    "pub struct EntitySpec {",
    "    pub id: &'static str,",
    "    pub network_id: i32,",
    "    pub xp: Option<i32>,",
    "    pub max_health: f32,",
    "    pub attack_damage: f32,",
    "    pub movement_speed: f32,",
    "    pub armor: f32,",
    "    pub width: f64,",
    "    pub height: f64,",
    "    pub eye_height: f64,",
    "    pub is_monster: bool,",
    "    pub undead: bool,",
    "    pub fire_immune: bool,",
    "    pub allowed_in_peaceful: bool,",
    "    pub loot: &'static [LootBound],",
    "}",
    "",
    "// Identity equality on the registry key + wire id; `EntitySpec` carries",
    "// floats so `PartialEq`/`Eq` cannot be derived (and `MobKind` derives both).",
    "impl PartialEq for EntitySpec {",
    "    fn eq(&self, other: &Self) -> bool {",
    "        self.id == other.id && self.network_id == other.network_id",
    "    }",
    "}",
    "impl Eq for EntitySpec {}",
    "",
    "pub const ENTITY_SPECS: &[EntitySpec] = &[",
]
for m in mobs:
    loot_str = ", ".join(
        f'LootBound {{ item: "{item}", min: {lo}, max: {hi} }}' for item, lo, hi in m["loot"]
    )
    xp = m["xp"]
    lines.append("    EntitySpec {")
    lines.append(f'        id: "{m["id"]}",')
    lines.append(f'        network_id: {m["network_id"]},')
    lines.append(f'        xp: {"None" if xp is None else f"Some({xp})"},')
    lines.append(f'        max_health: {m["max_health"]:.6f},')
    lines.append(f'        attack_damage: {m["attack_damage"]:.6f},')
    lines.append(f'        movement_speed: {m["movement_speed"]:.6f},')
    lines.append(f'        armor: {m["armor"]:.6f},')
    lines.append(f'        width: {m["width"]:.6},')
    lines.append(f'        height: {m["height"]:.6},')
    lines.append(f'        eye_height: {m["eye_height"]:.6},')
    lines.append(f'        is_monster: {"true" if m["is_monster"] else "false"},')
    lines.append(f'        undead: {"true" if m["undead"] else "false"},')
    lines.append(f'        fire_immune: {"true" if m["fire_immune"] else "false"},')
    lines.append(f'        allowed_in_peaceful: {"true" if m["allowed_in_peaceful"] else "false"},')
    lines.append(f"        loot: &[{loot_str}],")
    lines.append("    },")
lines.append("];")
lines.append("")
lines.append("pub fn entity_spec(id: &str) -> Option<&'static EntitySpec> {")
lines.append("    ENTITY_SPECS.iter().find(|s| s.id == id)")
lines.append("}")
lines.append("")

os.makedirs(os.path.dirname(OUT), exist_ok=True)
with open(OUT, "w") as f:
    f.write("\n".join(lines))
print(f"Generated {len(mobs)} entity specs -> {OUT}")