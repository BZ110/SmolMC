# entities-ent_stock_witness — gate-3 stock witnesses for the committed ENT batch

Slice: `ent-gate3-stock` (vl-author, EXPAND only). Files (new, registered in
the authoring copy's `entities/mod.rs` only — integration is the parent's):

- `crates/sessions/src/vanilla_likeness/entities/ent_stock_witness.rs`
  (module doc + Tier 1-1 + Tier 1-2)
- `crates/sessions/src/vanilla_likeness/entities/ent_stock_witness_arrows.rs`
  (Tier 2-3 ×2 + Tier 2-4 + Tier 2-5; split out when the module grew past
  the ~800-line guideline)
- registration lines (append after `mod edge_targets_wolf;` in
  `entities/mod.rs`): `mod ent_stock_witness;` and
  `mod ent_stock_witness_arrows;`

Cross-reference: [entities.md](entities.md) (ENT batch background); the E3
ranking this pass executed is §E3 of
local operational log (`entities/VALIDATION_ENT_BATCH.md`).

## Status

**AWAITING VALIDATION** (all witnesses; author self-review only — no
independent audit performed in this slice). Every witness is STOCK-ONLY
(`#[ignore = "requires stock vanilla 26.3"]`); the module's SmolMC-side run
shows **0 passed / 0 failed / 6 ignored** (`ent_stock_smol4.log`) — the
module is stock-only by design and the zero-test filter match is NOT a pass
(the `--ignored` run below is the evidence).

The committed designed reds stay red on SmolMC (untouched):
`fishing_deep::bobber_on_dry_ground_is_never_discarded_by_the_1200_life_rule`
(monotonic counter removes at cast+1200) and
`projectile_matrix::melee_attack_on_embedded_arrow_disconnects_with_invalid_entity_attacked`
(SmolMC silently ignores the attack). No existing file was edited; nothing
was written to the main checkout.

## Stock run evidence

| Run | Command | Result | Log |
|---|---|---|---|
| Tier 1-1 first pass | `test.sh …ent_stock_witness -- --ignored --test-threads=2` | 1/1 ok, 77.42 s | `scratchpad/entities/ent_stock_stock1.log` |
| Tier 1-2 | filter `…ent_stock_witness::stock_melee` | 1/1 ok, 13.92 s | `ent_stock_stock2.log` |
| Tier 2-3 ×2 | filter `…ent_stock_witness::stock_arrow` | 2/2 ok, 18.59 s | `ent_stock_stock3.log` |
| Tier 2-4 | filter `…ent_stock_witness_arrows::stock_embedded_arrow_pickup` | 1/1 ok, 14.46 s | `ent_stock_stock4.log` |
| Tier 2-5 | filter `…ent_stock_witness_arrows::stock_burning_arrow` | 1/1 ok, 10.27 s | `ent_stock_stock5.log` |
| **Full module (post-split)** | `test.sh vanilla_likeness::entities::ent_stock_witness -- --ignored --test-threads=2` | **6/6 ok, 75.55 s** | `ent_stock_stock6.log` |
| SmolMC side | same filter, no `--ignored` | 0 passed / 0 failed / 6 ignored | `ent_stock_smol4.log` |

