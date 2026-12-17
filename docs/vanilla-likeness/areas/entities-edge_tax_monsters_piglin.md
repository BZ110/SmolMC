# Entities edge slice `edge_tax_monsters_piglin` — PIGLIN (WAVE 1: piglin + piglin_brute core contracts — barter interact → offhand slot 1 + admire-expiry swing/ItemEntity drop at ttl+120 + second-ingot refusal + ADMIRING_DISABLED silent offhand vanish + zombification strict >300 boundary matrix (299-vs-300 tick-diff, NoAI/immune negatives, converted sound) + peaceful create-gate (zombification NEVER converts — silent) + LOS-agnostic retaliation (wire-15 aggressive bit + control) + survival guarded gold_block break anger within bbox+16 (sealed-shell tag/range discrimination) + repellent-item exclusion + food positive + wire pairing immune 16 / baby 17 / health 16.0 / brute health 50.0 ends-at-16 + XP Fibonacci splits 5→{3,1,1} mergeable / 20→{17,3} exact + death sounds (lethal branch) + /kill no-orb negative)

Slice: **edge_tax_monsters_piglin** (entities E-family; entity-type-taxonomy
scout row: `SCOUT_PIGLIN_MAP.md` — piglin/piglin_brute fully readable in
`unz/`; hoglin/zoglin = WAVE 2, EXCLUDED here with that citation).
Mode: EXPAND/TESTS-ONLY (no production, no shared-harness application, no
existing-test edits). Copy: isolated copy `ent-piglin` under the vl-work dir
(rsync of main HEAD `0bd2045` + the concurrent working-tree changes, carried
as-is; `unz` read-only symlink; NOT refreshed over unrecovered work).
Staging: `staging/entities/` in the copy (manifest `staging/entities/
MANIFEST.txt`, sha256; `mutate.sh`; build lock `scratchpad/entities/
build.lock`). All tests are **Awaiting validation**.
The SmolMC reds are the uniform `commands.summon.failed` D1 setup mask —
piglin is absent from BOTH summon rosters (`replication/mobs.rs:43-64`
MobKind = 6 mobs cow/pig/sheep/zombie/skeleton/creeper;
`commands/handlers.rs` `summoned()` = tnt/lightning_bolt/snowball/egg/
ender_pearl/arrow), re-verified 2026-12-17 — not weakened; stock carries
the contract.

Files (all new; registered by inserting a block in the copy's
`entities/mod.rs` AFTER the `edge_tax_monsters_melee_warden` line and
BEFORE the ranged block — the slice sorts after melee, p > m):

- `crates/sessions/src/vanilla_likeness/entities/edge_tax_monsters_piglin_support.rs`
  (constants + wire-index derivation / summon-NBT determinism / SmolMC mask
  inventory / memory-counter arithmetic / sound-routing inventory / barter +
  anger + repellent + XP surfaces / exclusions; self-check)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_monsters_piglin_core.rs`
  (11 dual scenarios + the area-local `entity_sounds`/`synced_indices`/
  `conv_of`/`orbs`/`inv_count`/`offhand_swings`/`set_difficulty`/
  `item_kind` helpers)

`mod.rs` lines inserted (exact):

```rust
mod edge_tax_monsters_piglin_core;
mod edge_tax_monsters_piglin_support;
```

Each `dual!` entry generates one SmolMC test and one
`#[ignore = "requires stock vanilla 26.3"]` stock witness: 11 scenarios →
**22 registered tests** (+1 support self-check = 23 total registrations).

## Feasibility trace (re-verified from unz/, 2026-12-17)

**SmolMC summonability — NEGATIVE (verified, not assumed).**
`MobKind::from_name` (`replication/mobs.rs:43-64`): only cow/pig/sheep/
zombie/skeleton/creeper → `piglin`/`piglin_brute` = `InvalidRequest`;
`/summon minecraft:piglin ...` → `commands/handlers.rs` `summoned()` None →
`Err(CommandError::new("commands.summon.failed"))`. The chain `summon`/`ok`
helpers require `commands.summon.success`, so every SmolMC-side test fails
at the summon precondition with the MISSING FUNCTIONALITY message (uniform
D1; accepted pattern — the breeze slice live-verified the same shape).

