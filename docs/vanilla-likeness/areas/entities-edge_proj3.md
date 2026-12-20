# Entities edge slice `edge_proj3` — projectile-entity residuals (arrow crit reset, piercing flight, tipped expiry, wind charge, lightning interactions, dragon fireball / shulker bullet / llama spit)

Slice: **edge_proj3** (entities E-family; EXPAND/AUDIT author, 2026-12-11).
Mode: tests only — no production edits, no shared-harness edits, no existing
test-contract edits. Copy: `${VL_WORK_DIR:-/tmp/vl-work}/ent-proj3` (created from the main
checkout `0155dc529ffc5bfb2801935ad9aa5fb2e3e619f7` via
`scripts/vanilla_likeness/isolated_copy.sh ent-proj3`). All tests are
**gate-1 validated — ACCEPT (automated review, 2026-12-11)**; four-gate
record: gate-1 source ACCEPT (fresh non-author validator, independent unz
reconstruction); gate-2 smolmc2 + integrated-tree confirmation 1 passed /
11 failed / 14 ignored rc=101 == smolmc2 exactly; gate-3 consolidated stock
run on final staged bytes 14/14 PASS EXIT=0 356.89s; gate-4 E2 mutation
minimum set 13/13 KILL (incl. implementation mutant M13). Integrated in
`7eb0cfa`; 0 regression candidates vs the newest full baseline.

Files (all new; registered by appending to the COPY's `entities/mod.rs`):

- `crates/sessions/src/vanilla_likeness/entities/edge_proj3_support.rs`
  (helpers: observer/place/shoot/crossbow/enchant/zombie fixtures, data-log +
  flag/int/value/explode/level-event/effect readers, stock `data get`
  helpers incl. the race-tolerant probe, no tests)
- `crates/sessions/src/vanilla_likeness/entities/edge_proj3_smolmc.rs`
  (7 `dual!` scenario pairs — SmolMC side + stock side — plus 5 SmolMC-only
  rows: 2 wind-charge throw rows (setup-masked) + 3 documented setup masks)
- `crates/sessions/src/vanilla_likeness/entities/edge_proj3_stock.rs`
  (7 stock witnesses, `#[ignore = "requires stock vanilla 26.3"]`)

`mod.rs` lines appended (exact, copy-only):

```rust
mod edge_proj3_smolmc;
mod edge_proj3_stock;
mod edge_proj3_support;
```

## Scope and dedup (verified by reading the covering files)

Residuals from the physics/sync/drops scout inventory, every citation
re-verified against `unz/net/minecraft/**` and `unz/data/minecraft/**` in
this slice. Already covered and NOT repeated:

- **Crit flag SET on full draw**: committed
  `entities/projectiles_deep.rs::full_draw_arrow_sets_crit_flag_and_deals_more_damage_than_10_tick_draw`
  (index 8 bit 0x01). This slice adds only the block-hit RESET leg
  (J11) — the wire bit clearing in the same SetEntityData flush as IN_GROUND.
- **Piercing vs PLAYERS/shields**: committed `combat/pvp_crossbow.rs`
  (`piercing_*` rows). This slice adds the multi-MOB flight (4 zombies,
  cap at 3 hits, discard-before-hurt on the 4th) + the arrow-count skip
  branch (stock-only index derivation) (J12).
- **Tipped-arrow effects-on-hit** (Arrow.doPostHurtEffects): combat-covered.
  This slice adds only the 600-tick ground expiry + pickup revert (J13).
- **Wind-charge throw + burst damage/knockback**: committed
  `combat/damage_types_deep.rs::wind_charge_launches_applies_upward_knockback_without_explosion_damage`
  and `combat/edge_proj_throwables.rs::wind_charge_deals_exactly_one` —
  NOTE both are SmolMC-side reds in practice: the throw is NOT representable
  (see DEFECTS ENT-edge_proj3-02). This slice's stock witnesses pin the
  flight law + explode geometry via Motion summons.
- **Lightning bolt AddEntity/removal basics**: committed
  `entities/edge_evt_stock.rs` (entity-event catalog) touches bolt events;
  this slice adds the lifecycle window (5..39 entity ticks), creeper charge
  (index 17), rod power + 8-tick release, copper cleaning (J27).
- **SmallFireball flight law**: committed `edge_proj` slice (S-M1/W rows) —
  not repeated; the dragon-fireball witness re-uses the same inherited
  recurrence with its own constants.

## Observation facts (traced in `unz/`, re-checked per test)

- Synched-data index layout: Entity.java:338-345 defines the eight base
  values 0..=7; LivingEntity adds 8..=14; Mob.java:308-310 adds MOB_FLAGS
  15. Arrow (non-living): ID_FLAGS=8, PIERCE_LEVEL=9, IN_GROUND=10
  (AbstractArrow.java:67-69,144-146), ID_EFFECT_COLOR=11 (Arrow.java:24-25,
  74). Creeper: DATA_IS_POWERED=17 (Creeper.java:48-50,101-106).
- `ServerEntity` sync semantics (verified this slice): the spawn snapshot is
  `getNonDefaultValues()` (ServerEntity.java:97 +
  SynchedEntityData.java:103-121 `isSetToDefault`) sent at pairing
  (:340-341); later updates are `packDirty()` (:410-431) and `set()` marks
  dirty ONLY on CHANGE (:65-75). Consequences pinned in the tests: a pure
  wind charge / dragon fireball sends NO SetEntityData at all (all-default
  synched values — AbstractHurtingProjectile.defineSynchedData :51 EMPTY);
  a plain arrow's ID_EFFECT_COLOR stays default (-1) so no index-11 packet
  ever appears for it; a crit arrow's pre-spawn `setCritArrow(true)` IS in
  the pairing snapshot.
- `ServerLevel.tick` sendChanges-before-entity-tick ordering (committed
  Tier 2-4 derivation, ServerLevel.java:387 before :413): an entity-data
  change during world tick T flushes at world tick T+1 (the E anchor).
- ARROW `updateInterval(20)` (EntityTypes.java:161) / WIND_CHARGE
  `updateInterval(10)` (:342): stock client position sampling is
  interval-throttled — stock witnesses pin laws SERVER-side
  (`data get entity Pos[i]` after every `tick step 1`, the
  ENT-edge_proj-12 lesson). SmolMC syncs every movement
  (replication.rs "every movement" note), so SmolMC-side client sampling is
  per-tick (committed `per_tick_positions` precedent).
- `ClientboundExplodePacket` reaches only players within 64 blocks of the
  center (ServerLevel.java:1306-1317 `distanceToSqr(center) < 4096`) — the
  maxY+30 witness parks its observer in creative at (10.5, 330.5, 0.5).
- `LivingEntity.take` broadcasts `ClientboundTakeItemEntityPacket(entity.getId(),
  player.getId(), orgCount)` (LivingEntity.java:3549-3554) — the arrow-pickup
  wire contract.
- **Float-widened constants in the flight laws**: `AbstractHurtingProjectile`
  inertia is a FLOAT (`getInertia() = 0.95F` :150-152) cast to double at the
  call site (:118 `.scale((double) inertia)`) — the dragon-fireball
  recurrence constant is 0.9500000190734863, NOT 0.95 (the
  wrong constant fails the first pair by ~1.9e-8, far outside a 1e-9 exact
  tolerance). `LlamaSpit` drag likewise: `getAirDrag() = 0.99F` (:65-67) cast
  at :58 — 0.9900000095367432 (observed failure 2026-12-11: the first pair
  missed by 1.145e-9 = d·9.5367e-9 exactly). The wind charge is immune
  (inertia 1.0F widens EXACTLY to 1.0, accel 0.0). Gravity constants are
  true doubles (`getDefaultGravity() = 0.06D` LlamaSpit:35-37; arrow 0.05D
  AbstractArrow:356-358).
- **Effect packets are NOT tracker-broadcast**: `ServerPlayer.onEffectAdded`
  (:1850-1853) sends `ClientboundUpdateMobEffectPacket` on the AFFECTED
  player's OWN connection only — an observer witness must read effects from
  the victim's window (the committed edge_evt_stock header records the same
  "no effect packets to trackers" fact). DamageEvent IS tracker-broadcast
  (`ServerLevel.java:1269 sendToTrackingPlayersAndSelf`).
