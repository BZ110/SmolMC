# Entities edge slice: `edge_drops2` — the D-family completion rows (drops-completions)

Slice: `edge_drops2` (parent-queued family after G7 natspawn, tree HEAD
`c91d35d`; five rows: D06 completion, D14, D15 completion, D17, D18).
Mode: EXPAND/AUDIT (tests only; no production, no shared harness, no
existing-test edits). Copy: isolated working copy
(`scripts/vanilla_likeness/isolated_copy.sh ent-drops2`, `unz/` symlinked
read-only, build cache an APFS clone of the main
`target/vanilla-likeness-opt`). All tests are **gate-1 validated — INTEGRATED in `a8c08e3` (automated review, 2026-12-13)**; see STATUS below.

## Scope

The five delegated rows, and what each pins versus cites:

| Row | Status before this slice | What `edge_drops2` adds | What it cites (never re-pins) |
| --- | --- | --- | --- |
| D06 fire/soul-fire/cactus/TNT destruction of dropped items + netherite survival | PARTIAL — `edge_drops_life.rs` pins the plain-item destruction ticks (fire 3, soul fire 2, cactus 5), the netherite fire/soul-fire survival + cactus death, and the TNT falloff geometry (7.2/7.25, netherite dies); `items/entity.rs` pins lava (baseline-RED rows) | The `Invulnerable:1b` (`permanentlyInvulnerable`) immunity against fire/soul fire/cactus/explosion (H1-H4) and the `Health` NBT accumulator (H5); the REACHABLE Q-drop TNT row lives in D17/G1 | `edge_drops_life.rs` rows above; `items/entity.rs` lava rows |
| D14 equipment item drops | UNTESTED as a path | The 26.3 mob equipment-drop path pinned end to end: four-slot iteration with per-slot damage bands (E1), the default 0.085 statistical band (E2, stock-only), the pickup→guaranteed-drop interaction (E3) | `edge_spawn_nbt.rs` (equipment NBT→slot wire pairing; `/kill` preserved-only drop; player-kill 1.0/0.0 mainhand rows); `edge_loot2_matrix.rs` A2/A8 (the 109-table oracle) |
| D15 fire-smelting drops | PARTIAL — `combat/edge_enchant_items.rs::fire_aspect_loot` pins the ATTACKER branch (killing Fire Aspect blow → cooked meat; no-Fire-Aspect negative) | The VICTIM-fire branch (`is_on_fire`): burning `/kill` → cooked (S1), unburned `/kill` → raw negative (S2), and the NBT-free Fire Aspect ignite → burn-kill → cooked row that runs on BOTH backends (S3) | `edge_enchant_items.rs` attacker branch + its negative; `lifecycle_deep::cow_summoned_with_fire_nbt_burns_for_8_ticks_of_damage` (baseline FAILED — read for the save-data path, NOT re-pinned, NOT fixed; S1 derives its own fire fixture); `edge_loot2` table oracle |
| D17 mobGriefing gating | UNTESTED | The full 43-site consumer inventory (gate table below); the TNT negative gate (griefing OFF does NOT spare items — G1, the slice's only REACHABLE item-explosion red); the creeper positive gate pair (OFF spares item + breaks nothing — G2; ON destroys on the blast tick — G3) | `edge_breed_transform.rs` (powered blast geometry, swell band); `edge_ai_goals2*` (door-break griefing rows); `edge_mobcfg_hostiles.rs` (wither-rose griefing row); `edge_breed_interact.rs` (sheep-eat griefing note) |
| D18 mob item pickup | UNTESTED | The pickup gate pair (CanPickUpLoot zombie takes the sword — P1; default-false zombie never does — P2) and the piglin loved-item OFF-HAND row (P3) | — (no existing coverage found) |

## SmolMC surface investigation (findings with source cites)

Investigated BEFORE authoring (production reads are trigger-learning only;
no SmolMC value is an expectation source):

1. **Gamerules are stored, consumed narrowly.** `/gamerule` works on both
   backends (`commands/gamerule.rs:112-150`: set → `commands.gamerule.set`,
   query → `commands.gamerule.query`, same value → `commands.gamerule.not_set`;
   the rule store is real). The FULL production consumer list for
   `Rule::MobGriefing` is exactly ONE site: `replication/mobs.rs:1025-1026`
   (creeper explosion → `sim_explode_radius(ep, 3.0, griefing, ...)` — the
   BLOCK-destruction flag). There is NO consumer for: item damage
   (`ItemEntity.hurtServer:306`), explosion item effects
   (`ServerExplosion.shouldAffectBlocklikeEntities`), mob pickup
   (`Mob.aiStep:518`), or anything piglin. (`Rule::MobDrops` has one
   consumer, `mobs.rs:739` — death loot; `Rule::BlockDrops` three;
   `Rule::TntExplodes` one — for context.)
2. **Mobs exist only via `/summon` with NO NBT.** `commands/handlers.rs:889-930`:
   the summon handler parses `Motion` (projectiles) and `fuse` (TNT) only;
   `WorldOp::SpawnMob { kind, pos, reply: None }` carries no NBT — every
   mob tag (Fire, CanPickUpLoot, equipment, drop_chances, NoAI, Health,
   ignited) is dropped (LXM-05 family). The roster is the six `MobKind`s
   (`replication/mobs.rs:53-64`): cow, pig, sheep, zombie, skeleton,
   creeper — no piglin (`MobKind::from_name` → None →
   `commands.summon.failed`).
3. **`/summon minecraft:item` cannot create item entities** (ENT-edge_drops-01,
   still present at `c91d35d`: `summoned()` in `handlers.rs:854-878` matches
   only tnt/lightning_bolt/snowball/egg/ender_pearl/arrow, then
   `MobKind::from_name` fails → `commands.summon.failed`). The REACHABLE
   item-entity paths are: player Q-drop (`LivingEntity.drop` pipeline —
   proven by the items slice), mob death drops (`mobs.rs:739-757`), block
   drops, explosion block drops (`sim_explode_radius` → `item_spawn`).
4. **No mob item-pickup logic exists at all.** No `canPickUpLoot` consumer
   anywhere in `crates/sessions/src` (grep: only test-doc mentions); mobs
   never interact with item entities.
5. **Equipment drops do not exist.** `replication/mobs.rs:140-177
   `fn drops(rng, burning)`` produces only the hardcoded food/leather lists
   — no equipment concept; combined with (2), no mob can even HOLD
   equipment there.
6. **No hazard logic for item entities.** `sim_explode_radius`
   (`replication/entities.rs:1548-1719+`) breaks blocks, pops block drops
   and hits PLAYERS only — it never iterates item entities; the player
   hazard system (`combat.rs:1263+`, `hazard_contact` 4896-4910) covers
   players; mobs have `fire_ticks` burn logic (`mobs.rs:251-270` — 1.0
   damage per second while burning, refuel at 160/300 in lava/sun) but no
   code path damages item entities by fire, cactus, lava or blast. (The
   baseline run status of `items::entity::lava_destroys_ordinary_item` is
   FAILED in every recorded run — consistent.)
7. **Fire Aspect ignite + burning-flag drops DO exist for mobs.**
   `combat.rs:4126,4149-4151` (post-attack `ignite_mob`, inert when the
   victim is already dying — `mobs.rs:671-682`), `mobs.rs:837-848` (the
   `on_fire_flag` sync, bit 0 of the shared-flags entity-data packet 0x65 —
   decodable as `Cb::EntityData` index 0), and `mobs.rs:740`
   `drops(rng, mob.on_fire_flag)` → `mobs.rs:145-172` burns the food list
   (beef→CookedBeef etc.). This is the SmolMC-reachable path S3 witnesses.

## Files and registration

New files (copy only; registered in the COPY's `entities/mod.rs` — the
coordinator re-registers additively in main):

- `crates/sessions/src/vanilla_likeness/entities/edge_drops2_support.rs` —
  the source-derived formulas (fire/soul-fire/cactus destruction ticks,
  equipment damage range, smelted count, binomial tail, blast-geometry
  cross-checks) + the self-check.
- `crates/sessions/src/vanilla_likeness/entities/edge_drops2_hazards.rs` —
  D06 rows H1-H5 (5 duals = 10 tests).
- `crates/sessions/src/vanilla_likeness/entities/edge_drops2_smelt.rs` —
  D15 rows S1-S3 (3 duals = 6 tests).
- `crates/sessions/src/vanilla_likeness/entities/edge_drops2_equipment.rs` —
  D14 rows E1, E3 (2 duals = 4 tests) + E2 stock-only witness (1 test).
- `crates/sessions/src/vanilla_likeness/entities/edge_drops2_griefing.rs` —
  D17/D18 rows G1-G3, P1-P3 (6 duals = 12 tests).

`mod` lines appended at the end of `entities/mod.rs` (rustfmt keeps them in
the appended block):

```rust
mod edge_drops2_equipment;
mod edge_drops2_griefing;
mod edge_drops2_hazards;
mod edge_drops2_smelt;
mod edge_drops2_support;
```

Run commands (from the copy):

```sh
export CARGO_TARGET_DIR=$PWD/target/vanilla-likeness-opt   # APFS clone of the main cache
CARGO_BUILD_JOBS=2 nice -n 10 scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_drops2 -- --test-threads=4
VL_REFERENCE_ROOT=<main checkout> CARGO_BUILD_JOBS=2 nice -n 10 \
  scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_drops2 -- --ignored --test-threads=2
```

## Coverage matrix

### D06 — hazard destruction completions (`edge_drops2_hazards.rs`)

| Row | Vanilla source | Scenario | SmolMC | Stock |
| --- | --- | --- | --- | --- |
| H1 | `Entity.java:185,2255,2345` (`Invulnerable` → `permanentlyInvulnerable`), `Entity.isInvulnerableToBase:3291-3292`, `tags/damage_type/bypasses_invulnerability.json` = {out_of_world, generic_kill} ONLY, `ItemEntity.hurtServer:304-305` first gate; fire model `BaseFireBlock.entityInside:127-133` + `fireIgnite:135-148` + `Entity.baseTick:582-592` | `invulnerable_stone_survives_fire`: control stone dies at tick 3 (positive trigger), Invulnerable stone survives 40 | SETUP MASK (item summon, ENT-edge_drops-01) | witness |
| H2 | as H1 with `SoulFireBlock` fireDamage 2 | `invulnerable_stone_survives_soul_fire`: control dies at tick 2 | SETUP MASK | witness |
| H3 | `CactusBlock.entityInside:127-129` (1/tick, not fire) | `invulnerable_stone_survives_cactus`: control dies at tick 5 | SETUP MASK | witness |
| H4 | `ServerLevel.explode:1291-1293` (TNT → DESTROY_WITH_DECAY, ungated), `ServerExplosion.shouldAffectBlocklikeEntities:343-348`, `ItemEntity.ignoreExplosion:324-326` — the item IS hit, `hurtServer` refuses it | `invulnerable_stone_survives_explosion`: control at dx -1.0 dies on the blast tick, Invulnerable at dx +1.0 survives (equal geometry — only the tag differs) | SETUP MASK | witness |
| H5 | `ItemEntity.readAdditionalSaveData:343` (`getShortOr("Health", 5)`), damage model as H1 | `health_12_stone_in_fire_dies_on_tick_7`: Health:12 dies at tick 7 (1 + ceil(11/2)); the formula is cross-checked against the health-5 anchor (tick 3) and re-simulated per-tick for h = 1..20 in the self-check | SETUP MASK | witness |

### D15 — fire-smelting victim branch (`edge_drops2_smelt.rs`)

| Row | Vanilla source | Scenario | SmolMC | Stock |
| --- | --- | --- | --- | --- |
| S1 | `cow.json` pool1 `furnace_smelt` gated `any_of[this.flags.is_on_fire, direct_attacker.mainhand #smelts_loot]`; `SmeltItemFunction.run` (`use_input_count` default true → count×1 capped at 64); fire fixture `{Fire:160s}` via `Entity.load:2342` | `burning_cow_killed_by_command_drops_cooked_beef`: `/data get ... Fire` ∈ [140,160] precondition proof → `/kill` → cooked_beef 1..=3, raw 0, leather 0..=2 | DESIGNED RED — observed `argument.entity.notfound.entity` at the `/data get` UUID argument (ENT-edge_drops2-02; S3 carries the reachable evidence) | witness |
| S2 | condition-false arm | `unburned_cow_killed_by_command_drops_raw_beef`: raw 1..=3, cooked 0, leather 0..=2 (portable charged-sword kill — the `@e[type=...]` selector is a KNOWN MISSING SmolMC path) | EXPECTED GREEN (`mobs.rs:144-156` raw beef [1,3] — positive complementary evidence, the edge_loot2 dyed-sheep pattern) — **OBSERVED GREEN** | witness |
| S3 | `fire_aspect.json` post_attack → `ignite` linear(4.0,4.0) s → `Ignite.apply` → `igniteForSeconds(4.0)` = 80 ticks; `Ignite.java`; burn-kill while burning (`Entity.baseTick` onFire 1.0/20 ticks; SmolMC `mobs.rs:264-266` 1.0/s) | `fire_aspect_ignite_then_kill_drops_cooked_beef`: Fire Aspect I netherite sword (portable `/give` + slot-36 read-back), charged strike 1 (8.0 dmg — attribute 1+3+4 at scale 1.0) leaves the 10 HP cow at 2 HP burning; the burn ticks finish it inside the 80-tick window (vanilla ~tick 21; SmolMC ~40-45); cooked 1..=3, raw 0 | witness — the SmolMC-REACHABLE victim-branch row (ignite via `combat.rs:4149-4151`, drop via `mobs.rs:740` `drops(rng, on_fire_flag)`) | witness |

### D14 — equipment drops (`edge_drops2_equipment.rs`)

| Row | Vanilla source | Scenario | SmolMC | Stock |
| --- | --- | --- | --- | --- |
| E1 | `Mob.dropCustomDeathLoot:968-1004` (per-slot loop over `EquipmentSlot.VALUES` — 8 slots, `EquipmentSlot.java:14,17`; chance 1.0 → `nextFloat() < 1.0` always; damage roll `[4, max]` for max ≥ 4 — `Mth.nextInt` algebra in the self-check; `spawnAtLocation` exact position) | `four_slot_equipment_drops_on_player_kill`: sword/shield/boots/helmet at 1.0 in four slots → exactly four drops, count 1, exact position, per-slot damage bands; further drops ⊆ zombie.json player-kill set | DESIGNED RED at the drop assertion (summon + kill pass; `mobs.rs` drops have no equipment concept — MISSING, doubly masked by the NBT drop) | witness |
| E2 | `DropChances.DEFAULT_EQUIPMENT_DROP_CHANCE = 0.085F` (`DropChances.java:11`), `Mob.java:993` | `stock_default_drop_chance_band_48_kills`: 48 default-chance kills on the spread grid → sword drops ≤ 12 (Binomial(48, 0.085), mean 4.08, P(fail) = P(X≥13) = 0.0135%); every drop at its round's position | STOCK-ONLY (a `dual!` SmolMC side would pass VACUOUSLY — no equipment drops exist at all; AUTHORING forbids the padding; E1 carries the SmolMC red). Disclosed blind spot: the band cannot see a hypothetical "default = 0" | witness (bare `#[ignore]`, the `protocol/stock_reference.rs` pattern) |
| E3 | `Mob.pickUpItem:574-587` → `equipItemIfPossible:589-620` → `setItemSlotAndDropWhenKilled:622-625` → `setGuaranteedDrop:672-674` → `DropChances.withGuaranteedDrop` (2.0 > 1.0 = preserved, `DropChances.java:52-54`); `Mob.java:994` damages only NON-preserved | `picked_up_sword_drops_guaranteed_on_kill`: pickup (proven in-window) → `/kill` → the sword drops undamaged at the zombie's position | SETUP MASK (item summon; SmolMC has no pickup logic at all — recorded below) | witness |

### D17/D18 — mobGriefing gates + mob pickup (`edge_drops2_griefing.rs`)

| Row | Vanilla source | Scenario | SmolMC | Stock |
| --- | --- | --- | --- | --- |
| G1 | `ServerLevel.explode:1291-1293` (TNT ungated), `ServerExplosion:343-348`, `ItemEntity.hurtServer:306` (PrimedTnt is not a Mob → gate inert), damage ~46.9 at 1.0 block (self-check) | `tnt_destroys_qdropped_item_with_griefing_off`: the REACHABLE scene — Q-drop stone (40-tick delay, `createItemStackToDrop:3683`), settle, player hops 10 blocks away, fuse-1 TNT 1.0 block from the settled item → item removed on the blast tick DESPITE `mob_griefing false` | DESIGNED RED — OBSERVED: explosion proven (TNT removed tick 30) + item survived (ENT-edge_drops2-04, reachable MISSING) | witness |
| G2 | `Creeper.explodeCreeper:237-244` (MOB interaction, radius 3), `ServerLevel:1288-1290` (griefing off → KEEP), `ItemEntity.ignoreExplosion:324-326`; vehicle: `Creeper.tick:130-156` ignited swell (no AI needed) | `creeper_blast_sparing_item_with_griefing_off`: NoAI ignited creeper at (3.5,64,0.5), NoGravity never-pickable stone at (3.5,65,2.5) → blast geometry pinned (one Explode, radius 3.0, centred) + item survives + ZERO block-change packets (BlockUpdate/SectionBlocks) in the window | SETUP MASK (item summon) | witness |
| G3 | as G2 with the default rule (DESTROY_WITH_DECAY) | `creeper_blast_destroying_item_with_griefing_on`: same geometry → item removed on the blast tick (damage ~22.4 vs health 5, self-check) | SETUP MASK (item summon) | witness |
| P1 | `Mob.aiStep:505-534` (gate 518; reach `ITEM_PICKUP_REACH=(1,0,1)` 108,570-572; per-item 526; `pickUpItem:574-587`; `take` → `ClientboundTakeItemEntityPacket` `LivingEntity.java:3549-3551`); the loop runs under NoAI (`LivingEntity.tick:2953-2955` unconditional); `Zombie.wantsToPickUp:413-414` rejects only glow ink sacs | `looting_zombie_picks_up_sword`: CanPickUpLoot zombie + sword 1 block north → TakeItemEntity(item, zombie, 1) + SetEquipment slot 0 + item discarded, all in ≤ 10 ticks | SETUP MASK (item summon; and no pickup logic exists at all — finding 4) | witness |
| P2 | `Mob.java:140,152` (`canPickUpLoot` default FALSE), `Mob.readAdditionalSaveData:447` | `plain_zombie_never_picks_up_sword`: same scene WITHOUT the tag → no TakeItemEntity, item still present, no equipment — 20 ticks (double window); the positive trigger (item in reach) is proven in the same scene | SETUP MASK (item summon) | witness |
| P3 | `Piglin.wantsToPickUp:364-365` (rule AND flag AND `PiglinAi.wantsToPickup` — the rule check is REDUNDANT with `Mob.aiStep:518`: the loop never runs with the rule off); `PiglinAi.wantsToPickup:397-409` (loved item → offhand-free && hasSpace, `Piglin.canAddToInventory:126-128`); `PiglinAi.pickUpItem:256-282` → `holdInOffhand:284-290` → `Piglin.holdInOffHand:355-361` → OFF HAND = wire slot 1 (`EquipmentSlot.java:14`); `tags/item/piglin_loved.json` contains golden_sword | `piglin_holds_golden_sword_in_offhand`: NoAI CanPickUpLoot piglin + golden sword → TakeItemEntity + SetEquipment slot 1 + discard | ROSTER MASK (piglin ∉ MobKind — fails at the FIRST summon, `commands.summon.failed`) | witness |

### The full `MOB_GRIEFING` consumer inventory (D17 gate table)

Every `GameRules.MOB_GRIEFING` / `mobGriefing` site in `unz/net/minecraft`
(grep census, 43 matches incl. the registry line and a data fix), classified:

| Site | Gate | Classification |
| --- | --- | --- |
| `GameRules.java:56` | the rule itself (`registerBoolean("mob_griefing", MOBS, true)`) | cited by every row |
| `ItemEntity.java:306` | mob-caused damage refused when the rule is off | TRACED-UNWITNESSABLE: no reachable vanilla scenario deals Mob-DIRECT damage to an ItemEntity — every reachable item-damage source is non-mob (`in_fire`/`on_fire`/`cactus`: null entity; explosion: the TNT/wind-charge entity) or pre-skipped by the explosion's own gate (MOB interaction + off → KEEP → `ignoreExplosion`). Recorded as an open branch, NOT a test (no fabricated scenario) |
| `Mob.java:518` | the pickup loop gate | P1/P2 |
| `Piglin.java:365` | piglin pickup (redundant with `Mob.aiStep:518`) | P3 + redundancy note |
| `ServerExplosion.java:343-347` | `shouldAffectBlocklikeEntities` (items, minecarts) | G1 (TNT: ungated) + G2/G3 (MOB: gated) |
| `ServerLevel.java:1289` | MOB interaction → KEEP when off | G2/G3 |
| `ServerExplosion.java:339` | `canTriggerBlocks` (TRIGGER_BLOCK + breeze wind charge) | out of slice (wind charge/block triggering; no summonable vehicle) |
| `VehicleEntity.java:84` | minecart/boat ignore mob-source explosions | out of slice (vehicles, not item entities) |
| `BlockAttachedEntity.java:100`, `ArmorStand.java:303` | the same mob-damage gate as `ItemEntity:306` | out of slice (paintings/item frames/armor stands) |
| `LivingEntity.java:1629` | wither-rose placement | covered by `edge_mobcfg_hostiles.rs` (wither_rose row — cited) |
| `LargeFireball.java:38`, `SmallFireball.java:64` | ghast fireball block damage / target choice | out of slice (no ghast vehicle in the roster) |
| `Ravager.java:157,245` | block stepping / roar targeting | out of slice (no ravager in the roster) |
| `WeavingMobEffect.java:29` | cobweb weaving on kill | out of slice |
| `Projectile.java:420` | non-player-owner projectile block breaking | out of slice |
| `WitherBoss.java:328` | wither skull block destruction | out of slice (no wither in the roster) |
| `Silverfish.java:164,201` | block entering / infestation | out of slice |
| `NautilusAi.java:54`, `GoatAi.java:52` | armor-stand target filtering | out of slice |
| `SulfurCube.java:326` | explosion-interaction choice | out of slice |
| `EnderDragon.java:465` | dragon block destruction | out of slice |
| `Enderman.java:480,522` | carried-block pickup/placement screams | out of slice |
| `Fox.java:1335` | block collecting | out of slice |
| `Evoker.java:337` | fangs | out of slice |
| `SnowGolem.java:105` | snow-related gate | out of slice |
| `EatBlockGoal.java:69,78` | sheep block eating | covered by the breed slices' mobGriefing notes (cited) |
| `RemoveBlockGoal.java:39` | block-removal goal gate | out of slice |
| `PowderSnowBlock.java:76` | fire-in-powder-snow melting | out of slice |
| `Rabbit.java:628` | rabbit gate | out of slice |
| `BreakDoorGoal.java:36` | zombie door breaking | covered by `edge_ai_goals2*` (cited — and MISSING on SmolMC there, ENT-edge_ai_goals2-01) |
| `FarmlandBlock.java:109`, `PitcherCropBlock.java:109`, `CropBlock.java:156`, `TurtleEggBlock.java:179`, `HarvestFarmland.java:44` | trampling family | out of slice (blocks domain) |
| `Allay.java:341` | allay item matching | out of slice (no allay in the roster) |
| `GameRuleRegistryFix.java:44` | save-data rename fix (not behavior) | N/A |

### Support self-checks (`edge_drops2_support.rs`)

`edge_drops2_support_self_check` recomputes independently: the fire/soul/
cactus destruction-tick formulas against the established anchors (5 → 3/2/5)
AND by per-tick simulation for h = 1..20; the Health:12 → 7 row; the
equipment damage ranges ([4,250] reproducing the `edge_spawn_nbt` anchor,
[4,195] iron boots = 13x15, [4,165] iron helmet = 11x15, [4,336] shield —
the armor maxima are registry-derived, `ArmorType.java:22-24` x
`ArmorMaterials.java:13`, NOT hardcoded guesses); the smelted-count formula
(1:1 + the cap branch); the Binomial(48, 0.085) tail (P(X≥13) < 0.02%, plus
the sensitivity checks for the 1.0/0.5 hypotheticals); and both blast
geometries (G1 ~46.9 damage, G2/G3 ~22.4, the creative-rig player inside
the blast absorbed per `Player.hurtServer:681-682`).

## Defects (SmolMC side)

Every designed red with its observed first failure (shard run
`drops2_smol2.log`, 2026-12-13, `--test-threads=4`, rc=101):

| ID | Class | Test(s) | Vanilla expectation (source) | Observed first failure |
| --- | --- | --- | --- | --- |
| ENT-edge_drops2-01 | MISSING (setup mask, ENT-edge_drops-01 family) | `invulnerable_stone_survives_{fire,soul_fire,cactus,explosion}`, `health_12_stone_in_fire_dies_on_tick_7`, `picked_up_sword_drops_guaranteed_on_kill`, `creeper_blast_{sparing_item_with_griefing_off,destroying_item_with_griefing_on}`, `looting_zombie_picks_up_sword`, `plain_zombie_never_picks_up_sword` (10 tests) | `/summon minecraft:item <pos> {Item:...}` creates the item entity (`SummonCommand.createEntity` accepts any summonable type; `ItemEntity` is summonable with an `Item` tag) | `commands.summon.failed` at the item-summon precondition (`edge_drops_support.rs` cmd gate) — the behaviour assertions behind it never ran |
| ENT-edge_drops2-02 | MISSING (setup mask, ENT-edge_sync-02 entity-argument family + LXM-05) | `burning_cow_killed_by_command_drops_cooked_beef` | `/data get entity <uuid> Fire` reads the entity's save data (the `Fire` short, `Entity.java:2342`) | `argument.entity.notfound.entity` — the `/data` handler cannot resolve the UUID entity argument, so the Fire-tag question is never reached (and the summon NBT is dropped anyway) |
| ENT-edge_drops2-03 | MISSING (roster mask) | `piglin_holds_golden_sword_in_offhand` | `/summon minecraft:piglin` (piglin is a vanilla summonable entity; `Piglin.wantsToPickUp:364-365` + the loved-item OFF-HAND path) | `commands.summon.failed` at the FIRST summon — piglin ∉ the six-species `MobKind` roster (`replication/mobs.rs:53-64`) |
| ENT-edge_drops2-04 | MISSING (reachable — the slice's load-bearing red) | `tnt_destroys_qdropped_item_with_griefing_off` | a TNT blast destroys items regardless of `mob_griefing` (`ServerLevel.explode:1291-1293` TNT → DESTROY_WITH_DECAY ungated; `ServerExplosion:343-348`; `ItemEntity.hurtServer:306` inert — PrimedTnt is not a Mob) | the explosion demonstrably happened (TNT removed at tick 30, crater, Explode path) and the Q-dropped stone 1.0 block away SURVIVED — `sim_explode_radius` (`replication/entities.rs:1548+`) never touches item entities. This is the reachable Q-drop scene: the blast-vs-item interaction is MISSING on a path SmolMC can actually construct |
| ENT-edge_drops2-05 | MISSING (reachable) | `four_slot_equipment_drops_on_player_kill` | a player-killed mob drops its equipment per `Mob.dropCustomDeathLoot:968-1004` (chance 1.0 → deterministic drop, `[4, max]` damage roll, exact position) | the summon + charged-sword kill preconditions PASS (the zombie dies in-window) but ZERO equipment drops: only the hardcoded `mobs.rs:173` rotten_flesh×2 appeared — the equipment-drop path is absent (and the equipment NBT is dropped anyway — doubly masked; the stock witness carries the contract) |

The three GREEN SmolMC results are positive complementary evidence, not
coverage of the masked rows: `edge_drops2_support_self_check` (the formula
recomputation), `unburned_cow_killed_by_command_drops_raw_beef` (the
condition-false arm matches the hardcoded raw-beef drops) and
`fire_aspect_ignite_then_kill_drops_cooked_beef` (the SmolMC-REACHABLE
victim-fire branch: Fire Aspect ignite → burn-kill while burning →
`mobs.rs:740` `drops(rng, on_fire_flag)` → CookedBeef — the whole chain
works end to end).

## Traps found while tracing

1. **The delegation premise for D14 was factually wrong, and `unz/` wins.**
   The task line said "26.3 is loot-table-driven: `LivingEntity.dropEquipment:1661`
   is EMPTY/legacy — the equipment→loot-container path". Source truth:
   `dropEquipment` IS empty in `LivingEntity` (1661), but the mob equipment
   path in 26.3 is `Mob.dropCustomDeathLoot` (968-1004) — a hardcoded
   per-slot chance loop, NOT loot-table-driven. The `minecraft:equipment`
   keys inside the entity loot tables (pig.json:35, chicken.json:55,
   zombie_villager.json:80, ...) are loot CONDITIONS (the attacker's
   `#smelts_loot` main-hand check feeding D15), not drop mechanisms. The
   slice pins the real path and records the correction here.
2. **`ItemEntity.hurtServer:306`'s mob gate is defensive, not observable.**
   See the gate table — no reachable scenario distinguishes it; recording
   it as an open branch instead of inventing a vehicle.
3. **The Q-drop item is the ONLY reachable item entity on SmolMC** — which
   makes G1 the slice's only reachable item-explosion red. The Q-drop flight
   is bounded (≤ 14 ticks, items/entity.rs lava row) and lands ~2-4 blocks
   south (projectiles_deep.rs:910 comment); the scene reads the SETTLED
   position from the client view and places the TNT relative to it, so the
   geometry is exact on both backends at any drift.
4. **SmolMC movement validation caps single-packet moves at 10 blocks**
   (`movecheck.rs:178-191`, loot2 trap 11) — G1's 10-block retreat uses two
   5-block `place` hops.
5. **The ignited NoAI creeper needs no target.** `Creeper.tick:133-135`
   swells an `ignited` creeper every tick regardless of AI/goals; the
   `NoAI:1b,ignited:1b` summon is the deterministic blast vehicle
   (`edge_breed_transform.rs` proves the [t0+29, t0+33] Explode band for
   the powered variant; the unpowered radius field is 3.0 vs 6.0).
6. **S3's kill mechanism is usually the BURN, not strike 2** — the charged
   strike leaves the cow at 2 HP and the 80-tick burn finishes it (vanilla
   ~tick 21, SmolMC ~40-45) before a re-approach + 40-tick charge could
   land. Both routes die while burning inside the window → identical
   asserted loot; the doc block discloses the race. (`sword_kill`'s
   monotonic-wide death window absorbs the whiffed second strike.)
7. **The E2 band is one-sided BY DESIGN.** A lower bound would flake
   (P(X=0 | 48, 0.085) = 1.41%); the row pins the 0.085 neighbourhood from
   above and the blind spot ("default = 0") is disclosed in LIMITS.
8. **Piglin loved items go to the OFF HAND** (wire slot 1), not the main
   hand — `PiglinAi.pickUpItem:269-272` → `holdInOffhand`. A mainhand
   expectation would be the wrong vanilla fact.
9. **The rig FREEZES stock time, and `wait_events` only quiet-polls.**
   `setup()` calls `b.freeze()` (`edge_spawn_support.rs:97`); the stock
   arm of `wait_events` then polls `quiet()` WITHOUT advancing ticks
   (`edge_spawn_support.rs:164-173`). Anything that needs an entity TICK
   (mob aiStep, fuse countdown, hazard re-damage) must use a stepping
   helper: `edge_drops_support::wait` (ticks `tick step 1` per poll on
   stock), `step`, or `b.tick`. The first stock run
   (`drops2_stock1.log`) lost exactly the three pickup rows this way —
   40 quiet periods, zero `TakeItemEntity` — while the probe
   (`drops2_probe1.log`, stepping) saw take+equip+discard on the FIRST
   aiStep tick. Command-synchronous effects (loot drops from `/kill`,
   `/summon` AddEntity) DO arrive without stepping — S1/S2/S3/G1's
   `wait_events` calls observe those and are correct as-is. The fix
   converted only the three tick-dependent windows to `wait`; no
   expectation was weakened.
10. **Armor durability is registry-derived, never a memorized constant.**
    The first stock run failed E1 with an observed iron-boots roll of 103
    against a WRONG `[4,65]` band — 65 is LEATHER boots (`ArmorType.BOOTS`
    unit 13 × `LEATHER` 5). The iron chain is `Items.java:1355`
    `humanoidArmor(ArmorMaterials.IRON, ...)` → `Item.java:550-551`
    (`durability(type.getDurability(material.durability()))`) →
    `ArmorType.java:22-24` (`unitDurability × multiplier`) →
    `ArmorMaterials.java:13` (IRON multiplier 15): helmet 11×15 = 165,
    boots 13×15 = 195. Corrected to source truth (the observed 103 is
    inside [4,195]); the self-check now carries both derived maxima.

## Open questions

1. `ItemEntity.hurtServer:306`'s mob-damage gate: reachable only through a
   damage source whose `getEntity()` is a Mob AND an interaction that does
   not pre-skip items — no such vanilla path was found in this slice's
   observation model. Recorded, not tested (gate table).
2. Negative `set_count` runtime semantics (loot2 open question 1) — untouched.
3. The SmolMC creeper BLOCK-side griefing consumption (`mobs.rs:1025-1026`)
   has no existing test found (the blast geometry rows are stock-only and
   powered); a blocks-domain wave could own "creeper blast destroys blocks
   with griefing on / spares them with griefing off" on SmolMC.

## Run results

### SmolMC shard (`drops2_smol2.log`, 2026-12-13, rc=101)

`test result: FAILED. 3 passed; 14 failed; 17 ignored; 0 measured; 15175
filtered out; finished in 2.19s` (`--test-threads=4`, 0 warnings from the
slice — the single crate warning is the pre-existing
`edge_raid_bottle.rs:362` residual, left untouched per instruction).

- PASS (3): `edge_drops2_support_self_check`,
  `unburned_cow_killed_by_command_drops_raw_beef` (S2),
  `fire_aspect_ignite_then_kill_drops_cooked_beef` (S3 — the victim-fire
  branch works end to end on SmolMC).
- DESIGNED RED / MASKS (14): exactly the Defects-table rows
  ENT-edge_drops2-01..05 by name (10 item-summon masks + 1 data-argument
  mask + 1 roster mask + 2 reachable reds G1/E1). First-failure texts are
  quoted in the Defects table.
- The first shard pass (`drops2_smol1.log`) differed in exactly two
  respects, both fixed before this log: the self-check had a wrong
  player-geometry constant (the G2/G3 player is INSIDE the blast and the
  creative rig absorbs it — `Player.hurtServer:681-682`; the corrected
  self-check asserts the scene fact), and S2 used the `/kill @e[type=...]`
  selector (a KNOWN MISSING SmolMC path) instead of the portable
  charged-sword vehicle. No expectation was weakened in either fix.

### Stock witnesses — run 1 (`drops2_stock1.log`, 2026-12-13, rc=101)

`test result: FAILED. 13 passed; 4 failed; 0 ignored; 0 measured; 15192
filtered out; finished in 318.30s` (`--ignored --test-threads=2`).

PASSED (13): all five hazard rows (H1-H5 incl. the Health:12 tick-7 row),
all three smelt rows (S1-S3), E2 (`stock_default_drop_chance_band_48_kills`
— the 48-kill default-0.085 band), G1 (the reachable Q-drop TNT destruction
red on the stock side), G2/G3 (the creeper-blast pair), P2 (the plain-zombie
negative — already stepping its 20-tick window, non-vacuous).

FAILED (4) — TWO root causes, both traced to source and fixed:

1. **E1 `four_slot_equipment_drops_on_player_kill`** — `the iron_boots
   damage roll 103 is outside [4,65]`: MY expectation table was wrong
   (65 = LEATHER boots, 13×5). The registry chain (`Items.java:1355` →
   `Item.java:550-551` → `ArmorType.java:22-24` → `ArmorMaterials.java:13`)
   gives iron helmet 11×15 = **165**, iron boots 13×15 = **195**; the
   observed 103 is inside [4,195] — vanilla correct, expectation corrected
   (trap 10; revision trail below). Sword [4,250] and shield [4,336] had
   already passed with the correct maxima.
2. **E3 / P1 / P3 (the three pickup rows)** — `not observed within 40
   quiet periods`, zero `TakeItemEntity` in the whole log: the rig FREEZES
   stock time (`setup()` → `b.freeze()`, `edge_spawn_support.rs:97`) and
   `wait_events`'s stock arm only quiet-polls (`edge_spawn_support.rs:164-173`)
   — the zombie/piglin never got an `aiStep` tick. Diagnostic probe
   (`drops2_probe1.log`, throwaway copy): `/data get` proved the
   `CanPickUpLoot` NBT APPLIED (`CanPickUpLoot tag = "1b"`) and, WITH
   stepping, the NoAI zombie took the sword on the FIRST aiStep tick
   (`takes=[(71, item, zombie, 1)] equip=[(0, iron_sword)] removed=Some(71)`).
   Fix: the three tick-dependent windows now use the stepping
   `edge_drops_support::wait` (`tick step 1` per poll); the command-
   synchronous `wait_events` calls (loot drops from `/kill`, `/summon`
   AddEntity — S1/S2/S3/G1) are correct as-is and untouched (trap 9).

### Stock witnesses — run 2, final bytes (`drops2_stock_fix3.log`)

**`test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 15192
filtered out; finished in 616.09s`** (rc=0, `--ignored --test-threads=1` —
the strictest form: no cross-test interference; every witness, including
the 48-kill E2 band, observed green; E2 now has TWO green observations,
`--test-threads=2` in run 1 and `1` here — the loot2 statistical-witness
margin precedent). The only compile warning is the pre-existing
`edge_raid_bottle.rs:362` residual (left untouched); `cargo check` on the
final bytes (`drops2_check6.log`, rc=0) emits ZERO warnings from the slice
files. A third confirmation run on the exact final staged bytes follows
the mutation phase (`drops2_stock_final.log`).

### SmolMC shard re-run after the fixes (`drops2_smol3.log`)

**`test result: FAILED. 3 passed; 14 failed; 17 ignored; 0 measured; 15175
filtered out; finished in 2.18s`** (rc=101, `--test-threads=4`). The
classification is UNCHANGED from `drops2_smol2.log` — the same 3 passes
(`edge_drops2_support_self_check`, S2, S3) and a byte-identical 14-failure
set (verified by name-diff): the fixes touched only stock-side wait
mechanics and the E1 damage bands, and the SmolMC side of every affected
row still fails at its designed precondition gate (item-summon mask,
`/data` argument mask, piglin roster mask, or the reachable G1/E1 reds).

### Revision trail (expectation corrections — never weakenings)

1. `edge_drops2_support.rs` self-check + `edge_drops2_equipment.rs` E1
   table: iron boots/helmet maxima 65 → 195/165 (registry-derived, trap
   10). The first stock run's observed boots roll (103) sits inside the
   corrected [4,195]; the OLD [4,65] expectation would have false-failed
   every legitimate vanilla roll in 66..=195 — the correction aligns the
   band with the source truth (worst-case algebra `[4, max]` unchanged),
   it neither widens nor weakens anything.
2. `edge_drops2_equipment.rs` E3 + `edge_drops2_griefing.rs` P1/P3:
   non-stepping `wait_events` → stepping `wait` (trap 9). Same bounded
   windows (max 10), same predicates, same assertions — only the time-
   advance mechanics changed. No expectation touched.
3. Pre-run-1 fixes (already in the staged lineage): the self-check player
   geometry (creative rig INSIDE the blast, `Player.hurtServer:681-682`)
   and S2's vehicle (portable charged-sword kill instead of the KNOWN
   MISSING `/kill @e[type=...]` selector).

### Mutation controls (`drops2_mut_m0*.log`)

Six mutants, one per assertion family, run in a THROWAWAY copy
(`${VL_WORK_DIR:-/tmp/vl-work}/ent-drops2-mut`, `unz/` symlinked, warm
APFS-cloned `target/`); production in main is NEVER touched. Protocol
(G5 methodology with the kill-grep fix): python anchor replacement with
enforced anchor uniqueness (count must be exactly 1 in the pristine
bytes — re-verified after EVERY source revision, including the two fix
rounds above); gated driver (memory protocol, `CARGO_BUILD_JOBS=2 nice -n 10`,
dedicated `CARGO_TARGET_DIR`); `HOLDER=1` on the gated driver — the slice
session holds `build.lock` continuously for the whole phase, so the
driver's lock acquire/release is skipped (it would self-deadlock against
its own holder); the memory admission gate and all resource limits still
apply; fresh append-only log per attempt (`drops2_mut_m0N[_rK].log` —
never truncated, never reused); stock witness single-threaded
(`-- --ignored --test-threads=1 --nocapture`); the judge reads ONLY the
gated log and requires (a) EXACTLY ONE test ran (`ran != 1` →
INVALID-NO-TEST-RAN, never SURVIVED), (b) rc≠0, (c) `panicked at` +
the mutant-specific needle, (d) `test result: FAILED. 0 passed; 1
failed`. The needle is NEVER echoed into the log header (the gated
driver header carries only the full-path test filter; every needle was
checked to be a non-substring of every filter). Restore copies the
pristine file from the working copy, `cmp`s bytes, `touch`es (fingerprint
invalidation); the final `diff -rq` over `crates/` must be empty.