**Stock reachability — POSITIVE.** `/summon minecraft:piglin <pos> <nbt>`
with NBT runs `SummonCommand.createEntity(..., finalize = false)`
(`SummonCommand.java:39-47`) → `finalizeSpawn` NEVER runs → no 20% baby
roll / 50% crossbow / 10% armor (`Piglin.java:163-178`), no `initMemories`
(`PiglinAi.java:128-132`); `loadEntityRecursive` reads `IsBaby`
(`Piglin.java:103`), `IsImmuneToZombification` + `TimeInOverworld`
(`AbstractPiglin.java:76-77`), `NoAI` (`Mob.java:459`), `CanPickUpLoot`
(default TRUE — `AbstractPiglin.java:75`), `PersistenceRequired`
(`Mob.java:448`). Peaceful: `/summon minecraft:piglin` SUCCEEDS (PIGLIN has
no `.notInPeaceful()` — `EntityTypes.java:289`; the refusal
`SummonCommand.java:55-56` keys on `isAllowedInPeaceful()`).

**Deterministic fixtures.** Barter: `/give <op> minecraft:gold_ingot 2`
(key `commands.give.success.single` — `GiveCommand.java:31`) + clientbound
`out::interact(entity, 0, pos, false)` (range: bbox gap 2.4 ≤ 3.0 —
`ServerGamePacketListenerImpl.handleInteract :2126-2158`). Hit:
`/damage @e[type=minecraft:piglin(,limit=1[,sort=nearest])] 1
minecraft:generic by <op>` (key `commands.damage.success` —
`DamageCommand.java:43`; Player attribution arms `wasHurtBy :521`).
Guarded break: SURVIVAL op (`/give` diamond pickaxe + `block_drops false`)
+ `START/STOP_DESTROY_BLOCK` mining on a `gold_block` (the corpus-proven
`player_action` form — the edge_drops_xpsrc stock witnesses; the creative
instant-destroy path produced NO BlockUpdate/anger in two stock probes
despite `game_mode=Some(1)` — recorded oracle gap, below). The anger hook
is mode-independent (`Block.playerWillDestroy :504-512` fires on ANY
destruction). Item fixtures:
`/summon minecraft:item <cell> {Item:{id:'...',Count:1b}}` (pickupDelay 0 —
`ItemEntity.java:64`).

## Coverage

