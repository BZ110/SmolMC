# Entities edge slice `edge_proj` — hurting-projectile (SmallFireball) entity mechanics + masked-entity reds

Slice: **edge_proj** (entities E-family; coordinator task 2026-12-11). Mode:
EXPAND/AUDIT (tests only; no production, no shared-harness, no existing-test
edits). Copy: `${VL_WORK_DIR:-/tmp/vl-work}/ent-proj` (created from the main checkout via
`scripts/vanilla_likeness/isolated_copy.sh ent-proj`; per the slice brief no
git was run against the main checkout, so the snapshot identity is the copy +
its logs). All tests are **Awaiting validation** (STATUS below owns the flip).

Files (all new; registered by appending to the COPY's `entities/mod.rs`):

- `crates/sessions/src/vanilla_likeness/entities/edge_proj_support.rs`
  (helpers: launch/sampling/readers, no tests)
- `crates/sessions/src/vanilla_likeness/entities/edge_proj_smolmc.rs`
  (14 SmolMC-side tests: 3 parity controls GREEN + 11 designed reds — fix
  round 2026-12-12: S8 reclassified red→parity control per validator finding
  F2; NEW fuel-less-fire red per validator finding F1)
- `crates/sessions/src/vanilla_likeness/entities/edge_proj_stock.rs`
  (11 stock witnesses, `#[ignore = "requires stock vanilla 26.3"]`; the
  original 10 GREEN on gate-3 run 4; the 11th (fuel-less twin, F1) added in
  the fix round)

`mod.rs` lines appended (exact):

```rust
mod edge_proj_smolmc;
mod edge_proj_stock;
mod edge_proj_support;
```

## Scope and dedup (verified by reading the covering files)

This slice adds the **hurting-projectile entity family** (SmallFireball —
reached in SmolMC only through the FireCharge throw) and the designed reds
for three masked entities. Already covered and NOT repeated:

- **SpectralArrow** (task scope C(1)): DROPPED — covered by
  `combat/pvp_ammo.rs::spectral_arrow_applies_glowing` (+ stock twin: bow-shot
  spectral arrow → `spectral_arrow` entity + GLOWING 200 ticks,
  `SpectralArrow.doPostHurtEffects:44-49`), currently setup-masked on SmolMC
  by CMB-01 ("implementation cannot represent item spectral_arrow",
  combat.md:330). Nothing new to add.
- **Firework rocket crossbow contact explosion**: covered by
  `combat/pvp_ammo.rs` (PlainRocket/StarRocket/StarRocketShielded/
  StarRocketNoPvp cases: entity event 17, `dealExplosionDamage` window,
  shield wear, PvP rule). NOT repeated.
- **Firework rocket lifetime explosion via `/summon{LifeTime}`**: covered by
  `entities/edge_evt_stock.rs::firework_rocket_explodes_after_lifetime`
  (+ stock twin). This slice's C4 red covers only the ITEM-USE spawn path
  (`FireworkRocketItem.useOn:30-50`), which neither of those touches.
- **SmallFireball entity-hit 5.0 + `fireball`/`unattributed_fireball`
  attribution + ignition window**: pinned on stock by
  `combat/edge_mobcfg_hostiles.rs::blaze_small_fireball_easy` /
  `unowned_small_fireball_easy` (+ stock twins; SmolMC side setup-masked by
  the missing NBT summon, CMB-edge_mobs-07). This slice's S4 re-pins the same
  contract through the ONLY SmolMC-reachable spawn path (the fire-charge
  throw) — additive because there it is executable, not masked.
- **Melee attack on a SmallFireball** (`hurtServer → false`, NODAMAGE):
  covered by `combat/edge_targets_special.rs::small_fireball_not_deflected_nodamage`.
  NOT repeated (the slice had it as a candidate; dropped).
- **Snowball/egg zero-damage hit on a PLAYER + entity event 3 + PvP-rule
  asymmetry**: covered by `combat/edge_proj_throwables.rs::zero_damage_throw`
  (+ pvp-off twin). This slice's B1 adds the BLOCK-hit leg only.
- **Snowball → blaze 3 damage**: covered by
  `entities/projectiles_deep.rs::snowball_deals_three_damage_specifically_to_blaze`
  (fixture-masked on SmolMC — blaze is not in `MobKind`; see traps). This
  slice's B2 adds the (thrown, owner, direct) source TUPLE on the cow leg,
  which no test asserts.
- **Snowball → cow 0 damage + DamageEvent presence**: covered by
  `entities/projectiles_deep.rs::snowball_hit_on_cow_registers_but_deals_zero_damage`.
  B2 re-uses its proven geometry but asserts the source tuple + the 0.0
  amount against SmolMC's 0.01 mob leg (new assertions).
- **Throwable-item flight recurrence (gravity 0.03, drag 0.99)**: covered by
  `entities/projectile_matrix.rs::throwable_flight_recurrence_{snowball,
  egg,ender_pearl}` + `experience_bottle_flight_overrides_gravity_to_007`.
  Different class family (`ThrowableProjectile`); S1/S2 cover
  `AbstractHurtingProjectile` (acceleration 0.1 + inertia 0.95/0.8, NO
  gravity) — not a duplicate.
- **Arrow water inertia 0.6 vs air 0.99**: covered by
  `entities/projectile_matrix.rs::arrow_water_column_applies_vanilla_water_inertia`
  + `ent_stock_witness_arrows.rs` Tier 2-3. S2 covers the hurting-projectile
  liquid law (0.8 WITH the acceleration term) — different constants/branch.
- **Ender pearl owner teleport + 5.0 ender_pearl damage + creative/offline/
  void edges**: covered by `entities/projectiles.rs::ender_pearl_impact_...`
  and `projectiles_deep.rs::ender_pearl_creative_no_damage_offline_owner_and_void_edge_behaviors`.
  B3 adds only the uncovered NON-PLAYER hit-registration leg.
- **Fishing bobber / wind charge**: owned by `edge_fish2_*` and
  `combat/edge_proj_throwables.rs::wind_charge_deals_exactly_one` — untouched.
- **Tridents, shield deflection, arrow enchantments (power/punch/flame
  bounce), bow draw/power, arrow water/lava/pickup/embed, XP orbs**: hard
  scope limits of the task — untouched (owners: `combat/edge_proj_guard.rs`,
  `combat/edge_proj_trident.rs`, `combat/edge_proj2_*`,
  `combat/edge_proj_window.rs`, `entities/projectiles.rs`,
  `entities/projectile_matrix.rs`, `entities/ent_stock_witness_arrows.rs`,
  `entities/edge_drops_*`).

## Reachability findings (decisive for the slice design)

1. **Vanilla has NO player throw path for the fire charge.**
   `FireChargeItem` overrides only `useOn` (FireChargeItem.java:33-60, fire
   placement on blocks/campfires/candles) and the dispenser hooks
   (`asProjectile:69-79`, empty `shoot:82`, dispense config :85-89). The base
   `Item.use` returns `InteractionResult.PASS` for a plain item with no
   consumable/equippable/blocks_attacks/kinetic component (Item.java, PASS at
   :251). SmolMC's fire-charge throw (replication/combat.rs:4522-4600 —
   `ThrowableKind::FireCharge`, speed **1.1** at :4566-4568, sound
   `entity.blaze.shoot` at :4587-4589) is therefore a **SmolMC policy
   invention**: no vanilla expectation exists for the throw speed itself, and
   the slice does not assert one. What IS vanilla-defined is the ENTITY that
   the throw spawns (`small_fireball`, id 121 — SmolMC maps
   `ThrowableKind::FireCharge → ENTITY_SMALL_FIREBALL`,
   replication/entities.rs:81), so every entity contract below applies to it.
