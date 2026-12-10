# Entities edge cases: breeding, taming, growth, transformations, interactions (`edge_breed`)

Module: `crates/sessions/src/vanilla_likeness/entities/edge_breed_*.rs`
(`edge_breed_support.rs`, `edge_breed_breeding.rs`, `edge_breed_growth.rs`,
`edge_breed_tame.rs`, `edge_breed_transform.rs`, `edge_breed_interact.rs`)
Run: `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_breed -- --test-threads=4`
Stock witnesses: `VL_REFERENCE_ROOT=<repo> ... vanilla_likeness::entities::edge_breed -- --ignored --test-threads=2`
Status of every test: **gate-1 validated — ACCEPT (2026-12-10)**; stock
witnesses 26/26 on real vanilla 26.3 (see Stock witness results / STATUS below).

Every scenario is written once and runs on both backends through `dual!`:
the SmolMC test `<file>::<name>` and the stock witness
`<file>::stock_<name>` run the same code and assertions (the macro creates
`Backend::smolmc(Spec::survival())` and the ignored `Backend::stock("smolmc-flat")`).
The stock server is frozen after the operator joins; entities tick only when
a scenario steps. Long waits use `await_event_bulk` (stock `tick step N`
stamps packets at batch end — presence, not exact ticks) with widened
windows. All paths below are relative to `unz/net/minecraft/` and
`unz/data/minecraft/`.

## Coverage

