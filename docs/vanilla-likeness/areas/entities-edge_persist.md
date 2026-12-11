# Entities edge slice: `edge_persist` — entity save/load round-trip (scout row A4)

Slice: `edge_persist` (P1, scout inventory row A4 — **Persistence, save/load
round-trip**). Mode: EXPAND/AUDIT (tests only; no production, no shared
harness, no existing-test edits). Copy: `${VL_WORK_DIR:-/tmp/vl-work}/ent-persist` (created
from main checkout `6dc8c5e9dca5cf7ee4d37847d23be915cf67847f` via
`scripts/vanilla_likeness/isolated_copy.sh ent-persist`). All tests are
**gate-1 validated — ACCEPT (2026-12-10)** and integrated on main (`e1b66be`).

## Scope

Entity state surviving a world save/restart: position, health, age, owner,
passengers, leashes, effects, persistent flags — through the vanilla path
`stop` → `MinecraftServer.stopServer` → `saveAllChunks`
(`MinecraftServer.java:620,712`) → `world/level/chunk/storage/EntityStorage.java:31`
(per-chunk `Entities` NBT via `Entity.saveWithoutId`, `world/entity/Entity.java:2241-2318`)
→ next start `EntityStorage.loadEntities` → `EntityType.loadEntityRecursive`
(`EntityType.java:340-395`) → `Entity.load` (`Entity.java:2325-2400`) →
re-pairing `ChunkMap.addEntity` → `ServerEntity.sendPairingData`
(`ServerEntity.java:331-390`).

## Files and registration

New files (copy only; registered in the COPY's `entities/mod.rs` by appending):

- `crates/sessions/src/vanilla_likeness/entities/edge_persist_support.rs`
  — restart rig (`Rig`, `Restarted`) + wire readers + the
  `ClientboundSetPassengersPacket` decoder + UUID `[I;a,b,c,d]` helpers.
- `crates/sessions/src/vanilla_likeness/entities/edge_persist_smolmc.rs`
  — SmolMC side: 1 rig control + 1 root-cause MISSING red.
- `crates/sessions/src/vanilla_likeness/entities/edge_persist_stock.rs`
  — 10 stock witnesses (field matrix).

`mod` lines appended at the end of `entities/mod.rs`:

```rust
mod edge_persist_smolmc;
mod edge_persist_stock;
mod edge_persist_support;
```

## Restart mechanics (both backends, no shared-harness change)

- **Stock**: `harness/stock.rs:451 fn restart()` / `:459 restart_with()` —
  `stop` (saves the world within 90 s) then a new process on the SAME work
  dir; the rig re-freezes before rejoining. The new server runs in real time
  until `tick freeze`; the unattended level ticks are measured as
  `window_ticks = game_time(at re-freeze) − game_time(before stop)` and kept
  for diagnostics ONLY — the window cannot change entity state (trap 2).
  Precedent: the world area's `edge_wres_rst_*` stock witnesses (6/6 pass,
  `world-edge_wres.md`).
  All stock waits in this rig are **real-time bounded** (50 ms
  `spawn_blocking` yields — the harness `settle` pattern): under
  `#[tokio::test(start_paused = true)]` a virtual `Stock::quiet()` sleep
  resolves near-instantly, so a quiet-based wait can spin past the
  server's real-time chunk sends (observed on the first run: all 10
  witnesses failed `client loaded` with an empty event mirror while the
  server itself started, took the gamerule and froze fine). When a wait's
  predicate turns true, the rig additionally drains 150 ms of real time so
  the packets that follow in the same server flush (the `SetEntityData`
  after an `AddEntity`, the pairing `SetPassengers`) are processed before
  the test asserts — the drain never steps the level, so the cadence math
  stays exact.
- **SmolMC**: `Server::start_with_save` (`harness/mod.rs:475`) +
  `WorldSave::checkpoint` (`world_save.rs:357`) + `Server::shutdown`
  (`harness/mod.rs:741`) — the same public APIs
  `world/edge_wres_rst_support::Rr` uses; that rig is `pub(super)` to
  `world/`, so the pattern is re-implemented in
  `edge_persist_support.rs`. **No harness patch was needed** (the
  coordinator's "restart is STOCK-only" note refers to `harness/stock.rs`;
  the SmolMC restart path exists and is used by `world/edge_wres_rst_*`).

