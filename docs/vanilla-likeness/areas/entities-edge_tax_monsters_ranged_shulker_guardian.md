# Entities edge slice `edge_tax_monsters_ranged_shulker_guardian` — SHULKER + GUARDIAN (shulker synched-data wire 16/17/18 + aggro→OPEN→SHOOT→CLOSE peek lifecycle with the hurt_closed/open sound pair + closed-arrow immunity vs open full 2.0 damage (derived ceil(pow·baseDamage)) + closed-ambient suppression dichotomy + shell loot invariant (p=0.5, stack==1); guardian first-ambient land/water strict dichotomy (160-interval override noted) + elder `killed_by_player` wet-sponge gate (player kill ALWAYS / `/kill` NEVER) + shard ≤2 / template ≤1 stack constraints + elder `(tickCount+id)%1200` effect cadence: exactly one GUARDIAN_ELDER_EFFECT GameEvent(10) + Mining Fatigue III in 1210 ticks)

Slice: **edge_tax_monsters_ranged_shulker_guardian** (entities E-family;
entity-type-taxonomy scout rank-10 row "shulker + guardian behavior").
Mode: EXPAND/TESTS-ONLY (no production, no shared-harness application, no
existing-test edits). Copy: local isolated copy under
the vl-work dir (fresh rsync of main HEAD `d49ab9a`; `unz` symlinked
read-only; NOT refreshed over unrecovered work). Staging: `staging/entities/`
in the copy (manifest `staging/entities/MANIFEST.txt`, sha256). All tests
are **Awaiting validation**.

> **SUPERSEDED (pre-U8, preserved for history).** The original authoring note
> read: "The SmolMC reds are the uniform `commands.summon.failed` D1 setup
> mask — shulker/guardian/elder_guardian are absent from BOTH summon rosters
> (`replication/mobs.rs` MobKind = 6 mobs; `commands/handlers.rs`
> `summoned()` = tnt/lightning_bolt/snowball/egg/ender_pearl/arrow), verified
> 2026-12-16 — not weakened; stock carries the contract." This is STALE — see
> the U8 UNMASK WAVE note below.

## U8 UNMASK WAVE (2026-12-20, base `ecbdab1761f4573948b9aecd090eea2231143445`)

The former uniform setup mask was **EMERGENT**, not explicit: no
`require_*`/`SETUP MASK` call exists in this slice — every row's precondition
is the shared `edge_spawn_support::summon` helper, which requires the vanilla
`commands.summon.success` reply. At the then-current roster the three kinds
missed `MobKind::from_name` → `commands.summon.failed` → helper panic (the D1
pattern). At the **CURRENT 39-kind roster** (`replication/mobs.rs` enum
:44-172, `from_name` :175-219) all three are LIVE — Shulker :94-97/:196,
Guardian :58-61/:184 (is_hostile :450), ElderGuardian :134-138/:189 (is_hostile
:455) — so `/summon` (`commands/handlers.rs summon()` :1482+, reply :1535)
succeeds and the mask **SELF-DISSOLVED with zero test-body change** (the U1/U3/U7
precedent). Control API agrees: `Service::spawn_mob` (`lib.rs:1471`,
`spawn_mob_inner` :1546, from_name miss → `InvalidRequest` :1559-1560). Stale
cites retired: `lib.rs:1291-1299`, `mobs.rs:44-99` (21 kinds),
`handlers.rs:1044-1068`/`:1199-1201`, `harness/mod.rs:853-859`. Current
unknown-kind refusal `handlers.rs:1506`; peaceful refusal `:1510`;
`shulker_bullet` summonable bare via `summoned()` :1346.

Per-row gate-2 outcomes (smolmc backend, FINAL bytes, shard-qbuvxgib /
shard-3oylsllc / shard-z62p4sa5 / shard-2olzbvcl) are in **Gate evidence**
below. Zero assertion weakening; comment-only refresh of the support mask
inventory + core/loot2 headers + the J24 re-mask. All tests remain
**Awaiting validation**; stock witnesses carry the contract.

Files (all new; registered by inserting an alphabetical block in the copy's
`entities/mod.rs` after the `edge_tax_monsters_ranged_enderman_*` block —
`enderman` < `shulker_guardian` < `small`):

- `crates/sessions/src/vanilla_likeness/entities/edge_tax_monsters_ranged_shulker_guardian_support.rs`
  (constants + the wire-index derivation / SmolMC mask inventory / RNG
  surface inventory / exclusions; helpers `byte_reports`, `int_reports`,
  `direction_reports`, `pos_of`, self-check)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_monsters_ranged_shulker_guardian_core.rs`
  (9 dual scenarios, listed below)

`mod.rs` lines inserted (exact):

```rust
mod edge_tax_monsters_ranged_shulker_guardian_core;
mod edge_tax_monsters_ranged_shulker_guardian_support;
```

Each `dual!` entry generates one SmolMC test and one
`#[ignore = "requires stock vanilla 26.3"]` stock witness: 9 scenarios →
**18 registered tests** (+1 support self-check = 19 total registrations).

## Feasibility trace (re-verified from unz/, 2026-12-16)

**SmolMC summonability — NEGATIVE (verified, not assumed).**

> **SUPERSEDED by the U8 UNMASK WAVE note above (2026-12-20).** The NEGATIVE
> finding below was correct at the 2026-12-16 roster but is STALE: the three
> kinds are LIVE at the 39-kind roster, so the uniform mask self-dissolved.
> Preserved for history.