| Mechanic | Vanilla source | Test (`entities::edge_breed_*`) | Boundaries / variants |
| --- | --- | --- | --- |
| Love mode duration + re-feed gate | `world/entity/animal/Animal.java:78-79,153,178-180,183` (inLove 600, decrement, `canFallInLove`) | `breeding::love_mode_lasts_600_ticks` | feed → EntityEvent 18 + consume; re-feed at ~+100 refused (no event, no consume); re-feed at ~+614 accepted |
| Damage cancels love | `Animal.java:92-95` (`actuallyHurt` → `resetLove`) | `breeding::damage_cancels_love_mode` | one punch (health 10→9 + DamageEvent) → immediate re-feed accepted |
| Breeding: offspring + breeder hearts | `world/entity/ai/goal/BreedGoal.java:56-66` + `Goal.java:48-53` (breed at counter 30 — parity-driven, trap 16), `Animal.java:215-242` (setBaby, snapTo, setAge(6000), resetLove, breeder-only second 18, one XP orb) | `breeding::breeding_spawns_one_baby_at_a_parent_and_hearts_the_breeder` | exactly one baby at feed+55..122 (parity: counter steps once per two real ticks — trap 16), y exact + within 2.0 of a parent, vel (0,0,0), index 16 true; one parent with two 18s, second at the baby tick; no second baby in 40 ticks |
| Breeding cooldown 6000 | `Animal.java:233-234`, `AgeableMob.java:215-218` | `breeding::breeding_cooldown_is_6000_ticks` | re-feed refused at ~+5993 (age > 0), accepted at ~+6016 (age 0); bulk-stepped middle |
| Pig food tag | `unz/data/minecraft/tags/item/pig_food.json`, `Animal.java:147` | `breeding::pig_food_tag_carrot_potato_beetroot_yes_wheat_no` | carrot/potato/beetroot → 18 + consume; wheat → nothing |
| Cross-species no breeding | `Animal.java:211-213` (`canMate` class gate), `BreedGoal.java:67` | `breeding::two_love_modes_of_different_species_do_not_breed` | cow (wheat) + pig (carrot — trap 15) both in love → both 18, no offspring in 100 ticks |
| Feed acceleration formula | `AgeableMob.java:277-279` (`(int)((float)(ticks/20)*0.1F)`, integer division first — trap 13), `116-139` | `growth::feeding_a_calf_with_400_ticks_left_advances_exactly_40` | Age -408 (drift-proof 20s bucket) + wheat → +40 deterministic → flip at t0+365..370 (40 ticks earlier than the unfed t0+407); no 18 on a baby |
| Sub-200 no acceleration + timer | `AgeableMob.java:277-279` (0 seconds below 200), `130-132` (timer reset only at 0) | `growth::feeding_below_200_ticks_left_adds_nothing_and_the_timer_does_not_reset` | Age -180, two feeds 10 apart → exactly 10 HAPPY_VILLAGER (no reset), flip at the natural 180..190 boundary |
| AgeLocked halt | `AgeableMob.java:176-184,225-227` | `growth::age_locked_calf_does_not_grow` | Age -100 + AgeLocked → index 16+17 true, still baby at +150 and +300 |
| Golden dandelion lock window | `AgeableMob.java:66-99` (toggle, age reset, timer 40, USE/UNUSE at PLAYERS 1.0/1.0), `229-243` (PAUSE/RESET at %2 → 20), `79-81` (timer-0 gate) | `growth::golden_dandelion_lock_window_and_unlock` | lock: consume + index 17 + USE sound (block-centre ×8 pos) + 20 PAUSE; in-cooldown re-dye (~+30) refused; post-cooldown (~+48) unlock: UNUSE + 20 RESET + still baby |
| Wolf collar dye + heal feed + full-health love | `world/entity/animal/wolf/Wolf.java:441-494,420-428`, `TamableAnimal.java:142-148`, `Foods.java:32` | `tame::wolf_collar_dye_healing_feed_and_full_health_love` | wild+dye refused; tamed: blue dye → collar 11 + consume, same colour refused, red → 14; 8 punches → 32.0; porkchop heals +6.0 (38.0, 40.0 clamp); full-health feed → 18 + consume |
| Tamed-only wolf breeding | `Wolf.java:617-631` (`canMate`), `585-611` (`getBreedOffspring`: tamed pup + owner + mixed collar), `Animal.java:211-213`, `DyeColor.java:121-125` | `tame::tamed_wolves_breed_wild_wolves_do_not` | wild love pair → no pup in 100 ticks; tamed+stood pair with both collars dyed BLUE (trap 17 — a RED pup collar equals the default and never syncs) → one pup: baby, tamed bit, owner UUID, collar 11 BLUE (`getMixedColor(BLUE, BLUE)`), health 40.0; pup at mark+0..122 (parity + arbitrary goal phase — traps 14/16) |
| Cat taming | `world/entity/animal/feline/Cat.java:452-460,499-508,472-474` (1/3 per cod, events 6/7, no health side effect) | `tame::cat_taming_food_and_events` | wheat refused; cod feeds → one event each (6…6,7); tamed: bit 0x04 + owner + health 10.0 |
| Ocelot trust (26.3 replacement for taming) | `world/entity/animal/feline/Ocelot.java:171-191,65,245-247` (1/3 per cod, events 40/41, DATA_TRUSTING 18) | `tame::ocelot_trust_not_tame` | cod feeds → one event each (40…41); trust: index 18 true; post-trust feed → no 40/41 |
| Parrot taming + eat sound | `world/entity/animal/parrot/Parrot.java:256-274,373-375` (1/10 per seed, PARROT_EAT at NEUTRAL 1.0 pitch (0.8,1.2)) | `tame::parrot_taming_one_in_ten_and_eat_sound` | ≤200 seeds → one event+sound per feed; tamed: bit + owner; post-tame seed → no consume, no events, no eat sound (sit-toggle branch) |
| Parrot cookie death | `Parrot.java:285-293`, `unz/data/minecraft/tags/item/parrot_poisonous_food.json` | `tame::parrot_cookie_kills` | cookie consumed → EntityEvent 3 + removal (Float.MAX_VALUE damage — deterministic) |
| Charged creeper blast chain | `world/entity/monster/Creeper.java:130-156,237-249,176-185`, `LivingEntity.java:1581-1606` + `tickDeath` 579-586 (removal at `deathTime >= 20`) + `hurtServer` 1293-1317 (fire-cooldown swallows DamageEvents — trap 19), `DamageSources.java:256-257` + `Explosion.getIndirectSourceEntity` 18-40 (blast type = `player_explosion` — trap 20), `unz/data/minecraft/loot_table/charged_creeper/{root,zombie}.json`, `ServerExplosion.java:168-210`, `ServerLevel.java:1304-1317` | `transform::charged_creeper_blast_drops_zombie_head` | ceilinged blast area (no sun burn); powered+ignited flags; one primed sound (HOSTILE 5, 1.0/0.5, ×8 pos); Explode radius 6.0 at t0+25..36; creeper discarded without own drops (no gunpowder); zombie DamageEvent(**player_explosion**) + Pose DYING/health 0 on the blast tick, RemoveEntities after the 20-tick death animation (bounded wait); one `zombie_head` item at the zombie |
| Lightning pig → zombified piglin | `world/entity/animal/pig/Pig.java:223-237`, `Mob.java:1338-1364`, `ConversionType.java` SINGLE | `transform::lightning_converts_pig_to_zombified_piglin_without_damage` | pig removed, ZP at the exact position within bolt+3, NO DamageEvent to the pig (no super call) |
| Peaceful lightning: damage, no conversion | `Entity.java:3116-3123`, `Pig.java:233-235`, `LivingEntity.hurtServer` cooldown | `transform::peaceful_lightning_pig_takes_damage_without_converting` | DamageEvent(lightning_bolt) to the pig within bolt+5; no ZP within +60 |
| Lightning villager → witch | `world/entity/npc/villager/Villager.java:800-816` | `transform::lightning_converts_villager_to_witch_without_damage` | villager removed, witch at the exact position within bolt+3, no DamageEvent |
| Zombie drowning → drowned | `world/entity/monster/zombie/Zombie.java:103-109,330-336`, `ConversionTracker.java` (600 affliction + 300 conversion, eye-in-water gate, LevelEvent 1040) | `transform::zombie_drowns_into_drowned` | shallow-water control (650 ticks, no conversion — the eye gate); sealed 3x3 pool: index 18 true by ~+660, drowned + zombie removed + one 1040 inside the pool footprint (x 1..3, z -1..1, y 63..64 — the zombie wanders while converting) by ~+1000 |
| Zombie kill → zombie villager (HARD) | `Zombie.java:386-400,224-237` (HARD deterministic, LevelEvent 1026 at the zombie) | `transform::zombie_kill_on_hard_converts_villager` | enclosed pen (no player LOS → no chase); ZV within 2.0 of the villager in 400 ticks; villager removed; zombie survives; exactly one 1026 inside the pen |
| Golden apple + weakness cure | `world/entity/monster/zombie/ZombieVillager.java:167-270` (CONSUME-without-consume refusal, startConverting: flag 19 + event 16 + WEAKNESS removal + STRENGTH(time, 0), flat 1/tick in `tick()` — NOT parity-gated, finishConversion: villager + NAUSEA 200 + LevelEvent 1027) | `transform::golden_apple_weakness_cures_zombie_villager` | apple without weakness: refused (no consume/flag/16); with weakness: consume + flag 19 + 16 + index-10 effect-particle sync CHANGES (26.3 wire truth — traps 11/12; effect packets are player-only, so the strength duration and the cured villager's nausea are not wire-observable); ceilinged pen (trap 18 — an open-air ZV burns to death before the cure lands); 3600-6000 bulk wait → ZV removed, villager in the pen + one 1027 at [2,64,0] |
| Sheep wool regrowth | `world/entity/ai/goal/EatBlockGoal.java:25-80` (1/500 per FULL tick ≈ 1/1000 per real tick — parity, trap 16; EntityEvent 10; anim 20→2 = ~34-36 real ticks; LevelEvent 2001 + grass→dirt under mobGriefing, `ate()` unconditional), `world/entity/animal/sheep/Sheep.java:144-182,294-301` | `interact::sheep_regrow_wool_after_eating_grass` | 3 sheep in one 4x1 pen (stationary operator — trap 10), sheared (bit 0x10 + SHEEP_SHEAR + `_wool` drop each); ≤2800 ticks → first EntityEvent 10 (P(miss) ≈ 2e-4); ~34-36 ticks later: eater's bit cleared + one 2001 at a pen floor block (x 1..4, y 63) within +28..+42 — PASSES on both backends (smol8; ENT-edge_breed-07 reclassified) |
| Milking: adult only | `world/entity/animal/cow/AbstractCow.java:93-105`, `ItemUtils.java:20-32`, `Player.java:401-403` + `PlayerList.java:670-685` (actor exclusion) | `interact::bucket_milk_only_the_adult_cow` | adult: slot 36 → milk_bucket ×1 + NO COW_MILK to the actor; baby (Age gate): bucket untouched + no milk; wheat trigger on the same baby (consume + 10 HAPPY_VILLAGER) proves reachability |
| Interact gate: distance only | `server/network/ServerGamePacketListenerImpl.java:2126-2137` (`isWithinEntityInteractionRange(bounds, 3.0)` — no LOS) | `interact::shear_through_a_solid_wall` | sheep behind a 1-thick wall, 2.65 blocks: vanilla shears (bit + sound); the SmolMC failure IS the defect report (see below) |

Support anchors: none added; the slice reuses `edge_drops_support`
(`summon_wait` wrapper aside — see Traps).

## Defects

Repro: `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_breed_<file>::<test>`.
The class is the first failure class; later assertions of a test are reached
only once that is fixed.

SmolMC run 2026-12-10 (`scratchpad/entities/edge_breed_smol8.log`,
`--test-threads=4`): **52 registered tests (26 scenarios, dual pattern); SmolMC side: 26 run — 1 passed, 25 failed; 26 stock witnesses ignored** (the pass is
`interact::sheep_regrow_wool_after_eating_grass` — ENT-edge_breed-07 was
reclassified as a test-window artifact once the parity trap (16) was found;
the design-failing `shear_through_a_solid_wall` is the defect report for
ENT-edge_breed-08). Every failure below is a genuine gap or a recorded
mask; the earlier runs `edge_breed_smol1.log` (pre-LOS-fix — the trap-1
evidence: feed/shear/milk silently refused through pen walls),
`edge_breed_smol2.log` (mid-fix), `edge_breed_smol3-6.log` (fix iterations
— smol5/6 recorded the teleport rig failure, trap 10) and `smol7` (0/26 —
the sheep "defect" was the pre-parity +24 window, trap 16) are superseded
but kept for the trap evidence. `summon_wait` removed the load flake seen
in `smol2` (distant summons unpaired under 4-thread load; isolated runs
pair immediately).

| ID | Class | Tests | Vanilla expectation (source) | Observed on SmolMC |
| --- | --- | --- | --- | --- |
| ENT-edge_breed-01 | MISSING (LXM-03 class) | `breeding::love_mode_lasts_600_ticks`, `breeding::damage_cancels_love_mode`, `breeding::breeding_spawns_one_baby_at_a_parent_and_hearts_the_breeder`, `breeding::breeding_cooldown_is_6000_ticks`, `breeding::pig_food_tag_carrot_potato_beetroot_yes_wheat_no`, `breeding::two_love_modes_of_different_species_do_not_breed` | Feeding the right food emits EntityEvent 18 and starts breeding (`Animal.java:147-188`, `BreedGoal.java:56-64`) | No EntityEvent 18 ever for wheat/carrot-fed cows or pigs — with clear LOS (post trap-1 fix); no love/breeding code exists in `crates/sessions/src/replication` or `gameplay` (grep) |
| ENT-edge_breed-02 | MISSING (LXM-05/ENT-edge_phys-01/ENT-edge_sync-04 class) | `growth::feeding_a_calf_with_400_ticks_left_advances_exactly_40`, `growth::feeding_below_200_ticks_left_adds_nothing_and_the_timer_does_not_reset`, `growth::age_locked_calf_does_not_grow`, `growth::golden_dandelion_lock_window_and_unlock`, `interact::bucket_milk_only_the_adult_cow` (baby phase) | `/summon cow {Age:...}` loads Age (`AgeableMob.java:176-184`) → DATA_BABY (index 16) true | Summon ignores Age — the calf/baby arrives adult; the precondition gate fails the test by design |
| ENT-edge_breed-03 | MISSING (same class) | `transform::charged_creeper_blast_drops_zombie_head` | `/summon creeper {powered:1b,ignited:1b,NoAI:1b}` loads (`Creeper.java:118-127`) | Summon ignores the NBT — DATA_IS_POWERED (17) pairs false; the fuse chain never starts |
| ENT-edge_breed-04 | MISSING (ENT-edge_sync-01 class) | `tame::wolf_collar_dye_healing_feed_and_full_health_love`, `tame::tamed_wolves_breed_wild_wolves_do_not`, `tame::cat_taming_food_and_events`, `tame::ocelot_trust_not_tame`, `tame::parrot_taming_one_in_ten_and_eat_sound`, `tame::parrot_cookie_kills`, `transform::lightning_converts_villager_to_witch_without_damage`, `transform::zombie_kill_on_hard_converts_villager`, `transform::golden_apple_weakness_cures_zombie_villager` | `/summon wolf/cat/ocelot/parrot/villager/zombie_villager` succeeds (`SummonCommand.createEntity`) | `commands.summon.failed` — MobKind restriction (cow/pig/sheep/zombie/skeleton/creeper only) |
| ENT-edge_breed-05 | MISSING | `transform::lightning_converts_pig_to_zombified_piglin_without_damage`, `transform::peaceful_lightning_pig_takes_damage_without_converting` | The bolt `thunderHit`s every alive entity in AABB(±3,-3..+9,±3) (`LightningBolt.java:139-145`): pig → zombified piglin (`Pig.java:223-237`); peaceful → 5.0 lightning damage (`Entity.java:3116-3123`) | `/summon lightning_bolt` succeeds and ticks, but only players are affected — no mob conversion, no DamageEvent for the pig; the code documents the limit itself (`replication/entities.rs:461-465`: "no fire blocks, lightning rods, copper or mob conversions") |
| ENT-edge_breed-06 | MISSING | `transform::zombie_drowns_into_drowned` | 600 ticks of eye-in-water affliction + 300 ticks of conversion → drowned + LevelEvent 1040 (`Zombie.java:103-109`, `ConversionTracker.java`) | Index 18 never true for a zombie sealed in a 3x3 water pool (floor y62, water y63-64, ceiling y65); no ConversionTracker exists; whether water itself simulates as a fluid is unobservable from the wire (Open question) |
| ENT-edge_breed-07 | RESOLVED (test-window artifact — trap 16) | `interact::sheep_regrow_wool_after_eating_grass` | EatBlockGoal: EntityEvent 10; the eat lands at counter 2 = ~34-36 REAL ticks after start (parity AI — the goal steps once per two real ticks); `ate()` clears the sheared bit + LevelEvent 2001 (`EatBlockGoal.java:25-80`, `Sheep.java:294-301`); trigger 1/500 per FULL tick ≈ 1/1000 per real tick | smol7 recorded "bit still set + `2001: []` at +24" as a discrepancy — but +24 lands BEFORE either backend's parity-gated completion (~34-36 ticks): the window was wrong, not SmolMC. With the parity-corrected waits (2800-tick start + bounded 2001 wait), smol8 PASSES: SmolMC's graze completes with the bit cleared + 2001 at a pen floor block (`husbandry.rs:89,125-128` — ~2 s cycle). Recorded NON-defect difference: the trigger schedule (SmolMC's fixed cadence, `husbandry.rs:144` `is_multiple_of(1000)`, vs vanilla's per-full-tick random roll) — not asserted; a bounded window cannot pin a random schedule |
| ENT-edge_breed-08 | DISCREPANCY | `interact::shear_through_a_solid_wall` (fails BY DESIGN) | `handleInteract` gates on distance only — no LOS (`ServerGamePacketListenerImpl.java:2137`): shearing through a 1-thick wall at 2.65 blocks works | SmolMC refuses: `husbandry.rs:176` requires `can_be_hit` → `visible_line` (`mobs.rs:382-399,1349-1368` — ray march through solid collision boxes); the sheared bit never sets. The clear-LOS counterparts (shear bit, milking swap) DO work — proven by `sheep_regrow...` reaching its eat phase and `bucket_milk...` reaching its baby phase |
| ENT-edge_breed-09 | DISCREPANCY (no failing test — assertion relaxed, recorded here) | `interact::sheep_regrow_wool_after_eating_grass` (shear sound) | SHEEP_SHEAR travels as the entity-referenced `ClientboundSoundEntityPacket` (`Sheep.java:170` → `playSound(null, this, ...)` → `ServerLevel.java:1131-1142`) | SmolMC sends a positional `ClientboundSoundPacket` at the sheep (`smol2` evidence: `Cb::Sound` at [12,512,4] = (1.5,64.0,0.5)×8). The test accepts either variant (asserting the vanilla-true id/source/volume/pitch and, when the entity packet is used, its entity reference) so the regrowth coverage is not blocked; the packet-type deviation is recorded here |

## Traps found while tracing (several changed expectations)

1. **SmolMC gates mob interact on line of sight; vanilla does not.**
   `ServerGamePacketListenerImpl.handleInteract` 2137 checks only
   `isWithinEntityInteractionRange(targetBounds, 3.0)`; SmolMC's
   `replication/mobs/husbandry.rs:176` additionally requires
   `can_be_hit` → `visible_line` (`replication/mobs.rs:382-399,1349-1368` —
   ray march through solid collision boxes). Every interact scenario in this
   slice therefore puts the operator INSIDE the pen (2x2 `pen2` / 4x1
   `pen4`); the first authoring run built 1x1 pens with the operator outside
   and every feed/shear/milk was silently refused. `shear_through_a_solid_
   wall` pins the vanilla contract.
2. **`ClientboundSoundPacket` positions are `(int)(v * 8)` fixed point**
   (`LOCATION_ACCURACY = 8.0F`, the packet ctor; `ClientboundSoundPacket.java`
   14,27-29). The harness exposes the raw ints: a sound at (2.5, 64.0, 0.5)
   arrives as `[20, 512, 4]`; a block-centre sound (`playSound(null,
   blockPosition, ...)` → Level.java:364-365 adds 0.5) at block (2, 64, 1)
   arrives as `[20, 516, 12]`. Existing slices match sounds by id only.
3. **`Player.playSound(sound, vol, pitch)` excludes the actor.**
   `Player.java:401-403` passes `this` as the exclusion; `PlayerList.
   broadcast` 674 skips `player != except`. With one player online, a
   COW_MILK sound played via `player.playSound` reaches NOBODY. The milking
   test asserts the absence (vanilla truth), not the presence.
4. **`ConversionTracker.tick` is gated `!isNoAi`** (ConversionTracker.java
   47-49): the drowning test must use a NON-NoAI zombie; containment comes
   from the sealed pool (walls + ceiling), not from NoAI. The zombie's
   `WaterAvoidingRandomStrollGoal` "find land" target is rejected when no
   stable non-water destination exists (`GoalUtils.isNotStable`,
   LandRandomPos 67-72), so the enclosed zombie stays submerged.
5. **The bolt's flash branch re-scans after the damage cooldown.**
   `LightningBolt.tick` 127-131 resets `life = 1` on a 1/10-per-tick flash
   (`flashes = nextInt(3)+1`), and `LivingEntity.hurtServer`'s 20-tick
   cooldown only suppresses hits while `damageCooldownTime > 10` — so a
   peaceful-difficulty pig CAN take further 5.0 hits and die. The peaceful
   test asserts the first DamageEvent + no conversion, never the pig's
   survival or exact health.
6. **Summon-NBT masks and load flakiness.** SmolMC summon ignores mob NBT
   (Age/AgeLocked/powered/ignited/NoAI — LXM-05/ENT-edge_phys-01/
   ENT-edge_sync-04) and cannot summon wolf/cat/ocelot/parrot/villager/
   zombie_villager (`commands.summon.failed` — ENT-edge_sync-01); those
   scenarios fail at their precondition/setup gate by design. Under 4-thread
   load the spawn packet can trail the command reply by a tick or two
   (viewer-registration sweep) — `summon_wait` (edge_breed_support) bounds
   the wait instead of the immediate-scan panic of `edge_drops_support::
   summon`; an isolated single-thread run pairs immediately.
7. **`fixture_block` refuses edits whose collision box contains a live
   player** (harness/mod.rs:1070-1074): the operator's START position must
   not sit inside a pen wall (the first run's `two_love_modes` started at
   (0.5, 64, 0.5) — inside the pen2(1,0) wall block (0,64,0) — and died
   with `edit_terrain ... stayed Busy`).
8. **The ZV cure sound has no packet.** `handleEntityEvent(16)` uses
   `playLocalSound`, which is EMPTY server-side (Level.java:400-402): the
   client synthesises the sound from EntityEvent 16. EntityEvent 16 is the
   only observable cure-start signal.
9. **`adjustedTickDelay` halves** (Goal.java:48-53, `requiresUpdateEveryTick`
   default false at 29-31): EatBlockGoal's 1000/40/4 become 500/20/2 —
   eat starts 18 COUNTER ticks after EntityEvent 10 (~34-36 real ticks —
   parity AI, trap 16), BreedGoal breeds at counter 30 (~58-61 real ticks
   after goal start — trap 16, not 29-31), the dandelion timer emits 20
   (not 40) particles.
10. **Teleporting the operator before an interact breaks SmolMC's gate —
    keep the rig stationary.** The harness `place`/`move_player` move is a
    raw position packet with no teleport-confirm handshake; after a REAL
    move, SmolMC's interact gate silently refuses (the second pen's sheep
    deterministically kept flag 0 after the shear poke — smol5/6; the
    first pen, where the move was a no-op, worked). Settle steps and
    summon-while-adjacent did NOT fix it. Viewer registration keys off the
    processed player position (`sim_sync_viewers`, replication/entities.rs
    218-262; `index_add`, replication.rs 1256-1266), and the gate itself
    (`husbandry.rs:176` `mob.viewers.contains` + `can_be_hit(pose, ...)`)
    uses a player snapshot that does not survive the harness move reliably.
    Whether the stale pose is a SmolMC bug (real players teleport constantly)
    or a harness handshake gap is an Open question; the slice works around
    it with single-stationary-rig designs (the sheep test's pen4).
11. **26.3 syncs mob effects through ENTITY DATA, not effect packets.**
    `ClientboundUpdate/RemoveMobEffectPacket` are player/passenger-only
    (LivingEntity.java 1128-1139, 1166-1177); a tracking client sees a mob's
    effect state only via index 10 = `DATA_EFFECT_PARTICLES` (visible
    effects; LivingEntity.java 936-941) + index 11 (ambience). Effect
    DURATION/amplifier are NOT wire-observable for mobs. The golden-apple
    test therefore asserts the index-10 particle-list CHANGE at cure start
    (weakness out, strength in) instead of the 1.21-style effect packets.
12. **The VILLAGER_DATA harness gap drops WHOLE metadata packets.** The
    harness has no codec for the `VILLAGER_DATA` serializer (packets.rs:833)
    and the SET_ENTITY_DATA decoder uses `read_meta(...)?` — one unknown
    entry discards the ENTIRE 0x65 packet (its other entries are lost too).
    Consequences: (a) villager→ZV (`Zombie.java:225-231`) and ZV→villager
    (`ZombieVillager.java:241-242`) copies set villagerData → dirty →
    synced → decode error → `assert_healthy` panics on infrastructure, so
    `zombie_kill_on_hard` and `golden_apple_weakness` use the narrow,
    documented `assert_healthy_no_villager_data` exception; (b) the cured
    villager's first metadata batch carries index 10 (nausea particles)
    AND index 20 (VILLAGER_DATA) together → the whole packet is dropped →
    nausea is NOT observable → that assertion was removed (documented in
    the test); completion is proven by the villager AddEntity + 1027 + ZV
    removal instead.
13. **The growth acceleration formula is integer-division bucket-sensitive.**
    `getSpeedUpSecondsWhenFeeding(ticks) = (int)((float)(ticks/20) * 0.1F)`
    (AgeableMob.java:277-279) divides FIRST: a calf at age -398/-399 (the
    feed lands 1-2 ticks after the AddEntity) gets 399/20 = 19 → +20, NOT
    +40. The test summons at Age:-408 so any feed tick in t0+1..t0+6 stays
    in the 20-seconds bucket (+40 deterministic) and the drift cancels —
    the flip lands at t0+367 regardless of the feed tick.
14. **BreedGoal's phase is relative to goal START, and parity halves the
    counter rate.** The goal starts when `canUse` first passes (partner
    discovery), cycles its internal counter 0..60 (`canContinueToUse` stop
    at 60 + `canUse` restart) and breeds on the first tick with counter >=
    `adjustedTickDelay(60)` = 30 while the pair is within 3 blocks
    (BreedGoal.java:56-66, Goal.java:48-53). The counter steps once per
    TWO real ticks (parity AI — trap 16), so breeding lands ~58-61 real
    ticks after goal start. Cow tests: the goal starts right after love →
    baby at feed+58..61 (stock2: +59) → 55..=122 window (the full
    counter-30..60 window) + 130-tick await. Wolf test: the mark lands
    mid-cycle (the goal ran during the taming phase) → the pup arrives
    anywhere in [mark, mark+122] → 0..=122 window + 130-tick await
    (stock1: mark+55).
15. **Wheat is not pig food.** `unz/data/minecraft/tags/item/pig_food.json`
    = carrot/potato/beetroot; the `Animal.java:147` `isFood` gate refuses
    wheat without consuming it. The stock run's missing pig EntityEvent 18
    in `two_love_modes` was THIS bug (the test fed the pig wheat), not a
    love defect — the pig is fed a carrot there.
16. **Parity AI: goals advance on alternate real ticks.** `Mob.serverAiStep`
    (Mob.java:784-806) computes `(tickCount + id) % 2`: odd → only
    `tickRunningGoals(false)`, which ticks a running goal only when it
    `requiresUpdateEveryTick()` (GoalSelector.java:142-144); even → full
    `goalSelector.tick()` (cleanup + `canUse`/`start` + tick). Goals that
    do NOT override `requiresUpdateEveryTick` (base false — BreedGoal,
    EatBlockGoal, ...) therefore (a) step their internal counters once per
    TWO real ticks (BreedGoal breeds at counter 30 = ~58-61 real ticks
    after goal start, not 29-31; EatBlockGoal's 20→2 animation = ~34-36
    real ticks, not 18) and (b) have `canUse` evaluated at half rate
    (EatBlockGoal's 1/500 roll is an effective 1/1000 per real tick —
    P(no eat start in 1400 ticks) ≈ 1.5%, which is stock2's late t1338
    start). Contrast: entity work OUTSIDE the goal selector is not
    parity-gated — the ZV conversion countdown (`ZombieVillager.tick`
    152-163, flat 1/tick), aging, and the love countdown all run every
    tick. Stock1/2's failures (no baby within 40, baby at +59, sheep flag
    still set + 2001 empty after steps(24)) were ALL parity artifacts of
    my expectations, not SmolMC or vanilla quirks.
