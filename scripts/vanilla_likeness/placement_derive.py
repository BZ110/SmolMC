#!/usr/bin/env python3
"""Derive vanilla block-placement tables for `blocks/placement_matrix.rs`.

Reads ONLY the decompiled vanilla 26.3 sources and data under `unz/`:
- unz/net/minecraft/world/level/block/Blocks.java (block registrations)
- unz/net/minecraft/references/BlockItemIds.java (BlockItem registrations)
- unz/data/minecraft/tags/block/{slabs,stairs,trapdoors}.json (recursively)
- unz/net/minecraft/world/level/block/** (`RotatedPillarBlock`, `HayBlock`,
  `SlabBlock`, `StairBlock`, `TrapDoorBlock`, `AbstractFurnaceBlock`,
  `ChestBlock`, `TrappedChestBlock`, `EnderChestBlock`, `DispenserBlock`,
  `DropperBlock`, `ObserverBlock`, `piston/PistonBaseBlock`, `DiodeBlock`,
  `RepeaterBlock`, `ComparatorBlock`, `StonecutterBlock`, `BarrelBlock`)

Emits `crates/sessions/src/vanilla_likeness/blocks/placement_generated.rs`.
"""
import json
import os
import re

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
UNZ = os.path.join(ROOT, "unz")
SRC_BLOCK = os.path.join(UNZ, "net", "minecraft", "world", "level", "block")
TAG_BLOCK = os.path.join(UNZ, "data", "minecraft", "tags", "block")
OUT = os.path.join(
    ROOT,
    "crates",
    "sessions",
    "src",
    "vanilla_likeness",
    "blocks",
    "placement_generated.rs",
)


def read_block_java(rel_path: str) -> str:
    with open(os.path.join(SRC_BLOCK, rel_path), encoding="utf-8") as f:
        return f.read()


def resolve_block_tag(tag_name: str, seen=None) -> list[str]:
    if seen is None:
        seen = set()
    if tag_name in seen:
        return []
    seen.add(tag_name)
    path = os.path.join(TAG_BLOCK, f"{tag_name}.json")
    with open(path, encoding="utf-8") as f:
        data = json.load(f)
    out = []
    for entry in data["values"]:
        if entry.startswith("#minecraft:"):
            out.extend(resolve_block_tag(entry.split(":", 1)[1], seen))
        else:
            out.append(entry.split(":", 1)[1])
    # Deduplicate preserving deterministic order
    deduped = []
    used = set()
    for x in out:
        if x not in used:
            used.add(x)
            deduped.append(x)
    return deduped


blocks_java = read_block_java("Blocks.java")
with open(
    os.path.join(UNZ, "net", "minecraft", "references", "BlockItemIds.java"),
    encoding="utf-8",
) as f:
    block_item_ids_java = f.read()

# Verify vanilla placement rules directly from decompiled Java classes.
assert "context.getClickedFace().getAxis()" in read_block_java("RotatedPillarBlock.java")
assert "extends RotatedPillarBlock" in read_block_java("HayBlock.java")
assert "context.getClickLocation().y - (double) pos.getY() <= 0.5D" in read_block_java("SlabBlock.java")
assert "context.getClickLocation().y - (double) pos.getY() <= 0.5D" in read_block_java("StairBlock.java")
assert "context.getClickLocation().y - (double) context.getClickedPos().getY() > 0.5D" in read_block_java("TrapDoorBlock.java")

# ------------------------------------------------------------------ Pillars
pillar_blocks = []
for m in re.finditer(
    r"public static final Block ([A-Z0-9_]+) = register\(BlockItemIds\.([A-Z0-9_]+),\s*"
    r"(?:RotatedPillarBlock::new|HayBlock::new|\([^)]*\)\s*->\s*\{\s*return new RotatedPillarBlock)",
    blocks_java,
):
    name = m.group(1).lower()
    item_id_const = m.group(2)
    assert re.search(rf"\b{item_id_const}\b", block_item_ids_java), item_id_const
    pillar_blocks.append(name)

# ------------------------------------------------------ Slabs / Stairs / Trapdoors
slab_blocks = resolve_block_tag("slabs")
stair_blocks = resolve_block_tag("stairs")
trapdoor_blocks = resolve_block_tag("trapdoors")

assert len(slab_blocks) >= 25, len(slab_blocks)
assert len(stair_blocks) >= 25, len(stair_blocks)
assert len(trapdoor_blocks) >= 10, len(trapdoor_blocks)

# ------------------------------------------------------ Directional facing blocks
# Map block class -> (FacingRule, parent_or_self_file, waterloggable, needs_solid_below)
CLASS_SPECS = {
    "FurnaceBlock": ("HorizontalOpposite", "AbstractFurnaceBlock.java", False, False),
    "SmokerBlock": ("HorizontalOpposite", "AbstractFurnaceBlock.java", False, False),
    "BlastFurnaceBlock": ("HorizontalOpposite", "AbstractFurnaceBlock.java", False, False),
    "ChestBlock": ("HorizontalOpposite", "ChestBlock.java", True, False),
    "TrappedChestBlock": ("HorizontalOpposite", "ChestBlock.java", True, False),
    "EnderChestBlock": ("HorizontalOpposite", "EnderChestBlock.java", True, False),
    "DispenserBlock": ("SixWayOpposite", "DispenserBlock.java", False, False),
    "DropperBlock": ("SixWayOpposite", "DispenserBlock.java", False, False),
    "ObserverBlock": ("SixWaySame", "ObserverBlock.java", False, False),
    "PistonBaseBlock": ("SixWayOpposite", "piston/PistonBaseBlock.java", False, False),
    "RepeaterBlock": ("HorizontalOpposite", "DiodeBlock.java", False, True),
    "ComparatorBlock": ("HorizontalOpposite", "DiodeBlock.java", False, True),
    "StonecutterBlock": ("HorizontalOpposite", "StonecutterBlock.java", False, False),
    "BarrelBlock": ("SixWayOpposite", "BarrelBlock.java", False, False),
}