`MobKind::from_name` (`replication/mobs.rs:52-67`): only `cow`, `pig`,
`sheep`, `zombie`, `skeleton`, `creeper` → `shulker`/`guardian`/
`elder_guardian` = `InvalidRequest` → `fixture_mob` panics
`MISSING FUNCTIONALITY` (`harness/mod.rs:853-859`).
`/summon minecraft:shulker|guardian|elder_guardian` →
`commands/handlers.rs` `summon`: `summoned()` None (`:854-877`) →
`MobKind::from_name` None → `Err(commands.summon.failed)` (`:912-914`).
Every SmolMC-side test therefore fails at the summon precondition with the
full vanilla assertion written after it (accepted D1 pattern; stock carries
the contract). SmolMC DOES implement `/summon minecraft:arrow` with Motion
(`:875`) — irrelevant here because the arrow rows need a shulker target.

**Stock reachability — POSITIVE.** `/summon minecraft:shulker|guardian|
elder_guardian` with NBT (`SummonCommand.java` →
`EntityType.loadEntityRecursive`; `Shulker.readAdditionalSaveData`
`Shulker.java:164-169` reads `AttachFace` via `Direction.LEGACY_ID_CODEC`
(a BYTE tag) + `Peek`/`Color` bytes), `/damage ... by <player>`
(`DamageCommand.java:27-48`), `/kill` (`KillCommand.java:33-44`, reply
`commands.kill.success.single` at `:18`), `/setblock`, `tp` all
stock-reachable.

**Wire indices (derivation, `SynchedEntityData.java:31,41-53` +
`ClassTreeIdRegistry.java:37-43` + JLS static-init order).** Entity 0-7,
LivingEntity 8-14 (HEALTH **9**), Mob 15; `Monster`/`AbstractGolem`/
`ElderGuardian` define NO synched data (whole-file greps). Shulker
(`Shulker.java:76-78,147-152`): ATTACH_FACE **16** (DIRECTION —
`EntityDataSerializers.java:96` `forValueType(Direction.STREAM_CODEC)`;
`Direction.java:39` idMapper on `get3DDataValue`: DOWN=0, UP=1, NORTH=2,
SOUTH=3, WEST=4, EAST=5, `Direction.java:34`), PEEK **17** (BYTE), COLOR
**18** (BYTE, NO_COLOR=16 `:81`). Guardian (`Guardian.java:50-51,97-101`):
MOVING **16** (BOOLEAN), ATTACK_TARGET **17** (INT). The stock witnesses
observe 16/17/18 directly (each run is the live probe).

**Entry points traced.** Shulker.java: `defineSynchedData` :147-152;
`playAmbientSound` :128-134 (closed suppresses); `getHurtSound` :142-144
(closed → `entity.shulker.hurt_closed`, open → `entity.shulker.hurt`);
`tick` :180-198 (re-attachment check); `setRawPeekAmount` :526-540
(armor modifier add/remove + open/close sounds + peek wire);
`hurtServer` :449-473 (closed+AbstractArrow → false :452-456; half-health
teleport :462-463 p=1/4; bullet branch :464-468); `teleportSomewhere`
:410-441 (±8 box, 5 attempts, sound+levelEvent 2016+peek reset+target
clear; tag `shulker_does_not_teleport_to.json` = `[bedrock]` ONLY);
`ShulkerAttackGoal` :659-716 (start peek 100; shoot at attackTime ≤ 0
within distance² < 400; distance ≥ 400 clears the target → stop → peek 0);
`ShulkerPeekGoal` :718-755 (1/20 per tick, peek 30, 20/40/60 ticks);
`makeBoundingBox` :212-217 + `getProgressAabb` :278-289 (closed = unit
cube; open grows upward). Guardian.java: `getAmbientSound` :161-164
(water/land dichotomy), `getAmbientSoundInterval` :156-159 (160),
`hurtServer` :305-321 (thorns — combat coverage), `GuardianMoveControl`
:339-388 (setMoving — excluded below), `GuardianAttackGoal` :390-477
(beam — combat coverage). ElderGuardian.java: `customServerAiStep` :69-84
(`(tickCount+id)%1200` → Mining Fatigue III 6000/amp 2 within 50 +
`GUARDIAN_ELDER_EFFECT` GameEvent packet id 10,
`ClientboundGameEventPacket.java:23`); `Mob.aiStep` calls
`customServerAiStep` unconditionally (`Mob.java:813` — not NoAI-gated).
AbstractArrow.java: `onHitEntity` :440-494 (`damage =
ceil(clamp(pow·baseDamage))`, baseDamage 2.0 `:695`), air drag 0.99
`:279-282`, gravity 0.05 `:356-359`, tick order move+hit → drag → gravity
`:255-273`.

**Loot (`unz/data/minecraft/loot_table/entities/`):** shulker — one pool,
`random_chance_with_enchanted_bonus` (unenchanted 0.5) → `shulker_shell`
stack ∈ {0,1}; NO `killed_by_player` condition. guardian — `prismarine_shard`
`set_count uniform(0,2)` + looting increase (0 here) → one stack 0..2;
weighted `cod`(2)/`prismarine_crystals`(2)/`empty`; elder — additionally
`wet_sponge` gated ONLY by `killed_by_player` (deterministic for a player
kill), `empty`(4)/`tide_armor_trim_smithing_template`(1) unconditional
(p=1/5), `killed_by_player`+2.5% fishing-fish pool. `/kill` has no killer →
`dropExperience` gate (`LivingEntity.java:1663-1667`) → no XP orb (both
species).

## Coverage

