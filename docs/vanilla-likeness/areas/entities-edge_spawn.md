# Entities edge cases: creation, persistence and removal (slice `edge_spawn`)

Module files: `crates/sessions/src/vanilla_likeness/entities/edge_spawn_*.rs`
(`edge_spawn_support.rs` plus `summon`, `nbt`, `eggs`, `spawner`, `despawn`,
`natural`, `kill`).
Run: `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_spawn -- --test-threads=4`
Stock witnesses: `VL_REFERENCE_ROOT=$REPO_ROOT CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_spawn -- --ignored --test-threads=2`
Status of every test: **Awaiting validation**.

## STATUS

Authored and compiled in the isolated copy `ent-edge_spawn`; recovered into the
main worktree 2026-12-10 (files byte-identical to the copy). Integrated-tree SmolMC
run 2026-12-10 (`scratchpad/recovered-entities-run1.log`): **87 registered — 8
passed, 36 failed, 43 ignored (stock witnesses)**. The 8 passes: the support
self-check, the four natural-spawn negative rows, `random_despawn_needs_600_idle_ticks_and_32_blocks`,
`cramming_never_damages_at_twenty_four_mobs`, `egg_in_creative_spawns_without_consuming`.
Stock witnesses: 43/43 green across the recorded runs (see "Stock witness results").
**Awaiting independent validation.**

## Approach

Every scenario is one `async fn(&Backend)`; `edge_spawn_support::dual!`
generates the SmolMC test and an ignored `stock::` witness with the same body.
Inputs are real operator commands sent by a real protocol client (`/summon`,
`/kill`, `/tp`, `/setblock`, `/difficulty`, `/gamerule`, `/item`), real
`UseItemOn` / `UseItem` / `Interact` / `Attack` packets, and the backend
setup fixtures (hotbar contents, game mode, time, block placement). Assertions
are on AddEntity, SetEntityData, UpdateAttributes, SetEquipment, EntityEvent,
DamageEvent, sounds, LevelEvent, BlockEvent, BlockEntityData, TakeItemEntity,
RemoveEntities, inventory slots and command replies.

Stock-only hygiene (`setup`): `tick freeze`, `gamerule spawn_mobs false`
(unless the scenario is about natural spawning), and removal of the plains
animals placed by chunk generation. Timing assertions are tick differences
from a reference packet of the same run.

## Coverage

