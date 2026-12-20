# Area: entities — edge_tax_illagers WAVE 3/3 (vindicator / pillager / loot)

Slice `ent-illager-w3`, base main@`b74ad96`. Status: **AWAITING VALIDATION**
(every case). Staging-only authoring; the parent integrates alone.
**U2 UNMASK UPDATE (2026-12-20, copy `/tmp/vl-work/ent-unmask-u2`, base
`a353865`):** R8 + R9a unmasked (BARE_R8 relocation precondition discharged;
outcomes in the coverage matrix + gate evidence below); the pillager rows
stay masked with the corrected mechanism wording.

Files (copy `/tmp/vl-work/ent-illager-w3`):

- `crates/sessions/src/vanilla_likeness/entities/edge_tax_illagers_support.rs`
  (wave-3 section APPENDED at ≥ :1510 — wave-1/2 bytes proven identical via
  `head -1510` cmp vs the wave-2 backup, `WAVES12-OK`)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_monsters_pillager_core.rs`
  (R7a/R7b delivered; R9b/R15/R16 EXCLUDED)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_monsters_vindicator_core.rs`
  (R8 delivered; R14 EXCLUDED)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_illager_loot_core.rs`
  (R9a delivered; R9b EXCLUDED)
- `entities/mod.rs`: 3 append-only `mod` lines (alphabetical anchors verified
  against the CURRENT copy mod.rs — see `MOD_RS_INSERT.txt` in staging).

Source of truth: `unz/net/minecraft/world/entity/monster/illager/
{Pillager,Vindicator,AbstractIllager,Nautilus}.java`, `world/entity/raid/
{Raider,Raid}.java`, `world/entity/ai/goal/RangedCrossbowAttackGoal.java`,
`world/item/CrossbowItem.java`, `world/entity/ai/targeting/
NearestAttackableTargetGoal.java`, `world/entity/animal/cow/AbstractCow.java`,
`world/entity/{LivingEntity,Mob}.java`, `world/level/gamerules/GameRules.java`,
`server/commands/GameRuleCommand.java`, `unz/data/minecraft/loot_table/
entities/{pillager,vindicator}.json`. Every number re-derived from source
2026-12-19 (scout-map facts treated as leads only).

## Wire / constant inventory (support WAVE-3 header = full derivation)

| item | value | derivation |
|---|---|---|
| charging-crossbow byte | idx **17** | Pillager `defineSynchedData` (IS_CHARGING_CROSSBOW) after Raider 16 chain; `Monster.java:135-144` projectile path |
| using-item flag | idx **8** bit 0 | `LivingEntity.java:3749` startUsingItem |
| charge duration | **25** ticks | `CrossbowItem.getChargeDuration:240-244` floor(1.25·20), unenchanted stack |
| LOADING_START / MIDDLE / END | T0+**6** / T0+**14** / T0+**25** | thresholds 0.2/0.5 on the LAGGED onUseTick elapsed ((k−1)/25 at T0+k — probe-pinned D2); END rides the release tick (`CrossbowItem.java:226-230`) |
| sound kind | POSITIONAL `Cb::Sound` | `playSound((Entity) null, x,y,z)` — attribution = name + window (D1) |
| interval law | fall−rise == **25** ±1 sync sentinel | the 1/300 spawn enchant grants PIERCING 1 (`VanillaEnchantmentProviders.java:27`) — it does NOT shorten the charge (QUICK_CHARGE is raid-provider-only :28-29; no `modifyCrossbowChargeTime` override); the ≤5 retry is dead-code insurance (F2/D3) |
| shot window | arrow AddEntity + CROSSBOW_SHOOT pitch 1.0 in [T0+**46**, T0+**65**] | 26+d, d=attackDelay ∈ [20,39] (`RangedCrossbowAttackGoal.java:124`) |
| re-charge law | T0′ = **S+1** EXACTLY | the goal keeps running (`RangedCrossbowAttackGoal.java:46-49`; D4) |
| Johnny flag | NBT tag **`Johnny:1b`** (canonical) | `Vindicator.java:52` TAG_JOHNNY + `:112-115` readAdditionalSaveData; the setCustomName heuristic `:143-148` does NOT fire on the NBT-summon path (Q1 resolution, D7) |
| Johnny target set | ANY attackable LivingEntity | `Vindicator.VindicatorJohnnyAttackGoal:209-227` (NearestAttackableTargetGoal<LivingEntity>, priority 4, canUse = isJohnny && super) vs bare targets player/villager/iron_golem (`:72-75`) |
| vindicator loot | emerald (NO bottle pool) | `vindicator.json` loot table; captain bottle pool is pillager-only (R9b exclusion) |
| mob_griefing | defaults **TRUE** | `GameRules.java:56`; `/gamerule` no-op throws `commands.gamerule.not_set` (`GameRuleCommand.java:17-19/:38-40`), success key `commands.gamerule.set` (`:58`) — D8 |

## Coverage matrix (rows → tests)

Map rows R7–R9, R14–R16 of the wave-3 scout memo. Registration: **11 tests =
4 sc_ + 4 ignored stock_ + 3 self-checks** (wave1/wave3/ravager self-checks in
`edge_tax_illagers_support`). Mask: `require_illager_surface` (ENT-edge_illager-01)
reused from wave-1/2 — **U2 (2026-12-20): the mask is RETIRED for R8/R9a
(vindicator IS rostered, mobs.rs :72/:187; the mask text was corrected to
mask ONLY the still-absent illusioner/vex/ravager/pillager kinds); the
pillager rows R7a/R7b STAY masked** (pillager still absent).

| row | test (sc_/stock_) | status | expectation core |
|---|---|---|---|
| R7a charge chain | `pillager_crossbow_charge_chain_exact_offsets` | DELIVERED (probe-mgrn5mpc; shard-jgdvprwx) | idx-17 rise/fall interval==25±1; START/MIDDLE/END at T0+6/+14/+25; shot window; re-charge S+1; idx-8 bit 0 |
| R7b charge interrupt | `pillager_charge_interrupt_target_lost_reset` | DELIVERED (probe-bs3hnvk_; shard-jgdvprwx) | op tp beyond FOLLOW_RANGE 32.0 → idx-17 fall within [F, F+4]; NO LOADING_END in [F, F+25] |
| R8 Johnny differential | `vindicator_johnny_cow_differential` | DELIVERED (probe-juuvec69; shard-oawtbnaq); **U2 UNMASKED 2026-12-20** | cow DamageEvent cause==Johnny vindicator ≥1; ZERO from the bare vindicator in the same window (disjunctive pair). **Re-audit F1 DISCHARGED (U2):** BARE_R8 RELOCATED [10.5,64,-9.5] → [10.5,64,2.5] — 8.0 from the cow, INSIDE FOLLOW_RANGE 12.0 (Vindicator.java:94), so the bare-silence negative is now mutation-sensitive (a target-set-widening mutant CAN fire); geometry-constant change ONLY, assertions byte-identical; op stays 33.0 from BARE_R8 (> 12.0, bystander retained); stock witness re-run GREEN on the relocated bytes (U2 gate-3, test-tcfex4l2, 29.60s). SmolMC side: defect RED — the Johnny positive never lands (no vindicator attack AI in replication; 300-tick timeout; U2 gate-2 test-0dgonibw). Shipped expectation source-correct; M6/probe mutation-nwv3kvjn proved the Johnny positive. |
| R9a emerald kill source | `vindicator_loot_emerald_kill_source` | DELIVERED (probe-jrn5_ij9; shard-qvh8w09c); **U2 UNMASKED 2026-12-20** | emerald drop + kill-source attribution on the vindicator kill. SmolMC side: defect RED at the kill driver — `/damage <uuid> 100 minecraft:generic by <op>` replies `argument.entity.notfound.entity` instead of `commands.damage.success` (edge_drops_support.rs:193; U2 gate-2 test-a7j1dmty); the emerald law never executes. Class MISSING; contract carried by the stock witness (U2 gate-3 test-n_6sa7i1 GREEN). |
| R9b captain bottle | — | EXCLUDED | see exclusion note below |
| R14 raid door-break | — | EXCLUDED | see exclusion note below |
| R15 raid-loss celebration | — | EXCLUDED | see exclusion note below |
| R16 HoldGround shout | — | EXCLUDED | see exclusion note below |

## Exclusions (mechanism-worded; NOT weakenings)

### R9b — captain ominous bottle (pillager loot)

Stock witness (probe-2rub3pn5) killed the wave-1 captain pillager via
`/damage … by SpawnOp` and observed the ominous-banner head drop (item 1417)
+ 2 XP orbs but NO `ominous_bottle` ItemEntity. Traced mechanism:
`pillager.json`'s bottle pool is gated by `type_specific/raider
{is_captain:true}` → `RaiderPredicate.test` requires
`raider.hasRaid() == hasRaid(default false) && raider.isCaptain() == true`
(`RaiderPredicate.java:20-23`). `Raider.die` clears `currentRaid`
(`removeFromRaid` → `setCurrentRaid(null)`, `Raid.java:677`) and calls
`removeLeader` BEFORE `super.die()` evaluates the loot (`Raider.java:131-146`
→ `LivingEntity.java:1607/1652-1653`, where loot is gated by
`shouldDropLoot`/`dropFromLootTable` while equipment/XP drop
unconditionally). **RESOLVED AT RE-AUDIT (gate-1 reviewer, source)**: the
pool condition in `pillager.json:9-11` OMITS `has_raid` → the Codec default
is FALSE (`RaiderPredicate.java:14`) → the shipped condition is
**CAPTAIN_WITHOUT_RAID** (`RaiderPredicate.java:16`; datagen
`VanillaEntityLoot.java:110`); `matches` requires
`hasRaid()==false && isCaptain()==true` (:23). A captain killed **in** a
raid: `hasRaid()` also consults `getRaidAt(pos)` (`Raider.java:175`) →
still true mid-raid → the predicate FAILS → **no bottle is exactly
vanilla behavior** (stock-is-the-contract; the original "exactly one
bottle" expectation was source-wrong for a raid-scene kill). The bottle
law is NOT asserted; a behavior row remains authorable in a
**patrol-captain (no-raid)** fixture — future work, out of wave-3 scope.
(Wave-1 vindicator
count is an RNG bonus — `Raid.java:797-830` — so the captain KIND is drawn
per raid; vindicator.json has NO bottle pool.)

### R14 — vindicator raid door-break

Stock witness (probe-9w1flh_y; HARD difficulty + mob_griefing forced true via
a false→true transition per D8) ran the omen raid and waited 500 ticks for
the door at DOOR_POS=[5,64,3] to become air; the window shows the raiders
(ids 3-6) wandering/chasing but NEVER converging on or colliding with the
door cell — no sustained destroyBlockProgress. Mechanism:
`VindicatorBreakDoorGoal` requires horizontal COLLISION with the door
(`DoorInteractGoal.canUse:54-83`) AND canUse (hasActiveRaid &&
`random.nextInt(reducedTickDelay(10)=5)==0` && MOB_GRIEFING && difficulty &&
!isOpen — `Vindicator.java:181-207` / `BreakDoorGoal.java:34-37`); raider
pathing pursues op/villager targets rather than routing through the fixed
door cell — compounded by the RNG wave-1 vindicator count (`Raid.java:797-830`),
the per-tick nextInt(5) gate, and the 240-entity-tick breakTime. A
door-PLACEMENT fixture problem, not a law problem. The break law (240 entity
ticks + NO drop, `removeBlock(pos,false)`, `BreakDoorGoal.java:30-32/:74-78`)
is traced (D9) but NOT asserted. Excluded pending a door-placement fixture
that routes raiders through the door.

### R15 — pillager raid-loss celebration

Stock witness (probe-lbtbbs14) never reached the raid LOSS/celebration state
within 620 ticks — idx-16 (IS_CELEBRATING) NEVER flipped and the
PILLAGER_CELEBRATE sound never fired. The raid-loss → celebration flow
(kill villager + tp op outside FOLLOW_RANGE 32.0 + destroy bed HEAD → Raid
LOSS → RaiderCelebration idx-16 + sound) is a multi-step fixture
coordination that did not fire (the first probe also had a villager-
AddEntity search bug — `events_since(mark)` missed the setup-time spawn,
fixed to `events_since(0)`, D11 — and the SECOND layer, the celebration
state itself, stayed red). Compounding (re-audit F3 — corrected model):
RaiderCelebration has NO `requiresUpdateEveryTick` override →
`adjustedTickDelay(100)=50` (`Goal.java:48-54`) → the sound is a 1/50
draw PER EXECUTED celebration tick → P(zero over the 600-tick stretch) ≈
(49/50)^300 ≈ 0.002 (parity-gated) — near-guaranteed ONCE LOSS IS
REACHABLE, so the exclusion stands on the LOSS-REACHABILITY ground alone
(the earlier "(49/50)^12 ≈ 0.79" formula misderived the executed-tick
count). Neither the
celebration idx-16 law nor the celebrate-sound law is asserted; both traced
in the D-ledger. Fixture-flow + flaky-assertion problem, not a law problem.

### R16 — pillager HoldGroundAttackGoal shout

Stock witness NOT reproducible across runs: probe-r46xkgnw GREEN; full shard
shard-2dvyovol RED (shouter flipped at t24, companion idx-15 bit 2 ABSENT
from [24,30] and the whole observable window through ~t58); diagnostic
test-c_qro281 RED at the SHOUTER (no idx-15 flip within 400 ticks —
a DIFFERENT failure layer). Three runs, three outcomes ⇒ RNG-phase-unstable
trigger chain. Mechanism: the chain's first link is target acquisition —
`NearestAttackableTargetGoal.canUse` gates on `mob.getRandom().nextInt
(reducedTickDelay(10)=5) != 0` (`NearestAttackableTargetGoal.java:38/:45`;
`Goal.java:52-53` — re-audit F4: =5, not 10;
`Pillager.java:81` registers the villager goal mustSee=false, follow range
32) — and the HoldGround chain then depends on the shouter's goal-start
broadcast (`Raider.java:560-573`) landing on the companion's goal-evaluation
parity (`Raider.java:601-617` within-radius branch). The acquisition cadence
vs the goal-evaluation cadence is NOT deterministically bounded from source
within budget (**[H]**: the 400-tick shouter failure exceeds the 1/10-roll-
per-tick bound by ~1e17, so the evaluation cadence itself must be gated
somewhere in GoalSelector/serverAiStep — unresolved). No fixture-side
deterministic trigger exists without a scene redesign (HurtByTargetGoal
damage needs a non-player attacker — the HoldGround canUse
lastHurtByMob-is-PLAYER gate, `Raider.java:553-558`). The shout-broadcast
law (bbox inflate(8,8,8) + hostileRadiusSqr 100.0 + idx-15 bit 2 SYNCHED,
`Mob.java:1448-1449`) is traced (D10) but NOT asserted. Excluded pending a
deterministic trigger.

## Q1 resolution — the Johnny canonical tag (D7)

The `CustomName:'"Johnny"'` → isJohnny heuristic (`Vindicator.java:143-148`
setCustomName) does NOT fire through the harness NBT summon (probe-lcs90oei
red — the Johnny vindicator stayed idle). The CANONICAL `Johnny:1b` tag
(`:52` TAG_JOHNNY + `:112-115` readAdditionalSaveData `getBooleanOr
("Johnny", false)`, which the NBT path DOES run) is the correct precondition
(probe-juuvec69 green after the tag swap). Mutation M6 (`Johnny:1b`→`Johnny:0b`)
kills the witness with "the Johnny vindicator hits the cow` not observed".