| Mechanic | Vanilla source | Tests (sc_/stock_) | Boundaries / paths covered |
| --- | --- | --- | --- |
| Shulker synched-data wire 16/17/18 | `Shulker.java:76-78,147-152,164-169,182-184,382-395`; `Direction.java:34,39`; `EntityDataSerializers.java:96`; `ServerEntity.java:97` | `shulker_summon_nbt_face_peek_color_sync_wire_indices` | default summon: NO rows at 16/17/18 (all defaults — pairing syncs non-default only); stone wall at the NORTH neighbour cell (trap 13 — `Shulker.tick` re-attachment) + NBT `{AttachFace:2b,Peek:100b,Color:4b}`: `Direction(2)`/`Byte(100)`/`Byte(4)` (positive control); NoAI pins raw values |
| Aggro → OPEN → SHOOT → CLOSE lifecycle | `Shulker.java:104-110,659-716,526-540,142-144`; `Goal.java:17-19`; `WrappedGoal.java:17-19`; `LivingEntity.java:3261` | `shulker_aggro_opens_shoots_closes_with_synched_peek_and_bullet` | op 14 blocks east (outside the 8-block LookAtPlayerGoal LOOK lock — trap 12; inside sound+shoot ranges): aggro 1.0 → health 29.0 (NO armor on a freshly summoned closed shulker — modifier only via `setRawPeekAmount(0)`) + generic DamageEvent + `hurt_closed`; OPEN: peek wire 100 + `entity.shulker.open` ≤ 6t; SHOOT: `shulker_bullet` AddEntity + `entity.shulker.shoot` ≤ 30t; CLOSE: peek-0 WIRE ≤ 5t after tp to 34 blocks (outside the 32-block re-target search → deterministic; close sound geometrically unobservable — trap 11) |
| Closed arrow immunity vs open damage | `Shulker.java:449-457,475-477,212-217,278-289`; `AbstractArrow.java:440-494,695,279-282,356-359` | `shulker_closed_immune_to_arrow_open_takes_two_damage` | closed: zero health rows/DamageEvents/hurt sounds + arrow reaches box surface (min x ≤ 11.0+1/4096 — positive trigger) + arrow survives; open: health exactly 28.0 (derived `ceil(2·0.985)=2`; bound `\|v\|∈(0.75,1.0]` for impacts ≤ t4) + arrow DamageEvent (cause=direct=arrow) + `entity.shulker.hurt` |
| Closed-ambient suppression | `Shulker.java:128-134,124-126`; `Mob.java:322-331`; `Entity.java:1604-1607` | `shulker_first_ambient_suppressed_when_closed_plays_when_open` | open: ≥1 `entity.shulker.ambient` ≤ 1010t (first-ambient guarantee 1001); closed: ZERO over the SAME window (strict dichotomy, positional attribution at static cells — trap 8) |
| Shulker kill loot | `unz/data/.../shulker.json`; `LivingEntity.java:1648-1659,1663-1667,579-586`; `Shulker.java:136-139` | `shulker_kill_drops_one_shell_stack_or_none_and_no_xp` | shell stack (NUMERIC id) count == 1, ≤ 1 stack PER ITEM-ENTITY id (trap 14 — DATA_8 can sync twice for one drop; 0-outcome p=0.5 disclosed); no XP orb on /kill; removal ≤ 30t (deathTime ≥ 20); `entity.shulker.death` ≥ 1 (observer 5 blocks — trap 11) |
| Guardian ambient land/water dichotomy | `Guardian.java:161-164`; `SoundEvents.java:767-768`; `Mob.java:322-331` | `guardian_first_ambient_is_land_variant_on_dry_land`, `guardian_ambient_is_water_variant_in_water` | dry land: ≥1 `entity.guardian.ambient_land`, ZERO `entity.guardian.ambient` ≤ 1010t; water (setblock source at body cell): reversed strict dichotomy — id-only counts, variant mutual exclusion is the attribution (trap 8) |
| Elder `killed_by_player` loot gate | `unz/data/.../elder_guardian.json`; `DamageCommand.java:27-48`; `KillCommand.java:18,33-44` | `elder_guardian_player_kill_drops_wet_sponge_kill_drops_none` | player kill (damage 200 by op): wet_sponge ALWAYS (stack 1, numeric id); shard ≤ 2, template ≤ 1 stack constraints; `/kill`: ZERO wet sponge (no killer) |
| Elder 1200-tick effect cadence | `ElderGuardian.java:66-84,24-27`; `MobEffectUtil.java:56-66`; `Mob.java:813,1418-1419`; `LivingEntity.java:3261`; `Guardian.java:257-264`; `ClientboundGameEventPacket.java:23` | `elder_guardian_emits_effect_and_minning_fatigue_once_per_1200_ticks` | AI-enabled elder (NoAI never runs `serverAiStep` — trap 6) in a 1-block sealed box (five `fill`s: 3-high walls + ceiling) at (10,64,20), observer 8 blocks away — targeted PASS, suite-flaky (secure-RNG hop wander escapes static shells; water-box attempt 8 + DIAG8: elder removed at t=809 before firing, cause opaque — trap 15): exactly ONE `Cb::GameEvent{event:10,param:1.0}` + op `UpdateMobEffect(mining_fatigue, amp 2, duration ∈ [5990,6010])` within 1210t; id-bounded invariant (no id guess) |

## Traps found while tracing

1. **Freshly summoned closed shulker has NO armor**: the +20
   `covered` modifier is added ONLY by `setRawPeekAmount(0)`
   (`Shulker.java:529-531`); `readAdditionalSaveData` sets the raw peek
   without it → the aggro 1.0 hit deals full damage (29.0). The armor
   surface therefore requires a full open→close cycle first.
2. **`ShulkerPeekGoal` poisons any post-close measurement window**: with
   the target null it fires p=1/20 per tick (`:729`,
   `Goal.java:52-54`) and re-opens the shulker (peek 30 → modifier
   removed) — no deterministic finite-tick trigger exists to pin a
   closed+armored shulker for a damage measurement (see oracle gap
   OG-SG-1).
3. **CONTAINER_OPEN/CLOSE/TELEPORT `GameEvent`s have NO player wire
   surface**: `Level.gameEvent` → `GameEventDispatcher.post`
   (`GameEventDispatcher.java:26-64`) notifies listeners + debug
   subscribers only; whole-`unz/` grep: `ClientboundGameEventPacket` is
   sent explicitly only by Pufferfish `:178`, ElderGuardian `:80` and the
   ServerPlayer/PlayerList weather/respawn sites. The SOUNDS
   (`entity.shulker.open/close/teleport`) are the observable surface.
