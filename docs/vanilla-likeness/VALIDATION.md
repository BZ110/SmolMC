# Independent Vanilla Parity Validation Ledger

## Survival parity campaign wave, 2026-12-23/24

**All slices gated — automated non-author review, NOT independent human review.** Covers SUR-08..SUR-15 (hunger_gaps Groups A–D, attribute cluster G-A/G-B/G-C, F1b move-path ordering): `11cfb00`, `6289520`, `7a2030c`, `b16df95`, `c1ebf9b`, `65a8d6b`, `802db05`.

- **Gate-1 (automated non-author review):** fresh non-author validators per slice: Group A ACCEPT zero residuals; attribute G-A ACCEPT; Group B ACCEPT (A–H); G-B/G-C ACCEPT-with-items (P1 closed); F1b ACCEPT-with-items (items closed; its control row was lost in an external /tmp wipe, re-authored under firewall, and passed a fresh scoped audit ACCEPT no items); stew ACCEPT-with-items (all 3 items closed); Group C ACCEPT + reconstruction re-audit ACCEPT (source-equivalent).
- **Gate-2 (SmolMC):** combined shard-bfp066cd 8/8; eating 71/71; survival sweep 391P/6F (5 inherited reds + 1 flake); full-suite gate on the integrated tree reached 12,829/16,310 before the 4-hour runner cap — zero new reds attributable to the campaign (survival reds = exactly the inherited 4; both L4 flakes green).
- **Gate-3 (Live unmodified Stock 26.3):** N/A — `fixture_vitals` is SmolMC-control-plane only (survival.md control-plane note; AGENT_DEBRIEF §8).
- **Gate-4 (Mutations):** Group C 4/4 KILLED (`82ijqebm`/`x7ekm87g`/`39o8yphq`/`kqpijde2` — the last proves the row-558 amendment non-vacuous); stew 4/4 (`8bsn6wy1`/`5a4urcnk`/`38telrlo`/`82xbb6h3`); F1b 4/4 (`5d1ziols`/`psfgk46j`/`povhlvqh` + M5 re-run `w3lp1qvq`); attribute 5/5 + `wtaobtvg`/`6tme9vya`/`c5srffqp` (`tyfnvrs6` recorded survival); Group B `httl1w1h`/`94ksq_xc` (`w7ednni2` recorded survival).
- **Firewall closure:** the row-558 amendment (creative eating does NOT consume the stack) carries its unz citation chain + exact post-fix stream provenance in the SUR-15 area row.

Per-slice detail: [areas/survival.md](areas/survival.md); campaign close: [HANDOFF](HANDOFF.md).

## Entity expansion wave on 32c9cce, 2026-12-15

**Gate-1 validated — `ACCEPT_WITH_RESIDUALS` (blocking set EMPTY; automated non-author review, NOT independent human review).** Covers `edge_bucket2`, `edge_shear2`, `edge_tax_amphibian`, and `edge_tax_monsters_melee` (41 dual scenario pairs + 6 offline checks = 88 tests).

- **Gate-1 (automated non-author review):** Fresh non-author validators verified `edge_bucket2` + `edge_shear2` + `edge_interact_support` + `harness/packets.rs` codecs (`ACCEPT_WITH_RESIDUALS`), `edge_tax_amphibian` (`ACCEPT_WITH_RESIDUALS`), and `edge_tax_monsters_melee` (`REJECT` on W-1 dead `post.len() >= 2` conditional -> fixed and re-audited to `ACCEPT_WITH_RESIDUALS`, blocking EMPTY).
- **Gate-2 (SmolMC):** `6 passed; 41 failed; 41 ignored` (`rc=101`, 5.47s). The 6 passes are the offline decoder/arithmetic/lattice/table checks; all 41 live scenarios fail uniformly with `MISSING` setup masks (`commands.summon.failed`, `sculk_shrieker` state timeout, or `creaking_heart` state timeout).
- **Gate-3 (Live unmodified Stock 26.3):** `41/41 PASSED` across initial runs (`edge_bucket2` 6/6, `edge_shear2` 6/6, `edge_tax_amphibian` 16/17 -> `F3` fixed + 1/1 re-verified, `edge_tax_monsters_melee` 11/12 -> `W6`/`W1`/`C2`/`W4` fixes all verified passing on live stock).
- **Gate-4 (Mutations):** Targeted throwaway mutations killed (`rc=101`, target failed while companion stayed green): `edge_shear2` bogged rolls `2 -> 1` (vs snow golem), `edge_bucket2` released pufferfish `None -> Some(2)` (vs cod), `edge_tax_amphibian` tadpole `t_add` `t0+1 -> t0+2` (vs frog fall), `edge_tax_monsters_melee` creaking `crumble_counts` `[100,10] -> [100,9]` (vs warden melee), plus prior decoder mutations on `read_trail` and animal variant IDs.

All validations in this document were performed via **automated independent review**—fresh, non-author AI validation sessions auditing test modules strictly against vanilla Minecraft 26.3 source and data in `unz/net/minecraft/**` and `unz/data/minecraft/**` (and wire codecs in `harness/`), without reading SmolMC production mechanics. This is automated non-author review complemented by unmodified stock 26.3 differential witnesses and mutation testing, not independent human review.

Tests newly added after a validator's audit remain **Awaiting validation** until reviewed by an independent sub-agent not involved in authoring them.

## Wave A Independent Validation Round (2026-12-06)

### Auditors
- `Validator-World-Protocol` (automated non-author review session)
- `Validator-Combat` (automated non-author review session)
- `Validator-Survival` (automated non-author review session)
- `Validator-Items-Crafting` (automated non-author review session)
- `Validator-Blocks-Entities` (automated non-author review session)

### Cross-Cutting Harness Note
- **Flat-world surface Y**: Vanilla `FlatLevelGeneratorSettings.getDefault` + `FlatLevelSource` + `overworld.json` (`min_y: -64`) puts flat bedrock at `y = -64` and `grass_block` surface at `y = -61` (`spawn y = -60.0`), verified by `world::generation::flat_default_layers_match_vanilla_y_levels_and_plains_biome`. Pre-existing `Spec::survival()` fixtures across `combat`, `survival`, `blocks`, `items`, `crafting`, and earlier `world` modules operate on the server-provided spawn height (`y = 64.0`, ground `y = 63`) via `client.position()` or fixture coordinates; tests where dynamic `client.position()` is sufficient were updated to avoid hardcoding `64.0`, while `[2, 64, 0]` / `y = 63` terrain assumptions remain explicitly tracked under `WLD-10` / `Spec::survival()`.

### Per-Module Verdicts