## D8 — gamerule not_set discovery

`/gamerule <rule> <value>` throws `commands.gamerule.not_set[rule, value]`
on a NO-OP (`GameRuleCommand.java:17-19/:38-40` — get==value); the success
key is `commands.gamerule.set` (`:58`) — there is NO
`commands.gamerule.success`. `mob_griefing` DEFAULTS TRUE (`GameRules.java:
56`), so forcing it true needs a false→true transition (both replies `set`).

## D-ledger (probe-pinned empirical laws)

- **D1.** Crossbow charge sounds are POSITIONAL `Cb::Sound` (`playSound
  ((Entity) null, x,y,z)` — `CrossbowItem.java:212-230`), never SoundEntity;
  attribution = sound NAME + window (single-pillager scene).
- **D2.** Measured offsets (probe-5g9afe6k full window, run-stable): idx-17
  rise + idx-8 bit0 same tick (T0); LOADING_START T0+6, MIDDLE T0+14,
  END+fall T0+25 (sound source 5 = mob sound source). The onUseTick elapsed
  counter LAGS the idx-17 rise row by 1 (percent = (k−1)/25 at T0+k); the
  exact micro-ordering of the lag is [H] — the offsets are the law. (The
  memo's END pitch range "(1.2,2.2]" was an arithmetic slip; actual
  1/(r·0.5+1)+0.2 ∈ (0.867, 1.2].)