## Coverage table

| Mechanic | Vanilla source (path · method/key) | Test | Boundaries / rows |
| --- | --- | --- | --- |
| Mob persistence root cause (SmolMC) | `PersistentEntitySectionManager.java:35`, `EntityStorage.java:31`, `Entity.java:2241/2325`; `world_save.rs:1` + `item_section.rs` + `level_rules.rs` (no entity section) | `edge_persist_smolmc::cow_persists_across_smolmc_save_restart` | red (MISSING); pre-restart AddEntity control in the same scenario |
| Rig control (block overlay persists) | same save/reload shape; `world/persistence.rs` precedent | `edge_persist_smolmc::rig_control_placed_block_persists_across_smolmc_restart` | green control; `window_ticks == 0` |
| Health | `LivingEntity.java:761` (`Health` float), `:837` (`getFloatOr`), index 9 FLOAT (`LivingEntity.java:185`, `EntityDataSerializers.java:58`) | `edge_persist_stock::stock_cow_health_survives_a_same_world_restart` | summon NBT `Health:7.5f` (SNBT float suffix, `SnbtGrammar.java:446-448`); exact `Float(7.5)` both sides; UUID identity across restart |
| Baby age flag | `AgeableMob.java:161-168/176-183` (`Age`/`setAge`), `:145-153` (boundary-crossing sets `DATA_BABY_ID`), `:209-217` (+1/tick growth), index 16 BOOLEAN | `…stock_baby_cow_flag_survives_a_same_world_restart` | `Age:-1000` → `Bool(true)` before and after; 1000-tick growth horizon ≫ window |
| Adult negative | `AgeableMob.java:38-40` (default age 0), `ServerEntity` ctor (`getNonDefaultValues` — defaults never paired) | `…stock_adult_cow_has_no_baby_flag_before_or_after_restart` | index 16 ABSENT both sides + health control proves existence |
| Sheep color | `Sheep.java:190-201` (`Color` via `DyeColor.LEGACY_ID_CODEC`), `DyeColor.java:48` (BYTE), `:33` (PURPLE=10), index 18 low nibble | `…stock_sheep_color_survives_a_same_world_restart` | `Color:10b` → `Byte(10)` exact both sides |
| Sheep sheared flag | `Sheep.java:192/199` (`Sheared`), `:255-265` (bit 4), index 18 | `…stock_sheared_flag_survives_a_same_world_restart` | `Sheared:1b` → `Byte(16)` exact both sides |
| Owner + tame + sit (EntityReference) | `TamableAnimal.java:56-64` (`Owner` via `EntityReference.store` → `UUIDUtil.CODEC` int[4], `EntityReference.java:104-106`, `UUIDUtil.java:24,68-77`), `:66-85` (restore → `setTame(true,false)` + `Sitting`), flags bits 4/1 (`:122-137,151-166`), index 18 BYTE (`TamableAnimal.java:42`) / 19 OPTIONAL_LIVING_ENTITY_REFERENCE (`TamableAnimal.java:43`) | `…stock_tamed_sitting_wolf_owner_survives_a_same_world_restart` | owner UUID = the client's own login UUID (`ClientboundLoginFinishedPacket`); `Byte(5)` + `OptUuid(Some(uuid))` exact both sides; wolf health 8.0 control (`Wolf.java:205-207`) |
| Passengers | `Entity.java:2299-2312` (`Passengers` list, `saveAsPassenger` = id + full `saveWithoutId`; rider `Pos` = `(vehicle.x, own y, vehicle.z)` `Entity.java:2241-2246`), `SummonCommand.java:62-64` (postLoad `snapTo` applies at EVERY recursion level), `EntityType.java:386-393,404-416` (`loadPassengersRecursive` + `startRiding`, no reposition `Entity.java:2661-2696`), `ServerEntity.java:373-379` (pairing SetPassengers), `ClientboundSetPassengersPacket.java:34-35` (id 0x6d, `generated/ids.rs:185`) | `…stock_cow_passenger_relation_survives_a_same_world_restart` | cow+zombie (both NoAI); the passenger NBT `Pos` 65.4 is deliberately overridden by the command position (pinned trap); SetPassengers(cow→[zombie]) before and after; both positions exact `[8.5, 64.0, 0.5]` both sides |
| Effects (direct flag) | `MobEffects.java:39` (GLOWING), `LivingEntity.java:4290-4292` + `:863,916,942-948` (`updateGlowingStatus` → shared flag 6), `Entity.java:257` (index 0), persistence `LivingEntity.java:768-770/827-835` (`active_effects`) | `…stock_glowing_effect_flag_survives_a_same_world_restart` | `/effect give … 149 0 true` (2980 t, `EffectCommands.java:63-64,93-94`); bit 6 within ≤2 ticks before and after; health 10.0 control |
| Effects (damage cadence) | `WitherMobEffect.java` (interval 40, 1.0/tick application, no floor), `MobEffectInstance.tickServer` (duration before decrement), `LivingEntity.java:500,868-890` (`tickEffects` every tick, NoAI-independent), sync lag `ServerLevel.tick:387` (chunkSource.tick) before `:443` (entityManager.tick), window immunity `SimulationChunkTracker.java:19` + `ChunkLevel.java:64-66` + `ServerLevel.java:419` | `…stock_wither_effect_damage_cadence_survives_a_same_world_restart` | exact cadence: no damage before duration 2960 (tick 21), 9.0 observed at tick 22; post-restart first damage at exactly `k* = (2958 mod 40)+1 = 39`, observed at 40, 8.0 through tick 42 (the window cannot tick entities — trap 2; no U gate) |
| Fire ticks + burning flag | `Entity.java:2252/2342` (`Fire` short), `:582-590` (baseTick: 1.0 damage at `fireTicks % 20 == 0`, decrement), `:603,626-627` (shared flag 0 from `remainingFireTicks`), `Entity.tick:538-555` (baseTick every tick, NoAI-independent), window immunity `SimulationChunkTracker.java:19` + `ChunkLevel.java:64-66` + `ServerLevel.java:419` | `…stock_fire_ticks_and_burning_flag_survives_a_same_world_restart` | `Fire:400s` (SNBT short suffix, `SnbtGrammar.java:414`); damage+flag at entity tick 1, observed at tick 2; post-restart bit 0 within ≤2 ticks (arrives with the pairing data — non-default shared flag); health 9.0 stable through 3 observations (next damage at level tick 19, observed at 20 — outside the 5-step window for ANY window length, trap 2) |