| Area / Module | Verdict | Vanilla Sources Audited | Corrections Applied & Status |
| --- | --- | --- | --- |
| `harness/{codec,packets,mod}.rs`, `harness_selftest.rs` | **APPROVED** | `GameProtocols`, `BlockPos`, `LpVec3`, `PalettedContainer`, 26.3 packet `STREAM_CODEC`s | Minor latent codec notes (`PAINTING_VARIANT` holder vs `holderRegistry`, persistent-only `intangible_projectile`, `Cb::Explode` trailing `r.rest()`). `has_pending_block_commit()` in `settle()` verified free of `pump`/`client.st()` lock races. |
| `protocol/join.rs` | **CORRECTED -> RE-AUDIT** | `PlayerList.placeNewPlayer`, `ClientboundLoginPacket`, `Abilities`, `WorldBorder`, `InventoryMenu` | Fixed `join_self_packets_use_login_entity_id` (was vacuous if `UpdateAttributes` absent) to assert `> 0` self-addressed `UpdateAttributes`/`EntityData`/`EntityEvent` packets. |
| `world/session.rs` | **APPROVED** | `ServerCommonPacketListenerImpl`, `ServerGamePacketListenerImpl`, `StringUtil`, `MinecraftServer` | Verified exact keep-alive cadence, speed bounds (`next_up`), tick-20/21 teleport resend. |
| `world/pose.rs` | **APPROVED** | `Input`, `ServerGamePacketListenerImpl`, `Entity.DATA_SHARED_FLAGS_ID`, `Pose` | Verified flag bits & pose transitions cleanly. |
| `world/weather.rs` | **APPROVED** | `ServerLevel.advanceWeatherCycle`, `WeatherCommand` | Wait uses SmolMC `enable_control()` (`LIMITS`); `Commands.finishParsing` check verified. |
| `world/chunks.rs` | **CORRECTED -> RE-AUDIT** | `PlayerChunkSender`, `ChunkMap` | Fixed `small_negative_x_crossing_updates_center_and_keeps_overlap` (`chunks.rs:153`) to use `client.position()[1]` instead of hardcoded `64.0`. |
| `world/movement.rs` | **CORRECTED -> RE-AUDIT** | `ServerGamePacketListenerImpl` (`aboveGroundTickCount > 80`, `updateAwaitingTeleport`) | Fixed `hovering` to assert no premature kick before tick 80 using dynamic `base_y`, and `teleport_confirm_with_wrong_id` to send `player_loaded()` and assert no resend at tick 20 before resend at tick 21. |
| `world/commands.rs` | **CORRECTED -> RE-AUDIT** | `ClientboundCommandsPacket`, `ArgumentTypeInfos`, `ServerGamePacketListenerImpl` | Added missing wire field decoders for arg types `43` (`time` `i32`) and `44..=48` (`resource_*` `Identifier`) in `root_literal_commands`. |
| `world/protocol_edge.rs` | **CORRECTED -> RE-AUDIT** | `ServerGamePacketListenerImpl`, `ServerPlayerGameMode`, `ServerboundPlayerActionPacket` | Fixed `change_destroy_direction_updates_mining_face_without_resetting_progress`: reduced post-`CHANGE` ticks (`3 -> 1`, total 3 ticks) so resetting `destroyProgressStart` yields `2*p = 0.356 < 0.7` (fails) instead of `4*p = 0.711 >= 0.7`. |
| `world/{chunk_data,generation,persistence,multiplayer,feedback}.rs` | **NEEDS_CORRECTION (surface Y / tracking note)** | `FlatLevelSource`, `LevelChunkSection`, `ChunkMap`, `BlockItem`, `ChestBlockEntity`, `ClientboundSwingAnimationPacket` | See cross-cutting surface Y note (`WLD-10`); `multiplayer::player_leaving_entity_tracking_range` documented for `Spec::survival()` view-distance/bounds limits. Wire codecs & sound formulas (`1.0`, `0.8`, `SoundSource::BLOCKS=4`) verified. |
| `combat/{armor,cooldown,crit,death,feedback,formulas,knockback,mobs,shield,sweep,validation,weapons}.rs` | **APPROVED** (12/12 modules) | `Player`, `LivingEntity`, `CombatRules`, `Mth`, `LpVec3`, `ToolMaterial`, `ArmorMaterials`, `BlocksAttacks`, `ServerGamePacketListenerImpl` | All 12 modules verified bit-for-bit against vanilla formulas, IEEE-754 `f32`/`f64`, and tick/wire boundaries. |
| `survival/{beds,eating,effects,exhaustion,fall,fire,model}.rs` | **APPROVED** (7/9 modules) | `FoodData`, `Consumable`, `LivingEntity`, `MobEffectInstance`, `AbstractBedBlock`, `BedRule`, `LavaFluid` | Exact formulas, tick ordering, and regen isolation (`food=17, sat=0`) verified. |
| `survival/air.rs` | **CORRECTED -> RE-AUDIT** | `LivingEntity.baseTick`, `MinecraftServer.tickChildren`, `ServerEntity.sendDirtyEntityData` | Fixed `air_regenerates_four_per_tick`: `ServerEntity` syncs before `doTick()`, so `before` was tick `n+50`'s air while tick `n+51` left `before - 1` (`249`); expected refill sequence starts from `(before - 1).max(-20)` (`253, 257, ...`). |
| `survival/food.rs` | **CORRECTED -> RE-AUDIT** | `FoodData.tick`, `ServerPlayer.doTick` | Fixed `jump_case` so `fixture_vitals` syncs with `exh.min(4.0)` and `g.exhaustion = exh` is restored right before `jump` with zero idle pre-ticks draining `>4.0` chunks early. |
| `items/{mod,clicks,crafting,drag,entity,pickup_all,quick_move,swap,sync,throw}.rs` | **APPROVED** | `AbstractContainerMenu`, `InventoryMenu`, `ResultSlot`, `ArmorSlot`, `ItemEntity`, `LivingEntity` | Exact slot indices, click semantics, pickup delays (`40`/`10`), and sync cadences verified. |
| `items/hands.rs` | **CORRECTED -> RE-AUDIT** | `LivingEntity.detectEquipmentUpdates` -> `handleHandSwap`, `EntityEvent.SWAP_HANDS = 55` | Fixed `equipment_offhand_swap_broadcasts_both_hands` -> `equipment_offhand_swap_and_offhand_slot_broadcast`: asserts `EntityEvent(55)` on `SWAP_ITEM_WITH_OFFHAND` (vanilla suppresses `SetEquipment`), and tests `SetEquipment` slot 1 via container click into slot 45. |
| `items/containers.rs` | **APPROVED (strengthened race)** | `ChestBlock`, `ChestBlockEntity`, `AbstractFurnaceBlockEntity`, `ItemEntity.playerTouch` | Interleaved `Dropper` and `Contender` steps tick-by-tick in `contested_ground_item_pickup_has_exactly_one_winner` so both arrive on the resting item together. |
| `crafting/{furnace,recipes,smelting}.rs` + `crafting_derive.py` | **APPROVED** | `AbstractFurnaceBlockEntity`, `CraftingMenu`, `ResultSlot`, `ShapedRecipePattern`, `TransmuteRecipe` | Note: `crafting/{book,menus,semantics,wire}.rs` are empty placeholders; `recipes.rs` suspicious stew & `smelting.rs` XP assertions flagged for deeper checks. |
| `blocks/{mining_matrix,drops,placement,explosions,fluids,doors_farming,reference}.rs` + `blocks_derive.py` | **APPROVED** (7/7 modules) | `ServerPlayerGameMode`, `BlockBehaviour`, `SlabBlock`, `FallingBlock`, `TntBlock`, `WaterFluid`, `LavaFluid`, `DoorBlock`, `BoneMealItem` | Mining divisor, `0.7F` stop boundary, 605 drop tables, fluids, doors, farming, TNT verified. |
| `entities/{pairing,projectiles,xp}.rs` | **APPROVED** | `EntityTypes`, `BowItem`, `ThrownEnderpearl`, `AbstractArrow`, `Snowball`, `FishingHook`, `Monster`, `Player` | Verified all pairing fields, cooldowns, projectile physics, and XP formulas. |
| `entities/lifecycle.rs` | **CORRECTED -> RE-AUDIT** | `LivingEntity.tickDeath`, `data/minecraft/loot_table/entities/*.json` | Fixed `mob_death_drops_within_vanilla_loot_table_bounds` to assert `EntityEvent(3)` or `RemoveEntities` before checking loot bounds (prevents vacuous pass when `min == 0`). |
| `entities/ai.rs` | **CORRECTED -> RE-AUDIT** | `Mob.isSunBurnTick` (`4%/tick`), `SwellGoal`, `MeleeAttackGoal`, `PanicGoal` | Increased `zombie_and_skeleton_burn_in_direct_daylight` window from `45` ticks (~29.3% statistical false-fail tail at 4%/tick RNG) to `150` ticks (<0.22% failure tail per mob). |

## Wave B Independent Validation Round & Wave A Re-Audit (2026-12-06)

### Auditors
- `Validator-WaveB-Blocks-Entities` (automated non-author review session)
- `Validator-WaveB-World-Combat-Items` (automated non-author review session)

### Wave A Re-Audit Verdicts (after fixes applied)
- `protocol/join.rs`, `world/chunks.rs`, `world/movement.rs`, `world/commands.rs`, `world/protocol_edge.rs`, `survival/air.rs`, `survival/food.rs`, `items/hands.rs`, `items/containers.rs`, and `entities/ai.rs`: **APPROVED**.
- `entities/lifecycle.rs`: **CORRECTED -> RE-AUDIT** (`mob_death_drops_within_vanilla_loot_table_bounds` updated to accept any `*_wool` color per `Sheep.finalizeSpawn` random fleece selection).

### Wave B Per-Module Verdicts

