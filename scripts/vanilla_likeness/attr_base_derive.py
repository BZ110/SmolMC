#!/usr/bin/env python3
"""Derive the per-species ATTRIBUTE-SUPPLIER base-value matrix for the
vanilla-likeness `entities` attr_base slice (H3 attribute system).

Reads ONLY the decompiled vanilla 26.3 sources under `unz/`:
- unz/net/minecraft/world/entity/ai/attributes/Attributes.java
  (registry name, default, min, max, syncable per attribute)
- unz/net/minecraft/world/entity/ai/attributes/DefaultAttributes.java
  (EntityType -> create*Attributes() supplier mapping)
- unz/net/minecraft/world/entity/**/*.java (class hierarchy + the
  `static AttributeSupplier.Builder create*Attributes()` chains)
- unz/net/minecraft/world/entity/EntityTypes.java + EntityTypeIds.java
  (registered id per EntityType constant)
- unz/assets/minecraft/lang/en_us.json (server-console rendering of the
  entity display name used in `/attribute` feedback; the message plumbing
  itself is unz/net/minecraft/network/chat/contents/TranslatableContents.java
  `getArgument` -> `arg.toString()`)

Writes crates/sessions/src/vanilla_likeness/entities/attr_base_rows.rs.
Idempotent: sorted output, fixed formatting; rerunning produces identical
bytes (verified by the caller with sha256).

Unlike entities_derive.py (MobSpec), this script does NOT fall back to the
attribute default when a supplier chain omits an attribute: supplier
membership is part of the contract (a `/attribute <target> <attr> base get`
on an attribute absent from the supplier must fail with
commands.attribute.failed.no_attribute).
"""
import json
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
UNZ = os.path.join(ROOT, "unz")
SRC = os.path.join(UNZ, "net", "minecraft", "world", "entity")
OUT = os.path.join(
    ROOT,
    "crates",
    "sessions",
    "src",
    "vanilla_likeness",
    "entities",
    "attr_base_rows.rs",
)


def die(msg):
    print(f"FATAL: {msg}", file=sys.stderr)
    sys.exit(1)


# ---------------------------------------------------------------- Java doubles
# `Double.toString` rendering, as used by
# unz/net/minecraft/network/chat/contents/TranslatableContents.java
# `getArgument` (`FormattedText.of(arg.toString())`) and by
# unz/net/minecraft/nbt/StringTagVisitor/TextComponentTagVisitor number
# rendering (`String.valueOf(double)`).
from decimal import Decimal


def java_double_to_string(v: float) -> str:
    if v != v:
        return "NaN"
    if v == float("inf"):
        return "Infinity"
    if v == float("-inf"):
        return "-Infinity"
    neg = v < 0.0 or (v == 0.0 and str(v).startswith("-"))
    a = abs(v)
    # Shortest decimal that round-trips (repr is exactly that in Python).
    sign, digits, exp = Decimal(repr(a)).as_tuple()
    dig = list(digits)
    while len(dig) > 1 and dig[-1] == 0:
        dig.pop()
        exp += 1
    while dig and dig[0] == 0:
        dig.pop(0)
        exp += 1
    if not dig:
        dig = [0]
    # value = 0.<dig> * 10^point
    point = len(dig) + exp
    s_digits = "".join(map(str, dig)).rstrip("0") or "0"
    exp10 = point - 1
    # Java switches to scientific form when the magnitude is >= 1e7 or < 1e-3.
    if exp10 >= 7 or exp10 < -3:
        mant = s_digits[0] + ("." + s_digits[1:] if len(s_digits) > 1 else ".0")
        return ("-" if neg else "") + f"{mant}E{exp10}"
    if point <= 0:
        s = "0." + "0" * (-point) + s_digits
    elif point >= len(s_digits):
        s = s_digits + "0" * (point - len(s_digits)) + ".0"
    else:
        s = s_digits[:point] + "." + s_digits[point:]
    return ("-" if neg else "") + s