| # | Mechanic | Vanilla source (`unz/`) | Test(s) | Boundaries / paths covered |
| --- | --- | --- | --- | --- |
| P1 | barter interact → offhand slot 1; admire ttl 119 → drop at +120; second-ingot refusal | `PiglinAi.mobInteract :490-503`, `canAdmire :505-507`, `admireGoldItem :756-758`, `StopHoldingItemIfNoLongerAdmiring`, `stopHoldingOffHandItem(true) :305-337`, `throwItemsTowardPos :372-384`, `BehaviorUtils.throwItem :86-103`, `SwingAnimation.java:13` | `sc_/stock_piglin_barter_interact_offhand_admire_expiry_drop_second_refused` | SetEquipment slot 1 ×1; swing OFF_HAND type 1 dur 6; ItemEntity same tick, y = eyeY−0.3, ‖v‖ = 0.3 ± LP, +x toward op; refusal keeps the ingot |
| P2 | ADMIRING_DISABLED: hit → silent vanish + refusal | `Piglin.hurtServer :324-338`, `wasHurtBy :509-543` (`:521` ttl 400), `stopHoldingOffHandItem(false) :313-321` | `sc_/stock_piglin_admiring_disabled_hit_offhand_vanishes_ingot_refused` | empty-slot Equipment sync; NO swing/ItemEntity; second ingot not consumed |
| P3 | zombification strict >300 matrix | `AbstractPiglin.customServerAiStep :81-97`, `isConverting :104-106`, `finishConversion :108-112`, `Mob.convertTo :1338-1361`, `ConversionType.SINGLE`, `EnvironmentAttributes.java:59`, `Mob.isEffectiveAi :1417-1419` | `sc_/stock_piglin_zombification_strict_300_boundary_matrix` | 299-vs-300 tick-diff == 1 (B first); pair order AddEntity(zombified)-FIRST; exactly 2 converted sounds pitch (0.8,1.2); NoAI + immune negatives; the NAUSEA 200-t leg is EXCLUDED (oracle gap, below) |
| P4 | peaceful: create-gate blocks zombification (NEVER converts) | `AbstractPiglin.customServerAiStep :81-97` (counter fires on peaceful — only the SOUND is gated), `Mob.convertTo :1338-1346` → `EntityType.create :290-296` (`ignoreChecks=false`) → `canSpawn :286-288` = `isAllowedInPeaceful() \|\| difficulty != PEACEFUL`; `EntityTypes.java:353` (`.notInPeaceful()`) | `sc_/stock_piglin_zombification_peaceful_create_gate_never_converts` | summon lands on peaceful; piglin ticks (≥1 motion row — anti-vacuous); NO zombified AddEntity, NO RemoveEntity, NO converted sound in 60t (create returns NULL → convertTo returns null before addFreshEntity → the piglin survives silent, retrying every tick) |
| P5 | retaliation: LOS-agnostic anger | `wasHurtBy :545-560` → `maybeRetaliate`, `Sensor.isEntityAttackableIgnoringLineOfSight :76-78`, `findNearestValidAttackTarget :443-473`, `updateActivity :196-220` (`setAggressive :210`), `Mob.java:1436-1438` bit 2 | `sc_/stock_piglin_retaliation_anger_los_agnostic_wire_flag_control` | wire-15 bit 4 ≤8t behind a wall; PIGLIN_ANGRY pitch band; blocked-LOS control stays calm |
| P6 | guarded_by_piglins break anger (survival, two phases) | `Block.playerWillDestroy :504-512`, `PiglinAi.angerNearbyPiglins :475-488` (bbox+16, isIdle, LOS-agnostic — `setAngerTarget` → `isEntityAttackableIgnoringLineOfSight`, Sensor.java:76-78), tag `unz/data/minecraft/tags/block/guarded_by_piglins.json` | `sc_/stock_piglin_guarded_gold_block_break_angers16_not_beyond` | PHASE 1 stone break → BlockUpdate air at STONE_BLOCK_POS (anti-vacuity: the stone really broke in the 20-t window) + sealed guarded + far piglins calm (tag); PHASE 2 gold break → BlockUpdate air; SEALED guarded piglin (3×3×3 shell — no LOS, hook is LOS-agnostic) angry ≤12t; 24-block-out far piglin calm (range) |
| P7 | repellent item exclusion + food positive | `wantsToPickup :397-411` (`:400-401` repellents), `pickUpItem :256-282` (food → `eat :734-736`, no equip), tags `piglin_repellents`/`piglin_food`, scan `Mob.aiStep :519-520` (bbox inflate `ITEM_PICKUP_REACH (1,0,1)`, `:108`) | `sc_/stock_piglin_repellent_item_never_picked_up_food_picked_up` | both items INSIDE the scan box (1 block each side); player 25 blocks away (out of the 16-block sight — the P6 confound); porkchop taken ×1 + discarded, NOT equipped; soul lantern scanned-and-refused, never taken/removed (+10t) |
| P8 | piglin wire pairing 16/17/9 | `AbstractPiglin.java:27,60-63,68,76`, `Piglin.java:66,95,103,138-143`, chain Entity 0-7 / LivingEntity 8-14 / Mob 15 | `sc_/stock_piglin_wire_pairing_immune16_baby17_health16` | synced set == {9,16,17} exact; 16.0; true/true; no index ≥20 (18/19 transient negatives) |
| P9 | brute wire pairing ends-at-16 | `PiglinBrute.java:34,45-46` (no `defineSynchedData` — whole-file grep) | `sc_/stock_piglin_brute_wire_pairing_health50_ends_at_16` | 50.0; synced set == {9}; no index ≥17 |
| P10 | piglin XP 5 → {3,1,1}/{3,1} + death sound + /kill negative | `Piglin.java:89`, `LivingEntity.dropExperience :1663-1667`, `ExperienceOrb.getExperienceValue :357-359` (Fibonacci ladder), `tryMergeToExisting :222-235` (1/40), `hurtServer :1331-1343` (method `:1254`; lethal branch: `makeSound(getDeathSound) :1334`; `playHurtSound :1341` is the NON-lethal else) | `sc_/stock_piglin_player_kill_xp_5_split_death_hurt_kill_negative` | orb count ∈ {2,3}; multiset [1,1,3]/[1,3]; sum 5; death sound pitch band, NO server-side hurt sound (lethal branch); /kill (name-targeted, `LivingEntity.kill :320-322` → same die linger) → RemoveEntity ≤30t + zero orbs |
| P11 | brute XP 20 → {17,3} exact | `PiglinBrute.java:42`, ladder, `:126-128` brute death sound, lethal-branch citation as P10 | `sc_/stock_piglin_brute_player_kill_xp_17_3_death_sound` | EXACTLY 2 orbs [3,17]; sum 20; brute death sound, no server-side hurt sound |

