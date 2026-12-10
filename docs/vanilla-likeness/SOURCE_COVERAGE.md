# Vanilla 26.3 Source-Level Behavioral Coverage Inventory (`SOURCE_COVERAGE.md`)

**Target**: Vanilla Minecraft `26.3` (`protocol 777`) from `unz/net/minecraft/**` (server + common Java) and `unz/data/minecraft/**` (datapack registries/recipes/loot/tags/worldgen) vs. `crates/sessions/src/vanilla_likeness/**`.

The validation ledger records the versions reviewed in Waves A and B and the sampled Cycle 3 reviews. Changed cases and unsampled branches still need independent review. See [VALIDATION.md](VALIDATION.md).

## Executive Summary: Data & Registry Footprint

| Vanilla Data/Protocol Surface (`unz/` + `generated/ids.rs`) | Total in Vanilla 26.3 | Covered by `vanilla_likeness` | Key Uncovered Surface |
| --- | ---: | --- | --- |
| Protocol packets (`network/protocol/**`) | `278` classes (`1` handshake SB, `4` status, `11` login, `31` config, `213` play CB/SB; `generated/ids.rs`: `144` play CB, `69` play SB) | `~53` `Cb` decoders + `~30` `out::` SB encoders + raw TCP login/config probes | Handshake/Status/Transfer, encryption/auth, cookies, resource packs, code of conduct, signed chat, bundles, dialog/waypoints, vehicle steering, sign/book/command-block/jigsaw UIs |
| Blocks (`world/level/block/**`) | `335` block classes (`1,286` `BLOCKS`) | `86` mining facts / `626` mining rows; `605` deterministic loot tables; directional/pillar/slab/stair/trapdoor/torch/door/gravity/fluid/fire/crop/core redstone | Sensor and crafter behaviors, portals, sculk, copper oxidation, bells, respawn anchors, entity-overlap placement, and unaudited transfer branches |
| Block Entities (`block/entity/**`) | `74` classes (`49` `BLOCK_ENTITY_TYPES`) | Chest, Double Chest, Furnace, Blast Furnace, Smoker, Brewing Stand, initial Hopper / Dispenser / Dropper / Campfire cases | Beacon, Conduit, Crafter, Shulker Box, Barrel, Ender Chest, Sign/Hanging Sign, Banner, Jukebox, Lectern, Decorated Pot, Spawner, Trial Spawner, Vault, Sculk, Beehive, Brushable, Bell, Command/Structure/Jigsaw |
| Recipes (`data/minecraft/recipe/*.json`) | `1,763` JSONs (`22` serializers: `1,723` non-special + `40` special/other) | `2,125` crafting cases + `383` smelting/fuel cases (`generated_recipes.rs`), plus special-recipe, campfire, recipe-book, menu, and wire probes in `crafting/{book,menus,semantics,wire}.rs` | Missing special-recipe branches and recipe families beyond the tested campfire inputs, equipment trimming, complete component assertions and recipe-book transitions |
| Items & Components (`world/item/**`) | `1,658` `ITEMS`, `122` `DATA_COMPONENT_TYPES` | Tools/armor, buckets, food, bow, throwables, potions, `damage`/`custom_name`/`repair_cost`/`dyed_color` | Remaining component codecs such as `enchantments`, `stored_enchantments`, `trim`, `banner_patterns`, `container`, `bundle_contents`, `writable_book_content`, elytra, trident, mace smash, crossbow, spyglass, brush |
| Entities & AI (`world/entity/**`) | `161` `ENTITY_TYPES`, `90` summonable mobs (`Mob` subclasses in `DefaultAttributes`), `63` `ai/goal`, `106` `ai/behavior` | `90`-mob pairing/health/lava-immunity/peaceful matrix; deep AI for Creeper, Zombie, Skeleton, Cow, Sheep, Slime; `8` projectiles; **Entities E2E expansion (2026-12-10, in progress)**: item entities/XP orbs end to end, summon/spawner/despawn/persistence rules, non-player physics/hazards, replication wire format, bite/growth/loot/XP matrices, targeting ranges — see `SOURCE_COVERAGE.md` §4 and `scratchpad/entities/SCOUT_INVENTORY.md` | Villagers/trading (`MerchantMenu`), Raids/Illagers, Bosses, entity save/load persistence, remaining projectile families, fishing-loot invariants, conversion copy rules + cure, taming beyond wolf, `NaturalSpawner` positive paths/caps (Vehicles + per-type sync matrices in authoring: `edge_ride`, `edge_sync2`) |
| Damage & Effects (`damagesource/**`, `effect/**`) | `51` `damage_type` JSONs, `40` `MOB_EFFECTS` | `51` registry/tag sync + `~18` behavioral damage types; `37` `UpdateMobEffect` sync + `~14` gameplay effects | `~33` behavioral damage types (`cactus`, `anvil`, `lightning_bolt`, `sonic_boom`, `thorns`, `fly_into_wall`, `outside_border`, etc.); `~26` gameplay effect mechanics (Haste/MiningFatigue mining speed, Speed/Slowness travel, Conduit, Omen, Trial effects) |
| Commands (`server/commands/**`) | `102` command classes, `62` arg types | `15` commands exercised (`list`, `time`, `weather`, `gamemode`, `tp`, `kill`, `give`, `clear`, `effect`, `setblock`, `fill`, `summon`, `xp`, `difficulty`, `spawnpoint`, `msg`) | `~87` commands (`execute`, `function`, `scoreboard`, `bossbar`, `title`, `team`, `tag`, `data`, `loot`, `item`, `clone`, `forceload`, `worldborder`, `gamerule`, `tick`, `schedule`, `advancement`, `recipe`, `enchant`, `attribute`, `particle`, `playsound`, `ban`/`op`/`kick`, etc.) |
| Worldgen & Dimensions | `1,144` worldgen JSONs, `4` `dimension_type`s, `1,511` structures | `flat`, `void`, `islands` presets + plains biome check | `NoiseBasedChunkGenerator`, Overworld/Nether/End biomes/caves/structures, Nether/End portals, `WorldBorder`, continuous weather cycles, full `.mca`/entity persistence |