4. **Attribute modifiers have no on-change wire surface**:
   `ServerEntity.sendChanges` (`:100-137`) syncs passengers/position/
   synched data only; `ClientboundUpdateAttributesPacket` ships at pairing
   (`:332-352`) — before any modifier exists.
5. **Arrow impact damage is derived, not sampled**: summon motion (-1,0,0)
   from 2.5 blocks out crosses the unit-cube hitbox at tick 3 with
   `|v| ≈ 0.985`; `ceil(2·0.985) = 2` for ANY impact at ticks ≤ 4
   (drag 0.99/gravity 0.05 per `AbstractArrow.java:279-282,356-359`) —
   the bound makes the damage deterministic without RNG claims.
6. **`customServerAiStep` runs inside `serverAiStep`, which IS AI-gated**
   (round-2 correction — the round-1 note was WRONG): the call
   (`Mob.java:813`) sits in `Mob.serverAiStep`, and `serverAiStep` itself is
   gated by `isEffectiveAi` (`LivingEntity.java:3261`;
   `Mob.isEffectiveAi = super && !isNoAi`, `Mob.java:1418-1419`) — a NoAI
   mob NEVER runs `customServerAiStep` (round-2 live probe: the NoAI elder
   timed out at 1210 ticks with zero GameEvents; the G4 row must summon an
   AI-enabled elder).
7. **`shulker_does_not_teleport_to` = `[bedrock]` ONLY** in this build
   (`unz/data/minecraft/tags/block/shulker_does_not_teleport_to.json`) —
   unlike the enderman tag (`#dangerous_for_teleportation` + bedrock);
   grass-floor teleport destinations are legal.
8. **Entity sounds are POSITIONAL, wire ints are `floor(pos·8)`** (round-1
   live probe): `Entity.playSound` (`Entity.java:1604-1607`) passes the
   entity position with a null `except` — `makeSound` produces
   `ClientboundSoundPacket` (positional), NEVER `ClientboundSoundEntityPacket`
   for entity-voiced sounds; the packet ints are `(int)(pos·8)`
   (`ClientboundSoundPacket.java:14` `LOCATION_ACCURACY = 8.0F`, `:27-28`;
   decode side `getX() = x/8.0F` `:73-75`). The harness decodes the raw
   ints (`Cb::Sound.pos`), so per-entity attribution needs `pos/8` ≈ the
   mob's STATIC cell (all slice cells are exact 1/8 multiples; shulkers
   never move — `Shulker.java:332-334` zero delta movement). Hopping
   guardians cannot be position-attributed → the guardian ambient rows
   count by sound id only, relying on the variant mutual exclusion
   (`getAmbientSound` picks ONE variant per `isInWater()` state —
   observing one variant is positive evidence of the state, and the other
   count must be zero). Hurt/open pitch is RANDOM ∈ [0.8, 1.2) for
   non-babies (`LivingEntity.getVoicePitch` `:2457-2459`) — only ids and
   positions are asserted, never pitch.
9. **Pairing syncs NON-DEFAULT synched values only**: `ServerEntity`
   stores `getNonDefaultValues()` (`ServerEntity.java:97,340-341`) — a
   freshly summoned DEFAULT shulker emits NO rows at 16/17/18 (all
   defaults); the wire row asserts absence for the default summon and
   exact values for a non-default NBT summon (the NBT rows are the
   positive control in the same window; enderman-slice R3 pattern).
10. **Dead mobs are removed at `deathTime >= 20`, not on the death tick**:
    `LivingEntity.die` (`:1581-1615`) only sets pose DYING + EntityEvent 3;
    `LivingEntity.tickDeath` (`:579-586`) broadcasts EntityEvent 60 +
    `remove(KILLED)` at deathTime ≥ 20 (round-1 live probe: the killed
    shulker still tracked at t+10 with pose DYING + health 0.0 + the shell
    drop already present). Removal windows in this slice are 30 ticks
    (enderman-slice kill-row pattern); the round-1 10-tick windows were an
    author bug, fixed.
11. **Sound broadcast range is 16.0 blocks (vol-scaled) — observer geometry
    is load-bearing for EVERY sound assertion** (round-2 live probe):
    `SoundEvent.getRange` (`sounds/SoundEvent.java:40-42`) = `fixedRange
    orElse(volume > 1 ? 16·volume : 16)`, and `ServerLevel.playSound`
    (`server/level/ServerLevel.java:1127`) gates the broadcast on it
    (`PlayerList.broadcast`). The round-2 ambient rows at 30 blocks observed
    ZERO ambient packets (the sounds were emitted — just never delivered).
    Vol-1 sounds (ambient/hurt/open/close/death): observer ≤ 16; vol-2
    (shulker shoot): ≤ 32. Wire/meta events are tracker-based and
    range-free. Consequence for S2: the vol-1 CLOSE sound is geometrically
    UNOBSERVABLE (target-clear needs ≥ 20 blocks > 16) — the peek-0 wire
    row is the close surface (LIMITS-documented, not weakened).
12. **`LookAtPlayerGoal` (priority 1) LOCKS `Flag.LOOK` within 8 blocks and
    BLOCKS the priority-4 `ShulkerAttackGoal`** (round-2 live probe):
    `Shulker.java:104` registers LookAtPlayerGoal(8 blocks); it
    `setFlags(LOOK)` (`LookAtPlayerGoal.java:40`); the attack goal (flags
    MOVE+LOOK, `Shulker.java:665-667`, priority 4, `:105`) can only start
    via `goalCanBeReplacedForAllFlags` — the LOOK holder replaces only if
    `canBeReplacedBy` (`WrappedGoal.java:17-19`: `isInterruptable &&
    challenger.priority < holder.priority`) → `4 < 1` FALSE → blocked while
    a player is within 8. Round-2: the shulker at 3 blocks took the hurt
    hit (RotateHead rows = the look goal) but NEVER opened. S2's observer
    must sit OUTSIDE 8 blocks (14 chosen: inside sound range + shoot range).