Builds: `ent_stock_build0..7.log`. The isolated copy's `target/` was refreshed
with an APFS clone (`cp -cR`) of main's `target/vanilla-likeness-opt`
(work-order §workflow step 2): the clone's registry cache was reused — the
first build recompiled only 109 crates in 1m50 s (vs a full cold dependency
chain); subsequent incremental builds 26-45 s. Toolchain env from
`isolated_copy.sh --env` (main's `.tools/cargo`, `.tools/rustup`);
`VL_REFERENCE_ROOT=$REPO_ROOT` for the stock runs;
`CARGO_BUILD_JOBS=2 nice -n 10`; `build.lock` held for the whole pass.
Memory gates around the first build: swap 410-417 MB used (< 2,000), memused
≈ 61 GB (< 62,000).

## Coverage table

| # | Contract (committed SmolMC test pinned) | Witness | Key `unz/` citations | Stock result |
|---|---|---|---|---|
| 1-1 | `fishing_deep::bobber_on_dry_ground_is_never_discarded_by_the_1200_life_rule` (designed red: SmolMC removes at cast+1200) | `stock_bobber_on_dry_ground_persists_past_the_1200_life_boundary` | `FishingHook.java:164-172` (life rule), `:242-251` (gravity skip / FLYING zero-delta), `:260-274` (`shouldStopFishing`, `distanceToSqr <= 1024.0D`); `Entity.java:826-836,730-734,3968-3982` (authoritative zero-delta move clears `onGround`); REFERENCE.md finding #3 (live 26.3 oscillation) | **PASS** — no RemoveEntities for the hook across landing+1320 ticks (4×330 bulk chunks, tracked re-observed at every boundary), rod still in hand, distance gate precondition intact |
| 1-2 | `projectile_matrix::melee_attack_on_embedded_arrow_disconnects_with_invalid_entity_attacked` (designed red: SmolMC silently ignores) | `stock_melee_attack_on_embedded_arrow_disconnects_invalid_entity_attacked` | `ServerGamePacketListenerImpl.java:2091-2119` (range check → non-attackable `AbstractArrow` → `break label49` → `disconnect(invalid_entity_attacked)` at :2117); `AbstractArrow.java:793-796` (`isAttackable` = REDIRECTABLE_PROJECTILE); `unz/data/minecraft/tags/entity_type/redirectable_projectile.json` (fireball/wind_charge/breeze_wind_charge only); reach: `Attributes.java:24` + `AttackRange.java` `defaultFor`/`isInRange` (3.0 + 0.0 + 3.0 = 6.0) | **PASS** — attacking the embedded arrow disconnects with exactly `multiplayer.disconnect.invalid_entity_attacked`; positive trigger evidence: arrow stopped at the wall (x∈(3,5)) and eye-to-box distance < 6.0 asserted in-scenario |
| 2-3a | `projectile_matrix::arrow_water_column_applies_vanilla_water_inertia` (designed red: SmolMC applies 0.99 in water) — water half | `stock_arrow_water_column_lands_in_the_vanilla_water_inertia_band` | `AbstractArrow.java:230-233` (water inertia branch), `:840-841` (`getWaterInertia() = 0.6F`), `:263-265,276-277` (air drag 0.99F), `:357-358` (gravity 0.05), `:255` (`ClipContext.Fluid.NONE` — fluids are not colliders); `Projectile.java:169-171` (spread `triangle(0, 0.0172275·uncertainty)`); `BowItem.java` (`getPowerForTime`, `pow*3.0F`, uncertainty 1.0); `AbstractArrow.java:122` (spawn `getEyeY() − 0.1`); `Entity.java:1717-1719,1772-1784` (`wasTouchingWater` semantics); `EntityFluidInteraction.java:43-72` (deflated-box any-block overlap) | **PASS** — landing z inside the simulated vanilla band [19.63, 20.08] (sim [19.68, 20.03] ± M=0.05); the 0.99-in-water model band [29.52, 35.79] is disjoint with a 9.4-block gap |
| 2-3b | same committed test — air-control half | `stock_arrow_air_flight_lands_in_the_vanilla_air_drag_band` | as 2-3a, air branch (`getAirDrag() = 0.99F` for the whole flight) | **PASS** — landing z inside the simulated 0.99 band [29.47, 35.84] (sim [29.52, 35.79] ± M=0.05). Control row: excludes gross errors, NOT a fine 0.99-vs-1.0 discriminator (the no-drag band [30.13, 36.86] overlaps — documented in LIMITS) |
| 2-4 | `projectile_matrix::embedded_arrow_pickup_waits_out_seven_tick_shake_time` (designed red: SmolMC removed at embed+10) | `stock_embedded_arrow_pickup_waits_out_the_seven_tick_shake_time` | `AbstractArrow.java:608-611` (hit: delta zero, `IN_GROUND`, `shakeTime = 7`), `:200-202` (decrement), `:744-753` (`playerTouch` gate `(isInGround‖isNoPhysics) && shakeTime <= 0`), `:704-741` (`setOwner` override upgrades DISALLOWED→ALLOWED for a Player owner — player-fired arrows ARE pickup-allowed), `:67-69,144-146` (IN_GROUND = entity-data idx 10); `Player.java:459-485` (pickupArea `inflate(1.0,0.5,1.0)`); `LivingEntity.java:3551` (TakeItem broadcast); ordering: `ServerLevel.java:387` (chunkSource/sendChanges) BEFORE `:413` (entity tick), `ServerChunkCache.java:323-341` → `chunkMap.tick()` :335 → `ChunkMap.java:1332-1370` | **PASS** — embed anchor E observed via the dirty-data flush (E = hit tick T+1, derived): no TakeItem/RemoveEntities ≤ E+5 (strictly before the earliest legitimate opening E+6 = T+7); pickup (TakeItem collector=self amount=1 + RemoveEntities) ≤ E+9 (vanilla worst case E+7 = T+8 plus margin); touch-area overlap asserted as positive trigger evidence |
| 2-5 | `projectile_matrix::burning_arrow_entering_water_loses_on_fire_flag` (designed red: SmolMC never ignites — fluid↔arrow gap) | `stock_burning_arrow_entering_water_loses_the_on_fire_flag` | ignition: `LavaFluid.java:119-123` (`entityInside` → LAVA_IGNITE), `InsideBlockEffectType.java:14` (→ `Entity::lavaIgnite`), `Entity.java:660-663` (`!fireImmune()` → `igniteForSeconds(15)` → 300 ticks; `EntityType.java:499` + `EntityTypes.java:161`: arrows not fire-immune), `AbstractArrow.java:293` (path sweep `applyEffectsFromBlocks`); extinguish: `AbstractArrow.java:204-206` (`isInWaterOrRain` → `clearFire`), `Entity.java:705-707` (zero ticks), `:602-604` (flag refresh in `baseTick`, via `super.tick()` `AbstractArrow.java:271` → `Entity.tick` :539), `:257-258` (shared flags idx 0, FLAG_ONFIRE bit 0x01); survival: `Projectile.java:450-456` (`hurtServer` always false — lava/fire cannot kill an arrow) | **PASS** — FLAG_ONFIRE gained ≤ 15 ticks (draw-14/pitch-−3 trajectory crosses lava (0,65,3) at y≈65.5-65.7), cleared within (lit, lit+8] after crossing the water cells |

## Pinned vanilla constants (this pass, all from `unz/`)

- **Fishing persistence**: dry-ground bobber `life` oscillates {0,1} — the
  life check (`FishingHook.java:164-172`) precedes the authoritative
  zero-delta `move()` (`Entity.java:826-836,730-734,3968-3982`), so the
  1200-life discard is unreachable on dry ground while `shouldStopFishing`
  passes (`:260-274`). Stock confirmed persistence over landing+1320 ticks.
- **Melee disconnect key**: `multiplayer.disconnect.invalid_entity_attacked`
  (`ServerGamePacketListenerImpl.java:2117`); plain `minecraft:arrow` is not
  attackable (`AbstractArrow.java:793-796` +
  `redirectable_projectile.json` = fireball/wind_charge/breeze_wind_charge).
- **Drag bands**: water `0.6F` (`AbstractArrow.java:840-841`), air `0.99F`
  (`:276-277`), gravity `0.05D` (`:357-358`); per-tick recurrence
  `v_{k+1} = v_k·drag_k + (0,−0.05,0)` with `drag_k` selected by
  `wasTouchingWater` (`Entity.java:1717-1719,1772-1784`). Stock landing
  bands: water [19.68, 20.03], air [29.52, 35.79] (sim, M=0.05).
- **shakeTime gate**: `shakeTime = 7` on hit (`AbstractArrow.java:611`),
  decrement per tick (`:200-202`), gate `shakeTime <= 0` (`:745`) → opens
  T+7/T+8; with the sendChanges ordering (T+1 flush), the observed window is
  no-pickup ≤ E+5, pickup ≤ E+7 worst case (asserted with the committed
  test's E+9 margin shape).
- **Lava ignition + extinguish window**: `igniteForSeconds(15)` → 300 fire
  ticks (`Entity.java:660-663,685-694`); extinguish in water/rain
  (`AbstractArrow.java:204-206`), flag cleared in the same arrow tick's
  `baseTick` (`Entity.java:602-604`); observed window (lit, lit+8] held.

## Traps (learned this pass — reuse before re-deriving)

1. **Stock arrow position sync is `updateInterval(20)`**
   (`EntityTypes.java:161` + `ChunkMap.java:1287-1288` +
   `ServerEntity.java:147`): a free-flying arrow sends position packets only
   every 20 ticks plus event-driven `needsSync` packets (spawn/hits). The
   committed test's per-tick delta-RATIO measurement is NOT reproducible on
   stock; Tier 2-3 pins the same constants through the landing end-state
   (converged asymptote + simulated bands) instead. Any future stock
   projectile-physics witness must use this end-state pattern.
2. **sendChanges runs BEFORE entity ticks within a world tick**
   (`ServerLevel.java:387` → `ServerChunkCache.java:335` →
   `ChunkMap.java:1332-1370`, then `:413`): state set during world tick T's
   entity phase flushes at T+1. This makes the IN_GROUND metadata stamp E
   exactly T+1 for an embedding hit — the Tier 2-4 window bounds are derived
   from that, not guessed.
3. **`isInWater()` is `wasTouchingWater`** — the fluid overlap at the
   PREVIOUS tick's end position (`Entity.java:1717-1719`), refreshed in
   `baseTick` at the END of the arrow tick. Exactly one drag factor applies
   per tick; entry/exit ticks are asymmetric one tick late. Simulated
   exactly in `scratchpad/entities/ent_stock_water_sim.py` (preserved).
4. **Player-fired arrows ARE pickup-allowed**: the constructor default is
   DISALLOWED (`AbstractArrow.java:86`), but the `setOwner` override
   (`:704-741`) upgrades it to ALLOWED for a `Player` owner. A witness that
   assumed "arrows never pick up" or "dispenser arrows only" would be wrong.
5. **Arrows cannot be killed by lava/fire**: `Projectile.hurtServer`
   (`Projectile.java:450-456`) always returns false, so `lavaHurt`
   (`Entity.java:666-680`) and the fire DOT (`Entity.java:582-591`) cannot
   remove the arrow — the burning-arrow contract is observable end-to-end.
6. **Bow release sequence is not validated** (`ServerGamePacketListenerImpl`
   `RELEASE_USE_ITEM` → `releaseUsingItem()`, :1506-1508); full draw needs
   ≥ 20 held ticks (`BowItem.getPowerForTime` clamps pow to 1.0); draw 14 →
   pow 0.63 → velocity 1.89 (the committed burning-arrow geometry).
7. **Stock bobber landing detection**: `on_ground` alternates every server
   tick on dry ground while `EntityTypes.FISHING_BOBBER` syncs every 5 ticks
   (`EntityTypes.java:355`) — a bounded 20-40 tick scan observes a grounded
   sample (the passing stock fishing confirmation uses the same pattern).
8. **`tick step N` bulk** stamps all packets `t+N`; use per-tick `step(1)`
   whenever a stamp-relative bound matters (Tier 2-4/2-5), bulk for long
   persistence windows (Tier 1-1, chunks ≤ 330 = the largest bulk used by
   existing stock tests).

## Open questions

- None blocking. (The `wasTouchingWater` one-tick-late semantics were traced
  to `EntityFluidInteraction.update` + `baseTick` ordering; the simulation
  matched stock within M=0.05 on both rows, corroborating the model.)

## Not covered (deferred STRETCH — reported, never silently dropped)

| Item | Reason deferred |
|---|---|
| Tier 2-6 `fishing_deep::water_bobber_bites_in_window_with_splash_and_clears_nibble` bite machine (N∈[100,600], M∈[20,80], splash vol 0.25/pitch [0.6,1.4], nibble clear 20..=40) + T3 retrieve chain | Lowest-ranked mandatory-adjacent item; the bite-window design needs the full water-pool fixture ported to stock plus a ~750-tick bite wait per run (~3-4 min wall time) — deferred on capacity after the five mandatory tiers completed. The committed SmolMC-side failure attribution (bobber equilibrium ~0.15 above the vanilla 8/9 water surface) is unaffected. |
| Tier 3 setup-blocked rows (loot_xp_matrix 9 rows, lifecycle_deep 6 rows) | Stock `/summon`+NBT and the full mob roster unblock them natively, but each row is a separate scenario design + stock run; deferred on capacity. Exact row names: VALIDATION_ENT_BATCH.md §3.2/§3.3. |
| Tier 4 green confirmations (throwables ×3, embedded-arrow 1200 despawn, fishing T4, loot green rows, lifecycle cooldown + penned-despawn) | Cheap regression guards, lowest E3 rank; deferred on capacity. |

## Defects

None observed on the stock side — all 6 witnesses passed on their first
stock run (`ent_stock_stock1..6.log`). The only corrections during the pass
were compile-level (a tuple-type fix in one assertion, `ent_stock_build1.log`
E0308) and design-time (an air-drag parameter bug in the band simulator,
fixed before any witness ran — `ent_stock_water_sim.py` in the scratchpad).
No expectation was weakened or reconstructed after a stock failure. The
SmolMC-side reds pinned by these witnesses are the committed ENT batch's
designed discrepancy reports (fishing monotonic life counter; melee silent
ignore; water-inertia 0.99; pickup lockout +1; lava ignition missing) —
unchanged by this slice, which touched no production or committed test code.
