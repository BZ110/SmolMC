# Vanilla 26.3 coverage inventory

The [2026-12-15 entity expansion wave](HANDOFF.md) integrates gate-1 validated (`ACCEPT_WITH_RESIDUALS`, automated non-author review) and live-stock-verified (`41/41`) suites for amphibians (axolotl/frog/tadpole), Warden and Creaking, fish bucket transfers (M46), and snow golem/bogged shearing (M43/M44). The entries below retain their historical status.

Expectations are traced to the supplied `unz/` sources and data. The
validation ledger records independently reviewed versions and pending
rechecks. A passing test records one exercised path. A failure can prevent
downstream assertions from running. See [VALIDATION.md](VALIDATION.md).

| Area | Exercised paths | Major gaps | Detail |
| --- | --- | --- | --- |
| Protocol | Pre-login status, ping, mismatch and transfer rejection; Play login order, configuration reads, registries, abilities and inventory | Live authentication, transfer acceptance, resource packs, signed chat, configuration mutations and recovery | [Protocol](areas/protocol.md) |
| World and sessions | Every World-relevant item in `unz/` per the audit matrix ([world-edge_waudit](areas/world-edge_waudit.md)): every serverbound handler, clientbound World packets, session lifecycle and chat, movement and teleports, chunks/light/tracking, time/weather/sleep/border, all command classes and keys, all 59 game rules, permission levels, persistence and restart, worldgen presets, dimensions/portals/End, player list, teams, scoreboard, bossbars, titles, XP | Only RNG outcomes without a useful bound, behaviour with no wire effect, and environment-dependent paths (signed chat); see the audit | [World](areas/world.md) (+9 edge-case slice docs) |
| Combat | Every combat-relevant mechanic in `unz/` per the audit matrix ([combat-edge_audit](areas/combat-edge_audit.md)): melee, enchantments, armor/protection/tags, shields and custom components, totems, effects, mobs (configured, per difficulty, live sources), explosions, projectiles (bow, crossbow, trident, throwables, potions), special targets and mounted combat, elytra collisions, death messages/tracker/respawn/gamerules, dimension routing | Only RNG outcomes without a useful vanilla bound and behaviour with no wire effect (listed in the audit) | [Combat](areas/combat.md) (+14 edge-case slice docs) |
| Entities | Six mob species, initial type/health/identity, death poof timing, midair gravity/fall damage, loot drops, ID uniqueness, Creeper/Zombie/Skeleton/Cow AI & sunburn, XP orb checks, throwable launch/impact, pearl cooldown, bow draw thresholds, fishing bobber | Breeding and growth, villager/AI navigation edge cases, enchantments on projectiles, XP orb collection once orbs spawn | [Entities](areas/entities.md) |
| Survival | Hunger and regen, exhaustion, food, fall, drowning, fire/lava, effects and their packets, daytime/nighttime beds and broken-bed respawn; hunger_gaps waves (SUR-08..15): SetVitals starvation arming, food persistence + join arming (SMOLWS09), per-attribute UpdateAttributes wire + duration resync, vanilla-order mining speed, starvation damage → SetHealth post-damage ordering, suspicious stew component (ty-55) + eat application, creative eating (non-consuming) + non-survival SetHealth wire | Weather effects, difficult environmental interactions, effect proc combinations; recorded follow-ups: adventure-mode eating gap, regen-timer continuation on rejoin, SUR-10 join full-sync + equipment-change emission | [Survival](areas/survival.md) |
| Inventory and items | Menu click variants, prediction and corrections, offhand/creative, inventory crafting, item drop/pickup/merge/despawn, single/double chest & furnace concurrent viewers, contested ground item pickup race | Concurrent container viewing (blocked by single-opener lock), stack component equality, closing a menu across dimensions | [Items](areas/items.md) |
| Crafting and smelting | Generated recipes, tag examples, furnace types and fuels, authoritative rejection cases | Special recipes, campfires, recipe book interactions, XP, shared furnaces, recipe overlap and resync cases | [Crafting](areas/crafting.md) |
| Blocks | Generated break/loot matrix, slabs and wall torch, oak door & wooden hoe farming/bonemeal, falling sand and gravel, water/lava flow, cooling & bucket pickup, TNT | Fluid spread delays (`WaterFluid=5t`, `LavaFluid=30t`), obsidian/cobblestone cooling fizz, `LevelEvent 1505`/`2001`, redstone, piston/hopper mechanics | [Blocks](areas/blocks.md) |
| Harness | Decoder (including extended 26.3 stack components: `enchantments`, `stored_enchantments`, `writable_book_content`, `fireworks`, `banner_patterns`, `trim`, `container`, `bundle_contents`, `custom_data`) and transport fixtures, virtual clocks, cache equality and isolation, failure bounds, live stock 26.3 reference backend (`harness::stock`, 5/5 `stock_reference` tests passing) | Broadening stock differential ports (hoppers/dispensers, pistons, villager/zombie conversion, sleep quorum, furnace XP), secure login, durable saved-world fixtures, per-tick client state and repeatability checks on additional architectures | [Architecture](README.md) |