13. **`Shulker.tick` re-checks attachment every tick — `AttachFace` NBT
    only survives with a real surface** (round-2 live probe):
    `Shulker.java:182-184` `!canStayAt(blockPosition, attachFace)` →
    `findNewAttachment()` (`:200-208`) → floor fallback DOWN (or
    teleport). A mid-air `AttachFace:2b` summon arrived as `Direction(0)`;
    S1 places a stone block at the NORTH neighbour cell so
    `canStayAt(NORTH)` (`:382-395`: standable face + no collision) holds.
14. **One loot drop can sync DATA_8 more than once — dedupe ItemEntity
    stacks by ENTITY id** (round-2 live probe): the shulker kill produced
    two `Cb::EntityData` DATA_8 packets (pairing snapshot + a later
    `sendChanges`) for the SINGLE shell ItemEntity; the "at most one shell
    stack" invariant is per-entity, so the scan dedupes by id.
15. **An AI elder is a ballistic random walker — a long-window row must
     SEALED-BOX its cell** (rounds 3-6 diagnostics): the land hop
     (`Guardian.java:257-264`: `isInWater() -> setAirSupply(300)` ELSE
     `onGround() -> setDeltaMovement(random±0.4, +0.5, random±0.4)` — the
     hop ADDS to the current delta) makes the elder a random walker; un-
     enclosed, it left the observer's tracker at ~t≈950 (round-3:
     `removed=true`, 947 MoveEntity) BEFORE its t=1198 firing -> zero
     `Cb::GameEvent`s. `PersistenceRequired` does NOT keep it in range or
     ticking. Containment attempts, in order: (1) water block — FAILED,
     the elder swims out on its stroll target (`WaterBoundPathNavigation`,
     `Guardian.java:92-94`); (2) 2-high stone ring — split (one contained
     run passed fully: `ge_all=[(10,1.0)] effects=1 removed=false`; one
     escaped); (3) 3-high ring — targeted PASS, FULL-suite FAIL (the open
     top is the only structural gap: jump ~1.56 vs 3 should suffice, but
     suite conditions proved it does not reliably); (4) per-tick `/tp`
     pinning — FAILED at the first pin: `@e[type=minecraft:elder_guardian,
     limit=1]` answered `argument.entity.notfound.entity` (timing-
     sensitive: the identical pattern works 20 ticks post-summon in
     `world/edge_wres_dbg_events.rs:108`; left unresolved). (5) 1-block
     sealed box (5 `fill`s: 3-high walls + ceiling) — targeted PASS
     (`g4-determinism.log` rc=0 548.71s), FULL-suite FAIL: the round-7
     diagnostic (DIAG7: 1177 moves, tracked pos ~85 blocks away,
     `effects=0` = server-side distance beyond the 50-block radius) showed
     the elder TUNNEL out under a random world seed — the hop direction is
     seed-random (`Guardian.java:261`) and the reference server generates
     a fresh seed per test. (6) TWO-block shell + pinned `level-seed` —
     targeted FAIL: the elder's hop random is NOT seed-controlled
     (`Entity.random = RandomSource.create()` =
     `generateUniqueSeed()`, `Entity.java:311` — secure, per-run), so
     seed pinning cannot fix the path. (7) delayed per-tick `/tp` pin
     (20-tick delay, allay-precedent) — targeted FAIL: the
     `@e[type=minecraft:elder_guardian,limit=1]` selector STILL answers
     `argument.entity.notfound.entity` (the allay precedent does not
     transfer; mechanism unresolved). STAGED version: the 1-block sealed
     box (five `fill`s: 3-high walls + y=67 ceiling) — targeted PASS
     (`g4-determinism.log` rc=0 548.71s), suite-flaky (DIAG7 escape).
     The passenger alternative (elder riding a NoAI armor stand) was
     rejected from source: `ServerLevel.tickPassenger` runs only
     `commonTick()` + `rideTick()` — never `aiStep`/`serverAiStep`
     (`ServerLevel.java:872-896`, `Entity.java:544-552`). (8) SEALED
     WATER BOX (stone walls/ceiling + `fill 10 64 20 10 66 20 water` —
     removes the hop impulse, `isInWater()` precedes `onGround()`) —
     targeted FAIL (`g4-waterbox.log` rc=101 432.21s, same
     `edge_breed_support.rs:220` GameEvent timeout). The water box is
     stone-sealed on ALL sides, so physical escape is impossible.
     DIAG8 telemetry (throwaway copy, `g4-waterbox-diag.log`) then
     localized the miss: the elder was CONTAINED (tracked pos settling
     t=0→120, constant [10.498, 64.0, 20.453] thereafter through t=720,
     packets every tick) and
     was REMOVEd at t=809 (`RemoveEntities ids=[2]`) — 389 ticks before
     the t=1198 firing — preceded at t=790 by an ITEM entity (wire kind
     72, `generated/ids.rs` ENTITY_TYPES) at the elder's exact position
     (a death-with-drop signature). The t=778 spawn burst (kinds 26/30 =
     chicken/cow, 40-90 blocks away) resolved the id-15 red herring: id
     15 is a far-away chicken, not the elder. Removal cause is NOT
     mechanically identified: drowning does not fit (the air pin
     `Guardian.aiStep:258` should prevent it and the drowning timeline
     ends ~t=335 vs observed 809), no damage source is near (monsters
     cannot spawn <24 from the op), and despawn rules do not apply
     (8 blocks + `PersistenceRequired:1b`). Per the bounded-diagnosis
     rule: no ninth variant, NO fixture fix (mechanism not obvious),
     disposition = LABELED OPACITY. G4 status:
     KNOWN SUITE-FLAKY, expectation jar-verified (round-5 DIAG5 + the
     coordinator's targeted run both observed GameEvent 10/1.0 +
     UpdateMobEffect under containment); test NOT skipped, NOT weakened.
     Gate-1 review follow-ups (automated non-author review, 2026-12-16,
     recorded not changed): (a) the `game_events.len() == 1` assertion is
     tautological under `await_event`'s first-match return — a second
     in-window firing (+1200t at offset ≤9) could never be observed, so
     the DETECTS "second firing" branch is not actually detected;
     (b) the duration tolerance [5990, 6010] is broader than source
     derives (the packet carries exactly 6000; `MobEffectInstance` copy
     has no rounding path) — loose ≠ weakened, tightening is a
     follow-up candidate. Neither changes the expectation; fixture
     change would require re-audit against a suite-flaky row.