---

## Subsystem Class/Branch Mapping & Priority Gaps

### 1. Networking & Protocol (`server/players/PlayerList.java`, `Server{Handshake,Login,Configuration,Common,Game}PacketListenerImpl.java`)
- **Covered**: `Hello` -> `Compression` -> `Finished` -> Config (`KeepAlive`, `Finish`, `onDisconnect` cleanup); `Play` join sequence (`29` tests in `protocol/join.rs`), keep-alive `15s` cadence/rejection/timeout (`world/session.rs`), `PingRequest`->`PongResponse`, `ClientInformation` view distance, `PlayerLoaded` gate & `60t` timeout, malformed packet / `§` / UTF-8 disconnects, `PlayerInfoUpdate`-before-`AddEntity`, `BundleDelimiter`, `stateId` increments (`protocol/state_transitions.rs`).
- **Untested / Shallow**: `ServerHandshakePacketListenerImpl` (`STATUS`/`TRANSFER`/version mismatch), Mojang online encryption (`ServerboundKeyPacket`), slow-login `600t` kick, Login duplicate-UUID kick, `ServerResourcePackConfigurationTask`, `ServerCodeOfConductConfigurationTask`, Play-to-Config reconfiguration, signed chat chain & chat spam throttler, server `TickingState`/step, `ClientboundTransferPacket`/`Cookie*Packet`.

### 2. World, Chunks, Lighting, Generation, Saving, Weather (`ServerLevel.java`, `ChunkMap.java`, `PlayerChunkSender.java`, `BlockLightEngine`/`SkyLightEngine`, `FlatLevelSource`, `GameRules`, `WorldBorder`)
- **Covered**: Initial 9-chunk batch sort & 10-slot ack quota (`world/chunks.rs`), `LevelChunkSection` counts & biome palette (`world/chunk_data.rs`), lvl 15/14/13/10/7 emission + Manhattan detour + water/glass opacity + cross-chunk light + 5×5 roof sky light + dynamic updates (`world/lighting_deep.rs`), `flat`/`void`/`islands` presets (`world/generation.rs`), block/time/inventory/vitals/effects/double-chest/furnace/door/crop/torch/fluid persistence + double-restart idempotency (`world/persistence.rs`, `world/persistence_deep.rs`), `weather` spawn/non-op/op (`world/weather.rs`), `10` core `GameRules` (`world/gamerules_modes.rs`).
- **Untested / Shallow**: privileged `WorldBorder` tests depend on a valid Game Master and border setup. Further coverage includes full `NoiseBasedChunkGenerator` & Nether/End portals, `SkyLight` vertical drop down deep shafts, natural timed weather transitions + thunder/lightning + snow accumulation, entity/scheduled-tick persistence across restart, `~49` remaining `GameRules`.