Dedup (cited, not duplicated): attributes piglin `attr_base_rows.rs:9251` /
brute `:9428`; empty piglin/brute loot tables `edge_loot2_rows.rs:2302`
(`entities/piglin`) / `:2306` (`entities/piglin_brute`) — :1483 hoglin,
:4329 zoglin, :4711 zombified_piglin are OUT of scope; LOVED item-entity pickup → offhand `edge_drops2_griefing.
rs:480-577` (P1/P2 cover the INTERACTION path, P7 the food branch); sync
wire rows `edge_sync2_rows.rs`; peaceful summon refusal
`edge_spawn_summon.rs:195` (P4's row is the zombification CREATE gate — a
different path: piglin summoning SUCCEEDS on peaceful; the gate bites the
zombified CREATION); pig→zombified lightning conversion `edge_conv_scenarios.rs`
(NOT the overworld counter path). Client exclusions: `getArmPose`/
`PiglinArmPose` (`Piglin.java:311-313`, `PiglinBrute.java:94-96` — not
synched), client admire preview / client ambient branch (client-only by
rule).

## Traps found while tracing

1. **`getExperienceValue` is a FIBONACCI ladder, not ≥7/≥3** —
   `ExperienceOrb.java:357-359`: ≥2477→2477 … ≥17→17, ≥7→7, ≥3→3, else 1.
   A plain split would predict 20→[7,7,3,3] (4 orbs); the real ladder gives
   20→[17,3] (2 orbs, unmergeable — distinct values). The support
   self-check originally carried the wrong closure; caught and fixed
   2026-12-17 BEFORE any gate run.
2. **Peaceful NEVER converts — the CREATE gate, not a discard** —
   `AbstractPiglin.customServerAiStep :81-97` fires its counter on peaceful
   (only the SOUND is gated), but `Mob.convertTo :1338-1346` →
   `EntityType.create :290-296` (`ignoreChecks=false`) → `canSpawn :286-288`
   = `isAllowedInPeaceful() || difficulty != PEACEFUL`; ZOMBIFIED_PIGLIN is
   `.notInPeaceful()` (`EntityTypes.java:353`) → create returns NULL →
   convertTo returns null BEFORE addFreshEntity/discard → the piglin
   survives silent forever (retrying every tick). Probes: peaceful 60t
   silent with the piglin alive + AI-active; the SAME fixture on normal
   difficulty converts (only the SILENT assert failed there). An earlier
   "peaceful discards the zombified" premise (`Mob.checkDespawn`) was
   WRONG — no zombified is ever created to discard; caught 2026-12-17
   BEFORE round-2 and the row rewritten (`probe-p4-final.log` GREEN).
3. **Peaceful summon succeeds for piglin** — the refusal
   (`SummonCommand.java:55-56`) keys on `isAllowedInPeaceful()`, NOT on
   monster category → P4 switches difficulty FIRST (and the create gate
   means the 299-counter can never complete a conversion on peaceful — no
   race at all).
4. **The admire-drop anchor has a ±1 ambiguity** — the interact packet
   phase vs the aiStep equipment sync determines whether the drop lands at
   t_eq+119 or t_eq+120 → the assertion uses the [t_eq+117, t_eq+121] band
   + same-tick swing/ItemEntity pairing (the ttl arithmetic itself is
   exact: forget at T+120, `Brain.tick :455-460` forgets BEFORE behaviors).
5. **`/damage @e[type=piglin,limit=1]` is ambiguous with two piglins** —
   P5 adds `sort=nearest` (op is 6.0 vs 6.71 blocks from the victim vs the
   control — deterministic).