## Defects

| ID | Class | Test(s) | Vanilla expectation + source | Observed SmolMC | Repro |
| --- | --- | --- | --- | --- | --- |
| ENT-edge_persist-01 | MISSING | `edge_persist_smolmc::cow_persists_across_smolmc_save_restart` (red); field matrix stock-only (see not-covered) | Every loaded non-player entity is saved to the region file on `stop` and reloaded + re-paired on the next start: `PersistentEntitySectionManager.java:35`, `EntityStorage.java:31`, `Entity.saveWithoutId/load` (`Entity.java:2241,2325`), `MinecraftServer.java:620,712` | No mob survives a SmolMC save/restart: `world_save.rs:1` checkpoints only the block overlay, `item_section.rs` (inventories/containers/time) and `level_rules.rs` (gamerules) — there is no entity section; after `checkpoint` → `shutdown` → `start_with_save` + rejoin, no cow AddEntity arrives within 200 virtual ticks | `CARGO_TARGET_DIR=$PWD/target/vanilla-likeness-opt scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_persist_smolmc -- --test-threads=4` |

Related (not duplicated): `world/edge_dims_level.rs` cow-across-restart is
recorded there as WLD-edge_dims-11; this slice reports the same root cause
from the entities side with the full save/load trace and the field matrix.

## Results (executed)