### 3. Blocks, Fluids, Redstone, Fire, Farming (`ServerPlayerGameMode`, `335` blocks, `*Fluid`, `PistonBaseBlock`)
- **Covered**: `86` block mining facts / `1,212` boundary tests + `605` deterministic loot tables (`blocks/mining_matrix.rs`, `blocks/drops.rs`), `placement_derive.py` (`61` pillars, `101` slabs, `97` stairs, `22` trapdoors, `15` directional specs in `blocks/placement_matrix.rs`), oak door & farming/bonemeal (`blocks/doors_farming.rs`), redstone wire/lever/buttons/plates/torch+burnout/repeater+lock/comparator/lamp/pistons+12-push+immovable/iron door/TNT (`blocks/redstone.rs`), support cascades, cactus, farmland trample/hydrate, sand-on-torch drops, fire/netherrack/extinguish (`blocks/fire_neighbors.rs`), `WaterFluid` `5t`/`dropOff=1`, `LavaFluid` `30t`/`dropOff=2`, item push, obsidian/cobble cooling (`blocks/fluids.rs`).
- **Untested / Shallow**: `Observer`, `Dispenser`/`Dropper`, `Hopper` (`8t` cooldown + pull/push/lock), `Crafter`, `Comparator` container reading, `DaylightDetector`, `TargetBlock`, `CopperBulb`, `Cauldron`, `Sponge`, 2×2 `WATER_SOURCE_CONVERSION`, Nether fast lava (`10t`), `Fortune`/`SilkTouch` drop matrices, entity-blocking placement checks.

### 4. Entities, AI, Spawning, Projectiles (`EntityType`, `Mob`, `LivingEntity`, `ai/goal/**`, `projectile/**`)
- **Covered**: `entities_derive.py` (`90` summonable mobs in `entities/attributes_matrix.rs` + peaceful despawn, fire-immune lava test, tracking range), death `EntityEvent(3)`/`(60)`/`20t` removal, midair fall, loot bounds (`entities/lifecycle.rs`), creeper swell/abort/flint ignite, sunburn, zombie melee+wall nav, skeleton bow+creative/wall stop, cow milk/breed/baby/XP/cooldown, sheep shear/grazing `Event(10)`, slime split, cramming `24`, `name_tag` >128 despawn (`entities/ai.rs`, `entities/ai_deep.rs`), arrow crit/embed/pickup/creative/lava-fire, snowball-blaze, egg hatch, splash potions, pearl edges, fishing hook pull/wear (`entities/projectiles.rs`, `entities/projectiles_deep.rs`), `xp.rs`.
- **Entities E2E expansion (2026-12-10, in progress)**: the recovered wave-1 batches cover item entities/XP orbs end to end (`edge_drops_*`: pickup delay/area/owner/merge/despawn/fire/cactus/TNT/gravity/water/friction, orb pickup/levels/count/despawn/follow/merge, furnace/smelting/breeding/mining XP sources), creation/persistence/removal (`edge_spawn_*`: summon feedback/bounds/peaceful/categories, flag+equipment+variant NBT, spawn eggs, spawner timing/range/caps, instant/random despawn, peaceful removal, natural-spawn negatives, kill/ids, cramming), non-player physics/hazards (`edge_phys_*`: living/item gravity+drag, fall damage, slow falling, tracker update intervals, knockback resistance, move-vs-sync-vs-teleport, fire/water/lava/drowning/powder-snow/suffocation/void, sun burning with helmets, cramming rules, falling blocks, anvil damage, TNT fuse/motion/physics), the replication wire format (`edge_sync_*`: AddEntity data per kind, velocity/rotation quantisation, pairing defaults, NBT base fields, data-merge deltas, glowing/invisibility, per-type accessors, equipment batching, move/teleport selection, death/removal events, taming events, SetPassengers, SetEntityLink), plus `fishing_deep` (bite window, retrieve loot/orb, 32-block discard, dry-ground persistence), `lifecycle_deep` (growth, feeding, age lock, despawn invariants, orb lifetime, damage cooldown, burn ticks), `loot_xp_matrix` (9-species loot matrices, gated pools, XP orb splits, equipment bonus, baby/environmental gates) and `projectile_matrix` (embedded-arrow despawn/shake lockout, throwable flight recurrence, water inertia, burning-arrow extinguish, XP-bottle gravity, arrow-melee disconnect contract). Wave 2 in authoring: `edge_ai` (targeting ranges, hurt-by anger vs invisibility, nearest-target selection, head-yaw tracking, swell LOS, panic/tempt for pig/sheep/cow), `edge_breed` (love mode/breeding/cooldown, growth acceleration/age lock, taming, transformations, interact), `edge_ride` (boats/minecarts/rails, stock-first). Wave 3 launched: `edge_sync2` (per-type cadence/tracking/metadata/attribute matrices). Full inventory and ranking: `scratchpad/entities/SCOUT_INVENTORY.md`; validation state: `docs/vanilla-likeness/VALIDATION.md` + `scratchpad/entities/VALIDATION_ENT_BATCH.md`.
- **Untested / Shallow (post-inventory)**: entity save/load persistence across restart (SmolMC persists items + level rules only — `edge_persist_*` planned P1), `Villager` / `MerchantMenu` trades, `Raid`/`Illagers` progression + bossbar, `Bosses` (`EnderDragon`, `WitherBoss`), `NaturalSpawner` positive paths & per-category/per-section caps & `SpawnPlacements` rule matrix, remaining projectile families (XP-bottle shatter→orbs, lingering→AreaEffectCloud, spectral/trident/crossbow arrows, wind charge, firework, shulker bullet, llama spit, eye of ender, `ProjectileDeflection`), `fishing.json` loot invariants + Lure/Luck bounds, loot-table generator over the remaining ~100 species tables, `ConversionType.convertCommon` copy rules + zombie-villager cure, taming beyond wolf (cat/parrot/horse), `Brain`/`Behavior` internals (unobservable), `Mending` XP interception, EntityEvent catalog beyond the scattered codes, per-type sync matrices (edge_sync2 in progress). Exclusions with reasons: `SCOUT_INVENTORY.md` §4 (14 families).

