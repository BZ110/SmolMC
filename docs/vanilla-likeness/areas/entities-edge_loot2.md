# Entities edge slice: `edge_loot2` — entity loot-table oracle matrix + complementary death-loot contracts (scout row I1)

Slice: `edge_loot2` (P2, scout inventory row I1 — **Entity loot tables**:
the 109 `data/minecraft/loot_table/entities/*.json` tables, condition pools,
`set_count`/looting modifiers). Mode: EXPAND/AUDIT (tests only; no production,
no shared harness, no existing-test edits). Copy: isolated working copy
(created from the pre-integration main via
`scripts/vanilla_likeness/isolated_copy.sh ent-loot2`, `unz/` symlinked
read-only, build cache an APFS clone of the main
`target/vanilla-likeness-opt`). All tests are **gate-1 validated —
ACCEPT_WITH_RESIDUALS (automated review)**; see STATUS below.

## Scope

What this slice pins, and what it deliberately does NOT re-pin:

1. **The data oracle (generator matrix, part A).** All 109 entity loot tables
   (`unz/data/minecraft/loot_table/entities/**/*.json` = 93 top-level + 16
   `sheep/` colours) as generated rows (`edge_loot2_rows.rs`, produced by
   `scripts/vanilla_likeness/edge_loot2_derive.py`), re-verified at runtime by
   an INDEPENDENT Rust re-parse (`edge_loot2_matrix.rs`): field-for-field
   equality, codec-registry membership of every type id, the
   `EntityType.java:522-524` random_sequence rule, numeric-provider semantics
   (inclusive uniform ints, `Mth.java:140-141`; looting addition
   `round(level·U[min,max))`, `EnchantedCountIncreaseFunction.java:79,81`),
   exact condition-family membership, and the special structures (empty
   entries, tag entries, nested fishing refs, `limit:1` tipped arrows,
   `set_potion` ids, the pillager ominous bottle, the witch's uniform rolls,
   the weighted pools, ghast's pool-level `set_count`).
2. **SmolMC hardcoded-drop divergence (part B).** SmolMC death drops are
   HARDCODED (`crates/sessions/src/replication/mobs.rs:140-177
   `fn drops``), not loot-table-driven; the divergence table below maps every
   branch to its loot-table oracle row. The runtime witnesses pin the
   load-bearing divergences (count floors/caps, looting application); the
   rest are documented data divergences.
3. **Condition-pool + negative contracts (part C).** The
   `killed_by_player` gate pair (breeze, deterministic both directions), the
   baby gates (pig/zombie with adult controls), the
   `random_chance_with_enchanted_bonus` band (shulker), and the looting
   floors (breeze [4,8] deterministic; cow statistical).
4. **Stock witnesses (part D).** Every scenario dual-registers an ignored
   stock witness (`--ignored --test-threads=2`); the SmolMC side of the
   masked scenarios stays red as a defect report (never `#[ignore]`d).

DEDUP (grepped before writing; every drop below stays covered by its named
test, and nothing here re-asserts it):

| Existing coverage | Pins | Not re-asserted here |
|---|---|---|
| `entities/loot_xp_matrix.rs` (16 tests, source-accepted 2026-12-10) | 9-species per-kill wire ranges (cow/pig/sheep/chicken/zombie/skeleton/creeper/spider/enderman), fall-death gated negatives (spider eye, zombie rare), creeper disc negative, baby-COW gate, equipment-XP bonus, orb splitting | per-kill ranges of the 9 species; the baby gate for bred babies; equipment drop chances |
| `entities/edge_drops_items.rs` | /kill loot spawn mechanics, pickup delay/area/game-mode, summoned items, cow no-orb under /kill | the /kill drop pipeline itself (reused as vehicle only) |
| `entities/edge_drops_{merge,orbs,xpsrc,life}.rs` | item merging, orb behaviour, XP sources, item lifetimes | same |
| `combat/edge_death_drops.rs` | PLAYER-death drops (sections, mob_drops gate, keep-inventory, vanishing curse) | player death is out of scope |
| `combat/edge_enchant_items.rs` | Fire Aspect smelting drops; Looting cow BOUNDS `[1,3+L]`/`[0,2+L]` single-kill — its own LIMITS note: "a missing Looting bonus passes these rows" | the vacuous looting bounds — this slice adds the APPLICATION proof (breeze [4,8] deterministic floor; cow raised-count band) |
| `entities/edge_spawn_nbt.rs` | equipment drop chances under /kill vs player kill (0.085/2.0/1.0/0.0), Age/IsBaby flag SYNC | the flag sync (reused as the baby PRECONDITION reader) |
| `entities/edge_spawn_kill.rs` | /kill removal packets, id rules, 100-mob batch, cramming | /kill packet mechanics (reused as vehicle only) |
| `entities/lifecycle.rs` | mob death drop bounds (the 6 summonables, 4-hit kills) | single-kill range membership |
| `entities/sheep_dye_matrix.rs` | dye SYNC (metadata index 18, consumption, rejections) | the DEATH DROP colour mapping (this slice's row 10) |
| `entities/edge_fish2_*.rs` | fishing loot tables | untouched |

## Files and registration

New files (copy only; registered in the COPY's `entities/mod.rs` — the
coordinator re-registers additively in main):

- `scripts/vanilla_likeness/edge_loot2_derive.py` — the generator (reads the
  109 JSONs, refuses to run on any other count, emits the rows).
- `crates/sessions/src/vanilla_likeness/entities/edge_loot2_rows.rs` —
  `LOOT2_TABLES` (109 rows: 123 pools, 144 entries), `@generated`.
- `crates/sessions/src/vanilla_likeness/entities/edge_loot2_matrix.rs` —
  8 pure data tests (no server).
- `crates/sessions/src/vanilla_likeness/entities/edge_loot2_support.rs` —
  helpers (hop-based grounded approach, charged-strike driver with a
  monotonic-wide death window, per-round sword-kill driver, batch-death
  waiter, portable enchanted equip, baby/wool readers).
- `crates/sessions/src/vanilla_likeness/entities/edge_loot2_scenarios.rs` —
  10 dual scenarios (`dual!` from `edge_spawn_support`: 10 SmolMC tests +
  10 ignored stock witnesses).

`mod` lines appended at the end of `entities/mod.rs` (rustfmt keeps them in
the appended block):

```rust
mod edge_loot2_matrix;
mod edge_loot2_rows;
mod edge_loot2_scenarios;
mod edge_loot2_support;
```

Run commands (from the copy):

```sh
export CARGO_TARGET_DIR=$PWD/target/vanilla-likeness-opt   # APFS clone of the main cache
CARGO_BUILD_JOBS=2 nice -n 10 scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_loot2 -- --test-threads=4
VL_REFERENCE_ROOT=<reference tree: main checkout> CARGO_BUILD_JOBS=2 nice -n 10 \
  scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_loot2 -- --ignored --test-threads=2
```

## Coverage matrix

### A. Data-driven generator matrix (`edge_loot2_matrix.rs`, 8 pure tests)

Every row re-derives from the live JSON at test time (independent Rust parse)
and compares against the generated rows; the generator refuses to run on any
table count other than 109.

| # | Source (all under `unz/data/minecraft/loot_table/entities/` unless noted) | Asserted | Test |
|---|---|---|---|
| A1 | the 109 `*.json` files (93 top-level + 16 `sheep/`) | row set == source-dir file set, both directions; `LOOT2_TABLE_COUNT == 109` | `matrix_covers_exactly_the_109_source_tables` |
| A2 | every table, pool, entry | field-for-field equality: `type`, `random_sequence`, rolls kind/min/max, pool condition top kind + flattened leaves + chance numbers + entity targets, pool-level mods + constant, entry kind/name/value/items/weight/condition/leaves, `set_count` kind/min/max, looting limit/kind/min/max, modifier order, alternatives children (value + cond kind + sheep colour), `expand`; totals 123 pools / 144 entries | `every_generated_row_matches_its_source_json` |
| A3 | `LootPoolEntries.java:17-25`, `LootItemConditionTypes.java:11-30`, `LootItemFunctions.java:45-86`, `ContextIntProviderTypes.java:11-33`, `ContextFloatProviderTypes.java:11-38` | every type id used by the 109 tables is registered in the 26.3 codecs | `every_type_id_in_the_matrix_is_registered_in_26_3` |
| A4 | `EntityType.java:522-524`, `BuiltInLootTables.java:79-81`, `DyeColor.java:33` | `random_sequence == "minecraft:entities/<path>"` for all 109; the `sheep/*` set is exactly the 16 DyeColor NAMES | `random_sequence_and_sheep_colour_tables_follow_the_registries` |
| A5 | `Mth.java:140-141`, `EnchantedCountIncreaseFunction.java:74-83`, `LootItemRandomChanceCondition.java:21-25`, `LootPool.java:69-74` | rolls/cap semantics: `min<=max`, `rolls_min>=0`, looting uniform `0<=min<=max`, `loot_limit>=0`, chances in [0,1], base/per_level >= 0, every pool can drop | `numeric_provider_invariants_hold_for_every_row` |
| A6 | the 109 JSONs' condition trees | exact membership: 30 zero-pool tables; `killed_by_player` top-level 12 / leaf 22; `random_chance` = the 4 fish at 0.05; `random_chance_with_enchanted_bonus` top-level shulker only (0.5 / Linear(0.5625,0.0625)) / leaf 11; `entity_properties` = creeper(attacker)/pillager(this)/slime(this) + zombie entry-level + 16 sheep children; `damage_source_properties` = turtle top-level / ghast+turtle leaf | `condition_family_membership_is_exact` |
| A7 | one-off structures | 3 `minecraft:empty` entries (elder_guardian ×2 incl. weight-4, guardian ×1); creeper tag `#creeper_drop_music_discs` expand; 2 nested `gameplay/fishing/fish` refs; `limit:1` exactly on bogged/parched/stray tipped arrows; `set_potion` ids poison/weakness/slowness (read from JSON); pillager `set_ominous_bottle_amplifier`; witch = only uniform rolls [1,3]; weighted pools (elder_guardian [3,2,1]/[4,1], guardian [2,2,1], polar_bear [3,1], witch [1,1,1,1,1,2]); ghast pool2 pool-level `set_count 1`; slime `inverted[damage_source_properties]` | `special_entries_and_modifiers_are_exact` |
| A8 | `cow/pig/sheep/zombie/skeleton/creeper.json` | the six SmolMC-summonable oracle rows exact (items, ranges, modifier order, gates, numbers 0.025/0.035/0.01) — the oracle the behavioural rows cite | `the_six_smolmc_summonable_species_oracle_rows_are_exact` |

### B/C/D. Behavioural scenarios (`edge_loot2_scenarios.rs`, 10 duals = 20 tests)

| # | Vanilla contract (source) | Vehicle | SmolMC | Stock witness |
|---|---|---|---|---|
| 1 | zombie.json pool0 rotten_flesh uniform [0,2] (+looting, dark) — P(0)=P(2)=1/3 per kill; zero count => NO entity (`Entity.java:2430-2433`); player credit arms the rare pool 2 (2.5% tolerances) | 48 charged sword-kill ROUNDS (portable vehicle: the `@e[type=...]` selector is a KNOWN MISSING SmolMC path, ENT-edge_sync-02 family), one event window per round; bands zeros>=5, twos>=5 (Binomial(48,1/3); vanilla failure ≈0.0103% = 2 statistics x P(X<=4)=0.00516%) | RED by design: `mobs.rs:173` floor 1 (deterministic at any seed) | carries the distribution evidence |
| 2 | skeleton.json pools [0,2] arrow + [0,2] bone, independent | same, four bands (bone0/bone2/arrow0/arrow2 >= 5; union ≈0.021% = 4 x 0.00516%) | RED by design: `mobs.rs:174` fixed 1+1 | carries |
| 3 | creeper.json pool0 gunpowder [0,2]; no Explode in a creative rig | same + no-Explode guard | RED by design: `mobs.rs:175` fixed 1 | carries |
| 4 | breeze.json ONE pool gated `killed_by_player` (`LootItemKilledByPlayerCondition.java:26-28`; LAST_DAMAGE_PLAYER only via `LivingEntity.java:1701-1714`): `/kill` (genericKill, `LivingEntity.java:319-322`) => ZERO drops; player kill => exactly 1 rod in [1,2] | deterministic pair + adult-style control (sharpness-V netherite charged strikes, 30 HP `Breeze.java:66`); CREATIVE rig (ranged hostile never targets one, either backend) | RED at summon: breeze ∉ MobKind (`mobs.rs:53-64`, `handlers.rs:912`) — MISSING mask | carries both directions |
| 5 | breeze.json looting `enchanted_count_increase` count uniform [1.0,2.0]: Looting III addition round(3·U[1,2)) ∈ {3..6} (`EnchantedCountIncreaseFunction.java:79,81`, `Mth.nextFloat` [min,max) `Mth.java:144-146`) => total [4,8] — <=3 proves looting ignored | deterministic (every seed) | RED at summon (mask) | carries; closes `edge_enchant_items` LIMITS |
| 6 | baby gate: `shouldDropLoot`/`shouldDropExperience` = `!isBaby()` (`LivingEntity.java:588-594,1649-1668`); summoned baby via `Age:-10000` (`AgeableMob.java:175-184`, `SummonCommand.java:46` finalize=false) | adult pig control (porkchop [1,3] guaranteed) + baby: death event, zero items, zero orbs — charged sword kills (portable); survival rig (pigs are passive) | RED at `assert_baby`: NBT dropped (LXM-05 family) | carries |
| 7 | **MONSTER OVERRIDE** (`IsBaby` -> `Zombie.setBaby`, `Zombie.java:378-384,187-199`): the LivingEntity `!isBaby()` gates do NOT apply to monsters — `Monster.shouldDropLoot` = MOB_DROPS only (`Monster.java:126-128`), `Monster.shouldDropExperience` = true (`Monster.java:121-123`); a player-killed baby zombie drops zombie.json loot (pool0 [0,2] + 2.5% rare tolerances) AND the baby-scaled XP: xpReward 5 (`Monster.java:34`) ×2.5 -> int = **12** (`Zombie.java:179-186`), split [7,3,1,1] (`ExperienceOrb.java:357-359`) — an adult awards 5. Control needs 8 kills (P(all dark)=(1/3)^8≈0.015%) | 8 charged sword-kill rounds (control) + baby zombie; CREATIVE rig — hostile control victims would kill a survival player mid-row (trap 13); orb SUM asserted (merge-invariant) | RED at `assert_baby` (mask) | carries the override + XP-scaling evidence |
| 8 | cow.json beef [1,3]+looting[0,1] => Looting III beef ∈ [1,6]; EXACT distribution: a=round(3·U[0,1)) ∈ {0..3} @ [1/6,1/3,1/3,1/6] (`Mth.java:140-146` inclusive nextInt / half-open nextFloat; `EnchantedCountIncreaseFunction.java:79,81`) -> beef 1..6 = 1/18,1/6,5/18,5/18,1/6,1/18, so **P(beef≥4) = (1/3)(1/6+1/2+5/6) = 1/2 exactly** (lattice-verified: runtime `nextFloat()` is the 2^-24 lattice — `BitRandomSource.java:50-53` default, inherited by LegacyRandomSource; `XoroshiroRandomSource.java:90-92` identical — and the ±1.99e-8 boundary deviations at u=1/6 and u=5/6 cancel pairwise around the exact u=0.5 lattice point, so 1/2 holds exactly there too; no band impact); leather [0,5] | 20 charged sword-kill ROUNDS (looting III read-back verified), per-round windows; band raised>=3 (P(fail) = P(Binom(20,1/2)≤2) = 211/2^20 ≈ 0.0201%). AUTHORING NOTE: the first pass had P(beef≥4) wrong (5/6 is P(a≥1)) with a 10.94% vanilla flake at N=6/raised≥2 — caught by gate-1, re-derived from unz/ and re-shaped BEFORE staging (scenario LIMITS) | RED by design: `mobs.rs:144-156` ignores looting (beef <=3 always; raised = 0 deterministically) | carries the APPLICATION proof |
| 9 | shulker.json pool `random_chance_with_enchanted_bonus` unenchanted 0.5 (`LootItemRandomChanceWithEnchantedBonusCondition.java:35-49`); shell stack 1 | 20 NoAI shulkers, batch /kill, band [3,17] (Binomial(20,0.5), failure ≈0.04%) | RED at summon (mask) | carries |
| 10 | sheep.json pool0 mutton [1,2] + pool1 alternatives child `sheep/color==red ∧ ¬sheared` -> `sheep/red.json` red_wool ×1; RED=14 (`DyeColor.java:33`) | dye (index-18 read-back + consumption 3->2), then a charged sword kill (portable): exactly mutton×[1,2] + red_wool×1 | GREEN (observed: coat wool item 250+14=264=red_wool + mutton 1..=2) — positive complementary evidence; a wrong colour would be a DISCREPANCY red | carries |

RNG discipline: rows 1-3, 8, 9 are binomial bands with documented per-kill
probabilities and < 0.1% vanilla-side failure (exact figures: ≤0.021% per row
DIST — 0.00516% per statistic —, 0.04% shulker two-sided, 211/2^20 ≈ 0.0201%
looting cow); rows 4-7, 10 are deterministic (gates, floors, exact sets). No
witness asserts a single RNG outcome. Per-round window caveat: trap 19 (a
window may capture two deaths' drops; the bias direction inflates per-round
sums, i.e. toward band PASS).

## SmolMC hardcoded-drop divergence table (part B)

`replication/mobs.rs:140-177 fn drops(rng, burning)` vs the loot-table
oracle (line numbers of `mobs.rs` verified on the copy @ pre-integration main):

| Species | SmolMC (`mobs.rs`) | Vanilla oracle (`unz/data/minecraft/loot_table/entities/`) | Verdict |
|---|---|---|---|
| cow | :144-156 beef `1+rng[0]%3` (burning→CookedBeef), leather `rng[1]%3` skip-0 | `cow.json` pool0 leather uniform [0,2] + looting [0,1]; pool1 beef uniform [1,3] + `furnace_smelt`(is_on_fire ∨ smelts_loot) + looting [0,1] | ranges MATCH (loot_xp_matrix green); smelt branch matches the is_on_fire half; **looting MISSING** (no weapon argument) — statistical witness row 8 |
| pig | :157-164 porkchop `1+rng[0]%3` (burning→CookedPorkchop) | `pig.json` pool0 porkchop uniform [1,3] + furnace_smelt + looting [0,1] | ranges MATCH; **looting MISSING** |
| sheep | :165-172 mutton `1+rng[0]%2` (burning→CookedMutton) + coat wool push at :741-743 | `sheep.json` pool0 mutton uniform [1,2] + furnace_smelt + looting; pool1 16-colour alternatives gated `sheep/color` ∧ ¬sheared → `<colour>_wool` ×1 | ranges MATCH; wool colour mapping witnessed (row 10); **looting MISSING** |
| zombie | :173 rotten_flesh `1+rng[0]%2` (1..=2) | `zombie.json` pool0 rotten_flesh uniform **[0,2]** + looting; pool1 zombie_horse vehicle entry; pool2 rare (killed_by_player ∧ 2.5%/Linear(0.035,0.01)) iron_ingot/carrot/potato; pool3 baby+chicken-jockey → music_disc_lava_chicken | **DISCREPANCY: floor 1 vs 0** (witness row 1, deterministic red); rare/jockey pools **MISSING**; **looting MISSING** |
| skeleton | :174 `vec![Item::Bone, Item::Arrow]` (exactly 1+1) | `skeleton.json` pool0 arrow uniform **[0,2]**, pool1 bone uniform **[0,2]**, both + looting | **DISCREPANCY: fixed 1/1 vs [0,2]²** (witness row 2, deterministic red on both band assertions); **looting MISSING** |
| creeper | :175 `vec![Item::Gunpowder]` (exactly 1) | `creeper.json` pool0 gunpowder uniform **[0,2]** + looting; pool1 attacker `#minecraft:skeletons` → tag `#creeper_drop_music_discs` (12 discs) expand | **DISCREPANCY: fixed 1 vs [0,2]** (witness row 3, deterministic red); disc pool **MISSING** (loot_xp_matrix pins the SmolMC-side negative); **looting MISSING** |
| (all) | :739-743 `MobDrops` gamerule gate + coat wool | `LivingEntity.shouldDropLoot` = `!isBaby() && MOB_DROPS` (LivingEntity.java:592-594) — BUT `Monster` overrides both gates (`Monster.java:121-128`: loot = MOB_DROPS only, XP = always) and `Zombie` scales baby XP ×2.5 (`Zombie.java:179-186`, base 5 at `Monster.java:34`) | gamerule gate matches; **no baby concept at all** on SmolMC (summon NBT dropped, LXM-05 family — witnesses rows 6-7 red at `assert_baby`); the Monster-override + baby-XP semantics are stock-witness-only facts (rows 6-7) |

The ~100 non-summonable species: `/summon` admits only the six MobKinds
(`replication/mobs.rs:53-64`, `commands/handlers.rs:912-913`) and ignores mob
NBT — their tables are data-covered by the matrix; the condition-family
witnesses (breeze/shulker/baby) fail on SmolMC at the summon precondition and
are recorded as MISSING setup masks.

## Defects (SmolMC side)

(filled in below — every designed red with its first-failure text)

## Traps found while tracing

1. **`/item replace` is unusable on SmolMC** (ENT-edge_fish2-03: its handler
   resolves `ctx.entities("targets")`, `commands/combat.rs:281`, while vanilla
   names the argument `target`, `ItemCommands.java:64`). The portable equip
   path is `/give <name> minecraft:<item>[enchantments={...}] 1`
   (`GiveCommand.java:40` + `commands/item_arg.rs:404`), with the
   authoritative slot-36 read-back of the `minecraft:enchantments` component
   as precondition (`edge_loot2_support::equip_enchanted`, after
   `edge_fish2_support::equip_enchanted_rod`).
2. **SmolMC ignores ALL mob NBT** (`handlers.rs:853-930` summon path, six
   MobKinds): NoAI, Age/IsBaby, equipment and drop_chances pre-states are
   unrepresentable there — stock honours them with `finalize = false`
   (`SummonCommand.java:46`, edge_conv trap 1). Every baby/NoAI precondition
   is therefore a designed SmolMC red, and the stock witness carries the
   load-bearing evidence.
3. **SmolMC spawns death loot at y+0.5** (`replication/mobs.rs:757`:
   `[pos[0], pos[1] + 0.5, pos[2]]`) while vanilla spawns at the victim's
   exact position (`Entity.java:2434`, proven by `edge_drops_items::
   mob_loot_spawn`). The distribution rows therefore attribute drops per
   ROUND (one event window per summon+kill), not per position — exact on
   both backends at any drift.
4. **Range assertions pass vacuously against count floors**: a loot row that
   only checks "count within [0,2]" cannot see SmolMC's `1+rng%2` floor (the
   `loot_xp_matrix` doc records the same limitation for its zero-min rows).
   The distribution BANDS (rows 1-3) are the non-vacuous form: they demand
   the vanilla-impossible-for-SmolMC outcomes (zero drops, two drops).
5. **`edge_enchant_items` looting rows are vacuous without looting** (its own
   LIMITS: "a missing Looting bonus passes these rows"). The breeze row 5
   closes the gap deterministically: breeze's looting provider is uniform
   [1.0,2.0], so Looting III floors the count at 4 — any count <= 3 proves
   the modifier was ignored.
6. **Corpse overlap flips the kill reply key**: a dying mob (20-tick
   `tickDeath`, `LivingEntity.java:579-587`; SmolMC keeps the corpse
   +1 s, `replication/mobs.rs:735`) can still match `@e[type=...]`; a
   second `/kill` before removal answers `success.multiple` instead of
   `success.single`. The selector-based rows keep ONE kill command per
   summon batch; the sword-kill rows are immune (no selector).
7. **The attack charge resets per swing and on item change**
   (`Player.java:928,1815-1822` and `:271-274`); equipping/selecting resets
   the ticker — every scenario equips first, then charges 40 ticks per swing
   (`CHARGE`, the `combat/mod.rs:72` value proven on both backends by
   `edge_death_falls`), re-approaches AFTER the charge (the victim wandered
   / was knocked away during it) and approaches along the PLAYER's current
   y, never the victim's: a strike knocks the victim airborne
   (`directed_knockback`, `replication/mobs.rs:641-649`) and chasing its y
   parks the player mid-air with a false on-ground report (traps 11-12).
8. **Stock `wait_events` does not advance ticks** (quiet polls only —
   `edge_spawn_support` doc): packets that need a server tracking pass
   (loot AddEntity after a kill) require `step_until`/`tick`; the helpers
   here combine bounded steps with a +3 settle before reading the window.
9. **`set_count` uniform [-1,1] exists** (spider.json pool1, cave_spider.json
   pool1 — 26.3 data): `Mth.nextInt` yields -1/0/1 and `ItemStack.setCount`
   stores the negative raw (`ItemStack.java:1158-1160`);
   `createStackSplitter` forwards any `count < maxStackSize`
   (`LootTable.java:68-86`). The rows record the range verbatim; the runtime
   semantics of a negative-count stack are an open question (below), not a
   guessed expectation.
10. **Sheep colour lives in the components predicate**: the alternatives
    children gate on `minecraft:sheep/color` + `type_specific/sheep
    {sheared:false}` — the derive script cross-checks every child's colour
    against its own table path, so a colour/table mismatch fails generation.
11. **SmolMC's inbound movement validation rejects >10-block single-packet
    moves**: non-flying `limit = 100` squared from the tick-start position
    (`movecheck.rs:178-191`, vanilla `handleMovePlayer` mirror) ->
    `Verdict::Reject` teleports the player back SILENTLY. A 15-block jump
    from HOME never lands; the player stays put and every attack misses the
    reach check (`can_be_hit`, `replication/mobs.rs:382-399`). The approach
    helper hops in <= 8-block legs (`first_good` re-advances every tick,
    `movecheck.rs:114-117`); stock is immune (`/tp` is server-side).
12. **Never chase a knocked-airborne victim's y**: strike knockback launches
    the victim (`mobs.rs:641-649`, observed y 64.0 -> 64.36 mid-round);
    placing the player at that y reports on-ground=true in mid-air and
    destabilises the following rounds' movement validation (observed: the
    victim lost tracking without a death event). Approach along the
    player's grounded y instead.
