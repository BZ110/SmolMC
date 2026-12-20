# Area: `entities::edge_tax_decoration_armorstand_*` — armor stand flags, equipment, break drops

Status of every test: **gate-1 validated — ACCEPT (2026-12-16, automated
non-author review; NOT independent human review); integrated on main
(`0721dbc`, local, NOT pushed).** Mutation M1 (expectation-constant form,
labeled) killed.

**UNMASK U1 (2026-12-20, this lane)**: the historical uniform D1
`commands.summon.failed` MISSING setup mask is **RETIRED** — `armor_stand`
is rostered (`MobKind::ArmorStand` `replication/mobs.rs:157`,
`from_name` :210; `/summon` dispatch `commands/handlers.rs:1472-1525`) and
every SmolMC leg now executes its real assertions. Dual-flip outcome:
**0/5 green parity — all 5 legs stay RED as genuine defects** (AS-01/AS-02
below; contracts carried, none weakened). Stock witnesses re-verified exact
FIRST (5/5 `1 passed`, threads=1, before the unmasked smolmc runs). See the
U1 section below for per-row outcomes and evidence.

Module: `crates/sessions/src/vanilla_likeness/entities/`
Run: `cargo test -p smolmc-sessions --features vanilla-likeness vanilla_likeness::entities::edge_tax_decoration_armorstand_`
New files (copy only, prefix `edge_tax_decoration_armorstand_`):

- `edge_tax_decoration_armorstand_support.rs` (constants, helpers, full feasibility trace)
- `edge_tax_decoration_armorstand_flags.rs` (2 scenarios)
- `edge_tax_decoration_armorstand_equipment.rs` (3 scenarios)
- `entities/mod.rs` — 3 registration lines (copy only, between `edge_tax_boss_wither_support` and `edge_tax_equine_chested`)

## Feasibility trace (summary)