### 5. Combat, Damage Types, Status Effects (`Player.attack`, `LivingEntity`, `CombatRules`, `DamageTypes`, `MobEffects`)
- **Covered**: Full melee pipeline (`combat/{formulas,weapons,armor,cooldown,crit,knockback,sweep,shield,death,feedback,mobs,validation}.rs`), `damage_derive.py` (`51` damage types & `36` tags + bypass/modifier/effect matrix in `combat/damage_matrix.rs`).
- **Untested / Shallow**: `~33` remaining behavioral damage types (`cactus`, `anvil`, `lightning_bolt`, `sonic_boom`, `thorns`, `fly_into_wall`, `outside_border`), `Mace` smash (`>1.5` fall), `Spear` `STAB`, `Totem of Undying` (`Event 35`), `Enchantment` EPF & combat modifiers, `20+` remaining status effect gameplay behaviors (`Haste`, `MiningFatigue`, `Speed`, `Slowness`, `HealthBoost`, `Glowing`, `TrialOmen`/`Raid` effects).

### 6. Survival, Movement, Beds (`FoodData`, `Consumable`, `BedBlock`, `ServerGamePacketListenerImpl`)
- **Covered**: Food/exhaustion/starvation/fast&slow regen (`food.rs`, `exhaustion.rs`, `model.rs`), `40` foods (`eating.rs`), drowning (`air.rs`), fire/lava (`fire.rs`), `19` fall tests (`fall.rs`), crouch `1.5`/swim `1.0` tunnels, ladder/vine/cobweb/hay/slime/honey/soul_sand/ice/powder_snow/berry_bush/bubble_column/magma/`STEP_HEIGHT=0.6`/underwater mining (`movement_deep.rs`), daytime/nighttime/`NO_RESPAWN_BLOCK_AVAILABLE` beds (`beds.rs`).
- **Untested / Shallow**: Difficulty-specific starvation (`Normal=1`, `Hard=0`, Peaceful passive regen), multi-player `SleepStatus` percentage, Nether/End bed explosion (`BedRule.EXPLODES`), elytra glide movement (`300.0` speed limit & kinetic `fly_into_wall`), suffocation in solid blocks (`in_wall`), enchanting mobility modifiers (`DepthStrider`, `SoulSpeed`, `FeatherFalling`, `Respiration`).