6. **The dropped ingot can be re-picked** — pickupDelay 0
   (`ItemEntity.java:64`) + CanPickUpLoot default TRUE
   (`AbstractPiglin.java:75`) → the piglin may re-admire after ~+240t;
   every P1 window ends by t_eq+125.
7. **Repellent movement is NOT wire-observable** — `avoidRepellent` sets
   only WALK_TARGET (`PiglinAi.java:184-186`; `SetWalkTargetAwayFrom` never
   sets AVOID_TARGET → no activity change → no sound) → P7 asserts the
   deterministic ITEM-tag exclusion instead (movement exclusion documented).
8. **NoAI freezes the counter via RESET, not skip** — `isConverting()`
   false → `timeInOverworld = 0` (`AbstractPiglin.java:86-87`) — the NoAI
   negative is airtight either way (never > 300).
9. **`/kill` on a MOB lingers like any death** — `LivingEntity.kill
   :320-322` overrides `Entity.kill :434-437` (immediate remove —
   non-living only): it routes through `hurtServer(genericKill,
   MAX_VALUE)` → the lethal branch → `die` → DYING-pose linger → the
   negative uses the same 30t `await_event` window. A type selector would
   also re-select the FIRST (still-DYING) piglin → the negative piglin
   carries a unique CustomName on its own cell (`name=KillNeg`).
10. **The item pickup scan box is TIGHT** — `ITEM_PICKUP_REACH = (1,0,1)`
    (`Mob.java:108`, scan `:519-520` inflate) → items 2 blocks away are
    NEVER attempted (round-2 P7 failure); both P7 items sit 1 block from
    the piglin, and the player stands 25 blocks away (an idle piglin
    targets any VISIBLE player — the P6 sight-hostility confound, observed
    as `DamageEvent source_type 28` melee instead of pickup).

## Defects

No vanilla-implementation defect observed in scope: every red across
rounds 1–2 was an authoring-side expectation/fixture error (wrong
barter premise, wrong peaceful premise, window/selector geometry, the
lethal-branch sound contract) — each fixed and re-probed; round-3 stock
is 11/11 green. The two oracle gaps (NAUSEA mob-effect broadcast;
client-side hurt sound) and the creative-break silence are recorded
above, NOT as defects.

## Oracle gaps (investigated, NOT asserted — with mechanism)

- NETHER zombification gate: `the_nether.json:11` sets
  `piglins_zombify: false` (only nether) — the harness joins the overworld
  flat world; no dimension-switch fixture → excluded with citation.
- NAUSEA 200-t zombification leg (P3): `ServerGamePacketListenerImpl`/
  `UpdateMobEffect` effects are never tracker-broadcast TO mobs as a wire
  row the stock oracle can observe for this fixture → no exact wire row;
  the leg is excluded from the P3 witness (round-1 diagnosis), the rest
  of the matrix stands.
- Repellent BLOCK sensor (Manhattan 8/4, lit soul campfire —
  `PiglinSpecificSensor.java:106-114`): consequence is a brain-internal
  WALK_TARGET (pathfinding-stochastic; no AVOID activity, no sound from the
  repellent itself — `getSoundForActivity :568-570` reaches PIGLIN_RETREAT
  only on an activity CHANGE) → no exact wire row.
- Chest-open anger (LOS-true variant of `angerNearbyPiglins`): needs a
  chest-open interaction fixture + a visible/invisible pair — not cheap;
  the LOS-false `playerWillDestroy` variant IS asserted (P6).
- UNIVERSAL_ANGER (gamerule default FALSE — `GameRules.java:82`): its
  observable (same flag/sound) is identical to the normal anger path; a
  distinguishing row needs a second targetable player.
- Ambient sound `entity.piglin.ambient`: RNG baseTick cadence
  (`Mob.java:322-331`) + event-identical to the activity-change ambient →
  no exact-tick row.
- ANGRY_AT 600 / ADMIRING_DISABLED 400 / ATE_RECENTLY 200 expiries: no
  wire row at expiry within sane windows (memory internals).
- Crossbow charge (wire 18 transient + `CrossbowAttack`): summon-NBT
  equipment with ChargedProjectiles encoding UNVERIFIED (scout open
  question (a)) → wave-1 excludes.