| Module / Generator | Verdict | Vanilla Sources Audited | Corrections Applied & Status |
| --- | --- | --- | --- |
| `scripts/vanilla_likeness/placement_derive.py` + `blocks/placement_generated.rs` | **APPROVED** | `Blocks`, `BlockItemIds`, `RotatedPillarBlock`, `HayBlock`, `SlabBlock`, `StairBlock`, `TrapDoorBlock`, `AbstractFurnaceBlock`, `ChestBlock`, `EnderChestBlock`, `DispenserBlock`, `ObserverBlock`, `PistonBaseBlock`, `DiodeBlock`, `StonecutterBlock`, `BarrelBlock` | Deterministic SHA-256 verified (`101` slabs, `97` stairs, `22` trapdoors, `15` directional, `61` pillars; `infested_deepslate` noted outside `RotatedPillarBlock` scope). |
| `blocks/placement_matrix.rs` | **CORRECTED -> RE-AUDIT** | Same placement classes + `StairBlock.getStairsShape` | Fixed `clear_placed_block` to inspect the block *currently at* `target` (`describe(block_at)`), handle `ender_chest` `90t` break time, include `dispenser`/`dropper`/`barrel`, and clear previous blocks in `all_waterloggable_directional_blocks_in_water_source`. |
| `blocks/redstone.rs` | **APPROVED** | `RedStoneWireBlock`, `LeverBlock`, `ButtonBlock`, `PressurePlateBlock`, `RedstoneTorchBlock`, `RepeaterBlock`, `ComparatorBlock`, `RedstoneLampBlock`, `PistonBaseBlock`, `PistonStructureResolver`, `DoorBlock`, `TntBlock` | Verified delays (`2t` torch, `8-in-60t` burnout, `20/30t` buttons, `2/4/6/8t` repeater, `4t` lamp off) and `12`-block piston push limit. |
| `blocks/fire_neighbors.rs` | **CORRECTED -> RE-AUDIT** | `TorchBlock`, `LadderBlock`, `BaseRailBlock`, `CropBlock`, `SugarCaneBlock`, `DoorBlock`, `AbstractBedBlock`, `CactusBlock`, `FarmlandBlock`, `FallingBlock`, `FlintAndSteelItem`, `FireBlock` | Added missing `s.settle().await; s.tick(1).await;` between `use_on(sand)` and `fixture_inventory(gravel)` in `falling_sand_and_gravel_drop_as_items_when_landing_on_torch` to eliminate slot 36 race. |
| `scripts/vanilla_likeness/entities_derive.py` + `entities/generated_mobs.rs` | **APPROVED** | `EntityTypes`, `EntityType`, `DefaultAttributes`, `Attributes`, `data/minecraft/loot_table/entities/*.json` | Faithfully derives `90` summonable `Mob` specs matching `DefaultAttributes` (`93 - 3` non-mob entries). |
| `entities/attributes_matrix.rs` | **CORRECTED -> RE-AUDIT** | Same + `Mob.checkDespawn`, `SulfurCube`, `AbstractCubeMob`, `AbstractHorse`, `Panda`, `ChunkMap` | Separated `"sulfur_cube"` (`4.0` or `8.0` HP = `4 * actualSize` per `SulfurCube.java:86-87,972-974`) from `"slime" | "magma_cube"` (`1/4/16`). |
| `entities/ai_deep.rs` | **APPROVED** | `SwellGoal`, `Creeper`, `Sheep`, `EatBlockGoal`, `AbstractCow`, `Animal`, `RangedBowAttackGoal`, `AbstractCubeMob`, `LivingEntity.pushEntities`, `NameTagItem`, `Mob.checkDespawn` | All metadata indices (`DATA_SWELL_DIR=16`, `DATA_IS_IGNITED=18`, `DATA_WOOL_ID=18`, `DATA_BABY_ID=16`, `ID_SIZE=18`) & thresholds (`>7m` abort, `24` cramming, `>128` despawn) verified. |
| `entities/projectiles_deep.rs` | **CORRECTED -> RE-AUDIT** | `AbstractArrow`, `Snowball`, `ThrownEgg`, `ThrownSplashPotion`, `ThrownEnderpearl`, `FishingHook` | Strengthened `splash_potion_poison_applies_effect_and_water_splash_extinguishes_fire` to assert cow `FLAG_ONFIRE` (`0x01`) is active *before* throwing the water splash potion (eliminates vacuous pass). |
| `world/movement_deep.rs` | **APPROVED** | `Input`, `Player`, `Avatar.POSES`, `HayBlock`, `SlimeBlock`, `HoneyBlock`, `SoulSandBlock`, `Blocks` ice friction, `PowderSnowBlock`, `SweetBerryBushBlock`, `MagmaBlock`, `BubbleColumnBlock`, `Attributes.STEP_HEIGHT`, `ServerGamePacketListenerImpl` | All 26.3 rules (`SlimeBlock.fallOn` no-damage sneak override, `SweetBerryBushBlock` moving exemption, `140/40t` freeze, `STEP_HEIGHT=0.6`) verified. |
| `world/lighting_deep.rs` | **APPROVED** | `Blocks` light levels (`15/14/13/10/7`), `BlockLightEngine`, `SkyLightEngine`, `LightEngine.getOpacity`, `DataLayer` | Emissions, Manhattan detouring, water `max(1, damp)` vs glass sky light, dynamic updates, and roof gradient verified. |
| `world/gamerules_modes.rs` | **APPROVED** | `GameRules` 26.3 keys, `ServerPlayerGameMode`, `GameType`, `ToolMaterial`, `Entity.checkBelowWorld` | Creative/Adventure/Spectator rules and all 10 gamerule IDs & behaviors verified. |
| `world/commands_deep.rs` | **APPROVED** | `WorldCoordinate`, `LocalCoordinates`, `EntitySelectorParser`, `server/commands/**` | Coordinate centering (`~` vs `^`), selectors, and 15 command behaviors verified. |
| `world/persistence_deep.rs` | **APPROVED** | `PlayerDataStorage`, `AbstractFurnaceBlockEntity`, `ChestBlockEntity`, `DoorBlock`, `CropBlock`, lighting | UUID persistence, furnace mid-smelt resume, double chest, and double restart idempotency verified. |
| `protocol/state_transitions.rs` | **APPROVED** | `ServerCommonPacketListenerImpl`, `ServerConfigurationPacketListenerImpl`, `ServerGamePacketListenerImpl`, `PlayerList`, `ServerEntity` | KeepAlive `300t`, `ClientInformation`, `PlayerLoaded`, `BundleDelimiter`, `stateId` increments, and config abort cleanup verified. |
| `scripts/vanilla_likeness/damage_derive.py` + `combat/{generated_damage_types,damage_matrix}.rs` | **APPROVED** | `DamageTypes`, all `51` `damage_type/*.json`, `36` `tags/damage_type/*.json`, `CombatRules`, `MobEffects`, `LivingEntity.hurtServer` | Byte-for-byte generator match confirmed (`51` types, `36` tags); all effect/bypass/i-frame interactions verified. |
| `items/durability_components.rs` | **CORRECTED -> RE-AUDIT** | `LivingEntity.doHurtEquipment`, `ItemStack.applyDamage`, `RepairItemRecipe`, `AnvilMenu`, `GrindstoneMenu`, `StonecutterMenu`, `SmithingMenu`, `BrewingStandBlockEntity` | Switched `armor_wear_scales_and_breaks_at_max_damage` from `netherite_axe` (`1.0 + 9.0 = 10.0` base+mod, `6`/hit) to `diamond_axe` (`1.0 + 8.0 = 9.0` base+mod, `5`/hit -> breaks 55-durability leather helmet on hit `11`). |

## Cycle 3 recovery and independent re-audit, 2026-12-06

These are sampled source reviews. A passing SmolMC run or a source review
alone provides only partial validation. The latest full-run and focused
log paths are recorded in [HANDOFF.md](HANDOFF.md).

