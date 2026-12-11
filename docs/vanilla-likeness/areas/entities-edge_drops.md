# Entities edge slice: item entities and experience orbs (`edge_drops`)

Run `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_drops -- --test-threads=4`.
Stock witnesses: `VL_REFERENCE_ROOT=$REPO_ROOT scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_drops -- --ignored --test-threads=2`.
All cases: Awaiting validation. Expectations come only from `unz/`.

Modules (all under `crates/sessions/src/vanilla_likeness/entities/`):

| File | Content |
| --- | --- |
| `edge_drops_support.rs` | `dual!`, operator/command setup (`cmd` requires the vanilla success key), packet readers, UUID helpers, `/data get` reader, bit-faithful ports (`getExperienceValue`, award split, `giveExperiencePoints`), exact player-tick driver (adapted from `combat/pvp_support.rs`, which is private to `combat`) |
| `edge_drops_items.rs` | mob loot, summoned items, pickup-delay sentinel, pickup area, game modes, partial pickup, Owner / Thrower |
| `edge_drops_merge.rs` | merge box per axis, merge tick, survivor age / delay, refusals |
| `edge_drops_life.rs` | Age despawn and sentinel, fire / soul fire / cactus / TNT, gravity, water, friction |
| `edge_drops_orbs.rs` | orb pickup and level boundaries, Count and cooldown, one orb per tick, per-player cooldown, despawn, follow range, id merge |
| `edge_drops_xpsrc.rs` | furnace value split (22 rows), real smelting, breeding, sculk / diamond ore mining |

## Coverage