All six mutants are discriminated on the STOCK side: the SmolMC side of
every dual is a setup mask or a designed red at a precondition gate, so
a SmolMC run cannot isolate the assertion sensitivity these mutants
model.

| ID | File | Mutation (anchor old → new, count verified 1) | Witness filter (full path) | Needle (mutant-specific failure reason) |
| --- | --- | --- | --- | --- |
| m01 | `edge_drops2_hazards.rs` | `sc_hazard_invulnerable("netherrack", "fire", 3)` → `…, 4)` (the EXACT control-tick expectation; vanilla destroys the health-5 control at tick 3 — `assert_eq!(removed - t0, gone_after)`) | `…edge_drops2_hazards::stock::invulnerable_stone_survives_fire` | `control stone in fire is destroyed` |
| m02 | `edge_drops2_griefing.rs` | G1 expected removal `Some(boom)` → `None` (the explosion precondition passes independently; the item-destroyed expectation is the mutation) | `…edge_drops2_griefing::stock::tnt_destroys_qdropped_item_with_griefing_off` | `a TNT blast STILL destroys` |
| m03 | `edge_drops2_equipment.rs` | E3 `s.damage()` → `s.damage().is_some()`, expected `None` → `true` (vanilla drops the preserved sword UNdamaged — `Mob.java:994` damages only non-preserved) | `…edge_drops2_equipment::stock::picked_up_sword_drops_guaranteed_on_kill` | `a preserved item (chance 2.0 > 1.0) keeps its damage` |
| m04 | `edge_drops2_smelt.rs` | S1 cooked band `(1..=3)` → `(4..=6)` (vanilla `cow.json` pool1 uniform [1,3]) | `…edge_drops2_smelt::stock::burning_cow_killed_by_command_drops_cooked_beef` | `cow.json pool 1 beef uniform [1,3] smelted 1:1` |
| m05 | `edge_drops2_griefing.rs` | P3 offhand slot `*slot == 1` → `*slot == 0` (vanilla: `PiglinAi.pickUpItem:269-272` → `holdInOffHand` → OFF HAND slot 1) | `…edge_drops2_griefing::stock::piglin_holds_golden_sword_in_offhand` | `a piglin holds a LOVED item in the OFF HAND` |
| m06 | `edge_drops2_griefing.rs` | G2 expected removal `None` → `Some(_boom)` (`_boom` is bound in scope; vanilla spares the item — KEEP interaction) | `…edge_drops2_griefing::stock::creeper_blast_sparing_item_with_griefing_off` | `the creeper blast is BlockInteraction.KEEP` |