| Module | Review and corrections | Remaining work |
| --- | --- | --- |
| `crafting/{book,menus,semantics,wire}.rs` | `ServerRecipeBook` and recipe advancements establish the unlock criteria. Tests now award then revoke before seeding ingredients, and follow the dropped item before asserting pickup. `CampfireBlock` accepts food unlit, so the separate test checks consumption and zero output. Stale-state resync and rename compare complete menu snapshots. `DyedItemColor` has a fixed four-byte RGB codec and an exact preview/taken-stack check. | Recheck recipe permissions and pickup gates. Decode written books, fireworks, banners and base color before asserting exact special-recipe payloads. Mark the packet stream before each furnace withdrawal and assert the final XP total for each one. Test campfire relight and the exact eligible tick count. |
| `world/{world_border,multiplayer_races}.rs` | `Vec2Argument` centers absolute integer command coordinates. Join has its own exact packet assertion. The collision oracle requires a server correction and a peer view. Mining verifies a real crack and its removal, then uses a late STOP on replacement dirt. Observers check both toggle sounds, and chest inventory conservation uses fresh snapshots. | Supply real operator and border setup. Check both client processing orders. Use a fatal fall and observed item positions for death drops, and use exact timeline registry ID, sleep flag and next `24000` marker for sleep quorum. |
| `entities/vehicles_villagers.rs` | `AbstractBoat` has separate paddle flags. `ServerGamePacketListenerImpl` corrects an ordinary minecart's noncontrolling rider. The witness checks all three position axes and the codec consumes three doubles and two floats. | Separate booster and brake tracks with normal rails. Natural spawn tests need positive eligibility and provenance, plus a source-correct cap that accounts for spawnable chunks and cluster overshoot. Zombie conversion needs an observed credited kill on Hard. |
| `entities/fishing.rs` | Separate reviewer confirmed `FishingHook` construction, pairing owner, dry wear branches, and `FishingRodItem` sound behavior. A steep cast probe and main-hand/offhand actions address two missed mutations raised in review. | Ground observation may be transient. Assert wear immediately after seeing the flag. Water, hooked entity/item and owner distance still need coverage. |
| `survival/effects_matrix.rs` | `Player.getDestroySpeed` modifiers and STOP thresholds checked. Early and threshold STOP now use separate worlds. Levitation ascent lasts 110 ticks and leaves the support scan. Peaceful heal packets now check their saturation values. | Use actual difficulty control for Peaceful/Hard. Check Peaceful exhaustion with a positive expenditure control. Add other exact effect-amplifier boundaries. |
| `blocks/hoppers_dispensers.rs` | Review found 13 initial setup failures. Property comparisons and menu and sound observation now distinguish exact states, fresh inventory, and registry vs inline sound. The dispenser and sponge checks allow one broadcast tick. The water case follows the pending middle-cell tick, and the cauldron approach clears the rim. | Validate hopper timing from a destination viewer present before transfer. Use an actual game-rule setup for the disabled water test. Assert the full water-bottle component. |
| `combat/enchantments_totem.rs` | Review found all 14 initial cases stopped at enchant setup or item support. Corrected absorption metadata index, totem effect packet timing, negative-case fixtures, Fire Protection subtraction, and separate Efficiency targets. | Wire-decode enchantment maps, use an authoritative enchant fixture, and verify exact proc/ordinary armor wear and Respiration levels. |
| `harness/{packets.rs,../harness_selftest.rs}` | Added exact `DyedItemColor` and entity particle metadata decoding using the vanilla length and payload codecs. Byte fixtures exercise each adjacent field boundary. | Typed component and metadata support remains partial. Keep decode errors visible and audit each codec before extending it. |

The bundled 26.3 runtime executed `Cycle3ReferenceAudit.java` to verify the
red/blue dye blend (`0xAD5398`) and wire bytes, the neutral sound ordinal and
signed position truncation, and the exact vehicle correction codec. This
check does not exercise the world scenarios end to end.

The baseline fishing offhand case and no-rod control both passed. Removing
offhand from the test server's held-rod predicate in a separate filesystem
copy made the offhand case fail with its control still passing. The source
copy was restored. Antigravity's four additional mutation logs also show a
passing baseline and control, then the mutation being caught and the control
still passing. Their targets were diamond armor, furnace fuel rejection,
oak door toggling, and oak plank results.

## Operator and console gate conversion, 2026-12-06 (Awaiting validation)

This is an authoring change, not an independent review. Originals are in
`target/vl-recovered/backups/pre-operator-gates-20261206/`.

Executed 2026-12-06 on macOS (`operator-gates-world.log`) and on offline
x86_64 Linux. Every converted test stops at the intended gate with the
`MISSING FUNCTIONALITY` operator or console message. There are three
exceptions. `easy_difficulty_starvation_stops_at_ten_health` stops earlier
because no `ChangeDifficulty` arrives on join (an existing join defect). The
water-source case stops at its known precondition. Death-drop conservation
reaches its first gate-free assertion and fails as CMB-10 predicts: the
items-keep policy spawns no drops. The gate predicates are factored into
`operator_gate_reached`, `system_chat_starts_with` and `last_difficulty`, with
synthetic-event self-tests in `harness_selftest.rs` (19/19 pass). Two
isolated mutations were each caught while the controls stayed green:
accepting any permission level, and accepting Commands before the event. The
success branches of `grant_operator`, `console` and `command_feedback` cannot
run until SmolMC exposes an operator or console source.

| Change | Source basis | Review needed |
| --- | --- | --- |
| `harness/mod.rs`: `grant_operator`, `console`, `command_feedback`, `set_difficulty`, `Client::observed_difficulty` | `PlayerList.op` / `sendPlayerPermissionLevel`, `MinecraftServer.createCommandSourceStack`, `CommandSourceStack.sendSuccess` / `sendFailure` / `handleError`, `Commands.finishParsing`, `MinecraftServer.sendDifficultyUpdate` | Confirm the gate order (EntityEvent 28, then Commands) and that the 5-tick bound covers command handling. |
| 56 tests in `world/{commands_deep,world_border,gamerules_modes,multiplayer_races,weather}.rs`, `crafting/{book,wire}.rs`, `combat/enchantments_totem.rs`, `survival/effects_matrix.rs`, `entities/vehicles_villagers.rs`, `blocks/hoppers_dispensers.rs` now use an operator client plus feedback keys | Per-command translation keys in `server/commands/*.java` | Check each feedback key and argument rendering (`commands.gamerule.set[<id>,<value>]` uses `GameRule.id()` = `toShortString`). |
| `commands_deep.rs` give/clear/summon negatives now require `argument.item.id.invalid`, `commands.give.failed.toomanyitems`, `clear.failed.single` and `commands.summon.failed.peaceful` | `ItemParser.java:36-37`, `GiveCommand.java:28,54`, `ClearInventoryCommands.java:24-25,41`, `SummonCommand.java:34` | The earlier `invoke_command(..).is_err()` checks were vacuous. |
| `tp_nearest_player_selector_with_distance_bound` uses `Server::console` | An operator sender would select itself for `@p` | Console position is `atLowerCornerOf(respawn pos)`; confirm `Near` stays within 10 of it. |
| `easy_difficulty_starvation_stops_at_ten_health` checks join-time `ChangeDifficulty(1)` and sends no command | Dedicated default EASY (`DedicatedServerProperties.java:125`); `/difficulty easy` would fail with `commands.difficulty.failure` | None beyond the gate. |
| Water-source conversion takes the operator gate only before its disabled-rule phase | Enabled-rule phase needs no permission | The precondition failure noted in the handoff (middle cell stays air) is still upstream of this. |
| Death-drop conservation uses a shared 28-block fatal fall, asserts drops spawn at `x = z = 0.5`, waits out the 40-tick pickup delay, then visits each observed resting stack | `Inventory.dropAll`, `LivingEntity.createItemStackToDrop:3676-3700` | The old version walked in before the pickup delay ended and expected scattered drops on one cell. Check that 60 ticks is enough for every stack to come to rest. |

## Transport timing, 2026-12-06 (executed)

Shared-harness defect, now fixed. `settle()` treats three quiet 2 ms polls
as quiescence. The harness client never set TCP_NODELAY, unlike a vanilla
client (`network/Connection.java:471`), and the SmolMC server never sets it
either (DEFECTS NET-01). Small packets could therefore wait for a delayed
ACK and arrive after `settle()` returned. They were then stamped with later
ticks, so tick-exact results depended on the host. On Linux, 13 `world::`
tests failed that pass on macOS. For example, a crouch reached the observer
after 5 ticks instead of 3 or fewer. A cycle-count experiment (15 polls of
10 µs: still failing) and a time experiment (3 polls of 10 ms: passing)
showed that real-time transport delay was the cause.

Fix (`harness/mod.rs` `client_socket`, `AckPolicy`): NODELAY on the client
socket, plus TCP_QUICKACK re-armed after every read on Linux. No packets
are added. Linux `world::` then matched the macOS failure set exactly
(41/109) in three consecutive runs. Under parallel load, macOS can show the
same symptom wherever delayed ACKs apply. Recheck the earlier
`drop-run-variance.tsv` instability against a run with this fix.

