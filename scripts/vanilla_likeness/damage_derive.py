#!/usr/bin/env python3
"""Derive vanilla 26.3 damage types and damage-type tags for `combat::damage_matrix`.

Inputs (read-only):
  unz/data/minecraft/damage_type/*.json        (51 damage type definitions)
  unz/data/minecraft/tags/damage_type/*.json   (36 damage type tags, recursive)
  unz/net/minecraft/world/damagesource/DamageTypes.java (cross-check)

Output:
  crates/sessions/src/vanilla_likeness/combat/generated_damage_types.rs
"""
import argparse
import json
import re
from pathlib import Path


def strip_ns(name: str) -> str:
    return name.split(":", 1)[1] if ":" in name else name


def resolve_tag(tag_name: str, raw_tags: dict[str, list[str]], valid_types: set[str], stack: tuple[str, ...] = ()) -> list[str]:
    if tag_name in stack:
        raise ValueError(f"cycle in damage_type tags: {' -> '.join(stack + (tag_name,))}")
    members: set[str] = set()
    for entry in raw_tags[tag_name]:
        if entry.startswith("#"):
            ref = strip_ns(entry[1:])
            if ref not in raw_tags:
                raise KeyError(f"missing referenced damage_type tag {entry} in {tag_name}")
            members.update(resolve_tag(ref, raw_tags, valid_types, stack + (tag_name,)))
        else:
            dt = strip_ns(entry)
            if dt not in valid_types:
                raise KeyError(f"unknown damage_type {entry} in tag {tag_name}")
            members.add(dt)
    return sorted(members)


def parse_damage_types_java(java_path: Path) -> dict[str, float]:
    text = java_path.read_text(encoding="utf-8")
    keys: dict[str, str] = {}
    for m in re.finditer(
        r'ResourceKey<DamageType>\s+(\w+)\s*=\s*ResourceKey\.create\(Registries\.DAMAGE_TYPE,\s*Identifier\.withDefaultNamespace\("([^"]+)"\)\);',
        text,
    ):
        keys[m.group(1)] = m.group(2)

    exhaustions: dict[str, float] = {}
    for m in re.finditer(
        r'context\.register\(DamageTypes\.(\w+),\s*new\s+DamageType\("[^"]+",(?:\s*DamageScaling\.\w+,)?\s*([0-9.]+)F',
        text,
    ):
        const_name, exh_str = m.group(1), m.group(2)
        if const_name not in keys:
            raise KeyError(f"DamageTypes.{const_name} missing ResourceKey declaration")
        exhaustions[keys[const_name]] = float(exh_str)

    if set(keys.values()) != set(exhaustions.keys()):
        missing = sorted(set(keys.values()) ^ set(exhaustions.keys()))
        raise ValueError(f"DamageTypes.java key/bootstrap mismatch: {missing}")
    return exhaustions


