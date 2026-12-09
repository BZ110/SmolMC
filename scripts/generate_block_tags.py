#!/usr/bin/env python3
"""Generate crates/sessions/src/commands/block_tags.rs from the vanilla data.

Reads unz/data/minecraft/tags/block/**/*.json (26.3 built-in data pack) and
writes a sorted static table of tag -> entries. Entries keep their `#tag`
references unresolved; the lookup resolves them at use. Ids are stored
without the `minecraft:` namespace. Run from the repository root.
"""
import json
import pathlib
import sys

root = pathlib.Path(__file__).resolve().parent.parent
src = root / "unz" / "data" / "minecraft" / "tags" / "block"
out = root / "crates" / "sessions" / "src" / "commands" / "block_tags.rs"


def strip(v: str) -> str:
    tag = v.startswith("#")
    v = v[1:] if tag else v
    v = v[len("minecraft:"):] if v.startswith("minecraft:") else v
    return ("#" if tag else "") + v


tags = {}
for f in sorted(src.rglob("*.json")):
    name = f.relative_to(src).with_suffix("").as_posix()
    values = json.loads(f.read_text())["values"]
    entries = []
    for v in values:
        if not isinstance(v, str):
            sys.exit(f"{f}: object entries are not supported")
        entries.append(strip(v))
    tags[name] = entries

lines = [
    "// Vanilla 26.3 block tags (`data/minecraft/tags/block/**`), ids without the",
    "// `minecraft:` namespace; `#` entries reference other tags.",
    "// Regenerate with scripts/generate_block_tags.py.",
    "#[rustfmt::skip]",
    "pub static BLOCK_TAGS: &[(&str, &[&str])] = &[",
]
for name in sorted(tags):
    vals = ", ".join(json.dumps(v) for v in tags[name])
    lines.append(f"    ({json.dumps(name)}, &[{vals}]),")
lines.append("];")
out.write_text("\n".join(lines) + "\n")
print(f"{len(tags)} tags -> {out.relative_to(root)}")