- **Slice run** (SmolMC backend, final): `edge_persist_smol3.log`,
  `--test-threads=4`, copy at `6dc8c5e` + these files,
  `target/vanilla-likeness-opt` (APFS clone of main's cache),
  `CARGO_BUILD_JOBS=2 nice -n 10`, `EXIT=101`: **12 registered, 1 passed,
  1 failed, 10 ignored** (the ignored are the opt-in stock witnesses).
  - `rig_control_placed_block_persists_across_smolmc_restart` — **PASS**:
    the rig's `checkpoint` → `shutdown` → `start_with_save` reload works;
    the placed stone survives and `window_ticks == 0`.
  - `cow_persists_across_smolmc_save_restart` — **FAIL (expected red,
    ENT-edge_persist-01)**: the pre-restart cow control passed, then after
    the restart the client received 40 chunks + SetTime packets through 200
    virtual ticks and no cow AddEntity ever arrived. The failure point is
    the post-restart wait, so the restart itself demonstrably happened.
  - Run history: `edge_persist_smol1.log` died on 21 compile errors (all
    fixed before `smol2`); `smol2` and the final `smol3` both show the
    1/1/10 breakdown with the red failing at the same post-restart wait.
- **Stock witnesses**: 10/10 pass (`edge_persist_stock3.log`,
  `--test-threads=2`, `EXIT=0`, 86.96 s) — see "Stock witness results".
- **Mutation/negative controls** (throwaway copy
  `${VL_WORK_DIR:-/tmp/vl-work}/ent-persist-mut`, driver
  `scratchpad/entities/edge_persist_mutations.py`, logs in
  `scratchpad/entities/mut_edge_persist/`): all three mutants **FAIL
  exactly at the intended assertion** and the copy was reverted
  byte-verified after each:
  - M1 (`M1_s1_health_7_6`, EXIT=101): S1 post-restart health expectation
    7.5→7.6 fails at the post-restart health assert (line 113).
  - M2 (`M2_s9_cadence_shift`, EXIT=101): S9 cadence loop shifted one tick
    (`k*+1`) fails at level tick 40 — the first observed-damage tick.
  - M3 (`M3_s6_owner_flip`, EXIT=101): S6 post-restart owner UUID
    byte-flipped fails at the owner-UUID assert (line 555).

## Traps found while tracing

1. **Synched-data indices follow declaration order, not `define()` call
   order.** `SynchedEntityData.defineId` ids come from
   `util/ClassTreeIdRegistry.java` (per-class sequential ids, superclasses
   first, static-init order). `Entity` declares `DATA_CUSTOM_NAME` (266)
   before `DATA_CUSTOM_NAME_VISIBLE` (267) but the constructor *defines*
   VISIBLE first (`Entity.java:340-341`); ids are 2 and 3 respectively.
   Health is index 9 because `LivingEntity` declares
   `DATA_HEALTH_ID` second (`LivingEntity.java:184-185`) even though its
   `defineSynchedData` defines it sixth. Count declarations.
2. **The post-restart unfrozen window cannot tick entities.** A restarted
    stock server runs in real time until `tick freeze`, but with no player
    online no chunk holds a simulation ticket: `SimulationChunkTracker`
    reports level 33 for chunks it does not track (`SimulationChunkTracker.java:19`,
    `defaultReturnValue((byte) 33)`), and `ServerLevel.tick` ticks an entity
    only when it is a `ServerPlayer` or inside the entity-ticking range
    (`ServerLevel.java:419` → `DistanceManager.java:164-166` →
    `ChunkLevel.java:64-66`: `isEntityTicking(level) = level <= 31`). So
    fire ticks, effect durations and health keep their SAVED values across
    the window — the cadence witnesses assert the exact constant-phase
    cadence (wither: first post-rejoin damage at level tick 39; fire: level
    tick 19) with no window gate. Observed the hard way: an earlier
    window-decrement model predicted wither damage at k* = 18 for U = 21 and
    the run showed no damage through tick 19 (`edge_persist_stock_s9.log`);
    the source trace above is the explanation, and the corrected witness
    asserts the source-derived cadence exactly.
3. **One-tick metadata sync lag.** `ServerLevel.tick` runs
   `getChunkSource().tick` (line 387 → `ChunkMap.tick` → `sendChanges`,
   `ChunkMap.java:1365-1368`) BEFORE `entityManager.tick` (line 443), so an
   entity change at level tick T reaches the client after tick T+1. The
   wither/fire witnesses pin this lag exactly.
4. **Summon NBT does not set position — for the summoned entity OR its
   passengers.** `SummonCommand.createEntity` (`SummonCommand.java:62-64`)
   loads the entity from NBT (`finalize=false`) then `snapTo`s the command's
   `pos` via a postLoad processor; `EntityType.loadEntityRecursive`
   (`EntityType.java:386-393`) applies that processor at EVERY recursion
   level — `loadPassengersRecursive` (`:404-416`) passes it into each
   passenger's own `loadEntityRecursive`, AFTER `Entity.load` had applied
   the passenger's NBT `Pos` (`Entity.java:2325-2336`). Coordinates come
   from the command argument alone (pinned empirically by the passenger
   witness: NBT `Pos` 65.4, observed 64.0 = the command position).
5. **SNBT tag types matter.** `Health` is read with `getFloatOr` → needs the
   `f` suffix; `Fire` with `getShortOr` → `s` suffix; `Color` with
   `DyeColor.LEGACY_ID_CODEC = Codec.BYTE` → `b` suffix; `Age` with
   `getIntOr` → plain int. (`SnbtGrammar.java:412-448`.)
6. **Pairing sends only non-default metadata** (`ServerEntity` ctor:
   `trackedDataValues = getNonDefaultValues()`), so "index absent" is the
   exact wire form of a default value (the adult-cow negative).
7. **NoAI gates `aiStep` only.** `baseTick` (fire flag, `Entity.java:603`)
   and `tickEffects` (`LivingEntity.java:500`) still run every tick, so
   burning/withering progresses on a NoAI specimen while its position stays
   exact.
8. **`setAge` only updates the baby flag when crossing 0**
   (`AgeableMob.java:145-153`); a freshly loaded entity has `age = 0` /
   `DATA_BABY_ID = false`, so `Age:-1000` sets the flag — but a save with
   `Age:0` must NOT produce one.
9. **SmolMC mob identity is its own scheme.** SmolMC entity UUIDs are
   `SMOLMC@…` (`replication/mobs.rs` id allocator) and `/summon` ignores mob
   NBT (LXM-05) — matching a SmolMC specimen by an NBT-supplied UUID fails
   before the restart (this is where `world/edge_wres_rst_entity` dies on
   SmolMC); match by kind on the SmolMC side.
10. **Console effect commands need no op, but their English feedback text is
    not in `unz/data`** — the witnesses prove `effect give` by the protocol
    consequence (flag/health change, bounded), not by console text.
11. **`doMobSpawning false` persists** (gamerules are level data) — set once
    at rig start it keeps `@e[type=minecraft:cow,limit=1]` unambiguous after
    the restart too.
12. **A quiet-based wait can spin past a real-time server.** Under
    `start_paused`, `Stock::quiet()`'s `tokio::time::sleep` resolves via
    virtual-clock auto-advance in near-zero real time, so a 200-iteration
    quiet wait can finish before the server has sent the first chunk batch
    (observed: empty event mirror at the failed predicate). The rig's waits
    therefore yield real time (`spawn_blocking` + `thread::sleep`, the
    harness `settle` pattern) and never step the level, so frozen-state
    cadence math stays exact. (`world/edge_wres_rst_support::wait` uses the
    quiet pattern; its witnesses pass, but this rig does not rely on that
    scheduling luck.)
13. **Assert diagnostics that read the event mirror can mask the real
    failure with the harness deadlock guard.** `Client::events_since` locks
    `ClientState`; `assert_eq!` evaluates its message arguments only on the
    failure path — so a failed assert whose diagnostic calls
    `c.events_since(0)` while a `c.st()` guard is alive aborts with the
    `HARNESS DEADLOCK GUARD` panic (`harness/mod.rs:108-118`) and the real
    assertion failure is lost (observed: the wither witness failed with
    only the guard panic in its log). Every diagnostic in this slice
    captures `let ev = c.events_since(0);` BEFORE taking the guard, and
    live-code `events_since` reads (e.g. the passenger witness's
    `SetPassengers` decode) are hoisted above the guard block too.
14. **A just-true wait predicate has not seen the rest of the flush.** The
    client pump yields between packets of one server flush, so `AddEntity`
    can be processed while its consecutive `SetEntityData` (or the pairing
    `SetPassengers`) is still in flight; an assert taken immediately after
    a `tracked(...)` predicate can then read a half-applied state. When a
    wait's predicate turns true on Stock, the rig drains 150 ms of real
    time (bounded, never steps the level) before returning.

## Open questions

1. **Leash persistence.** Save key traced (`Mob.java:424,450` →
   `Leashable.java:74-87`, `leash` = `LeashData.CODEC` xor of UUID/block-pos)
   and the restore chain exists (`Leashable.restoreLeashFromSave:90-110`,
   pairing sync `ServerEntity.java:382-385` → `ClientboundSetEntityLinkPacket`),
   but the harness has no SET_ENTITY_LINK (0x66) decoder and a console-only
   leash setup (fence knot + UUID/pos reference) is unexplored. Deferred to
   a dedicated leash slice rather than guessed here.
2. **LoveCause** (`Animal.java:103-113`, `EntityReference.store`): the save
   key is traced, but its wire-observable consequence (hearts) is
   particle/event-timing heavy with no bounded exact observation found
   within this slice's budget.
3. **`PersistenceRequired`** (`Mob.java:419,448`): saved/restored; its
   observable consequence (despawn immunity) needs forced chunks or
   128-block geometry — live despawn behavior is already covered by
   `edge_spawn_despawn.rs`; the across-restart variant is not authored.
4. **`repositionEntityAfterLoad`** (`Entity.java:2381-2383`, default true):
   could a reloaded mob be nudged off its saved `Pos` by collision
   resolution? RESOLVED for this slice's scenarios: every witness that
   asserts the exact position (S4 sheep, S6 wolf, S7 cow+zombie, S8 cow,
   S10 cow) passes with `[8.5, 64.0, 0.5]` on both sides — NoAI
   flat-ground mobs stay exactly on their saved spot across the restart.
   A geometry where repositioning could bite (slopes, water, mobs pressed
   against walls) is out of this slice's scope.
5. Whether `MobEffectInstance` `Details` round-trip is lossless for
   non-default `ambient`/`showIcon` values (the CODEC stores them; the
   witnesses only exercise command-applied defaults).

## Not covered (with reasons)

- **Leash/knot persistence** — open question 1 (decoder + setup gap).
- **LoveCause** — open question 2 (no bounded wire observation).
- **PersistenceRequired across restart** — open question 3 (geometry/setup).
- **Ground item entities across restart** — item-entity family is owned by
  `items/`/`edge_drops` (cross-area dedup map §5); SmolMC's `item_section.rs`
  persists inventories/containers, not ground items, but that is not this
  slice's family.
- **XP orbs** (`ExperienceOrb.java:285-294` saves `Health`/`Age`) — SmolMC
  spawns no orbs at all (ENT-03) and orb summonability is unverified; xp
  slice family (scout I2).
- **Per-field SmolMC reds** (health/age/color/owner/passengers/effects/fire)
  — each would fail at the same first observation (mob absent) as
  ENT-edge_persist-01; the field contracts are carried by the stock
  witnesses (which pass), and repeating eight identical root-cause reds
  would pad counts without information. Documented here instead.
- **Raw region-file NBT format** — exclusion #12 (not protocol-observable;
  persistence is tested through server behavior).