- **D3.** interval == 25 (plain crossbow floor(1.25·20)); the 1/300 spawn
  enchant grants **PIERCING 1** (`VanillaEnchantmentProviders.java:27`) —
  it does NOT shorten the charge time (QUICK_CHARGE appears only in raid
  providers :28-29; `modifyCrossbowChargeTime` has no override in this
  tree, `Enchantment.java:311` default). The bounded retry comparing the
  observed interval against 25 (|obs−25|>1 → re-summon) is therefore
  dead-code insurance, not a quick-charge hazard (re-audit F2).
- **D4.** Re-charge = shot_tick + 1 EXACTLY (the goal keeps running —
  `RangedCrossbowAttackGoal.java:46-49`); derived cycle-from-T0 = 27+d ∈
  [47,66].
- **D5.** `/damage … by <attacker>` must name the FIXTURE FAMILY's op (the
  raid family connects as SpawnOp, `edge_spawn_support.rs:43`), not the
  scene-local op name; wrong name → `argument.entity.notfound.entity`.
- **D6.** RemoveEntities lags the death sync: the death DATA row
  `(6, Pose(7)=DEAD), (9, Float(0.0))` can precede the removal by >6 ticks;
  AWAIT the removal (bounded), then settle.
- **D7.** Johnny canonical tag (above).
- **D8.** gamerule not_set/set (above).
- **D9.** The R14 door-break law is traced (240 entity ticks + NO drop,
  `removeBlock(pos,false)`, `BreakDoorGoal.java:30-32/:74-78`) but NOT
  asserted — fixture-geometry exclusion.
