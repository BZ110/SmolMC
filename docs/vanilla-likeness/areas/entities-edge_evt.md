# EntityEvent code catalog (`edge_evt`)

Module: `crates/sessions/src/vanilla_likeness/entities/edge_evt_*.rs`
(`edge_evt_support.rs`, `edge_evt_rows.rs` [generated], `edge_evt_catalog.rs`,
`edge_evt_smolmc.rs`, `edge_evt_stock.rs`)
Run: `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_evt -- --test-threads=4`
Stock witnesses: `VL_REFERENCE_ROOT=<repo> ... vanilla_likeness::entities::edge_evt -- --ignored --test-threads=2`
Status of every behavioural test: **gate-1 validated — ACCEPT (2026-12-10)**; the source review re-derived every expectation from `unz/` independently (gates 2/3/4 rest on author-run logs, cross-checked consistent with the snapshot structure).

This is the scout's top-ranked P1 catalog gap (SCOUT_INVENTORY A7 + §3
recommendation #2): the SYSTEMATIC EntityEvent code matrix. It answers open
question **Q4** (the earlier scout read truncated at ARMORSTAND_WOBBLE = 32)
and extends the `edge_sync`/`edge_sync2` wire slices and the `edge_phys_support`
dual-backend setup.

Slice ID `edge_evt`. All vanilla paths below are relative to `unz/net/minecraft/`.

## Source of truth

- `world/entity/EntityEvent.java` — the **64 code constants**, codes 1..=72
  with gaps at **29, 30, 33, 36, 37, 43, 44, 57** (no constant exists for
  those numbers). Q4 answer: codes exist well past 32 — up to
  BOAT_LAUNCH = 72.
- Code **0** has no constant but IS broadcast: `world/entity/projectile/arrow/Arrow.java:89`
  (an arrow in the ground `inGroundTime >= 600` whose pickup item carries
  non-empty `POTION_CONTENTS` broadcasts 0 and becomes pickable).
- Code **5 (STOP_ATTACKING)** is defined (`EntityEvent.java:14`) but has
  **NO broadcast site anywhere in 26.3** — dead code, never observable.
- Code **68 (SADDLE_BREAK)** has the switch site
  (`LivingEntity.java:4203` via `entityEventForEquipmentBreak`) but no
  `hurtAndBreak` caller ever passes `EquipmentSlot.SADDLE` in 26.3
  (grep-verified) — an emission path with no trigger.
- Emission path: every site calls `level.broadcastEntityEvent(entity, code)`
  (or `connection.send(new ClientboundEntityEventPacket(...))` for the
  player-directed 9/22/23/24..28) -> `server/level/ServerLevel.java:1263`
  -> `ChunkMap.sendToTrackingPlayersAndSelf(entity, packet)`; the wire format
  is `network/protocol/game/ClientboundEntityEventPacket.java` (raw int entity
  id + byte event id).
- `scripts/vanilla_likeness/edge_evt_derive.py` re-scans `unz/` at derive
  time and asserts the 80 literal `(byte) N` emission sites match the
  hand-verified table (file:line per code); the indirect sites (switches /
  ternaries / parameters: `MinecraftServer.java:2385` 22/23,
  `PlayerList.java:642` 24..28, `LivingEntity.java:4203` 47..52/65/68,
  `MinecartSpawner.java:27` id=1, `AcquirePoi.java:95` <-
  `VillagerGoalPackages.java:40,42` = 14) are pinned by the same script.

## Coverage

Catalog: **73 rows** (codes 0..=72) = 64 constants + 8 unused numbers +
code 0 (non-catalog). Emission sites: 80 literal + 17 indirect.

### Generated + anchored (`edge_evt_rows.rs`, `edge_evt_catalog.rs`)