- **Conversion flags** (`ConversionType.java:148-158`) — that is the
  `edge_conv` slice (scout D5), not persistence.

## Stock witness results

Final: **10/10 PASS** — `edge_persist_stock3.log`,
`VL_REFERENCE_ROOT=$REPO_ROOT`,
`-- --ignored --test-threads=2`, `EXIT=0`, 86.96 s, copy at `6dc8c5e` +
these files, `CARGO_BUILD_JOBS=2 nice -n 10`. Per-witness single runs that
established the fixes: `edge_persist_stock_s7.log` (passenger, 15.85 s),
`edge_persist_stock_s9b.log` (wither, 21.84 s),
`edge_persist_stock_s10b.log` (fire, 16.28 s).

Iteration history (kept as evidence, all under
`scratchpad/entities/`):

1. `edge_persist_stock1.log` (`--test-threads=2`): all 10 failed `client
   loaded` with an empty event mirror — the quiet-based wait spun past the
   real-time server under `start_paused` (trap 12). Fixed: real-time
   `spawn_blocking` yields.
2. `edge_persist_stock_t1.log`: S1 health alone — PASS (14.91 s), first
   end-to-end proof of the rig.
3. `edge_persist_stock2.log`: **7 pass / 3 fail**:
   - S7 (passenger): my expectation was wrong — the zombie loaded at the
     COMMAND position `[8.5, 64.0, 0.5]`, not at its NBT `Pos` 65.4: the
     `SummonCommand` postLoad `snapTo` applies at every recursion level
     (trap 4). Fixed the expectation (never weakened): both entities at
     `POS` both sides, NBT `Pos` kept in the fixture as the pinned trap.
   - S9 (wither): failed behind the harness deadlock guard — a failed
     assert whose diagnostic called `events_since` while a `c.st()` guard
     was alive masked the real failure (trap 13). Fixed the pattern
     everywhere (event snapshots captured before guards; live-code
     `events_since` reads hoisted out of guard blocks).
   - S10 (fire): the `U ≤ 12` window gate tripped (U = 21). The gate
     guarded a phantom: the unattended window CANNOT tick entities (trap
     2) — no player → no simulation ticket → untracked chunks report level
     33 (`SimulationChunkTracker.java:19`) → outside the entity-ticking
     range (`ServerLevel.java:419`, `ChunkLevel.java:64-66`). Gates
     removed; cadence asserted at the exact constant phase.
