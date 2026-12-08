# Outstanding work

What is known to be unfinished, in priority order. [ROADMAP.md](ROADMAP.md)
lists completed milestones and direction. The vanilla-likeness
[defect inventory](docs/vanilla-likeness/DEFECTS.md) holds per-test evidence.
This page holds the decisions and the order of work. Update it when an item
lands or a priority changes.

**Snapshot:** 2026-12-08, run `world-edge-complete`. The
[test-status page](docs/vanilla-likeness/test-status/README.md) has the
per-category grid.

| Measure | Value |
| --- | --- |
| Vanilla-likeness registrations | 14,019 (12,328 executed, 1,691 opt-in stock witnesses) |
| Passing | 2,813 (22.8% of executed) |
| Failing at a missing prerequisite | 6,535 |
| Failing an assertion | 2,980 |

Status words: **Blocked** means it needs a maintainer decision.
**Ready** means it can start once authorized. **Open** means it needs
research first.

## 1. Maintainer decisions

`AGENTS.md` says no new milestone starts without explicit authorization.
Every item in section 2 is milestone work.

| # | Decision | Why it matters | Status |
| --- | --- | --- | --- |
| D1 | Authorize a vanilla-parity milestone, starting with items P1–P3 below | These unblock about 6,300 failing tests | Blocked |
| D2 | POLICY defects: keep or drop the arena starter kit, the "You were defeated in the arena." death message, and `ItemsKeep` death drops | Each is a deliberate difference from vanilla, and tests flag every one (CMB-06, CMB-10, CMB-edge_death-02/06) | Blocked |
| D3 | Existing tests the stock witnesses suggest are wrong. Combat: about ten, listed in [combat.md](docs/vanilla-likeness/areas/combat.md#existing-tests-the-slices-believe-are-wrong-not-edited). World: about nine, listed in [world.md](docs/vanilla-likeness/areas/world.md#existing-tests-the-slices-believe-are-wrong-not-edited). Examples: zero-motion knockback, `clocks[0]` readers, interior LightUpdate, the speed-limit boundary, difficulty after restart | AUTHORING.md forbids silent edits. An independent reviewer must decide. | Blocked |
| D4 | Project license | Needed before claiming reuse rights or shipping release artifacts (ROADMAP open work) | Blocked |
| D5 | Signed chat: the harness runs `enforce-secure-profile=false`, while vanilla's dedicated default is `true`. Decide which mode SmolMC targets | Unsigned-chat World tests assume `false` | Blocked |

## 2. SmolMC parity blockers, ranked by tests unblocked

Counts come from the first-failure index of the snapshot run
(`target/vl-status/failures.tsv`). A test unblocked here can still fail on a
later assertion.

| # | Work | First-failure tests | Notes | Status |
| --- | --- | ---: | --- | --- |
| P1 | **Represent the full item registry.** `scripts/generate_item_catalog.py` keeps an allowlist. Facts for all 1,658 items already exist in `.tools/m4b/items.json`. | 3,503 | Biggest cluster: honeycomb, the copper, golden and netherite tool tiers, bowl, trident. Representation alone unblocks fixtures. Mining tiers, attack values and durability then come from the generated facts. | Ready |
| P2 | **Represent more blocks.** Note block (545), composter (139), pumpkin, cauldrons, jukebox, cake, lever, flower pot, candle, powder snow, campfires, soul sand, magma, sculk sensor, respawn anchor | 1,441 | Most are placement and state only. Behaviour can follow per block. | Ready |
| P3 | **Operator list and console command source,** plus the vanilla commands the tests use: `/gamerule`, `/damage`, `/difficulty`, `/enchant`, `/summon` with NBT, `/item`, `/effect … true`, `/ride`, `/tp`, `/kill`, `/attribute`, `/weather`, `/spawnpoint`. Then wire `harness::grant_operator` and the console hooks. | 1,383 | PRM-01. Dominant in combat (730 of its failures) and World. | Ready |
| P4 | **Crafting results.** Recipes produce an empty result slot. | 984 | Mostly items from P1. Re-measure after P1. | Open |
| P5 | **Item data components:** enchantments, custom names, potion contents, `weapon`, `blocks_attacks`, `death_protection` and others. The current `Item` stores only id, count and damage. | about 200 behind P1/P3 | The creative-slot decoder drops any stack with an unsupported component (CMB-edge_enchant-01). | Open |
| P6 | **Mobs, effects and game modes:** spectator mode; effects such as haste, mining fatigue, slow falling, levitation, darkness, health boost, oozing, wind charged and weaving; mobs such as husk, wither skeleton, guardians, iron golem, wolf, bee and warden | 217 | CMB-26, CMB-05, CMB-edge_effects-01, CMB-edge_mobcfg-04 | Ready |
| P7 | **Protocol join and respawn sequence:** dimension key `smolmc:bootstrap`; missing ChangeDifficulty, SetHeldSlot, ServerData and other join packets; respawn packet order and the last death location | 71 red in Protocol | JOIN-01–05, CMB-11, CMB-edge_death-07/09 | Ready |

## 3. Combat behaviour discrepancies (already reachable)

These fail on vanilla assertions today. Each row links its evidence.

- Knockback goes out before the victim's travel step: mob, arrow and player
  hits send (−0.4, 0.35) instead of (−0.2184, 0.27516). CMB-20,
  CMB-edge_mobcfg-01, CMB-edge_proj2-05.
- Absorption: melee does not consume it (CMB-edge_audit-07), and the index 17
  sync is one tick early (CMB-edge_effects-08).
- Easy difficulty does not scale mob damage (CMB-edge_mobs-01). The damage
  window is not shared between mobs and players (CMB-edge_mobs-03).
- DamageEvent attribution is wrong for zombie, TNT and arrow damage
  (CMB-31, CMB-edge_mobs-02, CMB-edge_defense-03).
- Same-gap item switch and the attack-charge reset order (CMB-03,
  CMB-edge_melee-01/02/03). Charge survives a reconnect (CMB-edge_audit-06).
- Sweep movement limit and inclusive 6.0 reach (CMB-edge_melee-05/06/08).
- Effect tick phase, Poison arithmetic and the hidden-effect chain
  (CMB-edge_effects-03/04/05/09/10).
- Arrows: shooter named as the direct entity, no rebound or keep on a block
  or the damage window, no stuck count, pitch ignored, and no crit flag
  (CMB-edge_proj-01…08).
- A player can be damaged before loading, both on join and after respawn
  (CMB-12, CMB-edge_audit-05).
- PlayerCombatEnter and PlayerCombatEnd are never sent
  (CMB-edge_death-03). ContainerClose is sent to a dead player
  (CMB-edge_death2-05).
- Sounds: lava plays `generic.burn` (CMB-edge_audit-04), inline sound holders
  are used (CMB-16), and no nodamage sound plays where vanilla plays one
  (CMB-09).

Other areas (blocks, crafting, items, survival, world) keep their discrepancy
lists in their area documents under `docs/vanilla-likeness/areas/`.

## 4. Test suite and harness

| # | Work | Status |
| --- | --- | --- |
| T1 | Independent review of every case marked "Awaiting independent validation", combat waves 1–3 first (`docs/vanilla-likeness/areas/combat-edge_*.md`) | Ready |
| T2 | Switch `assert_healthy_except_dimension_chunks` (edge_death2) and `healthy_except_vibration_particles` (edge_audit_events) to plain `assert_healthy`. The harness now decodes both. | Ready |
| T3 | Make `fixture_vitals` send SetHealth to the client. It currently changes state silently, and several slices work around it. | Open |
| T4 | Add a `fight_with`/`duel` option that calls `enable_control` before the first join, so `fixture_effect` works without the copied `fight_ctl` helpers | Ready |
| T5 | Run the combat shard and the full suite with `--test-threads=8` or lower. The default thread count produced 46 load-induced ENV failures. | Ready |
| T6 | Stock reference disk use: `target/vl-reference` is about 14 GB and grows by one fresh world per stock start (intentional since the port-lease change). Add a cleanup command. | Ready |
| T7 | Extend the same edge-case method (slices, stock witnesses, completeness audit) to the remaining categories. Combat and World are complete. Next: Protocol, then Items, Survival, Blocks, Entities, Crafting. The World audit hands off signs, books, beacons, trades, maps, technical blocks, the crafter slot-state packet and `lava_source_conversion` | Open |

## 5. Operations and documentation

The broader verification work (repeatable stock-client checks, long mixed
workloads, reconnect and churn measurements) and the operator documentation
are tracked in [ROADMAP.md](ROADMAP.md#open-work) and
[docs/12_VALIDATION.md](docs/12_VALIDATION.md).