- **Explode packets are distance-gated**: `ServerLevel.explode` (:1306-1317)
  sends `ClientboundExplodePacket` only to players with
  `distanceToSqr(center) < 4096` (64 blocks) — the maxY+30 witness parks its
  observer in creative near the strike height for this reason.
- Arrow pickup: `Player.aiStep` touch area = bbox.inflate(1, 0.5, 1)
  (Player.java:455-480) -> `AbstractArrow.playerTouch` requires
  `isInGround() && shakeTime <= 0` (:743-753) -> `tryPickup` case ALLOWED
  (set by `setOwner` :704-742 for a Player owner) -> `inventory.add(getPickupItem())`
  (:754-772).
- **Frozen-iteration flush lands inside the SAME harness step window**
  (verified 2026-12-11 on the tipped row — event 0 AND the index-11 revert
  BOTH stamped t708): `TickRateManager.tick` (:63-68) recomputes
  `runGameElements = !isFrozen || frozenTicksToRun > 0` and decrements
  `frozenTicksToRun` PER SERVER ITERATION, so one `tick step 1` runs exactly
  one game-ticking server iteration followed by frozen iterations;
  `ServerLevel.tick` :386 `chunkSource.tick(haveTime, true)` is NOT gated by
  `runs` (only the entity phase is, via `isEntityFrozen`
  TickRateManager.java:72-74 + ServerLevel.java:415), and
  `ServerChunkCache.tick` (:323-335) still calls `chunkMap.tick()` ->
  `sendChanges` (ChunkMap.java:1367). A synched-data value dirtied during
  the stepping iteration's entity phase therefore flushes on the NEXT frozen
  server iteration — which still arrives inside the same harness step window
  (`step()` closes only after the game_time poll + `quiet()`, and `quiet()`
  waits for the flush packets themselves). Consequence: an immediate
  broadcast (EntityEvent, ServerLevel.java:1263-1265) and the dirty flush of
  a value set in the SAME entity tick (Arrow.java:89-90 -> Arrow
  setPickupItemStack :56-59 -> updateColor :61-65) share one stamp.