Offline Linux builds: `scripts/vanilla_likeness/offline_bundle.sh` packs the
sources and the 121 locked crates from `.tools/cargo`.
`offline_setup.sh` vendors them, and `offline_test.sh` runs the suite with
stable Rust 1.97 and `--ignore-rust-version`.

## Test corrections from the Phase 1 triage, 2026-12-06 (Awaiting validation)

| Test | Defect in the test | Correction | Result now |
| --- | --- | --- | --- |
| `world::generation::void_preset_has_all_air_column` -> `void_preset_has_start_platform_and_otherwise_air_column` | Expected an all-air column. Its doc left the start platform as an open question. | `FlatLevelGeneratorPresets.java:90`, `FlatLevelGeneratorSettings.java:145,209`, `the_void.json` step 10, `VoidStartPlatformFeature`: stone at y = -61 within checkerboard radius 16 of (8, 8), cobblestone at (8, -61, 8). | Fails: SmolMC has air at (0, -61, 0) (WLD-10). |
| `world::movement_deep::swimming_enters_one_block_gap_where_standing_and_crouching_collide` | Placed stone in the spawn cell's head space while both players stood there. The refused edit kept `fixture_block` Busy until its retry bound. | Swimmer moves to the pool cell and viewer one block west before the walls are placed. `fixture_block` now explains an exhausted Busy. | Standing and crouching collisions pass; fails at Pose.SWIMMING (behavioral). |
| `world::multiplayer_races::two_players_dying_at_same_cell_and_third_collecting_conserves_all_items` | Message only. | Names the vanilla expectation and CMB-10. | Fails at CMB-10. |

## Unresolved-comment audit and actor-sound audit, 2026-12-06 (Awaiting validation)

Started from the user's list of comments holding unresolved reasoning
(`blocks/redstone.rs` 566-653, `entities/projectiles_deep.rs` 298,
`crafting/semantics.rs` 287), plus a suite-wide scan for similar notes
(`Wait`, `No,`, `?`, `maybe` and similar, in `//` and `///` comments). Each
test was reconstructed from `unz/` before editing. Most of these mechanics are
missing in SmolMC, so the corrected tests stop at fixture setup. Their
expectations are source-traced only; confirming them needs a reference-server
run, which is not built yet.