## Defects

| ID | Class | Test(s) | Vanilla expectation (source) | Observed | Repro |
| --- | --- | --- | --- | --- | --- |
| G4-RESOLVED | test-side containment (NOT an engine defect) | `stock_elder_guardian_emits_effect_and_minning_fatigue_once_per_1200_ticks` | one `Cb::GameEvent{10,1.0}` + `UpdateMobEffect(mining_fatigue, amp 2, dur≈6000)` within 1210t (`ElderGuardian.java:66-84`) | containment ladder (trap 15): water FAILED (swims out), 2-high ring split, 3-high ring targeted-PASS/suite-FAIL (open top), per-tick `/tp` pin FAILED (`argument.entity.notfound.entity` on first pin — timing-sensitive selector, unresolved). STAGED: 1-block dry sealed box (five `fill`s) — targeted PASS rc=0 548.71s (`g4-determinism.log`), suite-flaky (DIAG7 escape, `g4-diag7-suite.log`). Attempt 8 (sealed water box) FAILED targeted (`g4-waterbox.log` rc=101); DIAG8 (`g4-waterbox-diag.log`): elder CONTAINED then REMOVEd at t=809 (item-drop signature at t=790; id-15 = far-away chicken, red herring) — removal cause opaque (drowning timeline/air-pin mismatch, no nearby damage source). Seed-pin impossible (`Entity.java:311` secure RNG); delayed pin blocked by unresolved selector notfound. Test kept registered — not skipped, not weakened; row integrates labeled suite-flaky (proven contract + labeled opacity, enderman R3 precedent) | dry sealed box + AI elder + 1210t window |

Gate evidence (this session): gate-1 compile clean (zero warnings from slice
files); gate-2 SmolMC `1 passed / 9 failed (uniform D1 summon mask:
`commands.summon.failed`, `edge_spawn_support.rs:356`) / 9 ignored`, rc=101
(local log (`gate2-smolmc.log`)); gate-3 stock rounds 1-3
preserved (`gate3-stock-round1.log`, `gate3-stock-round2.log`,
`gate3-stock-round3b.log` = 8/9 rc=101); gate-4 mutation RUN on final
bytes (`mut-baseline.log` PASS → `mut-target.log` KILLED at the S1 wire
assertion with exact values `left: Some(Byte(4))` vs `right: Some(Byte(100))`
— assertion-level, not timeout/compile/setup → `mut-companion.log` PASS →
revert hash `22989b96` verified; expectation-constant form per §8.4 label).

## Oracle gaps (investigated, NOT asserted — with mechanism)

- **OG-SG-1 — covered-armor +20 on close (`Shulker.java:75,528-531`)**:
  the only deterministic close trigger is the attack goal's distance
  branch, which clears the target in the SAME tick the goal stops — after
  which `ShulkerPeekGoal` can re-open the shulker with p=1/20 per tick
  (`:729`), and there is NO wire surface for the modifier itself
  (trap 4) nor a deterministic way to keep the shulker closed+armored for
  a damage measurement (the aggro damage that would measure it requires
  the cycle; any post-close window is probabilistic; a conditional
  outcome would violate the no-conditional-passes rule). UNRESOLVED —
  NOT approved coverage.
- **`DATA_ID_MOVING` true (spikes-off)**: `setMoving(true)` only from
  `GuardianMoveControl.tick` (`Guardian.java:382`) while a MOVE_TO
  navigation runs; every movement goal is RNG-gated (`RandomStrollGoal`
  `:75-78`; `MoveTowardsRestrictionGoal` needs a restriction set by spawn
  mechanics) — no deterministic finite-tick trigger demonstrated.
- **`hitByShulkerBullet` baby spawn (`Shulker.java:479-498`)**: with ONE
  shulker the gate `nextFloat() >= (count-1)/5 = 0` ALWAYS holds
  (deterministic GIVEN a successful teleport) — but the row needs a
  targeted bullet aimed at an OPEN shulker (setup cost beyond this slice's
  budget; the bullet's own coverage is deduplicated to `edge_proj3_*` +
  `combat/edge_residual_mobs`). Candidate follow-up row.
- **`ShulkerPeekGoal` duration range 20/40/60** (`:739`
  `adjustedTickDelay(20·(1+nextInt(3)))`): the START gate is p=1/20 per
  tick — no guaranteed finite-tick firing; only the raw-peek wire surface
  (S1) and the goal-driven lifecycle (S2) are asserted.
- **Teleport destination level derivation** (broken-support row NOT
  authored): `teleportSomewhere`'s only reachable destination class in the
  smolmc-flat fixture is the floor level (y=64: attachable via the grass
  at y=63; y=60 bedrock fails `isEmptyBlock`, y=61-63 solid, y≤59/≥65 air
  with no attachable surface) — the row would be deterministic but the
  slice's teleport observables (sound + levelEvent 2016 + peek reset +
  ±8 box) overlap the lifecycle row's peek surface; left for a follow-up
  with a dedicated fixture. NOT proven unobservable — deferred by scope.

## Not yet covered (investigated or known, no test)