Verdict table (from `drops2_mut_table.txt`, append-only; all six runs
`--ignored --test-threads=1 --nocapture`, `HOLDER=1` lock skip recorded
in each log header, strict memory admission each time):

| ID | Verdict | rc | Guard (tests ran) | Observed mutant-specific value | Restore |
| --- | --- | --- | --- | --- | --- |
| m01 | KILLED | 101 | `running 1 test`; `FAILED. 0 passed; 1 failed` (12.67 s) | `left: 3` (vanilla control destroyed at tick 3) vs `right: 4` (mutant expectation) at the control-tick assert | cmp-identical + touch |
| m02 | KILLED | 101 | `running 1 test`; `FAILED. 0 passed; 1 failed` (20.30 s) | `left: Some(94)` (vanilla: TNT removes the item at tick 94) vs `right: None` (mutant expectation) | cmp-identical + touch |
| m03 | KILLED | 101 | `running 1 test`; `FAILED. 0 passed; 1 failed` (11.82 s) | `left: false` (the preserved sword is UNdamaged) vs `right: true` (mutant `is_some()` expectation) | cmp-identical + touch |
| m04 | KILLED | 101 | `running 1 test`; `FAILED. 0 passed; 1 failed` (11.05 s) | cooked beef 3 vs the mutant band `4..=6` (vanilla [1,3] correct; note: the assert message template hardcodes `[1,3]`, so the mutant's own log line reads "3 outside [1,3]" — cosmetic, the check was the mutated band) | cmp-identical + touch |
| m05 | KILLED | 101 | `running 1 test`; `FAILED. 0 passed; 1 failed` (10.97 s) | equipment `[(1, "golden_sword")]` (vanilla OFF HAND slot 1) vs the mutant's slot-0 check | cmp-identical + touch |
| m06 | KILLED | 101 | `running 1 test`; `FAILED. 0 passed; 1 failed` (19.88 s) | `left: None` (vanilla: the creeper blast spares the item — KEEP) vs `right: Some(97)` (mutant expectation) | cmp-identical + touch |

Post-phase integrity: `diff -rq` over the mutation copy's `crates/` is
EMPTY against the working copy (every restore byte-verified); the judge
requires exactly one test run per verdict (`ran != 1` → INVALID,
pre-validated on synthetic logs), the mutant-specific needle in the log,
and rc≠0 — a filter matching 0 tests or a compile failure can never be
recorded as KILLED or SURVIVED.

### Stock witnesses — final confirmation on the exact staged bytes (`drops2_stock_final.log`)

**`test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 15192
filtered out; finished in 339.43s`** (rc=0, `--ignored --test-threads=2` —
the task-specified stock configuration, on the bytes staged in this
delivery, AFTER the mutation phase). The only compile warning is the
pre-existing `edge_raid_bottle.rs:362` residual. E2 now carries THREE
green observations (2-thread run 1, 1-thread run 2, 2-thread this run).
Delivery bar met: the full stock witness suite is green on the delivered
bytes.

## STATUS

**gate-1 validated — INTEGRATED in `a8c08e3` (automated review, 2026-12-13).**
Four-gate record: gate-1 source ACCEPT_WITH_RESIDUALS blocking EMPTY (validator
reconstructed all five families' contracts from `unz/` FIRST, then verified
every log claim against actual bytes; fire arithmetic independently derived —
h=12→tick 7 via the re-ignition cadence doubling; D17 TNT-vs-creeper
asymmetry source-true with blast geometry verified vs
`ExplosionDamageCalculator:30-37`; D14 armor registry chain + damage band
re-derived; E2 statistics exact P(X≥13)=1.3458e-4; D18 plain-zombie failure
derived — `canPickUpLoot` defaults FALSE; **the 2 reachable reds ruled TRUE
parity failures** — ENT-edge_drops2-04/-05 defect rows; the production-fix-
cycle question deferred to the suite owner/user, not authorized within
tests-only EXPAND mode); gate-2 integrated-tree slice 3/14/17 rc=101 ==
smol3 EXACTLY + entities 149/617/484 == expected EXACTLY (no inherited
flips, zero regressions); gate-3 stock 17/17 GREEN on final staged bytes
(the two expectation corrections are source-truth corrections, never
weakenings); gate-4 mutations 6/6 KILLED (judge inspected directly —
ran≠1→INVALID unconditional; post-phase diff EMPTY). Coordinator corrections
R1-R4 (doc-comment-only, hash-disclosed in the staging manifest): R1
TNT_EXPLOSION_DROP_DECAY default FALSE (`GameRules.java:81`) → DESTROY
default mapping; R2 trap-7 P(X=0) 1.41%; R3 damage-band cite operative
semantics; R4 holdInOffHand class-prefixed — comment-stripped equivalence
vs the mut-copy pre-amendment bytes PROVEN. Registration: mod.rs 147→153
(+6 EOF). Base c91d35d.

The delivery-time narrative below is accurate at its run times: every case
in this slice was new at authoring; stock witnesses and the SmolMC shard
results were recorded above as executed-evidence, not as approval.