### 7. Inventory, Crafting, Containers, Enchantments (`AbstractContainerMenu`, `RecipeManager`, `AnvilMenu`, `EnchantmentMenu`)
- **Covered**: Clicks, drag, pickup_all, quick_move, swap, throw, grid crafting, sync, hands (`items/*.rs`), shared single/double chest & furnace viewers + contested pickup (`items/containers.rs`), tool/armor wear & breaking, grid repair, anvil/grindstone/stonecutter/smithing/brewing `400t` (`items/durability_components.rs`), `2,508` derived recipes/smelting/fuel cases (`crafting/{recipes,smelting,furnace}.rs`).
- **Untested / Shallow**: The Cycle 3 additions above sample `PlaceRecipe`, recipe-book sync, special recipes, campfire and furnace XP. Broader cases need full component assertions, validated award and revoke controls, the enchantment menu, and independent multiplayer race fixtures.

### 8. Commands, Selectors, Permissions, Chat (`server/commands/**`, `EntitySelectorParser`, `Commands`)
- **Covered**: Non-op command-tree filtering (`12` gamemaster commands), non-op rejection, `§` & `>256` chat (`world/commands.rs`), `~` & `^` coords, `@p` / `@e` selectors, `15` core commands (`world/commands_deep.rs`).
- **Untested / Shallow**: `~87` commands (`/execute`, `/scoreboard`, `/bossbar`, `/title`, `/team`, `/worldborder`, `/tick`, `/loot`, `/data`, `/item`, `/enchant`, `/attribute`, `/damage`, `/clone`, `/forceload`, op/ban/kick), full selector filters (`scores=`, `tag=`, `gamemode=`, `nbt=`, negation `!`, `@s`/`@r`/`@a`), public chat formatting & `tellraw`.

---

## Cycle 3 cases and remaining validation

| Source path family | Cases present | Remaining work |
| --- | --- | --- |
| `WorldBorder`, `WorldBorderCommand`, `ServerGamePacketListenerImpl`, `SleepStatus` | Join defaults, command permissions, size/center/lerp, collision and damage, shared menu and mining races, toggles, PvP, sleep quorum | Provide real operator and border setup. Exercise boundary corrections and peer poses, exact next-day clocks, post-death collection, and both packet processing orders. |
| `HopperBlockEntity`, `DispenserBlock`, `DropperBlock`, `TrapDoorBlock`, `CauldronInteraction`, `SpongeBlock` | Transfer, locking, drop and projectile behavior, comparator, adjacent updates and water mechanics | Independently review each fixture and confirm observed state changes reach the intended operation. |
| `AbstractBoat`, `AbstractMinecart`, `Villager`, `MerchantMenu`, `NaturalSpawner` | Mount/unmount/input, paddle metadata, minecart correction and rails, villager trading/conversion, sampled spawn behavior | Separate legal powered-rail states, deterministic villager conversion, and prove spawn provenance and eligible controls before making cap or exclusion assertions. |
| `FishingHook`, `FishingRodItem`, `ServerEntity`, `ClientboundSoundPacket` | Level cast origin/velocity, hand switching, dry retrieval wear, sound source/position/volume and pitch interval | Extend to fishing range boundaries, timed discard, hooked-mob vs item behavior, valid water and loot/experience outputs. |
| `EnchantmentHelper`, `LivingEntity`, `CombatRules`, `FoodData`, `ServerPlayerGameMode` | Core enchantments, totem branch, mining effects, attributes, movement, starvation and regeneration | Review source branches and unblock reliable permissioned difficulty and enchantment setup. Extend effect interactions and environmental damage. |
| `ServerRecipeBook`, `AbstractContainerMenu`, `CampfireBlockEntity`, `DyedItemColor` | Award/revoke and pickup fixtures, wire resync/rename, special recipes, campfires, exact dye result patch | Decode more component types, verify exact campfire tick boundaries and relight behavior, and isolate furnace XP collection events. |

## Offline recovery source-audit increment (2026-12-07 UTC)

| Source branch | New candidate contract | Evidence / open gaps |
| --- | --- | --- |
| `MobEffectUtil.hasWaterBreathing`, `shouldEffectsRefillAirsupply`; `LivingEntity.baseTick`, `increaseAirSupply`, `tickEffects`; `ServerPlayer.doTick`; `ServerEntity.sendChanges` | `protocol/air_effects.rs`: ordinary water breathing, conduit, nautilus hold, both overrides; air loss control, refill/cap, expiry/resumption | 5 shared scenarios x 2 backends; stock 5/5 passed, independent approval pending. SmolMC air sync threshold masks downstream effects. Ordered samples, not stock world-step timestamps. Additional cases needed: respiration RNG, underwater breathing mobs, invulnerability, bubbles, expiry ordering. |
| `TickRateManager.isEntityFrozen`, `ServerGamePacketListenerImpl.tickPlayer` | Source limitation of `Backend::tick` / stock `step` | Player ticks continue during freeze; no tick-exact player cadence proof from world steps. |
| `BasePressurePlateBlock.getPressedTime`, `FishingHook.retrieve`, `Entity.move`, `ObserverBlock` | Existing inherited stock failures | Reconstruct actual action/placement and scheduler origins before changing any expectation. |
| `BlockTransformer` and `data/minecraft/block_transformer` | Inherited generator only | Not registered; audit exact source branches, state copying, door halves, prerequisites and effects before integration. |