- **D10.** The R16 trigger chain is RNG-phase-unstable (acquisition 1/10-roll
  per evaluation + goal-evaluation parity; the evaluation cadence gate is
  [H]); the shout law is traced but NOT asserted — unstable-trigger exclusion.
- **D11.** Fixture villager AddEntity fires during `village()` SETUP — before
  any raid `mark`; searches for setup-spawned entities must span
  `events_since(0)`, not the post-mark window.

## Gate evidence (rev b74ad96, native runners, logs in `.agent-state/agent/runs/`)

- gate-1 compile+rustfmt: GREEN (0 errors / 0 warnings in the 4 files;
  rustfmt 1.99.1; wave-1/2 bytes identical via `head -1510` cmp).
- gate-3 FULL stock shard (threads=1): pillager 2/2 (shard-jgdvprwx),
  vindicator 1/1 (shard-oawtbnaq), loot 1/1 (shard-qvh8w09c) — ALL GREEN.
- gate-2 smolmc: 4 sc_ UNIFORM mask reds at `edge_tax_illagers_support.rs:555`
  (ENT-edge_illager-01), 3 self-checks ok, 4 stock_ ignored (shard-qg2jgu24).
- gate-4 mutations: **6/6 KILLED** (each: baseline target+control pass →
  mutant target fails with the matched assertion → mutant control passes →
  source restored; zero anchor rejections):
  | # | mutation (before → after) | target | matched assertion | run |
  |---|---|---|---|---|
  | M1 | `CHARGE_SOUND_START_OFFSET: u64 = 6` → `= 7` | R7a stock | `item.crossbow.loading_start at EXACTLY T0+7` | mutation-67tbqcrt |
  | M2 | `CHARGE_SOUND_MIDDLE_OFFSET: u64 = 14` → `= 15` | R7a stock | `item.crossbow.loading_middle at EXACTLY T0+15` | mutation-t4ymzaoe |
  | M3 | `CHARGE_SOUND_END_OFFSET: u64 = 25` → `= 26` | R7a stock | `the LOADING_END at EXACTLY T0+26` | mutation-8_ad7nnw |
  | M4 | `shot_tick + 1,` → `shot_tick + 2,` | R7a stock | `the re-charge must start on the tick AFTER the shot` | mutation-z18ow225 |
  | M5 | `IDX_CHARGING_CROSSBOW: u8 = 17` → `= 16` | R7a stock | "the idx-17 rise` not observed" | mutation-7dt0_a_d |
  | M6 | `{PersistenceRequired:1b,Johnny:1b}` → `Johnny:0b` | R8 stock | "the Johnny vindicator hits the cow` not observed" | mutation-nwv3kvjn |
  Controls (mutation-invariant, all pass baseline+mutant):
  `stock_vindicator_loot_emerald_kill_source` (R9a).