- Creative instant-destroy block break (P6): two stock probes produced NO
  BlockUpdate and NO anger despite `game_mode=Some(1)` confirmed
  (`probe-p6-r2.log`, `probe-p6-quiet.log`) — recorded harness/stock gap,
  NOT a vanilla claim; the survival `player_action` form (corpus-proven by
  the edge_drops_xpsrc stock witnesses) asserts the same
  `Block.playerWillDestroy :504-512` hook.
- Server-side hurt sound on LETHAL damage (P10/P11): `hurtServer
  :1331-1343` (method at `:1254`) takes the `isDeadOrDying()` branch →
  `makeSound(getDeathSound) :1334`
  (server-side, observed) and SKIPS `playHurtSound :1341` (the non-lethal
  else branch); the hurt sound itself is client-side only
  (`ClientboundDamageEventPacket.handle :56` → `handleDamageEvent
  :2184-2190`) → no wire row → the rows assert death-present +
  hurt-ABSENT (the lethal-branch contract), never hurt-present.
- Celebrate/hunt/dance (wire 19 transient), baby AVOID_TARGET 100,
  HURT_BY sensor, RIDE activity: wave-2 / hoglin-family scope.

## Not yet covered (investigated or known, no test)

- Hoglin + zoglin (WAVE 2 — the scout map's separate row).
- Piglin baby behaviors beyond the wire-17 pairing (avoid/ride-baby-hoglin
  need hoglins).
- The barter RESPONSE loot draw (`piglin_bartering.json` — 19 entries,
  weight 469, mirrored in `BARTER_TABLE` + self-check; membership/ranges
  are a loot-table fixture concern, never a fixed draw — the P1 drop is the
  thrown INGOT, not a roll).
- Piglin equipment drops on death (golden axe etc. — loot area).

## Negative / mutation validation evidence

Both mutations are EXPECTED-VALUE-ONLY edits applied to a throwaway
rsync copy (`/tmp/vl-work/ent-piglin-mut`, separate target dir); the
authoring copy is NEVER mutated. Each mutated witness must go RED on
stock at the mutated assertion (proving the assertion discriminates),
then the copy is reverted and the authoring copy's sha256 re-verified.
Reproduction: `staging/entities/mutate.sh` header.

**M1 — P3 zombification tick-diff** (`tb + 1 == ta` → `tb + 2 == ta`, a
wrong strict-threshold expectation): PROVEN round-1 — the witness
panicked AT the mutated site (core.rs:517), rc=101,
`ent-piglin-mut/logs/round-1-gate4-mutation.log` (pre-format bytes;
baseline `mutation-baseline-hashes.txt`, core `cccdf91c…`).

**M2 — P11 brute XP split** (`vec![3, 17]` → `vec![7, 7, 3, 3]`, the
plain ≥7/≥3 split regression): the round-1 attempt was INVALID (the
witness died at the then-broken die-cleanup precondition — the
P10/P11 window rewrite landed afterwards). PROVEN round-3 on the fixed
bytes — the witness passed every precondition (summon, `/damage`, death
sound) and panicked AT the mutated XP assert (core.rs:1415), rc=101,
`ent-piglin-mut/logs/round-3-gate4-mutation-m2.log`; baseline
`mutation-baseline-hashes-round3.txt` (core `a8ac1ee7…`, support
`9bb6aa75…`). Post-run: mut copy reverted (diff-verified byte-identical
to the authoring copy); the authoring-copy hashes match the round-3
baseline (re-baselined after the legitimate round-2/3 fixes — P4 rewrite,
P6 redesign, P1/P7/P10/P11 window fixes).

Gate-2 uniformity (round-3, final pre-format bytes): all 11 `sc_`
witnesses panic at the single shared D1 site
(`edge_spawn_support.rs:356`); self-check `ok`; rc=101 preserved
(`scratchpad/entities/logs/round-3-gate2-smolmc.log`).

**Round-5 re-run on the FINAL staged bytes** (gate-1 residuals fixed:
mod placement, P6 anti-vacuity, citations — core `eb75f381…`, support
`005a7fa6…`, baseline `mutation-baseline-hashes-round5.txt`): BOTH
mutations re-applied to a fresh throwaway rsync copy and run together —
M1 panicked at the tick-diff assert (core.rs:648), M2 at the XP assert
(core.rs:1590), 0 passed / 2 failed, rc=101
(`ent-piglin-mut/logs/round-5-gate4-mutation.log`); the copy was
reverted (diff-verified) and its hashes match the round-5 baseline
exactly. Reproduction: `staging/entities/mutate.sh` (self-contained,
exact tokens + file:line embedded).

**Round-6 FINAL re-run via mutate.sh with full stdout capture** (after
the R6 drain fix — final bytes core `1289bcff…`, support `95b6336e…`):
`scratchpad/entities/logs/round-6-gate4-mutation-full.log` contains the
whole pipeline — baseline hash echo → mutated sites (649/1605) → both
assertion-level kills (M1 core.rs:648 tick-diff, M2 core.rs:1603 XP;
0 passed / 2 failed, rc=101) → revert → `shasum -c` OK. The pre-drain
run (core `a2deea16…`) is preserved as
`round-6a-gate4-mutation-full.log`.

## Gate evidence

All logs live in the isolated copy `scratchpad/entities/logs/` (stock
shards: `--ignored --test-threads=1`, `VL_REFERENCE_ROOT=<main-checkout>`,
one stock job at a time per DEBRIEF). Round lineage (breeze-style
iteration is normal):

**Round 1** (pre-fix bytes): gate-2 rc=101 (self-check ok; 11 `sc_`
uniform D1 @ `edge_spawn_support.rs:356`). gate-3 rc=101 — 2 passed /
9 failed, 189.04 s (`round-1-gate3-stock.log`); diagnoses: P1 barter
expectation error (fixed: membership/range, never a fixed draw), P3
NAUSEA oracle gap (excluded with mechanism — `UpdateMobEffect` never
tracker-broadcast to mobs), P4 wrong premise (rewritten as the
create-gate contract; `probe-p4-final.log` GREEN), P6 trigger
(rebuilt: survival form + sealed shell + two phases), P10/P11 death
anchor/window (fixed: first-orb die anchor + 30t cleanup await).

**Round 2** (post P4/P6 redesign, pre-sound-fix): gate-2 rc=101
(`round-2-gate2-smolmc.log` + self-check ok). gate-3 rc=101 — 7 passed
/ 4 failed, 217.34 s (`round-2-gate3-stock.log`): P1 (offhand-empty
window closed at the swing tick → extended +2 / widened to t_drop+2),
P7 (items 2 blocks away OUTSIDE the (1,0,1)-inflated scan box +
sight-hostility confound → items 1 block, player 25 blocks), P10/P11
(lethal `/damage` plays NO server-side hurt sound —
`hurtServer :1331-1343` lethal branch → death-present/hurt-absent
asserted; P10 /kill negative: `LivingEntity.kill :320-322` lingers like
any death → 30t window + name-targeted selector).

**Round 3** (final pre-format bytes — core `a8ac1ee7…`, support
`9bb6aa75…`): gate-2 rc=101 — self-check ok, 11 `sc_` uniform D1 @
`edge_spawn_support.rs:356`, 11 ignored (`round-3-gate2-smolmc.log`).
gate-3 **11 passed / 0 failed, rc=0, 255.48 s**
(`round-3-gate3-stock-final.log`). gate-4 M2 rc=101 at the mutated XP
assert (core.rs:1415; see the mutation section).

**Post-format** (rustfmt 1.99.1 pinned `--edition 2024` — formatting
only; final bytes core `7e4c4083…`, support `4294e334…`, recorded in
`final-hashes-postfmt.txt`): compile clean; gate-2 identical (self-check
ok, 11 uniform D1, rc=101 — `postfmt-gate2.log`); gate-3 FULL shard
re-run on the exact final bytes (`round-4-gate3-stock-postfmt.log`) —
11/11 rc=0, 260.04 s.

**Round 5** (gate-1 ACCEPT_WITH_RESIDUALS fixes F1–F6: mod placement
after melee, P6 PHASE-1 anti-vacuity BlockUpdate, citations, mutate.sh,
P1-band follow-up note; core `eb75f381…`, support `005a7fa6…`, baseline
`mutation-baseline-hashes-round5.txt`): rustfmt re-run (mutation token
lines stable at 649/1592); compile clean but ONE slice warning
(`unused variable: ev` at the P10 /kill await binding — the round-5
"zero warnings" claim was FALSE, corrected by the round-6 audit);
gate-2 rc=101 — self-check ok, 11 uniform D1 @
`edge_spawn_support.rs:356` (`round-5-gate2-smolmc.log`); P6 targeted
stock probe with the new anti-vacuity assertion GREEN rc=0, verified
count 1 (`round-5-p6-probe.log` — settles the tick_bulk(20) sufficiency
question empirically); gate-3 FULL stock shard on the exact final bytes
**11 passed / 0 failed, rc=0, 258.26 s** (`round-5-gate3-stock.log`);
gate-4 M1+M2 re-run on these bytes: both assertion-level kills, rc=101
(mutation section).

**Round 6** (bounded audit residuals R1–R5 + diagnosed residual R6;
final bytes core `1289bcff…`, support `95b6336e…`, baseline
`mutation-baseline-hashes-round7.txt`): R1 `actuallyHurt` → `hurtServer`
attribution (6 sites; `:1331-1343` verified inside `hurtServer :1254`,
`actuallyHurt` is `:2083-2110`); R2 unused `ev` binding dropped (the
binding was shadowed, not load-bearing) → compile ZERO slice warnings
(`round-6-compile.log`; the single crate warning is the pre-existing
`edge_raid_bottle.rs:362`); R3/R4 mutate.sh header hash refresh +
tee'd full-pipeline mutation log; R5
`staging/entities/EDIT_INVENTORY_ROUND5.txt` (every fix-round edit with
before/after + anchors; 62/62 assert-site cross-check against the
gate-1 derivation table, with the P3 pair-ORDER nuance flagged
honestly — pair presence + tick values asserted, stream index order not
separately asserted). gate-2 rc=101 uniform
(`round-6-gate2-smolmc.log`). gate-3 FULL shard **10/11, rc=101,
246.24 s** (`round-6-gate3-stock.log`) — residual: P5 panicked in the
summon helper; the LAST wall block's broadcast admin-chat
`commands.setblock.success` flushed late into the summon reply window
(the harness `setblock` waits on the CONSOLE line only — stock.rs:756-767;
chat is a separate packet stream). R6 fix (slice-local): `b.quiet().await`
after the P5 wall + P6 shell loops (quiet = no client packet for 150 ms,
stock.rs:684-695) — no assertion changed; targeted probe 2/2 GREEN rc=0
(`round-6b-p5p6-probe.log`); gate-2 unchanged (`round-6b-gate2.log`);
gate-4 M1+M2 re-run on the FINAL bytes via mutate.sh with full stdout
capture: baseline `1289bcff…` → mutated sites 649/1605 → both killed
(core.rs:648 / :1603), rc=101 → revert → hash OK
(`round-6-gate4-mutation-full.log`; the pre-drain run is preserved as
`round-6a-gate4-mutation-full.log`).

**Round 7** (FINAL): gate-3 FULL stock shard on the exact final staged
bytes (core `1289bcff…`, support `95b6336e…`): **11 passed / 0 failed,
rc=0, 278.54 s** (`round-7-gate3-stock-final.log`) — the authoritative
stock evidence for the MANIFEST hashes.

## Harness issues and requests

(none — the slice uses only existing chain helpers; the swing-animation
packet arrives undecoded as `Cb::Other` + raw, which the area-local
`swing_events` decoder handles without widening the shared chain.)

## Follow-ups (record-only, deferred — no assertion change made)

- **P1 band looseness** (gate-1 residual, F6): the admire-expiry band
  `[t_eq+117, t_eq+121]` is looser than the source-exact T+120 anchor
  (ttl arithmetic is deterministic: forget at T+120, `Brain.tick :455-460`
  forgets BEFORE behaviors; the ±2 band covers the interact-packet-phase
  vs aiStep-sync anchor ambiguity, trap 4), and the offhand-empty window
  extends +2 past the swing while the source-exact `detectEquipmentUpdates`
  sync is +1. Tightening either would be an ASSERTION change requiring a
  full stock re-run — deferred by the bounded fix round; loose ≠ weakened
  (the band still pins exactly one swing + one drop in the window).