| Anchor test | What it pins |
| --- | --- |
| `catalog_covers_every_code_number` | 73 rows, codes 0..=72 unique; 64 constants; gaps == [29,30,33,36,37,43,44,57]; code 0 constant-less |
| `constants_match_hand_read_entityevent_java` | all 64 name<->code pairs against the hand reading of `EntityEvent.java` (Q4) |
| `dead_code_5_noncatalog_0_and_saddle_68` | code 5 declaration-only; code 0 single literal site `Arrow.java:89`; code 68 switch-site + no-SADDLE-caller note |
| `literal_trigger_counts_match_hand_enumeration` | per-code literal counts (3:4, 4:7, 6:5, 7:5, 12:3, 13:3, 18:6, 59:3, 60:2, ...); zero-literal codes (5, 22/23, 24..28, 47..52, 65, 68); total 80 |
| `indirect_trigger_sites_match_handoff_sources` | 22/23 -> `MinecraftServer.java:2385`; 24..28 -> `PlayerList.java:642`; 47..52/65/68 -> `LivingEntity.java:4203`; 1 -> `MinecartSpawner.java:27`; 14 -> `AcquirePoi.java:95` |
| `all_trigger_sites_exist_in_unz` | every cited site file exists with enough lines (read-only drift guard) |

### SmolMC-reachable dual rows (`edge_evt_smolmc.rs`)

| Code | Trigger | Test (stock twin `stock_<name>`) | Status |
| --- | --- | --- | --- |
| 3 (snowball site) | `Snowball.onHit` -> 3 + discard (`Snowball.java:66-73`); the egg site is covered by `projectiles_deep.rs`, the snowball site was not asserted anywhere | `snowball_impact_emits_event_3_then_discards` | gate-1 validated — SmolMC red = ENT-edge_evt-01; stock twin green |
| 4/5 negative | zombie melee lands (DamageEvent positive) but NO code 4 (zombie is not one of the seven 26.3 sites) and NO code 5 (dead code) | `zombie_melee_emits_no_start_or_stop_attacking` | gate-1 validated |
| 2 negative | plain sword hit lands (DamageEvent positive) but NO code 2 (only `KineticWeapon.java:111` emits it; the positive spear row is `combat/pvp_kinetic.rs`) | `plain_sword_hit_emits_no_kinetic_hit` | gate-1 validated |
| 4/5 negative | creeper explosion (Explode packet positive) emits no EntityEvent 4/5 | `creeper_explosion_emits_no_entity_event` | gate-1 validated |

### Stock-first rows (`edge_evt_stock.rs`; SmolMC side = documented setup mask)

| Code(s) | Trigger | Test | Status |
| --- | --- | --- | --- |
| 32 | armor stand wobble; `>5`-tick break threshold (`ArmorStand.java:350`) | `armor_stand_wobbles_and_breaks_at_the_5_tick_threshold` | gate-1 validated |
| 13 | villager hurt by a player (`Villager.java:616`) | `villager_hurt_by_player_emits_angry_13` | gate-1 validated |
| 16 | zombie villager cure start (`ZombieVillager.java:206`; effect swap observed via the ENTITY_EFFECT particle entity-data flip — 26.3 sends no effect packets to trackers, trap 10; duration 3600..6000 + amplifier 0 stay cited source facts) | `zombie_villager_cure_emits_converting_16` | gate-1 validated |
| 8 + 56 | wolf rain oscillation: every wet tick (8, 56) in that order; the oscillation starts ~22 ticks after `/weather rain` (rainLevel > 0.2 wet gate, trap 14); after clear: <=1 final 8 (isWet latch), zero 56 (`Wolf.java:297,320`) | `wolf_in_rain_oscillates_shake_8_and_cancel_56` | gate-1 validated |
| 19 | squid tentacle sync; first wrap entity tick 32..63, gaps 31..63 (`Squid.java:131`, tentacleSpeed in (0.1,0.2]) | `squid_tentacle_sync_19_period_32_to_63` | gate-1 validated |
| 1 | rabbit hop (`Rabbit.java:186`; deterministic survival-punch panic chain — the stroll goal is flaky in 26.3, trap 12) | `rabbit_hop_emits_jump_1` | gate-1 validated |
| 70 | TNT minecart prime on a powered activator rail (`MinecartTNT.java:172` via `NewMinecartBehavior.java:269`; in 26.3 the activator rail is a `PoweredRailBlock` instance, `Blocks.java:1031`) | `tnt_minecart_on_powered_activator_rail_primes_70` | gate-1 validated |
| 17 | firework rocket explosion after NBT `LifeTime` (`FireworkRocketEntity.java:191`, `readAdditionalSaveData:302-309`) | `firework_rocket_explodes_after_lifetime_17` | gate-1 validated |
| 40/41 | ocelot trust feeding, one event per feed, no further 40/41 after 41 (the 18 love fall-through on post-trust feeds is legitimate, trap 11); watcher re-aimed to (0,0) for the `TemptGoal` pRot quirk; bounded RNG (2/3)^30 < 5e-6 (`Ocelot.java:180,183`) | `ocelot_feeding_emits_trust_40_or_41` | gate-1 validated |
| 54 | AI cow dropped 2 blocks onto a 3x3 honey patch (`HoneyBlock.java:45-56` via `Entity.checkFallDamage:1673-1690`; NoAI cows never fall — trap 9; players are client-authoritative — trap 13) | `falling_onto_honey_emits_landing_54` | gate-1 validated |
| 52/51/50 | leather armor break order FEET(65) < LEGS(75) < CHEST(80) via `ArmorType.unitDurability` x LEATHER 5; `/damage ... minecraft:player_attack` (generic bypasses armor) | `leather_armor_breaks_in_durability_order_52_51_50` | gate-1 validated |