def fmt_f32(val: float) -> str:
    s = repr(float(val))
    if "." not in s and "e" not in s and "E" not in s:
        s += ".0"
    return f"{s}f32"


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--unz", type=Path, default=Path("unz"))
    parser.add_argument(
        "--out",
        type=Path,
        default=Path("crates/sessions/src/vanilla_likeness/combat/generated_damage_types.rs"),
    )
    args = parser.parse_args()

    dt_dir = args.unz / "data/minecraft/damage_type"
    tag_dir = args.unz / "data/minecraft/tags/damage_type"
    java_path = args.unz / "net/minecraft/world/damagesource/DamageTypes.java"

    dt_files = sorted(dt_dir.glob("*.json"))
    assert len(dt_files) == 51, f"expected 51 vanilla damage_type JSONs, found {len(dt_files)}"

    damage_types: dict[str, dict] = {}
    for path in dt_files:
        dt_id = path.stem
        damage_types[dt_id] = json.loads(path.read_text(encoding="utf-8"))

    java_exhaustions = parse_damage_types_java(java_path)
    assert set(damage_types.keys()) == set(java_exhaustions.keys()), (
        f"JSON vs DamageTypes.java mismatch: {sorted(set(damage_types.keys()) ^ set(java_exhaustions.keys()))}"
    )
    for dt_id, data in damage_types.items():
        json_exh = float(data["exhaustion"])
        assert abs(json_exh - java_exhaustions[dt_id]) < 1e-6, (
            f"exhaustion mismatch for {dt_id}: json={json_exh}, java={java_exhaustions[dt_id]}"
        )

    raw_tags: dict[str, list[str]] = {}
    for path in sorted(tag_dir.glob("*.json")):
        raw_tags[path.stem] = json.loads(path.read_text(encoding="utf-8"))["values"]

    valid_types = set(damage_types.keys())
    resolved_tags: dict[str, list[str]] = {
        tag: resolve_tag(tag, raw_tags, valid_types) for tag in sorted(raw_tags.keys())
    }

    dt_to_tags: dict[str, list[str]] = {dt_id: [] for dt_id in valid_types}
    for tag, members in resolved_tags.items():
        for dt_id in members:
            dt_to_tags[dt_id].append(tag)
    for dt_id in dt_to_tags:
        dt_to_tags[dt_id].sort()

    bool_tags = [
        "bypasses_armor",
        "bypasses_invulnerability",
        "bypasses_shield",
        "bypasses_effects",
        "bypasses_resistance",
        "bypasses_enchantments",
        "bypasses_cooldown",
        "is_fire",
        "is_fall",
        "is_drowning",
        "is_explosion",
        "is_projectile",
        "is_freezing",
        "is_lightning",
        "is_player_attack",
        "no_knockback",
        "no_impact",
        "damages_helmet",
    ]

    scaling_map = {
        "always": "DamageScaling::Always",
        "when_caused_by_living_non_player": "DamageScaling::WhenCausedByLivingNonPlayer",
        "never": "DamageScaling::Never",
    }
    effects_map = {
        None: "DamageEffects::Hurt",
        "hurt": "DamageEffects::Hurt",
        "thorns": "DamageEffects::Thorns",
        "drowning": "DamageEffects::Drowning",
        "burning": "DamageEffects::Burning",
        "poking": "DamageEffects::Poking",
        "freezing": "DamageEffects::Freezing",
    }
    death_msg_map = {
        None: "DeathMessageType::Default",
        "default": "DeathMessageType::Default",
        "fall_variants": "DeathMessageType::FallVariants",
        "intentional_game_design": "DeathMessageType::IntentionalGameDesign",
    }

    lines: list[str] = []
    w = lines.append
    w("// @generated by scripts/vanilla_likeness/damage_derive.py from")
    w("// unz/data/minecraft/damage_type/*.json and unz/data/minecraft/tags/damage_type/*.json.")
    w("// Do not edit by hand; regenerate with `python3 scripts/vanilla_likeness/damage_derive.py`.")
    w("#![allow(dead_code)]")
    w("")
    w("#[derive(Clone, Copy, Debug, PartialEq, Eq)]")
    w("pub enum DamageScaling {")
    w("    Always,")
    w("    WhenCausedByLivingNonPlayer,")
    w("    Never,")
    w("}")
    w("")
    w("#[derive(Clone, Copy, Debug, PartialEq, Eq)]")
    w("pub enum DamageEffects {")
    w("    Hurt,")
    w("    Thorns,")
    w("    Drowning,")
    w("    Burning,")
    w("    Poking,")
    w("    Freezing,")
    w("}")
    w("")
    w("#[derive(Clone, Copy, Debug, PartialEq, Eq)]")
    w("pub enum DeathMessageType {")
    w("    Default,")
    w("    FallVariants,")
    w("    IntentionalGameDesign,")
    w("}")
    w("")
    w("#[derive(Clone, Copy, Debug, PartialEq)]")
    w("pub struct DamageTypeSpec {")
    w("    pub id: &'static str,")
    w("    pub message_id: &'static str,")
    w("    pub exhaustion: f32,")
    w("    pub scaling: DamageScaling,")
    w("    pub effects: DamageEffects,")
    w("    pub death_message_type: DeathMessageType,")
    for tag in bool_tags:
        w(f"    pub {tag}: bool,")
    w("    pub tags: &'static [&'static str],")
    w("}")
    w("")
    w(f"pub const DAMAGE_TYPE_COUNT: usize = {len(damage_types)};")
    w(f"pub const DAMAGE_TYPE_TAG_COUNT: usize = {len(resolved_tags)};")
    w("")
    w("pub static DAMAGE_TYPES: &[DamageTypeSpec] = &[")
    for dt_id in sorted(damage_types.keys()):
        data = damage_types[dt_id]
        tags = set(dt_to_tags[dt_id])
        tag_list = ", ".join(json.dumps(t) for t in dt_to_tags[dt_id])
        w("    DamageTypeSpec {")
        w(f"        id: {json.dumps(dt_id)},")
        w(f"        message_id: {json.dumps(data['message_id'])},")
        w(f"        exhaustion: {fmt_f32(data['exhaustion'])},")
        w(f"        scaling: {scaling_map[data['scaling']]},")
        w(f"        effects: {effects_map[data.get('effects')]},")
        w(f"        death_message_type: {death_msg_map[data.get('death_message_type')]},")
        for tag in bool_tags:
            val = "true" if tag in tags else "false"
            w(f"        {tag}: {val},")
        w(f"        tags: &[{tag_list}],")
        w("    },")
    w("];")
    w("")
    w("pub static DAMAGE_TYPE_TAGS: &[(&str, &[&str])] = &[")
    for tag in sorted(resolved_tags.keys()):
        members = ", ".join(json.dumps(m) for m in resolved_tags[tag])
        w(f"    ({json.dumps(tag)}, &[{members}]),")
    w("];")
    w("")
    w("pub fn damage_type(id: &str) -> Option<&'static DamageTypeSpec> {")
    w('    let n = id.strip_prefix("minecraft:").unwrap_or(id);')
    w("    DAMAGE_TYPES.iter().find(|d| d.id == n)")
    w("}")
    w("")
    w("pub fn tag_members(tag: &str) -> Option<&'static [&'static str]> {")
    w('    let t = tag.strip_prefix("#").unwrap_or(tag);')
    w('    let t = t.strip_prefix("minecraft:").unwrap_or(t);')
    w("    DAMAGE_TYPE_TAGS.iter().find(|(name, _)| *name == t).map(|(_, m)| *m)")
    w("}")
    w("")
    w("pub fn has_tag(dt_id: &str, tag: &str) -> bool {")
    w('    let n = dt_id.strip_prefix("minecraft:").unwrap_or(dt_id);')
    w("    tag_members(tag).is_some_and(|members| members.contains(&n))")
    w("}")

    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"wrote {args.out} ({len(damage_types)} damage types, {len(resolved_tags)} tags)")


if __name__ == "__main__":
    main()