def selftest_java_double():
    vectors = {
        2.0: "2.0",
        15.0: "15.0",
        7.5: "7.5",
        8.75: "8.75",
        0.0: "0.0",
        -5.0: "-5.0",
        1024.0: "1024.0",
        0.05: "0.05",
        0.25: "0.25",
        0.375: "0.375",
        0.1 + 0.2: "0.30000000000000004",
        6.0e7: "6.0E7",
        1e-4: "1.0E-4",
        0.001: "0.001",
        9999999.0: "9999999.0",
        10000000.0: "1.0E7",
        0.23000000417232513: "0.23000000417232513",
        0.20000000298023224: "0.20000000298023224",
        1.100000023841858: "1.100000023841858",
        0.4000000059604645: "0.4000000059604645",
        0.41999998688697815: "0.41999998688697815",
    }
    for v, want in vectors.items():
        got = java_double_to_string(v)
        if got != want:
            die(f"java_double_to_string({v!r}) = {got!r}, want {want!r}")
    # Every vector must round-trip through Python's parser unchanged.
    for v in vectors:
        if float(java_double_to_string(v)) != v:
            die(f"round-trip failure for {v!r}")


selftest_java_double()


def lit_to_float(lit: str) -> float:
    """Parse a Java double literal like `0.25D`, `6.0E7D`, `35.0D`."""
    m = re.fullmatch(r"([0-9.eE+-]+)[DdFf]?", lit.strip())
    if not m:
        die(f"unparsable double literal {lit!r}")
    return float(m.group(1))


def rlit(lit: str) -> str:
    """Rust f64 literal for a Java double literal (`0.25D` -> `0.25f64`)."""
    return lit.strip().rstrip("DdFf") + "f64"


# ---------------------------------------------------------------- Attributes
attr_java = open(os.path.join(SRC, "ai/attributes/Attributes.java")).read()
ATTRS = {}  # registry name -> dict(default, min, max, syncable, const)
for line in attr_java.splitlines():
    m = re.search(r'register\("([a-z0-9_]+)",', line)
    if not m:
        continue
    ra = re.search(
        r'new RangedAttribute\("attribute\.name\.[^"]+",\s*([0-9.eE+-]+)D,\s*([0-9.eE+-]+)D,\s*([0-9.eE+-]+)D\)',
        line,
    )
    if not ra:
        continue
    const = re.search(r"Holder<Attribute>\s+([A-Z0-9_]+)\s*=", line).group(1)
    ATTRS[m.group(1)] = {
        "const": const,
        "default": ra.group(1),
        "min": ra.group(2),
        "max": ra.group(3),
        "syncable": "setSyncable(true)" in line,
    }

if len(ATTRS) != 40:
    die(f"expected 40 attribute registrations, parsed {len(ATTRS)}: {sorted(ATTRS)}")
nonsync = sorted(n for n, a in ATTRS.items() if not a["syncable"])
want_nonsync = [
    "attack_damage",
    "attack_knockback",
    "follow_range",
    "knockback_resistance",
    "spawn_reinforcements",
    "tempt_range",
    "waypoint_receive_range",
    "waypoint_transmit_range",
]
if nonsync != want_nonsync:
    die(f"non-syncable set mismatch: {nonsync}")

CONST_TO_NAME = {a["const"]: n for n, a in ATTRS.items()}

# ---------------------------------------------------------------- class index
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
            methods[mm.group(1)] = (mm.group(2), p)
        class_info[cname] = {"super": sup, "methods": methods}

ADD_RE = re.compile(r"\.add\(Attributes\.([A-Z0-9_]+)(?:,\s*([^)]+?))?\)")
RET_RE = re.compile(r"return\s+(?:(\w+)\.)?(\w+)\(\)")