### Covered by other slices (cross-references, NOT re-asserted)

| Code | Owner |
| --- | --- |
| 2 (positive) | `combat/pvp_kinetic.rs` (spear stab) |
| 3 (mob/player death) | `entities/lifecycle.rs`, `combat/death.rs`, `combat/mobs.rs`, `edge_sync_events.rs` |
| 4 (fangs) | `combat/edge_mobcfg_hostiles.rs` |
| 6/7 | `entities/edge_sync_events.rs` (wolf taming) + sibling `edge_breed` (owns taming/breeding adjacency) |
| 9 | `survival/eating.rs` |
| 10 | `entities/ai_deep.rs` (sheep graze) |
| 12/18 | `entities/ai_deep.rs`, `mobs_deep.rs`, `animal_food_matrix.rs`; sibling `edge_breed` owns the love-mode adjacency |
| 14 | `world/edge_wres_misc_raids.rs` (bed-claim POI precondition) |
| 20 | `entities/edge_spawn_spawner.rs` (spawner `spawnAnim`) |
| 21 | `combat/edge_mobcfg_hostiles.rs` (guardian laser charge) |
| 22/23 | `world/edge_waudit_net_rules.rs` (`reduced_debug_info` toggle) |
| 24/28 | `world/commands_matrix.rs`, `edge_cmds_admin.rs`, `edge_cmds_tree.rs`, `protocol/join.rs` |
| 31 | `entities/projectiles_deep.rs` (bobber reel-in) |
| 35 | `combat/edge_defense_totem.rs` |
| 47/49 | `items/durability_components.rs` |
| 55 | `items/hands.rs` |
| 60 | `entities/lifecycle.rs`, `combat/death.rs`, `combat/mobs.rs` |
| 67 | `survival/air.rs`, `entities/edge_phys_hazards.rs` |

## Defects

Repro: `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_evt_<file>::<test>`.
The class is the first failure class; later assertions of a test are reached
only once that is fixed.