13. **A survival rig dies to hostile multi-round kill loops**: the baby-zombie
    control phase (8 adjacent zombies, ~90 ticks each) got the player killed
    mid-row (`death.attack.mob`, observed `DamageEvent` cause = the control
    zombie; SmolMC melee: dist <= 1.7, 1 s cooldown, `mobs.rs:922`). Hostile
    rows use the CREATIVE rig — creative players are never mob targets on
    EITHER backend (`Player.canBeSeenAsEnemy` false via
    `abilities.invulnerable`, `Player.java:722-723`; SmolMC
    `mobs.rs:790-800` `game.mode != 0`), and every loot contract here is
    gamemode-independent.
14. **JSON Pointer escaping**: a pointer token containing `/` must be escaped
    `~1` — `minecraft:sheep/color` written raw silently resolves to None
    (observed: every sheep child colour read as ""). Nested `get` calls
    avoid the trap class.
15. **Death-event windows must be monotonic-wide**: the death EntityEvent can
    land a few ticks after the killing blow and the corpse leaves tracking
    +1 s later (`mobs.rs:735`); a per-strike narrow window misreported landed
    kills as survivals. `sword_kill` checks the window from the FIRST strike
    and re-checks after a final settle.
16. **`cond_leaves` convention excludes wrapper nodes** (`all_of`,
    `inverted`): the generator and the equivalence test flatten to LEAF type
    ids only (slime entry0 = `["damage_source_properties"]`, not
    `["inverted", ...]`); a hardcoded expectation that included the wrapper
    contradicted the convention the 109-table equivalence enforces.