def resolve(cname: str, mname: str, depth: int = 0, chain=None):
    """Resolve a create*Attributes() chain to {registry name: literal}."""
    if depth > 12:
        die(f"attribute chain too deep: {cname}.{mname}")
    if chain is None:
        chain = []
    info = class_info.get(cname)
    if info is None:
        die(f"class {cname} not indexed")
    entry = info["methods"].get(mname)
    if entry is None:
        sup = info.get("super")
        if sup and sup in class_info and sup in chain:
            die(f"cycle resolving {cname}.{mname}")
        if sup and sup in class_info:
            return resolve(sup, mname, depth + 1, chain + [f"{cname}.{mname}"])
        die(f"missing {cname}.{mname}()")
    body, path = entry
    attrs = {}
    rm = RET_RE.search(body)
    if not rm:
        die(f"no `return X.y()` in {cname}.{mname}")
    base_cls, base_m = rm.group(1) or cname, rm.group(2)
    if not (base_cls == "AttributeSupplier" and base_m == "builder"):
        inherited = resolve(base_cls, base_m, depth + 1, chain + [f"{cname}.{mname}"])
        attrs.update(inherited)
    for am in ADD_RE.finditer(body):
        const, val = am.group(1), am.group(2)
        name = CONST_TO_NAME.get(const)
        if name is None:
            die(f"{cname}.{mname}: unknown Attributes constant {const}")
        if val is None:
            attrs[name] = (ATTRS[name]["default"], f"{cname}.{mname} (attribute default)")
        else:
            v = val.strip()
            # Accept `(double) 0.2F`-style casts if they ever appear.
            v = re.sub(r"^\(double\)\s*", "", v)
            attrs[name] = (v, f"{cname}.{mname}")
    return attrs


# ---------------------------------------------------------------- DefaultAttributes
def_attr_java = open(os.path.join(SRC, "ai/attributes/DefaultAttributes.java")).read()
SUPPLIER_CALL = {}
for m in re.finditer(
    r"\.put\(EntityTypes\.([A-Z0-9_]+),\s*(\w+)\.(\w+)\(\)\.build\(\)\)", def_attr_java
):
    SUPPLIER_CALL[m.group(1)] = (m.group(2), m.group(3))

# ---------------------------------------------------------------- EntityTypes
et_java = open(os.path.join(SRC, "EntityTypes.java")).read()
id_java = open(os.path.join(SRC, "EntityTypeIds.java")).read()
KEY_IDS = dict(
    (m.group(1), m.group(2))
    for m in re.finditer(
        r'ResourceKey<EntityType<\?>>\s+([A-Z0-9_]+)\s*=\s*create\("([a-z0-9_]+)"\)', id_java
    )
)
ENTITY_TYPES = {}
for m in re.finditer(
    r"public static final EntityType<([\w.]+)>\s+([A-Z0-9_]+)\s*=\s*register\(EntityTypeIds\.([A-Z0-9_]+),\s*(.*?)\);",
    et_java,
    re.S,
):
    java_type = m.group(1).split(".")[-1]
    const_name, key_const, expr = m.group(2), m.group(3), m.group(4)
    if key_const not in KEY_IDS:
        die(f"EntityTypeIds has no {key_const}")
    ENTITY_TYPES[const_name] = {
        "id": KEY_IDS[key_const],
        "java_type": java_type,
        "summon": ".noSummon()" not in expr,
    }


def is_mob_class(cname):
    cur, seen = cname, set()
    while cur and cur not in seen:
        if cur == "Mob":
            return True
        seen.add(cur)
        cur = class_info.get(cur, {}).get("super")
    return False


# ---------------------------------------------------------------- lang display names
lang = json.load(open(os.path.join(UNZ, "assets", "minecraft", "lang", "en_us.json")))