| Mechanic | Vanilla source (`unz/net/minecraft/`) | Tests (SmolMC name; stock witness is `stock_<name>`) | Boundaries / variants |
| --- | --- | --- | --- |
| Mob-loot spawn | `Entity.spawnAtLocation` 2430-2440, `LivingEntity.dropFromLootTable` 1695, `ItemEntity(level,x,y,z,stack)` 70-75 | `mob_loot_item_spawns_at_mob_position_with_vanilla_motion` | exact mob position, vy 0.2, \|vx\|,\|vz\| <= 0.1 |
| Mob-loot pickup delay | `setDefaultPickUpDelay` (10) | `mob_loot_item_pickup_delay_is_10_ticks` | exactly tick 10 |
| No XP for command kills | `LivingEntity.dropExperience` 1663-1667 | `command_killed_cow_drops_no_experience_orb` | negative |
| Summoned item motion | `ItemEntity(EntityType, Level)` 61-68 | `summoned_item_without_motion_has_zero_velocity` | zero |
| Pickup delay | `ItemEntity.tick` 124-126 | `summoned_item_pickup_delay_5_taken_on_tick_5`, `pickup_delay_32767_never_counts_down`, `pickup_delay_32766_counts_down` | 5 exact; 32767 sentinel vs 32766 |
| Pickup area | `Player.aiStep` 459-484 (`inflate(1, 0.5, 1)`) | `pickup_area_{x,negative_x,z,above}_just_{inside,outside}`, `pickup_area_is_a_box_corner_inside` | +-0.01 around each face; box corner 1.98 away |
| Game-mode gate | `Player.aiStep` (`!isSpectator()`) | `creative_player_picks_up_items`, `spectator_never_picks_up_items` | creative / spectator |
| Partial pickup | `Inventory.add` 247-283, `ItemEntity.playerTouch` 356-374 | `partial_fit_is_silent_and_shrinks_entity_stack`, `exactly_fitting_pickup_removes_item` | room 2: count 5 vs 2 |
| Owner / Thrower | `ItemEntity.playerTouch` 362, NBT 346-347, `LivingEntity.take` 3549-3554 | `owner_tag_gives_item_only_to_owner`, `owner_tag_of_first_player_lets_first_take`, `owner_tag_of_absent_player_blocks_pickup_by_other`, `thrower_tag_does_not_restrict_pickup` | observer sees TakeItemEntity with the collector |
| Merge box | `ItemEntity.mergeWithNeighbours` 218-237 | `merge_box_{dx,dz}_0_74_merges`, `merge_box_{dx,dz}_0_76_does_not`, `merge_box_diagonal_corner_merges`, `merge_box_dy_0_24_merges`, `merge_box_dy_0_26_does_not` | 0.75 / 0.25 thresholds per axis |
| Merge cadence | `ItemEntity.tick` 172-177, `Entity.commonTick` | `resting_items_merge_on_tick_40` | tick 40 exact |
| Survivor rules | `ItemEntity.merge` 277-285 | `merge_survivor_takes_the_younger_age`, `merge_survivor_takes_the_longer_pickup_delay` | age min, delay max (tick 201) |
| Merge refusals | `isMergable` 239-243, `tryToMerge` 245-257 | `owner_mismatch_prevents_merge`, `same_owner_items_merge`, `unlimited_lifetime_item_never_merges`, `never_pickup_item_never_merges`, `custom_named_stack_does_not_merge_with_plain` | Owner, Age -32768, PickupDelay 32767, components |
| Despawn | `ItemEntity.tick` 179-194 | `item_with_age_5999_despawns_on_next_tick`, `item_with_age_5990_despawns_after_10_ticks`, `unlimited_lifetime_age_never_increments`, `age_minus_32767_still_increments` | 5999 / 5990; -32768 sentinel vs -32767 |
| Fire / soul fire | `BaseFireBlock.entityInside` 127-133, `Entity.baseTick` 582-592, `ItemEntity.hurtServer` 303-321 | `fire_destroys_item_on_tick_3`, `soul_fire_destroys_item_on_tick_2`, `netherite_ingot_survives_fire`, `netherite_scrap_survives_soul_fire`, `netherite_sword_survives_fire` | damage 1 / 2 plus onFire; three netherite items |
| Cactus | `CactusBlock.entityInside` 127-129 | `cactus_destroys_item_on_tick_5`, `cactus_destroys_netherite_ingot` | not fire: netherite dies too |
| Explosion | `ServerExplosion.hurtEntities` 168-195, `ExplosionDamageCalculator` 30-37, `PrimedTnt` 102-138 | `tnt_destroys_item_7_2_blocks_away`, `tnt_spares_item_7_25_blocks_away`, `tnt_destroys_netherite_item` | damage 4.08 vs 3.87 |
| Gravity and drag | `ItemEntity.tick` 133-170 | `falling_item_follows_vanilla_gravity_and_drag` | every in-flight update on the trajectory |
| Water | `ItemEntity.setUnderwaterMovement` 204-216 | `submerged_item_rises_with_vanilla_buoyancy` | every submerged update on the rise |
| Friction | `ItemEntity.tick` 155-162, block friction in `Blocks` | `items_slide_by_block_friction` | stone, ice, packed ice, blue ice |
| Orb pickup / levels | `ExperienceOrb.playerTouch` 300-318, `Player.giveExperiencePoints` 1487-1510 | `orb_of_one_point_sends_take_amount_1_then_removal`, `orb_of_{6,7,314,315,1394,1395}_points_*` | 0->1, 15 and 30 curve changes |
| Count and cooldown | `ExperienceOrb.playerTouch`, `Player.tick` 229-231 | `orb_count_3_is_taken_every_second_tick`, `two_orbs_are_taken_one_per_cooldown`, `xp_cooldown_is_per_player` | exact-tick driver |
| Orb despawn | `ExperienceOrb.tick` 153-156 | `orb_with_age_5990_despawns_after_10_ticks` | exact |
| Follow range | `ExperienceOrb.followNearbyPlayer` 166-185, `EntityGetter.getNearestPlayer` 95-123 | `orb_7_9_blocks_away_follows_player`, `orb_8_1_blocks_away_does_not_follow`, `orb_does_not_follow_spectator` | 7.9 / 8.1; spectator |
| Orb merge | `ExperienceOrb.scanForMerges` 192-204, `merge` 248-252 | `orbs_40_ids_apart_merge_counts`, `orbs_39_ids_apart_do_not_merge`, `merged_orb_takes_the_younger_age` | id gap 40 / 39; Count via `/data get` |
| Value split | `ExperienceOrb.awardWithDirection` 210-220, `getExperienceValue` 357-359, `AbstractFurnaceBlockEntity.preRemoveSideEffects` 452-460 | `furnace_xp_<n>_*` (22 rows), stock `stock_furnace_xp_split_all_rows` | every bucket b and b - 1, plus 4925 (all buckets) |
| Smelting XP | `FurnaceResultSlot.onQuickCraft` 40-58, `awardUsedRecipesAndPopExperience` 397-410 | `smelting_three_raw_gold_awards_one_orb_of_3_at_player` | orb at the player |
| Breeding XP | `Animal.finalizeSpawnChildFromBreeding` 238-239 | `breeding_cows_spawns_one_orb_of_1_to_7`, `breeding_with_mob_drops_off_spawns_no_orb` | mob_drops on / off |
| Mining XP | `Block.tryDropExperience` 608-615, `popExperience` 433-438, `ServerPlayerGameMode.destroyBlock` 323-336 | `sculk_mined_with_hoe_drops_one_xp_at_block_centre`, `sculk_mined_with_silk_touch_drops_no_xp`, `sculk_mined_with_block_drops_off_drops_no_xp`, `diamond_ore_mined_with_iron_pickaxe_drops_3_to_7_xp`, `diamond_ore_mined_with_stone_pickaxe_drops_no_xp` | constant 1; Silk Touch; block_drops; correct / wrong tier |