These rows extend the source inventory, not a claim of exhaustive branch
coverage or independent approval. Full test count and execution evidence are
in HANDOFF; no production gameplay code changed.

## Continuation source investigations

See module doc comments and generated row provenance: AbstractContainerMenu
QUICK_CRAFT and PICKUP_ALL, CakeBlock.eat, OperationArgument and ScoreboardCommand,
BlockTransformer and axe/hoe/shovel JSON, CandleBlock and AbstractCandleBlock,
Animal.mobInteract and food tags, SnowLayerBlock and BlockPlaceContext, Stats
and ServerStatsCounter, CauldronInteractions and ItemUtils, Equippable and
Items declarations. Stock diagnostics refer to BasePressurePlateBlock,
ObserverBlock, CopperBulbBlock, FishingHook and authoritative game time.
Remaining source coverage is extensive: no claim all branches, combinations,
invalid input, random behavior or multiplayer interactions have been surveyed.

Additional source paths: NoteBlock.setInstrument/updateShape/triggerEvent and NoteBlockInstrument enum + Blocks.java properties; ServerGamePacketListenerImpl.handleSetCarriedItem and LivingEntity active-use flags; ExperienceCommand and Player/ServerPlayer XP arithmetic. Custom skull sounds, note top placement, redstone interactions and remaining XP cases not exhausted.

## Source continuation, batches 12–16

Candidate coverage added for FlowerPotBlock insertion/removal/rejection;
AbstractContainerMenu shared CraftingMenu pickup-all including result exclusion;
DyeItem all dye color IDs and Sheep rejection; direct creative handler all
legal slots plus invalid and negative-drop slots; SpyglassItem active use,
release/cancel; ComposterBlock all deterministic first-layer items, partial
random bounds and readiness/extraction; BucketItem and SimpleWaterloggedBlock
class matrix including extinguishing overrides. See per-module source comments
and SOURCE_AUDIT_CONTINUATION.md. Coverage status is not approval; missing
fixture branches, masked later assertions, random distributions, hopper
compost automation, and unrepresented class-specific scenarios remain open.

Batch17 candidate: separate creative packet decode boundaries from handler
item-cap checks, including all three ordinary cap classes, signed empty
count, mode gate, invalid >99, peer liveness. Shard only executed; one stock
case contradicts expected disconnect and requires further investigation.

## PvP-priority source continuation
Player.attack/actuallyHurt/tick/stabAttack/itemAttackInteraction/doSweepAttack; LivingEntity damage pipeline/applyItemBlocking/doHurtEquipment; BlocksAttacks and ItemCooldowns; ToolMaterial, ArmorMaterials, ArmorType, Items; ServerGamePacketListenerImpl.handleSetCarriedItem/handleAttack; AbstractArrow.canHitEntity/onHitEntity; Entity.doTeamsAllowDamage, ServerPlayer.canHarmPlayer and TeamCommand. Blocks: PumpkinBlock.useItemOn, Direction.fromYRot, pumpkin loot, HoneycombItem.WAXABLES/useOn/getWaxed, WeatheringCopperCollection and BlockItemIds. Items: ItemEntity.tryToMerge/areMergable/merge, ItemStack.getMaxStackSize/isSameItemSameComponents. Remaining piercing, kinetic, enchantment interactions, timing, team visibility, multiblock waxing, drop/merge lifecycle etc. are not covered exhaustively; see HANDOFF for next exact source paths.

## Native PvP continuation

The current combat inventory includes crossbow charge, Piercing I–IV,
Multishot, allied projectile collision, sustained spear contact, Riptide,
Breach and Density, Wind Burst, team death visibility, and requested combat
statistics. See the [combat inventory](areas/combat.md#native-pvp-continuation-2026-12-07)
for the branch-to-source mapping and remaining paths.