`/summon minecraft:armor_stand` **IS reachable in SmolMC** (UNMASK U1,
2026-12-20, re-verified at HEAD `e9f2c1b` + combat-lane working tree):
`MobKind::ArmorStand` (`replication/mobs.rs:157`, non-hostile — absent from
`is_hostile` :445-464, so no peaceful refusal), `from_name` "armor_stand"
(:210, 39-arm `from_name` :175-219), `/summon` dispatch
`commands/handlers.rs summon()` :1472-1525 (StandFlags NBT `stand_flags`
:1203; refusal :1495-1497; `finish_summon` :1367). The historical
uniform mask (6-kind roster era, refusal `handlers.rs:912-914` → later
:1199-1201) is superseded. The mask was emergent (the shared `summon`
helper's `ok()` precondition panic), so unmasking required no test-body
change; the stock witnesses still carry the executed contract. The rows
now surface two SmolMC production gaps (AS-01 command-layer entity
selector; AS-02 no armor-stand gravity) — see Defects.

| Mechanic | Source | Test |
| --- | --- | --- |
| Flag toggles → SetEntityData client-flags byte (index 15), cumulative Small(1)/ShowArms(4)/NoBasePlate(8)/Marker(16) via `setBit` | `decoration/ArmorStand.java:74-78,143-152,503-543`; `server/commands/data/DataCommands.java:445-463`; `EntityDataAccessor.java:41-49,72-74` | `flag_merge_cycle_syncs_client_flags_byte` |
| Unchanged merge → `commands.data.merge.failed`, no packet | `DataCommands.java:49,453-454` | same (negative row) |
| Marker no-gravity negative + falling control (positive trigger) | `ArmorStand.java:133-135,448-453` | `marker_stand_ignores_gravity_control_falls` |
| `/item replace` equips head/chest/legs/feet + mainhand WITHOUT ShowArms (command path has no `canUseSlot` gate); SetEquipment at entity-tick cadence with EquipmentSlot wire ids | `SlotRanges.java:33-52`; `LivingEntity.java:4251-4260,2415-2417,2943,3093-3194`; `SlotAccess.java:28-48`; `EquipmentSlot.java:13` | `item_replace_equips_stand_slots_and_rejects_body` |
| `armor.body` + wolf armor rejected: `canUseSlot(BODY)` false → item validator rejects → `commands.item.target.failed.known_item` | `ArmorStand.java:154-157`; `LivingEntity.java:4239-4242`; `ItemCommands.java:60-62`; `EntityItemAccessor.java:76-79` | same (negative row) |
| Survival break drops: stand item (CustomName copied) + equipment in VALUES order at blockPosition/.above() ±0.25 bands, zero velocity, break sound ×1 | `ArmorStand.java:324-360,414-436`; `Block.java:389-399,420-432`; `ItemEntity.java:419-421`; `loot_table/entities/armor_stand.json` (empty) | `survival_break_drops_equipment_and_named_stand_item` |
| Explosion break drops equipment only (no stand item) | `ArmorStand.java:309-312,422-436` | `explosion_breaks_dropping_equipment_only` |

Wire-index derivation (DATA_CLIENT_FLAGS = 15): `SynchedEntityData.defineId`
→ `util/ClassTreeIdRegistry.java:37-43` per-class ids in declaration order;
Entity 8 accessors (0-7, `Entity.java:257,265-271`), LivingEntity 7 (8-14,
health = 9, `LivingEntity.java:184-190`), ArmorStand extends LivingEntity →
first accessor 15 (`ArmorStand.java:78-84`; poses 16-21). Cross-checked
against the pig pairing rows (health 9, mob flags 15) pinned in
`edge_sync_meta.rs`.

## Exclusions (source-backed)

- Small-hitbox wire effect: dimensions are not packets; only the flag byte is
  observable (`ArmorStand.java:123-131,656-663`).
- `isPushable`/`doPush` entity-push negatives (`ArmorStand.java:187-193`;
  chain `LivingEntity.pushEntities:3428` → `Level.getPushableEntities:654` →
  `EntitySelector.pushableBy:53-61` → `Entity.push:2013-2044`): needs a
  deterministic adjacent mover; open.
- `isIgnoringBlockTriggers` (`ArmorStand.java:498-501`): pressure-plate
  scenario; open.
- `thunderHit` no-op (`:633-634`), `isAffectedByPotions` false (`:636-639`):
  weak positive triggers; open.
- `DisabledSlots` interact path (`:154-157,271-297`): open.
- Pose accessors 16-21: runtime-settable via `/data merge entity {Pose:{…}}`
  (`ArmorStand.java:184`); coverage queued as a follow-up; open here.

## Dedup (referenced, not repeated)

- `edge_persist2_stock.rs:153` / `edge_persist2_smolmc.rs:20`: flag
  persistence across save/restart (NBT round-trip) — different surface.
- `edge_evt_stock.rs:63` + `combat/edge_targets_stands.rs`: wobble/break
  threshold, creative instant kill (no drops), invisible/marker/invulnerable/
  adventure refusals, arrow break, explosion break WITHOUT equipment, fire
  health math. This slice adds only the equipment/named-item drop variants.
- `edge_sync_meta.rs`: spawn pairing metadata + pig `/data merge` deltas.
- `edge_spawn_nbt.rs::equipment_tag_pairs_set_equipment`: spawn NBT → slot
  pairing (not the runtime `/item replace` path).

## Defects

| ID | Class | Test(s) | Vanilla expectation (source) | Observed | Repro |
| --- | --- | --- | --- | --- | --- |
| D1 | MISSING (setup mask) — **RETIRED by UNMASK U1** | all 5 SmolMC legs | `/summon minecraft:armor_stand` succeeds (`SummonCommand.java`; `EntityTypes.java:160`) | was: `commands.summon.failed` uniform setup mask. Now: summon succeeds (`commands.summon.success[entity.minecraft.armor_stand]` observed) — mask superseded by AS-01/AS-02 | `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_tax_decoration_armorstand_` |
| AS-01 | MISSING (unmask U1) | `flag_merge_cycle_syncs_client_flags_byte`, `item_replace_equips_stand_slots_and_rejects_body`, `survival_break_drops_equipment_and_named_stand_item`, `explosion_breaks_dropping_equipment_only` | `EntityArgument.getEntities`/`getEntity` resolve ANY loaded entity matching the selector (`server/commands/arguments/EntityArgument.java`; `EntitySelector.findEntities` matches non-player entities — `ArmorStand.java:160` `EntityTypes.ARMOR_STAND` is summonable and selectable) | the command-layer entity selector resolves ONLY online players: `handlers.rs select()` :65-149 iterates `ops.online()` and `Filter::Type(ty)` models `"player"` (:112) → `@e[type=minecraft:armor_stand,limit=1]` in `/data merge entity` and `/item replace entity` replies `argument.entity.notfound.entity` at the first selector use (summon itself succeeds and pairs) | same shard repro; log `.agent-state/agent/runs/unmask-u1-gates/` |
| AS-02 | MISSING (unmask U1) | `marker_stand_ignores_gravity_control_falls` | a normal (non-marker) stand summoned in mid-air falls under gravity until its box rests on the ground (`ArmorStand.hasPhysics()` :133-135 + `travel` :448-453 → `Entity.travel` gravity branch); the falling control stand is the positive trigger for the marker negative | the control stand NEVER moves: over 40 ticks zero position-carrying packets for it (only `SetTime` events) — `tick_armor_stand` (`replication/mobs.rs:1688-1747+`) models fire damage only, no gravity/travel; the marker no-drift leg passes but is vacuous on SmolMC (the stand emits no position packets at all — downstream mask recorded) | same shard repro |

Classification note (test-only lane — production untouched): AS-01 is a
selector-surface gap (mob-type selectors work on the separate
`combat::damage` `selector_mob` path — proven by the iron-golem `/damage`
leg in the U1 golem shard — but NOT on the generic `select()` path used by
`/data` and `/item`); AS-02 is an entity-simulation gap. Both are
DISCREPANCY-adjacent by wording but classified MISSING (the surfaces —
non-player entity selection in `select()`, armor-stand gravity — are absent,
not behaving differently).

## Gate results

- **Gate 1 (compile)**: `cargo test -p smolmc-sessions --features
  vanilla-likeness --no-run` rc=0; zero warnings from the three new files
  (the single crate warning is the pre-existing `edge_raid_bottle.rs:362`
  unused variable). Log: `staging/compile3.log` (isolated copy).
- **Gate 2 (SmolMC)**: `scripts/vanilla_likeness/test.sh
  vanilla_likeness::entities::edge_tax_decoration_armorstand_` — registered
  10 (5 SmolMC + 5 `#[ignore]` stock), executed 5, passed 0, failed 5,
  ignored 5, rc=101. All five failures are the uniform D1
  `commands.summon.failed` SETUP mask (panics at `edge_spawn_support.rs:356`
  naming the vanilla success key), e.g.
  `/summon minecraft:armor_stand 2.5 64.0 0.5 {}: vanilla replies with
  success commands.summon.success; got: commands.summon.failed`. Logs:
  `staging/gate2_smolmc.log` (first code) and `gate2_smolmc_run2.log`
  (final code — identical 5 masks; rc=101 both).
- **Gate 3 (stock 26.3)**: `VL_REFERENCE_ROOT=<main checkout> scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_tax_decoration_armorstand_ -- --ignored --test-threads=2` — run1 2/5 passed (3 authoring-side expectation errors, root-caused below and fixed WITHOUT weakening), run2 3/5 (x/z band centres), run3 **5 passed / 0 failed / rc=0** (49.03 s). Logs: `staging/gate3_stock.log`, `gate3_stock_run2.log`, `gate3_stock_run3.log`.
- **Mutation M1 (expectation-constant form — LABELED)**: a production mutant
  is not formable (SmolMC has no armor-stand implementation to mutate; its
  legs die at the D1 summon mask, and stock is a read-only witness), so the
  mutation is an expected-value-constant control (same labeling as the
  boss-dragon slice). Mutant: `DATA_CLIENT_FLAGS` 15→8 in the support
  constant. Target `stock_flag_merge_cycle_syncs_client_flags_byte`:
  baseline PASS (run3) → mutant FAILED at the intended first-row assertion
  (`edge_tax_decoration_armorstand_flags.rs:78`, "expected ... index 8 = 1"
  vs the actual index 15 — behavioral, not compile/setup/timeout;
  `staging/mutation_target.log`, rc=101) → companion
  `stock_marker_stand_ignores_gravity_control_falls` PASS under the mutant
  (`staging/mutation_companion.log`, 22.98 s) → reverted (byte-exact sed
  inverse, constant back to 15) → target re-run PASS
  (`staging/mutation_revert_verify.log`, 16.52 s). Staged hashes in
  `staging/MANIFEST.sha256`.

## UNMASK U1 (2026-12-20) — dual-flip outcome per row

Operation: remove the stale uniform SETUP mask premise (emergent — the
`summon` helper precondition), re-verify the summon path, run stock FIRST,
then the unmasked smolmc side. No assertion touched (comment-only text
corrections; assert-occurrence parity preserved). Base `e9f2c1b` +
combat-lane working tree; copy `/tmp/vl-work/ent-unmask-u1`.

| Row | Stock witness (exact, threads=1) | SmolMC leg after unmask | Classification |
| --- | --- | --- | --- |
| `flag_merge_cycle_syncs_client_flags_byte` | PASS `1 passed` (18.10 s, `test-yc6wbf18`) | RED — `/data merge entity @e[type=minecraft:armor_stand,limit=1] {Small:1b}` → `argument.entity.notfound.entity` | AS-01 MISSING |
| `marker_stand_ignores_gravity_control_falls` | PASS `1 passed` (25.07 s, `test-lzhaqakm`) | RED — control stand never moved (marker leg passes vacuously) | AS-02 MISSING |
| `item_replace_equips_stand_slots_and_rejects_body` | PASS `1 passed` (17.75 s, `test-4jvfkkan`) | RED — `/item replace entity @e[...] armor.head ...` → `argument.entity.notfound.entity` | AS-01 MISSING |
| `survival_break_drops_equipment_and_named_stand_item` | PASS `1 passed` (14.19 s, `test-w3pd8pvv`) | RED — same selector gap at the first `/item replace` equip | AS-01 MISSING |
| `explosion_breaks_dropping_equipment_only` | PASS `1 passed` (16.10 s, `test-whq30tym`) | RED — same selector gap at the first `/item replace` equip | AS-01 MISSING |

Shape: **0 green parity / 5 defect reds**, all carrying their contracts
(none masked, none weakened). Evidence: `.agent-state/agent/runs/unmask-u1-gates/`
(MANIFEST/REPORT/witnesses/ + shard logs `shard-11x0t9et`, `shard-e2kyi1da`;
stock logs `witnesses/stock-1..5`). No gate-4 mutation round (task
directive: pre-existing law rows, stock-backed). Remaining masked legs in
this family: **none** — the family mask is fully retired.

## Gate-3 traps found while tracing (stock differential evidence)

1. **Drop velocity is the ItemEntity constructor toss, not zero**:
   `ItemEntity.java:70-75` sets
   `setDeltaMovement(rand*0.2−0.1, 0.2, rand*0.2−0.1)` — y is exactly 0.2
   (LpVec3-quantised to 0.2000244155527071), x/z within ±0.1. The first
   draft asserted zero velocity; corrected to the source toss contract
   (`assert_toss`).
2. **Static markers receive periodic zero-delta `MoveEntity` resyncs**
   (~every 10 ticks on stock). "No position packet" was too strict; the
   contract is no NET displacement — the test reconstructs the position via
   `track()` and requires every entry to equal the spawn cell exactly.
3. **TNT craters drop their own block items**: the 670-block blast on the
   flat terrain added 6 extra ItemEntities; the explosion scenario filters
   equipment drops by name and asserts the absence of an `armor_stand` drop
   instead of a raw total.
4. **Pop bands have different x and z centres** (cell x 8.5 / z 0.5): the
   first `in_range` used one centre for both axes; corrected to (cx, cz).

## Open questions

- OQ-1: none specific to this slice; the wobble-threshold boundary offset
  question (OQ-1 in `entities-edge_evt.md`) does not apply here (the break
  hit's driven game-time diff is 2, comfortably ≤ 5).