| ID | Class | Test / evidence | Detail |
| --- | --- | --- | --- |
| ENT-edge_evt-01 | MISSING event | `edge_evt_smolmc::snowball_impact_emits_event_3_then_discards` (SmolMC red; stock twin green — `edge_evt_smol1..4.log`) | Vanilla broadcasts 3 on ANY snowball impact then discards (`Snowball.onHit`, `Snowball.java:66-73`). SmolMC drops the snowball on ground impact (`RemoveEntities` observed at t4) but emits NO EntityEvent: the throwable impact path (`crates/sessions/src/replication/entities.rs:728-762`) handles player targets only and never broadcasts. The stock twin proves the harness decodes the event and the fixture is sound. |
| ENT-edge_evt-02 | MISSING event | `edge_evt_stock::falling_onto_honey_emits_landing_54` (SmolMC red; stock twin green) | SmolMC DOES drop an AI cow from y=66 (EntityMotion/MoveEntity observed accelerating, `edge_evt_smol3.log`) but emits no EntityEvent 54 on the honey landing: no `HoneyBlock.fallOn` / landing-event path exists. Fall simulation present, landing event missing. |
| ENT-edge_evt-03 | Systemic MISSING surface | grep + all stock-first rows red on SmolMC | SmolMC's EntityEvent emission surface is limited to six families: 3 on entity death (`replication/combat.rs:494,1893`, `replication/mobs.rs:745` via `pvp::death`), 9 use-item complete (`pvp::finish_using_item` pvp.rs:577-582 → `replication/combat.rs:3463`), 10 sheep grazing (`replication/mobs.rs:376`, `mobs/husbandry.rs:151`), 22/23 reduced-debug-info (`commands/gamerule.rs:69`), 24..28 permission level (`commands/mod.rs:538`), 47..52 equipment break (`inventory.rs:475-482` `take_broken`, consumed at the six `combat.rs` hit paths). NO other catalog code (0..2, 4, 8, 13, 16..17, 19, 32, 40/41, 54, 70, ...) is emitted anywhere. The 10 stock-first setup masks are coverage gaps of this surface, not independent defects. |

Test-side fixes found by the first stock run (NOT product defects, fixed in
this slice, never by weakening an expectation): the armor-stand row counted
the second wobble inside the post-pause window only (counting bug — the
window can hold at most one wobble); the zv row expected
`Remove/UpdateMobEffect` packets to trackers, which 26.3 does not send (see
trap 10); the ocelot row did not account for the `TemptGoal` pRot quirk
(trap 11) nor the legitimate 18 love fall-through on post-trust feeds; the
rabbit row relied on the stroll goal, which 26.3 makes flaky (trap 12); the
honey row used a player (client-authoritative, trap 13) then a NoAI cow (no
travel, trap 9); the TNT row requested `[powered=true]` via setblock instead
of the engine's own neighbor-signal power path; the wolf row used a 10-tick
window that predates the rainLevel wet gate (trap 14); the leather row waited
for a console key ("damaged") that never matches the real
`commands.damage.success` line ("Applied 1000.0 damage to Wearer"); the
ocelot row gave `minecraft:raw_cod`, which does not exist in 26.3 (the item
is `minecraft:cod`, `data/minecraft/tags/item/ocelot_food.json`).

## Traps found while tracing

1. **SmolMC `/summon` surface.** Only cow/pig/sheep/zombie/skeleton/creeper +
   tnt/lightning_bolt/snowball/egg/ender_pearl/arrow are summonable
   (`replication/mobs.rs:43-76`, `commands/handlers.rs:854-878`); every
   stock-first row above fails on SmolMC at the first unsupported setup step
   (usually the summon) — a setup mask, not a weakened test.
2. **SmolMC ignores mob NBT** (ENT-edge_sync-04/LXM-05 family): NoAI/OnGround
   never reach the wire, so stock-first fixtures that rely on stationary mobs
   are stock-only by construction.
3. **Stock `tick freeze` + `tick step`**: AI-driven events (rabbit hops,
   squid tentacles) need explicit stepping; `wait` on stock only polls quiet
   periods. Per-tick `Backend::tick(1)` gives exact event stamps;
   `tick_bulk` stamps coarsely (all events at the window end).
4. **NoAI still runs `aiStep`**: `LivingEntity.tick` calls `aiStep`
   unconditionally; only `serverAiStep` (goals) is gated by
   `isEffectiveAi` (`LivingEntity.java:3261-3264`, `Mob.java:1418-1419`).
   Wolf shake (8/56) and squid tentacles (19) therefore work with NoAI — but
   the ocelot trust gate `temptGoal.isRunning()` does NOT (NoAI ocelots never
   run goals), so that fixture needs an AI ocelot tempted by held fish.