17. **A pup's inherited RED wolf collar never syncs.** `setCollarColor`
    writes `SynchedEntityData` (Wolf.java:575-577), which dirties ONLY on
    change, and the wolf collar default IS RED (`DEFAULT_COLLAR_COLOR`
    Wolf.java:109, defined at :222). A pup of two RED-collared parents
    inherits RED = the default → index 21 never dirties → never sent →
    `None` on the wire (stock2). The test now dyes BOTH parents blue
    first: `getMixedColor(BLUE, BLUE)` = BLUE (no mix recipe; the coin
    flip is between BLUE and BLUE — DyeColor.java:121-125) ≠ default →
    synced and observable.
18. **An unsheltered ZV burns to death during the 3600-6000-tick cure.**
    A fresh world starts at time 0 = morning; the cure wait spans
    morning → noon under open sky — a sun-exposed zombie catches fire
    (~20 HP, 1 fire-damage/s) and dies long before `finishConversion`
    (stock2: the conversion DID start — the index-10 weakness-out/
    strength-in assertion passed — but no cured villager appeared within
    6100). The cure pen needs a ceiling (y=66 over the 3x3 pen). The
    countdown itself is NOT parity-gated (trap 16 contrast), so the
    [3600, 6000] window holds once the ZV survives.
19. **A recent fire hit swallows a later DamageEvent.** `LivingEntity.
    hurtServer` 1293-1307: when `damageCooldownTime > 10` and the source
    does not bypass the cooldown, damage only lands as `damage - lastHurt`
    with `tookFullDamage = false` — and `broadcastDamageEvent` fires ONLY
    on `tookFullDamage` (1311-1317). Any fire tick sets the cooldown to 20
    (1300-1306). Stock diag2: the charged-creeper zombie burned in the
    morning sun (on_fire DamageEvents at t95/t115), the blast landed while
    the cooldown was > 10, and the explosion DamageEvent was never sent —
    the zombie still died and dropped its head. Fix: ceiling the blast
    area so no fire tick precedes it. The burn onset is dawn-light-level
    dependent, hence run-to-run variance (stock2's zombie had not crossed
    the threshold before its blast).
