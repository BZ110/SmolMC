# Area Validation: `entities::edge_tax_livestock_*`

- **Status:** gate-1 validated — ACCEPT (2026-12-15, automated non-author review across
  three bounded group reviews); integrated on main (`c3be9fa`, local, NOT pushed).
  Gates 2/3/4 carry empirical evidence below; the 11 SmolMC reds are the documented
  defect reports (2 behavioral MISSING + 9 setup masks), not weakened.
- **Scope:** Vanilla 26.3 behavioral & wire taxonomy coverage for Mooshroom, Sheep extras, Chicken, Camel, 26.3 CamelHusk, Sniffer, Goat, Strider, and Pig saddle/boost (`11` dual scenarios = `22` test registrations: 11 SmolMC + 11 opt-in stock witnesses).

## Vanilla Source Citations (`unz/`)

Class spans re-verified against the decompiled sources at integration (drift corrected
from the authoring-time stub; every asserted behavior sits inside the cited spans).

- **Base / Shared:** `world/entity/Entity.java:257-271` (synched fields 0-7),
  `world/entity/LivingEntity.java:184-190` (8-14), `:698-717` (equipment),
  `:3358-3360` (water sensitivity), `world/entity/Mob.java:103,627-670`
  (equipment shear path), `world/entity/animal/AgeableMob.java:30-31`,
  `world/entity/EquipmentSlot.java:14` (SADDLE ordinal 7),
  `world/TickRateManager.java:72-74`, `world/sounds/SoundEvents.java:979-983`
  (mooshroom sounds), `:360` (chicken egg), `Entity.getSoundSource` NEUTRAL at
  `Entity.java:4037-4039` (no Mob/Animal override).
- **Mooshroom:** `world/entity/animal/cow/MushroomCow.java:60-311` (bowl→stew 104-129,
  flower gate BROWN+adult 142-172, repeat-flower smoke guard 151-156, shear→convert+loot
  178-195, `readyForShearing=!isBaby` 193-195, variant DATA_TYPE Int idx 18),
  `world/entity/animal/SuspiciousEffectHolder.java`,
  `world/item/component/SuspiciousStewEffects.java:25-75` (entry effect+duration,
  default 160), `world/level/block/FlowerBlock.java:28-31` +
  `world/level/block/Blocks.java:332-334` (poppy = NIGHT_VISION 5.0F → 100 ticks),
  `data/minecraft/loot_table/shearing/mooshroom/{red,brown}.json` (exactly 5 mushrooms,
  variant-conditioned), `world/entity/animal/LightningBolt` caller
  (`LightningBolt.java:135-153` AABB, `thunderHit` 83-92 flip + UUID dedup).
- **Sheep:** `world/entity/animal/sheep/Sheep.java:60-308` (wool byte idx 18: low
  nibble color, bit 4 sheared; `readyForShearing` 185-187; `getBreedOffspring`
  281-292 → `DyeColor.getMixedColor`; `finalizeSpawn` 305-308),
  `SheepColorSpawnRules.java:12-29` (temperate palette {0,6,7,8,12,15}),
  `world/item/DyeColor.java:121-164` (recipe lookup first, else 50/50),
  `world/entity/animal/Animal.java:144-242` (wheat → inLove 600 `:183`, event 18,
  `spawnChildFromBreeding` → `setBaby(true)` idx 16, parents age 6000, XP orb 1-7),
  recipes `data/minecraft/recipe/{purple_dye,orange_dye_from_red_yellow,pink_dye_from_red_white_dye}.json`.
- **Chicken:** `world/entity/animal/chicken/Chicken.java:60-298` (eggTime init
  [6000,11999] `:77`; lay gate `:137-146`; CHICKEN_EGG pitch `(r−r)*0.2+1.0 ∈ (0.8,1.2)`
  `:140`; jockey flag NBT `:224,296-298`; jockey XP 10 `:205`; flap `vy*=0.6`
  `:130-132`), `data/minecraft/loot_table/gameplay/chicken_lay.json` (temperate→egg,
  warm→brown_egg, cold→blue_egg), `data/minecraft/tags/entity_type/fall_damage_immune.json:12`
  applied at `Entity.causeFallDamage:1695-1702`, `ChickenVariants.java:19-33`.
- **Camel / CamelHusk (26.3):** `world/entity/animal/camel/Camel.java:63-718`
  (dash gate chain `canJump`→`handleStartJump:320-324`→`executeRidersJump:302-309`
  cooldown 55, clear tick+6, Δ49; sit/stand 590-633, instant-stand silent 616-620;
  cactus heal +2 + love at full HP `handleEating:413-454`), `CamelHusk.java:24-135`
  (conversion is NOT lightning — only `finalizeSpawn:108-134` 10% natural husk spawn;
  rabbit_foot tag, no burn, poison immune via undead→zombies tag chain),
  `data/minecraft/tags/item/{camel,camel_husk}_food.json`, dash volume 0.8 via
  `AbstractHorse.java:419-421`.