| Mechanic | Vanilla source (`unz/net/minecraft/...`) | Tests (`edge_spawn_<file>::<test>`; each also `stock::`) | Boundaries / rows |
| --- | --- | --- | --- |
| `/summon` feedback | `server/commands/SummonCommand.java` `spawnEntity`; `world/entity/Entity.java` `getDisplayName`, `createHoverEvent`; `network/chat/HoverEvent.java` | `summon::summon_feedback_names_the_entity_with_hover_and_uuid_insertion` | type name vs CustomName; insertion and hover UUID = paired UUID |
| Unknown / unsummonable types | `commands/arguments/ResourceArgument.java` `parse`, `getSummonableEntityType`; `EntityTypes` `.noSummon()` | `summon::summon_unknown_type_parse_error_and_unsummonable_types_fail` | parse error + context `...:not_a_mob`; `player`, `fishing_bobber` execution errors; no AddEntity |
| Spawnable bounds | `SummonCommand.createEntity`, `world/level/Level.java` `isInSpawnableBounds` | `summon::summon_spawnable_bounds_are_floored_and_asymmetric` | x and z: -30000000.0 ok / -30000000.5 bad / 29999999.5 ok / 30000000.0 bad; y: -20000000.0 ok / -20000000.5 bad / 19999999.5 ok / 20000000.0 bad |
| Peaceful refusal | `SummonCommand.createEntity`, `EntityType.isAllowedInPeaceful`, `EntityTypes` `.notInPeaceful()` | `summon::summon_in_peaceful_refuses_exactly_the_38_not_in_peaceful_types` | all 38 refused types; allowed MONSTER types piglin, shulker, zombie_horse, camel_husk, sulfur_cube, zombie_nautilus, plus cow |
| finalizeSpawn only without NBT | `SummonCommand.register` (`finalize` flag), `populateDefaultEquipmentSlots` of `AbstractSkeleton`, `WitherSkeleton`, `Pillager`, `Vindicator`, `PiglinBrute`, `Vex` | `summon::summon_without_nbt_runs_finalize_spawn_and_with_nbt_does_not` | 8 types, each without NBT (main-hand item) and with `{}` (no equipment) |
| Every mob category | `EntityTypes` categories, `ServerEntity.sendPairingData`, `Entity.getAddEntityPacket` | `summon::summon_one_mob_of_every_category_pairs_at_the_requested_position` | MONSTER, CREATURE, AMBIENT, AXOLOTLS, UNDERGROUND_WATER_CREATURE, WATER_CREATURE, WATER_AMBIENT, MISC (golem, armor stand) |
| Entity flag tags | `Entity.load`, `Mob.readAdditionalSaveData` | `nbt::summon_flag_tags_reach_pairing_entity_data` | CustomName, CustomNameVisible, Silent, NoGravity, Glowing (0x40), NoAI (15 bit 0); `{}` control sends none |
| Silent | `Entity.playSound` | `nbt::silent_mob_is_hit_without_a_hurt_sound` | hurt sound 1 vs 0, DamageEvent both |
| Invulnerable | `Entity.isInvulnerableToBase`, `DamageSource.isCreativePlayer`, `bypasautomated non-author review session tag | `nbt::invulnerable_mob_ignores_survival_hits_but_not_creative_hits_or_kill` | survival hit ignored, creative hit 10 → 9, `/kill` kills |
| NoAI | `LivingEntity.aiStep`, `Mob.isEffectiveAi` | `nbt::noai_mob_hangs_without_any_movement_packet` | NoAI cow stays at y 67.5; AI control falls |
| Health / attributes | `LivingEntity.readAdditionalSaveData`, `setHealth`, `AttributeInstance.Packed` | `nbt::health_and_attribute_tags_set_clamped_health_and_bases` | 5; 10.5 → 10; attributes before Health (30 of 40); max 40 alone → 40; speed / scale bases |
| Equipment | `EntityEquipment.CODEC`, `ClientboundSetEquipmentPacket` (ordinal) | `nbt::equipment_tag_pairs_every_slot_by_ordinal` | main hand, off hand, feet, head |
| Drop chances | `Mob.dropCustomDeathLoot`, `DropChances` | `nbt::drop_chances_under_kill_drop_only_preserved_items`, `nbt::drop_chances_under_player_kill_one_drops_zero_never` | /kill: 2.0 drops undamaged, 1.0 and 0.085 not; player kill: 1.0 drops with damage in [4, 250], 0.0 never |
| Age / baby | `AgeableMob.readAdditionalSaveData`, `aiStep`, `setAge`; `Zombie.setBaby` | `nbt::age_isbaby_and_agelocked_tags` | Age -24000, 0, 6000, -1, -1 + AgeLocked; IsBaby 1b / 0b with the `minecraft:baby` speed modifier |
| Variants | `Sheep`, `VariantUtils.readVariant` (cow, pig, chicken, frog, wolf, cat), `Rabbit`, `Fox`, `Parrot`, `Axolotl`, `Llama`, `MushroomCow`, `Horse` | `nbt::sheep_color_tag_every_dye`, `nbt::registry_variant_tags_use_synced_registry_ids`, `nbt::int_variant_tags_validate_clamp_or_pass_raw` | all 16 dyes; every registry variant (3/3/3/3/9/11) with defaults omitted; sparse / CLAMP / ZERO out-of-range ids, raw horse ints |
| Spawn egg placement | `world/item/SpawnEggItem.java` `useOn`, `EntityType.create` / `getYOffset` | `eggs::egg_on_block_faces_slab_and_plant_spawns_at_vanilla_offsets` | grass top, block side, bottom slab (y 64.5), short grass (clicked block); 4 eggs consumed |
| Creative eggs | `ServerPlayerGameMode.useItemOn`, `ItemStack.consume` | `eggs::egg_in_creative_spawns_without_consuming` | count kept |
| Eggs in water | `SpawnEggItem.use`, `getPlayerPOVHitResult(SOURCE_ONLY)`, `handleUseItem` rotation | `eggs::egg_air_use_spawns_only_at_a_water_source` | water source → (0.5, 63.0, 2.5); grass and sky → PASS |
| Eggs on mobs | `Mob.checkAndHandleImportantInteractions`, `SpawnEggItem.spawnOffspringFromSpawnEgg` | `eggs::egg_on_same_type_mob_spawns_baby_others_pass` | cow (ageable), zombie (non-ageable baby), skeleton (no baby), pig egg on cow |
| Eggs on spawners | `SpawnEggItem.useOn` (`Spawner`), `SpawnerBlockEntity.getUpdateTag` | `eggs::egg_on_spawner_sets_its_spawn_data_and_is_consumed` | BlockEntityData SpawnData, no mob, egg consumed |
| Spawner timing | `world/level/BaseSpawner.java` `serverTick`, `delay`, `load` | `spawner::spawner_first_spawn_after_delay_then_every_min_plus_one_ticks`, `spawner::spawner_default_delay_never_respawns_within_200_ticks` | Delay 3 → +4, period Min + 1 = 8; LevelEvent 2004; BlockEvent one tick later; default delay ≥ 200 |
| Spawner range | `BaseSpawner.isNearPlayer`, `EntityGetter.hasNearbyAlivePlayer` | `spawner::spawner_player_range_is_strictly_below_sixteen_blocks` | 15.99 (on) vs 16.01 (off) |
| SpawnCount / MaxNearbyEntities | `BaseSpawner.serverTick` | `spawner::spawner_spawn_count_and_max_nearby_entities_cap` | 3 + 1 + 0 under a cap of 4 |
| Spawned mob packets | `Mob.spawnAnim`, `BaseSpawner.serverTick` | `spawner::spawner_mob_spawn_sends_poof_entity_event_and_smoke` | EntityEvent 20, LevelEvent 2004, BlockEvent |
| Instant despawn | `Mob.checkDespawn`, `MobCategory`, `removeWhenFarAway` overrides | `despawn::instant_despawn_distance_depends_on_mob_category`, `despawn::instant_despawn_needs_distance_strictly_above_the_limit` | ≈100 blocks: only cod (64) goes; just beyond 128: zombie, bat, squid, glow squid, axolotl go at +1; exactly 128 (above and below) and exactly 64 stay |
| Never-despawning types, persistence | `Animal`, `AbstractGolem`, `Villager`, `Chicken`, `AbstractFish`, `Axolotl` `removeWhenFarAway`; `Mob.persistenceRequired` | `despawn::animals_golems_villagers_and_persistent_mobs_never_despawn` | 7 stay, 3 go (jockey chicken, CustomName zombie, CustomName squid) |
| Name tag / pickup persistence | `NameTagItem.interactLivingEntity`, `Mob.pickUpItem`, `equipItemIfPossible` | `despawn::name_tag_makes_a_mob_persistent`, `despawn::command_custom_name_does_not_make_a_mob_persistent`, `despawn::picked_up_item_makes_a_mob_persistent` | name tag vs NBT name; TakeItemEntity + SetEquipment then persistence |
| Random despawn bound | `Mob.serverAiStep` (`noActionTime`), `checkDespawn` | `despawn::random_despawn_needs_600_idle_ticks_and_32_blocks` | AI zombies at d² 1600 and 970, NoAI at 1636: none before tick 601; 970 and NoAI none in 1000 |
| Peaceful removal | `Mob.checkDespawn`, `DifficultyCommand` | `despawn::peaceful_removes_every_not_in_peaceful_mob_next_tick` | 8 removed at +1 (persistence and names irrelevant, no death event), 5 allowed stay |
| Natural spawning bounds | `ServerChunkCache.tickChunks`, `NaturalSpawner`, `Monster.isDarkEnoughToSpawn`, `SpawnPlacements.checkSpawnRules` | `natural::spawn_mobs_false_spawns_no_mob_at_night`, `natural::spawn_monsters_false_spawns_no_monster_at_night`, `natural::noon_light_spawns_no_monster_on_the_surface`, `natural::peaceful_spawns_no_monster_at_night`, `natural::seventy_counted_monsters_cap_natural_monster_spawning` | 300-tick windows; cap 70 of 70 |
| `/kill`, RemoveEntities, ids | `KillCommand`, `Entity.kill`, `LivingEntity.tickDeath`, `ServerEntity.removePairing`, `ServerLevel.getNextEntityId` | `kill::kill_sends_one_remove_per_entity_and_ids_are_never_reused` | 100 cows, 4 arrows; one id per packet; arrows at +0, cows at +20; later ids above every earlier id |
| Cramming threshold | `LivingEntity.pushEntities`, `max_entity_cramming` | `kill::cramming_never_damages_at_twenty_four_mobs` | 24 mobs in one spot: never damaged |

Already covered elsewhere and not duplicated: `/summon` x = 30000000 and the
duplicate UUID error (`world::edge_waudit_cmd_entities`), kill single /
multiple / not-found keys (`world::edge_cmds_world`), `spawner_blocks_work`
and the one-mob-per-fixed-Pos obstruction (`world::edge_waudit_net_rules`),
the zombie Peaceful despawn and hostile summon refusal
(`world::commands_deep`), death event 3 → 60 → removal at +20 for one mob
and id uniqueness (`entities::lifecycle`), AddEntity fields and initial health
of the six SmolMC mob kinds (`entities::pairing`).

## Defects (SmolMC, first-failure class)

Repro: `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_spawn_<file>::<test>`.
The table below was reconstructed by the coordinator on 2026-12-10 from the
integrated-run first failures (`scratchpad/recovered-entities-run1.log`); the
authoring agent was cut off before filling it in. Classes are first-failure
classes; later assertions of a test are reached only once that is fixed.

| ID | Class | Tests (family) | Vanilla expectation and source | Observed on SmolMC |
| --- | --- | --- | --- | --- |
| ENT-edge_spawn-01 | MISSING | `summon_one_mob_of_every_category_*`, `summon_without_nbt_runs_finalize_spawn_*`, `instant_despawn_distance_*`, `animals_golems_villagers_*`, `peaceful_removes_*`, `int_variant_tags_*`, `registry_variant_tags_*`, `unnamed_cod_*` (cross-slice) | `/summon` creates any summonable `EntityType` (`SummonCommand.createEntity`, `ResourceArgument.getSummonableEntityType`) | `commands.summon.failed` for iron_golem, bat, cod, slime, item, rabbit, chicken, stray, ... — the `MobKind` registry covers only cow/pig/sheep/zombie/skeleton/creeper (same family as LXM-01) |
| ENT-edge_spawn-02 | MISSING | `command_custom_name_does_not_make_a_mob_persistent` (`/tp @e[type=...]`), `drop_chances_under_kill_*` (`/kill @e[type=...]`), `name_tag_makes_a_mob_persistent` (`/item replace entity @s ...`), `kill_sends_one_remove_*` | entity selectors and the entity item accessor act on mobs (`EntitySelectorParser`, `EntityItemAccessor`) | `argument.entity.notfound.entity` (same production family as ENT-edge_sync-02/03) |
| ENT-edge_spawn-03 | MISSING | `summon_flag_tags_reach_pairing_entity_data`, `equipment_tag_pairs_every_slot_by_ordinal`, `age_isbaby_and_agelocked_tags`, `health_and_attribute_tags_*`, `sheep_color_tag_every_dye`, `silent_mob_is_hit_*`, `invulnerable_mob_ignores_*`, `noai_mob_hangs_*` | summon NBT loads via `Entity.load` / `Mob.readAdditionalSaveData` and reaches pairing data | NBT ignored: tagged cow pairs only `[(9, Float(10.0))]`; Silent mob still plays its hurt sound; NoAI cow summoned at y 67.5 tracks at y 64.0 (position Y also not honoured) |
| ENT-edge_spawn-04 | DISCREPANCY | `egg_air_use_spawns_only_at_a_water_source`, `egg_on_block_faces_slab_and_plant_*`, `egg_on_spawner_*`, `egg_on_same_type_mob_*` | `SpawnEggItem.useOn`/`use` placement offsets, spawner `SpawnData` BlockEntityData + egg `shrink`, egg-on-mob baby rules | placements/offsets differ; spawner click spawns no mob and does not consume the egg; egg-on-mob rows diverge |
| ENT-edge_spawn-05 | MISSING | `spawner_first_spawn_after_delay_*`, `spawner_player_range_*`, `spawner_spawn_count_*`, `spawner_mob_spawn_sends_poof_*`, `spawner_default_delay_*` | `BaseSpawner.serverTick` spawns near players within range | no armor stand / mob ever observed at the fixed `Pos`; no BlockEvent |
| ENT-edge_spawn-06 | DISCREPANCY (resolved 2026-12-10, was INVESTIGATE) | `kill_sends_one_remove_per_entity_and_ids_are_never_reused`, `seventy_counted_monsters_cap_natural_monster_spawning` | every summoned mob pairs for an observer in range; vanilla `/summon` has no global per-world cap (category caps like MONSTER 70/chunk apply to NATURAL spawning only — `NaturalSpawner`/`LocalMobCapCalculator`, `MobCategory.java:41`) | SmolMC caps each world instance at `MAX_MOBS = 64` mobs (`crates/sessions/src/replication/mobs.rs:22`); `sim_spawn_mob` returns `None` once the cap is hit (`mobs.rs:426-428`) — summons past the cap silently do not spawn although `/summon` already replied success. Both tests hit exactly 64 observed AddEntity packets (100 cows → 36 missing; 70 zombies → 6 missing). NOT a tracking/view-distance artifact. The tests stay red until the cap discrepancy is fixed; follow-up ID-uniqueness tests should stay within the cap or assert the cap itself |
| ENT-edge_spawn-07 | DISCREPANCY | `summon_feedback_names_the_entity_with_hover_and_uuid_insertion`, `summon_unknown_type_parse_error_*`, `summon_in_peaceful_refuses_*`, `summon_spawnable_bounds_*` | `SummonCommand` hover/insertion carries the entity UUID string; an unsummonable type fails with exactly one red `entity.not_summonable`; a not-in-peaceful type fails with `commands.summon.failed.peaceful`; `Level.isInSpawnableBounds` accepts the inclusive extremes x/z = -30000000.0 and y = -20000000.0 | feedback insertion is `Compound([("translate", String("entity.minecraft.cow"))])` instead of the UUID string; `/summon minecraft:player` answers the generic `commands.summon.failed`; peaceful refusals answer `commands.summon.failed` (no `.peaceful` key); the in-bounds extremes are rejected |

## Traps found while tracing

1. **Animals never despawn by distance.** `Animal.removeWhenFarAway` returns
   false, so a summoned cow without PersistenceRequired stays forever; the
   instant despawn needs a Mob default (zombie, bat, squid), fish or axolotl.
2. **A CustomName from NBT does not protect a generic Mob.** Only
   `AbstractFish` and `Axolotl` check `hasCustomName()`; the name tag item
   makes a mob persistent through `setPersistenceRequired()`.
3. **Despawn distance is 3D, tracking is horizontal.** Mobs straight above
   the player stay tracked at any height, so despawn boundaries are tested
   vertically (exact 128 is only possible on an axis: 4^k has no other
   representation as a sum of three squares).
4. **Peaceful does not stop the MONSTER category.** In 26.3
   `ServerLevel.isSpawningMonsters` ignores the difficulty; only
   `SpawnPlacements.checkSpawnRules` refuses not-in-peaceful types, so plains
   zombie horses still spawn naturally in Peaceful (stock disproved the first
   "no monster at all" expectation).
5. **Frozen stock runs the chunk pass.** Between `tick step`s a frozen stock
   server still runs `ChunkMap.tick` (`ServerEntity.sendChanges`) without
   advancing game time, so an entity-data change made in an entity tick is
   stamped one tick earlier than on a running server. The Age -1 growth row
   therefore asserts 1-2 ticks; removals, pairings, level events and block
   events are sent immediately or in `runs`-gated phases and stay exact.
6. **NoAI mobs still get position packets.** Stock sent movement-type
   packets for a NoAI cow that never moved; the test asserts the exact
   position instead of the absence of packets.
7. **`/item replace ... with <item>`** replies with
   `commands.item.entity.replace.success.single.known_item`, not the plain
   `success.single` key (`ItemCommands.setItem` passes the known item).
8. **Spawners: armor stands for counts.** An `ArmorStand` is not a `Mob`, so
   `checkSpawnObstruction` is skipped and every attempt at a fixed `Pos`
   spawns; a mob at a fixed `Pos` spawns once per cycle.
9. **`BlockEvent` of a spawner arrives one tick after the spawn**: `delay()`
   queues it and `runBlockEvents` sends it in the next tick.
10. **Spawn eggs on spawners use `shrink`, not `consume`**; creative counts are
    restored by `ServerPlayerGameMode.useItemOn` anyway.
11. **A bottom slab moves the egg spawn up and back down**: spawn block above
    the slab, `movedUp`, offset 1 - 1.5 → y 64.5.

## Open questions

- None of the expectations disagreed with stock after the fixes listed in
  "Stock witness results".

## Not covered (with reasons)

- Positive natural spawning (a monster appears at night, creature caps
  filling, the 69-of-70 partner row): random with no bound that holds for
  every seed.
- Cramming damage with 25 mobs: 1/4 chance per mob per tick; random.
- The exact random-despawn moment after tick 601 (1/800 per tick).
- Spawner `finalizeSpawn` for an id-only SpawnData: an id-only SpawnData
  cannot carry a `Pos`, and random positions with `SpawnRange` only succeed
  with probability, so no deterministic test exists.
- Cats (`removeWhenFarAway` needs `tickCount > 2400` and untamed): stock
  cannot fast-forward an entity's tick count without 2400 real ticks of
  setup per run; left out for run time.
- Ender dragon and wither summons outside Peaceful (boss fights would disturb
  the shared world).
- Spawn egg ambient sound on spawn: the cow sound variant chosen by
  `finalizeSpawn` decides the sound event.

## Stock witness results

(coordinator-reconstructed 2026-12-10 from the authoring logs; the agent was cut
off before filling this in.)

- First full stock run `scratchpad/entities/spawn-stock-rest.log`: **33 passed /
  4 failed**. All four failures were expectation or setup errors in the tests
  themselves, each traced and fixed by the author:
  - `despawn::name_tag_makes_a_mob_persistent` — the slice's `/item replace`
    setup helper expected `commands.item.entity.set.success.single`; vanilla
    replies `commands.item.entity.replace.success.single.known_item`
    (`EntityItemAccessor.java:73,85-86`; the same wrong key that later blocked
    the edge_drops witnesses). Fixed to the vanilla key
    (`edge_spawn_despawn.rs:176` in the recovered tree);
  - `natural::peaceful_spawns_no_monster_at_night` — stock disproved the first
    "no monster at all in Peaceful" expectation (trap 4: zombie horses still
    spawn naturally; only `SpawnPlacements.checkSpawnRules` refuses
    not-in-peaceful types);
  - `nbt::age_isbaby_and_agelocked_tags` — the Age -1 growth row: frozen stock
    flips the baby flag 1-2 ticks after AddEntity (trap 5, `ChunkMap.tick`
    phase); the row now asserts that window;
  - `nbt::noai_mob_hangs_without_any_movement_packet` — stock sends position
    packets for a NoAI cow that never moves (trap 6); the test asserts the
    exact position (y 67.5) instead of packet absence. Stock confirms the cow
    stays at the summoned y, which also isolates the SmolMC-side y 64.0
    divergence recorded under ENT-edge_spawn-03.
- Rerun of the four plus two controls (`spawn-stock-rerun.log`): **6/6 passed**.
- Summon group (`spawn-stock-summon.log`): **6/6 passed**.
- Together with the 33 first-run passes this covers all **43 stock witnesses**
  (the integrated run registers 43 ignored for the slice). No witness is left
  failing; build logs `spawn-build0..2.log` record the compilation.

The stock runs confirmed every expectation in the coverage table after the four
fixes; no expectation was weakened to make stock pass.
