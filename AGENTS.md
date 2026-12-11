# Instructions for an AI engineering agent

**CURRENT TASK STATUS: M4B is user-accepted at `m4b-validated` (2026-10-30).** See `docs/M4B_ENGINEERING_REPORT.md` and `evidence/m4b-*` for the acceptance scope and measurements. On 2026-12-05 the user authorized and accepted scoped arena commands, imported-world block checkpoints, shared containers, bounded crafting, craftable furnaces with burning block light (`SMOLWS05`, accepted on `127.0.0.1:25577`), craftable independent chests (`SMOLWS06`, up to 64/world), floor/wall torches with static level-14 block light, wooden/stone/iron axes, shovels, and swords (accepted on `127.0.0.1:25578`), directional containers, `oak_door`, diamond gear, extended smelting (`127.0.0.1:25579`), and menu/door bug fixes, alongside the 8-hour fixed-baseline Alpine arm64 Linux soak (`832` clean rounds, `28,830.87 s`, `0` nonzero counter rounds, `slow_viewers = 0`). The subsequent expansion added building blocks, 61+ recipes, food smelting, survival fall damage/hunger/eating/regen, shield blocking, bow & arrow (`ENTITY_ARROW=6`), gravity blocks (`ENTITY_FALLING_BLOCK=52`), primed TNT (`ENTITY_TNT=136`), and the 7-bug stock playtest fix pass. The latest authorized cycle fixed exact `26.3` fall damage (3 blocks = 0 dmg, 4 blocks = 1 dmg) and `/time` (`set_time_full` field order + `minecraft:timeline` tags), and implemented fluids/buckets/fire/drowning/lava, farming/saplings/bonemeal/oak trees, double chests, 16 status effects/potions/golden apples/utility projectiles (`EnderPearl`, `Snowball`, `Egg`, `FireCharge`, `FishingBobber`), bounded zero-idle mobs (`Cow`, `Pig`, `Sheep`, `Zombie`, `Skeleton`, `Creeper`), scoreboard/bossbars/titles/actionbars, 12 slash commands, bridge schema `1.5` (`API_VERSION 0.6.0`), `SMOLWS07` survival/clock/bed persistence + broken-bed respawn notice, `--autosave-secs N`, and `--generate flat|void|islands` — verified across 190 passing workspace tests + 5 ignored Java tests + `java-check.sh` + 85 reference packet checks + `check_items777_reference.py` + `TerrainMechanicsReferenceCheck` (680 mining + 72 collision + 32 fall vectors) + `check_world_save.py`, and staged on `127.0.0.1:25580` (`--generate islands`). See `docs/13_ROADMAP.md`, `docs/M2C_BRIDGE_CONTRACT.md` and `docs/20_TEMPLATE_FORMAT_AND_LIFECYCLE.md`. Preserve protocol 777, accepted M3 combat and M4B gameplay, read-only source saves, V1–V7 compatibility, and optional Java. Do not begin another milestone without explicit user authorization.

## Mandatory reading order
README → 00_PRODUCT_THESIS → 01_REFERENCE_ARCHIVE_AUDIT → 02_ARCHITECTURE → 03_PROTOCOL_777 → 04_MINIMUM_SERVER → 05_WORLD_INSTANCES → 07_FEATURES_AND_ZERO_IDLE → 09_JAVA_API_AND_BRIDGE → 12_VALIDATION → 13_ROADMAP → 16_CAPABILITY_CATALOG → 18_SOURCES → 21_SECURITY_AND_TRUST → 22_AI_BUILD_HANDOFF.

## Local operational state and AI-assisted validation
- Keep live operational state (active session queues, temporary worktree paths, local resource limits, and private operational notes) in the Git-ignored `.agent-state/` directory (primarily `.agent-state/SESSION_STATE.md`), never in tracked files.
- On a fresh clone where `.agent-state/` is absent, initialize it from `docs/templates/SESSION_STATE.template.md` and consult `docs/SESSION_STATE.md` and `docs/vanilla-likeness/HANDOFF.md` for public engineering history.
- For vanilla-likeness parity development, follow `docs/vanilla-likeness/AGENT_DEBRIEF.md` and `docs/vanilla-likeness/AUTHORING.md`.
- AI-based non-author validation in fresh sessions provides **automated review** (complemented by unmodified stock 26.3 differential tests and mutation testing); always label it as automated review, not independent human review.

## Grounding rules
- Target protocol exactly 777 (MC 26.3) initially. No speculative packet IDs, fields, order, or NBT formats. Verify against maintained protocol documentation and, if authorized to inspect, the user-owned reference archive.
- Treat all API examples as **illustrative**, not compiling code or promised signatures.
- Distinguish **observed reference behavior**, **documented third-party behavior**, **design decision**, **hypothesis**, and **unverified question**.
- Never invent performance measurements. List target metrics separately from measured results.
- Do not copy proprietary Mojang source into deliverables. Do not distribute the supplied archive; citations and path-level inventories are sufficient for this phase.
- No unsafe Rust, global locks in hot paths, bespoke cryptography, or JNI shortcuts without a reviewed design decision.
- Do not claim 100% Bukkit compatibility; track API surface separately from binary behavior and plugin compatibility.

## When implementation is explicitly authorized in a future turn
Work strictly in stage order from `docs/13_ROADMAP.md`. Each stage must have: acceptance criteria, test evidence, resource profile, backward compatibility statement, and rollback path. Request clarification only on a genuine blocker; otherwise follow documented assumptions.

## Agent reporting format
For every proposed change: **Goal → invariants → source evidence → design trade-offs → dependency impact → measurable acceptance tests → open questions.**

## Anti-goals
- Do not write a full vanilla simulator for a first login milestone.
- Do not use 1 OS process / 1 OS thread / 1 ticking loop per world.
- Do not allocate complete copies of immutable template chunks per match.
- Do not directly expose Rust pointers to JVM plug-ins or rely on undocumented shared-memory layouts.
- Do not confuse a protocol feature flag sent to the client with our modular engine feature system.