2. **The SmolMC fireball IS ticked** (contrary to the task's suspicion):
   `sim_tick_throwables` (replication/entities.rs:640+) moves it, probes for
   targets/blocks in 4 substeps, runs the FireCharge impact branch
   (:790-850: fire placement + player-only AOE `exposure*4.0 <= 4.0` within
   2.5 blocks + `pvp::explode` packet within 32) and despawns it (:848). So
   scope A is a **numeric slice** (physics/divergence reds), not a
   dead-on-arrival mask.
3. **SmolMC's flight model is constant-velocity**: the FireCharge kind is
   explicitly excluded from both the 0.99 drag and the 0.03 gravity
   (replication/entities.rs:853-861), and there is no acceleration, no fluid
   inertia, no self-ignition, no owner-removal discard, and no per-tick
   entity-data channel for it (`item()` is None at :90; the per-tick sync is
   position+velocity only at :882). Each missing vanilla branch is a separate
   designed red (S1-S4).
4. **Masked entities (scope C)**: ghast — no ghast in `MobKind`
   (replication/mobs.rs: exactly Cow/Pig/Sheep/Zombie/Skeleton/Creeper), the
   spawn-egg branch falls through for unknown types
   (replication/combat.rs:2884-2886), `ENTITY_FIREBALL` (53) is defined but
   unused in production (crates/protocol-777/src/pvp.rs:387) → S7 red + W3
   stock witness of the full vanilla chain. IMPORTANT: the
   `ghast_spawn_egg` ITEM is fixture-representable (no CMB-01 panic in runs
   2-4 — the S7 red is a true missing-feature gap, not a fixture mask).
   EyeOfEnder — no `ender_eye` use path at all → S8 red (the ITEM is also
   representable; the vanilla SPAWN branch is separately unwitnessable on
   flat: it needs a stronghold within 100 blocks and the tag lists only
   `minecraft:stronghold` while `smolmc-flat` generates none) + W4 witnesses
   the flat-world CONSUME branch. FireworkRocketEntity — no item-use path;
   CORRECTION: `firework_rocket` is NOT in the CMB-01 unrepresentable family
   (the fixture accepts it, runs 2-4) → S9 red is a true missing-feature gap
   + W5 witnesses the vanilla item-use path end to end.

## Source matrix (every expected value, traced in `unz/`)

| # | Source (path · method/lines) | Branch / rule | Expected observable | Test(s) |
|---|---|---|---|---|
| S-M1 | `hurtingprojectile/AbstractHurtingProjectile.java` :23,29,102-120,150-152; `Entity.java:538-540` | air recurrence `v' = (v + v̂·0.1)·0.95`; NO gravity; direction invariant | per-tick z-deltas `d' = 0.95(d+0.1)` ±2/4096; x/y ≡ 0 | S1 (red: SmolMC constant 1.1, entities.rs:853-861) |
| S-M2 | same :107-117,154-156; `ProjectileUtil.java:53-58` (`ClipContext.Fluid.NONE`) | water inertia `0.8` with the acceleration term; fluids not colliders | water pairs `d' = 0.8(d+0.1)`, air pairs `0.95(d+0.1)` | S2 (red) + W1 relation (stock) |
| S-M3 | same :90-92,142-144; `Entity.java:337-347,603,626-628,685-694,588-591,133-135` | `shouldBurn=true` → `igniteForSeconds(1.0)` every tick; shared-flags index 0 defined for EVERY entity in the Entity constructor; self-fire damage absorbed by `hurtServer=false` | EntityData index 0 bit 0x01 within ~2-3 ticks | S3 (red) + W1 (stock) |
| S-M4 | `hurtingprojectile/SmallFireball.java` :35-54; `DamageSources.java:232-233`; `data/minecraft/damage_type/fireball.json` | entity hit: ignite 5 s + EXACTLY 5.0 with type `fireball` (direct=fireball, causing=owner); `doPostAttackEffects`; no explosion | DamageEvent tuple + HP 15.0 + ON_FIRE + removal + NO Explode | S4 (red: SmolMC AOE `exposure*4.0`, in_fire, explode packet, entities.rs:790-850) |
| S-M5 | `SmallFireball.java` :57-73; `LevelReader.java:93-95`; `BaseFireBlock.java:43-47,153,164-166`; `LevelChunk.java:355`; `FireBlock.canSurvive` (:120-124) | block hit: fire at `pos.relative(direction)` ONLY if `isEmptyBlock` (isAir); default fire state without flammable neighbours; then discard (:76-82). SUSTAINABILITY: `onPlace` (:153,164-166) removes the fire the SAME tick when `canSurvive` false (needs face-sturdy below OR flammable neighbour) — fuel-less fire over air is vanilla-UNSTABLE | fire at (0,65,3) + removal | S5 (parity control, support stone at (0,64,3) so the fire is vanilla-SUSTAINABLE) + W2 (stock) + NEW S5c `..._leaves_no_fuel_less_fire_over_air` (red) + NEW W2b stock twin (F1) |
| S-M6 | same :67 + `LevelReader.java:93-95` | water cell is NOT empty → NO fire | cell stays water after impact | S5b (red: SmolMC places into replaceable cells, entities.rs:797-803) |
| S-M7 | `AbstractHurtingProjectile.java` :73-75; `EntityReference.java:58-82`; `Projectile.java:92-94`; `PlayerList.java:308-340` | **CORRECTED (gate-3 run 1 + source re-trace):** the `owner != null && owner.isRemoved()` disjunct is UNREACHABLE for a disconnected owner in 26.3 — `getOwner()` resolves through `EntityReference`, which never returns a removed entity, and the post-removal lookup fails → `getOwner()` = NULL → the fireball KEEPS FLYING. The only owner-disconnect cleanup is the ThrownEnderpearl special case (`PlayerList.remove` :326-332) | fireball survives the owner disconnect (negative witness); pearl is despawned (positive special case) | S6 (**parity control, GREEN** — SmolMC matches) + W6 (`stock_small_fireball_outlives_its_owner_disconnect`) + W6b (`stock_ender_pearl_is_despawned_when_its_owner_disconnects`) |
| S-M8 | `Snowball.java` :67-74,46-55 | event 3 + discard on EVERY hit (block included) | EntityEvent(3) + removal | B1 (red: SmolMC despawns without the event on block hits, entities.rs:727-760+848) + W7 (stock) |
| S-M9 | `Snowball.java` :58-64; `DamageSources.thrown`; `data/minecraft/damage_type/thrown.json`; `LivingEntity.java:1254-1325,1317` | non-Blaze: 0 damage via `thrown(sb, owner)`; DamageEvent broadcast even at 0.0; health unchanged | tuple (thrown, owner, snowball) + HP 10 | B2 (red: SmolMC mob leg `mob_hurt(0.01)`, entities.rs:738-739) + W8 (stock) |
| S-M10 | `ThrownEnderpearl.java` :97-100; same hurtServer path | pearl registers `hurt(thrown(pearl, owner), 0.0)` on the STRUCK entity (non-player → event) | tuple (thrown, owner, pearl) + HP 10 + removal | B3 (red: SmolMC's pearl branch only touches the OWNER, entities.rs:712-726) + W9 (stock) |
| S-M11 | `SpawnEggItem.java` :45-50; `Ghast.java` :60-67,438-500,50,78-79; `EntityTypes.java:229` (ghast), `:224` (fireball) | egg → ghast (+consume); ghast charges 20 t at a target (<64 blocks, LOS) → `LargeFireball` (entity type `fireball`, EntityTypes.java:224; witnesses resolve it BY NAME — SmolMC's ENTITY_FIREBALL=53, pvp.rs:387, is a separate constant) aimed with NO noise, owned by the ghast; explosionPower 1 | ghast AddEntity; fireball AddEntity data=ghast | S7 (red: no ghast in MobKind) + W3 (stock) |
| S-M12 | `EnderEyeItem.java` :85-121; `data/minecraft/tags/worldgen/structure/eye_of_ender_located.json` (stronghold only); `EyeOfEnder.java:37-40,77-89,109-117` | air use: stronghold within 100 → spawn+signal+launch sound+consume; NULL → CONSUME (no entity, no consume) | spawn branch: eye AddEntity (S8 red); flat-world branch: nothing (W4) | S8 (red, DOUBLE mask) + W4 (stock, CONSUME branch) |
| S-M13 | `FireworkRocketItem.java` :30-50; `FireworkRocketEntity.java` :56-73,114-194; `Fireworks.java:19-23` | block use: rocket at clickLocation+0.15·face, owner=player, consume 1; delta `(triangle(0,0.002297), 0.05, …)`; **CORRECTED lifetime**: a plain rocket CARRIES the FIREWORKS component with `flight_duration = 1` (empirically: `LifeTime` NBT = 25; probe log `edge_proj_diag6.log`) → `flightCount = 2` → lifetime `20+nextInt(6)+nextInt(7)` ∈ **[20,31]**; `life > lifetime` → event 17 + explode (0 damage without explosions) + discard | rocket AddEntity (owner, vel≈(0,0.05,0)) + launch sound + event 17 + removal in window [add+16, add+38] + HP 20 | S9 (red — `firework_rocket` IS fixture-representable, verified: true missing-feature gap, NOT CMB-01) + W5 (stock) |
| S-M14 | `EntityTypes.java:312` (SMALL_FIREBALL sized 0.3125, tracking 4, updateInterval 10); `ServerEntity.java:100-260` (26.3 broadcast gate :147 + interpolation paths); `ClientboundAddEntityPacket` (LP movement) | **CORRECTED (gate-3 run 1):** the stock client position view updated at NEARLY-CONSECUTIVE game-time labels (52,53,54,56,57,…), NOT a clean updateInterval(10) grid — the ServerEntity gate (`needsSync \|\| updateInterval.test \|\| entityData.isDirty()` :147, plus the 26.3 interpolation tracker) flushes more often; the exact per-tick trigger was not isolated. The client-view pair filter built on this premise proved TIMING-FRAGILE (ENT-edge_proj-12): label spacing is sync-DELIVERY timing, not the true server-tick span. **ENT-12 FIXED:** W1 now samples SERVER-side ground truth (`data get entity Pos[i]` after every `tick step 1`) — cadence-independent by construction | W1's per-tick affine relation `d2 = 0.95·d1 + 0.095` ± 0.002 on TRUE per-tick deltas; delta bound (0, 1.9) asserted directly; velocity round-trip | W1 |
| S-M15 | `PlayerList.java:326-332`; `ThrownEnderpearl.java:51-71`; `ServerPlayer.java:2416-2418`; `Entity.java:4364-4375` | on disconnect the server despawns the owner's IN-FLIGHT ender pearls (`setRemoved(UNLOADED_WITH_PLAYER)` → `levelCallback.onRemove` → RemoveEntities); pearls register with the owner on `setOwner` (thrown OR summoned-with-Owner-NBT while the owner is online) | RemoveEntities for the pearl within ~1-2 steps of the owner disconnect | W6b (stock) — the positive contrast half of S-M7 |

### Derivations of the asserted numbers

- **Air recurrence (S1/W1)**: `v_{n+1} = 0.95·v_n + 0.095`, fixed point 1.9;
  for Motion [0,0,1]: `v_n = 1.9 − 0.9·0.95^n` (monotonically increasing).
  **W1 design history (ENT-edge_proj-12):** the original "exactly-10-tick-apart
  windows" premise failed (gate-3 run 1: the stock client view updated at
  nearly consecutive labels, S-M14) and was replaced by a client-side pair
  filter (label spacing 1 AND |Δz| < 2.0 separating single ticks < 1.9+2/4096
  from two-tick spans ≥ 2.133). THAT FILTER WAS ITSELF TIMING-FRAGILE: label
  spacing is sync-DELIVERY timing, not the true server-tick span — the
  fix-round gate-3 run saw a spacing-2 flush with a lone spacing-1 label pair
  whose dz=2.370 was a TWO-tick span → 0 valid pairs → FALSE alarm on
  byte-identical code (flake characterization: run1 FAIL, run3 PASS, run4
  PASS, fix-round FAIL, rerun1/2 PASS, solo1-5 PASS — 2 fails / 8
  observations). **SHIPPED FIX:** W1 samples SERVER-side ground truth
  (`data get entity @e[type=minecraft:small_fireball,limit=1] Pos[i]` after
  every `tick step 1`) — consecutive samples are consecutive server ticks BY
  CONSTRUCTION, so the exact law `d2 = 0.95·d1 + 0.095` ± 0.002 is asserted
  on true per-tick deltas with NO pair filter, and the fixed point is asserted
  directly as physics (every delta strictly < 1.9, > 0). TOL 0.002 unchanged
  (client-side quantisation derivation; server-side residuals ~1e-15 make it
  slack). Validation: 4/4 solo runs + full suite 11/11 GREEN. Wrong-model residuals:
  constant velocity ≥ 0.04, 0.99-drag ≈ 0.043+, no-acceleration inertia-0.95
  = 0.095 — all killed. TOL for the SmolMC-side per-tick law: 2/4096
  (MoveEntity quantisation, `projectile_matrix` precedent).
- **Water law (S2)**: `d' = 0.8·(d+0.1)` vs air `0.95·(d+0.1)` — at d ≈ 1.1-1.4
  the laws predict 0.96-1.20 vs 1.14-1.43, far outside 2/4096. On current
  SmolMC the test's AIR control fires first (observed 1.1 constant vs 1.14);
  the water-law assertion is the additive surface once the air law is fixed.
- **Hit tick (W2)**: cumulative z 1.545/2.633/3.761/4.928 — the 0.15625
  half-box reaches the wall face (3.844) inside tick 4 (observed impact at
  spawn+4, gate-3 run 3). The fire cell needs a FACE-STURDY support below:
  `FireBlock.canSurvive` (FireBlock.java:121-123) decays fuel-less fire over
  air within a few ticks (empirically verified: console `setblock fire` over
  air → "Changed the block at" but `execute if block ... minecraft:fire`
  false; the flat surface is y=63 so (0,64,3) is air) — W2 places stone at
  (0,64,3), clear of the flight path (bottom edge 65.34 > 65.0).
- **S4 amount**: 20.0 − 5.0 = 15.0 exactly; first accepted fire tick at
  ignite+20 (outside the window; the ignite-tick check is rejected by the
  20-tick damage-cooldown window — mobcfg trace).
- **W5 window (CORRECTED, gate-3 runs 2-3)**: a plain rocket CARRIES the
  FIREWORKS component with `flight_duration = 1` → `flightCount = 2` →
  lifetime `20+nextInt(6)+nextInt(7)` ∈ [20,31] (empirical: `LifeTime` NBT =
  25, probe log `edge_proj_diag6.log`) → explosion at entity tick [21,32];
  assertion window [add+16, add+38] (−5/+6 stamp-lag margin); the search loop
  must cover 36 steps. The earlier [10,22]/[add+8,add+28] derivation assumed
  an ABSENT FIREWORKS component and was wrong — run 3 witnessed an explosion
  at add+29 with LifeTime 25.
- **W3 bound**: target scan (scan interval 10) + 20-tick charge + flush →
  150 stepped ticks.

## Coverage table

| Mechanic | Vanilla source | Test(s) | Boundaries / rows |
|---|---|---|---|
| Air flight recurrence + no gravity | S-M1 | `fire_charge_small_fireball_flies_with_vanilla_acceleration_and_inertia` (red) | ≥4 consecutive single-tick deltas; x/y drift control; owner+consumption trigger |
| Water inertia 0.8 vs air 0.95 | S-M2 | `fire_charge_small_fireball_water_applies_liquid_inertia_08` (red) | ≥1 water pair + ≥1 air pair; boundary-sample classification |
| Self-ignition (shouldBurn) | S-M3 | `fire_charge_small_fireball_ignites_itself_from_the_second_tick` (red) | index-0 0x01 within 6 ticks |
| Entity hit: 5.0 + fireball source + ignite + discard + no explode | S-M4 | `fire_charge_small_fireball_hit_on_player_deals_five_fireball_damage_and_ignites` (red) | exact DamageEvent tuple; HP 15.0; ON_FIRE; removal; no Explode |
| Block hit: fire at face-relative air cell + discard | S-M5 | `fire_charge_small_fireball_block_hit_places_fire_and_discards` (control) | default fire state; removal; consumption; support stone at (0,64,3) makes the fire vanilla-SUSTAINABLE (F1) |
| Fuel-less fire over air: vanilla removes same-tick | S-M5 | `fire_charge_small_fireball_leaves_no_fuel_less_fire_over_air` (S5c, red — ENT-edge_proj-11) + `stock_small_fireball_fuel_less_fire_over_air_is_removed` (W2b) | impact control first; cell must NOT end up burning (onPlace:164-166 + canSurvive:120-124) |
| Block hit: water cell refuses placement | S-M6 | `fire_charge_small_fireball_does_not_place_fire_into_a_water_cell` (red) | impact control first; cell stays water |
| Owner disconnect → NO discard (parity) | S-M7 | `fire_charge_small_fireball_is_not_discarded_when_its_owner_disconnects` (**parity control, GREEN**) | rising-motion positive trigger; no RemoveEntities ≤10 ticks; still tracked + rising ≥1 block; M2 mutation control proves sensitivity |
| Snowball block-hit event 3 | S-M8 | `snowball_block_hit_breaks_with_entity_event_three_and_is_removed` (red) | flight control (≥3 samples) + removal control |
| Snowball→cow thrown-source tuple + 0.0 | S-M9 | `snowball_on_cow_deals_zero_with_the_thrown_damage_source_tuple` (red) | exact tuple; HP none\|10.0 vs SmolMC 0.01 |
| Pearl→cow 0.0 registration | S-M10 | `ender_pearl_on_cow_registers_zero_damage_with_the_thrown_source_tuple` (red) | exact tuple; HP; removal |
| Ghast egg → ghast → LargeFireball | S-M11 | `ghast_spawn_egg_spawns_a_ghast` (red) + `stock_ghast_spawn_egg_spawns_ghast_which_fires_a_fireball` | egg→mob leg SmolMC-side; full chain stock-side; owner data on the fireball |
| Eye of ender air use | S-M12 | `eye_of_ender_air_use_on_flat_spawns_nothing_and_consumes_nothing` (S8 — **parity control** after the F2 reclassification: mirrors W4's CONSUME branch) + `stock_eye_of_ender_flat_world_spawns_nothing_and_consumes_nothing` (W4) | no eye AddEntity + stack stays 1; spawn branch = LATENT source-traced gap ENT-edge_proj-07 (no runnable red on flat; open question 1 RESOLVED — option (b) taken) |
| Firework rocket item-use path | S-M13 | `firework_rocket_block_use_spawns_a_rocket_entity` (red — representable, true gap) + `stock_firework_rocket_block_use_launches_and_lifetime_explodes` | owner+velocity+launch sound+lifetime window [add+16, add+38] (lifetime [20,31])+no damage |
| Stock flight recurrence (server-side ground truth) | S-M1, S-M14 | `stock_small_fireball_flight_matches_the_acceleration_inertia_recurrence` | velocity round-trip; ON_FIRE ≤8 steps; 16 per-tick server-side samples: all deltas ∈ (0, 1.9), ≥3 consecutive pairs satisfying `d2 = 0.95·d1 + 0.095` ± 0.002; x/y EXACT on the spawn axis (±1e-9); no removal (checked every tick) |
| Stock block-hit fire | S-M5 | `stock_small_fireball_block_hit_places_fire_and_discards` | fire cell + removal ≤ add+10 |
| Stock owner-removal pair | S-M7, S-M15 | `stock_small_fireball_outlives_its_owner_disconnect` (fireball SURVIVES — negative witness) + `stock_ender_pearl_is_despawned_when_its_owner_disconnects` (pearl despawns — positive special case) | summon+Owner NBT; alive-before control; ≤10 steps survival / ≤5 steps pearl removal; still-tracked + z-advance ≥2 |
| Stock snowball/pearl cow registrations | S-M8/9/10 | `stock_snowball_block_hit_breaks_with_entity_event_three`, `stock_snowball_on_cow_deals_zero_with_the_thrown_source_tuple`, `stock_ender_pearl_on_cow_registers_zero_damage_with_the_thrown_tuple` | tuples + HP + removal |

## Defects

Gate-2 verified 2026-12-11 (canonical run3, `edge_proj_dev.log`): 2 passed
(S5, S6 parity controls) / 11 failed — every failure at its INTENDED
assertion (no fixture panics, no harness guards). All reds are defect reports
and stay red. FIX ROUND 2026-12-12 (validator findings F1/F2): S8 reclassified
red→parity control (ENT-edge_proj-07 becomes a LATENT source-traced gap with
no runnable red on the flat profile); NEW red S5c + stock twin W2b for the
fuel-less-fire persistence divergence (ENT-edge_proj-11); S5 gained the
(0,64,3) support stone so its parity claim is true on BOTH backends.

| ID | Class | Test(s) | Vanilla expectation + source | Observed SmolMC | Repro |
|---|---|---|---|---|---|
| ENT-edge_proj-01 | MISSING | `fire_charge_small_fireball_flies_with_vanilla_acceleration_and_inertia` (S1), `fire_charge_small_fireball_water_applies_liquid_inertia_08` (S2) | `AbstractHurtingProjectile.applyInertia` (:102-120): `v' = (v + v̂·0.1)·0.95` in air (:150-152), `·0.8` in liquid (:154-156); NO gravity (`Entity.tick` :538-540 is baseTick only) | constant-velocity flight: FireCharge excluded from drag AND gravity (replication/entities.rs:853-861); no acceleration term; observed delta 1.1 constant vs expected 1.14 at step 0 (tol 2/4096) | run2 log; S2 fails at its AIR control first — the water-law assertion is the additive surface after the air law is fixed |
| ENT-edge_proj-02 | MISSING | `fire_charge_small_fireball_ignites_itself_from_the_second_tick` (S3) | `shouldBurn=true` (:142-144) → `igniteForSeconds(1.0)` every tick (:90-92) → baseTick sets the shared-flags ON_FIRE bit (Entity.java:603); index 0 exists for EVERY entity (Entity.java:337-347) | no EntityData channel for the fireball at all (per-tick sync is position+velocity only, replication/entities.rs:882); ON_FIRE never observed within 6 ticks | run2 log |
| ENT-edge_proj-03 | DISCREPANCY | `fire_charge_small_fireball_hit_on_player_deals_five_fireball_damage_and_ignites` (S4) | `SmallFireball.onHitEntity` (:35-54): ignite 5 s + EXACTLY 5.0 with `damageSources().fireball` (type `minecraft:fireball`, direct=fireball, cause=owner; DamageSources.java:232-233) + discard; NO explosion | AOE impact model: `exposure*4.0 <= 4.0` within 2.5 with the `in_fire` type + knockback + `pvp::explode` packet (replication/entities.rs:790-850); tuple assertion fails first (wrong type/cause/direct), HP ~16.5 vs 15.0, explode packet present, no ignition | run2 log |
| ENT-edge_proj-04 | DISCREPANCY | `fire_charge_small_fireball_does_not_place_fire_into_a_water_cell` (S5b) | `SmallFireball.onHitBlock` (:67) requires `isEmptyBlock` = `isAir()` (LevelReader.java:93-95) — a water cell gets NO fire | fire placed INTO the water cell: state 4962 (fire) observed at (0,65,3) where water must remain (air_cell bookkeeping accepts any REPLACEABLE cell, replication/entities.rs:792-804) | run2 log; the S5 parity control proves the air-cell path works |
| ENT-edge_proj-05 | **RETRACTED** | `fire_charge_small_fireball_is_not_discarded_when_its_owner_disconnects` (S6, now a GREEN parity control) + W6/W6b | ~~owner `isRemoved()` → discard~~ **CORRECTED**: the :74 owner branch is unreachable for a disconnected owner in 26.3 (`EntityReference` never returns a removed entity; post-removal lookup fails → `getOwner()` = NULL) — vanilla KEEPS the fireball flying, and SmolMC matches. The only owner-disconnect cleanup is the ThrownEnderpearl special case (`PlayerList.remove` :326-332) | SmolMC behavior = vanilla behavior (parity, M2 mutation control proves the test's sensitivity) | gate-3 run 1 witnessed the vanilla server keeping the fireball flying; source re-trace of `EntityReference.java:58-82` + `PlayerList.java:308-340` |
| ENT-edge_proj-06 | MISSING | `ghast_spawn_egg_spawns_a_ghast` (S7) | `SpawnEggItem.useOn` (:45-50): egg spawns its `EntityType` (ghast — vanilla registry entry EntityTypes.java:229) and consumes in survival | `ghast_spawn_egg` IS fixture-representable (no CMB panic — verified run2) but the use path spawns nothing: no ghast in `MobKind` (replication/mobs.rs: six kinds), the spawn-egg branch falls through for unknown types (replication/combat.rs:2884-2886); `ENTITY_FIREBALL` unused in production | run2 log; W3 witnesses the full vanilla chain (ghast → 20-tick charge → LargeFireball) on stock |
| ENT-edge_proj-07 | **LATENT (reclassified, F2)** | NO RUNNABLE RED on the flat profile — the old S8 red was INVALID (validator finding F2, 2026-12-12): on flat, vanilla takes the CONSUME branch (no stronghold within 100), so a faithful backend would FAIL the spawn-branch red and an unconditional-spawn backend would PASS it — the red could never turn green for the right reason. S8 is now `eye_of_ender_air_use_on_flat_spawns_nothing_and_consumes_nothing` (CONSUME-branch PARITY CONTROL, green expected) + W4 pins the same branch on stock | `EnderEyeItem.use` (:85-121): the SPAWN branch (:101-120 — EyeOfEnder at mid-height, signalTo, launch sound, consume(1)) requires an `EYE_OF_ENDER_LOCATED` structure within 100 blocks (:95; tag = stronghold ONLY). SmolMC has NO ender_eye use path AT ALL (serverbound use dispatch replication/combat.rs:4522-4600 handles only potions/snowballs/eggs/fire charges/pearls/bows/rods/food) — the entire `use` method is missing, including the CONSUME branch the parity control pins | LATENT: unobservable end-to-end on flat (vanilla also spawns nothing here); DECISION (b) taken — option (a) (stronghold fixture) is INFEASIBLE SmolMC-side: production has no `place structure` implementation (grep of crates/sessions/src outside vanilla_likeness: zero matches) and `smolmc-flat` generates no structures | source trace `EnderEyeItem.java:84-122` + the tag JSON; W4/S8 pin the executable flat branch; a stronghold world (or a production `place structure`) would make the spawn branch witnessable |
| ENT-edge_proj-08 | MISSING | `firework_rocket_block_use_spawns_a_rocket_entity` (S9) | `FireworkRocketItem.useOn` (:30-50): block use spawns `FireworkRocketEntity` at clickLocation+0.15·face, owner=player, consumes 1 | CORRECTION vs the task brief: `firework_rocket` IS fixture-representable (no CMB-01 panic — verified runs 2-4); the item-use path simply spawns nothing (no AddEntity within 5 ticks) | run2 log; W5 witnesses the vanilla item-use path (rocket + launch sound + lifetime window [add+16, add+38] around lifetime [20,31] + event 17 + explosion + consumption) on stock |
| ENT-edge_proj-09 | MISSING | `snowball_block_hit_breaks_with_entity_event_three_and_is_removed` (B1) | `Snowball.onHit` (:67-74): EVERY hit — block included — broadcasts entity event 3 (break particles, handleEntityEvent :46-55) then discards | the snowball is removed on the block hit (control passed) but NO EntityEvent(3) is ever sent: the impact branch only acts on found targets (replication/entities.rs:728-761) and despawns silently (:850) | run2 log |
| ENT-edge_proj-10 | MISSING | `ender_pearl_on_cow_registers_zero_damage_with_the_thrown_source_tuple` (B3) | `ThrownEnderpearl.onHitEntity` (:97-100): the struck entity is hurt with `damageSources().thrown(pearl, owner)` at 0.0 → DamageEvent broadcast (LivingEntity.java:1317, fresh target) | the EnderPearl impact branch NEVER touches the struck entity — owner-side only (teleport + 5.0 fall-type damage, replication/entities.rs:712-726); spawn + impact controls passed, no DamageEvent on the cow within the window | run2 log; distinct branch from DEFECTS.md ENT-08 (snowball→mob calls `mob_hurt`; pearl→mob calls nothing) |
| ENT-edge_proj-11 | DISCREPANCY (NEW, F1) | `fire_charge_small_fireball_leaves_no_fuel_less_fire_over_air` (S5c, red) + `stock_small_fireball_fuel_less_fire_over_air_is_removed` (W2b, stock twin) | `SmallFireball.onHitBlock` (:57-73) places fire via `setBlockAndUpdate` (flags 3, LevelWriter.java:13-15 — no SKIP_ON_PLACE) → `LevelChunk.setBlockState` calls `state.onPlace` (LevelChunk.java:355) → `BaseFireBlock.onPlace` (:153) removes the fire IN THE SAME TICK when `!state.canSurvive(level, pos)` (:164-166); `FireBlock.canSurvive` (:120-124) needs a face-sturdy block below OR a flammable neighbour. Fuel-less fire over air is therefore vanilla-UNSTABLE (place+remove coalesce into one AIR block update on the wire) | SmolMC's FireCharge impact branch places `Material::Fire` into the last replaceable probe cell with NO canSurvive/onPlace logic (replication/entities.rs:790-812) and the fire PERSISTS over air — observed in the original S5 (green only because SmolMC lacks fire-survival logic; validator finding F1) | fix-round log (S5c red at the cell assertion; W2b green on stock); prior empirical evidence: diag3/4/5 logs (console `setblock fire` over air printed "Changed the block at" but `execute if block ... minecraft:fire` false; client received only the coalesced AIR update) |
| ENT-edge_proj-12 | **FLAKY-TEST (witness defect, FIXED)** | `stock_small_fireball_flight_matches_the_acceleration_inertia_recurrence` (W1) | N/A — a TEST-SIDE defect, not a production mismatch: the client-side pair filter (label spacing 1 + \|Δz\| < 2.0) treated sync-DELIVERY label spacing as the true server-tick span; a spacing-2 flush with a lone spacing-1 pair of dz=2.370 (a real TWO-tick span) yielded 0 valid pairs | FLAKE CHARACTERIZATION (byte-identical code): run1 FAIL, run3 PASS, run4 (canonical) PASS, fix-round FAIL, rerun1 PASS, rerun2 PASS, solo1-5 PASS → 2 fails / 8 observations. FIX (2026-12-12): server-side ground-truth sampling (`data get entity Pos[i]` per `tick step 1`) — cadence-independent by construction; bound asserted as physics (deltas ∈ (0, 1.9)); recurrence unchanged (±0.002); validated 4/4 solo + full suite 11/11 GREEN | `edge_proj_flake_r1/r2.log`, `edge_proj_flake_solo1-5.log`, `edge_proj_ent12_solo1-4.log`, `edge_proj_ent12_full.log`; the failing samples are preserved in `edge_proj_fix_stock.log` |

Corroboration (no new ID): `snowball_on_cow_deals_zero_with_the_thrown_damage_source_tuple`
(B2) fails at the missing cow DamageEvent — the known **DEFECTS.md ENT-08**
surface. Verified 2026-12-11 by running the existing twin
`projectiles_deep::snowball_hit_on_cow_registers_but_deals_zero_damage`: it is
RED too (`edge_proj_diag_proven_cow.log`, EXIT=101) — `hurt_mob` pushes
`pvp::hurt` + `pvp::metadata` but no DamageEvent (replication/mobs.rs:685-734)
with 0.01 damage (entities.rs:738-739). B2 adds the (thrown, owner, direct)
tuple + exact-HP assertions and implementation-neutral impact controls on top
of the ENT-08 repro.

## Traps found while tracing

1. **`accelerationPower` never grows.** The task's open question is resolved:
   it is set once to 0.1 in the constructor (AbstractHurtingProjectile.java:29)
   and only ever CHANGES on deflection (:180-189: byAttack → reset 0.1, else
   ×0.5 — DEFLECTION_SCALE). The flight is therefore a constant-coefficient
   affine recurrence, not a growing one. (Deflection itself is owned by the
   combat shield slice — untouched here.)
2. **`canHitEntity` EXEMPTS the owner of an OWNED projectile (reflexive
   vehicle check) — CORRECTED (validator finding F5, re-verified against
   unz/).** `AbstractHurtingProjectile.canHitEntity` (:138-140) adds only
   `!entity.noPhysics` to `Projectile.canHitEntity` (:368-376):
   `owner == null || this.leftOwner || !owner.isPassengerOfSameVehicle(entity)`.
   `Entity.isPassengerOfSameVehicle` (Entity.java:3954-3956) is
   `getRootVehicle() == other.getRootVehicle()` — reflexively TRUE for
   candidate == owner (an unmounted entity's root vehicle is itself), so an
   owned, non-`leftOwner` projectile CANNOT hit its owner. The owner becomes
   hittable only while `owner == null` (console/ownerless summons — trap 15)
   or `leftOwner` (crossbow-shot projectiles). The earlier "a fireball CAN
   hit its own thrower" claim was WRONG for owned projectiles. The
   `!canBeHitByProjectile()` exemption (dead/spectator via
   `Entity.canBeHitByProjectile:2178-2180`: isAlive && isPickable) is
   unchanged.
3. **The shared-flags byte exists for the fireball despite the empty
   `defineSynchedData` override.** `AbstractHurtingProjectile.defineSynchedData`
   (:51) is empty and `Fireball` defines only its item stack (:53-55), but the
   `Entity` CONSTRUCTOR defines the 8 base values — shared flags FIRST
   (Entity.java:337-347) — before calling the class hook. So index 0 (ON_FIRE
   0x01) is wire-observable for SmallFireball, and `igniteForSeconds` cannot
   crash on a missing accessor. The fireball's only synched value beyond the
   base 8 is the item stack (index 8, default fire charge — not sent at spawn
   since it equals the default).
4. **Blaze is fixture-masked on SmolMC.** `Service::spawn_mob` resolves
   through `MobKind::from_name` (lib.rs:1291-1298; mobs.rs: exactly six
   kinds) — `fixture_mob("blaze")` panics MISSING FUNCTIONALITY, which is why
   `entities::mobs_deep::blaze_takes_3_damage_per_snowball_and_is_fire_immune`
   shows "failed" in the historical test-status runs. Any slice needing a
   blaze (e.g. the snowball-3-damage leg end-to-end) inherits that mask.
5. **SmolMC's snowball/egg mob leg deals 0.01 AND emits no DamageEvent**
   (entities.rs:738-739 `mob_hurt(target, 0.01, kb, now)`; `hurt_mob` pushes
   `pvp::hurt` + `pvp::metadata` but no DamageEvent — replication/mobs.rs:685-734).
   VERIFIED 2026-12-11 by running the existing twin
   `projectiles_deep::snowball_hit_on_cow_registers_but_deals_zero_damage`:
   it is RED (DEFECTS.md ENT-08; log `edge_proj_diag_proven_cow.log`,
   EXIT=101). B2 therefore fails at its registration `until` (after passing
   spawn + impact-removal controls) and carries the additive
   (thrown, owner, direct) tuple + exact-HP surface.
6. **SmolMC's pearl impact ignores the struck entity entirely**
   (entities.rs:712-726 — owner teleport/damage only): the vanilla
   `onHitEntity` registration (ThrownEnderpearl.java:97-100) has no
   counterpart, which is B3's red.
7. **Stock position cadence (CORRECTED after gate-3 run 1)**: SMALL_FIREBALL
   is `updateInterval(10)` (EntityTypes.java:312), but the stock client view
   updated at NEARLY-CONSECUTIVE game-time labels (52,53,54,56,57,…) — the
   ServerEntity broadcast gate (ServerEntity.java:147: `needsSync ||
   updateInterval.test || entityData.isDirty()`, plus the 26.3
   interpolation-tracker paths) flushes more often than the periodic test;
   the exact per-tick trigger was not isolated. The original "exactly-10-tick
   windows" design found no such pairs and failed; the shipped W1 filters to
   provably single-tick pairs (label spacing 1 + |dz| < 2.0 fixed-point
   bound — see derivations) and the filtered deltas satisfied the recurrence
   to ~0.00005. Lesson: derive cadence assumptions from a witness run, not
   only from the registration line.
8. **`/summon small_fireball` without Motion HOVERS — not NaN (CORRECTED,
   validator finding F6)** — delta (0,0,0) → `Vec3.normalize` (Vec3.java:89-93)
   returns `Vec3.ZERO` when dist < 1e-5 → `applyInertia` adds `ZERO * 0.1` →
   v stays (0,0,0) forever at the summon point. Every fireball summon here
   carries an explicit Motion (and `acceleration_power` for clarity) regardless.
   The `Owner:[I;a,b,c,d]` NBT form is the one
   `combat/edge_mobcfg_hostiles.rs` already proves on stock
   (`Projectile.readAdditionalSaveData:119-120` → `EntityReference.read`).
9. **EyeOfEnder is double-masked on flat**: the item-use gap (SmolMC) AND the
   world-gen gap (vanilla spawn branch needs a stronghold; the tag lists only
   `minecraft:stronghold`; `smolmc-flat` generates none —
   reference_server.py SMOLMC_FLAT). CONSEQUENCE (validator finding F2,
   2026-12-12): the spawn-branch red was INVALID on this profile — a faithful
   backend would take the CONSUME branch and fail it, an unconditional-spawn
   backend would pass it. S8 was therefore reclassified to the CONSUME-branch
   PARITY CONTROL and ENT-edge_proj-07 downgraded to a LATENT source-traced
   gap (option (b); option (a) infeasible — no `place structure` in SmolMC
   production). The spawn branch stays source-traced (open question 1).
10. **`item replace` (not `/give`) for stock item fixtures** — the
    `ent_stock_witness_arrows` pattern; slot 36 = hotbar.0; the client mirror
    is authoritative for the W4 no-consumption assertion (nothing mutates it).
11. **The :74 owner-removal branch is DEAD CODE in 26.3** (the slice's
    biggest correction): `Projectile.getOwner()` (Projectile.java:92-94)
    resolves through `EntityReference.getEntity` (EntityReference.java:58-82),
    which NEVER returns a removed entity — the stored branch downgrades to
    the UUID when the stored entity `isRemoved()`, and the UUID branch
    returns only `!isRemoved()` resolutions. After a full disconnect the
    lookup itself fails (`PlayerList.remove` :308-340: `removePlayerImmediately`
    + `playersByUUID` removal; `ServerLevel.getEntityInAnyDimension` :1442 →
    the level entity map) → `getOwner()` = NULL → `owner != null &&
    owner.isRemoved()` can never fire. Vanilla KEEPS the fireball flying
    (witnessed live in gate-3 run 1: the stock server's fireball kept moving
    after the owner left). The only owner-disconnect cleanup for thrown
    entities is the ThrownEnderpearl special case (`PlayerList.remove`
    :326-332). S6/W6/W6b pin this pair.
12. **Fuel-less fire DECAYS in stock** (`FireBlock.canSurvive`,
    FireBlock.java:121-123: fire survives only over a face-sturdy block or
    with a flammable neighbour): a console `setblock ... minecraft:fire`
    over air reports "Changed the block at" but `execute if block ...
    minecraft:fire` is false a few ticks later, and the client receives only
    the coalesced AIR update (probe logs `edge_proj_diag3/4/5.log`). W2's
    fire cell therefore needs the (0,64,3) support stone.
13. **A plain rocket CARRIES the FIREWORKS component** with
    `flight_duration = 1` (empirical: `LifeTime` NBT = 25 = 20+5, probe log
    `edge_proj_diag6.log`; `Fireworks.java:19-23`) → `flightCount = 2` →
    lifetime [20,31], NOT the [10,22] an absent-component assumption yields.
    W5's first two windows were derived from the wrong range.
14. **`Stock::difficulty` assumes the difficulty CHANGES**: on the flat
    profile (default easy) `difficulty easy` prints "The difficulty did not
    change; it is already set to Easy" — the success-string wait times out
    (W3 gate-3 run 1). The witness dropped the call (nothing depends on the
    level); the harness quirk is recorded for future slices.
15. **Never summon inside a player's hitbox**: W2's fireball spawned at
    (0.5,65.5,0.5) with the player AT (0.5,64,0.5) — the box reaches y 65.8,
    so the fireball was hit on tick 1 (owner exemption absent: console
    summon → owner null; even owned, only same-vehicle passengers are exempt,
    Projectile.canHitEntity :368-376). The player now stands 2 blocks east.
16. **Assert-message guards**: `assert_eq!(a.st().x(), ..., match a.st().y()
    {...})` deadlocks on the FAILURE branch (the first argument's guard is
    alive while the message re-locks — HARNESS DEADLOCK GUARD masks the real
    assertion; hit in W2 gate-3 run 1). Read state into locals BEFORE the
    assert. Note assert_eq! message args evaluate only on failure — a green
    test can hide this pattern (S5 shipped with it until hardened).
17. **Client-sync label spacing ≠ server-tick span (ENT-edge_proj-12)**: a
    differential witness that samples the CLIENT position view cannot infer
    the true server-tick span between samples — labels are sync-delivery
    times, and a spacing-1 label pair can carry a multi-tick position delta
    (observed: dz=2.370 = a two-tick span under a spacing-2 flush). This made
    W1's pair filter flaky (2/8 runs). Any witness asserting a per-tick law
    must either sample SERVER-side ground truth (`data get entity` per
    `tick step 1`) or prove its observable is sync-independent.

## Open questions

1. **EyeOfEnder spawn branch end-to-end** — DECIDED (validator finding F2,
   2026-12-12, option (b)): the spawn branch (EnderEyeItem.java:101-120)
   stays SOURCE-TRACED with no runnable red on the flat profile; S8 is the
   CONSUME-branch parity control and ENT-edge_proj-07 is LATENT. Viability
   finding for option (a): SmolMC production has NO `place structure`
   implementation (grep of crates/sessions/src outside vanilla_likeness:
   zero matches — the world-area tests referencing it exercise the STOCK
   backend) and `smolmc-flat` generates no structures, so a stronghold
   fixture is infeasible on the SmolMC side today. A future stronghold-capable
   fixture (or production `place structure`) would make the spawn branch
   witnessable.
2. **Constructor launch speed 0.1** (AbstractHurtingProjectile:37-42
   `assignDirectionalMovement(direction, accelerationPower)`): the
   deterministic paths are the dispenser (needs a dispenser + redstone rig —
   not set up) and blaze AI (aim noise ±17° at 6 blocks, Blaze.java:238-241 —
   not deterministic). W1 pins the recurrence with a summon-supplied Motion
   instead. Whether SmolMC's 1.1 throw speed (policy) should ever be aligned
   with a vanilla path is a product question.
3. **`isPickable` semantics** for `canHitEntity` (spectator/creative targets
   of a fireball): the arrow-side equivalent is covered by
   `combat/pvp_ammo::arrow_pasautomated non-author review session (and its CMB-26 mask); the
   fireball-specific fixture (spectator target) was not built — the branch
   is source-traced (Entity.java:2178-2180) but unasserted.
4. **`noPhysics` exemption** (AbstractHurtingProjectile:139): no controllable
   `noPhysics` fixture was identified for the fireball case; source-traced
   only.
5. **SmolMC's 30 s throwable despawn policy** vs vanilla's indefinite flight
   (see Not covered): whether the policy should change is a product decision;
   the parity controls in this slice deliberately assert only the 26.3-verified
   owner-removal semantics (S6/W6/W6b).
6. **The exact stock per-tick position-flush trigger** (trap 7): the client
   view flushed nearly every tick for SMALL_FIREBALL despite
   `updateInterval(10)`; W1's fixed-point filter makes the witness
   cadence-agnostic, but the ServerEntity 26.3 gate/interpolation internals
   were not fully isolated.

## Not covered (with reasons)

- **Deflection/`onDeflection` acceleration_power changes** (:180-189): owned
  by the combat shield/deflection slice (hard scope limit).
- **`LargeFireball` explosion + 6.0 direct damage** (LargeFireball.java:33-59):
  the ghast leg beyond spawn is asserted only at the AddEntity level in W3 —
  the aimed flight makes the impact point position-dependent; the explosion
  contract stays source-traced (S-M11 citations).
- **Ghast fireball charge sounds** (levelEvent 1015/1016, Ghast.java:476-480):
  level events are filtered as command noise by the harness event readers used
  here (edge_drops_support `is_noise` precedent).
- **EyeOfEnder homing flight** (`updateDeltaMovement`, life > 80 death,
  surviveAfterDeath 4/5 item drop, EyeOfEnder.java:92-117): unreachable
  without a stronghold (open question 1 — decided: source-traced).
- **Firework elytra boost path** (FireworkRocketItem.use :52-72 — needs
  fall-flying elytra): not fixture-built; the block-use path (W5/S9) is the
  slice's coverage.
- **Firework rocket with explosion components** (STAR_ROCKET damage windows):
  owned by `combat/pvp_ammo.rs` (hard scope limit).
- **Fireball-vs-fireball / redirectable interactions**
  (Projectile.onHit :337-341 REDIRECTABLE_PROJECTILE): the tag covers
  `fireball` (large) — a ghast-fireball-vs-fireball collision needs two ghasts;
  out of scope.
- **Bubble-column effects** (`Projectile.onAboveBubbleColumn:198-211`):
  bubble columns are not fixture-supported in this harness.
- **`hurtServer=false` invulnerability end-to-end on the THROW-spawned
  fireball**: the contract is covered by
  `combat/edge_targets_special::small_fireball_not_deflected_nodamage`
  (summoned fireball; NBT-summon mask on SmolMC) — re-pinning it through the
  throw would duplicate without new observable surface (SmolMC silently
  ignores attacks on non-member/non-mob ids, combat.rs:4075-4220).
- **SmolMC's 30 s wall-clock `despawn_at` vs vanilla's indefinite flight**:
  a free SmallFireball has NO lifetime in vanilla (AbstractHurtingProjectile
  .tick :70-100 — it flies until it hits something or its chunk unloads);
  SmolMC despawns throwables at `now >= t.despawn_at` (30 s wall-clock,
  replication/entities.rs:646). Asserting the divergence end-to-end needs a
  30 s+ wait (impractical under `start_paused` virtual time and outside the
  slice's bounded-window discipline); the S6 window (10 ticks) deliberately
  stays clear of it. Recorded as an open product question, not a test.
- **The `hasChunkAt` disjunct of the :74 discard** (chunk-unload despawn):
  needs an unload/reload fixture at the fireball's position; source-traced
  only.

## Stock witness results

Gate-3 history (filter `vanilla_likeness::entities::edge_proj[_stock]`,
`VL_REFERENCE_ROOT=$REPO_ROOT`, `-- --ignored
--test-threads=2`):

| Run | Result | Notes |
|---|---|---|
| run 1 (`edge_proj_stock_run1.log`, EXIT=101) | 5 ok / 4 failed | W1: the exactly-10-tick-window design found no pairs (cadence reality, trap 7); W2: player stood inside the summon point (trap 15) + the nested-`st()` message deadlocked and masked the real failure (trap 16); W3: `Stock::difficulty` timed out on the already-easy world (trap 14); W6: MY expectation was wrong — the vanilla server kept the fireball flying (the :74 dead-branch discovery, trap 11) |
| run 2 (raw log OVERWRITTEN by run 4 — process slip, recorded here transparently; failure details survive in the diag logs + this table) | 8 ok / 2 failed | W1 redesign (fixed-point filter) GREEN; W3 GREEN (difficulty call dropped); W6 GREEN (survival expectation); W6b GREEN; W2 still failed: fuel-less fire DECAYS over air (trap 12); W5 failed: explosion found but outside the wrong [add+8, add+28] window (trap 13) |
| run 3 (`edge_proj_stock_run3.log`, EXIT=101) | 9 ok / 1 failed | W2 GREEN (support stone at (0,64,3)); W5 still failed at add+29 vs the wrong window upper edge — the `LifeTime` NBT probe (diag6) then established flight_duration = 1 → lifetime [20,31] |
| **run 4 (CANONICAL, `edge_proj_stock.log`, EXIT=0)** | **10 ok / 0 failed** | W5 window [add+16, add+38] + 36-step search; all ten witnesses green in 85.43 s |
| fix-round (`edge_proj_fix_stock.log`, EXIT=101) | 10 ok / 1 failed | W1 FLAKE (ENT-edge_proj-12): spacing-2 flush + lone dz=2.370 spacing-1 pair → 0 valid pairs. Characterization: rerun1/rerun2 11/11, solo1-5 all PASS (2/8 fails overall). FIX: server-side ground-truth sampling — validated 4/4 solo (`edge_proj_ent12_solo1-4.log`) + full suite 11/11 (`edge_proj_ent12_full.log`, EXIT=0) |

Final witness table (run 4):

| Witness | Contract pinned | Result |
|---|---|---|
| `stock_small_fireball_flight_matches_the_acceleration_inertia_recurrence` | Air recurrence `d2 = 0.95·d1 + 0.095` on SERVER-side per-tick ground-truth samples (ENT-12 fix); delta bound (0, 1.9); velocity round-trip; ON_FIRE ≤ 8 steps; x/y exact; no removal | ok (4/4 solo + full suite after the fix) |
| `stock_small_fireball_block_hit_places_fire_and_discards` | Fire at the face-relative air cell (with sturdy support) + discard at spawn+4 | ok |
| `stock_ghast_spawn_egg_spawns_ghast_which_fires_a_fireball` | Egg → ghast → 20-tick charge → LargeFireball owned by the ghast | ok |
| `stock_eye_of_ender_flat_world_spawns_nothing_and_consumes_nothing` | Flat-world CONSUME branch (no entity, no consumption) | ok |
| `stock_firework_rocket_block_use_launches_and_lifetime_explodes` | Item-use spawn (owner, delta), launch sound, lifetime [20,31] → event 17 + explosion in [add+16, add+38] + discard + consumption + 0 damage | ok |
| `stock_small_fireball_outlives_its_owner_disconnect` | The :74 owner branch is dead code — the fireball SURVIVES the owner disconnect and keeps flying | ok |
| `stock_ender_pearl_is_despawned_when_its_owner_disconnects` | The ThrownEnderpearl special case (`PlayerList.remove` :326-332) — the pearl IS despawned | ok |
| `stock_snowball_block_hit_breaks_with_entity_event_three` | Event 3 + discard on a BLOCK hit | ok |
| `stock_snowball_on_cow_deals_zero_with_the_thrown_source_tuple` | (thrown, owner, snowball) tuple + HP 10 on a cow hit | ok |
| `stock_ender_pearl_on_cow_registers_zero_damage_with_the_thrown_tuple` | (thrown, owner, pearl) tuple + HP 10 + removal | ok |

## Mutation / negative controls

Executed 2026-12-11 in the throwaway copy `${VL_WORK_DIR:-/tmp/vl-work}/ent-proj-mut`
(rsync of the working copy + APFS-cloned target; each mutation applied to
`replication/entities.rs`, targeted test run, then reverted and `cmp`-verified
against the working copy AND main — `M1/M2/M3-REVERTED-CMP-OK`,
`ALSO-MATCHES-MAIN`). Logs: `edge_proj_mut_m1.log`, `edge_proj_mut_m2.log`,
`edge_proj_mut_m3.log`.

| # | Mutation | Target | Expected | Observed | Verdict |
|---|---|---|---|---|---|
| M1 (break) | FireCharge impact branch: `vec![(air_cell, Material::Fire)]` → `Material::Air` (fire placement becomes a no-op) | S5 `..._block_hit_places_fire_and_discards` (GREEN parity control) | RED | RED — "expected the default fire state at (0,65,3), got air" | ✓ the parity control is sensitive to fire-placement breakage |
| M2 (flip) | `sim_tick_throwables`: add `if !self.members.contains_key(&t.owner) { sim_despawn; continue; }` after the remove (an owner-removal despawn contradicting 26.3) | S6 `..._is_not_discarded_when_its_owner_disconnects` (GREEN parity control) | RED | RED — "NO RemoveEntities may appear within the 10 post-disconnect ticks" fired with the removal present | ✓ S6 pins the 26.3 semantics: a future owner-removal "fix" is caught |
| M3 (red-flip) | FireCharge impact guard: add `&& info().name != "minecraft:water"` (vanilla-faithful air-only placement) | S5b `..._does_not_place_fire_into_a_water_cell` (designed RED) | GREEN | GREEN (EXIT=0) | ✓ the ENT-edge_proj-04 defect report is actionable: the derived fix flips the red |

## Runs and logs

All under local operational log (`entities/`):

| Log | Content | Exit |
|---|---|---|
| `edge_proj_session.log` / `.out` | session timeline (lock waits, memgates, build/gate markers) | — |
| `edge_proj_build0_attempt1_failed.log` | first build: 7 compile errors (5× `matches!(e.pkt, …)` missing the `&` borrow for `RemoveEntities`/`EntityEvent` patterns + the `ids` move; 1 unused var) — MY bugs, fixed before any test ran | 101 |
| `edge_proj_build1.log` | build after the fixes: clean, 23 tests listed | 0 |
| `edge_proj_dev_run1.log` | gate-2 run 1: 1 ok / 12 failed / 9 ignored — S4 hit the HARNESS DEADLOCK GUARD (my predicate called `b.entity()` inside `until`), B2/B3 lacked the impact controls | 101 |
| `edge_proj_dev_run2.log` | gate-2 run 2 (after the S4/B2/B3 fixes): 1 ok / 12 failed / 9 ignored — S6 still the old (wrong) discard expectation | 101 |
| `edge_proj_diag_proven_cow.log` | the existing twin `projectiles_deep::snowball_hit_on_cow_registers_but_deals_zero_damage` run standalone: FAILED at its DamageEvent assertion (ENT-08 corroboration for B2) | 101 |
| `edge_proj_dev.log` | gate-2 run 3 (full slice, CANONICAL): **2 ok / 11 failed / 10 ignored** — every red at its intended assertion | 101 |
| `edge_proj_dev_run4_final.log` | gate-2 confirmation with the final binary (smolmc filter): 2 ok / 11 failed / 0 ignored | 101 |
| `edge_proj_stock_run1.log` | gate-3 run 1: 5 ok / 4 failed (see Stock results) | 101 |
| `edge_proj_stock_run3.log` | gate-3 run 3: 9 ok / 1 failed (W5 window) | 101 |
| `edge_proj_stock.log` | **gate-3 run 4 CANONICAL: 10 ok / 0 failed** | **0** |
| `edge_proj_diag*.log` (1-6) | throwaway probes: fire decay (3/4/5), `LifeTime` NBT = 25 (6), cow-twin corroboration | mixed |
| `edge_proj_mut_m1/m2/m3.log` | mutation controls (above) | 101/101/0 |
| `edge_proj_fix_session.log` / `_v2.out` | fix-round session timeline (v1 wedged on the memgate float-comparison bug — killed by the coordinator; v2 fixed: integer swap extraction + gate-BEFORE-lock) | — |
| `edge_proj_fix_dev.log` | fix-round gate-2: 14 tests — 3 passed (S5 support-stone, S6, S8 CONSUME-branch) / 11 failed at INTENDED assertions (incl. the new S5c fuel-less red @ :623; 5× contract-wait mod.rs:704: S3/S7/S9/B2/B3) | 101 |
| `edge_proj_fix_stock.log` | fix-round gate-3: 10 passed / 1 failed — the W1 FLAKE alarm (ENT-edge_proj-12) | 101 |
| `edge_proj_flake_r1.log` / `_r2.log` | flake-characterization full-suite reruns: 11/11 ok each (flight witness PASS) | 0 / 0 |
| `edge_proj_flake_solo1-5.log` | 5 solo flight-witness runs (pre-fix): all PASS (26.5-28.2 s) | 0 ×5 |
| `edge_proj_ent12_solo1-4.log` | FIXED witness (server-side sampling): 4/4 solo PASS (23-26 s) | 0 ×4 |
| `edge_proj_ent12_full.log` | FIXED full suite: 11/11 ok (108.07 s) | 0 |
| `edge_proj_flake_session.log` / `edge_proj_ent12_session.log` | session timelines (v2 gate-BEFORE-lock pattern) | — |

Memory gate before every cargo invocation (`memused.sh` < 62000 MB + swap
< 2000 MB; observed 55.6-61.2 GB used, swap ~674 MB). Build lock
`entities/build.lock` held for the whole session (acquire → hold phase →
sentinel release); stock runs used `--test-threads=2` throughout.

## STATUS

**Gate-1 validated — ACCEPT (2026-12-11).** Fresh non-author re-audit
(automated non-author review session) returned blocking-EMPTY: F1 (support stone [0,64,3] + S5c +
W2b) + F2 (S8 CONSUME-branch parity control) resolved source-correctly;
ENT-12 flaky flight witness fixed via server-side ground-truth sampling
(strictly stronger, not weakened); non-blocking F3-F11 applied; regression
scan clean. Residuals R1-R7 (LOW/INFO doc+evidence) routed to a polish
follow-up. All 14 SmolMC-side tests (3 parity controls + 11 designed reds
after the F1/F2 fix round) + 11 stock witnesses (the original 10 GREEN on
gate-3 run 4; the fuel-less twin added in the fix round; W1 re-engineered
to server-side ground-truth sampling in the ENT-edge_proj-12 fix round —
flake characterized 2/8 runs, fix validated 4/4 solo + full suite 11/11)
are new and have completed the Awaiting-validation → gate-1 lifecycle
(AUTHORING §5). The designed reds
are defect reports (ENT-edge_proj-01..04, 06..10; 05 RETRACTED with the
corrected 26.3 analysis) and stay red until a production owner acts on them —
they are NOT weakened, ignored or skipped (no `#[ignore]` on any SmolMC-side
test). No production file, no existing test contract and no shared harness
file was edited (EXPAND mode); the mutation controls ran in the throwaway
copy `${VL_WORK_DIR:-/tmp/vl-work}/ent-proj-mut` and every mutation was reverted
(`cmp`-verified against the working copy and main). The only shared-tree
writes are the three `edge_proj_*` files + this doc, delivered to
`scratchpad/entities/staging/`.