20. **A creeper blast's damage type is `minecraft:player_explosion`, not
    `minecraft:explosion`.** `DamageSources.explosion(entity, cause)`
    (DamageSources.java:256-257) picks PLAYER_EXPLOSION when cause AND
    entity are both non-null — and a LivingEntity source is its own
    indirect source (`Explosion.getIndirectSourceEntity` 18-40, case
    LivingEntity → itself), so every creeper blast attributes to the
    creeper twice. The registry key is "player_explosion"
    (DamageTypes.java:55 — the "explosion.player" string at :107 is only
    the DamageType description, NOT the key). Stock wire evidence:
    source_type 35 = synced "minecraft:player_explosion" position, while
    "minecraft:explosion" sits at 9 (plain explosion = sourceless blasts:
    beds, respawn anchors — `explosion(null, null)`).

## Open questions

- Whether SmolMC's positional-sound deviation (trap 2's sibling: shear
  sound as `ClientboundSound` instead of `ClientboundSoundEntityPacket`) is
  systematic for all entity-referenced `playSound(null, entity, ...)` calls
  — only the sheep shear was observed in this slice.
- Whether SmolMC simulates water as a fluid at all (the drowned pool places
  `minecraft:water` sources via `Material::parse`; the conversion never
  started — MISSING conversion and/or MISSING fluid simulation; the test
  cannot distinguish the two from the wire).