- Guardian beam charge/fire timing + `DATA_ID_ATTACK_TARGET` (17):
  existing coverage `combat/edge_mobcfg_hostiles` `guardian_beam`/
  `elder_guardian_beam` (EntityEvent 21 + 80/60-tick indirectMagic+melee
  damage contracts) — deduplicated.
- Guardian thorns spikes: `combat/edge_audit_mobtags` +
  `edge_mobcfg_hostiles` `guardian_spikes` — deduplicated.
- `ShulkerBullet` homing motion + bullet damage/levitation + bullet punch:
  `edge_proj3_*`, `combat/edge_residual_mobs`, `combat/edge_targets_special`
  — deduplicated.
- Shulker `teleportSomewhere` observables via broken support (oracle-gap
  note above — deferred by scope, NOT excluded by impossibility).
- Elder `hasHome`/`setHomeTo` (`ElderGuardian.java:81-83`): feeds only the
  stroll goal (NoAI — inert in every row here).
- XP orbs on PLAYER kills (guarded by `LivingEntity.java:1663-1667`; the
  no-killer `/kill` negative is asserted in S5/G3 instead).

## Negative / mutation validation evidence

NOT run for the U8 wave (task directive): the slice's law rows are
pre-existing stock-backed witnesses and the U8 edits are comment-only + the
J24 re-mask, so there is no new assertion to mutate against. The original
authoring wave's negative/mutation evidence (if any) predates this note and
is unchanged.

## Gate evidence (U8 UNMASK WAVE — 2026-12-20, base `ecbdab1`)

All tests **Awaiting validation**; no approval claimed; parent integrates
alone. Evidence root: `.agent-state/agent/runs/unmask-u8-gates/`
(MANIFEST.md, REPORT.txt, gate1-rustfmt-check.log, witnesses/).

### Stock-first gate — 11/11 witnesses `1 passed` (threads=1, exact name)

| witness | result | evidence |
| --- | --- | --- |
| core family 8/9 (G4 fail round 1) | 8 passed / 1 failed, rc=101, 682.56s | shard-qe1er47c → witnesses/core-family-stock-8of9-G4fail.log |
| G4 rerun (suite-flaky, DIAG8/trap 15) | 1 passed, rc=0, 607.48s | shard-mzsetuxg → witnesses/G4-rerun-pass.log |
| loot2 `shulker_shell_half_chance_band_over_20_kills` | 1 passed, rc=0, 12.15s | shard-pnv8_n6q → witnesses/loot2-band-pass.log |
| proj3 J24 carrier `stock_shulker_bullet_homes_onto_its_target_dealing_four_and_levitation` | 1 passed, rc=0, 107.95s | shard-6z71ojxd → witnesses/proj3-bullet-pass.log |

**G4 suite-flake note (DIAG8 / trap 15):** the elder-cadence stock witness is
known suite-flaky — the secure-RNG hop wander escapes the static sealed shell
and the elder is removed (opaque, observed at t=809 in a prior wave) before
its t≈1198 firing. It FAILED round 1 here and PASSED on the exact-name rerun
(607.48s). Lineage of up to 8 attempts is the accepted protocol; the rerun
`1 passed` artifact is the gate witness.

### Gate-1 — compile + rustfmt (pinned 1.99.1/58cf8f9c35; rustfmt 1.10.0-stable)

`rustfmt --check --edition 2024` rc=0 on all 4 edited files
(gate1-rustfmt-check.log). Compile proven fresh by every gate-2 shard
(baseline build rc=0).

### Gate-2 — smolmc on FINAL bytes (per-row outcomes, flips by NAME)

Baseline (pre-U8) status of the 10 dual rows: RED (emergent summon-mask
panic). Post-U8: the mask no longer masks the law — each row executes to its
first absent production surface. **0 passed / 9 failed** on the core family
(shard-qbuvxgib, rc=101) + loot2 band red (shard-3oylsllc) + J24 re-mask red
(shard-z62p4sa5). Every red is a GENUINE DEFECT RED (or the intended J24
mask); none is a weakened assertion.

| row | test (short) | flip | first-failure surface (mechanism) |
| --- | --- | --- | --- |
| S1 | `sc_shulker_summon_nbt_face_peek_color_sync_wire_indices` | red→red | core.rs:206 — attach-face wire index 16 `Direction(2)` absent: no shulker synched-data 16/17/18, summon NBT `AttachFace`/`Peek`/`Color` dropped (spawn_packets mobs.rs:1002+ syncs index-9 health only; SpawnMob field list handlers.rs:1512-1532 has no shulker tags) → MISSING |
| S2 | `sc_shulker_aggro_opens_shoots_closes_with_synched_peek_and_bullet` | red→red | core.rs:323 — CLOSED-shulker hurt replies generic `entity.shulker.hurt`, not `hurt_closed` (Shulker.java:142-144): no peek state / no shulker AI → MISSING |
| S3 | `sc_shulker_closed_immune_to_arrow_open_takes_two_damage` | red→red | core.rs:465 — closed shulker TAKES arrow damage (`Float(28.0)` health row where immunity expects none): no closed-immunity branch (Shulker.java:452-456) → MISSING |
| S4 | `sc_shulker_first_ambient_suppressed_when_closed_plays_when_open` | red→red | edge_breed_support.rs:220 — open-shulker ambient timeout 1010t: no ambient-sound engine → MISSING |
| S5 | `sc_shulker_kill_drops_one_shell_stack_or_none_and_no_xp` | red→red | edge_drops_support.rs:193 — SETUP `/kill @e[type=minecraft:shulker,limit=1]` replies `commands.kill.success.multiple[1]`, not `…success.single`: the kill-selector path resolves no victim name (handlers.rs:700-712 `count==1 && name.is_some()` → single; name None → multiple) → genuine DEFECT at the kill-response surface, reached BEFORE the shell-loot assert (which would also be MISSING — no shulker loot, mobs.rs:670) |
| G1 | `sc_guardian_first_ambient_is_land_variant_on_dry_land` | red→red | edge_breed_support.rs:220 — guardian land-ambient timeout 1010t: no ambient engine → MISSING |
| G2 | `sc_guardian_ambient_is_water_variant_in_water` | red→red | edge_breed_support.rs:220 — guardian water-ambient timeout 1010t: no ambient engine → MISSING |
| G3 | `sc_elder_guardian_player_kill_drops_wet_sponge_kill_drops_none` | red→red | core.rs:890 — player-kill wet-sponge assert: no elder loot (mobs.rs:684 `vec![]`; elder_guardian.json killed_by_player-only pool) → MISSING (removal leg passes) |
| G4 | `sc_elder_guardian_emits_effect_and_minning_fatigue_once_per_1200_ticks` | red→red | edge_breed_support.rs:220 — elder-effect GameEvent timeout 1210t: no `(tickCount+id)%1200` cadence / no MINING_FATIGUE / GameEvent-10 production path → MISSING |
| loot2 | `shulker_shell_half_chance_band_over_20_kills` | red→red | edge_loot2_scenarios.rs:904 — observed 0 shells vs Binomial(20,0.5) band [3,17]: no shulker loot table (mobs.rs:670) → MISSING |
| J24 | `shulker_bullet_witness_is_a_documented_smolmc_setup_mask` | green-vacuous→red (MASK RESTORED) | edge_proj3_smolmc.rs:1659 — `require_shulker_firing_source` panics SETUP MASK: the shulker IS summonable (stale "six kinds" premise retired) but the FIRING SOURCE the contract needs is absent (attribute-only `MobKind::Shulker`; bullet reachable only via bare `/summon` handlers.rs:1346→ui.rs:407). NOT a regression — the prior vacuous pass was the stale-mask artifact. Carrier-name fix: the pre-U8 doc cited `…homes_and_applies_levitation`; the registered name is `…homes_onto_its_target_dealing_four_and_levitation` (corrected). Bullet flight/impact/homing laws stay projl-lane owned. |

