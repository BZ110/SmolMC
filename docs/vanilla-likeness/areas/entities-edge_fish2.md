# Entities edge slice `edge_fish2` — fishing loot categories, enchantment bounds, bobber limit

Slice: **E4** (scout row E4, Entities end-to-end expansion P2). Author: fresh
`vl-author` subagent, isolated copy `${VL_WORK_DIR:-/tmp/vl-work}/ent-fish2` (rsync of the main
checkout at copy time 2026-12-10; per the slice brief no git was run against
the main checkout, so the snapshot identity is the copy + its logs). All tests
are **gate-1 validated — ACCEPT (2026-12-10)** and integrated on main
(`a709b0a`). The author delivered to `scratchpad/entities/staging/` (tests +
this doc) and edited nothing in main; the coordinator integrated + registered.

Files (all new; registered by appending to the copy's `entities/mod.rs`):

- `crates/sessions/src/vanilla_likeness/entities/edge_fish2_support.rs` (helpers, no tests)
- `crates/sessions/src/vanilla_likeness/entities/edge_fish2_limit.rs` (3 dual tests)
- `crates/sessions/src/vanilla_likeness/entities/edge_fish2_loot.rs` (6 dual tests)
- `crates/sessions/src/vanilla_likeness/entities/edge_fish2_enchant.rs` (1 dual test)

`mod.rs` lines appended (exact):

```rust
mod edge_fish2_support;
mod edge_fish2_limit;
mod edge_fish2_loot;
mod edge_fish2_enchant;
```

## Scope and dedup

This slice adds the **loot-category / enchantment / limit** dimension only.
Already covered and NOT repeated (verified by reading the files):

- `entities/fishing.rs` (8): cast origin/eye-height/pitch, hand selection,
  hook-discard without a rod / offhand rules, retrieve wear 0/2, cast+retrieve
  sound fields (ENT-05/06).
- `entities/fishing_deep.rs` (4): dry-ground 1200-life non-discard, bite
  window [spawn+120, entry+690] + splash volume/pitch + nibble clear
  [bite+19, bite+43], retrieve-of-biting-bobber wear 1 + exactly one item +
  one orb [1,6], 32-block discard.
- `entities/projectiles_deep.rs`: hook cow/item pull + wear 5/3 (scout row).
- `protocol/stock_reference.rs::stock_containers_fluids_and_fishing_match_expectations`:
  grounded retrieval wear = 2 on stock.
- `combat/enchantments_catalog.rs`: `/enchant` max-level acceptance for
  `lure`/`luck_of_the_sea` (command surface; cross-referenced, not repeated).
- `combat/edge_enchant_support.rs::equip`: the enchanted-item read-back
  pattern reused (not copied) by `equip_enchanted_rod`.
- Support reused from `edge_drops_support` (not duplicated): `dual!`,
  `op_player`, `place`, `cmd`, `inventory`, `clear`, `wait`, `added`,
  `removed_at`, `SPAWN`, `DATA_8`.

## Source matrix (every expected value, traced in `unz/`)

| # | Source (path + method/key) | Branch / rule | Expected observable | This slice's test(s) |
|---|---|---|---|---|
| S1 | `data/minecraft/loot_table/gameplay/fishing.json` (datagen `data/loot/packs/VanillaFishingLoot.java:53`) | 1 pool, rolls=1 (`ContextIntProviders.exactly(1)`), bonus_rolls 0.0; entries: junk w10 q-2, treasure w5 q+2 (`entity_properties` gate `in_open_water`), fish w85 q-1 | exactly 1 stack per retrieve; category pick by weight | all 6 loot tests |
| S2 | `world/level/storage/loot/LootPool.java` `addRandomItem:57-101` | entries with `getWeight(luck) > 0` only; `index = random.nextInt(totalWeight)` walked per entry; `totalWeight == 0 || entryCount == 0` → NO stack (`:80-83`) | luck shifts categories; zero-weight categories impossible | junk-zero (L≥5), all-treasure + zero-drop (L≥85) |
| S3 | `LootPool.addRandomItems:104-114` | count = `rolls.getInt + floor(bonus_rolls.getFloat * luck)` = 1 + 0 | exactly 1 stack at every luck level | `assert_single_stack` in every loot catch |
| S4 | `world/level/storage/loot/entries/UniformContainerBase.java:88-90` | `getWeight(luck) = max(floor(weight + quality * luck), 0)`; DEFAULT_WEIGHT=1, DEFAULT_QUALITY=0 (`:21-22`) | junk `max(floor(10-2L),0)` = 0 at L≥5; fish `max(floor(85-L),0)` = 0 at L≥85; treasure `max(floor(5+2L),0)` | the two luck-threshold tests + zero-drop |
| S5 | `fishing/fish.json` | 4 entries: cod 60, salmon 25, tropical_fish 2, pufferfish 13; no quality | fish identity set (4) | `open_water_catch_set` |
| S6 | `fishing/junk.json` | 13 entries; `ink_sac` no weight field (default 1) + `set_count` 10; `bamboo` w10 gated by `location_check` biomes {jungle, sparse_jungle, bamboo_jungle} | 12 junk items outside jungle; bamboo impossible | `open_water_catch_set` (incl. bamboo negative) |
| S7 | `fishing/treasure.json` | 6 entries, default weight 1: name_tag, saddle, bow, fishing_rod, book, nautilus_shell (bow/rod/book + `set_damage` 0..0.25 + `enchant_with_levels` 30 `#minecraft:on_random_loot`). WIRE TRANSFORM: `enchant_with_levels` → `EnchantWithLevelsFunction.run` → `EnchantmentHelper.enchantItem:608-624`, which REPLACES a `book` stack with `new ItemStack(Items.ENCHANTED_BOOK)` (`:611-613`) before applying enchantments (`selectEnchantment:626-638` may return empty → no enchantments). `fishing_rod` also appears in junk.json (w2) → name-ambiguous | treasure wire set (6): name_tag, saddle, bow, fishing_rod, enchanted_book, nautilus_shell | `luck85_open_all_treasure`, `closed_water_no_treasure` (treasure-ONLY subset) |
| S8 | `FishingHook.retrieve:469` | luck = `this.luck` (rod, frozen at cast `:81`) + `owner.getLuck()` | both summands feed the pool luck | `los3_plus_luck2_no_junk` (rod 3 + effect 2), effect-only tests |
| S9 | `Enchantments.java:175-176`; `LevelBasedValue.java` `perLevel`/`Linear.calculate`; `effects/AddValue.java`; `EnchantmentHelper.java:453-470` | LUCK_OF_THE_SEA +1/level (max 3); LURE +5/level (max 3); `getFishingTimeReduction` clamped ≥0 | luck bonus = level; time reduction float = 5·level | equip PRECONDITIONs; module docs |
| S10 | `FishingRodItem.java:40-41` | `lureSpeed = (int)(getFishingTimeReduction * 20)` = 100·level; `luck = getFishingLuckBonus` | Lure I/II/III = 100/200/300 ticks | `lure_three_...` |
| S11 | `FishingHook.catchingFish:394-397` + `util/Mth.java:140-141` (inclusive) | `timeUntilLured = nextInt(100,600) - lureSpeed`; re-rolls next tick while ≤ 0 | unenchanted: R ∈ [100,600] strict; Lure: accepted R ∈ [1, 600−lureSpeed], re-roll count W ≥ 0 geometric | floor assertions; "no strict upper bound with Lure" finding |
| S12 | `catchingFish:390-393,358-365,320-326` | `timeUntilHooked = nextInt(20,80)`; at 0: splash + `nibble = nextInt(20,40)` + `DATA_BITING=true`; nibble decrements per bobbing tick, Lure-independent | bite tick = t0+1+W+R+H; nibble clear ∈ [bite+20, bite+40] server-side | floor + nibble-unchanged assertions |
| S13 | `catchingFish:309-318` | fishingSpeed = 1; +1 iff raining at hook (25%/tick); −1 iff !canSeeSky (50%/tick) | dry + open sky ⇒ fishingSpeed ≡ 1 every tick | `clear_weather` fixture (1000000 ticks) |
| S14 | `FishingHook.tick:221-225`; `calculateOpenWater:402-427`; `getOpenWaterTypeForBlock:435-445` | openWater forced true while waiting; during nibble/hooked: sticky-AND with `outOfWaterTime < 10 && calculateOpenWater(blockPos)`; 5×5 area, layers y −1..2, uniform per layer; ABOVE after INVALID → false; INSIDE after ABOVE → false; INVALID anywhere → false; air/lily pad = ABOVE; source water w/ empty collision = INSIDE; else INVALID | 1-layer puddle: y=−1 is dirt → INVALID → gate shut; 9-wide 2-deep body: [INSIDE, INSIDE, ABOVE, ABOVE] → gate open | `one_deep_puddle` vs `open_water_pool` fixtures |
| S15 | `fishing.json` treasure condition; `advancements/predicates/entity/FishingHookPredicate.java:25-32`; `loot/predicates/LootItemEntityPropertyCondition.java` `test`; `entries/LootPoolEntryContainer.java` `expand:48-51`/`canRun` | treasure entry expanded only when `hook.isOpenWaterFishing() == true` | no treasure when gate shut — for EVERY seed | `closed_water_no_treasure`, `luck85_closed_nothing` |
| S16 | `MobEffects.java:41` + `world/effect/MobEffect.java` `AttributeTemplate.create:216-217`; `Player.java:1834` | LUCK effect: `Attributes.LUCK` += 1.0·(amplifier+1) | `/effect give … luck … A` → getLuck = A+1 | `give_luck` fixtures (amp 1/4/84) |
| S17 | `world/entity/player/Player.java:174` (`public @Nullable FishingHook fishing`); `FishingRodItem.use:27-36`; `FishingHook.setOwner/updateOwnerInfo:547-559`, `remove/onClientRemoval:536-544` | **bobber limit**: `player.fishing != null` → rod use RETRIEVES (no new hook); reference installed at spawn, cleared at any removal | one active hook per angler; recast after removal | all 3 limit tests |
| S18 | `world/entity/projectile/Projectile.java:250-260` `spawnProjectile` | `addFreshEntity`, no count check | NO global bobber cap in vanilla | `two_anglers_each_hold_one_hook` (2 hooks coexist) |
| S19 | `FishingHook.retrieve:457-504` | loot only when `nibble > 0`; dmg: hooked 5/3 (`:467`), nibble 1 (`:492`), then UNCONDITIONAL `if (onGround()) dmg = 2` (`:495-496`), else 0; discard `:499`; per stack: 1 ItemEntity (`:478-485`) + 1 orb `nextInt(6)+1` (`:486`) | empty-roll retrieve still: removal + wear 1 (2 if onGround) + sound, no items/orbs; nibble wear ∈ {1,2} | `luck85_closed_nothing`; all loot catches (per-catch wear range); limit tests (wear 0 airborne) |
| S20 | `FishingHook.shouldStopFishing:260-274` | discard unless rod in either hand && dist² ≤ 1024 && owner interacts | discard clears `player.fishing` → recast possible | `recast_after_rod_switch_discard_spawns_fresh_hook` |

## Coverage table

| Mechanic | Vanilla source | Test(s) | Boundaries / variants |
|---|---|---|---|
| Bobber limit: second use retrieves | S17, S19 | `limit_second_use_retrieves_instead_of_casting` (+stock twin) | airborne empty retrieve wear 0; no 2nd AddEntity; recast after clear |
| Bobber limit is per-player | S17, S18 | `limit_two_anglers_each_hold_one_hook` (+stock twin) | 2 anglers, 2 coexisting hooks; A's retrieve spares B's hook; B's rod untouched |
| Recast after discard-clear | S17, S20 | `limit_recast_after_rod_switch_discard_spawns_fresh_hook` (+stock twin) | hand-switch discard → fresh AddEntity, new id |
| Loot table membership + biome gate | S1–S7, S15 | `loot_open_water_catch_is_from_the_fishing_tables` (+stock twin) | 3 catches; 21 distinct wire names (4 fish + 12 junk + 6 treasure-wire, `fishing_rod` shared); bamboo negative; ink_sac count 10; 1 item + 1 orb [1,6] per catch; wear ∈ {1,2}/catch |
| Open-water treasure gate (closed) | S14, S15 | `loot_closed_water_never_yields_treasure` (+stock twin) | 1-layer puddle; 3 catches; no treasure-ONLY item ever (fishing_rod exempt: junk table also has it) |
| Luck threshold: junk zero at L≥5 (effect path) | S2, S4, S16 | `loot_luck_five_zeroes_the_junk_weight` (+stock twin) | amp 4 → attr 5; 3 catches; no junk-table-ONLY item (fishing_rod exempt) |
| Luck threshold: junk zero at L≥5 (rod+effect) | S4, S8, S9 | `loot_luck_of_the_sea_three_plus_luck_two_zeroes_junk` (+stock twin) | LoS III rod (wire read-back) + amp 1; 2 catches; no junk-table-ONLY item |
| Luck threshold: fish zero at L≥85 → all treasure | S2, S4, S7 | `loot_luck_85_open_water_every_catch_is_treasure` (+stock twin) | amp 84 → attr 85; 2 catches; item ∈ 6-name treasure-WIRE set (book → enchanted_book) |
| Gate × quality: closed + L≥85 → empty roll | S2, S4, S14, S15, S19 | `loot_luck_85_closed_water_retrieve_yields_nothing` (+stock twin) | 1 catch; NO item, NO orb; wear ∈ {1,2}; hook removed; bite observed first (positive trigger) |
| Lure III: reduced bite floor + nibble untouched + splash coupling | S9–S13 | `enchant_lure_three_reduced_floor_and_untouched_nibble` (+stock twin) | floor spawn+21 (strict spawn+24, −3 slack); nibble [bite+19, bite+43]; splash vol 0.25 source 6 pitch [0.6,1.4] at bite tick |

### Derivations of the asserted numbers

- **Unenchanted bite floor** (used in every loot test, `lower = 120`):
  first catching-fish tick ≥ spawn+2; `timeUntilLured ≥ 100` then
  `timeUntilHooked ≥ 20` (both inclusive, `Mth.java:140-141`); the setting
  tick adds 1 → spawn+123 server-side; asserted at spawn+120 with the same
  −3 observation slack `fishing_deep.rs` T2 uses.
- **Lure III bite floor** (spawn+21 asserted): t0 ≥ spawn+2; one setting
  tick; accepted `timeUntilLured ≥ 1` (re-rolls until > 0); `timeUntilHooked
  ≥ 20` → bite ≥ spawn+24 server-side; −3 slack → spawn+21. Re-rolls only
  DELAY, so the floor is strict for every seed.
- **Lure III has NO strict upper bound**: `timeUntilLured = nextInt(100,600)
  − 300 ∈ [−200, 300]`; a non-positive roll re-rolls next tick — W ≥ 0 with
  geometric tail (P(fail per extra tick) = 200/501 ≈ 0.4). The bounded wait
  (450 ticks) covers the strict max 385 + W margin (~1e-26). This corrects
  the scout's "Lure strictly REDUCING max bite-delay" framing: the reduction
  is expectation-level (E[R] −100 per 100·level ticks), not per-seed for any
  Lure ≥ I. The strict two-sided window exists ONLY for a lure-less rod
  (`fishing_deep.rs` T2 already pins it).
- **Junk weight zero**: `max(floor(10 − 2·5), 0) = 0` (S4) → entry skipped
  (`weight > 0` filter, `LootPool.java:66-72`) → junk impossible for EVERY
  seed at total luck ≥ 5. **Fish weight zero**: `max(floor(85 − 85), 0) = 0`
  at total luck ≥ 85. **Empty roll**: closed gate + L ≥ 85 → all three
  weights zero/gated → `totalWeight == 0` → no stack (`LootPool.java:80-83`)
  → no ItemEntity, no orb (`FishingHook.java:474-490` loops over nothing).
- **Luck sum**: rod bonus (LoS level, frozen at cast) + LUCK effect
  attribute (amplifier+1). amp 4 → 5; LoS 3 + amp 1 → 5; amp 84 → 85.
- **Orb value** [1,6]: `random.nextInt(6)+1` (`FishingHook.java:486`).
- **Wear**: nibble retrieve → 1 (`:492`), but the UNCONDITIONAL
  `if (this.onGround()) dmg = 2` (`:495-496`) can double it — a bobbing hook
  in shallow water may report onGround (observed on live stock:
  `edge_fish2_stock3.log`, closed-water test measured total wear 4 across 3
  nibble catches, i.e. one wear-2 catch). Asserted as a per-catch RANGE
  {1,2} (loot tests) / exact 0 for the airborne empty retrieve (limit tests,
  green on stock across runs). The exact cumulative values are therefore
  vanilla-Nondeterministic-by-position, not per-seed assertable.
- **Treasure wire names**: the treasure `book` entry never appears as `book`
  on the wire — `EnchantmentHelper.enchantItem:611-613` replaces it with
  `enchanted_book` before enchanting (observed live: luck-85 open-water
  catch #2 in `edge_fish2_stock3.log`). `fishing_rod` appears in BOTH the
  junk (w2) and treasure tables → every "never junk"/"never treasure"
  assertion uses the category-ONLY subsets (`JUNK_ONLY_WIRE` 11 names,
  `TREASURE_ONLY_WIRE` 5 names); the union set is 21 distinct wire names.

## Defects

| ID | Class | Test(s) | Vanilla expectation + source | Observed SmolMC | Repro |
|---|---|---|---|---|---|
| ENT-edge_fish2-01 | MISSING | all 6 `loot_*` + `enchant_lure_three_...` (7 red) | A bobbing hook runs `catchingFish` (`FishingHook.java:307-400`): timeUntilLured/timeUntilHooked/nibble state machine, splash sound, `DATA_BITING` (entity-data index 9); a nibble retrieve rolls `BuiltInLootTables.FISHING` (`:469-471`) and spawns items/orbs (`:474-490`). Tables: `data/minecraft/loot_table/gameplay/fishing{,/fish,/junk,/treasure}.json` | No bite machine exists at all: `replication/entities.rs::sim_tick_bobbers` (888-993) is physics + hooked-entity only; `fishing_hook_meta` (`protocol-777/src/pvp.rs:500-508`) syncs only index 8; no index-9 EntityData, no splash, no loot roll ever. All 7 tests fail at the bounded DATA_BITING bite wait — 6 loot tests at `edge_fish2_support.rs:397` (800-tick chunked wait), 1 enchant test at `edge_drops_support.rs:258` (450-tick exact-tick wait) | `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_fish2 -- --test-threads=4` (log `edge_fish2_smol_final2.log`) |
| ENT-edge_fish2-02 | DISCREPANCY (mechanism INVESTIGATE) | masks ENT-edge_fish2-01 end-to-end on water | Vanilla: a floating bobber's `blockPosition()` is the water block (`WaterFluid` surface 8/9 above the block, `FishingHook.java:176-182` `isInWater`), equilibrium keeps it at the surface | Bobber rests at y ≈ 64.04 over a water surface at y 63 (logs t436-439 of `edge_fish2_smol3.log`: pos [0.5, 64.04, 14.25], water at y 62-63) → `blockPosition()` = air → vanilla `isInWater` false. Same finding as the ENT-batch validator (VALIDATION_ENT_BATCH.md §3.1 root cause); two candidate production mechanisms (fluid surface height vs bobber equilibrium) — needs a production-side probe, out of EXPAND scope | same run; any `loot_*` log tail |
| ENT-edge_fish2-03 | DISCREPANCY | setup of `enchant_lure_three_...` + `loot_luck_of_the_sea_three_plus_luck_two_...` (worked around via `/give`) | Vanilla `/item replace entity <target> <slot> with <item>` resolves the target (`server/commands/item/ItemCommands.java:64` names the argument `"target"`; `EntityItemAccessor.java:27` `EntityArgument.entities()`) and replies `commands.item.entity.replace.success.single.known_item` | Every target syntax (player name, `@s`, `weapon.mainhand`; with/without components) fails with `argument.entity.notfound.entity`. SmolMC's handler resolves `ctx.entities("targets")` (`commands/combat.rs:281`) while the vanilla tree names the argument `"target"` — the uniform failure for all syntaxes is consistent with this name mismatch (graph is embedded binary; definitive confirmation needs a LEVEL_BYTES decode). Workaround used: `/give` (vanilla `"targets"` argument, `GiveCommand.java:40`; SmolMC parses the component list, `commands/item_arg.rs:404`) — the enchanted rod then lands in slot 36 and the wire read-back passes on SmolMC | probe run 2026-12-10 (5 syntax variants, all `argument.entity.notfound.entity`) + `edge_fish2_smol1.log:33,150` |

Adjacent known defect (NOT re-filed): ENT-edge_sync-02 (`@e` selectors fail on
SmolMC) — different mechanism, same error key family.

## Traps found while tracing

1. **`/item replace` is unusable on SmolMC** (ENT-edge_fish2-03). Any slice
   needing an enchanted/component item on SmolMC must use `/give` (component
   parsing works — `commands/item_arg.rs:404`). The creative-slot fallback is
   also a dead end on SmolMC: `ServerboundSetCreativeModeSlotPacket` (0x39)
   is decoded for validation and then `Event::Ignored`
   (`protocol-777/src/play.rs:186-189`), so
   `combat/edge_enchant_support::equip`'s SmolMC branch silently no-ops
   there.
2. **Stock collectors eat the catch within ~2 ticks.** Live-stock probe
   (`edge_fish2_probe2.log`): the retrieve spawns the ItemEntity and the
   ExperienceOrb at the bobber, ~1.7 blocks from the standing angler; the orb
   (no pickup delay) is `TakeItemEntity`'d at the retrieve tick and the cod
   two ticks later, then `RemoveEntities` — so a helper that reads the
   dropped stack from the client ENTITY MAP after `tick(3)` finds the entity
   already gone (`DATA_ITEM synced not reached within 10 ticks` on four
   witnesses in `edge_fish2_stock2.log`). The packets themselves
   (`AddEntity` + same-tick `EntityData` `8:Stack(cod,1)` / `8:Int(4)`) are
   durable in the event stream — `retrieve_and_collect` reads from events.
3. **The vanilla bobber rests ~1.7 blocks south of the angler** (measured:
   rest z = 2.19 from a cast at z = 0.5; `edge_fish2_probe2.log`). The
   `calculateOpenWater` 5×5 window reaches 2 blocks around the rest block,
   i.e. ~0.3 blocks north of the ANGLER's own column — the pool must cover
   the angler's block or the gate never opens (this is exactly why
   `stock_loot_luck_85_open_water_every_catch_is_treasure` dropped nothing
   with the first pool geometry: rest z0 = 2 → window z ∈ [0,4] → the z = 0
   row was dry grass → INVALID layer → closed gate → at luck 85 the empty
   roll dropped nothing). Standing over water is inert on both backends for
   an idle angler (stock: the server does not move players without movement
   packets; SmolMC: the pose is client-driven and drowning is
   `eyes_in_water` at y ≈ 65.6 in air, `replication/combat.rs:1256`).
4. **No strict upper bound exists for any Lure ≥ I** (re-roll geometric
   tail, S11). Do not "fix" a missing upper-bound assertion by guessing one;
   the strict two-sided window belongs to the lure-less rod only.
5. **SmolMC command error replies arrive as key-less plain text**
   (`plain="argument.entity.notfound.entity"`, `translate_key=None`) while
   success replies carry the vanilla translation key — the `edge_drops_support::cmd`
   helper's SETUP assertion prints the plain text; that is by design, not a
   harness bug.
6. **`/weather clear N` holds clear for exactly N ticks**, then rain starts
   immediately (rainTime pinned to 1 during the clear window; established by
   `world/edge_wres_rst_weather.rs`). Fixtures here use 1000000 ticks — far
   beyond every bounded wait.
7. **Stock bobber position sync is every 5 ticks** (`EntityTypes.FISHING_BOBBER`
   `sized(0.25F, 0.25F).clientTrackingRange(4).updateInterval(5)`,
   `EntityTypes.java:355`; REFERENCE.md finding #3) — client-observed
   entry/bite ticks carry up to ~5 ticks of lag; floor assertions anchor on
   the AddEntity (spawn) tick with explicit slack.
8. **SmolMC's bobber slides ~14 blocks** before resting (ENT-07 territory;
   observed rest z = 14.25 in these logs) — pools must span the slide zone
   (open body z ∈ [-1,19], puddle z ∈ [1,15]) or the bobber rests outside
   the water and the bite wait fails for the wrong reason.
9. **`dual!` expands `Backend::smolmc(Spec::survival())`** — every scenario
   file must have `Spec` in scope even if it never names it. Stock scenarios
   must call `b.freeze()` BEFORE the first `tick`/`refresh_inventory`
   (`tick step` on an unfrozen server fails with "the game must be frozen
   first"; `edge_fish2_stock1.log`).
10. **The loot outcome RNG is only partially boundable**: set membership,
    biome exclusion, gate absence and zero-weight thresholds are per-seed
    invariants; the 85/10/5 split and within-table weights are not assertable
    at any useful sample size (AUTHORING.md §3).
11. **Wire names are not table names**: `enchant_with_levels` converts the
    treasure `book` entry to `enchanted_book` on the wire
    (`EnchantmentHelper.enchantItem:611-613`), and `fishing_rod` is in BOTH
    the junk and treasure tables — name-based category assertions must use
    the category-ONLY subsets (support constants `JUNK_ONLY_WIRE` /
    `TREASURE_ONLY_WIRE`), or they produce false failures (both observed on
    live stock, `edge_fish2_stock3.log`).
12. **Nibble retrieve wear is a RANGE {1,2}, not exactly 1**: the
    `onGround()` override (`FishingHook.java:495-496`) is unconditional and
    a bobbing hook in shallow water can report onGround — measured total
    wear 4 across 3 catches on live stock. Exact cumulative-damage assertions
    on loot catches are wrong; the airborne EMPTY retrieve (wear 0) is stable
    across runs and stays exact.

## Open questions

1. **Bobber limit — RESOLVED** (the scout's flagged open question): the rule
   is `FishingRodItem.use:27` — `if (player.fishing != null)` the rod use
   RETRIEVES instead of casting; `Player.fishing` (`Player.java:174`) is
   installed by `FishingHook.setOwner → updateOwnerInfo` (`:547-559`) and
   cleared on ANY removal (`remove`/`onClientRemoval` `:536-544`). So the
   limit is **exactly one active hook per angler**, and after the hook is
   gone (retrieve, hand-switch discard, distance discard) the next use casts
   a fresh one. There is **no global cap** in vanilla
   (`Projectile.spawnProjectile:250-260` has no count check). Pinned by the
   three `limit_*` tests (green on SmolMC: its per-caster toggle in
   `sim_toggle_bobber` is behaviourally equivalent for the one-hook rule).
   Residual divergence NOT testable here: SmolMC's global `MAX_BOBBERS = 32`
   (`replication/entities.rs:26,607`) has no vanilla counterpart and would
   only manifest with 33+ simultaneous casters (out of scope).
2. ENT-edge_fish2-02 mechanism: fluid-surface height vs bobber equilibrium —
   needs a production-side probe (parent may queue a diagnostic).
3. Whether SmolMC intends a fishing loot implementation at all (product
   question); the tests stand as the contract either way.
4. Distribution-level verification of the 85/10/5 split and the quality
   shift would need a seeded statistical harness with an explicit confidence
   budget — deliberately out of scope (brief: prefer pure gates/bounds/counts).

## Not covered (with reasons)

- **`calculateOpenWater` geometry variants** (4-wide vs 5-wide boundary,
  water-above-air ordering, lily-pad equivalence, non-source/flowing water →
  INVALID, `outOfWaterTime < 10` sub-gate): rules source-traced (S14) and
  the two end-to-end cases (1-deep closed / 9-wide 2-deep open) run; each
  additional variant costs a full bite cycle per stock run and produces the
  same observable as a covered case. The `outOfWaterTime` sub-gate needs a
  bobber repeatedly leaving water mid-nibble — no controllable fixture.
- **Rain effect on `fishingSpeed`** (+1 at 25%/tick, S13): would require
  `/weather rain` + exact-tick control and INVERTS the asserted bounds;
  documented, not asserted. The `canSeeSky` −1 branch (roofed water) has no
  strict observable either (slowdown, unbounded).
- **Rod breakage at 65 damage / Unbreaking interaction**: per-catch wear
  ∈ {1,2} and the 0/2/5/3 retrieve values are covered by this slice +
  `fishing.rs`/`fishing_deep.rs`; 65+ catches are out of scope.
- **Hooked-entity retrieve path** (wear 5/3, EntityEvent 31, pull): covered
  by `projectiles_deep.rs` per the scout row — not repeated.
- **`Stats.FISH_CAUGHT` award + `FISHING_ROD_HOOKED` advancement trigger**
  (`FishingHook.java:465,473,487-489`): no wire-observable surface in this
  harness (stats are server-side; advancement toasts are filtered as command
  noise by `edge_drops_support::is_noise` by design).
- **Global 33-caster MAX_BOBBERS divergence**: needs 33 clients.
- **Stock witness for Lure I/II floors**: identical assertion shape to the
  Lure III witness (same formula, different lureSpeed); stock time is spent
  on the tightest bound (III) instead. SmolMC-side the floor is identical
  for all levels (accepted R ≥ 1 regardless of level).

## Stock witness results

Run against live stock vanilla 26.3 (`VL_REFERENCE_ROOT` = main checkout,
`--ignored --test-threads=2`). Three successive runs; stock failures were
always treated as MY expectation/harness bug and fixed, never accepted:

- **`edge_fish2_stock1.log`**: 0/10 — all witnesses died at "the game must
  be frozen first" (missing `b.freeze()` before the first tick); fixed.
- **`edge_fish2_stock2.log`**: 4 passed / 6 failed. The failures were
  harness bugs: entity-map reads racing the ~2-tick stock pickup (trap #2,
  fixed by event-stream reads), pool geometry leaving the z = 0 row dry and
  closing the treasure gate (trap #3, fixed by z ∈ [-1,19]), and one
  freeze-placement miss.
- **`edge_fish2_stock3.log`** (final assertions up to that point):
  **7 passed / 3 failed**, 435.71s. Passes: all 3 limit witnesses (incl.
  the previously freeze-blocked recast-after-switch), Lure III
  floor/nibble/splash, luck-85 closed-water EMPTY roll (no item, no orb —
  the per-seed zero-weight invariant verified live), LoS III + luck 2
  no-junk, and the open-water catch set. The 3 failures were WRONG
  EXPECTATIONS of mine, refuted by live vanilla and re-traced in `unz/`:
  1. `stock_loot_closed_water_never_yields_treasure` — measured total wear
     4 across 3 catches, not 3: the unconditional `onGround()` override
     (`FishingHook.java:495-496`) makes nibble wear ∈ {1,2} (trap #12).
     Fixed to a per-catch range.
  2. `stock_loot_luck_85_open_water_every_catch_is_treasure` — catch #2 was
     `enchanted_book`: `EnchantmentHelper.enchantItem:611-613` replaces the
     treasure `book` entry with `enchanted_book` before enchanting (S7,
     trap #11). Fixed to the wire-name set.
  3. `stock_loot_luck_five_zeroes_the_junk_weight` — a `fishing_rod` drop
     (name shared by the junk AND treasure tables): the assertion must
     exclude only junk-ONLY names (trap #11). Fixed via `JUNK_ONLY_WIRE`.
- **`edge_fish2_stock4.log`** — final record run, all 10 witnesses against
  the corrected code: **10 passed / 0 failed**, 451.72s, EXIT=0. (Ran with
  a comment-only diff in `limit.rs` — one stale `:495-497` citation fixed
  afterwards; the 3 limit witnesses were re-run against the exact staged
  code, see below.)

Stock-verified invariants (per-seed, live): one-hook-per-angler retrieve
semantics + per-player scoping + recast-after-discard; Lure III bite floor
(spawn+21 asserted, strict spawn+24 − 3 slack), nibble window
[bite+19, bite+43], splash coupling; closed-water empty roll at luck 85;
junk exclusion at total luck 5 via both paths; open-water catch membership
(21 wire names), treasure-only exclusion in a 1-layer puddle, all-treasure
at luck 85 open water; retrieve wear range {1,2}; orb [1,6]; book →
enchanted_book wire transform.

## Mutation / negative controls

Run in the throwaway copy `${VL_WORK_DIR:-/tmp/vl-work}/ent-fish2-mut` (rsync of the authoring
copy; production `replication/entities.rs` verified byte-identical to main
before AND after the round). Script:
`scratchpad/entities/edge_fish2_mutate.sh`; summary `edge_fish2_mut_summary.log`.
Each mutant: apply → build → run the 3 SmolMC limit tests (`--test-threads=2`)
→ restore → `cmp` against the authoring copy (`RESTORED-CMP-OK` every time).

| Run | Log | Result | Kill evidence (behavioral, not setup) |
|---|---|---|---|
| Baseline (unmutated) | `edge_fish2_mut_baseline.log` | 3 passed, EXIT=0 | — |
| Mutant A: `sim_toggle_bobber` — `existing_id = None` (never retrieves, always casts) | `edge_fish2_mutA.log` | 1 passed / 2 failed, EXIT=101 | `limit_second_use_retrieves_instead_of_casting` (limit.rs:83): second rod use spawned a second AddEntity + `fishing_bobber.throw` sound at t4; `limit_two_anglers_each_hold_one_hook` (:171): A's "retrieve" spawned a fresh hook instead of removing A's. `limit_recast_after_rod_switch...` correctly SURVIVED (its flow goes through the discard branch, which Mutant A does not touch) |
| Mutant B: retrieve branch removes the sim entry but forgets `sim_despawn` (no RemoveEntities broadcast) | `edge_fish2_mutB.log` | 1 passed / 2 failed, EXIT=101 | `limit_second_use...` (limit.rs:89): the `fishing_bobber.retrieve` sound played but the hook entity was never removed on the wire; `limit_two_anglers...` (:171) same. recast survived (discard path intact) |
| Mutant C: `sim_tick_bobbers` — `held_rod = true` (hand switch never discards) | `edge_fish2_mutC.log` | 2 passed / 1 failed, EXIT=101 | `limit_recast_after_rod_switch_discard_spawns_fresh_hook` (limit.rs:257): no discard event for the bobber after the hand switch. second_use + two_anglers correctly SURVIVED (neither exercises the hand-switch discard) |

Specificity check: every mutant fails EXACTLY the tests whose invariant it
breaks and passes the rest; no mutant produced a compile or fixture failure.
After the round, the mut copy's production file re-compared against main:
pristine.

## Runs and logs

All runs from `${VL_WORK_DIR:-/tmp/vl-work}/ent-fish2` with
`CARGO_TARGET_DIR=$PWD/target/vanilla-likeness-opt` (APFS clone of the main
`target/vanilla-likeness-opt` cache), `CARGO_BUILD_JOBS=2`, `nice -n 10`,
under the slice build lock
local operational log (`entities/build.lock`)
(released at the end). Logs in
local operational log (`entities/`):

- `edge_fish2_build0.log` — first compile: 4 errors (format-string braces,
  missing `dual` imports), fixed.
- `edge_fish2_build1.log` — clean compile (0 warnings), EXIT=0.
- `edge_fish2_smol1.log` — first slice run: 2 passed / 8 failed / 10 ignored
  (2 setup failures: `/item replace` name bug; 1 test bug: B's inventory
  given to client A; 5 bite-gate).
- `edge_fish2_smol2.log` — after `@s` probe: 3 passed / 7 failed / 10
  ignored (`@s` also hit ENT-edge_fish2-03; all 7 remaining = bite gate).
- `edge_fish2_smol3.log` — after `/give` equip: 4 passed (3 limit + temp
  scratch probe) / 7 failed (all bite gate) / 10 ignored.
- `edge_fish2_stock1.log` — first stock run: 0/10 — every witness died at
  "Unable to step the game - the game must be frozen first" (missing
  `b.freeze()`); fixed.
- `edge_fish2_stock2.log` — second stock run: 4 passed / 6 failed. Passes:
  second-use limit, two-angler limit, Lure-III floor/nibble/splash, and
  luck-85 closed-water empty roll. Failures: (a) four witnesses read the
  dropped stack from the entity map after the stock angler had already
  picked the item up (trap #2) — fixed by reading the event stream;
  (b) luck-85 open-water dropped nothing — the first pool left the z = 0
  row dry, closing the gate (trap #3) — fixed by extending the pool to
  z ∈ [-1, 19]; (c) one limit witness hit the unfrozen-server bug through
  a multi-line `inventory(` call the freeze insertion had missed — fixed.
- `edge_fish2_probe2.log` — stock diagnostic probe (temporary, removed
  before staging): measured the vanilla bobber rest z = 2.19, the bite at
  spawn+267, the same-tick `EntityData 8:Stack(cod,1)` + `8:Int(4)`, and
  the ~2-tick pickup of item and orb by the angler.
- `edge_fish2_smol_final.log` — SmolMC run after the event-stream +
  pool-geometry fixes: 3 passed / 7 failed / 10 ignored (all 7 at the
  bounded bite wait = ENT-edge_fish2-01).
- `edge_fish2_stock3.log` — stock run: 7 passed / 3 failed (435.71s); the
  3 failures refuted my wear/treasure-name assumptions (traps #11, #12) —
  expectations corrected, see "Stock witness results".
- `edge_fish2_smol_final2.log` — final SmolMC record run with the corrected
  assertions: 3 passed / 7 failed / 10 ignored; 6 of the 7 failures panic at
  `edge_fish2_support.rs:397` (the 800-tick chunked bite wait) and the
  enchant failure at `edge_drops_support.rs:258` (the 450-tick exact-tick
  bite wait) — all clean bounded DATA_BITING waits (DATA_BITING never
  set = ENT-edge_fish2-01), no new failure classes introduced by the
  assertion fixes.
- `edge_fish2_stock4.log` — final stock record run: **10 passed / 0
  failed** (451.72s, EXIT=0) — all expectations verified against live
  vanilla 26.3.
- `edge_fish2_stock5.log` — re-run of the 3 limit stock witnesses against
  the exact staged code (stock4 had a comment-only diff in `limit.rs`):
  **3 passed / 0 failed**, 35.12s, EXIT=0.
- `edge_fish2_mut*.log` — mutation/negative controls (below).

## STATUS

**gate-1 validated — ACCEPT (2026-12-10); integrated on main (`a709b0a`).**
All four gates carry empirical evidence: gate-1 fresh non-author validator
ACCEPT (8 areas independently re-derived from `unz/`); gate-2 SmolMC 3/7/10 on
main (`edge_fish2_integ.log`, compile clean — the 7 reds are ENT-edge_fish2-01
clean bounded DATA_BITTING defect reports, 6 @ `edge_fish2_support.rs:397` +
1 @ `edge_drops_support.rs:258`); gate-3 stock 10/10 (`edge_fish2_stock4.log`
EXIT=0 451.72s) + limit exact-match 3/3 (`stock5`); gate-4 mutation 3/3 killed
full specificity (restores RESTORED-CMP-OK, production pristine). gate-1 doc
findings F-1/F-2/F-3 + 3 sibling doc claims routed to the author DOC-ONLY,
delivered + verified doc-only (`diff -u`: 0 changed lines outside `///`).
rustfmt(staged)==main byte-identity verified (formatting-only). The 3 designed
reds remain defect reports — NOT weakened. No production file, no existing
test, no shared harness file was edited (EXPAND mode).