## Evidence and next coverage work

- Start with the per-area tables for preconditions, Java execution paths,
  expected observations and gaps. [Defect inventory](DEFECTS.md)
- The inherited completed run executed 4,622 tests with 1,009 passes,
  3,613 failures and zero ignored in 432.53 seconds. The prior Codex full
  run executed 5,285 cases with 1,262 passes, 4,023 failures and zero
  ignored in 145.91 seconds.
- Agent 3 Cycle 1 (`target/vl-recovered/logs/agent3-full.log`) ran 5,363 tests
  (1,780 passes, 3,583 failures, zero ignored in 166.38 seconds).
- The Cycle 2 full run (`target/vl-recovered/logs/agent3-cycle2-full.log`)
  executed **5,602 tests** (`+239` Wave B deep tests + 3 Python data
  generators across `blocks`, `entities`, `world`, `protocol`, `combat`, and
  `items`), with **1,830 passes, 3,772 failures, zero ignored, zero timeouts,
  zero deadlock guards, in 169.75 seconds**.
  See [VALIDATION.md](VALIDATION.md), [SOURCE_COVERAGE.md](SOURCE_COVERAGE.md), and [Handoff](HANDOFF.md).
- Antigravity Cycle 3 ran 5,702 cases in 152.44 seconds, with 1,841 passes,
  3,861 failures, and zero ignored. Its 100 added cases covered recipe book
  and crafting menu behavior, border and multiplayer interactions,
  hoppers and dispensers, vehicles and villagers, enchantments and totems,
  and difficulty and effects. Privileged commands and several component
  codecs blocked downstream assertions in this run. See the Cycle 3 log
  and [Source coverage](SOURCE_COVERAGE.md).
- The continuation adds seven fishing checks, an independent border join
  check, separate unlit campfire and crafting-menu rename cases, and two
  decoder guards. The dye test verifies the preview and taken stack's
  exact RGB patch. The latest full run covered 5,714 cases. Six subsequent
  pre-login tests ran separately, bringing the suite to 5,720 cases.
  See [Entities](areas/entities.md) and [Validation](VALIDATION.md).
- The source tree contains server and common Java. Keep client-only
  rendering, prediction and local player travel expectations separate until
  equivalent server observables or authoritative client material are available.
- Still needed across areas: full default-world generation, Anvil/save/restart,
  lighting and weather, command permission and coordinates, live multiplayer
  races, and cross-mechanic replay. In particular, a local test world with
  injected terrain cannot establish the vanilla generation or persistence
  contracts.

## Offline recovery registration and execution checkpoint (2026-12-07 UTC)

Current recovered baseline: 7103 registered tests, 2092 passed, 4992 failed,
19 ignored. Inherited stock groups: 3/5 and 12/13 differential. The historical
5/5 reference claim above is not the current result. New air/effect batch adds
10 registered tests (5 stock ignored), total 7113, independently unapproved.
Five SmolMC cases fail a positive metadata precondition, so effect behavior
has not yet been exercised on SmolMC by this batch. All five stock cases
passed in 223.05 s. The block-transformer
generator is present but generated module absent/unregistered; no cases from
it are counted. See HANDOFF and SOURCE_COVERAGE for next work.

## Continuation candidate coverage — batches 1–7

Compiled and targeted execution through 7,917 registrations (batch 6); batch 7
compiles and targeted execution in progress. See newest HANDOFF for latest.
Added independent cases for drag and collection stack boundaries, cake hunger,
score arithmetic, axis-preserving axe transforms, soil gates, candles, animal
feeding tags, snow layer placement, statistics and cauldrons. Equipment matrix
adds main/offhand, survival/creative, empty/same/other equipment and restricted
entity cases. These are not a coverage percentage; fixture-blocked cases do not
provide downstream verification. No original coverage completion claim.

Batch 7: 8,397 compiled, equipment 470 cases; batch 8: 8,946 compiled, note instrument 544 and one observer diagnostic; batch 9: 8,968 compiled, shield use 18 cases and 4 stock. XP boundary candidates authored but not compiled at checkpoint. See newest HANDOFF.

## Batch 11 continuation

9,047 compiled parity registrations (includes ignored live stock tests).
New clone branch matrix covers signed-button boundaries, caps 1/16/64,
survival/creative, authoritative cursor response, source/other-slot
conservation. 30 main cases, 4 stock representatives. Invalid motion 16-row
stock setup corrected and executed all cases. Direct source/data row checks
and isolated window-0 capacity mutation evidence in SOURCE_AUDIT_CONTINUATION.
Registration and historical outcome counts do not measure exhaustive coverage;
all new contracts await independent review.

## PvP-priority continuation, batches 18–27
832 new SmolMC behavioral cases executed: 626 combat, 184 blocks, 22 items. See newest HANDOFF for stock verification and candidate breakdown. Full combat shard run (older batch23 binary) 1123 registrations, not latest authoritative count. Generated equipment, shield, pumpkin and wax row sets audited; masked and unsupported fixture branches tracked separately. No coverage-complete claim.