Self-checks (plain `#[test]`): `edge_drops_support_self_check`, `edge_drops_life_self_check`, `edge_drops_xpsrc_split_check`.

## RESULTS (coordinator-reconstructed 2026-12-10 from the logs; the authoring agent was cut off before filling this in)

### SmolMC execution

Integrated-tree run 2026-12-10 (`scratchpad/recovered-entities-run1.log`, whole
entities shard, `--test-threads=4`): the slice registers **188 tests — 5 passed,
101 failed, 82 ignored (stock witnesses)**. The 5 passes are the three
self-checks plus `diamond_ore_mined_with_stone_pickaxe_drops_no_xp` and
`sculk_mined_with_block_drops_off_drops_no_xp`. First-failure families (all
setup gates, so the behaviour assertions below them never ran):

| ID | Class | Family | Representative tests | Vanilla expectation / source | Observed |
| --- | --- | --- | --- | --- | --- |
| ENT-edge_drops-01 | MISSING | `/summon minecraft:item <pos> {Item:...}` cannot create an item entity | most of `items`, `life`, `merge` (pickup area, delay, owner/thrower, age despawn, fire/cactus/TNT, gravity, water, friction, merge box) | `SummonCommand.createEntity` accepts any summonable type; `ItemEntity` is summonable with an `Item` tag | `commands.summon.failed` |
| ENT-edge_drops-02 | MISSING | mob selectors `/kill @e[type=minecraft:cow]` | `command_killed_cow_drops_no_experience_orb`, `mob_loot_item_*` | `EntitySelectorParser` matches mobs; `KillCommand` replies `commands.kill.success.single` | `argument.entity.notfound.entity` (same production family as ENT-edge_sync-02: the entity argument name/lookup) |
| ENT-edge_drops-03 | MISSING | experience orbs never spawn on a kill (ENT-03 / LXM-04), so orb pickup/level/count/despawn/merge rows cannot observe an orb; breeding XP blocked by LXM-03 (no breeding) | `orb_*` rows, `breeding_cows_spawns_one_orb_of_1_to_7` | `LivingEntity.dropExperience` → `ExperienceOrb.awardWithDirection`; `Animal.finalizeSpawnChildFromBreeding` | zero `experience_orb` AddEntity packets |
| ENT-edge_drops-04 | MISSING | `/item replace entity <op> container.N with minecraft:<component item>` (e.g. `netherite_hoe[enchantments={silk_touch:1}]`) | `sculk_mined_with_hoe_drops_one_xp_at_block_centre`, `sculk_mined_with_silk_touch_drops_no_xp`, `smelting_three_raw_gold_*` (give paths) | `ItemCommands`/`EntityItemAccessor` accept the entity and reply `...replace.success.single.known_item` | `argument.entity.notfound.entity` (known production defect: the handler reads the wrong argument name; SESSION_STATE 2026-12-09) |

### Stock witness history