## U2 unmask gate evidence (rev a353865, copy ent-unmask-u2, 2026-12-20)

- gate-1: compile GREEN (rustc 1.99.1 pinned); rustfmt --edition 2024 --check
  CLEAN 4/4 files (toolchain rustfmt 1.10.0-stable 58cf8f9c35).
- BARE_R8 relocation: [10.5,64.0,-9.5] → [10.5,64.0,2.5]; geometry proof in
  the R8 row + vindicator_core scene-cell doc (8.0 < FOLLOW_RANGE 12.0; op
  33.0 > 12.0; Johnny nearest-target unchanged — cow 5.0). Mutation
  sensitivity of the bare-silence leg RESTORED (no gate-4 round by task
  design; M6 already proved the Johnny positive).
- gate-3 stock-first (threads=1, exact names, `1 passed` only): R8
  test-tcfex4l2 GREEN 29.60s ON THE RELOCATED BYTES; R9a test-n_6sa7i1
  GREEN 15.37s. Logs: `.agent-state/agent/runs/unmask-u2-gates/witnesses/`.
- gate-2 smolmc on FINAL bytes: R8 defect RED (Johnny positive never lands —
  no vindicator attack AI; test-0dgonibw); R9a defect RED at the kill driver
  (`/damage <uuid> … by` → `argument.entity.notfound.entity`;
  test-a7j1dmty — prediction of vacuous-green was OVERTURNED by this run;
  the red stays, contract carried). Self-checks 3/3 GREEN (shard-h2dpfdg9);
  EV7 mask spot-check: corrected mask text fires (test-9a555kjl).