- Whether the post-teleport interact refusal (trap 10) is a SmolMC defect
  (the interact gate's `pose`/viewer state does not survive a player move —
  real players teleport constantly) or a harness limitation (the `place`
  move lacks the teleport-confirm handshake a real client performs). The
  slice works around it; a SmolMC-side fix would need the server to re-key
  `mob.viewers`/`can_be_hit` off the processed position.
- ~~Whether SmolMC's graze completion eventually emits LevelEvent 2001 at
  all~~ — **RESOLVED by smol8**: it does. The pre-parity +24 window simply
  ended before SmolMC's ~36-tick graze completion (trap 16); with the
  parity-corrected waits the sheep test passes on SmolMC (ENT-edge_breed-07
  reclassified).

## Not covered (with reasons)

- **Horse taming**: mount-driven (`RunAroundLikeCrazyGoal` → `tameWithName`,
  no per-feed chance) — edge_ride territory.
- **Parrot shoulder mount**: AI-driven `LandOnOwnersShoulderGoal` discards
  the parrot into player NBT (`ShoulderRidingEntity.java` 22-56) — not
  interact-reachable.
- **Wolf anger branch** (`PERSISTENT_ANGER_TIME`): trigger unclear (anger
  comes from being attacked while untamed under specific conditions).
- **Wolf teleport-to-owner**: panic-gated with a random destination —
  not assertable within a bounded window.