4. `edge_persist_stock_s9.log` (S9 alone after the mask fix): the real
   failure unmasked — the old window-decrement model predicted damage at
   k* = 18 (U = 21) but no health change arrived through tick 19; the
   event dump showed the cow paired at t65 with health 9.0 and no further
   EntityData. Source trace (trap 2) explained it: the window does not
   decrement anything. Corrected: duration at the first stepped tick is
   exactly the saved 2958 → k* = (2958 mod 40) + 1 = 39, damage observed
   at 40, 8.0 through 42.
5. Single-witness re-runs after the fixes: S7 PASS, S9 PASS, S10 PASS
   (logs above) → full suite 10/10 (`stock3`).

Also hardened during the iterations: `wait` now drains 150 ms of real time
when its predicate turns true on Stock (trap 14 — consecutive packets of
one server flush may still be in flight), so post-rejoin asserts never
read a half-applied state.

## STATUS

**gate-1 validated — ACCEPT (2026-12-10); integrated on main (`e1b66be`).**
All four gates carry empirical evidence: gate-1 fresh non-author validator
ACCEPT (9 areas independently re-derived from `unz/` — ENT-edge_persist-01
persistence path, the control/red differential via REAL restart APIs
`Server::start_with_save`/`WorldSave::checkpoint`/`Server::shutdown`, the S7
snapTo fix toward-vanilla with live stock proof, the window/tick-range model,
trap-13 deadlock-mask elimination, the 10 stock witnesses, doc-block
discipline, mutation 3/3, not-covered reasons); gate-2 SmolMC 1 passed /
1 failed / 10 ignored on main (`edge_persist_integ.log`, EXIT=101, compile
clean — control `rig_control_placed_block_persists...` PASS proves the restart
mechanism works, the cow red `cow_persists...` FAIL at `edge_persist_support.rs:283`
is the clean ENT-edge_persist-01 MISSING defect report — a valid control/red
differential); gate-3 stock 10/10 (`edge_persist_stock3.log` EXIT=0 86.96s);
gate-4 mutation 3/3 killed at intended assertions (staged stock.rs cmp-IDENTICAL
to `.pristine`, no residue). Author delivered un-fmt'd; coordinator rustfmt
--edition 2024 (1.11.0) with `rustfmt(staged)==main` byte-identity verified
(formatting-only). The cow red remains the designed defect report — NOT
weakened. Two NON-BLOCKING polish observations (validator: no fixes required
before integration): O-1 doc-comment citation line-drift ±1-4 (routed to the
author DOC-ONLY as a follow-up; methods correct, no expected-value dependency),
O-2 control's trivially-true `window_ticks==0` assert (documented/harmless, no
fix). No production, shared-harness, existing-test, or main-index file was
edited anywhere; no harness patch was needed (EXPAND mode).