5. **`minecraft:generic` bypasses armor** (`data/minecraft/tags/damage_type/bypasses_armor.json`):
   a plain `/damage` never wears armor; the type argument
   (`minecraft:player_attack`) is required.
6. **Armor wear is pre-armor AND pre-resistance**: `getDamageAfterArmorAbsorb`
   calls `hurtArmor` before absorption, and resistance is applied later in
   `getDamageAfterMagicAbsorb` — so a fully-immune (resistance amp 4) wearer
   still shows armor wear; the fixture cannot mask the mechanic.
7. **The equipment-break switch lists FEET (52) before LEGS (51)**
   (`LivingEntity.java:4170-4196`) — a plausible implementation could swap
   them; the durability-order row pins the mapping end-to-end.
8. **26.3 activator rail is a `PoweredRailBlock` instance**
   (`Blocks.java:1031`), which is why `activateMinecart` can read its POWERED
   state (`NewMinecartBehavior.java:269`).
9. **NoAI also gates `travel` — NoAI mobs never fall**: `LivingEntity`
   (lines 3317-3319) runs `travel(input)` — gravity, movement, collision —
   only `if (this.canSimulateMovement() && this.isEffectiveAi())`. A
   `{NoAI:1b}` mob hovers forever (observed: the first honey cow re-synced
   `delta [0,0,0]`, `on_ground false` every 6 ticks). Drop fixtures need an
   AI mob; event fixtures that live in `aiStep` (wolf shake, squid
   tentacles) are unaffected.
10. **26.3 never sends effect-change packets to tracking players**:
    `LivingEntity.onEffectAdded`/`onEffectUpdated`/`onEffectsRemoved`
    (lines 1121-1127, 1140-1153, 1155-1179) only set `effectsDirty` and
    send to PASSENGER players; a full `UpdateMobEffect` list goes to a
    connection only via `PlayerList.sendActiveEffects` (lines 488-496:
    join/respawn/mount). Trackers see effect changes exclusively through
    the `DATA_EFFECT_PARTICLES` entity-data sync (`updateDirtyEffects`
    916-923 -> `updateSynchronizedMobEffectParticles` 935-941): one
    `ENTITY_EFFECT` color particle per visible effect,
    `ARGB(255, effectColor)` (`MobEffect.java:56-65`; WEAKNESS 0x484D48
    `MobEffects.java:33`, STRENGTH 0xFFC700 `MobEffects.java:20`). The zv
    cure row asserts the particle flip + DATA_CONVERTING Bool(true), not
    effect packets.
11. **`TemptGoal.start()` does not initialize `pRotX`/`pRotY`**
    (`TemptGoal.java:99-104`; field default 0.0): the first
    `canContinueToUse` (lines 71-93) compares the player's rotation
    against the stale (0,0) — a player facing yaw -90 "scares" the goal off
    within two ticks, `stop()` sets `calmDown = reducedTickDelay(100)` = 50
    and `isRunning` false. The ocelot feed then falls through to
    `Animal.mobInteract` (lines 144-158): `isFood(cod)` + `canFallInLove()`
    -> `setInLove` -> EntityEvent 18 instead of 40/41. Fixtures must aim
    the feeding player at yaw/pitch (0,0) and keep them still. Corollary:
    feeding a TRUSTING ocelot cod legitimately emits 18 (the fall-through
    still breeds) — the post-trust assertion is "no further 40/41".
12. **`RandomStrollGoal` dies permanently at `noActionTime >= 100`**:
    `noActionTime` increments every AI tick (`Mob.java:785`) and only
    damage resets it (`LivingEntity.java:1266`); the stroll `canUse`
    (`RandomStrollGoal.java:43`) returns false once the counter hits 100,
    and the activation roll is 1/`reducedTickDelay(120)` = 1/60 per tick
    (line 47) — P(never strolling inside one window) ≈ (59/60)^100 ≈ 18%.
    A stroll-driven hop test flakes at that rate (observed: one stock run
    missed 400 ticks, a rerun passed). The rabbit row uses the
    deterministic panic chain instead: survival punch -> `player_attack`
    (in `#minecraft:is_player_attack` ⊂ `panic_causes.json`) ->
    `PanicGoal.shouldPanic` (65-67) -> wanted position -> `startJumping`
    -> `jumpFromGround` -> 1.