# Verify each class rule against its Java `getStateForPlacement` implementation.
for cls_name, (rule, src_file, waterloggable, needs_solid) in CLASS_SPECS.items():
    src = read_block_java(src_file)
    if rule == "HorizontalOpposite":
        assert "context.getHorizontalDirection().getOpposite()" in src, (cls_name, src_file)
    elif rule == "SixWayOpposite":
        assert "context.getNearestLookingDirection().getOpposite()" in src, (cls_name, src_file)
    elif rule == "SixWaySame":
        assert (
            "context.getNearestLookingDirection().getOpposite().getOpposite()" in src
            or re.search(r"setValue\([^,]+,\s*context\.getNearestLookingDirection\(\)\)", src)
        ), (cls_name, src_file)
    if waterloggable:
        assert "WATERLOGGED" in src, (cls_name, src_file)
    if needs_solid:
        assert "canSurvive" in src, (cls_name, src_file)

# Extract registrations from Blocks.java for each class in CLASS_SPECS.
directional_blocks = []
for m in re.finditer(
    r"public static final Block ([A-Z0-9_]+) = register\(BlockItemIds\.([A-Z0-9_]+),\s*(.*?)(?=\n    (?:public|private) static|\n    static|\n\})",
    blocks_java,
    re.S,
):
    bname = m.group(1).lower()
    body = m.group(3)
    matched_cls = None
    for cls_name in CLASS_SPECS:
        if re.search(rf"\b{cls_name}::new\b|\bnew {cls_name}\b", body):
            matched_cls = cls_name
            break
    if matched_cls is not None:
        rule, src_file, waterloggable, needs_solid = CLASS_SPECS[matched_cls]
        directional_blocks.append((bname, rule, waterloggable, needs_solid, matched_cls, src_file))

# Ensure deterministic ordering and presence of key blocks
assert len(directional_blocks) >= 13, directional_blocks

# ------------------------------------------------------------------ Emit Rust
lines = []
w = lines.append

w("// @generated by `python3 scripts/vanilla_likeness/placement_derive.py` from")
w("// unz/net/minecraft/world/level/block/Blocks.java,")
w("// unz/net/minecraft/references/BlockItemIds.java,")
w("// unz/data/minecraft/tags/block/{slabs,stairs,trapdoors}.json, and block")
w("// classes under unz/net/minecraft/world/level/block/. Do not edit by hand.")
w("#![allow(dead_code)]")
w("")
w("/// How `getStateForPlacement` chooses the `facing` property.")
w("#[derive(Clone, Copy, Debug, PartialEq, Eq)]")
w("pub enum FacingRule {")
w("    /// `context.getHorizontalDirection().getOpposite()` (4 horizontal directions).")
w("    HorizontalOpposite,")
w("    /// `context.getNearestLookingDirection().getOpposite()` (6 directions).")
w("    SixWayOpposite,")
w("    /// `context.getNearestLookingDirection()` (6 directions, e.g. `ObserverBlock`).")
w("    SixWaySame,")
w("}")
w("")
w("#[derive(Clone, Copy, Debug, PartialEq, Eq)]")
w("pub struct DirectionalSpec {")
w("    pub name: &'static str,")
w("    pub rule: FacingRule,")
w("    pub waterloggable: bool,")
w("    pub needs_solid_below: bool,")
w("}")
w("")
w("/// Pillar blocks using `RotatedPillarBlock` / `HayBlock` (`axis = clickedFace.getAxis()`).")
w(f"pub const PILLAR_BLOCKS: &[&str] = &[")
for name in pillar_blocks:
    w(f'    "{name}",')
w("];")
w("")
w("/// Slab blocks from `data/minecraft/tags/block/slabs.json` (`SlabBlock`).")
w(f"pub const SLAB_BLOCKS: &[&str] = &[")
for name in slab_blocks:
    w(f'    "{name}",')
w("];")
w("")
w("/// Stair blocks from `data/minecraft/tags/block/stairs.json` (`StairBlock`).")
w(f"pub const STAIR_BLOCKS: &[&str] = &[")
for name in stair_blocks:
    w(f'    "{name}",')
w("];")
w("")
w("/// Trapdoor blocks from `data/minecraft/tags/block/trapdoors.json` (`TrapDoorBlock`).")
w(f"pub const TRAPDOOR_BLOCKS: &[&str] = &[")
for name in trapdoor_blocks:
    w(f'    "{name}",')
w("];")
w("")
w("/// Directional `facing` blocks derived from `Blocks.java` and their block classes.")
w("pub const DIRECTIONAL_BLOCKS: &[DirectionalSpec] = &[")
for bname, rule, waterloggable, needs_solid, cls_name, src_file in directional_blocks:
    wl = "true" if waterloggable else "false"
    ns = "true" if needs_solid else "false"
    w(f"    // {cls_name} ({src_file})")
    w(f'    DirectionalSpec {{ name: "{bname}", rule: FacingRule::{rule}, waterloggable: {wl}, needs_solid_below: {ns} }},')
w("];")
w("")

with open(OUT, "w", encoding="utf-8") as f:
    f.write("\n".join(lines))

print(
    f"Generated {OUT}: {len(pillar_blocks)} pillars, {len(slab_blocks)} slabs, "
    f"{len(stair_blocks)} stairs, {len(trapdoor_blocks)} trapdoors, "
    f"{len(directional_blocks)} directional blocks"
)