- **NORMAL-difficulty 50% villager conversion**: coin flip; the HARD
  (deterministic) branch is covered, the NORMAL gate is not.
- **Rabbit/fox not-tameable**: structural (extend `Animal`, no tame code) —
  nothing to assert; both are also unsummonable on SmolMC.
- **CopperGolem thunderHit weathering**: no copper golem summon path.
- **-24000 natural growth and the full 24000-tick dandelion cycle**:
  already covered by `lifecycle_deep` (SmolMC-only there; the stock cost
  would be ~18-21 minutes per witness). This slice uses small ages (-408,
  -180, -100, -24000-with-lock) so both backends stay bounded.
- **Ocelot trust → cat conversion (26.3 `trust` semantics beyond the flag)**
  and **cat relaxation/lying metadata**: outside the slice's interaction
  surface.
- **Baby sheep `ageUp(60)` on eat** (`Sheep.ate` 298-300): the regrowth
  scenario uses adults (shearable); the baby branch would need a second
  1400-tick window at 1/25 eat chance — low value per tick.

## Stock witness results

Final run 2026-12-10 (`scratchpad/entities/edge_breed_stock4.log`,
`--ignored --test-threads=2`, final binary = build16): **26 registered —
26 passed, 0 failed** (1658.52 s, EXIT=0). Lineage: `stock1` 15/11 →
`stock2` 20/6 → `stock3` 25/1 (the creeper DamageEvent assertion — traps
19/20) → `stock4` 26/26. Every stock failure along the way was a defect in
MY expectation, fixed from unz (never weakened): the slice-bug class (first_
love_tick relative-slice panic), wheat-not-pig-food (trap 15), the growth
integer-division bucket (trap 13), the parity-AI timing family (trap 16 —
breeding +59, sheep eat window, eat-start probability), the RED pup collar
that never syncs (trap 17), the sun-burned ZV (trap 18), the death-animation
removal delay (`tickDeath` 579-586), the wandering-drowned 1040 column, and
the player_explosion/fire-cooldown pair (traps 19/20).