17. **The LivingEntity `!isBaby()` loot/XP gates do NOT apply to MONSTERS**
    (`Monster.shouldDropLoot` = MOB_DROPS only, `Monster.java:126-128`;
    `Monster.shouldDropExperience` = true, `Monster.java:121-123`): the
    first-run stock witness of row 7 FAILED on vanilla — a baby zombie DID
    drop rotten flesh + carrot + 12 XP. The baby-scaled XP is exact:
    `Monster` sets xpReward 5 (`Monster.java:34`), `Zombie.getBaseExperienceReward`
    multiplies ×2.5 for babies (`Zombie.java:179-186`) -> int(12.5) = 12,
    split into orbs [7,3,1,1] by `ExperienceOrb.getExperienceValue`
    (`ExperienceOrb.java:357-359`). The `!isBaby()` gate lives on for
    non-Monster AgeableMobs (the baby pig, row 6 — an Animal — passes with
    zero drops). Row 7 now asserts the override semantics; the corrected
    expectation was NEVER a weakening — the original expectation was simply
    the wrong vanilla fact, caught by the stock witness before staging.
18. **Metadata index 16 in a Zombie's wire data IS the accessor
    `Zombie.isBaby()` reads** — the original "different accessor" claim was
    WRONG lineage (both the pre-review text and its first correction implied
    AgeableMob sits in Zombie's class-init walk; it does not). True walk:
    Entity -> LivingEntity -> Mob -> PathfinderMob -> Monster -> Zombie
    (`Entity.java:167`, `LivingEntity.java:147`, `Mob.java:101`,
    `PathfinderMob.java:14 extends Mob`, `Monster.java:30 extends
    PathfinderMob`, `Zombie.java:74 extends Monster`). AgeableMob is a
    SIBLING branch (`AgeableMob.java:28 extends PathfinderMob`; the pig side
    runs through `Animal.java:45 extends AgeableMob`) and is never
    initialised in a Zombie's walk. Wire ids come from
    `ClassTreeIdRegistry.define` (`ClassTreeIdRegistry.java:41-46`): each
    `defineId` (`SynchedEntityData.java:31-51`) continues from the LAST id
    in the declaring class's superclass chain (`getLastIdFor`, :15-33).
    Census: Entity registers 8 accessors (ids 0-7: `Entity.java:257,265-271`),
    LivingEntity 7 (ids 8-14: `LivingEntity.java:184-190`), Mob 1 (id 15:
    `Mob.java:103`); PathfinderMob and Monster register NONE, so Zombie's
    first accessor `DATA_BABY_ID` (`Zombie.java:82`) lands on **id 16** —
    exactly the flag `Zombie.isBaby()` reads (`Zombie.java:174-176`): SAME
    accessor, not a different one. On the pig branch, AgeableMob's two
    accessors (`AgeableMob.java:30-31`) continue from Mob's 15
    (PathfinderMob registers none), so AgeableMob.DATA_BABY_ID is ALSO id 16
    — same wire index, different accessor OBJECT. `assert_baby` stays valid
    as the SUMMONED-baby witness on both branches (the pig proves index 16
    end-to-end; the zombie wire entry was observed Bool(true) too); the
    SmolMC side stays a designed red because SmolMC never writes index 16
    (its mob metadata carries only 9/0/10/11 —
    `protocol-777/src/pvp.rs:428-436`).

19. **KNOWN VEHICLE LIMITATION — recorded, NOT hardened:**
    `sword_kill_rounds` (`edge_loot2_support.rs:291-307`) opens each round's
    event window at `a.mark()` (before the summon) and closes it after
    `b.tick(3)`; nothing in the harness guarantees a window holds EXACTLY
    one kill's drops. A late AddEntityItem from the previous death can leak
    into the next round's window — observed on the SmolMC skeleton row
    (`bone0=0 bone2=2 arrow0=0 arrow2=2` although `mobs.rs:174` drops a
    fixed 1+1: ~2 of 48 rounds captured two deaths' drops). Bias direction:
    per-round sums can only INFLATE, which biases distribution bands toward
    PASS (never toward a false red). NOT introduced by the B1 reshaping
    (rows 1-3/7 share the vehicle); the cow row is mitigated because the
    per-kill beef<=6 bound turns most such events into a visible false
    alarm — every observed cow kill (SmolMC 20 + stock 20x2 post-B1 + 6
    pre-B1) passed the bound, so no overlap inflation was seen there.
    ASYMMETRY (required refinement): that mitigation holds on the STOCK
    branch only — on SmolMC, `mobs.rs:144-156` caps beef at <= 3 per kill,
    so a two-death round sums to <= 6 and NEVER trips the beef<=6 bound;
    there, leakage could in principle push `raised` up to 3 and mask the
    designed red (observed: raised = 0 in every SmolMC run, so no masking
    occurred). The deferred guard's priority is correspondingly higher on
    the SmolMC branch. The duplicate-AddEntity-id guard is DEFERRED: it
    would be a test-logic change requiring a full re-run, so it is recorded
    here instead — no future reader should mistake a band PASS for
    per-window exactness.

Frozen-file residual (rows.rs + support.rs are byte-frozen this round, so
neither could be edited): `edge_loot2_support.rs:309-311` describes index 16
as "the baby accessor after Entity's eight base accessors" — an incomplete
enumeration (LivingEntity's 7 + Mob's 1 sit between Entity's 8 and index 16;
see trap 18). The assertion itself is unaffected (the index and the accepted
encodings are correct); the wording fix belongs to the next batch that may
touch support.rs.

## Open questions

1. **Negative `set_count` (-1) runtime semantics** (trap 9): does the
   negative stack reach the wire as an empty ItemEntity (client-side
   `Stack.is_empty()` is `count <= 0`) or as something else? Not witnessed —
   spiders are not summonable on SmolMC and a stock spider witness would
   assert client-side rendering, which `unz/` (server/common) cannot ground.
2. **Looting-scaled chance branches**: shulker `Linear(0.5625, 0.0625)` and
   zombie `Linear(0.035, 0.01)` under Looting (0.6875 / 0.055 at III) are
   data-covered (A2/A6) but not banded at runtime — a looting-III band needs
   another 20+ looting kills per species; deferred to a future wave.
3. **ghast `music_disc_tears`** (pool2 `all_of[damage_source_properties
   (direct_entity fireball + #is_projectile), killed_by_player]`): a ghast
   killed by its OWN backfired fireball with player credit — the fireball
   backfire interaction (ghast AI + `Fireball` explosion deflection) was not
   traced to a deterministic vehicle; data-covered only.
4. **slime frog-kill inverted branch** (fixed 1 slime_ball when the killing
   damage source is a frog, else 0..=2): requires a frog to eat a slime —
   AI-interaction setup beyond this slice's observation model.

## Run results

**Gate-2 (SmolMC side, `edge_loot2_dev.log`, rc=101 as expected; FINAL re-run
after the B1 band reshaping + citation fixes — classification identical to the
pre-review final; SUPERSEDED for the current bytes by the fix-round entry
below — `edge_loot2_fix_dev.log`, same 9/9/10 classification):**
`9 passed; 9 failed; 10 ignored` (48.70 s, `--test-threads=4`, 0 warnings) —
final classification:

- PASS (9): the 8 pure matrix tests (A1-A8, oracle <-> live-JSON equivalence
  + registry cross-checks) and `dyed_red_sheep_drops_red_wool_and_mutton`
  (designed GREEN: SmolMC `mobs.rs:165-172` + the coat-wool push
  `:741-743` produce red_wool 264 + mutton 1..=2 as the table demands).
- DESIGNED RED (9), each at its intended defect point:
  1. `zombie_..._distribution`: zero-floor band — "zero-drop kills: 0"
     (`mobs.rs:173` `1 + rng%2` can never drop 0).
  2. `skeleton_..._distribution`: "bone0=0 bone2=2 arrow0=0 arrow2=2"
     (`mobs.rs:174` fixed 1+1).
  3. `creeper_..._distribution`: "zero-drop kills: 0" (`mobs.rs:175`
     fixed 1).
  4. `breeze_killed_by_player_gate_pair`: `/summon minecraft:breeze` ->
     `commands.summon.failed` (entity missing).
  5. `breeze_killed_with_looting_iii`: same summon failure.
  6. `baby_pig_...`: baby flag index 16 = None (`Age` NBT dropped,
     `handlers.rs:853-930`).
  7. `baby_zombie_monster_override_drops_loot_and_baby_scaled_xp`: baby
     flag = None (`IsBaby` NBT dropped) — after the 8 control kills
     succeeded on the creative rig.
  8. `looting_iii_cow_...`: "observed 0" of 20 kills with beef >= 4
     (raised >= 3 band; `mobs.rs:144-156` ignores looting, so beef <= 3
     always and raised = 0 is deterministic at any seed).
  9. `shulker_..._band`: 20/20 `commands.summon.failed`.

Harness bugs found and fixed DURING this slice (all in `edge_loot2_*` files
only — no production edit): the movecheck 10-block rejection (trap 11), the
airborne-y chase (trap 12), the survival-rig hostile death (trap 13), the
narrow death window (trap 15), the JSON-pointer colour read (trap 14), the
`mods_of` double-lookup, the slime wrapper-expectation (trap 16), two
`minecraft:` prefix slips in hardcoded expectations, and three missing
`.await`s on `sword_kill` futures. Stock side: see below.

## Stock witness results

Three runs; only run 3's log (`edge_loot2_stock.log`) survives — runs 1-2
were console-observed and are recorded from the terminal history (no log
file was kept for them; nothing was rewritten after the fact):

1. **Run 1** (console-observed, 1037 s — no log file preserved): 6 passed /
   4 failed. The 4 failures were ALL harness bugs in `edge_loot2_*` files,
   never the contracts:
   - baby pig + baby zombie: `assert_baby` expected `Byte(1)` — vanilla
     encodes the baby flag as `Bool(true)` (fixed: accept both encodings);
   - breeze looting + looting cow: `equip_enchanted` compared the
     enchantment list in input ORDER — stock syncs looting before sharpness
     (fixed: sorted comparison; the SET is the contract).
   The 6 passes already validated the load-bearing evidence: the three
   48-kill distribution bands, the shulker 50% band, the dyed sheep and the
   breeze gate pair all held on vanilla.
2. **Run 2** (1003 s): 9 passed / 1 failed — the corrected baby-zombie row
   FAILED on vanilla with rotten flesh + carrot + 12 XP at the baby's death
   tick. Root cause (traced to source, trap 17): `Monster` OVERRIDES the
   LivingEntity `!isBaby()` gates (`Monster.java:121-128`) and `Zombie`
   scales baby XP ×2.5 (`Zombie.java:179-186`, base 5 `Monster.java:34`) —
   the zero-drop expectation was the WRONG vanilla fact for monsters. The
   row was rewritten to the override semantics (items ⊆ zombie.json player
   set, orb SUM exactly 12) — a corrected expectation, never a weakening.
3. **Run 3** (final, 1025 s; SUPERSEDED for the current bytes by the
   fix-round entry below — `edge_loot2_fix_stock_full.log`, 10/10 again @
   1042.06 s): **`test result: ok. 10 passed; 0 failed`** —
   every stock witness green, including the rewritten baby-zombie row
   (`baby_zombie_monster_override_drops_loot_and_baby_scaled_xp`).
4. **B1 re-shape reproducers (post-gate-1 review, 2026-12-12):** the
   looting-cow band was re-shaped (N=6/raised>=2 with the wrong P=5/6 ->
   N=20/raised>=3 with P(beef>=4)=1/2 exactly, P(fail)=211/2^20 ≈ 0.0201%)
   BEFORE re-staging. The corrected
   `stock::looting_iii_cow_statistically_raises_beef_above_three` was run
   twice alone (`-- --ignored --test-threads=1`, mem gate + lock held):
   **both GREEN** (136.23 s, 139.75 s). The pre-review band was an ~10.94%
   vanilla flake — a false-differential-alarm risk in the other direction.

The statistical margins (final, post-B1): ≤0.021% per row for the DIST rows
(0.00516% per statistic, P(Binom(48,1/3)≤4)), ≈0.04% two-sided (shulker),
211/2^20 ≈ 0.0201% (looting cow — N=20, raised>=3, P(beef≥4)=1/2 exactly;
the pre-review N=6/raised≥2 band with the wrong P=5/6 was a 10.94% flake and
was re-shaped before staging — see coverage row 8).

**Fix round (NB polish delta re-audit R-1; 2026-12-11/12) — CURRENT-bytes
evidence.** The delta re-audit returned ACCEPT_WITH_RESIDUALS (blocking EMPTY)
but required fresh execution evidence for the corrected snapshot, because every
run above was produced by pre-polish/pre-fix bytes (`097a9bc9…` / `85bf5a9b…`
lineage). Snapshot: `edge_loot2_scenarios.rs deb2ca6e…`/1021 L; this doc
`96359cc4…`/502 L pre-R-1 (the R-1 re-hash is recorded in the validation
ledger); frozen `rows f5a4b87d…`/`support 4c412012…`/`derive.py 857d2818…`
re-hashed after edits AND after all runs. Four logs (new names; nothing
overwritten):

- `edge_loot2_fix_norun.log` — `cargo test --no-run`: rc=0, 0 errors, 24.21 s
  (a real recompile — parse+type proof for the corrected bytes).
- `edge_loot2_fix_dev.log` — SmolMC shard: **9 passed / 9 failed / 10
  ignored**, rc=101, 0 warnings, 56.21 s; the 9 failures are exactly the 9
  designed reds by name; the 10 ignored are exactly the 10 `dual!` stock
  wrappers; the panic line numbers tie to the NEW bytes (+10 at the three
  distribution rows, +18 at the cow row which also gained its own NB-H clause;
  the frozen support/spawn sites unchanged).
- `edge_loot2_fix_stock_cow.log` — the cow dual on the stock backend:
  **1 passed**, 142.26 s.
- `edge_loot2_fix_stock_full.log` — FULL 10-witness stock suite:
  **10 passed / 0 failed**, 1042.06 s, 0 panics — supersedes the Run-3
  attestation with direct full-suite evidence on the current bytes.

Mutation carry-over (re-audit ruling): the M1/M2/M3 subjects are logically
byte-identical in the new bytes (the delta = comments + two NB-I citations +
two `\` continuations inside the cow assert message) — no mutation re-run
required.

## Mutation / negative controls (gate-4 prep)

Planned in a THROWAWAY source-only clone (the mutation copy,
`unz/` symlinked, `target/` symlinked to this copy's warm cache; production
in main is NEVER touched). Each mutation: apply one edit, run the exact
filter, require a mutant-specific behavioural failure (not a compile error or
setup panic), restore the file, verify `sha256` matches the staged bytes.

- **M1 (oracle corruption — matrix sensitivity).** In the clone, flip
  `count_min: 0` -> `count_min: 1` on the zombie pool0 entry of
  `edge_loot2_rows.rs` (the generated oracle). Run
  `vanilla_likeness::entities::edge_loot2_matrix::every_generated_row_matches_its_source_json`
  (pure test, no server). EXPECT: RED naming `entities/zombie pool0 entry0:
  count min` — proves the equivalence test reads the live JSON and fails on a
  corrupted row. Restore + hash-verify.
- **M2 (production fix flips the designed red).** In the clone, change
  `replication/mobs.rs:173` from `1 + (rng[0] % 2)` to `rng[0] % 3`
  (vanilla-faithful 0..=2). Run the SmolMC side of row 1
  (`...::edge_loot2_scenarios::zombie_kill_batch_rotten_flesh_distribution_matches_uniform_0_to_2`,
  `--test-threads=1`). EXPECT: GREEN — proves the red was caused by the
  floor bug and the band detects the fix (mutant killed). Also run the row-2
  companion as a control (must stay RED — skeleton unchanged). Restore +
  hash-verify.
- **M3 (band sensitivity — stock side).** In the clone, mutate row 5's
  expected range `(4..=8)` -> `(1..=2)` (the no-looting range). Run
  `stock_breeze_killed_with_looting_iii_drops_4_to_8_rods` alone on vanilla.
  EXPECT: RED (vanilla counts land in [4,8], outside the mutated band) —
  proves the [4,8] assertion is sensitive in both directions and not
  vacuously satisfied. Restore + hash-verify.

Status: **M1 and M2 EXECUTED and VERIFIED 2026-12-12** in the mutation copy
(APFS clone, own target; production in main never
touched; clone deleted after the runs — log
local log/artifact (`edge_loot2_mutations.log`)):

- M1: corrupted zombie `count_min` 0 -> 1 in the clone's rows.rs -> the
  equivalence test went RED with exactly `entities/zombie pool0 entry0: count
  min, left: 0 (live JSON), right: 1 (corrupted row)`; restored, sha256
  `f5a4b87d...5d4374` matches both sides.
- M2: clone's `mobs.rs:173` `1 + (rng[0] % 2)` -> `rng[0] % 3`
  (vanilla-faithful) -> the zombie distribution row went GREEN (40.3 s, all 48
  kills, bands pass) — the designed red was caused by the floor bug and the
  band detects the fix; the skeleton control stayed RED (production
  unchanged); restored, sha256 `db41283e...da688` matches both sides.
- M3: **EXECUTED and VERIFIED 2026-12-12** in a second throwaway clone.
  Mutated row 5's expected range `(4..=8)` -> `(1..=2)` (the no-looting
  range) and ran `stock::breeze_killed_with_looting_iii_drops_4_to_8_rods`
  alone on vanilla: RED with the mutant-specific failure `Looting III
  breeze_rod count 7 outside [4,8]` — the observed vanilla count 7 lies
  INSIDE the true band [4,8] and OUTSIDE the mutated [1,2], proving the
  assertion is sensitive in both directions and not vacuously satisfied.
  Restored; the clone's scenarios.rs sha256 `34db845f...53f4` matched the
  then-current copy bytes; clone deleted. The reverse-direction sensitivity
  was additionally demonstrated naturally by the baby-zombie row: the WRONG
  expectation failed on vanilla (gate-3 run 2), was corrected to the
  source-grounded contract (never to the observation), and passed (gate-3
  run 3).

## STATUS

**gate-1 validated — ACCEPT_WITH_RESIDUALS (automated review, 2026-12-11/12; NB
polish round REJECT on a coordinator-disproven B-1 → fix round → fresh delta
re-audit blocking EMPTY → R-1 doc fix CONFINED). Integrated in `75069f1`;
four-gate record: gate-1 source ACCEPT (two delta re-audits); gate-2
integrated-tree slice 9/9/10 rc=101 == fix_dev shard + entities authoritative
re-run 144/557/420 (failure delta = exactly the 9 designed reds, 0 regressions
vs the Dec-10 baseline); gate-3 stock FULL 10-witness suite 10/10 1042.06s +
cow dual 142.26s on the current bytes; gate-4 mutations M1/M2/M3 (carry-over
ruled — subjects byte-identical). Residuals R-2..R-6 tracked non-blocking
(NB-C guard deferred-but-tracked with the SmolMC-branch asymmetry clause).
Flake note: the pre-existing lifecycle::mob_death_drops… test failed the first
entities run (second occurrence, also isolated — wall-clock hurt-window
interaction, defect report to the test-quality backlog); green in the
authoritative re-run. Not an edge_loot2 regression.**