# ---------------------------------------------------------------- collect species
species = []
for const_name in sorted(ENTITY_TYPES):
    et = ENTITY_TYPES[const_name]
    if not et["summon"]:
        continue
    if const_name not in SUPPLIER_CALL:
        continue
    if not is_mob_class(et["java_type"]):
        continue
    cls, method = SUPPLIER_CALL[const_name]
    attrs = resolve(cls, method)
    # Cross-check the chain root actually resolved (fail loudly on gaps).
    for required in ("max_health", "movement_speed", "armor"):
        if required not in attrs:
            die(f"{et['id']}: supplier chain lacks {required}")
    display = lang.get(f"entity.minecraft.{et['id']}")
    if display is None:
        die(f"{et['id']}: no en_us display name")
    rows = []
    for name in sorted(attrs):
        lit, where = attrs[name]
        f = lit_to_float(lit)
        cons = java_double_to_string(f)
        if cons != lit.strip().rstrip("DdFf"):
            die(f"{et['id']} {name}: literal {lit!r} is not canonical Double.toString ({cons!r})")
        rows.append((name, lit, f, cons, where))
    species.append(
        {
            "id": et["id"],
            "entity_type": f"minecraft:{et['id']}",
            "display": display,
            "root": f"{cls}.{method}",
            "attrs": rows,
        }
    )

if len(species) != 90:
    die(f"expected 90 summonable supplier species, got {len(species)}")

# Player row (Player.createAttributes) for the player-side negative tests.
player_attrs = resolve("Player", "createAttributes")
prows = []
for name in sorted(player_attrs):
    lit, where = player_attrs[name]
    f = lit_to_float(lit)
    cons = java_double_to_string(f)
    if cons != lit.strip().rstrip("DdFf"):
        die(f"player {name}: literal {lit!r} is not canonical Double.toString ({cons!r})")
    prows.append((name, lit, f, cons, where))