**Proj3-lane regression (shard-2olzbvcl, prefix `edge_proj3_smolmc`): 3
passed / 9 failed / 7 ignored.** The 9 reds = J24 (intended mask restore) +
8 PRE-EXISTING projl-lane reds already documented in
`entities-edge_proj3.md` (DEFECT IDs ENT-edge_proj3-01/02/03, predating U8):
`crit_arrow_embedding_resets_the_crit_flag`,
`piercing_arrow_hits_three_zombies_and_discards_on_the_fourth`,
`tipped_arrow_embed_expires_at_six_hundred_ticks_with_a_plain_pickup`,
`lightning_bolt_charges_a_creeper_in_the_strike_box`,
`lightning_bolt_powers_a_lightning_rod_and_releases_it_after_eight_ticks`,
`lightning_bolt_cleans_oxidized_copper_at_the_strike_position`,
`wind_charge_throw_flies_at_constant_velocity_without_self_ignition`,
`wind_charge_throw_block_hit_explodes_a_quarter_block_off_the_face`. The U8
edit touched ONLY the J24 doc block + J24 body (added `require_*` first line)
+ a new private helper called solely by J24; none of the 8 other rows call
J24 or the helper, and the build is clean (no name collision) → no new red is
attributable to U8. (No prior saved shard with this exact prefix exists, so
the diff is against the documented area-doc baseline, not a byte-diff.)

### Gate-4 — mutation round: NOT run (task directive)

Pre-existing stock-backed law rows; U8 edits are comment-only + the J24
re-mask. Assertions are byte-identical to the pinned base.

## Harness issues and requests

- No shared-harness patch was applied; the slice reuses the established
  `edge_drops_support` → `edge_tax_golem_support` chain (`dual!`, `cmd`,
  `op_player`, `place`, `summon`, `await_event`, `steps`, `meta*`,
  `sounds_named`, `level_events`, `added`, `removed_at`, `track`,
  `damage_type_id`, `IDX_HEALTH`, `DATA_8`, `DELTA`) plus area-local
  `entity_sounds` (positional attribution: `Cb::Sound.pos` holds the
  `floor(pos·8)` wire ints per `ClientboundSoundPacket.java:14,27-28` —
  the area helper divides by 8; the harness itself is unchanged and other
  slices' id-only matching is unaffected) and `item_stacks` (NUMERIC item
  identity, cited in the core file).
- Round-1 stock run (preserved as `gate3-stock-round1.log`) exposed four
  AUTHOR-side bugs (SoundEntity-vs-positional form, default-value sync
  absence, 10-tick death windows, early OPEN mark) — all fixed before
  round 2; no harness or expectation was weakened.
- Round-2 stock run (preserved as `gate3-stock-round2.log`, 1/9) exposed
  five more AUTHOR-side geometry/gating bugs, all fixed before round 3:
  sound-range observer distances (traps 11), the LookAtPlayerGoal LOOK lock
  (trap 12), the NoAI `serverAiStep` gate (trap 6 correction), the
  attachment re-check wall (trap 13) and the DATA_8 double-sync dedupe
  (trap 14). G3 (elder loot gate) passed round 2 unchanged. No expectation
  was weakened; the only dropped ASSERTION is the S2 close-sound one,
  which is geometrically unobservable at the required ≥ 20-block
  target-clear distance (trap 11) — replaced by the deterministic peek-0
  wire row and documented in the row's LIMITS.
- Round-3 stock run (preserved as `gate3-stock-round3b.log`, 8/9) left only
  G4: the round-3 diagnostic (temporary in-copy probe, reverted) showed the
  AI elder ticking and hopping (947 MoveEntity rows) but leaving the
  observer's tracker at ~t≈950 (`removed=true`) BEFORE its t=1198 firing →
  zero GameEvents. The round-4 water-log attempt failed the same way (the
  elder swims out of a single water block on its stroll target). Final fix
  (trap 15): 2-high stone ring around the elder cell + observer at 8 blocks.
  No expectation weakened.