- `edge_drops_stock1.log`: 66 passed / 16 failed. The author then fixed expectations;
  the reruns `edge_drops_stock2.log` (6/10) and `edge_drops_stock3.log` (1/10)
  converged on **10 persistent failures**, all the SAME setup bug: the slice's
  `inventory` helper expected `/item replace ... with <known item>` to reply
  `commands.item.entity.set.success.single`, but vanilla replies
  `commands.item.entity.replace.success.single.known_item`
  (`unz/net/minecraft/server/commands/item/EntityItemAccessor.java:73,85-86`;
  the edge_spawn and edge_sync agents recorded the same key independently).
- Coordinator fix 2026-12-10: the helper now expects the vanilla key (comment in
  `edge_drops_support.rs`). This unblocked the 10 witnesses
  (`stock_partial_fit_*`, `stock_exactly_fitting_*`, `stock_breeding_*` x2,
  `stock_diamond_ore_*` x2, `stock_sculk_*` x3, `stock_smelting_*`).
- Closeout rerun 1 (`edge_drops_stock_rerun.log`): **77/82** — the key fix
  greened 5 of the 10; the remaining 5 were exactly the mining-XP witnesses
  (2 diamond + 3 sculk), all failing on advancement-toast noise: handing out
  the tool fires `chat.type.advancement.*` packets the harness did not
  classify as noise. Coordinator fix: `is_noise` skips
  `chat.type.advancement.*`.
- Closeout rerun 2 (`edge_drops_stock_rerun2.log`, verify job 2026-12-10):
  **81/82** — the toast fix greened the 4 non-hoe mining witnesses;
  `stock_sculk_mined_with_hoe_drops_one_xp_at_block_centre` then failed with
  a NEW, source-explained measurement bug: "mining sculk gave 101 XP,
  vanilla 1..=1". Root cause: the witness measured the ABSOLUTE
  `SetExperience` total, but granting a netherite tool synchronously fires
  the `obtain_netherite_hoe` advancement
  (`advancements/triggers/InventoryChangeTrigger.java` via
  `server/level/ServerPlayer.java:383` `slotChanged`), whose
  `rewards.experience: 100`
  (`data/minecraft/advancement/husbandry/obtain_netherite_hoe.json`) lands
  in the same connection before the block is mined: 100 (reward) + 1 (orb)
  = 101. The block-XP contract itself is right (`SculkBlock.java:21`
  `super(ConstantInt.of(1), ...)` → exactly 1 XP). SmolMC has no
  advancements, so its twin was unaffected.
- Coordinator fix 2026-12-10 (`edge_drops_xpsrc.rs` `mining()`): measure the
  player's XP GAIN DELTA over a setup baseline (the `furnace_row` pattern
  already used in this file): baseline after the tool grant, the
  orbs-collected wait now also requires the expected delta to have arrived
  (removes any SetExperience/RemoveEntities ordering doubt), assertion on
  `after - before`. Doc block updated with the advancement citation.
- **Fix verified 2026-12-10** (`edge_drops_xpsrc_fix_{smol,stock}.log`):
  stock **9/9 green (rc=0)** — the sculk witness now passes (delta isolates
  the 1-XP orb from the 100-XP advancement reward). SmolMC shard
  3 passed / 28 failed / 9 ignored with a pass list IDENTICAL to run1
  (0 lost, 0 new); the sculk-hoe twin still fails at the ENT-edge_drops-04
  setup gate ("no orb from mining sculk" — the block breaks but the tool is
  never granted because `/item replace` answers
  `argument.entity.notfound.entity`), so the delta path is unexercised there
  until the production defect is fixed. With this, the whole edge_drops
  slice is stock-verified: **82/82 witnesses green** across
  `edge_drops_stock_rerun2.log` (81) + the fixed sculk witness.

### STATUS

Recovered from `${VL_WORK_DIR:-/tmp/vl-work}/ent-edge_drops` into the main worktree 2026-12-10
(files byte-identical except the support-key fix above). Registered in
`entities/mod.rs`. SmolMC side: 5/101/82 as above (setup gates ENT-edge_drops-01..04).
Stock side: **82/82 witnesses green** — `edge_drops_stock_rerun2.log` 81/82 plus
the fixed sculk witness re-verified in the module rerun (9/9, rc=0). Independent
validation: the ENT batch (this slice's `lifecycle_deep`/`loot_xp_matrix`
companions) was source-accepted by a fresh validator session on 2026-12-10;
the edge_drops stock closeout is part of that record.
