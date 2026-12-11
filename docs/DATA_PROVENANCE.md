# Data Provenance and Generation Guide

SmolMC is an independent Rust implementation of a Minecraft Java Edition 26.3
(protocol 777) server. The repository distributes **no** Mojang/Microsoft JAR
archives, proprietary Java implementation bodies, textures, audio, or world
saves. Local reference inputs (`unz/`, `unz.zip`, `.tools/mc-26.3/`) are
Git-ignored and must be supplied by the developer from their own lawful copy of
Minecraft Java Edition 26.3 when regenerating catalogs or running opt-in
reference checks.

Because wire interoperability and behavioral parity testing require exact
protocol 777 identifiers and game tables, several Rust source files and JSON
metadata files in this repository are **generated from local Minecraft 26.3
data-generator reports and reference data packs**. Converting extracted data
into Rust source code does not by itself alter its copyright or licensing
status. This document records the provenance, generator script, and review
classification of each derived dataset.

> **License status:** The project license is pending maintainer decision. No
> open-source license has been selected or applied yet.

## Categories

1. **Independent implementation** — Original Rust server crates (`crates/*`),
   Java IPC SDK (`java/*`), test harness codecs, and reference adapter scripts
   (`reference-tests/*.java`, `scripts/*`).
2. **Interoperability identifiers and wire metadata** — Packet IDs, registry
   name-to-ID orderings, and command-tree wire structures required to speak
   protocol 777 with a stock 26.3 client.
3. **Derived game-mechanics and test datasets** — Tabular game parameters
   (recipes, block states/geometry/mining rules, item stats, block/damage/enchant
   tags, mob/food/potion/gamerule matrices) extracted from 26.3 data packs or
   runtime catalogs into Rust tables for server behavior or parity testing.
   **These tables warrant legal and licensing review before choosing a public
   open-source license or distributing release binaries.**

## Derived Dataset Inventory

### Production crates

| Tracked file | Approx. size | Generator script | Local input source | Classification |
| --- | ---: | --- | --- | --- |
| `crates/world/src/block_catalog.rs` | 964 KB | `scripts/generate_terrain_catalog.py` | Local 26.3 runtime (`Terrain777Catalog.java`) + block tags | Derived game-mechanics dataset (35,723 states, 1,286 blocks, AABBs, mining/tool sets) — **review before licensing** |
| `crates/protocol-777/src/item_catalog.rs` | 98 KB | `scripts/generate_item_catalog.py` | Local 26.3 runtime (`Items777Catalog.java`) | Derived game-mechanics dataset (1,658 items, stack/durability/tool/armor profiles) — **review before licensing** |
| `crates/sessions/src/commands/registries.rs` | 67 KB | `scripts/generate_command_registries.py` | `crates/sessions/src/vanilla_likeness/generated/ids.rs` (`registries.json`) | Interoperability registry-name ordering |
| `crates/sessions/src/commands/block_tags.rs` | 62 KB | `scripts/generate_block_tags.py` | Local 26.3 `data/minecraft/tags/block/**` | Derived data-pack table — **review before licensing** |
| `crates/sessions/src/enchant_catalog.rs` | 17 KB | `scripts/generate_enchant_catalog.py` | Local 26.3 `data/minecraft/enchantment/**` | Derived data-pack table — **review before licensing** |
| `crates/sessions/src/damage_catalog.rs` | 15 KB | `scripts/generate_damage_catalog.py` | Local 26.3 `data/minecraft/damage_type/**` & tags | Derived data-pack table — **review before licensing** |
| `crates/sessions/data/registry_names.json` | 15 KB | `scripts/inventory_registry_names.py` | Local 26.3 `registries.json` | Interoperability registry-name inventory |
| `crates/sessions/data/commands/level0..4.bin` & `golden-chat.txt` | 82 KB+ | `scripts/capture_command_trees.sh` | Local stock 26.3 server capture | Interoperability command-tree wire captures |

### Opt-in `vanilla-likeness` parity test suite

All files below live under `crates/sessions/src/vanilla_likeness/` and compile
only when `--features vanilla-likeness` is enabled.

| Tracked file | Approx. size | Generator script | Local input source | Classification |
| --- | ---: | --- | --- | --- |
| `crafting/generated_recipes.rs` | 1,000 KB | `scripts/vanilla_likeness/crafting_derive.py` | Local 26.3 `data/minecraft/recipe/**`, item tags, `Items.java` | Substantial derived game-design dataset — **priority for legal/licensing review** |
| `generated/ids.rs` | 315 KB | `scripts/vanilla_likeness/derive.py` | Local 26.3 datagen (`packets.json`, `registries.json`, `blocks.json`) | Interoperability packet/registry/block-state IDs |
| `blocks/generated.rs` | 224 KB | `scripts/vanilla_likeness/blocks_derive.py` | Local 26.3 block/loot data | Derived test-expectation table — **review before licensing** |
| `combat/generated_damage_types.rs` | 60 KB | `scripts/vanilla_likeness/damage_derive.py` | Local 26.3 `damage_type/*.json` & tags | Derived test-expectation table — **review before licensing** |
| `world/gamerules_catalog.rs` | 50 KB | `scripts/vanilla_likeness/wave2_catalog_derive.py` | Local 26.3 datagen reports | Derived test-expectation table |
| `entities/generated_mobs.rs` | 49 KB | `scripts/vanilla_likeness/entities_derive.py` | Local 26.3 `EntityTypes` / `DefaultAttributes` / loot tables | Derived test-expectation table — **review before licensing** |
| `crafting/brewing_catalog.rs` | 37 KB | `scripts/vanilla_likeness/wave2_catalog_derive.py` | Local 26.3 datagen reports | Derived test-expectation table |
| Other `*_catalog.rs` / `*_generated.rs` modules | 2–28 KB each | `scripts/vanilla_likeness/{catalog_derive,wave2_catalog_derive,placement_derive,*_derive}.py` | Local 26.3 datagen reports & data pack | Derived test-expectation tables — **review before licensing** |

### Reference metadata and optional adapters

- `reference/archive_audit.json` and `reference/selected_archive_paths.json`:
  Metadata-only inventory (file counts, version identity, and selected
  navigational paths; no source bodies or assets). See [reference/README.md](../reference/README.md).
- `reference-tests/*.java`: Original Java adapter harnesses that invoke a
  developer-supplied local 26.3 JAR at runtime. See [reference-tests/README.md](../reference-tests/README.md).

## Regenerating derived datasets

1. Supply your own local Minecraft Java Edition 26.3 server runtime and data
   pack in the Git-ignored `unz/` directory (or run
   `scripts/vanilla_likeness/run_datagen.sh` to produce datagen reports under
   `${VL_REPORTS_DIR:-/tmp/vl-reports}`).
2. Run the corresponding generator script in `scripts/` or
   `scripts/vanilla_likeness/` and inspect `git diff` to verify deterministic
   regeneration.
3. Never commit raw archives (`*.jar`, `unz.zip`, `unz/`), extracted textures
   or sounds, or copied proprietary Java implementation bodies. Run
   `python3 scripts/check_repo_hygiene.py` before committing.