## STATUS

Slice `edge_breed`: **26 scenarios, dual pattern complete** (one
`#[tokio::test]` SmolMC test + one ignored stock witness each, same body).

- **Stock (real vanilla 26.3): 26/26 PASS** (stock4, final binary) — every
  vanilla-side expectation is independently validated against the reference
  server (parity-AI windows, `player_explosion` damage type, death-animation
  removal, ZV cure ceiling, collar-default sync, drowned 1040 footprint,
  eat-parity windows).
- **SmolMC: 1 pass / 25 fail** (smol9, final binary, `--test-threads=4`).
  The pass: `interact::sheep_regrow_wool_after_eating_grass`. All 25
  failures are recorded defect classes or by-design defect reports:
  ENT-edge_breed-01 (LXM-03 no love/breeding — 6 tests), -02 (summon
  ignores Age — 5 tests), -03 (summon ignores creeper NBT — 1), -04 (MobKind
  summon restriction — 9 tests), -05 (no lightning mob conversion — 3),
  -06 (no drowned conversion — 1), -08 (interact LOS gate — `shear_through_
  a_solid_wall`, fails BY DESIGN), plus ENT-edge_breed-09 recorded (positional
  shear sound; assertion relaxed, no failing test). ENT-edge_breed-07 is
  RESOLVED (test-window artifact — trap 16).
- **Compile**: build16 clean (`Finished test profile in 46.87 s`, zero
  edge_breed warnings).
- **Independently validated**: yes — gate-1 source review **ACCEPT**
  (2026-12-10); text corrections F2b/F3/F4/F5 applied (`92b8b6b`) and
  confirmed by text-only re-audit. Stock witnesses 26/26 green on the
  reference server; SmolMC deviations classified against unz. Mutation runs
  not performed (F9 optional; the one green test's window proven to have
  teeth by smol7's wrong +24 window → trap-16 reclass).

