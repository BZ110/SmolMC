# Area: entities — edge_tax_illagers (evoker / illusioner / vex / evoker_fangs)

Slice `ent-illager`, base main@`414fae2`. Status: **AWAITING VALIDATION** (every
case). **U2 unmask fix-round (2026-12-20, copy `/tmp/vl-work/ent-unmask-u2`,
base `a353865`):** EV2b/EV3a/EV5/EV6 UNMASKED (evoker IS rostered — their rows
ran real assertions and found genuine MISSING defect reds: no evoker spell AI);
EV1/EV2/EV4 RE-MASKED via the precise `require_vex_surface` (coordinator
ruling: their gate-blocker setup needs the ABSENT vex surface — they never
execute, MASK territory, contract carried by the stock witnesses); EV7/EV8
STAY MASKED (family mask — vex absent). Per-row outcomes + defect entries in
the U2 section below. New files (copy `/tmp/vl-work/ent-illager`):

- `crates/sessions/src/vanilla_likeness/entities/edge_tax_illagers_support.rs`
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_monsters_evoker_core.rs`
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_monsters_illusioner_core.rs`
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_monsters_vex_core.rs`
- `entities/mod.rs`: 4 append-only `mod` lines (alphabetical anchors verified
  against the CURRENT copy mod.rs — see `MOD_RS_INSERT.txt` in staging).

Source of truth: `unz/net/minecraft/world/entity/monster/illager/
{Evoker,SpellcasterIllager,AbstractIllager,Illusioner}.java`,
`world/entity/monster/Vex.java`, `world/entity/projectile/EvokerFangs.java`,
`world/entity/animal/sheep/Sheep.java` (+ `world/item/DyeColor.java`),
`world/entity/{Entity,LivingEntity,Mob}.java`, `world/entity/ai/goal/
{Goal,GoalSelector,AvoidEntityGoal,RangedBowAttackGoal}.java`,
`world/entity/ai/goal/target/{TargetGoal,NearestAttackableTargetGoal}.java`,
`server/level/{ServerLevel,ServerEntity}.java`, `server/commands/
{SummonCommand,GameRuleCommand}.java`, `world/level/gamerules/GameRules.java`.
Every number re-derived from source 2026-12-17 (scout map facts treated as
leads only — see Defects ledger D1).

## Wire / constant inventory (support header = full derivation)

| item | value | derivation |
|---|---|---|
| spell-casting byte | idx **17** | Raider 16 (`raid/Raider.java:48`) → SpellcasterIllager 17 (`:25,:36-39`); evoker/illusioner chains end at 17 |
| vex flags | idx **16** bit 0 | `Vex.java:53-54,:107-110` (no Raider chain) |
| sheep wool | idx **18** low nibble | `Sheep.java:64,:223-231` + AgeableMob chain (16-17 — `AgeableMob.java:30-31`); DyeColor BLUE 11 → RED 14 (`DyeColor.java:33`) |
| shared flags | idx **0** bit 5 (0x20) | `Entity.setInvisible:3059-3061` → flag 5 |
| spell ids | 0..5 | NONE/SUMMON_VEX/FANGS/WOLOLO/DISAPPEAR/BLINDNESS (`SpellcasterIllager.java:106-124`) |
| warmups | 10/10/20/10/10 | `Goal.reducedTickDelay = ceil(·/2)` (`Goal.java:48-54`); wololo 40→20 (`Evoker.java:374-376`) |
| casting times | 40/100/60/20/20 | fangs/summon/wololo/mirror/blindness |
| intervals | 100/340/140/340/180 | re-cast gate `tickCount ≥ T_s+interval` (`SpellcasterIllager.java:154`) |
| byte→0 gap | = CT exactly | start-tick `customServerAiStep` decrement counted (`Mob.serverAiStep:784-826`); CastingSpellGoal cleanup at 0 |
| fang lifecycle | Event 4 @ T+w+1; damage @ T+w+8 (DEDUPED); discard @ **T+w+23** | `EvokerFangs.java:39,:93-112` — lifeTicks 22 on INNER ticks k=1..23 |
| vex life | 600..2380 → starve 1.0/20t → death span 280 | `Evoker.java:199`; `Vex.java:77-87,103` (14 HP × 20t) |
| summon gate | vexes ≥ 8 ⇒ never fires | `nextInt(8)+1 ∈ [1,8] > vexes` false every seed (`Evoker.java:169-172`) |
| fang pattern | distSqr < 9 → 13 (5 r=1.5 d=0 + 8 r=2.5 d=3); else 16-line | `Evoker.java:247-265` |
| ~~co-fire quirk~~ SUPERSEDED | spell goals SERIALIZE — `SpellcasterUseSpellGoal.canUse` requires `!isCastingSpell`; no co-fire, no last-write-wins | `SpellcasterIllager.java:137-141`; EV2b law (support tombstone :169-179): 0 vexes → byte 1 @T_s, vexes+fangs @T_s+100/T_s+118; scenes control vex count |
| acquisition | 20%/tick (interval 5) | `NearestAttackableTargetGoal.java:35-38,44-50`; follow 12 evoker / 18 illusioner |

## Coverage matrix (rows → tests)

Map rows R1–R4 / R11–R13 of `SCOUT_ILLAGER_MAP.md` (waves 2–3 vindicator/
ravager/pillager EXCLUDED; R10 XP DEFERRED — [H2] untraced).

| row | test (sc_/stock_) | expectation core |
|---|---|---|
| R1 fangs | EV1 close pattern; EV2 interval choreography; EV2b zero-vex co-fire; EV8 ≥8-vex invariant + LINE trigger | 13 fangs (5+8 by Event-4 offset), lifecycle w+1/w+23, byte 2→0@+40→2@+100, gate seed-independent |
| R2 wololo | EV3a positive; EV4 target-present negative; EV5 gamerule off→on; EV6 white-sheep control + blue addition | wool 11→14 @ T_s+38 (locked +38 law; EV3a asserts exact, green), byte 3→0@+60, gates: no-target + MOB_GRIEFING + BLUE selector |
| R3 summon | EV2b (co-fire); EV7 vex contract; EV8 (gate) | 3 vexes ±2/+1 box @ T_s+18 (parity-gated), life 600..2380, starve 1.0/20t, death span, sword NEVER drops |
| R4 vex | EV7 (summoned); VX1 plain charge contract; VX2 copy-owner | flag {0,1} + VEX_CHARGE id-anchor; plain vex NEVER starves; copy engages owner's target |
| R11 mirror | IL1 | byte 4, idx-0 bit-5 flip @ T_s+18 (parity-gated), 1200 self-effect (recast double-blocked) |
| R12 blindness | IL2a hard-positive; IL2b normal-negative | UpdateMobEffect (blindness, 400) on the player @ T_s+38 (parity-gated); HARD-only; lastTargetId recast block |
| R13 bow | IL3 (minimal) | mainhand BOW precondition; first arrow; SKELETON_SHOOT pitch ∈ (0.8333…, 1.25] |

## U2 unmask outcomes (2026-12-20, rev `a353865`, copy ent-unmask-u2)

Gate-2 re-run on FINAL bytes (smolmc backend, threads=1) — shape recorded in
`.agent-state/agent/runs/unmask-u2-gates/REPORT.txt` BEFORE the run, then
reproduced exactly. Flips by name; no pass→fail (all rows were baseline
mask-reds).

| row | test | U2 smolmc outcome |
|---|---|---|
| EV1 | `sc_evoker_fangs_close_pattern_lifecycle_summon_gate_blocked` | RE-MASKED — mask red (`require_vex_surface`: setup needs the absent vex surface; never executes). Stock contract carried: test-l0fvo7sl GREEN |
| EV2 | `sc_evoker_cast_interval_byte_choreography_two_batches` | RE-MASKED — same precise vex mask. Stock: test-_ugroyor GREEN |
| EV2b | `sc_evoker_summon_serializes_ahead_of_fangs_at_zero_vexes` | UNMASKED — DEFECT RED: byte-1 (summon) timeout 130t (no evoker spell AI; fangs surface live, summons succeed). Stock: test-_ugroyor family witness GREEN |
| EV3a | `sc_evoker_wololo_blue_to_red_gamerule_gated` | UNMASKED — DEFECT RED: byte-3 (wololo) timeout 130t. Stock: test-ov2w9og0 GREEN |
| EV4 | `sc_evoker_wololo_negative_target_present_blocks` | RE-MASKED — precise vex mask (gate blockers need vex). Stock: test-xjpt8lwp GREEN |
| EV5 | `sc_evoker_wololo_negative_gamerule_off_then_on_contrast` | UNMASKED — DEFECT RED: byte-3 after gamerule flip timeout 180t. Stock: test-e83y1q8q GREEN |
| EV6 | `sc_evoker_wololo_negative_white_sheep_control_blue_addition_fires` | UNMASKED — DEFECT RED: byte-3 after blue addition timeout 130t. Stock witness ENV-flake lineage RED/RED/GREEN (see stability note) |
| EV7 | `sc_evoker_vex_summon_contract_limited_life_sword_never_drops` | STAYS MASKED (family text, corrected) — mask red |
| EV8 | `sc_evoker_summon_never_fires_with_eight_nearby_vexes` | STAYS MASKED (family text) — mask red |

Evidence: shard-m1w007v_ (9 named evoker failures + 9 ignored), pre-fix single
runs test-njlj6zgr (EV2b), test-a3y0but6 (EV3a), test-34gg0ekp (EV5),
test-zzd_5wcz (EV6) — all reproduced by the final shard. W3 rows R8/R9a: see
`entities-edge_tax_illagers_w3.md` U2 section + defects ledger.

### U2 defect entries (MISSING — deviations, NEVER asserted as vanilla law)

- **U2-EV-SPELL (MISSING candidate)**: evoker SPELL AI absent. SmolMC
  simulates `evoker_fangs` (commands/handlers.rs:1306-1321 + full sim) and
  summon commands succeed, but NO spell-casting goals run — every evoker-cast
  row times out on the spell byte. Rows: EV2b (byte 1), EV3a (byte 3), EV5
  (byte 3 after flip), EV6 (byte 3 after blue addition). Vanilla source:
  `SpellcasterIllager.java:137-141` (one spell slot, serialized casts),
  `Evoker.java` wololo/spawn goals. Contract carried by the stock witnesses
  (rows above); the reds stay, never weakened.
- **WITNESS-STABILITY follow-up (NOT a defect, NOT a contract change)**: EV6
  stock witness stroll-drift flake — the evoker's RandomStroll can carry it
  out of the wololo bbox before the blue-sheep addition; observed lineage
  RED/RED/GREEN (test-6z6urudy + test-xsujf600 red; test-e2rqt3vv GREEN
  35.73s). Same class as the round-13e documented drift. Contract unchanged;
  witness stability is a known follow-up for the parent.

## Per-test blocks

Full VANILLA/PATH/EXPECT/WHY/DETECTS/LIMITS doc blocks live in the code (each
scenario fn). Traps and cross-references below.

### Traps (design constraints discovered while authoring)

1. **Spell serialization (SUPERSEDES the former "co-firing quirk" —
   D3/D25 + support tombstone :169-179)**: the three USE goals share ONE
   spell slot (`canUse` requires `!isCastingSpell` —
   SpellcasterIllager.java:137-141) → casts SERIALIZE, never co-fire.
   EV2b proves the law: 0 vexes → byte 1 (summon) @T_s, vexes + fangs at
   T_s+100/T_s+118. Scenes that need a clean single spell MUST control the
   vex count (≥ 8 NoAI vexes = deterministic summon block — EV1/EV2/EV8).
2. **Fang discard w+23, NOT w+31** (Defects D1): lifeTicks 22 decrements on
   INNER ticks only (k = 1..23) — `EvokerFangs.java:39,:110-112`. The scout
   map's w+31 was a derivation error; corrected from source.
3. **Bulk-stamp imprecision** (EV7): stock `tick step N` stamps the whole
   batch at its end tick → starve cadence asserted only on pairs strictly
   after a `steps(1)` boundary; death span derived from the LAST exact health
   row (0.0 at T0+260 → removal at +20).
4. **Sheep color NBT**: `/summon sheep {Color:11b}` — SummonCommand with NBT
   skips finalizeSpawn (`SummonCommand.java:39-47`) → the NBT Color is
   deterministic (LEGACY_ID_CODEC = byte ordinal, `Sheep.java:200`); without
   NBT the sheep is WHITE (default — `Sheep.java:65`).
5. **Wololo needs NO target** (`Evoker.java:328-330`) → the wololo scenes put
   the op BEYOND the 12 follow range (14 east); the fangs scenes need a
   TARGETED op (survival — creative ops are never `canBeSeenAsEnemy`).
6. **Close-pattern geometry**: op at 2.2 blocks (distSqr 4.84 < 9) + the ≤ 0.3
   one-tick avoid drift (`AvoidEntityGoal` 8.0 — `Evoker.java:62`; locked by
   SpellcasterCastingSpellGoal from T_s+1 — `SpellcasterIllager.java:203-206`)
   keeps the cast below the 9.0 switch (self-check asserts the margin).
7. **Mirror/blindness self-effect oracle gap**: `onEffectAdded` sends
   UpdateMobEffect only to player PASSENGERS (`LivingEntity.java:1120-1127`)
   → the illusioner's OWN invisibility has NO effect packet; the wire trace is
   the idx-0 bit-5 flag (same-tick `updateDataBeforeSync` —
   `LivingEntity.java:863-866,925-933`). The PLAYER target's blindness IS
   packet-observable (`ServerPlayer.onEffectAdded:1851-1860` → self).
8. ~~Byte last-write-wins across co-starting spells~~ **SUPERSEDED
   (D3/D25 — serialization)**: synced bytes are SEQUENTIAL, one per cast —
   IL2a: first byte 4 (mirror), byte 5 at T_s+20 with NO intervening 0 row
   (its own docstring); EV2b first byte = 1 (summon), not 2.
9. **VX2 villager placement**: 4.0 east (distSqr 16 ≥ 9 → LINE fang pattern)
   — the CLOSE ring would kill the villager (fangs 6.0 × up to 13) before any
   vex charge (25%/tick) could land.
10. **Difficulty pinning**: IL1/IL2b/IL3 set `/difficulty normal` (the stock
    default is unverified — the blindness HARD gate must be controlled, not
    assumed); IL2a sets hard; VX1 sets easy (bounds incidental melee 2.0/hit).
11. **No despawn / no natural spawns**: all scenes ≤ 19.5 blocks (the far
    despawn branch needs 64² — `Mob.java:766-777`); windows ≤ ~300 ticks stay
    in daylight (flat world starts at time 0).

### Defects ledger

- **D1 (corrected scout error)**: fang discard w+31 → **w+23** (trap 2).
  Source: `EvokerFangs.java:39` (lifeTicks 22) + `:110-112` (`--lifeTicks`,
  `< 0 → discard`) on inner ticks only. EV1 asserts w+23.
- **D2 (stale citation warning)**: `edge_patrol_support.rs:298` cites the
  OBSOLETE 6-kind MobKind roster; the CURRENT roster is 16 kinds
  (`replication/mobs.rs:44-77`) — the mask prose cites the current list.
- **D3 (round-1 stock run — corrected model)**: the spell goals do NOT
  co-fire. `isCastingSpell()` is SERVER-side `spellCastingTickCount > 0`
  (`SpellcasterIllager.java:58-59`) and `super.canUse :139` checks it →
  while one spell casts, every other spell goal is BLOCKED (serialization).
  Round-1 evidence: EV1 byte rows [(31, 1), (131, 2)] (summon leaked via
  D4, fangs exactly +100 later); EV2b PREPARE_ATTACK absent with
  PREPARE_SUMMON @22. Fixed: EV2b redesigned as the serialization witness
  (byte 1 → byte 2 at exactly T_s+100, NO 0 row between — same-tick
  overwrite); EV7 kills the evoker before the serialized fangs cast; EV1/2/4
  pin the byte-2 predicate.
- **D4 (round-1 stock run — flee vs gate blockers)**: the close-pattern
  scenes (op 2.2 east) make the evoker FLEE west during acquisition
  (AvoidEntityGoal 8.0 — `Evoker.java:62`; locked only from T_s+1 by
  SpellcasterCastingSpellGoal) — east-side gate blockers at 12..15.5 fell
  past the 16 range → the summon gate LEAKED (EV1 byte 1 @31). Fixed:
  VEX_GATE_CELLS moved to the flee-immune NORTH strip (4..7.5, EV8-proven
  family); EV4 gained the blockers.
- **D5 (round-1 stock run — sheep tracking)**: the wololo scenes put the op
  14 east / sheep 15.2 away — OUTSIDE the sheep's clientTrackingRange 10
  (`EntityTypes.java:305`) at cast time (round-1 dump: no wool row). Fixed:
  sheep cells → 14.0/14.06 from the evoker (inside the 16/4/16 wololo bbox)
  and 6.0/6.08 from the wololo op (tracking margin 4); a cast-sound
  discriminator was added to EV3a/IL1/IL2b to split "cast missing" from
  "sync missing".
- **D6 (round-2 diagnosis — targeting range; round-6 citation fix)**: the
  intermediate fix (wololo op → 8.0 east) was WRONG: the evoker's
  FOLLOW_RANGE is **12.0** (`Evoker.java:77` — an OVERRIDE of the
  `Mob.java:175` default 16.0) plus the random spawn bonus
  `triangle(0, 0.115)` ADD_MULTIPLIED_BASE (`Mob.java:1186-1189` →
  effective range < 13.38), and `NearestAttackableTargetGoal` acquires at
  10%/tick (`NearestAttackableTargetGoal.java:44-50`, randomInterval 10).
  Round-1: EV3a's byte assert passed ONLY because the acquisition roll
  skipped (≈88% over the pre-cast window); EV5/EV6 failed because the
  acquired target serialized a summon cast ahead of wololo (D3). Fixed:
  `OP_WOLOLO` = 20.0 east (beyond 13.38 + margin 6.62) → NO target ever →
  wololo deterministic; the self-check pins op ≥ 18.5 from the evoker.
  Also corrected: `adjustedTickDelay` is difficulty-INDEPENDENT
  (`Goal.java:47-53`: `requiresUpdateEveryTick ? ticks : ceilDiv(ticks,2)`)
  — warmups are always halved (20→10, wololo 40→20); the IL2a HARD pin is
  the blindness DIFFICULTY gate (`Illusioner.java:251`), not warmup.
- **D7 (round-2 diagnosis — IL2a co-fire model)**: mirror CT 20
  (`Illusioner.java:215-217`) makes `isCastingSpell()` block blindness for
  the whole mirror cast (D3 applies to the illusioner too) — the co-fire
  model (both prepares @ T_s, first byte 5) was wrong. Corrected sequence
  (HARD): byte 4 @ T_s (mirror; NO PREPARE_BLINDNESS); mirror cast + idx-0
  bit-5 flip @ T_s+18 (parity-gated); byte 5 @ EXACTLY T_s+20 (same-tick
  overwrite, NO 0
  row) + PREPARE_BLINDNESS; effect (blindness 400, amp 0) on the op @
  T_s+38 (CT_MIRROR 20 + parity-gated cast +18); byte 0 @ T_s+40;
   lastTargetId blocks recasts. Also fixed: EV2b
  used `INTERVAL_SUMMON` (340) where the serialization boundary is
  `CT_SUMMON` (100).
- **D8 (round-6/7 — wire-index chain miscounts; test-side, fixed)**:
  the defineId chain count omitted `Mob.DATA_MOB_FLAGS_ID` (Mob.java:103 →
  index 15) and wrongly assumed vex was off the Raider chain
  (AbstractIllager.java:13 — vex IS: Raider IS_CELEBRATING 16 →
  Vex.DATA_FLAGS 17, Vex.java:53). Corrected: `IDX_VEX_FLAGS` 16→**17**,
  `IDX_SHEEP_WOOL` 16→**18** (Mob 15 + AgeableMob baby/age-locked 16-17 →
  Sheep.DATA_WOOL 18, Sheep.java:64); `IDX_SPELL_CASTING` 17 was already
  right (empirically confirmed by every byte row). The self-check pins now
  enforce per-FAMILY distinctness (cross-family identity is legal). This
  was the root cause of "the sheep color flip never observed" across
  rounds 5b-7 (the reader looked at index 16 = AgeableMob AGE_LOCKED).
- **D9 (round-7 — EV2b villager-target regression; test-side, fixed)**:
  the deterministic villager target made the SUMMONED vexes copy the
  owner's target (VexCopyOwnerTargetGoal) and kill the villager before
  the T_s+100 re-cast gate → no byte-2 row. EV2b reverts to the round-6
  op-only scene (the serialization contract is pattern-independent; the
  doc block always described op-at-2.2).
- **D10 (round-7 — EV1 spike-event delay ring; test-side, fixed)**: the
  CLOSE pattern's second ring carries delay 3 (Evoker.java:255-258) — its
  EntityEvent-4 lands one tick after the LAST AddEntity, i.e. after the
  fang-batch window closes. A dedicated bounded spike-event await now
  precedes the exactly-once loop.
- **D11 (round-8b → round-9 — five test-side fixes)**:
  (a) EV2b vex-tick: the cast law is EXACT from the TRUE start, but `t_s`
  (first byte row) is an observable proxy with a rare 1-tick EntityData
  sync lag (round-8b: byte row one tick late, vex AddEntity exact →
  22→39) → the assert is the observable range [t_s+17, t_s+18] (a lagged
  proxy shifts DOWN, never up).
  (b) EV2: the villager target kept the second fang cast from firing
  (no fang/villager geometry explains it — op-only OP_CLOSE restores the
  round-6 pass config; the op survives the CLOSE fangs, EV2b precedent).
  (c) EV7 death span: the LAST health row's stamp is not a safe anchor
  (round-8b: the final two hits shared one late batch stamp 2492) →
  rem == first_drop + health×20 + 20 (round-8b fit EXACT:
  2220+260+20 = 2500 = observed).
  (d) IL3: `/summon` WITH NBT skips finalizeSpawn (the
  edge_spawn_summon.rs:245-260 contract) — the NBT'd illusioner never got
  its bow; the summon now carries NO NBT.
  (e) VX1/VX2: the VEX_CHARGE sound never reaches the wire (probe: zero
  SoundEntity rows across three charge starts) → the idx-16 flag row is
  the oracle (sound = documented limit).
- **D12 (round-9b → round-10 — seed non-determinism, six fixes)**: the
  stock world carries NO `level-seed` (reference_server.py: server.properties
  has no seed key) → EVERY run gets a random world seed; `tick freeze/step`
  is deterministic but entity RNG (stroll/wander/flee) is not. Round-9b's
  six evoker residuals were all seed-driven geometry drift:
  (a) EV1a: the AI villager WANDERED across the 9.0 pattern switch during
  the warmup (fang reconstruction: 16 LINE fangs at 20.5° from an evoker
  that never moved) → villager `{NoAI:1b}` (stationary witness).
  (b) EV2: the round-9 revert had re-introduced the op-target scene —
  AvoidEntity (prio 2, player-only, 8.0) preempts the spell goals → flee
  → 16 LINE (the round-6 class) → villager restored + NoAI + op→14.0.
  (c) EV2b: same flee class (vex dx−3/dz+4) → op→10.0 east (OP_SCAN:
  inside the 13.38 scan, OUTSIDE the 8.0 avoid radius) + invulnerability
  effect (the 3 vexes copy-owner-target the op — D9 — and would kill it
  before the T_s+100 fangs; targeting is game-mode based, Player.java:722,
  so the effect does not change the scene) + the vex ±2 box anchored to
  the LINE ray origin (the observable evoker position — stationary from
  spell start).
  (d) EV4: op-at-2.2 flee preempted the fangs trigger (seed-dependent) →
  op→14.0 + NoAI villager target + sheep→SHEEP_BLUE[1].
  (e) EV5: the targetless evoker strolls (RandomStrollGoal re-arms
  1/60/tick) and the 14.0-east AI sheep escaped the 16-bbox during the
  100-tick OFF window → sheep→NoAI at 6.0 east (SHEEP_WOLOLO, margin
  ≥ 10) + ON window 180.
  (f) EV7: health-row STAMPS lag (bulk chunk-end ≤ 49; EntityData sync
  batching — 8b: 0.0 row stamped 2492 for a true death at 2480; 9b:
  first-drop row stamped 1790 for a true hit at 1780) → the death-span
  law is now removal-anchored (the lag-free row): rem−20 must equal
  SOME row's t + h×20 (cadence chain). Both rounds fit exactly.
  Pattern-tolerant fang law (support `assert_vanilla_fang_pattern`):
  CLOSE-13 (Event-4 offset w+1, split 5+8) XOR LINE-16 (collinear
  1.25-spaced ray, w = rank, ray origin = evoker position) — the
  pre-cast stroll window (1/60/tick re-arm) can flip the pattern; the
  helper accepts EXACTLY one vanilla pattern with its exact law.
- **D13 (round-10b → round-11 — four more classes)**:
  (a) 26.3 REMOVED the `invulnerability` effect (round-10b:
  `argument.resource.not_found[minecraft:invulnerability,
  minecraft:mob_effect]`; unz has only the Creaking animation field) →
  EV2b uses `resistance` amplifier 255 (100% reduction → 0 damage —
  MobEffects.java:26); the reply key is
  `commands.effect.give.success.single` (EffectCommands.java:33 — the
  `.success` key alone never matches).
  (b) The fang Event-4 rows lag the AddEntity rows by w+1 ticks → EV2's
  batch classification needs EV1a's dedicated event-4 await before the
  helper (round-10b: fang 12's Event-4 had not arrived when the batch
  predicate returned).
  (c) EV4 (round-10b): the fangs trigger never fired with a stationary
  evoker and zero byte rows — root cause undetermined; the test now
  carries a vacuity pre-assert (first byte == WOLOLO ⇒ no target was
  acquired ⇒ fail loudly instead of timing out on the trigger).
  (d) EV7 (round-10b): rem−20 = 1299 vs the exact cadence chain 1268
  (+31) although every row 1008..1268 is exact Δ20 ending 0.0 — the
  +20 removal law is NOT universal (8b/9b fit +20; 10b +51). The
  failure message now carries vid's AddEntity/removal rows + the
  decode-error count (id-reuse / packet-loss discrimination).
- **D14 (round-11b → round-12 — wololo target-null race, byte-2 parity
  law, flag sync lag)**:
  (a) EV4: wololo (byte 3) firing FIRST is LEGITIMATE vanilla —
  `EvokerWololoSpellGoal.canUse` requires `getTarget() == null`
  (Evoker.java:328-330, the FIRST check) and RNG target acquisition
  (20%/tick) leaves a target-null window in which wololo starts; its
  `canContinueToUse` (wololoTarget != null && warmup > 0) ignores the
  newly-acquired target. The round-11 vacuity pre-assert premise was
  wrong → redesign: DAMAGE-DRIVEN targeting — `/damage @e[type=...,limit=1]
  1` → lastHurtByMob → HurtByTargetGoal.canUse (timestamp-based, NO RNG;
  universal_anger default FALSE — edge_residual_anger.rs:146-149) →
  canAttack(op, forCombat().range(-1) unlimited) — target set BEFORE the
  sheep exist; first byte must be FANGS (summon gated, wololo targeted).
  (b) EV2b: byte 2 observed at t_s+101 (==t_s+100 NEVER verified green —
  8b already failed on the flee class). Mechanism (Mob.java:792-813):
  goal canUse/START evaluate ONLY on even `(tickCount+id)` ticks (odd
  ticks run `tickRunningGoals(false)` — spell goals have no flags → not
  ticked); `customServerAiStep` (:813) decrements `spellCastingTickCount`
  EVERY tick; EntityData stamps carry ±1 sync lag (round-8b class).
  Windows: byte-2 [t_s+99, t_s+101], f_first [t_s+117, t_s+118], vex
  [t_s+17, t_s+18] — the GAME-TICK law stays exact.
  (c) IL1: the mirror invisibility flag row stamped (39,32) vs expected
  t_s+18 (t_s≠21 → lag 1-3) → window [t_s+18, t_s+67] (floor =
  post-tick sync; ceiling = the D13d bulk bound 49).
  (d) Warmup mechanism CONFIRMED: cast at T_s+2(w_adj−1) — the goal
  ticks on even parity INCLUDING the start tick (T_s: warmup 10→9,
  T_s+2: 9→8, …, T_s+18: 1→0 → performSpellCasting) — matches the
  locked +18/+38 constants; start-path iteration order = insertion
  order (summon 4 before fangs 5 before wololo 6 — byte-1-first at
  zero vexes ✓).
- **D15 (round-12b → round-13 — damage-source causation, fang
  contamination, replay-duplication)**:
  (a) EV4: the bare `/damage <e> 1` uses `damageSources().generic()`
  (DamageCommand.java:27-29) — a DamageSource with NO causing entity →
  `lastHurtByMob` stays null → HurtByTargetGoal never fires (byte 3
  first, round-12b). The `by <entity>` form sets direct = op →
  lastHurtByMob(op) ✓ → deterministic target.
  (b) EV7: death 716 < the min-starve 940 (add 60 + life 600 + 14×20)
  and the health rows ran Δ10 — the FANGS spell (serialized after the
  summon) HIT the vexes (spawned within ±2 of the evoker) and
  contaminated the cadence chain (seed-dependent: earlier rounds' fang
  patterns missed the vexes). Fix: `/kill @e[type=minecraft:villager,
  limit=1]` right after the 3-vex assert — a DEAD target blocks fangs
  (`target.isAlive()` — SpellcasterIllager.java:137-141) AND wololo
  (`getTarget() != null` — Evoker.java:328-330) → pure starve cadence;
  the reply key is `commands.kill.success.single` (KillCommand.java:18).
  (c) Infrastructure: the crash-recovery replay double-applied two
  insert commands (EV7 diagnostics + EV4 pre-assert) — both regions
  index-spliced deduped; the replay itself was reconstructed from the
  session DB (shell + edit-tool ops, per-file thresholds, dedup).
- **D16 (round-13 → round-13b — mark ordering, two-sided proxy lag)**:
  (a) EV4: the damage-driven scene originally marked `m0` AFTER
  `tick_bulk(5)` — the evoker could START the fangs cast inside those
  ticks; the byte row arrived pre-mark and the value never changed
  again, so no post-mark row re-arrived and the await timed out
  (round-13: "first spell byte not observed within 120"). Fix: the mark
  PRECEDES the damage sequence (byte rows are arrival events, not
  state). Vanilla chain re-verified: DamageCommand `by` form → direct
  entity → `resolveMobResponsibleForDamage` (LivingEntity.java:1309,
  :1469-1477 — NO_ANGER tag holds only `mob_attack_no_aggro`) →
  HurtByTargetGoal.canUse timestamp-based, universal_anger FALSE
  (GameRules.java:82), Raider ignore-class does not cover Player →
  TargetGoal.canAttack unlimited range (TargetingConditions range=-1
  default).
  (b) IL1: the mirror-flag window floor needed -1: `t_s` (byte proxy)
  and the flag row (second EntityData proxy) each carry ±1 sync lag —
  round-13 observed row (t_s+17, FLAG_INVISIBLE) for an exact game-tick
  law. Window [t_s+17, t_s+67]; the game-tick law stays exact.
- **D17 (round-13b → round-13c — the summon-settle race class)**:
  `summon()` waits up to 5 ticks for the AddEntity row
  (edge_spawn_support.rs:466 `wait_events(..., 5, ...)`); a spell goal
  whose preconditions hold at summon time can START inside those settle
  ticks, and the byte row then arrives BEFORE a post-summon mark — the
  value never re-changes, so a row-based await times out (round-13b:
  EV7 byte 1, EV6 byte 3). Fix: the mark PRECEDES the triggering summon
  (EV6/EV7; EV4's damage sequence per D16a). Additionally EV4's
  window-closes predicate (byte-0 row `>= t_s+CT_FANGS`) needed a −1
  floor: t_s and the byte-0 row are independent EntityData stamps
  (δ ∈ {0,+1} each — a row can never precede its true tick), so the
  relative offset is 39..41; the game-tick law stays exact. Known
  latent class (not yet observed, tests stable since round-6): EV1a's
  post-evoker-summon mark — same shape, parity luck has held it.
- **D18 (round-13c → round-13d — target-retention band, parity-gated
  byte-2)**:
  (a) EV4: the damage-driven target MUST persist — TargetGoal.
  canContinueToUse (TargetGoal.java:40-70) drops it once distance >
  FOLLOW_RANGE (Evoker.java:76 — 12.0) and stop() (:89-92) clears the
  target; AvoidEntityGoal(Player, 8.0) (Evoker.java:62) sets the floor
  → the op lives in (8.0, 12.0] → OP_SCAN (10.0 east). Round-13c: op at
  14.0 → target dropped on the first odd tick → fangs goal interrupted
  → wololo fired ([2,0,3,0]) — legitimate vanilla, scene outside the
  retention band.
  (b) EV2b: the byte-2 (fangs) start is PARITY-GATED — the fangs goal
  starts on the first even (tickCount+id) tick ≥ the summon counter hit
  (Mob.java:792-806): T_s+100 odd → start T_s+101 → fangs fire
  T_s+119. The f_first window is [expected−1, expected+1] (floor =
  proxy lag, ceiling = parity). Round-13c observed t_s+119.
- **D19 (round-13d — the bulk-stamp class, per-tick cadence windows)**:
  `tick_bulk` = stock `/tick step N` — the server stamps a chunk's whole
  event batch at its END tick (backend.rs:82-88 doc). EV7's starvation
  await used `await_event_bulk` (50-tick chunks) → the starve rows came
  back batch-stamped (three drops stamped 1046 for true drops
  781/801/821) and the removal-anchored cadence chain (D13) became
  unverifiable (life 735 ∉ 20ℤ with the exact add row). Fix: per-tick
  `await_event` for the cadence-anchored awaits. EV4's window-closes
  became SetTime-anchored (the world clock advances ≥ 1 tick/server
  tick) — the byte-0 clear rides the casting-goal stop
  (SpellcasterIllager.java:211 + Goal.java:17-19 `canContinueToUse =
  canUse`) and its stamp carries parity + proxy lag; the negative is
  asserted from `all` over the full window, so the DURATION is the law,
  not the byte-0 stamp.
- **D20 (round-13e — the stroll-drift class)**: RandomStroll
  (Evoker.java:67) is seed-dependent; a long idle window lets the
  evoker drift out of the wololo 16/4/16 box (Evoker.java:344 —
  `getBoundingBox().inflate(16,4,16)` + forNonCombat range 16) before
  the blue sheep exists (EV6) or before the gamerule flip (EV5), so
  the post-condition wololo can never fire (round-13e: EV6 failed on
  one seed, passed on two — flaky). Fix: the EV5/EV6 idle windows are
  30 ticks (15 even-parity canUse evaluations — ample negative probe;
  drift ≤ ~3 blocks — box-safe). EV3 is drift-immune (blue sheep
  before the evoker; cast on the first even tick).
- **D21 (gate-4 — wandering margin, mutation-plan failure text)**:
  (a) VX1: the plain-vex op cell 3.0 east was seed-fragile — the vex's
  VexRandomMoveGoal (Vex.java:94) wanders it toward the op and the
  charge gate `distanceToSqr > 4.0` (Vex.java:278) fails below 2.0
  separation (gate-4 M4 baseline timed out once at 200 ticks; the
  1/7-even-tick gate alone is ~2e-8, the drift is the real hazard).
  Op moved to 5.0 east (distSqr 25, ≥3-block wandering margin).
  (b) M2 plan: the mutated CAST_WARMUP20 breaks the "sheep color flip"
  AWAIT predicate (`t >= t_s + CAST_WARMUP20`) first — the failure
  pattern is the await text, not the downstream setColor(RED) assert.
- **D22 (gate-4 M4 — VX1 fragility corrected, plan target/control
  swapped)**: D21(a)'s 5.0-east margin still drifted (mutant-target
  timed out once at the 200-tick window — the mutation token
  `vex_flag_rows(ev, *vid)` lives in VX2 :302, so VX1's failures are
  PURE wander drift). (a) OP_PLAIN_VEX 15.5→18.5 (8.0 east, distSqr 64,
  ≥6-block margin; still < the vex 16-follow player scan, Mob.java:175)
  + VX1 window 200→300. (b) M4 plan: target/control were backwards —
  target = stock_vex_copy_owner_target_engages_owner_target (the token's
  test; failure text "copy-owner charge flag" :299), control =
  stock_vex_charge_flag_sound_contract_plain_no_starve.
- **D23 (gate-4 M4 final — control swap to EV2)**: with target/control
  corrected (D22b), the mutation baseline STILL refused to pass: VX1's
  wander-gated charge witness timed out 3/3 under the mutation runner
  (op 3.0/5.0/8.0, windows 200/300) while passing 5/5 under the shard
  runner — an environment divergence, not a contract defect (the vex
  charge mechanism itself works in the same mutation runs: VX2's
  copy-owner vex charges from 19.5 east, baseline passed). Root cause
  unresolved (candidate: snapshot-CWD world placement vs `<profile>-<port>`
  dirs); NOT chased further — gate-4 needs a mutation-INVARIANT control,
  and EV2 (evoker core, never calls `vex_flag_rows`) is provably
  invariant to a vex-core mutation. EV7 was the first candidate but
  TIMED OUT on the runner's per-test budget (longest witness, per-tick
  starve awaits ×3 vexes); EV2 is the proven M1/M2 control (baseline
  passed twice in this environment). M4 control =
  stock_evoker_cast_interval_byte_choreography_two_batches;
  target = stock_vex_copy_owner_target_engages_owner_target; failure
  text "copy-owner charge flag" (:299). VX1 stays a gate-3 stock
  witness (stock13h green on the final bytes); its mutation-runner
  sensitivity is recorded as a LIMITS note, not a parity claim.
- **D24 (gate-4 M4 final form — +100 anchor; the +1 harmlessness proof)**:
  the id+1 mutation was EMPIRICALLY HARMLESS (mutation-xnivb67o: all four
  checks passed) — the three vexes are summoned consecutively in one cast
  (Evoker.java:190-205 loop), so entity ids are consecutive and vid+1 is
  another vex whose charging flag row satisfies the disjunctive await
  predicate (`vex_ids.iter().any(...)`). The mutation is re-formulated as
  `*vid + 100` — no entity id +100 exists in the scene (≲50 entities) —
  the await can never match → timeout → kill. Control EV2 (proven M1/M2
  control; 89 s baseline — fits the runner budget, unlike EV7).
- **D25 (round-14 — gate-1 REJECT fix batch + SYSTEMATIC REPLAY AUDIT)**:
  F1 (HIGH, blocking): EV4 shipped `OP_FANGS` (14.0 east > FOLLOW_RANGE
  12.0 — Evoker.java:77) against its OWN docstring's OP_SCAN (10.0 ∈
  (8.0, 12.0]) prescription → the damage-driven target dropped in ~1-2
  ticks (TargetGoal.java:58-61) → the "targeted evoker" premise was
  false; the window closed at t_s+45 while wololo cannot appear before
  t_s+78 (serialization-aware floor: byte ≥ t_s+40, wool ≥ t_s+78 — the
  shipped t_s+80 formula covers both; re-audit R7 corrected the former
  "t_s+58" prose floor, a CAST_WARMUP10 misapplied as a floor) → the
  !WOLOLO/wool assertions were UNFALSIFIABLE (the 9/9 pass
  was window truncation — the half-replay doc-code inversion signature).
  Fix: OP_SCAN restored (:875) + the window extended to
  t_s + CT_FANGS + CAST_WARMUP20 + 2 = t_s+80 (fangs release 40 + wololo
  cast law 38 + 1 proxy) so a BUG-GATE wololo is observable — the
  negative is now capable of firing. SYSTEMATIC AUDIT (every op-cell
  usage vs its docstring prescription): EV1a ✓ (14.0 "out of scan",
  pattern-tolerant + damage-deduped), EV2 ✗ DOC-ONLY (F2: docstring 14.0,
  code OP_SCAN 10.0 — fixed), EV2b ✓, EV3 ✓ (20.0), EV4 ✗ FIXED (F1),
  EV5 ✓, EV6 ✓, EV7 ✗ DOC-ONLY (bulk-form docstring + "2500-tick bulk
  window" assert message vs the D19 per-tick 2700 form — fixed), EV8 ✓
  (this ledger previously said "EV9" — the code label is EV8; re-audit R9),
  IL1 ✗ DOC-ONLY ×3 (T_s+10 vs the locked +18 CAST_WARMUP10 law —
  fixed), IL2a/IL2b/IL3 ✓, VX1 ✗ DOC-ONLY ×2 (3.0 east/window 200 vs
  the D22 8.0/300 — fixed), VX2 ✓. F3: support header cast law
  (+10/+20 → parity-gated +18/+38), sheep "byte 16" → wire idx 18 ×2,
  co-firing-quirk note → tombstone pointing at EV2b serialization
  (spell-slot mutex: SpellcasterIllager.java:137-141). F4: D23 header
  EV7 → EV2. All non-F1 edits are COMMENT-ONLY (verified: every replaced
  span is a ///, //! or string-message site; no compiled behavior
  changes — illusioner/vex green evidence carries with this lineage
  note; M2's support token CAST_WARMUP20 re-verified unique).
- **D26 (round-14 — EV4 corrected form GREEN; EV7 latent seed
  fragility)**: EV4 at OP_SCAN + the capability window (t_s+80) passed
  the standalone probe AND the full stock14 shard (9/9, rc=0) — the
  negative is now non-vacuous (a bug-gate wololo would be observed by
  t_s+78+1 ≤ window) AND stable (no stroll-drift red across two seeds:
  stock14's EV4 pass + stock14c's). EV7 went red ONCE (stock14: first
  starve hit > 2700 per-tick ticks for one vex — life RNG 600..2380
  should bound it < 2700 from m0; mechanism unchased) and passed the
  standalone probe (stock14b) + stock14c (9/9 rc=0) on unchanged code
  (round-14 EV7 edits were comment/string-only) → recorded as a LATENT
  seed fragility (1 red in ~17 EV7 runs across rounds 6–14), NOT a
  contract defect; the 2700 bound is kept (widening without a mechanism
  would be unjustified).
- **RESOLVED (round-6/7 — the parity-gated cast law)**: EV7 round-1's
  vex AddEntity at T_s+18 (byte line @30 → vexes @48) vs the naive
  source-derived +10 is explained by `Mob.serverAiStep` (Mob.java:784-807):
  odd `(tickCount+id)%2` ticks run `tickRunningGoals(false)` ONLY (spell
  USE goals have `requiresUpdateEveryTick()==false` — Goal.java:29-31),
  so warmup decrements run on FULL-parity ticks only; the full tick ends
  with `tickRunningGoals(true)` (GoalSelector.java:130-131) → the start
  tick counts. With halved warmup w: decrements at T_s, T_s+2, …,
  T_s+2(w−1) → **CAST = T_s + 2(w−1)** (+18 warmup-10, +38 wololo).
  Empirically confirmed 4×: EV2b vexes t_s 23→41, EV7 t_s 24→42, IL1
  flag 29→47, IL2a flag 28→46. All exact asserts use CAST_WARMUP10/20
  (support consts, self_check-pinned). IL1's round-1 flag absence was
  the same tick error (expected +10, observed +18) — the flip assert
  stays EXACT at T_s+18.
- No production defects found (author mode: test-only).

### Dedup cites (map §3)

- Fang DAMAGE numbers / owner attribution / 7-tick event-4→damage gap →
  `combat/edge_mobcfg_hostiles.rs:330-400` (rows :923-932) — lifecycle only.
- Registry metadata (category/tracking/peaceful/loot) →
  `edge_sync2_rows.rs:603/615/879/1767`.
- Attributes → `attr_base_rows.rs` (evoker :4772-4899, illusioner
  :6920-7047, vex :13652-13767).
- Spawn-equipment contract → `edge_spawn_summon.rs:245-294` (IL3/EV7 use the
  equipment row as PRECONDITION only).
- Vex starve cadence / death span / sword never-drop → EV7 (VX1/VX2 cite EV7,
  no re-assertion).
- Evoker casting particles, fang CRIT particles + EVOKER_FANGS_ATTACK
  (client-only — `EvokerFangs.java:78-92,:144-153`), illusioner offsets /
  CLOUD particles / MIRROR_MOVE (`Illusioner.java:95-154` client branch), vex
  flapping (`Vex.java:66-69`) — client-only exclusions.

### Exclusions (source-backed)

- **GameEvent ENTITY_PLACE** (`Evoker.java:205,:298`): harness decodes
  `Cb::GameEvent { event: u8 }` (`packets.rs:1199-1202`) but no generated
  table maps the GameEvent registry name → wire byte → encoding UNVERIFIED
  (INVESTIGATE — do not assert until mapped).
- **XP / orb split** (map R10 DEFERRED — [H2] untraced).
- **Mirror expiry** (1200t) and **blindness expiry** (400t): out of budget
  for exact-tick windows — application rows asserted, expiry LIMITS.
- **Vex life RNG distribution**: bounded windows only (never a single draw).
- **Fang positions / ring angles**: RNG-bearing geometry — counts + lifecycle
  offsets asserted (EV1/EV8), positions not.

### SmolMC-side status (gate-2 expectation)

`replication/mobs.rs:44-77` — 16-kind roster (cow/pig/sheep/zombie/
vindicator/skeleton/creeper/blaze/wither_skeleton/armor_stand/item_frame/
glow_item_frame/painting/leash_knot/oak_boat/minecart); evoker/illusioner/vex/
evoker_fangs ABSENT; `/summon` replies `commands.summon.failed`
(`commands/handlers.rs:1179`); mob NBT beyond equipment.mainhand never
applied. Every `sc_*` witness panics at `require_illager_surface` (mask
**ENT-edge_illager-01**) — uniform D1 `MISSING FUNCTIONALITY` reds, rc=101.
The stock witnesses carry the contract.

### Gate evidence (round lineage — logs under
`.agent-state/agent/runs/illager-gate3-round6/`)

- **Stock shard lineage** (all `agent shard --backend stock
  --stock-threads 1 --isolated-copy /tmp/vl-work/ent-illager`):
  round-6/7 (parity-gated cast law LOCKED); round-8b (`IDX_VEX_FLAGS=16`
  probe-proven; EV2b EV7 reds); round-9b (illusioner 4/4 + vex 2/2
  GREEN; evoker 3/9 — seed-drift classes D12); round-10b (evoker 5/9 —
  D13); round-11b (evoker 7/9 + illusioner 3/4 + vex 2/2 — D14);
  round-12 (illusioner 4/4 GREEN rc=0; evoker 7/9 — D15); round-13/
  13b/13c/13d/13e/13f/13g/13h/13i (post-crash recovery on base 58d3124:
  D12-D24
  fix batches — EV4 damage-driven `by` form + retention band (op ∈
  (8,12]), EV7 kill-villager + per-tick cadence await, EV2b
  parity-widened f_first, IL1 ±1 proxy floor, EV6/EV7 settle-race
  marks, EV5/EV6 30-tick stroll-drift windows); round-14/14b/14c
  (gate-1 REJECT fix batch D25-D26: EV4 OP_SCAN + capability window
  t_s+80; audit doc fixes F2-F4): **GREEN (FINAL) — evoker 9/9
  (stock14c, rc=0 — corrected EV4 form), illusioner 4/4 (stock13b,
  rc=0), vex 2/2 (stock13h, rc=0), all --stock-threads 1. Illusioner/
  vex/support bytes changed round-14 COMMENT-ONLY (D25) → their green
  evidence carries with this lineage note**.
- gate-2 (self-check green + uniform D1 masks, rc=101): **DONE (round-
  14 re-run on final bytes) — 15 sc_ reds, uniform ENT-edge_illager-01
  (no other mask), internal exit 101 × 3 cores; self-check 1/1 green
  (rcs-gate2-r14 + gate2r14-*.log)**.
- gate-4 (mutation M1-M4 via `mutate.sh`, kill = [pass, pass,
  expected-failure, pass]): **DONE — M1-M4 ALL KILLED. M1 re-run on the
  round-14 evoker-core bytes (rcs-gate4-r14, status=killed); M2/M3/M4
  carried from rounds 13h/13i (their mutated files changed round-14
  COMMENT-ONLY; tokens re-verified unique: M1
  `FANG_DISCARD_OFFSET: u64 = 23;`, M2 `CAST_WARMUP20: u64 = 38;`,
  M3 `t_s + CT_MIRROR + CAST_WARMUP10,`, M4 `vex_flag_rows(ev, *vid)`
  +100 form).**
- Crash recovery note (2026-12-18): the isolated copy was deleted by
  storage cleanup; rebuilt from 58d3124 + the illager-gates artifacts
  + a replay of the session-DB edit history (shell + edit-tool ops,
  per-file chronological thresholds, dedup); two double-applied
  insert regions index-spliced (EV7 diagnostics, EV4 pre-assert —
  D15c). The untracked `scripts/vanilla_likeness/test_agent_harness.py`
  inherited an exec bit the base rev does not track → agent:279 mode
  guard → chmod -x in the copy (copy-local only).