13. **Player movement is client-authoritative on stock**: a teleported
    player with a silent harness client never falls (fall distance is
    client-driven — the combat `fall()` helper steps movement packets by
    hand). Drop fixtures must use mobs (server-side physics, but see trap
    9 for the AI gate).
14. **`/weather rain` does not wet entities for ~21 ticks**:
    `Level.isRaining()` (lines 750-752) is `canHaveWeather() &&
    getRainLevel > 0.2`, and `ServerLevel.tickWeather` (lines 798-806)
    moves the rain level by +-0.01 per tick, broadcasting RAIN_LEVEL_CHANGE
    (game event 7, `ClientboundGameEventPacket.Type` line 20). The wolf
    oscillation starts at ramp tick ~22, not immediately; the RAIN_LEVEL
    CHANGE params crossing 0.2 double as the positive evidence that the
    weather command took effect.

## Open questions

- **OQ-1**: the armor-stand wobble threshold is `gameTime - lastHit > 5`
  (`ArmorStand.java:349`); the exact `diff == 5` boundary is not asserted
  because the attack-processing tick has a +-1 harness offset (below/above
  are asserted at diff ~1 and ~11). A future exact-tick driver could pin it.
- **OQ-2**: code 0 (non-catalog) fires for an arrow whose PICKUP item stack
  carries non-empty `POTION_CONTENTS` (`Arrow.java:42-44,89`). Which 26.3
  arrows carry potion contents (spectral arrow entity type exists,
  `EntityTypeIds.java:135`) and whether `/summon spectral_arrow` yields
  non-empty contents was not traced; no behavioural row was written.
- **OQ-3**: the squid first-wrap bound [32,63] assumes the tentacle loop
  starts at movement 0 on the summon tick (field init `Squid.java:44,57`);
  a squid loaded from save data would carry a phase offset (not reachable
  here).

## Not covered (with reasons)

| Code(s) | Reason |
| --- | --- |
| 5 | Dead code: no 26.3 broadcast site (catalog row + negative rows only) |
| 0 | Non-catalog; needs the OQ-2 source trace first |
| 11/34 | Iron golem flower offer: `OfferFlowerGoal.canUse` is gated by `random.nextInt(8000) == 0` (`OfferFlowerGoal.java:34-40`) — no bounded invariant within any practical window |
| 15 | Witch hat magic: `random.nextFloat() < 7.5E-4` per tick (`Witch.java:165-167`) — pure RNG, no invariant |
| 25/26/27 | MODERATORS/GAMEMASTERS/ADMINS permission levels: need a `LevelBasedPermissionSet` fixture beyond the harness's op grant (24/28 are covered by `world/`) |
| 38 | Dolphin treasure hunt: requires a `DOLPHIN_LOCATED` structure within 50 blocks (`Dolphin.java:404-411`) — absent on the flat harness world |
| 39/69 | Ravager stun/roar: 50%-per-hit RNG + AI timing; no command trigger |
| 42 | Villager sweat: 1%-per-tick RNG gated on an active raid at the villager position (`Villager.java:228-233`) |
| 45 | Fox eat: RNG-gated (560,600] window at 10%/tick + fox equipment setup (`Fox.java:225-238`) |
| 46 | Enderman random teleport: AI/RNG-driven destination (`Enderman.java:282`); the cat path passes `showParticles=false` (`Cat.java:647`) |
| 48 | OFFHAND break: needs a breakable off-hand item; shield durability mechanics are combat/items territory |
| 53 | Honey slide: 1/5-per-tick RNG during sliding (`HoneyBlock.java:118-128`) + no command-triggerable slide |
| 58/59 | Goat ram start/end: brain-behavior AI (`PrepareRamNearestTarget`, `RamTarget`), no deterministic trigger |
| 61/62 | Warden tendril shiver / sonic charge: vibration/sound-driven anger system (SCOUT exclusion 6) |
| 63/64/66 | Sniffer dig / armadillo peek / creaking shake: AI-gated behaviours with no command trigger and heavy setup budgets |
| 65 | BODY slot break: only caller is wolf armor (`Wolf.java:406`); wolf not in the setup budget |
| 68 | SADDLE break: no `hurtAndBreak` caller passes SADDLE in 26.3 (grep-verified) — emission path has no trigger |
| 71/72 | Boat sink/launch: need a bubble column sustained 60+ ticks (`AbstractBoat.tickBubbleColumn`); heavy world setup, deferred |
| H8 sounds | Explicitly deferred to P3 per the slice brief (sound catalog is its own batch) |