# ---------------------------------------------------------------- emit Rust
def rstr(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


lines = [
    "// @generated by scripts/vanilla_likeness/attr_base_derive.py from unz/ (MC 26.3).",
    "// Do not hand-edit. Inputs: Attributes.java, DefaultAttributes.java,",
    "// world/entity/**/*.java create*Attributes chains, EntityTypes.java,",
    "// EntityTypeIds.java, assets/minecraft/lang/en_us.json (display names).",
    "//",
    "// `base` is the exact double the supplier carries (the Java literal from",
    "// the create*Attributes chain, widened with Java decimal->double parsing).",
    "// `base_console` is `Double.toString(base)` — the rendering the dedicated",
    "// server console shows for `/attribute ... base get` success feedback",
    "// (TranslatableContents.getArgument -> arg.toString(); lang template in",
    "// assets/minecraft/lang/en_us.json).",
    "",
    "/// One `Attributes.java` registration fact.",
    "#[derive(Debug, Clone, Copy, PartialEq)]",
    "pub struct AttrMeta {",
    "    /// Registry name (the `register(\"name\", ...)` string).",
    "    pub name: &'static str,",
    "    pub default: f64,",
    "    pub min: f64,",
    "    pub max: f64,",
    "    /// `setSyncable(true)` present — the only attributes",
    "    /// `AttributeMap.getSyncableAttributes` may put on the wire.",
    "    pub syncable: bool,",
    "}",
    "",
    "/// `Attributes.java`: 40 registrations, sorted by registry name.",
    "pub static ATTRIBUTE_META: &[AttrMeta] = &[",
]
for name in sorted(ATTRS):
    a = ATTRS[name]
    lines.append("    AttrMeta {")
    lines.append(f"        name: {rstr(name)},")
    lines.append(f"        default: {rlit(a['default'])},")
    lines.append(f"        min: {rlit(a['min'])},")
    lines.append(f"        max: {rlit(a['max'])},")
    lines.append(f"        syncable: {'true' if a['syncable'] else 'false'},")
    lines.append("    },")
lines.append("];")
lines.append("")
lines.append("/// One supplier entry: attribute registry name + exact base value.")
lines.append("#[derive(Debug, Clone, Copy, PartialEq)]")
lines.append("pub struct SupplierAttr {")
lines.append("    pub attr: &'static str,")
lines.append("    pub base: f64,")
lines.append("    /// `Double.toString(base)` for console-feedback assertions.")
lines.append("    pub base_console: &'static str,")
lines.append("}")
lines.append("")
lines.append("/// One entity type's resolved `DefaultAttributes` supplier.")
lines.append("#[derive(Debug, Clone, Copy)]")
lines.append("pub struct SpeciesAttrs {")
lines.append("    pub id: &'static str,")
lines.append("    pub entity_type: &'static str,")
lines.append("    /// en_us rendering of `entity.minecraft.<id>` (console entity name).")
lines.append("    pub display_name: &'static str,")
lines.append("    /// The `DefaultAttributes.SUPPLIERS` chain root (`Class.method`).")
lines.append("    pub chain_root: &'static str,")
lines.append("    /// Supplier entries sorted by attribute name.")
lines.append("    pub attrs: &'static [SupplierAttr],")
lines.append("}")
lines.append("")
lines.append("/// The 90 summonable Mob entity types with a",)
lines.append("/// `DefaultAttributes.SUPPLIERS` entry, sorted by id.")
lines.append("pub static SPECIES_ATTRS: &[SpeciesAttrs] = &[")
for sp in species:
    lines.append(f"    // {sp['id']}: {sp['root']}")
    lines.append("    SpeciesAttrs {")
    lines.append(f"        id: {rstr(sp['id'])},")
    lines.append(f"        entity_type: {rstr(sp['entity_type'])},")
    lines.append(f"        display_name: {rstr(sp['display'])},")
    lines.append(f"        chain_root: {rstr(sp['root'])},")
    lines.append("        attrs: &[")
    for name, lit, f, cons, where in sp["attrs"]:
        lines.append(
            f"            // {name} = {lit}  ({where})",
        )
        lines.append("            SupplierAttr {")
        lines.append(f"                attr: {rstr(name)},")
        lines.append(f"                base: {rlit(lit)},")
        lines.append(f"                base_console: {rstr(cons)},")
        lines.append("            },")
    lines.append("        ],")
    lines.append("    },")
lines.append("];")
lines.append("")
lines.append("/// `Player.createAttributes` (the PLAYER supplier row).")
lines.append("pub static PLAYER_ATTRS: &[SupplierAttr] = &[")
for name, lit, f, cons, where in prows:
    lines.append(f"    // {name} = {lit}  ({where})")
    lines.append("    SupplierAttr {")
    lines.append(f"        attr: {rstr(name)},")
    lines.append(f"        base: {rlit(lit)},")
    lines.append(f"        base_console: {rstr(cons)},")
    lines.append("    },")
lines.append("];")
lines.append("")
lines.append("pub fn species_attrs(id: &str) -> &'static SpeciesAttrs {")
lines.append("    SPECIES_ATTRS")
lines.append("        .iter()")
lines.append("        .find(|s| s.id == id)")
lines.append('        .unwrap_or_else(|| panic!("attr_base_rows: no species {id:?}"))')
lines.append("}")
lines.append("")
lines.append("pub fn attr_meta(name: &str) -> &'static AttrMeta {")
lines.append("    ATTRIBUTE_META")
lines.append("        .iter()")
lines.append("        .find(|a| a.name == name)")
lines.append('        .unwrap_or_else(|| panic!("attr_base_rows: no attribute {name:?}"))')
lines.append("}")
lines.append("")

with open(OUT, "w") as fh:
    fh.write("\n".join(lines))

print(f"wrote {OUT}")
print(f"species: {len(species)}  attributes: {len(ATTRS)}  player attrs: {len(prows)}")
print(f"non-syncable: {nonsync}")
# Diagnostics: attack_damage membership spread (for the matrix test docs).
with_ad = [sp["id"] for sp in species if any(a[0] == "attack_damage" for a in sp["attrs"])]
print(f"species with attack_damage in supplier: {len(with_ad)}")
without = [sp["id"] for sp in species if sp["id"] not in with_ad]
print(f"species without: {without}")