| Test | Finding (source) | Correction | Current result |
| --- | --- | --- | --- |
| `blocks::redstone::comparator_compare_vs_subtract_modes` | One 10.4-block move: `movedDist` 109 > 100, so `handleMovePlayer` (1270-1300) teleports back and the side lever is out of reach. Click asserted on the actor although `ComparatorBlock.useWithoutItem` (124) passes the player as `except`. Doc said side 12; setup gives 15. Unresolved circuit notes. | Walk in steps of 3 blocks or fewer; observer hears click (vol 0.3, pitch 0.55), actor does not; doc and comments rewritten. The circuit arithmetic was checked and is unchanged. | MISSING (lever) |
| `blocks::redstone::stone_pressure_plate_activates_for_player_and_releases_after_20_ticks` | Accepted release 1..=21 ticks after stepping off, which also passed an instant release. | Exact: powered=false arrives 19 ticks after powered=true (press in `tickConnection` after tick N's chunk broadcast, so sent in N+1; recheck at N+20 in `blockTicks` before the broadcast). | MISSING (plate) |
| `entities::projectiles_deep::arrow_passing_through_lava_...` | Logic sound: lava crossed on tick 2 at y = 65.65, fire flag sent on tick 3 (`ServerEntity.sendChanges` sends dirty data), hit on tick 4. The comments described a sealed basin and a no-op glass placement. | Comments replaced with the geometry and timing; layout unchanged. | MISSING (villager) |
| `entities::projectiles_deep::snowball_deals_three_damage_specifically_to_blaze` (cow control) | Vacuous control: `is_none_or` passed when the snowball missed. A level throw crosses the 1.4-tall cow at its top edge (spawn y 65.52, `computeMargin` 0), so a hit depended on random spread. | Split into `snowball_hit_on_cow_registers_but_deals_zero_damage`, thrown 15 deg down (tick 2 at y = 64.7). Requires a cow `DamageEvent` (`hurtServer` broadcasts it even for 0 damage) and no health loss. | Fails: SmolMC sends HurtAnimation, health 9.99 (DEFECTS SND/ENT note) |
| `crafting::semantics::book_cloning_recipe_increments_generation_and_rejects_tattered_copy` | Named for a generation check that no assertion made. A received `written_book_content` would also have been a harness decode error. | Harness decodes `WrittenBookContent` (`WrittenBookContent.java:48`, `Filterable.java:22-24`, byte self-test). Asserts copy generation 1 with title/author kept, original generation 0. Redundant setup removed. | MISSING (writable_book) |
| `world::lighting_deep::level_15_emitters_...` | Lava case assumed observation before the 30-tick spread without checking it. | Asserts elapsed < 30 ticks from placement. | MISSING (glowstone) |
| `world::persistence::...` (grass break note) | Stale musing only; the mining arithmetic is correct. | Comment states the arithmetic. | unchanged |

Actor-sound audit. `Level.playSound(except = player, ...)` reaches
`PlayerList.broadcast` (670-683), which skips that player; its own client
plays the sound. These calls do so: lever, button press (`click_on`; the
scheduled release passes null), comparator, door, trapdoor, fence gate,
`BlockItem.place`, flint and steel (including `Creeper.mobInteract`), the
`BlockTransformer` hoe/axe/shovel sound, bucket use, and `Player.playSound`
(cow milking, the player's own fall and consume sounds). Ten tests required
such a sound on the acting client. They now require it on an observer within
16 blocks and its absence on the actor: lever, stone and oak button
`click_on`, comparator, oak door, oak trapdoor, hoe till, ground flint and
steel, creeper flint and steel, cow milking. Results now: door, trapdoor and
hoe fail on the actor-exclusion assertion, because SmolMC echoes the sound
(DEFECTS SND-01); these tests previously passed by enforcing the wrong
contract. Cow milking passes; it previously failed falsely. Creeper: the
observer hears nothing. The others stop at MISSING blocks or items.
Observer-based sound tests (`survival/eating.rs`, `survival/fall.rs`,
`world/feedback.rs`, cauldron sounds with `except = null`) already matched.

## Full Linux run with the transport fix, 2026-12-06

`target/vl-recovered/logs/linux-transport-full.log` (failure index
`linux-transport-full-failures.tsv`): 5,723 tests, 1,849 passed, 3,874
failed, 0 ignored, 1,743 s on 2 cores. The binary predates this session's
later test corrections. Compared with `antigravity-resume-rechecked-failures.tsv`
(macOS, 5,714 tests), five tests newly fail and none newly pass:

- Four `protocol::handshake` cases. They were added after that run, and the
  separate handshake log already shows the same failures.
- `blocks::fluids::water_reaches_distance_seven_and_stops_at_level_seven`
  fails deterministically on Linux at a varying distance (4 or 5), class
  ENV. SmolMC retries a fluid batch while the world has a lighting job in
  flight (`replication/fluids.rs`, `WorldError::Busy`). The lighting job runs
  on `spawn_blocking` in real time, and `settle()` cannot see it.
  `light_pending` is private to `worlds.rs`, and tokio's blocking-pool
  metrics are unstable-only. Proposed fix, which needs authorization to
  touch `worlds.rs`: a read-only
  `#[cfg(test)] pub(crate) fn test_light_pending(&self) -> bool`, beside the
  existing `test_game` hook, checked by `settle()` like `pending_commit`
  (BLK-06). SmolMC also delays vanilla's fixed 5-tick water spread whenever
  lighting is slow; that is a separate determinism discrepancy.

## Passing-test audit, 2026-12-06

A passing test is a contract future agents trust. From the full Linux run,
1,852 tests pass, 1,497 of them generated or macro cases. A body scan of the
355 hand-written ones looked for tests with no positive assertion. 51 hits;
most assert through helpers (`expect_slots`, `assert_stack` wrappers) and are
fine. Four had a single negative assertion:

- `entities::ai_deep::skeleton_stops_shooting_when_target_switches_to_creative`:
  proves the shot first with `until`; fine.
- `protocol::join::join_login_is_not_hardcore`: reads a decoded Login field;
  fine.
- `combat::feedback::victim_does_not_receive_own_hurt_sound` and
  `items::hands::drop_does_not_swing_for_self`: correct expectations, but they
  pass trivially if the hit or the drop never happens. Proposed positive
  controls: the victim's health drops and the attacker hears
  `entity.player.hurt` (`Player.playSound` excludes only the victim); the
  item entity spawns and the second player sees the swing. Edited after
  authorization; see "Authorized changes" below.

The door, trapdoor and hoe sound tests were the clearest example of a
passing test enforcing a non-vanilla behavior (SND-01). Mutation runs on the
remaining passing hand-written tests are the next step for this audit.

## Authorized changes: settle hook and two approved contracts, 2026-12-06 (Awaiting validation)

Both changes were authorized by the user on 2026-12-06 22:07.

**`test_light_pending` hook.** `crates/sessions/src/worlds.rs` gains one
`#[cfg(test)] pub(crate) fn test_light_pending(&self) -> bool` beside
`test_game`. It calls `catalog.try_lock()` and reports `true` when
`light_pending` is non-empty or the lock is held, so callers retry. It never
blocks, mutates nothing and does not exist in non-test builds. `settle()`
now also requires it to be false before declaring quiescence. With this,
`blocks::fluids::water_reaches_distance_seven_and_stops_at_level_seven`
passes 3/3 on Linux (previously ENV, failing at distance 4 or 5). The
separate discrepancy remains: SmolMC delays the fixed 5-tick water spread
while lighting is in flight; the harness now waits it out instead of
observing it.

**Approved contracts strengthened.** Each test kept its original negative
requirement and gained positive evidence that the action happened, because
a lone negative assertion passed whenever the action failed entirely (see
"Passing-test audit"). Each body carries a `CORRECTION 2026-12-06` note.

- `combat::feedback::victim_does_not_receive_own_hurt_sound`: also requires
  the victim's health to drop below 20 and the attacker to receive
  `entity.player.hurt`. Source: `LivingEntity.hurtServer` → `playHurtSound`
  (1341, 1557-1558) → `makeSound` (1561-1563) → `Player.playSound` (401-402),
  which passes the player as `except`. It now fails at the sound
  precondition (the attacker hears only `entity.player.attack.strong`), the
  same gap as `victim_hurt_sound_heard_by_attacker` (CMB-08).
- `items::hands::drop_does_not_swing_for_self`: also requires the item
  entity to spawn, slot 36 to hold 9 stone, and a second player to receive
  the dropper's `SwingAnimation`. Source: `LivingEntity.drop` (797-801),
  `swing` (2156-2170). It now fails because no tracker receives the swing,
  the same gap as `drop_swings_arm_for_trackers` (new ITM-07).

Both were passing before the correction only because SmolMC sends neither
packet; the self-exclusion they assert is still satisfied.

## Stock reference infrastructure, 2026-12-06 (Awaiting validation; setup-blocked)

Details are in [REFERENCE.md](REFERENCE.md). Executed evidence:

- `harness::stock::tests::stock_handshake_bytes`,
  `game_time_line_parses` and
  `stock_client_follows_offline_login_and_stamps_stepped_time` pass. The
  last one drives the real `connect_stock`, `configure_client` and `pump`
  against a scripted offline-login peer. Mutation check: forcing `pump` to
  ignore `fixed_tick` makes it fail.
- `reference_server.py smoke` passed against the stand-in `Main` (not
  vanilla). The stand-in Rust console test passed once (62 s, caused by a
  shutdown stall). The fix for the stall is written but **unverified**
  (interrupted before compiling).
- No test has run against the real 26.3 server. The two
  `protocol::stock_reference` tests are setup-blocked and fail with an
  `ENV:` message until `reference_import.sh` has been run.
- Not yet source-checked: the `generator-settings` JSON field names
  against `FlatLevelGeneratorSettings.CODEC`.

## Session end, 2026-12-06 22:35

No item from this session is independently validated. Every test change
listed in HANDOFF's FINAL CHECKPOINT is Awaiting validation. A reviewer
should start with the two user-authorized contract corrections and the
`worlds.rs` hook, then the operator gate conversion. The current tree has
not had a full-suite run. The one started with the light hook was stopped at
3,358/5,725; its partial log is unanalyzed
(`target/vl-recovered/logs/linux-full-lightpending-PARTIAL.log.gz`).

## Continuation session, 2026-12-06 22:36–23:02 (Awaiting validation)

Executed on macOS arm64 with native OpenJDK 25.0.5 (`/opt/homebrew/opt/openjdk@25`):

1. **Transport recheck & baseline full run on macOS:**
   - `macos-recheck-world.log` / `macos-recheck-world-failures.tsv`: `41 passed; 109 failed; 0 ignored` in 6.65 s. Diff vs `operator-gates-world-failures.tsv` (and Linux 41/109) is an exact 1-to-1 match (only the renamed `void_preset_has_all_air_column` -> `void_preset_has_start_platform_and_otherwise_air_column`).
   - `macos-full-current.log` / `macos-full-current-failures.tsv`: `1,852 passed; 3,876 failed; 3 ignored` in 153.70 s (zero timeouts, zero deadlock guards). Compared with `linux-transport-full-failures.tsv` (`1,849 / 3,874`), every delta is accounted for: 3 fluid tests fixed by `test_light_pending()`, cow milking fixed by actor-sound audit, 3 SND-01 exclusions + 2 authorized strengthened contracts + 1 split snowball test newly failing, 1 void-preset rename, +3 stock self-tests passing, +3 ignored stock tests.
2. **Stock 26.3 reference environment imported and live-verified ([REFERENCE.md](REFERENCE.md)):**
   - Verified `FlatLevelGeneratorSettings.CODEC` and `FlatLayerInfo.CODEC` in `unz/` (`layers`, `biome`, `lakes`, `features`, `structure_overrides`; `FlatLevelSource.buildTerrain` starts at `min_y = -64`).
   - Caught `DedicatedServerProperties.java:174`: `white-list` defaults to `true` in 26.3; added `"white-list": "false"` to `reference_server.py`.
   - Added macOS JDK 25 / `VL_JAVA` support to `reference_server.py`, `standin/dry_run.sh`, and `harness/stock.rs::unavailable()`.
   - Ran `reference_import.sh` (copied 82 files into `.tools/mc-26.3/`).
   - Verified `standin/dry_run.sh`: passed in **6.05 s** (Rust test 2.33 s, confirming the `Stock::drop` stdin-close fix resolved the 60 s shutdown stall).
   - Ran `reference_server.py smoke` against live vanilla 26.3: passed in 8 s (0.267 s startup, zero generator warnings).
   - Added `Stock` console-fixture helpers (`setblock`, `fill`, `give`, `clear`, `tp`, `gamemode`, `summon`, `difficulty`, `time_set`, `step_bulk`) and expanded `protocol/stock_reference.rs` to **5 live 26.3 differential tests — 5/5 passed in 71.03 s**:
     - `stock_backend_joins_freezes_and_steps_exactly`
     - `stock_join_sequence_matches_protocol_join_expectations` (14 join assertions)
     - `stock_redstone_timing_and_sound_exclusion_match_expectations` (lever, comparator, stone button 20 t + sounds, stone pressure plate exact 19 t delta, powered-rail 8-block propagation)
     - `stock_actor_sounds_strengthened_contracts_and_snowball_match_expectations` (door/trapdoor/hoe SND-01, CMB-08 hurt sound, ITM-07 drop swing, ENT-08 0-damage snowball on cow)
     - `stock_containers_fluids_and_fishing_match_expectations` (concurrent shared chest, water 5 t spread, fishing bobber grounded retrieval wear = 2)
   - **Discrepancies caught by live stock 26.3**:
     - `LeverBlock.useWithoutItem` (`LeverBlock.java:71`) passes `(Player) null` to `pull()`, so BOTH actor and observer hear `block.lever.click`. Corrected `blocks::redstone::lever_toggles_with_sound_and_strongly_powers_attached_block` (Candidate). Re-verified all 9 other actor-sound sites in `unz/`.
     - `ServerPlayer.drop` (`ServerPlayer.java:2261-2263`) calls `setRemoteSlot()`, suppressing `ContainerSlot` back to the dropper; `items::hands::drop_does_not_swing_for_self` (approved contract, strengthened 22:07) needs `refresh(&s, &a).await;` before asserting `slot36.count == 9` on vanilla. Flagged for user authorization (not silently edited).
     - `FishingHook.onGround()` oscillates `true/false` every tick on dry ground (`FishingHook.java:242-251` + `Entity.java:832-835`) while `EntityTypes.FISHING_BOBBER` syncs every 5 ticks; confirmed `entities/fishing.rs` is race-free under virtual-clock `until`+`settle`.
3. **Passing-test mutation audit (8/8 killed in an isolated APFS copy, removed after run):**
   - `mut-audit-20261206-fluids-delay.log` (`fluids.rs:65` `250ms -> 200ms`): killed `water_bucket_source_spreads_sideways_after_five_ticks`, control `lava_bucket_spreads_sideways_after_thirty_ticks_in_overworld` passed.
   - `mut-audit-20261206-armor-toughness.log` (`inventory.rs:535` `toughness / 4. -> / 8.`): killed `piece_diamond_chestplate`, control `piece_iron_chestplate` passed.
   - `mut-audit-20261206-shield-cooldown.log` (`combat.rs:218` `100 -> 60`): killed `axe_disables_shield_for_100_ticks`, control `shield_blocks_frontal_hit_after_delay` passed.
   - `mut-audit-20261206-regen-interval.log` (`effects.rs:122` `50 -> 25`): killed `regeneration_0_duration_199_first_heal_at_50`, control `poison_every_tick_is_limited_by_damage_cooldown` passed.
   - `mut-audit-20261206-click-right-ceil.log` (`inventory.rs:522` `div_ceil(2) -> / 2`): killed `pickup_right_takes_half_rounded_up_odd`, control `pickup_right_takes_half_even` passed.
   - `mut-audit-20261206-sweep-scale.log` (`combat.rs:1111` `scale -> scale * 2.0`): killed `sweep_damages_bystander_one_point`, control `no_sweep_with_axe` passed.
   - `mut-audit-20261206-crit-sprint-guard.log` (`gameplay.rs:885` bypass `pose.sprinting` in `classify`): killed `no_crit_while_sprinting`, control `crit_diamond_sword` passed. (Note: mutating the redundant `!pose.sprinting` in `can_crit` was an equivalent mutant because `classify` checks `pose.sprinting` first.)
   - `mut-audit-20261206-crit-multiplier.log` (`combat.rs:3098` `1.5 -> 1.25`): killed `crit_diamond_sword`, control `combat::weapons::diamond_sword` passed.
4. **Coverage & codec additions (Awaiting validation):**
   - Added 9 vanilla 26.3 stack component `STREAM_CODEC` decoders to `harness/packets.rs` (`enchantments`, `stored_enchantments`, `writable_book_content`, `firework_explosion`, `fireworks`, `banner_patterns`, `trim`, `custom_data`, `container`, `bundle_contents` + `ItemStackTemplate`) with `harness_reads_extended_stack_component_codecs` self-test.
   - Added `blocks::redstone::powered_rail_propagates_8_blocks_and_stops_at_9` (stock-verified) and fixed Track B in `entities::vehicles_villagers::powered_rail_propels_and_unpowered_rail_brakes_minecart` to use a legal `rail` separator at `x=4`.
   - Strengthened `entities::vehicles_villagers::natural_spawner_respects_24_block_player_exclusion_zone` with a positive provenance control (`>= 1` dark-night hostile beyond 24 blocks).
   - Added `blocks::fluids::water_spreads_one_level_every_five_ticks_through_distance_seven` (passes on SmolMC under `settle()`).
5. **Final full suite on macOS (`macos-full-final.log` / `macos-full-final-failures.tsv`):**
   - `1,854 passed; 3,877 failed; 6 ignored; finished in 153.92 s` (5,737 total; zero timeouts, zero deadlock guards).
   - Delta vs `macos-full-current.log` (`1,852 / 3,876 / 3`): `+2` passing (`harness_reads_extended_stack_component_codecs`, `water_spreads_one_level_every_five_ticks_through_distance_seven`), `+1` failing (`powered_rail_propagates_8_blocks_and_stops_at_9`, MISSING), `+3` ignored live 26.3 differential tests (all `5/5` stock + `1/1` stand-in pass with `--ignored`). Zero unexpected flips.

## 2026-12-07 UTC offline recovery (execution and static audit; not independent approval)

The newly executed 7103-test baseline and stock group results are recorded in
HANDOFF and `target/vl-recovered/logs/chatgpt-offline/`. Exact pinned Rust 1.99.1,
JDK 25 and verified stock 26.3 were available. Harness 29 pass / 1 ignored;
stock_reference 3/5; differential stock 12/13. Neither full execution nor
stock confirmation confers independent approval.

The historical mutation-control claim for `crit-multiplier` above is corrected:
the archived log's control selected **zero** tests, not one passing test.
Seven of eight target-killing historical logs show a real passing control;
all eight show target failures, but the archived logs do not independently
establish mutation source diff or original passing state. Two other historical
mutants were not killed. Fresh isolated repeat: original expanded-tree target and exact noncritical
sword damage control passed 1/1 each; multiplier 1.5 -> 1.25 mutation killed
target (health 11.25 vs 9.5), unaffected control passed 1/1. Diff and hashes
prove isolated production change and original unchanged. First compile OOM
while Java active; sequential retry passed. Not independent approval.

The three previously authorized revisions (hands slot refresh, cramming and
pearl strict damage-type lookups) are present and **Awaiting validation**. Their
isolated runs failed at observer swing, missing cramming damage event, and
missing typed pearl damage event, respectively. No other approved contracts
were changed. The new `protocol/air_effects.rs` ten registered cases are
**Awaiting validation**. Five SmolMC cases fail the air metadata cadence
precondition, so downstream mechanics are not yet observed. Stock freeze
steps are not player ticks; the source-grounded ordered metadata approach
passed all five stock tests in 223.05 s but needs an independent audit. No
independent reviewer was available here.

## Continuation candidates, 2026-12-07 (batches 1–7)

All new and revised continuation candidates remain **Awaiting independent validation**.
No independent reviewer was available. Compilation, live stock confirmation,
source inspection by the author and mutation detection are distinct evidence,
not independent approval. See continuation ledger and raw logs for individual
results and execution history. The inventory drag isolated floor-to-ceiling
mutation was detected by the exact left-drag case with original and mutated
right-drag controls passing. Original production hashes unchanged.

| Candidate module | Stock evidence | Remaining validation |
|---|---|---|
| cake_matrix | no stock representative yet | fixture support, stock verification |
| drag_boundaries | 3/3 | independent review and more mutations |
| score_arithmetic | 28 scenarios in one passing group | independent review; op fixture |
| transform_matrix | 4/4 | remaining rows, exact source mapping, mutations |
| soil_transform | 2/2 | remaining rows; gate checks |
| stock_diagnostics | 3/3 | timing and fixture hypotheses; inherited contracts unchanged |
| candle_matrix | 4/4 | remaining rows; fixture and component support |
| pickup_boundaries | 4/4 | mutation and independent review |
| animal_food_matrix | 4/4 across corrected runs | independent review, fixture support |
| snow_layers | 5/5 | remaining rows; negative support controls |
| statistics | 3/3 | independent decoder audit; request response |
| cauldron_matrix | 6/6 | remaining rows; component/fixture support |
| equip_use_matrix | pending batch 7 | exact components, all branch expectations |

Inherited plate/fishing exact reruns pass, observer exact rerun fails. Do not
change approved contracts without authorization. Earlier failures remain in
execution history even if a later run passed.

Batch 7 update: equipment stock 10/10 including exact witness replication. All candidates remain Awaiting independent validation. Batch 8 note instruments and inherited-setup observer probe authored, compile pending.

Batch 8/9: note 544 fixture blocked; initial stock 1/4 sound-name issue corrected; re-verification in progress. Shield matrix 10/18 target pass, 8 lost tracking after verified active use; refined health check awaiting rebuild. XP 27 cases authored not compiled. Generators reproduced byte-identical rows.

## Continuation batches 12–16 (2026-12-07)

All added contracts Awaiting independent validation. Targeted stock reps:
4 pot, 6 table, 4 sheep dye, 6 creative slot, 3 spyglass, 2 sheep reject,
7 compost, 3 waterlog passed (35 total). Static row audits independent of
original generator code are author-side cross-checks, not independent
review. Isolated shared `inventory::pickup_all` full-pass removal killed by
exact table two-pass target, with exact under-capacity control green in both
original and mutant. Logs and source hashes `table-*`. No claim of negative
validation for every row. New batch17 candidate building. Latest complete
full-suite remains older than these targeted runs.

Batch17: isolated registration-only test shard compiled twice. Initial
26 main ping failures retained; revised 18/26 main pass, 4/5 stock pass
(count100 survival fails twice, unresolved). No full integration claim,
no independent review. Source-derived bounds retained; no approved edits.

## PvP continuation batches 18–27
All newly authored cases remain Awaiting independent validation. See newest HANDOFF checkpoint and actual named ledgers under logs/chatgpt-pvp. Isolated resistance mutation killed by exact layer_iron_res_1, exact layer_iron_res_0 control green; four baseline/mutant exact runs each selected one test. Independent-of-generator data cross-checks are not reviewer approval. Initial new candidate pumpkin sound lookup and spear player override errors documented and corrected only in the new unapproved candidates. Stock results do not approve other matrix rows. Full combat shard executed; no whole-tree integration claim.

## Native PvP validation, 2026-12-07

- The unsharded native combat baseline and the later integrated combat
  snapshot report identical outcomes for every inherited case. See
  `target/vl-recovered/logs/codex-pvp/combat-baseline-changes.tsv`.
- Live reference validation exercised actual collisions and contact gates.
  Stock failed the first shared ten-tick crossbow probe because freezing
  world time still ticks players. Charge onset now has a virtual-clock
  probe. Stock Multishot identified a component error. The vanilla
  `DataComponentType` fallback encodes `intangible_projectile` using
  `Unit.CODEC` as an empty NBT map. The corrected decoder also exercises
  a subsequent potion component and adjacent empty stack.
- Riptide checks observable spin updates before deliberate contact, with
  the witness initially farther away and no extra settle delay ahead of
  the stock capture. The two initial wet failures remain in the log.
- The isolated 10-to-9 tick mutant was caught by `equal_hit_inside_window_rejected`.
  `equal_hit_after_window_applies` is the unchanged control. Both exact
  baselines passed and both source copies were checked against the original.
- The bundled reference verified the specific combat statistics registry
  IDs and the spear damage window calculation. This is separate from the
  full gameplay witnesses and from independent reviewer approval.

## Entities ENT-batch validation and corrections, 2026-12-10 (re-audit round)

Fresh non-author `vl-validator` session (source-only, no cargo) audited the
four recovered ENT-batch files (`fishing_deep.rs`, `lifecycle_deep.rs`,
`loot_xp_matrix.rs`, `projectile_matrix.rs`, 37 tests) against `unz/` with
expectations reconstructed before reading any author claim. Full report:
the local entities validation ledger (`VALIDATION_ENT_BATCH.md`) (saved verbatim, with a
coordinator addendum).

- `lifecycle_deep.rs` 8/8 and `loot_xp_matrix.rs` 16/16: source-ACCEPTED.
  Every SmolMC failure is an honest setup mask (summon NBT ignored, MobKind
  limited to six species, no XP orbs, no fall damage, no breeding). Stock and
  mutation gates remain pending; the batch has no embedded stock witnesses
  (follow-up task queued).
- Two CRITICAL REJECTs, both re-verified by the coordinator directly in
  `unz/` before acting, both corrected and re-audited by the same validator
  session (verdict ACCEPT for both corrections; files downgraded from REJECT
  to NEEDS-EVIDENCE pending execution):
  1. `fishing_deep.rs` T1 expected a dry-ground bobber to be discarded at
     1200 life ticks. Vanilla never discards it: the life check reads
     `onGround` before `move()` (`FishingHook.java:164-172,246`), and the
     authoritative zero-delta move clears `onGround` every other tick
     (`Entity.java:826-836,730-734,3968-3982`), so `life` oscillates in
     {0,1}. Corroborated by the live-stock observation in REFERENCE.md
     finding #3. Corrected to `bobber_on_dry_ground_is_never_discarded_by_the_1200_life_rule`
     (persistence over a cast-to-rest+1300 scan window). Validator ruling:
     no embedded stock witness required (observed reference behavior plus
     source-level implication; a direct port is a future upgrade, not a
     gate-3 blocker). On current SmolMC the corrected test FAILS by design
     (monotonic counter removes at cast+1200 — a DISCREPANCY report).
  2. `projectile_matrix.rs` melee test asserted attacks on an embedded plain
     arrow are silently ignored and the client stays healthy. Vanilla
     disconnects: `handleAttack` breaks out of the attack block for a
     non-`redirectable_projectile` arrow and falls through to
     `disconnect(multiplayer.disconnect.invalid_entity_attacked)`
     (`ServerGamePacketListenerImpl.java:2091-2119`; the tag lists only
     fireball/wind_charge/breeze_wind_charge), matching the established
     dual-backend contract `combat/edge_melee_validation.rs::arrow_target`.
     The old SmolMC "ok" was a false pass fossilizing the documented
     CMB-27/CMB-edge_melee-11 bug. Corrected to
     `melee_attack_on_embedded_arrow_disconnects_with_invalid_entity_attacked`
     (protocol_edge disconnect-event pattern; no assert_healthy). On current
     SmolMC it FAILS by design until production disconnects like vanilla.
- `edge_drops_support.rs::is_noise` advancement-toast filter (found by the
  2026-12-10 stock closeout rerun, 77/82): re-audited ACCEPT — it cannot
  mask a command failure (no reply still times out loudly) nor accept a
  wrong reply (the exact `translate_key` assert is untouched; `commands.*`
  and `chat.type.advancement.*` namespaces are disjoint).
- The validator confirmed three REAL SmolMC discrepancies the candidate tests
  detect: arrow water inertia (0.99 air drag applied inside water for
  consecutive ticks), embedded-arrow pickup lockout ≥1 tick past vanilla's
  worst case (embed+10 vs embed+9 bound), and missing lava↔arrow ignition.
  It also root-caused the bite-window blocker: SmolMC rests the bobber ~0.15
  above the 8/9 water surface so `blockPosition()` is air and vanilla
  `isInWater` is false.
- Remaining LOW items after the re-audit: the two unused-variable warnings
  are fixed; the EXPECT/LIMITS wording corrections are applied.

### Gate-2 execution verification, 2026-12-10 (job done 09:39; validator addendum E1/E2)

The corrections verification job (the local verification logs (`ent_verify_*.log`),
`--test-threads=1`) confirms the re-audit predictions exactly, and the fresh
validator re-confirmed (addendum E1/E2, saved verbatim at
the local entities validation ledger (`VALIDATION_ENT_BATCH.md`)) that **nothing changes the
verdicts**:

- `fishing_deep` 1/4: the corrected T1
  `bobber_on_dry_ground_is_never_discarded_by_the_1200_life_rule` FAILS with
  the predicted signature ("rest tick 23, RemoveEntities arrived at
  Some(1201), tracked=false" — SmolMC's monotonic counter vs vanilla's {0,1}
  `life` oscillation). Designed discrepancy report, not a regression; T4
  green, T2/T3 unchanged (bite-gap).
- `loot_xp_matrix` 7/16 and `projectile_matrix` 4/9 match the area docs; the
  corrected melee test
  `melee_attack_on_embedded_arrow_disconnects_with_invalid_entity_attacked`
  is correctly RED (F-2 false pass resolved).
- Control: the established
  `combat::edge_melee_validation::attacking_stuck_arrow_disconnects`
  (`arrow_target` contract) is red at the same disconnect assertion —
  independent confirmation the corrected test aligns with the suite. Its
  stock wrapper is `#[ignore]`d (scaffolded, not run by default) — see the
  E3 ranking item 2.
- `edge_drops` stock closeout does NOT touch the ENT verdicts: the
  `mining()` XP-delta measurement fix (`41ea2b2`) is edge_drops-only
  (zero `mining|sculk` matches across the four ENT files). With it,
  `edge_drops` is fully stock-verified **82/82 witnesses green** (rerun2 81
  + the fixed sculk witness re-verified 9/9 rc=0).

Gate-3 (stock witnesses) and gate-4 (mutation) remain pending. The validator
ranked them (addendum E3/E4): E3 is a 4-tier stock-witness priority list
starting with the two differential pairs (fishing T1, melee disconnect) and
E4 gives mutation kill-proofs + 7 deliberate targets. The ENT-batch
stock-witness authoring pass will launch from the E3 ranking when a child
slot frees.

Nothing in this section is Approved contract: the corrected tests are
"CORRECTED -> re-audited" (source gate 1) and gate-2 is now execution-verified,
but gates 3-4 (stock differential witnesses + mutation) are still open.