- **Undead fixtures sun-burn in an open-sky daylight world** (observed
  2026-12-11 — the piercing witness's first stock run): `Mob.isSunBurnTick`
  (Mob.java:556-569) ignites a mob when `canSeeSky` (SKY light layer >= 15,
  BlockAndLightGetter.java:18-20) in daylight; burning damages 1.0 per 20
  ticks (Entity.java:586-588) and emits onFire DamageEvents with
  cause/direct -1 (Entity.java:587) — these polluted the per-zombie damage
  counts. Fix: one stone block above each zombie column (sky layer -> 0).
  Players never sun-burn; creepers/llamas are not undead.
- **`/summon` NBT silently resets `acceleration_power` to the 0.1 default**
  (observed 2026-12-11 — the wind-charge witnesses' first stock run):
  `AbstractHurtingProjectile.readAdditionalSaveData` (:165-168) does
  `accelerationPower = input.getDoubleOr("acceleration_power", 0.1D)` — and
  `/summon` applies the NBT through that method. A summoned wind charge
  therefore LOSES the `AbstractWindCharge` constructors' 0.0 (:36,42,47)
  unless the NBT pins `acceleration_power:0.0d`: observed Motion z
  1.0 -> 2.7000000000000015 after 17 additive f64 steps of +0.1 (exact),
  and the maxY+30 explode center 350.6 = 349.5 + 1.1 (one accel step before
  the first move — the tick order is [explode check] -> [applyInertia] ->
  [move], AbstractHurtingProjectile.java:102-120 + AbstractWindCharge
  :152-161). The dragon fireball is UNAFFECTED in intent: its natural
  acceleration IS 0.1 (field default :29, no override) — its witnesses pass
  `None` (key omitted, default applies). The three wind-charge witnesses pin
  `Some(0.0)` (thrown-charge physics).
- **A projectile's `push()` no-op does NOT shield it from water currents**
  (observed 2026-12-11 — the wind-charge motion witness's second stock run:
  final Motion z 1.028 instead of 1.0; drift **+0.028 = 2 x 0.014 EXACTLY**,
  the fluid-push scale constant). Chain: `Entity.baseTick` ->
  `updateFluidInteraction` (Entity.java:577 -> :1772-1797) calls
  `fluidInteraction.applyCurrentTo(WATER, this, 0.014D)` for every
  `isPushedByFluid()` entity in water — and `isPushedByFluid()` defaults
  TRUE (Entity.java:3626-3628); the wind-charge chain never overrides it
  (contrast `AbstractArrow.java:382-384`: `!isInGround()`).
  `EntityFluidInteraction.CurrentAccumulator.applyTo` (:254-275) then writes
  `entity.addDeltaMovement(normalize(flow)·0.014)` — a channel that BYPASSES
  `push()` (which `AbstractWindCharge.java:102` no-ops) entirely.
  `FlowingFluid.getFlow` (FlowingFluid.java:59-95) derives flow from
  NEIGHBOR HEIGHT DIFFERENCES and accumulates only `flowX`/`flowZ` (:60-61 —
  never y), so a balanced static column contributes zero flow — but the
  fixture's water sources spread into flowing frontier cells during the
  stepped ticks, and those push. Consequences pinned in the witness: the
  per-tick cap is the mechanism's own constant (0.014, normalized·scale —
  the 0.0045 floor rule cannot fire when z-motion >= 0.003), y is NEVER
  pushed (no vertical flow component; no gravity), and the EXACT law is
  carried by the guaranteed-air region (z <= 6.5: the fluid box can only
  touch block 6 there, and no water cell can exist at z <= 6 before spread
  generation 2).
- **Player health is difficulty- and food-dependent** (observed 2026-12-11:
  shulker victim Health 17.833334 instead of 16.0 — decomposition exact):
  (1) `Player.hurtServer` (:689-703) scales `scalesWithDifficulty` sources —
  on EASY `damage = min(d/2 + 1, d)` (mob_projectile caused by a shulker is
  `WHEN_CAUSED_BY_LIVING_NON_PLAYER`, DamageSource.java:100-117: 4.0 -> 3.0);
  (2) `FoodData.tick` (:51-59, called every player tick,
  ServerPlayer.java:750) heals `min(saturation, 6)/6` every 10 ticks while
  `natural_health_regeneration` (DEFAULT TRUE, GameRules.java:57) and the
  player is hurt with food 20 + saturation > 0 — a fresh player's saturation
  is 5.0 (FoodData.java:88) so +5/6 per event, with NO difficulty check in
  this branch. 17.0 + 5/6 = 17.833334 exactly. The shulker witness pins the
  fixture (difficulty normal + gamerule off) so Health = 20 - 4.0 = 16.0 is
  deterministic regardless of hit->read elapsed ticks.

## Coverage

| Contract | Row IDs | Tests (SmolMC / stock) | Key assertions |
|---|---|---|---|
| Arrow crit-flag reset on block hit | J11 dual | `crit_arrow_embedding_resets_the_crit_flag` / `stock_...` | crit bit (index 8, 0x01) set BEFORE the embed flush E; the E packet (index 10 = true) ALSO carries index 8 with 0x01 CLEAR (AbstractArrow.java:610,612; one SetEntityData per entity tick) |
| Piercing multi-mob flight | J12 dual | `piercing_arrow_hits_three_zombies_and_discards_on_the_fourth` / `stock_...` | launch vel ~ (0,0,3.15) within the spread bound; exactly 3 DamageEvents `(arrow, shooter, direct=arrow)` on zombies 0..2; zombie 3 untouched (discard-before-hurt :470-473); never IN_GROUND; removed <= 20 ticks; stock-only: save-NBT Health 9..14 (hits) / 20.0 (miss) + arrow-count index **12** never non-zero (:498-500; DATA_ARROW_COUNT_ID is the fifth LivingEntity defineId — LivingEntity.java:184-190, see the layout correction below) |
| Tipped-arrow 600-tick expiry | J13 dual | `tipped_arrow_embed_expires_at_six_hundred_ticks_with_a_plain_pickup` / `stock_...` | tipped color (index 11 != -1) before E; NO event 0 before E+599 (STRICT lower bound, proven by the 8-step early check); event 0 within [E_tip+599, E_tip+601] (the documented intra-world-tick ordering ambiguity — the committed shakeTime gate uses the same bounded-window shape); plain control never emits event 0 and never carries a non -1 color; revert (index 11 = -1) stamped EXACTLY event_tick (the frozen-iteration flush lands inside the event's own step window — see Observation facts); both arrows alive at the revert step; pickup = TakeItem(self, 1) + a PLAIN arrow stack (no potion_contents component) |
| Bolt lifecycle | J27 dual | `lightning_bolt_syncs_and_discards_within_the_flash_lifecycle` / `stock_...` | exactly one AddEntity; removal within [S+4, S+45] (source-derived 5..39 entity ticks + +-1 alignment; LightningBolt.java:41,52,105-131) |
| Creeper charge | J27 dual | `lightning_bolt_charges_a_creeper_in_the_strike_box` / `stock_...` | index 17 = true within [S, S+6] (LightningBolt.java:135-153 box; Creeper.java:208-212) |
| Lightning rod | J27 dual | `lightning_bolt_powers_a_lightning_rod_and_releases_it_after_eight_ticks` / `stock_...` | powered=true within 6 steps of S; release lag in [4, 14] steps (8-tick scheduleTick, LightningRodBlock.java:70-88) |
| Copper cleaning | J27 dual | `lightning_bolt_cleans_oxidized_copper_at_the_strike_position` / `stock_...` | oxidized -> **copper_block** within 6 steps (WeatheringCopper.getFirst walks PREVIOUS to the UNAFFECTED head — progressMapping maps unaffected->exposed->weathered->oxidized, WeatheringCopperCollection.java:152-156; LightningBolt.java:198-219) and STAYS copper_block 2 more steps |
| Wind-charge flight law | J23 | SmolMC throw rows (masked) + `stock_wind_charge_motion_summon_flies_constant_velocity_in_air_and_water_never_ignites` | stock (velocity-change bound — post fluid-push finding, see Observation facts): guaranteed-air samples (END z <= 6.5) every per-tick z-delta EXACTLY 1.0 ±1e-9; every consecutive-delta change <= 0.014 (the fluid-current push cap — `addDeltaMovement` bypasses the `push()` no-op; Entity.java:1787, EntityFluidInteraction.applyTo :254-275); y EXACTLY 65.5 (getFlow has no y-component, FlowingFluid.java:60-61); final Motion within 1.0 ±0.014·k; >= 3 samples inside the water column (liquid branch exercised); no ON_FIRE / explode / removal (AbstractWindCharge.java:36-47,140-147; AbstractHurtingProjectile.java:102-120) |
| Wind-charge explode geometry | J23 | SmolMC throw row (masked) + `stock_wind_charge_block_hit_explodes_a_quarter_block_out_of_the_hit_face` | stock: EXACTLY one Explode, center (0.5, 65.5, 9.75) +-1e-9 (hitLoc + 0.25·unitNormal, :107-118), radius 1.2, removal [E, E+2] |
| Wind-charge maxY+30 | J23 | `stock_wind_charge_explodes_thirty_blocks_above_max_y` | Explode center EXACTLY (0.5, 350.5, 0.5) (threshold blockY > 349 = maxY(319)+30; dimension_type/overworld.json height 384, min_y -64; :155-163) |
| Dragon fireball flight law | J21 | `stock_dragon_fireball_motion_summon_flies_with_the_hurting_projectile_law_and_never_ignites` | recurrence d' = (d + 0.1)·0.95F ± 1e-9 (inherited accel 0.1 double / air inertia **0.95F widened at the call site** `:118 (double) inertia` = 0.9500000190734863 — NOT the double 0.95; no DragonFireball override), every delta in (0, 1.91) (widened fixed point ~1.9000008), x/y pinned, no ON_FIRE / explode / removal |
| Dragon fireball hit -> cloud | J21 | `stock_dragon_fireball_hit_discards_and_spawns_an_area_effect_cloud` | removal on hit; NO direct damage (no onHitEntity override); area_effect_cloud AddEntity within [removal-1, removal+1] at the RE-TARGETED victim position (DragonFireball.java:51-62); levelEvent 2006 data 1 |
| Shulker bullet homing | J24 | `stock_shulker_bullet_homes_onto_its_target_dealing_four_and_levitation` | bullet AddEntity data = shulker id (owner); displacement >= 0.3 in 10 steps (steering is the ONLY motion source); exactly one DamageEvent (mob_projectile, causing=shulker, direct=bullet) read from the OBSERVER's window (DamageEvent IS tracker-broadcast, ServerLevel.java:1269); levitation amplifier 0 duration 200 read from the VICTIM's OWN connection window (UpdateMobEffect is NOT tracker-broadcast — ServerPlayer.onEffectAdded :1850-1853); victim Health EXACTLY 16.0 = 20 - 4.0 under the pinned fixture (difficulty normal + natural_health_regeneration false — see Observation facts); removal [hit, hit+2] |
| Llama spit flight law | J25 | `stock_llama_spit_follows_the_drag_point_nine_nine_gravity_law` | real angered llama (punch + 12-block repositioning before the ~41-tick first shot); >= 3 server-side samples forming >= 2 pairs of d' = 0.99·d + (0,-0.06,0) +-1e-9 (LlamaSpit.java:35-67); removal <= 16 steps after spawn |
| Dragon-fireball SmolMC mask | J21 | `dragon_fireball_motion_summon_is_a_documented_smolmc_setup_mask` | `/summon` rejected (`commands.summon.failed` — `Summoned` enum has no variant, handlers.rs:854-912) -> feedback timeout panic = the mask |
| Shulker SmolMC mask | J24 | `shulker_bullet_witness_is_a_documented_smolmc_setup_mask` | `fixture_mob("shulker")` -> MISSING FUNCTIONALITY panic (MobKind has no shulker) |
| Llama spit flight law (former mask) | J25 | `llama_spit_witness_flight_law_executes_on_smolmc` | former `fixture_mob("llama")` MISSING mask RENAMED/CONVERTED (OP-14A/R5, 2026-12-20): llama IS rostered (mobs.rs:91-93/:195) + bare `llama_spit` summon (handlers.rs:1342); the row now EXECUTES the drag×0.99 / gravity−0.06 recurrence on SmolMC — GREEN parity; removal terminal stock-carried |

## STATUS (SmolMC side, run 2026-12-11 12:21, log `edge_proj3_run_smolmc.log`, exit 101)

1 passed / 11 failed / 14 ignored (stock) — 2.09 s. Every red is at its
INTENDED assertion or precondition; no fixture/harness accidents.

| Row | Result | Classification |
|---|---|---|
| `lightning_bolt_syncs_and_discards_within_the_flash_lifecycle` | **PASS** | parity control GREEN (SmolMC's life/flashes mirror, replication/entities.rs:430-517, matches the 5..39-window) |
| `crit_arrow_embedding_resets_the_crit_flag` | red | PARITY FAILURE — SmolMC sends NO SetEntityData for arrows at all (no ID_FLAGS, no IN_GROUND); the embed itself works (EntityPositionSync z 0.5->3.5->4.24, EntityMotion -> (0,0,0), `entity.arrow.hit` sound) -> ENT-edge_proj3-01 |
| `piercing_arrow_hits_three_zombies_and_discards_on_the_fourth` | red | SETUP MASK — no crossbow arm in SmolMC's use-item dispatch (replication/combat.rs:4493 matches only `pvp::Item::Bow`) -> ENT-edge_proj3-02 |
| `tipped_arrow_embed_expires_at_six_hundred_ticks_with_a_plain_pickup` | red | PARITY FAILURE — the `/give` component form WAS accepted; the arrow fired; the IN_GROUND anchor is unreachable (same missing arrow synched-data channel) -> ENT-edge_proj3-01 |
| `lightning_bolt_charges_a_creeper_in_the_strike_box` | red | PARITY FAILURE — SmolMC lightning sim documents "no ... mob conversions" (replication/entities.rs sim_tick_lightning doc; damages PLAYERS only) -> ENT-edge_proj3-03 |
| `lightning_bolt_powers_a_lightning_rod_and_releases_it_after_eight_ticks` | red | PARITY FAILURE — same documented LIMITS (no rods) -> ENT-edge_proj3-03 |
| `lightning_bolt_cleans_oxidized_copper_at_the_strike_position` | red | PARITY FAILURE — same documented LIMITS (no copper) -> ENT-edge_proj3-03 |
| `wind_charge_throw_flies_at_constant_velocity_without_self_ignition` | red | SETUP MASK — no wind-charge item-use implementation (no `Item::WindCharge`; no ThrowableKind variant; zero runtime spawn sites) -> ENT-edge_proj3-02 |
| `wind_charge_throw_block_hit_explodes_a_quarter_block_off_the_face` | red | SETUP MASK — same gap -> ENT-edge_proj3-02 |
| `dragon_fireball_motion_summon_is_a_documented_smolmc_setup_mask` | red (by design) | documented mask — `/summon` feedback timeout |
| `shulker_bullet_witness_is_a_documented_smolmc_setup_mask` | red (by design) | documented mask — fixture_mob MISSING FUNCTIONALITY |
| `llama_spit_witness_flight_law_executes_on_smolmc` | **PASS** | executed GREEN parity (OP-14A/R5 2026-12-20 — former vacuous mask converted; llama rostered mobs.rs:195 + bare llama_spit summon handlers.rs:1342; recurrence delta'=0.99·d−0.06 within quantisation bound 3/4096; mutation K1 kill `mutation-oc_lup1y`) |

Stock-side results: see the STOCK RESULTS section below (filled from
`edge_proj3_run_stockA4.log` / `edge_proj3_run_stockB.log`).

## Defects

| ID | Class | Test(s) | Vanilla expectation + source | Observed SmolMC | Repro |
|---|---|---|---|---|---|
| ENT-edge_proj3-01 | MISSING | `crit_arrow_embedding_resets_the_crit_flag` (J11), `tipped_arrow_embed_expires_at_six_hundred_ticks_with_a_plain_pickup` (J13) | `AbstractArrow.setCritArrow` (:798-815) dirties ID_FLAGS (index 8); `onHitBlock` (:591-616) sets IN_GROUND (:610) + clears crit (:612) in ONE entity tick -> one SetEntityData at E = T+1; Arrow.java:88-91 expiry + :90 pickup revert dirty index 11 | SmolMC sends NO SetEntityData for arrows AT ALL across the whole embed window (25 ticks): no index 8 (neither the pre-spawn crit bit nor the reset), no index 10, no index 11 — the arrow's synched-data channels are unimplemented; the embed is observable only via EntityPositionSync/EntityMotion + the hit sound | `edge_proj3_run_smolmc.log` (both panics quote the event windows) |
| ENT-edge_proj3-02 | MISSING | `piercing_arrow_hits_three_zombies_and_discards_on_the_fourth` (J12), `wind_charge_throw_flies_at_constant_velocity_without_self_ignition`, `wind_charge_throw_block_hit_explodes_a_quarter_block_off_the_face` (J23) | CrossbowItem.use (:64-80): loaded fire -> performShooting (vel 3.15); WindChargeItem.use (:29-44): spawnProjectileFromRotation pow 1.5 uncertainty 1.0 | (a) SmolMC's use-item dispatch has NO crossbow arm (replication/combat.rs:4493 matches only `pvp::Item::Bow`) — the loaded crossbow launches nothing (0 arrows in the window); (b) no wind-charge item-use path exists at all (no `Item::WindCharge` constant in protocol-777/src/items.rs; ThrowableKind (replication/entities.rs:66-72) = EnderPearl/Snowball/Egg/SplashPotion/FireCharge only; grep: zero wind-charge spawn sites in runtime code) — `use_item` is a silent no-op (empty event window) | `edge_proj3_run_smolmc.log`; stock witnesses carry both contracts |
| ENT-edge_proj3-03 | MISSING | `lightning_bolt_charges_a_creeper_in_the_strike_box`, `lightning_bolt_powers_a_lightning_rod_and_releases_it_after_eight_ticks`, `lightning_bolt_cleans_oxidized_copper_at_the_strike_position` (J27 companions) | `LightningBolt.tick` box (:135-153) -> `Creeper.thunderHit` (:208-212 DATA_IS_POWERED); `powerLightningRod` (:72-81) + LightningRodBlock.onLightningStrike (:70-88, 8-tick release); `clearCopperOnLightningStrike` (:198-219) -> WeatheringCopper.getFirst (oxidized -> **copper_block**, the UNAFFECTED head — progressMapping unaffected->exposed->weathered->oxidized, WeatheringCopperCollection.java:152-156; the earlier "oxidized -> exposed" note in this slice missed the unaffected->exposed edge and was corrected after the stock witness stayed red) | SmolMC's lightning sim damages PLAYERS only and documents "LIMITS: no fire blocks, lightning rods, copper or mob conversions" (replication/entities.rs sim_tick_lightning doc) — the fixtures all set up correctly (rod/copper visible via /setblock, creeper fixture-spawned, bolt AddEntity observed at S=2) and the behavioral assertions never observe a change | `edge_proj3_run_smolmc.log`; stock sides carry the contracts |

## Open questions / Uncovered (consolidated — validator gate-1 findings, 2026-12-11)

These are branches/claims this slice does NOT independently pin. They are
listed so the parent can confirm coverage elsewhere or schedule follow-up;
none is a weakened assertion (every red row under Defects is a documented
SmolMC defect, and every stock witness is green on its stated contract).

1. **J13 tipped-window alignment — "until pinned" (+601 slack).** The event-0
   window is `[E_tip+599, E_tip+601]`; the observed event lands at E_tip+600.
   The +599 lower bound is STRICT (proven by the 8-step early check: no event
   before E+599), but the +601 UPPER bound carries one tick of slack that is
   NOT independently pinned — it absorbs the intra-world-tick ordering
   ambiguity (inGroundTime reaches 600 at T+600, Arrow.java:88-89; the
   committed shakeTime gate uses the same bounded-window shape). Tightening it
   would require the exact entity-tick vs world-tick flush ordering pinned.

2. **Wind entity-hit / no-deflect grace + lightning damage-box — "combat-
   covered" claims.** The wind-charge BURST damage/knockback IS named:
   `combat/damage_types_deep.rs::wind_charge_launches_applies_upward_knockback_
   without_explosion_damage` (see Scope and dedup). The wind-charge 5-tick
   no-deflect grace (`WindCharge.java:29,46-55`) and the general lightning
   damage-box (`LightningBolt.tick` :135-153 -> thunderHit on entities in the
   box) are claimed combat-covered in the slice LIMITS but NO specific
   committed row is re-named/re-verified in this area doc — marked OPEN for
   the parent to confirm (the creeper-charge row here covers only the
   DATA_IS_POWERED flag, not the damage).

3. **Dragon fireball owner-hit skip (`DragonFireball.java:33-35`).** The onHit
   cloud/re-target branch is guarded by
   `hitResult.getType() != ENTITY || !ownedBy(hitEntity)` — so a fireball that
   hits an entity that OWNS it (its own owner) SKIPS the cloud branch. The
   motion/hit witnesses use a no-owner Motion summon + a non-owner victim, so
   the owner-hit skip path is uncovered.

4. **Shulker block-hit sound/particle (`ShulkerBullet.java:322-326`).**
   `onHitBlock` sends EXPLOSION particles + plays SHULKER_BULLET_HIT. The
   homing witness asserts displacement/damage/levitation, not the block-hit
   sound/particle (client-side; not asserted).

5. **Arrow NBT-PierceLevel setup path (`AbstractArrow.java:698`).**
   `setPierceLevel(input.getByteOr("PierceLevel", 0))` — an arrow's pierce
   level can be set via summon NBT. The piercing witness uses the crossbow +
   Piercing-enchantment path, not the NBT setup path; the latter is uncovered.

6. **Shulker homing constants 1.025 / 0.2 unpinned
   (`ShulkerBullet.java:210-214`).** The target-velocity ramp
   (`targetDelta * 1.025D`, clamped ±1.0, :210-212) and the steering factor
   (`(targetDelta - movement) * 0.2D`, :214) are asserted only BEHAVIORALLY
   (displacement >= 0.3, damage, levitation) — the exact constants are not
   pinned, so a regression in either would not be caught here.

### Deferred bytes-changing fixes (follow-up — NOT applied in this doc-only pass)

Editing these changes hash-validated staged `.rs` bytes and would force a
diff-level re-audit + re-validation, so they are recorded here instead (per
the E3 guardrail). The area doc already carries the CORRECT witness names /
index layout, so no information is lost.

- **Stale witness names in `edge_proj3_smolmc.rs` mask-row doc comments:**
  :1652 cites `stock_shulker_bullet_homes_and_applies_levitation` (actual:
  `stock_shulker_bullet_homes_onto_its_target_dealing_four_and_levitation`)
  and :1664 cites `stock_llama_spit_follows_the_drag_gravity_law` (actual:
  `stock_llama_spit_follows_the_drag_point_nine_nine_gravity_law`). The
  Coverage table (:214-215) already uses the correct names.
- **"39" -> "36" lifecycle tick-count in test message strings**
  (`edge_proj3_smolmc.rs`:887,903,945-946,961): the flash-lifecycle bound
  messages say "39 entity ticks" where the validator's source-derived bound is
  36; left unchanged to preserve staged bytes (gate-1 ACCEPT did not require
  the edit).
- **`edge_proj3_support.rs` header LivingEntity.java range** (cited :325-332)
  is imprecise for the synched-index derivation; a header-comment fix would
  change support.rs bytes — deferred with the above.
- **INFO citation precision** (tipped-pickup "three"->"four" wording, the
  `handlers.rs` package path at Coverage :216, and the ServerEntity
  sendDirtyEntityData/packDirty :81-101 citation) — located in `.rs` comments
  or not re-derivable doc-only; deferred to the same bytes-changing pass.
- **Pierce witness latent sun-burn flake (found by the E2 M10 mutation
  control, 2026-12-11).** The first M10 mutant run failed at "zombie 0 ... hit
  EXACTLY once" with `got.len()=2` — a type-31 onFire DamageEvent (sun-burn)
  polluted zombie 0 BEFORE the mutation's deterministic zombie-3 effect. The
  stone sun-burn shield (`edge_proj3_smolmc.rs`:268-270, one block at
  `[0,67,3+2n]`) drops the SKY layer to 0 in general (the E1 consolidated
  baseline passed clean), but a fresh-server re-run showed the contamination
  is a NON-DETERMINISTIC lighting race at fixture setup, not a deterministic
  shade gap: the re-run's run 1 produced the clean "zombie 3 (#6) ... EXACTLY
  once" kill. A more robust shield (e.g. settle the lighting before the
  zombies' first `isSunBurnTick`, or roof the whole lane) would remove the
  flake; it changes smolmc.rs bytes, so it is deferred to the same
  bytes-changing pass. Until then the pierce stock witness carries a small
  sun-burn flake risk (observed ~1 in several runs).

## LivingEntity synched-index layout — CORRECTED (evidence 2026-12-11)

The earlier note in this slice (carried over from the committed pvp
divergence report) claimed "unz-derived health=13, arrow-count=11". BOTH
figures are contradicted by two independent sources:

1. **unz declaration order** — `LivingEntity.java:184-190` defines the seven
   LivingEntity accessors in order: flags=8, **health=9**, particles=10,
   ambience=11, **arrow_count=12**, stinger=13, sleeping=14 (Entity base
   0..=7 per `Entity.java:257-271`; Mob adds MOB_FLAGS=15).
2. **Observed stock wire** (`edge_proj3_run_stockB.log`, piercing witness):
   zombie HEALTH arrives at index **9** (`(9, Float(19.0))`, t104) and arrow
   PIERCE_LEVEL at index **9** (`(9, Byte(2))` AddEntity pairing sync —
   `AbstractArrow.java:67-69` declaration order: ID_FLAGS=8, PIERCE_LEVEL=9,
   IN_GROUND=10; the crit/tipped witnesses' `(8, Byte(1))` / `(10, Bool)` /
   `(11, Int)` packets corroborate the same mapping).

Consequence: SmolMC's health index 9 (`protocol-777/src/pvp.rs:428-437`)
MATCHES vanilla — there is no health-index divergence. The J12 row's
arrow-count assertion now uses index **12** (stock-only; the SmolMC side
keeps the layout-neutral DamageEvent/removal/IN_GROUND assertions).

## STOCK RESULTS (run 2026-12-11, stock vanilla 26.3 reference server)

Batch A (long witnesses, `--test-threads=1`, log
`edge_proj3_run_stockA4.log`, **exit 0 — 3 passed / 0 failed**, 230.64 s):

| Witness | Result | Note |
|---|---|---|
| `stock_tipped_arrow_embed_expires_at_six_hundred_ticks_with_a_plain_pickup` | **PASS** | event 0 observed at E_tip+600 (inside the [E+599, E+601] window); revert (index 11 = -1) stamped EXACTLY event_tick (same step window — the frozen-iteration flush, Observation facts); pickup = plain arrow stack |
| `stock_shulker_bullet_homes_onto_its_target_dealing_four_and_levitation` | **PASS** | under the pinned fixture (difficulty normal + natural_health_regeneration false): Health EXACTLY 16.0; levitation read from the victim's own connection window |
| `stock_llama_spit_follows_the_drag_point_nine_nine_gravity_law` | **PASS** | recurrence constant `0.99F` widened to double (0.9900000095367432, LlamaSpit.java:58 `(double)` cast) — residual < 1e-12 |

Batch A history: the first run (`edge_proj3_run_stockA.log`, exit 101) failed
all three for TEST-SIDE reasons, each root-caused in source and fixed without
weakening any contract: (1) the tipped revert was expected at event_tick+1 but
vanilla flushes it on the next frozen server iteration — inside the SAME step
window (TickRateManager.java:63-68 + ServerChunkCache.java:323-335); (2) the
shulker levitation packet travels on the VICTIM's own connection
(ServerPlayer.java:1850-1853), and the health read drifted to 17.833334 =
(20 - 3.0 easy-scaled) + 5/6 saturation regen EXACTLY (fixture pinned, see
Observation facts); (3) the llama recurrence used the double 0.99 instead of
the float 0.99 widened at the call site (missed the first pair by 1.145e-9 =
d·9.5367e-9 exactly).

Batch B (11 witnesses, `--test-threads=2`, log `edge_proj3_run_stockB.log`,
exit 101 — **7 passed / 4 failed**, 97.54 s):

| Witness | Result | Note |
|---|---|---|
| `stock_crit_arrow_embedding_resets_the_crit_flag` | **PASS** | — |
| `stock_lightning_bolt_syncs_and_discards_within_the_flash_lifecycle` | **PASS** | — |
| `stock_lightning_bolt_charges_a_creeper_in_the_strike_box` | **PASS** | — |
| `stock_lightning_bolt_powers_a_lightning_rod_and_releases_it_after_eight_ticks` | **PASS** | — |
| `stock_dragon_fireball_motion_summon_flies_with_the_hurting_projectile_law_and_never_ignites` | **PASS** | float-widened inertia `(d+0.1)·0.95F` recurrence confirmed |
| `stock_dragon_fireball_hit_discards_and_spawns_an_area_effect_cloud` | **PASS** | — |
| `stock_piercing_arrow_hits_three_zombies_and_discards_on_the_fourth` | red → FIXED, re-run pending (B2') | zombies SUN-BURNED (open sky + daylight): onFire events polluted the per-zombie counts; shade fix + arrow-count index 11→12 (see the layout correction above) |
| `stock_wind_charge_motion_summon_flies_constant_velocity_in_air_and_water_never_ignites` | red → FIXED, re-run pending (B2') | `/summon` NBT reset acceleration_power to 0.1 (Observation facts); fixture now pins 0.0 |
| `stock_wind_charge_explodes_thirty_blocks_above_max_y` | red → FIXED, re-run pending (B2') | same artifact (explode center 350.6 = 349.5+1.1); pin restores 350.5 |
| `stock_wind_charge_block_hit_explodes_a_quarter_block_out_of_the_hit_face` | **PASS** (pre-pin fixture) | geometry contract is speed-independent; re-verified on the pinned fixture in B2' |
| `stock_shulker_bullet_homes_onto_its_target_dealing_four_and_levitation` | see batch A | — |

Batch B2' (4 witnesses: pierce + the three wind charges, `--test-threads=2`,
log `edge_proj3_run_stockB2.log`, exit 101 — **3 passed / 1 failed**,
41.11 s): pierce **PASS** (shade fix + arrow-count index 12 confirmed — the
3-hit-then-discard pattern held), maxY+30 **PASS** (accel pin restored
350.5), block-hit **PASS** (geometry contract speed-independent, re-verified
on the pinned fixture). Motion **FAIL**: final Motion z 1.028 — root-caused
to the fluid-current push (Observation facts: `addDeltaMovement` bypasses
the `push()` no-op; 0.028 = 2 x 0.014 exactly).

Batch C (motion only, 1 thread, `edge_proj3_run_stockC.log`, exit 101 —
**0/1**, 21.29 s): the first split-region attempt bounded each per-tick
delta by 1.0 ± 0.014, but the samples exposed the **CUMULATIVE-VELOCITY
physics** — deltas `1.0 x10` (air + the balanced static column), `1.014`
(one push at the column's end), then `1.028 x4` (constant post-push
velocity sustained PAST the water — no drag decays it). The fluid push
changes the VELOCITY (≤0.014/tick) and inertia 1.0 carries it forward, so
the absolute delta is NOT bounded by 1.0 ± 0.014. Fix: bound the
consecutive-delta CHANGE (|delta[i] − delta[i−1]| ≤ 0.014) + keep the
guaranteed-air region (END z ≤ 6.5) exact + the cumulative final-Motion
bound 1.0 ± 0.014·k. Re-run: batch E.

Batch D (copper only, 1 thread, `edge_proj3_run_stockD.log`, exit 0 —
**1/1 PASS**, 13.34 s): the corrected expected state `copper_block` (the
UNAFFECTED head of the weathering chain — `progressMapping` maps
unaffected→exposed→weathered→oxidized, WeatheringCopperCollection.java
:152-156; `getFirst(oxidized)` walks PREVIOUS oxidized→weathered→exposed→
unaffected→null) is CONFIRMED by the stock witness. The earlier "exposed"
derivation missed the unaffected→exposed edge; the witness correctly stayed
red until this correction.

Batch E2 (motion only, 1 thread, `edge_proj3_run_stockE2.log`, exit 0 —
**1/1 PASS**, 22.77 s): the velocity-change bound is CONFIRMED. The
guaranteed-air region (END z ≤ 6.5) holds delta EXACTLY 1.0; every
consecutive-delta change stays ≤ 0.014 (the fluid-push cap); y stays
EXACTLY 65.5; the final Motion lands within 1.0 ± 0.014·k. The observed
delta sequence (1.0 ×10, 1.014, 1.028 ×4) matches the cumulative-velocity
model exactly.

**ALL 14 STOCK WITNESSES VALIDATED (0 failures remaining):** A4 tipped /
shulker / llama (3) · B crit / lifecycle / creeper / rod / dragon-motion /
dragon-hit / wind-block-hit (7) · B2' pierce / wind-maxY (2, block-hit
re-verified) · D copper (1) · E2 wind-motion (1). The SmolMC side is
re-validated separately (`edge_proj3_run_smolmc2.log`) after the smolmc.rs
edits (copper expected-state, pierce arrow-count index + shade fixture).

## Run evidence

- Build: `edge_proj3_build0.log` (exit 101 — 4 format/type errors + 3
  warnings, all fixed), `edge_proj3_build2.log` (exit 0 — 26 tests listed).
- SmolMC rows: `edge_proj3_run_smolmc.log` (exit 101; 1 pass / 11 red /
  14 ignored; 2.09 s) — RE-VALIDATED after the smolmc.rs edits (copper
  expected-state, pierce arrow-count index + shade fixture) by
  **`edge_proj3_run_smolmc2.log`** (exit 101; **1 pass / 11 red / 14
  ignored — IDENTICAL**, confirming the edits changed no SmolMC outcome:
  they live in stock-contract paths or upstream-failing rows).
- Stock batch A history: `edge_proj3_run_stockA.log` (first run, exit 101 —
  3 test-side failures, root-caused below), `edge_proj3_run_stockA2.log`
  (compile errors from the fixes, exit 101 — fixed), `edge_proj3_run_stockA3.log`
  (exit 101 — tipped/shulker model corrections still incomplete),
  `edge_proj3_run_stockA3.stalled-v4.log` (v4.0 driver stall: the fallback
  bound was coded 60000 instead of attr_run.sh's documented 61500 — fixed in
  v4.1), **`edge_proj3_run_stockA4.log` (FINAL: exit 0 — 3/3 pass)**.
- Stock batch B: **`edge_proj3_run_stockB.log`** (exit 101 — 7/11 pass;
  4 test-side failures, all root-caused in source and fixed: sun-burn
  pollution + arrow-count index + the `/summon` acceleration_power artifact).
  Re-runs of the fixed witnesses: **`edge_proj3_run_stockB2.log`** (exit 101
  — pierce/maxY/block-hit PASS, motion still red → fluid-push diagnosis),
  **`edge_proj3_run_stockC.log`** (motion, exit 101 — cumulative-velocity
  physics exposed → velocity-change bound), **`edge_proj3_run_stockD.log`**
  (copper, **exit 0 — PASS**), **`edge_proj3_run_stockE2.log`** (motion,
  **exit 0 — PASS**). All 14 stock witnesses now green.
- Mutation/negative control: `edge_proj3_mut.log` (throwaway copy
  `ent-proj3-mut`; target = the lightning-lifecycle LOWER bound inverted
  `removed >= s + 4` -> `>= s + 46` on the one SmolMC row that PASSES, whose
  observed removal tick lies in [S+4, S+45] — the inverted bound is
  self-contradictory with the row's own upper bound, so the run MUST fail
  with the inverted message. The crit-reset row was rejected as a target: it
  already red-fails at an upstream precondition, so inverting it could not
  change the outcome — a vacuous control). Deliverable hashes re-verified
  unchanged after the copy is destroyed.
- Gates: memory-gate-first + shared `build.lock` (mkdir/retry/rmdir),
  `CARGO_BUILD_JOBS=2 nice -n 10`, fallback admission per the documented
  attr_run.sh static-swap-occupancy condition — mem < **61500** (attr_run.sh
  :9,36: "still STRICTER than the directive's 62000 cap: 500MB margin") +
  swap non-increasing (every admission logged with both samples). The v4.0
  driver's 60000 bound was stricter than documented and stalled 20 min
  (stockA3.stalled-v4) — corrected to 61500 in v4.1 (13:43).
- Stale-lock removals (holder pid dead + zero cargo/rustc/build active, per
  protocol): 12:08:19 (60154), 13:49 (74612), 14:52:50 (82981), 14:56:39
  (83752), 15:08:11 (86208) — all attr_run.sh `exec`-trap losses. Live
  holders were NEVER preempted (e.g. the attr mutation run holding the lock
  since 15:47 — B2' queues behind it with an extended 5 h window).