- Flips by name: no pass→fail (both rows were mask-reds at baseline).

## Defects ledger (deviations — NEVER asserted as vanilla law)

- Vindicator MAX_HEALTH deviation: SmolMC 20.0 vs vanilla 24.0
  (`Vindicator.createAttributes` ADDS MAX_HEALTH 24.0) — candidate DEFECT,
  recorded, never asserted (out of wave-3 test scope).
- **U2-VIND-AI (MISSING candidate)**: vindicator attack/Johnny AI absent —
  `Vindicator.java:209-227` (Johnny target-selection goal) and the melee
  attack goal are not simulated (vindicator IS rostered, mobs.rs :72/:187,
  but no goal AI). R8's Johnny positive never lands within 300 ticks
  (edge_breed_support.rs:220). Evidence: shard-qsp82yhc (reproduces
  test-0dgonibw). Contract carried by the stock witness test-tcfex4l2
  GREEN on the relocated BARE_R8 bytes; the red stays.
- **U2-DAMAGE-UUID-BY (MISSING candidate)**: the `/damage <uuid> <amount>
  <type> by <player>` kill driver is rejected — SmolMC replies
  `argument.entity.notfound.entity` for the UUID-by form; R9a's emerald
  kill-source law never executes (failure site edge_drops_support.rs:193).
  Evidence: shard-ucaz8t81 (reproduces test-a7j1dmty). Contract carried by
  the stock witness test-n_6sa7i1 GREEN; the red stays.

## Not yet covered / open [H]

- R9b exact bottle-suppressing branch (hasRaid vs isCaptain vs die-ordering).
- R14 door-collision pathing fixture (route raiders through the door cell).
- R15 raid-LOSS state reachability + the flaky celebrate-sound assertion.
- R16 goal-evaluation cadence gate in GoalSelector/serverAiStep ([H]).
- XP drop numbers ([H2] deferred, wave-1 carry-over), client branches (arm
  poses, use animation, celebration jump), raid lifecycle/banner/leader/omen/
  bossbar (edge_raid_* owned), axe damage numbers (combat area), Johnny save
  round-trip (no test-side save-edit command), R14 negatives (no-raid /
  EASY-PEACEFUL / mob_griefing-off — each doubles the fixture cost).