- **Sniffer:** `world/entity/animal/sniffer/Sniffer.java:74-467` (state ordinals enum
  ACTUAL `:476-491`; `getBabyStartAge()=-48000` `:119-121`; egg via
  `spawnChildFromBreeding:353-362` ItemEntity + plop NEUTRAL pitch [0.3,0.7];
  spawn-egg → `SpawnEggItem.spawnOffspringFromSpawnEgg:168-197`),
  `SnifferAi.java:37-266` (pipeline Sniffing→SEARCHING→DIGGING 160-180 →
  `onDiggingStart:247-251` drop+120 & EntityEvent 63 →FinishedDigging→RISING→IDLING),
  `data/minecraft/loot_table/gameplay/sniffer_digging.json` (torchflower_seeds,
  pitcher_pod), `data/minecraft/tags/block/sniffer_diggable_block.json`, shipped
  `data/minecraft/tags/item/sniffer_food.json` (torchflower_seeds — authoritative
  over the datagen mismatch).
- **Goat:** `world/entity/animal/goat/Goat.java:58-379` (milk `:232-237` actor-excluded
  via `Player.playSound` except `:401-403`; fall `calculateFallDamage = super − 10`
  `:115-117`; variant split `:139-141`; screaming breeding deterministic `:156-171`;
  `dropHorn:328-360` exactly-one-flip), `PrepareRamNearestTarget.java:73,97`
  (EntityEvents 58/59), `RamTarget.java:70-126` (impact/horn_break NEUTRAL 1.0 pitch
  1.0 `:93-99`, facing-or-above `:115-120`), `InstrumentItem.java`,
  `data/minecraft/tags/instrument/{regular,screaming}_goat_horns.json` (horn pools).
- **Strider & Pig:** `world/entity/monster/Strider.java:80-556` (lava float
  `canStandOnFluid` `:178-180` + `floatStrider:362-373`; suffocating idx 19, boost idx
  18; modifier `suffocating` −0.34 ADD_MULTIPLIED_BASE `:82-84,159-171`; water
  `hurtServer` per-tick `:405-407`), `world/entity/animal/pig/Pig.java:67-339`
  (equip `mobInteract:185-205` → `isEquippableInSlot` `LivingEntity.java:4245-4249`
  → `equipOnTarget` `Equippable.java:96-111` → `setItemSlot:2415-2417` →
  PIG_SADDLE NEUTRAL 1.0/1.0 `:218-220`; same-tick equipment sync
  `LivingEntity.java:3180-3194`), `FoodOnAStickItem.java:25-47` (air-use →
  `ItemBasedSteering.boost`), `ItemBasedSteering.java:22-37`
  (`nextInt(841)+140` → boostTime ∈ [140,980]), carrot wear 7 / durability 25,
  fishing rod break 99+1 (pig: 18+7 ≥ 25), `ClientboundSetEquipmentPacket.java:25-55`
  (harness decode `harness/packets.rs:1866-1877` verified identical).

## Scenarios (11 dual; SmolMC result / stock witness)

| Scenario | SmolMC | Stock | Note |
|---|---|---|---|
| `camel_sniffer::camel_dash_and_camel_husk` | MISSING mask (`summon.failed`) | PASS | dash Δ49, husk no-trigger correct |
| `camel_sniffer::camel_riding_sit_stand_and_cactus` | MISSING mask | PASS | sit/stand poses, cactus heal |
| `camel_sniffer::sniffer_breed_egg_and_baby_age` | MISSING mask | PASS | egg plop, baby age −48000 |
| `camel_sniffer::sniffer_digging_state_machine` | MISSING mask | PASS | state pipeline + loot |
| `goat_strider_pig::goat_milk_fall_and_screaming_breed` | MISSING mask | PASS | actor-excluded milk, fall −10 |
| `goat_strider_pig::goat_ram_and_horn_snap` | MISSING mask | PASS | events 58/59, horn one-flip |
| `goat_strider_pig::pig_saddle_shear_and_carrot_boost` | **behavioral red — ENT-livestock-01** | PASS | equip event never sent |
| `goat_strider_pig::strider_lava_shiver_water_and_boost` | MISSING mask | PASS | boost [140,980], suffocating |
| `mooshroom_sheep_chicken::mooshroom_stew_flower_shear_lightning` | MISSING mask | PASS | stew/flower/shear/lightning dedup |
| `mooshroom_sheep_chicken::chicken_variant_eggs_jockey_and_slowfall` | MISSING mask | PASS | 3-variant eggs, jockey XP 10 |
| `mooshroom_sheep_chicken::sheep_breed_mix_and_spawn_colors` | **behavioral red — ENT-livestock-02** | PASS | dye mixes + spawn palette |