## Stock witness results

All 15 `#[ignore]`d stock witnesses (11 stock-first rows + 4 smolmc twins)
run against the live unmodified vanilla 26.3 server
(`VL_REFERENCE_ROOT=$REPO_ROOT`,
`--test-threads=1`, fresh server per test). Final batch:
`edge_evt_stock3.log` (this copy). Intermediate batches: `edge_evt_stock1.log`
(8/15 — pre-fix), `edge_evt_stock2.log` (12/15), targeted reruns
`edge_evt_stock_ocelot_feeding.log`, `edge_evt_rabbit1.log`,
`edge_evt_stock_falling_onto_honey2.log` (all green).

| Stock witness | Result |
| --- | --- |
| `stock_snowball_impact_emits_event_3_then_discards` | PASS (proves the harness decodes EntityEvent 3 + the snowball fixture; the SmolMC red is ENT-edge_evt-01) |
| `stock_zombie_melee_emits_no_start_or_stop_attacking` | PASS |
| `stock_plain_sword_hit_emits_no_kinetic_hit` | PASS |
| `stock_creeper_explosion_emits_no_entity_event` | PASS |
| `stock_armor_stand_wobbles_and_breaks_at_the_5_tick_threshold` | PASS |
| `stock_villager_hurt_by_player_emits_angry_13` | PASS |
| `stock_zombie_villager_cure_emits_converting_16` | PASS |
| `stock_wolf_in_rain_oscillates_shake_8_and_cancel_56` | PASS |
| `stock_squid_tentacle_sync_19_period_32_to_63` | PASS |
| `stock_rabbit_hop_emits_jump_1` | PASS (panic-hop fixture) |
| `stock_tnt_minecart_on_powered_activator_rail_primes_70` | PASS |
| `stock_firework_rocket_explodes_after_lifetime_17` | PASS |
| `stock_ocelot_feeding_emits_trust_40_or_41` | PASS |
| `stock_falling_onto_honey_emits_landing_54` | PASS (AI-cow fixture) |
| `stock_leather_armor_breaks_in_durability_order_52_51_50` | PASS (wire order [52, 51, 50] confirmed) |

A stock failure never downgrades an expectation: every intermediate failure
was traced to a test-side fixture bug or a 26.3 behavior the test had not
accounted for (traps 9-14 above + the Defects section's test-side fix list)
and fixed from `unz/`.

## STATUS

Every behavioural test in this slice is **gate-1 validated — ACCEPT (2026-12-10)** (source review; gates 2/3/4 author-run, cross-checked consistent).
The catalog anchors (6 plain tests) pass on the read-only `unz/` tree; the
stock witnesses pass against live vanilla 26.3 (above); the SmolMC-side
results are recorded in `edge_evt_smol4.log` (9 passed / 12 failed / 15
ignored: the 12 reds = 2 behavioral defect rows ENT-edge_evt-01/02 + 10
stock-first setup masks). Integrated by the coordinator
(`4935258`; gate-1 corrections `8e62370`) and registered in `entities/mod.rs`. Mutation/negative controls: see the slice report (throwaway
copy `${VL_WORK_DIR:-/tmp/vl-work}/ent-edge_evt-mut`).