## Gates (all empirical; automated non-author review, NOT independent human review)

- **Gate-1 source review (3 bounded group reviews, fresh non-author sessions):**
  Group C (mooshroom/sheep/chicken) APPROVE; Group B (goat/strider/pig) APPROVE with
  pig-red classified MISSING (INFRA ruled out: harness SET_EQUIPMENT decode == vanilla
  codec; vanilla same-tick sync; failure signature summon-success + client healthy +
  `decode errors: []` + packet never arrived); Group A (camel/sniffer) APPROVE.
  No blocking findings in any group.
- **Gate-2 SmolMC:** `0 passed; 11 failed; 11 ignored`, rc=101 (1.72s).
  9 uniform `commands.summon.failed` setup masks (MobKind = {Cow,Pig,Sheep,Zombie,
  Skeleton,Creeper} only — `replication/mobs.rs:43-51`) + 2 behavioral reds below.
  Log: `.agent-state/agent/runs/livestock-gates/gate2-smolmc-slice.log`.
- **Gate-3 stock 26.3:** `11 passed; 0 failed`, rc=0, 451.07s, same captured bytes.
  Log: `.agent-state/agent/runs/livestock-gates/gate3-stock-witnesses-rerun2.log`
  (first attempt SIGTERM'd at 10/11 preserved, no pass claimed).
- **Gate-4 mutations (throwaway clone, harness-decoder level; 8 KILLED):**
  - C-M1 SOUND_ENTITY id +1 → mooshroom shear id-mismatch kill; companion green.
  - C-M2 meta BYTE ^0x10 → sheep "newborn must be unsheared" kill; companion green.
  - M-A SetEquipment slot mask 0x7f→0x7e → pig equip-await kill; companion green.
  - M-C meta INT +1000 → pig boost-wear kill; companion green.
  - M-B' EntityEvent 58/59 ^0x20 (scoped) → goat ram-await kill; companion green.
  - GA-M1 meta LONG +1 → camel LastPoseTick assert kill; companion green.
  - GA-M2' EntityEvent 63 −1 (scoped) → sniffer evt63 assert kill; companion green.
  - GA-M3 meta BOOLEAN invert → camel dash-flag assert kill; companion green.
  - NOT-PERFORMED (§8.4: baseline-red/unsummonable rows cannot establish a killed
    mutant by re-failure; stock witnesses carry those contracts): SmolMC-side mutants
    for all 11 red rows; GA-M4 item-name decoder (site not located). Original whole-
    decoder M-B/GA-M2 attempts invalidated (operator gate rides EntityEvent 28 → ENV
    setup panic) and replaced by the scoped reruns above.
  - Logs: `.agent-state/agent/runs/livestock-gates/` (gate4-AB.log + per-run .out).

## Defects

| ID | Class | Test(s) | Vanilla expectation (source) | Observed | Reproduction |
|---|---|---|---|---|---|
| ENT-livestock-01 | MISSING | `pig_saddle_shear_and_carrot_boost` | `Pig.mobInteract:185-205` → `equipOnTarget` → `setItemSlot` → `ClientboundSetEquipmentPacket` same-tick sync (`LivingEntity.java:3180-3194`) | `equip pig saddle` not observed within 5 ticks; decode errors []; stock witness passes | `test.sh vanilla_likeness::entities::edge_tax_livestock_goat_strider_pig::pig_saddle_shear_and_carrot_boost` |
| ENT-livestock-02 | MISSING | `sheep_breed_mix_and_spawn_colors` | `Animal.java:144-242` breeding → offspring spawn event | breed offspring not observed within 100 ticks (love lasts 600t; window source-consistent); established no-breeding gap; stock witness passes | `test.sh vanilla_likeness::entities::edge_tax_livestock_mooshroom_sheep_chicken::sheep_breed_mix_and_spawn_colors` |
| (setup masks) | MISSING | 9 summon-masked scenarios | `/summon` of camel/sniffer/goat/strider/chicken/mooshroom | `commands.summon.failed` — types absent from `MobKind` (`replication/mobs.rs:43-51`) | gate-2 log lines 34,43,52,65,75,89,115 + mooshroom/chicken rows |

## Non-blocking notes (recorded, tests unchanged)

- Sheep baby-reject leg (test `:363-368`) is absence-only/vacuous on SmolMC; future
  strengthening requires re-audit.
- Strider shears' own wear 1 (`Mob.java:658`) unasserted.
- Camel husk poison/burn negatives lack in-scenario control; cactus-reject poke falls
  through to `doPlayerRide` (assertion still discriminates wrong food).
- `unwrap_or` defaults (sheep/chicken tests) backed by stronger positive checks.
- Citation drift corrected in this document (class spans above); test doc-block cites
  verified content-correct by reviewers.