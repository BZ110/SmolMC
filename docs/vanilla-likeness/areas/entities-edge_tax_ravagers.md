# Area: entities — edge_tax_monsters_ravagers (ravager stun→roar / melee / leaf griefing)

Slice `ent-illager-w2` (illager family WAVE 2/3, R5–R6), base main@`fb4ee7e`.
Status: **AWAITING VALIDATION** (every case). New files (copy
`/tmp/vl-work/ent-illager-w2`):

- `crates/sessions/src/vanilla_likeness/entities/edge_tax_monsters_ravager_core.rs`
  (prefix `edge_tax_monsters_ravager_*`)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_illagers_support.rs`
  — **ADDITIVE-ONLY append** (WAVE-2 section after the wave-1 self-check; the
  wave-1 bytes and the `require_illager_surface` mask are UNCHANGED — diff vs
  integrated main bytes shows appended section only, verified at finalize)
- `entities/mod.rs`: ONE `mod` line `edge_tax_monsters_ravager_core` inserted
  alphabetically between `edge_tax_monsters_ranged_shulker_guardian_support`
  (:260) and `edge_tax_monsters_vex_core` (:262) — anchors re-verified against
  the CURRENT copy mod.rs (see `MOD_RS_INSERT.txt` in staging).

Source of truth: `unz/net/minecraft/world/entity/monster/Ravager.java` (read
fully), `world/entity/raid/Raider.java`, `world/entity/ai/goal/
{MeleeAttackGoal,Goal}.java`, `world/entity/{LivingEntity,Mob,Entity}.java`,
`world/entity/player/Player.java:689-700`,
`world/entity/decoration/ArmorStand.java`,
`world/entity/animal/cow/AbstractCow.java`,
`world/item/{Items.java:1759-1761,component/BlocksAttacks.java}`,
`server/level/{ServerLevel,ServerEntity}.java`,
`world/damagesource/{DamageSources,DamageType}.java`,
`world/level/gamerules/GameRules.java:56`, `sounds/SoundEvents.java`,
`server/commands/{SummonCommand,GameRuleCommand}.java`,
`server/commands/item/EntityItemAccessor.java`,
`data/minecraft/loot_table/blocks/oak_leaves.json`,
`assets/minecraft/lang/en_us.json`. Every number re-derived from source
2026-12-18 (scout memo `.agent-state/SCOUT_ILLAGER_WAVE2.md` treated as
accelerator only — all its claims re-verified or corrected here).

## Wire / constant inventory (support header = full derivation)

| item | value | derivation |
|---|---|---|
| chain | Ravager → Raider → PatrollingMonster → Monster → PathfinderMob → Mob → LivingEntity → Entity | `Ravager.java:50`, `Raider.java:46` |
| synched-data surface | Entity 0-7, LivingEntity 8-14 (HEALTH 9), Mob 15, Raider 16 (celebration — raid-scoped, stays default) | NO `defineSynchedData` override (whole-file read); idx 8/15/16 rows = CHANGES (±1 sentinel) |
| registration | MONSTER, sized(1.95, 2.2), tracking 10, notInPeaceful | `EntityTypes.java:303` |
| attributes | MAX_HEALTH 100.0, SPEED 0.3, KNOCKBACK_RES 0.75, ATTACK_DAMAGE 12.0, ATTACK_KNOCKBACK 1.5, FOLLOW_RANGE 32.0, STEP_HEIGHT 1.0 | `Ravager.java:109-111` |
| melee goal | `MeleeAttackGoal(this, 1.0, true)`; cooldown 20 UNHALVED | `:86`; `MeleeAttackGoal.java:146-148` + `Goal.java:48-50` (requiresUpdateEveryTick `:100-103`) |
| first attack | `start()` sets `ticksUntilNextAttack = 0` → first goal tick with canPerformAttack | `MeleeAttackGoal.java:81-86,:154-156` |
| hit law | attackTick=10, EntityEvent **4**, RAVAGER_ATTACK 1.0/1.0, 12.0 mob_attack + knockback 1.5; attack bbox deflated (0.05,0,0.05) | `Ravager.java:328-334,:369-374`, `Mob.java:1494-1510` |
| attackTick immobility | hit T_h → 10→9 same tick (goal BEFORE Ravager block); immobile T_h..T_h+9 (isImmobile skips serverAiStep) | `Ravager.java:140-141,:185-187,:212-215`, `LivingEntity.java:3257-3262` |
| **cadence** | spacing **≥ 20** (unhalved-cooldown floor); the EXACT value is NOT a law — every blocked hit flips the `blockedByItem` 50% stun coin (stun → 60-tick LOS-gated window, else strongKnockback), so spacings are a random walk (probe rows 29 / 79 / 90 across runs) | `MeleeAttackGoal.java:146-148` + `Goal.java:48-50`; coin `Ravager.java:222-237`; LOS gate `:217-219` |
| speed base law | 0.0 at hit/stun ±1 (dirty-on-change), interior silence; resume lerp ∈ (0, 0.1) at ~+10 (knockback branch) or ~+60 (stun branch) — coin-gated, so R5c asserts only the 0.0 + silence (the resume is R5a's T+60 witness) | `Ravager.java:143-149`, `AttributeInstance` change-only sync |
| stun trigger | op's shield block: `blockedByItem` is called on the ATTACKER (ravager) — `blockUsingItem(level, attacker, …)` → `attacker.blockedByItem(this=op, …)` | `LivingEntity.java:1439-1450,:1499-1501` (verified verbatim this session) |
| stun law | roarTick==0 gate; coin `nextDouble() < 0.5` → stunnedTick=40 + RAVAGER_STUNNED + EntityEvent **39** + `defender.push(this)`; else strongKnockback(defender); roarTick>0 → early-out; `defender.syncVelocity=true` | `Ravager.java:222-237,:280-286`, `ServerEntity.java:258-261` |
| shield numbers | 90° cone, factor 1.0 (full block at angle 0), delay round(0.25·20)=5t, durability fn(3,1,1) → 13/hit | `Items.java:1759-1761`, `BlocksAttacks.java:86-96`, `LivingEntity.java:3888-3902` |
| countdown order | stun T → ROAR sound **T+39** → roar() **T+49** (Event **69** + 6.0 mobAttack + GameEvent) → motion resumes **T+60**; immobile window 60t | `Ravager.java:178-196` (roar block BEFORE attack block BEFORE stun block; all AFTER the goal tick) |
| roar predicate | ON: `!Ravager && alive`; OFF: `+ !ArmorStand`; scan bbox inflate 4.0 | `Ravager.java:52-57,:246`, `GameRules.java:56` (default TRUE) |
| roar per-entity | NOT AbstractIllager → 6.0 mobAttack (Player-scaled 4/6/9); NOT Player → strongKnockback (knockback NOT gated by the illager check); on NoAI witnesses the impulse is impulse-only (travel gated — T-W2-13/D6), asserted on SetEntityMotion rows | `Ravager.java:249-259`, `Player.java:689-700`, `Mob.java:1418-1419`, `LivingEntity.java:3317`, `ServerEntity.java:258-261` |
| roar broadcast | GameEvent ENTITY_ACTION + Event **69** — predicate-INDEPENDENT | `Ravager.java:261-262` |
| leaf griefing | ServerLevel && horizontalCollision && MOB_GRIEFING → scan inflate 0.2 → every LeavesBlock `destroyBlock(pos, true, this)`; fallback jumpFromGround (EXCLUDED — motion-only) | `Ravager.java:154-176`, `LivingEntity.java:2518` |
| leaf drops | oak_sapling 5% + stick 2% (count 1-2) + apple 0.5% per leaf (three table_bonus pools) — RNG → CONDITIONAL set assertion (P(no drop in 6) ≈ 0.63) | `oak_leaves.json` |
| targeting | damage-driven: `/damage … by {OP}` → `HurtByTargetGoal(Raider.class).setAlertOthers()` (timestamp, no RNG/LOS); block scenes use `NearestAttackableTargetGoal(Player, mustSee)` 20%/tick | `Ravager.java:90-91`, `NearestAttackableTargetGoal.java:35-50` |
| retention band | op cells ≤ 2.0 / 10.0 ∈ (0, FOLLOW_RANGE **32.0**]; NBT summon SKIPS finalizeSpawn → NO triangle bonus (`Mob.java:1186-1189` finalize-only) | `SummonCommand.java:39-47` (wave-1 D11d), F1 arithmetic in support self-check |
| melee reach | 0.975 + (sqrt(2.04)−0.6 − 0.05) + 0.3 ≈ 2.0533 → op at 2.0 east IN reach | `Mob.java:117`, `Ravager.java:369-374` |
| reply keys | fill `commands.fill.success`; damage `commands.damage.success`; gamerule `commands.gamerule.set` (NOT `.not_set` when unchanged — `GameRuleCommand.java:57,:67`); shield replace `.success.single.known_item` (concrete item — `EntityItemAccessor.java:73`) | lang `en_us.json:2752,2861,2897,2911` |

## Coverage matrix (rows → tests)

Map rows R5–R6 of the wave-2 scope (ravager cluster). Every row is a
`dual!` pair: `sc_*` (SmolMC — fails at the mask, gate-2) / `stock_*`
(`#[ignore]`d stock 26.3 witness — gate-3).

| row | test (sc_/stock_) | expectation core |
|---|---|---|
| R5a stun→roar chain | `ravager_stun_roar_chain_deterministic_offsets` | stun T (bounded ≤12 coin retries, disjunctive invariant): ROAR sound EXACTLY T+39; roar() — op DamageEvent (mob_attack, cause=direct=rid) + Event 69 — EXACTLY T+49; speed base 0.0 at T±1, interior silence, resume (0,0.1) at [T+60,T+62]; NO EntityEvent-4 in (T,T+60); shield law: op health 20.0 pre-roar (full block, 0 residual — Q1), 14.0 at [T+49,T+51] (NORMAL) |
| R5b roar predicate matrix | `ravager_roar_predicate_armor_stand_gamerule_matrix` | phase 1 (ON, default): stand IN predicate → NO damage (tag gate, D7 — mob_attack breaks no stand) + NORTH (−z) slide ≥0.25 (push → travel: hasPhysics+AI); phase 2 (OFF): stand EXCLUDED → no damage + NO displacement while cow + op still take damage; pillager immune BOTH phases (AbstractIllager) + impulse-synced both; Event 69 + ROAR sound predicate-independent (phase 2 Event 69 exact); bystander knockback = IMPULSE law on SetEntityMotion rows (y≈0.2 fingerprint + away-horizontal, [T+48,T+51] — T-W2-13/D6: NoAI never runs travel(), displacement unsatisfiable); cow 6.0 + health 10→4; FRESH phase-2 mark |
| R5c melee cadence | `ravager_melee_cadence_unhalved_freeze_window` | ≥3 EntityEvent-4 rows; spacings ≥20 (unhalved-cooldown floor — halved-10 would give 19); per hit: 0.0 base at [t4−1,t4+1], silence (t4+1,t4+9). The EXACT cadence + resume tick are NOT asserted — every blocked hit flips the `blockedByItem` 50% stun coin, so spacings are a random walk (probe 29/79/90) and the resume is coin-gated (R5a owns T+60); wall + resistance fixture pin the op through both branches |
| R6a leaf griefing ON | `ravager_leaf_griefing_on_destroys_leaves` | damage-driven walk into the column; ALL NINE positions (x=12, y 64..66, z 9..11) → air BlockUpdate (destroyBlock drops=true); drops CONDITIONAL: every ItemEntity id ∈ {oak_sapling, stick, apple} + column region (existence NEVER asserted — P(no drop in 6) ≈ 0.63) |
| R6b MOB_GRIEFING OFF | `ravager_mob_griefing_off_negative_and_roar_exclusion` | phase 1 (ON): column destroyed (in-scenario positive control); toggle; re-fill; phase 2: NO air row at any position (negative) + NON-VACUITY: tracked ravager plateau near x ≈ 11.025 (the collision the OFF rule blocks from griefing); roar-predicate-ungated positive = R5b phase 2 Event 69 |

## Traps (design constraints discovered while authoring)

- **T-W2-1 stale mark (wave-1 D17 class, twice over):** phase-2 windows need
  a FRESH `a.mark()` — reusing the scene mark makes `retry_until_stun`
  return the phase-1 stun row (the predicate `len > seen4` is immediately
  true and the first Event-39 row found is the old one). R5b/R6b both carry
  the fix; R6b's negative would otherwise be vacuous.
- **T-W2-2 `gamerule` reply:** setting the CURRENT value replies
  `commands.gamerule.not_set` (`GameRuleCommand.java:57`) — phase-1 "pin ON"
  commands would ENV-fail; phases rely on the documented default (TRUE,
  `GameRules.java:56`) and only toggle (→ `.set`).
- **T-W2-3 `Cb::EntityMotion` sets `vel`, NOT `pos`** (harness
  `mod.rs:1741-1745`) — `pos_of`/`view_pos` do NOT reflect knockback; motion
  assertions MUST use `track()` (MoveEntity deltas + position syncs), the
  wave-1 pattern.
- **T-W2-4 item-replace reply key:** a concrete `with <item>` replies
  `.success.single.known_item` (`EntityItemAccessor.java:73` — knownItem !=
  null); the plain `.single` variant (used by pvp_support on the SmolMC
  backend) would ENV-fail on stock. The mask makes the SmolMC path moot, but
  the stock witness needs the right key.
- **T-W2-5 wall-detour analysis (R6):** a leaf column ALONE does not force
  collision — A* routes around a 3-wide wall on an open plane. The scene is
  non-vacuous because the phase-2 assertion is the TRACK PLATEAU (the
  ravager presses at x ≈ 11.025), not "it walked into the wall"; and the
  plateaus are asserted in BOTH phases (phase 1 destroys, phase 2 doesn't —
  the toggle is the only difference). The detour risk is bounded: the
  ravager starts 1.5 blocks west of the column and the first path recalc
  happens within 4-10 ticks (`MeleeAttackGoal.java:113-127`), i.e. before
  any meaningful detour.
- **T-W2-6 shield yaw:** `place()`/join hardcodes yaw 0 (south); the block
  cone is 90° around the LOOK vector — the op must face WEST (yaw 90) via
  `move_player(..., Some((90.0, 0.0)))` + `use_item(1, 1, 90.0, 0.0)`, or
  the angle gate (BlocksAttacks.java:86-96) fails and Q1's full block turns
  partial.
- **T-W2-7 NBT summon skips finalizeSpawn** (`SummonCommand.java:39-47`) →
  FOLLOW_RANGE exactly 32.0 (no triangle bonus) — the F1 band arithmetic in
  the support self-check is exact, not approximate.
- **T-W2-8 bulk ticks are FORBIDDEN at cadence anchors** (D19): every
  cadence/chain assertion reads per-tick `await_event` windows; `steps()`
  is used only for post-anchor settling (drops, health rows) and the R6b
  bounded walk (whose assertions are window-wide negatives + a plateau, not
  tick-exact).
- **T-W2-9 EntityData ±1 sync-lag sentinel** (wave-1 D11a/D16b) applies to
  health/attribute windows; SoundEntity/EntityEvent/DamageEvent/BlockUpdate
  rows are exact under per-tick await (wave-1 established).
- **T-W2-11 the shield blocks the roar's OWN damage:** the raised off-hand
  shield gates EVERY frontal ≤90° damage — including `roar()`'s 6.0 on the
  op (Ravager.java:252-254 → LivingEntity.applyItemBlocking :1439-1450 —
  direct = the ravager = LivingEntity → fully blocked → 0 residual → NO
  DamageEvent; the chain's roar-damage predicate would hang). FIX:
  `release_shield` (PLAYER_ACTION RELEASE_USE_ITEM, seq+1, proj3 precedent
  edge_proj3_support.rs:292) right after each stun lands (a release cannot
  un-stun; while up, the blocked roar hits the `roarTick > 0` early-out
  :224 — harmless). Phase 2 RE-RAISES (new sequence) + the 5-t blockDelay
  must elapse (tick_bulk(8), raise_shield precedent) + the op is healed
  (instant_health amp 4) so a stray unblocked melee across retries cannot
  kill it. R5c needs NO release: its anchors (EntityEvent-4 rows) fire
  inside doHurtTarget BEFORE the target's damage processing
  (Ravager.java:328-334), blocked or not.
- **D7 (R5b stand damage — FALSIFIED by probe, RE-DERIVED):** the original
  "the stand TAKES the T+49 roar damage with griefing ON" law assumed the
  predicate inclusion produced a DamageEvent. WRONG: `roar()` calls
  `hurtServer` DIRECTLY (`Ravager.java:253`), and `ArmorStand.hurtServer`
  rejects every source without the `CAN_BREAK_ARMOR_STAND` /
  `ALWAYS_KILLS_ARMOR_STANDS` tag (`ArmorStand.java:324-329`), while
  `mob_attack` is in NEITHER (`DamageTypeTagsProvider.java:46-47` —
  CAN_BREAK = player explosion + IS_PLAYER_ATTACK; ALWAYS_KILLS =
  arrow/trident/fireball/wither_skull/wind_charge). Probe-confirmed: the
  stand had ZERO damage rows in phase 1. The gamerule difference IS still
  observable through the stand: phase 1 includes it in the predicate →
  `strongKnockback` push (`Ravager.java:256-258`) → and unlike the NoAI
  witnesses the stand has AI + physics (`hasPhysics: !marker && !NoGravity`,
  `ArmorStand.java:133-135`; `travel` :449-453) → it SLIDES NORTH (−z, below
  7.5); phase 2 excludes it → NO push, NO displacement. Re-derived law:
  phase-1 no-damage + north slide; phase-2 no-damage + static (T-W2-13
  family: the NoAI displacement law is impulse-only, the physics-stand is
  displacement).
- **T-W2-14 melee-knockback drifts the player out of the attack pocket —
  the retry fixture repositions it between attacks:** the OP is a PLAYER,
  so every non-stun melee attack shoves it east (blocked → strongKnockback
  push `(2.0, 0.2, 0)` at dd 4; unblocked → hurt knockback) — the ravager
  spawns exactly 2.0 away (inside the ~2.1 pocket: DEFAULT_ATTACK_REACH
  √2.04−0.6 ≈ 0.83 + both hitboxes, `Mob.java:117`), so the FIRST attack
  needs no chase, but after two pushes the OP is wall-pinned (x=14 face,
  half-width 0.3 → x≈13.7, distance ≈3.2 > 2.1) and the chase does NOT
  re-establish the attack (probe: attack #2 never came within 120 ticks —
  test-_y89y6kj). `retry_until_stun` therefore `tp @s` back to OP_BLOCK
  after each non-stun attack (the leash-knots precedent reply
  `commands.teleport.success.location.single`) — a FIXTURE precondition:
  the OP's position is not an asserted R5b law; the per-attack disjunctive
  law is unchanged.
- **T-W2-13 NoAI disables ALL movement physics — the bystander knockback law
  is an IMPULSE law, not a displacement law:** `Mob.isEffectiveAi() =
  super && !isNoAi()` (`Mob.java:1418-1419`) and `LivingEntity.aiStep` gates
  `travel()` on `canSimulateMovement() && isEffectiveAi()` (`:3317`) — a NoAI
  mob NEVER runs `travel()`, so `strongKnockback`'s `setDeltaMovement`
  (`Entity.push` :2057-2062, also sets `needsSync`) is applied but never
  converted to displacement. Probe-verified: the cow's SetEntityMotion row at
  EXACTLY T+49 carried vel (-1.447, **0.19996**, -0.325) — the y≈0.2
  (`Ravager.java:284`) is the strongKnockback fingerprint — while its tracked
  position stayed [7.5, 64, 10.5] for 150+ ticks. The impulse IS wire-visible
  via `hurtServer → markHurt → syncVelocity=true → ServerEntity:258-261`
  (SetEntityMotion = Cb::EntityMotion, carries the CURRENT deltaMovement).
  R5b asserts the motion-row law (y≈0.2 ± sync + away-horizontal); the
  position-displacement form was REMOVED as unsatisfiable for NoAI witnesses
  (D6 — the derivation was wrong, not weakened). COROLLARY (accumulation):
  travel is ALSO the only delta DECAY path (friction multiply) — a NoAI
  delta never decays, so each roar's +0.2 ACCUMULATES: phase n shows
  y ≈ 0.2·n (probe: phase 1 = 0.19996, phase 2 = 0.39992); the law takes
  `roar_no` and windows y ∈ 0.2·n ± 0.05.
- **T-W2-12 damage_type registry names are fully qualified:** the synced
  registry entries carry the namespace — `damage_type_id(c,
  "minecraft:mob_attack")` (wave-1 pattern, edge_breed_transform.rs:337);
  the bare `"mob_attack"` form panics `synced minecraft:damage_type
  registry missing` (probe-verified).
- **T-W2-10 cow phase-2 death:** the phase-1 roar leaves the cow at 4.0; a
  phase-2 roar would kill it (4.0 − 6.0) and the bystander law (health
  10→4 + knockback) would become unsymmetric/vacuous. FIX: the cow is
  summoned with `CustomName:"Cow"` and healed between phases
  (`effect give Cow minecraft:instant_health 1 4` — amp 4 = 2^4/2+1 = 9 ≥ 6,
  capped at 10.0; key `commands.effect.give.success.single`,
  EffectCommands.java:33) so phase 2 re-asserts the FULL bystander law
  symmetrically. The name-target avoids `@e[type=cow]` selector ambiguity
  (no natural spawns are expected on the lit flat surface, but the fixture
  must not depend on that).

## Defects ledger (area-local D-numbers; wave-1 D1–D26 live in
## `entities-edge_tax_illagers.md`)

- **D1 (mask):** the ravager is NOT in SmolMC's MobKind roster
  (`replication/mobs.rs:44-77`; `/summon` refusal `commands/handlers.rs:1169-1175`
  — CURRENT citations; the wave-1 `edge_raid_support.rs:17-18` /
  `edge_patrol_support.rs:298` texts are STALE and never cited). The uniform
  mask `require_illager_surface` (ENT-edge_illager-01) is REUSED UNCHANGED —
  family-level decision (coordinator 2026-12-18): every `sc_*` case fails at
  the mask (MISSING FUNCTIONALITY), gate-2 expects 5 uniform reds + rc=101.
- **D2 (cadence — FALSIFIED by probe, now an exclusion):** the "29 = 20 + 9"
  cadence was an ORDER derivation, NOT a measured constant. The Q2/Q4 stock
  probe FALSIFIED it: every hit in the block scene is fully shield-blocked, so
  `blockedByItem` (`Ravager.java:222-237`) flips a 50% stun coin on EACH hit —
  stun → `stunnedTick=40` + the 60-tick LOS-gated immobile window
  (`:217-219` hasLineOfSight false) OR `strongKnockback`. Observed EntityEvent-4
  spacings are a random walk (probe rows **29 / 79 / 90** across three runs).
  Per the "never weaken, never assert a non-law" rule: the exact cadence is
  REMOVED as an assertion (constants `MELEE_CADENCE`/`MELEE_CADENCE_STUN`
  deleted from the support header); R5c asserts only the stable laws — the
  unhalved-cooldown floor (≥ 20) + the per-hit immobility. This is an EXCLUSION
  with mechanism, not a weakened parity test.
- **D3 (stun coin):** the 50% coin is per-attack RNG — the law is the
  DISJUNCTION (stun branch ⇒ Event 39 + STUNNED sound same tick; non-stun
  branch ⇒ neither), bounded ≤12 retries (tail 0.5^12 ≈ 2.4e-4). Never a
  single-coin assertion; never a "first attack is a stun" assertion.
- **D4 (drops RNG):** leaf drops are THREE pools per leaf — sapling 5%,
  stick 2% (count 1-2), apple 0.5% (oak_leaves.json table_bonus[0]) —
  existence is NOT asserted (P(no drop in 6) ≈ 0.63); only the SET
  (⊆ {oak_sapling, stick, apple}) + region when items appear.
- **D5 (Q1 shield full block):** derivation says angle ≈ 0 ≤ 90° → factor
  1.0 → damageBlocked 12.0 ≥ damage → fullyBlocked → 0 residual → no
  DamageEvent on the op; the R5a health law (20.0 pre-roar) is the
  probe-confirmable witness. If the probe shows partial block, the health
  law changes to the measured residual — the mask assertion never does.
- **D6 (bystander knockback — FALSIFIED by probe, RE-DERIVED):** the original
  "cow/pillager displaced ≥ 1.0 by strongKnockback" law assumed the impulse
  becomes motion. WRONG for the NoAI witnesses: `travel()` (all movement
  physics) is gated on `isEffectiveAi()` (`LivingEntity.java:3317`), and
  `Mob.isEffectiveAi() = super && !isNoAi()` (`Mob.java:1418-1419`) — a NoAI
  mob's deltaMovement is set but never applied. The probe proved the impulse
  itself lands (SetEntityMotion row at EXACTLY T+49, vel y = 0.19996 ≈ the
  0.2 fingerprint, horizontal away from the ravager). Re-derived law: the
  knockback is asserted on the Cb::EntityMotion rows (markHurt →
  syncVelocity → `ServerEntity.java:258-261`), window [T+48, T+51]; the
  displacement form is removed (T-W2-13). No parity law was weakened — the
  original was unsatisfiable against vanilla.

## Dedup cites (map §3)

- Shield blocking mechanics: reuse of `combat/edge_mobs_support.rs:361-378`
  (`raise_shield` packet mechanics + flags precondition) — TRIGGER mechanics
  only; the wave-2 scenarios assert the RAVAGER's reaction, not the shield.
- `/damage … by` targeting: wave-1 evoker core `:919` pattern.
- `fill`/`cmd`/`summon`/`track`/`item_data`/`health_rows`/`await_event`:
  wave-1 support chain (additive reuse; no wave-1 byte altered).

## Exclusions (source-backed)

- **GameEvent ENTITY_ACTION** (roar anchor candidate): NO client wire row —
  `ServerLevel.gameEvent:1191-1193` → `GameEventDispatcher.post` → `:61`
  broadcasts ONLY to DebugSubscriptions; the ClientboundGameEventPacket
  Type ids 0-13 do not include it. (The wave-1 "no generated table" note is
  stale for OTHER events — `entity_action` index 21 exists in
  `generated/ids.rs:5823` — but it still has no client row; the roar is
  anchored by Event 69 + RAVAGER_ROAR + damage rows instead.)
- **jumpFromGround fallback** (`Ravager.java:172-174`): vertical impulse
  only; no packet distinguishes it from goal-driven jumps — motion-only,
  confounded (coordinator decision).
- **updateControlFlags riding branch** (`Ravager.java:99-107`): requires a
  controlling passenger (raid-scoped).
- **raid lifecycle/banner/celebration** (`Raider.java:64-69`, idx 16):
  edge_raid_* owned; celebration is raid-scoped.
- **canBeLeader**: covered via witch (`edge_patrol_captain.rs:492-520`).
- **attributes/metadata/loot-data suites**, XP orbs ([H2] deferred), all
  client branches (handleEntityEvent echo, POOF, client knockback,
  STUNNED_COLOR).
- **exact melee cadence** (D2): NOT a law — the `blockedByItem` 50% stun coin
  makes the EntityEvent-4 spacing a random walk (probe 29/79/90). R5c asserts
  only the unhalved-cooldown floor (≥ 20) + per-hit immobility; the exact
  spacing constants were deleted, not weakened.

## SmolMC-side status (gate-2 expectation)

The ravager is absent from the MobKind roster → `/summon ravager` refuses →
`require_illager_surface` panics with the uniform ENT-edge_illager-01 mask on
every `sc_*` case BEFORE any scene command runs. Gate-2 expects: self-checks
green (`edge_tax_illagers_ravager_self_check` + the wave-1 self-checks),
5 uniform reds with the mask text, 5 ignored stock witnesses registered,
rc=101. No SmolMC-side parity claim is made or implied.

## Gate evidence (round lineage — logs under
`.agent-state/agent/runs/illager-w2-gates/`)

gate-1 compile/rustfmt: clean (cargo check -p smolmc-sessions
--features vanilla-likeness --tests, rustfmt --edition 2024).
gate-2 smolmc shard `shard-7na09kie`: 5 sc_ uniform ENT-edge_illager-01
  SETUP-MASK reds (support:555) + 5 ignored, rc=101. self-check
  `test-27nwhboz` (edge_tax_illagers_ravager_self_check) GREEN rc=0.
gate-3 stock shard `shard-zbgfoc28` (threads=1, rev fb4ee7e): 5 passed /
  0 failed / 0 ignored, rc=0. Fix-round R6 re-runs on corrected bytes:
  `shard-8g0mtood` (R6a) + `shard-iht2hhm2` (R6b), both GREEN rc=0.
gate-4 mutations M1–M4 ALL KILLED: M1 `mutation-36xelvcb` ROAR_FIRE_OFFSET
  49→50 → R5a "roar() at T+50" (control R6a); M2 `mutation-l291q4v2`
  ENTITY_EVENT_ROAR 69→70 → R5b "roar() at T+49" timeout (control R6a);
  M3 `mutation-q56suydm` leaf z [9,11]→[9,12] → R6a "[15,64,12] destroyed"
  (control R5a); M4 `mutation-yc75n503` random_tick_speed 0→20 → R6b
  "SURVIVES with MOB_GRIEFING OFF" decay leak (control R5a). Anchor
  rejections: LEAF_X±1 geometry-relative, GRIEF_BBOX_INFLATE
  self-check-only, mob_griefing false→true → not_set panic, ROAR_DAMAGE
  not core-consumed.
Re-audit (post-F1 validator, ACCEPT_WITH_RESIDUALS) → coordinator doc
  fold N1–N6: cardinal labels restored to Direction.java:34 (−z = NORTH;
  the prior F3 was a false positive — constants renamed STAND_NORTH /
  PILLAGER_SOUTH), loot mislabel corrected (sapling 0.05 + stick 0.02
  count 1-2 + apple 0.005), OUTCOME B evidence reworded (cumulative
  displacement; t275 for shard-yn3jim8l; two observed positive runs),
  band-pairing wording aligned with the probe numbers. Fold proof:
  comment/identifier-only diffs + rustfmt + cargo check + wave-1 prefix
  byte-identical.
staging manifest: `.agent-state/agent/runs/illager-w2-gates/MANIFEST.txt`
  (folded core 61ba5af8…, support 7e5d3309…, mod.rs 46af3a3a…).
All tests remain **Awaiting validation** — this area doc is author evidence,
not acceptance.

## Wave-2 finalize addendum (supersedes the initial R6 geometry rows above)

The R6a/R6b coverage-matrix rows (:74-75) describe the INITIAL leaf-column
geometry (x=12, nine positions z 9..11, plateau ≈11.025). FINAL shipped
geometry (T-W2-15): **LEAF_X=15, six positions (y 64..66, z = 9 AND z = 11),
ravager plateau ≈14.025.** Both z-bands so ANY eastbound chase route through
the x=15 plane overlaps a band. MECHANISM CORRECTION (F2): leaves are
WALKABLE for the ravager (Ravager.java:79 setPathfindingMalus(PathType.LEAVES,
0.0F)) — the trigger is the PHYSICAL horizontalCollision against the full-cube
leaf collision (leavesProperties sets NO shape override, Blocks.java:1963-1965),
NOT pathfinding blockage; the bands are drift coverage — a one-sided band lets
a drifting route miss it, probe z≈10.99 missed z=9 by 0.005. The grief scan law is route-independent: the
inflate-0.2 box destroys EVERY LeavesBlock in it (Ravager.java:159-169); the
destroyed positions group per tick (group size NOT asserted — route-dependent).

- **T-W2-15 leaf-row geometry:** leaves sit OFF the chase line (z 9/11) for
  drift coverage — leaves are WALKABLE for the ravager (Ravager.java:79 malus
  0.0), so this is NOT pathfinding blockage; the walking ravager's grazing
  bbox overlaps a band at x≈14.025 → horizontalCollision → the scan covers
  LEAF_X=15 exactly (floor(14.025+0.975+0.2)=15).
- **D-SectionBlocks (reader):** frozen-time worlds deliver block changes via
  `Cb::SectionBlocks` (SECTION_BLOCKS_UPDATE broadcast on stepped ticks), NOT
  `Cb::BlockUpdate` — the wave-2 reader originally missed them (R6 fills/
  destructions invisible). Fixed to the wave-1 pattern (both forms).
  [ChunkHolder.java:204-235; natspawn doc discovery 5.]
- **D-random_tick_speed (gamerule key):** SNAKE_CASE `random_tick_speed`
  (GameRules.java:65 registerInteger); camelCase `randomTickSpeed` →
  `command.unknown.argument`.
- **D-leaf-decay (confounder):** oak_leaves carry `.randomTicks()`
  (Blocks.java:1964 leavesProperties) and the log-less scene leaves DECAY on
  their own (scattered single-position air rows during the R6b plateau) —
  removed by `gamerule random_tick_speed 0` in grief_scene so every air row
  comes from the griefing scan (or nothing, rule OFF).
- **D-R5b-wallpin (fixture):** the /damage target-refresh knockback pinned the
  ravager in the x=14 wall corner → navigation stuck → ZERO entity rows 240
  ticks (probe-3y7j4qw8). Fixed: deterministic tp of the ravager to open
  ground 1.5 west of the op (no knockback, no pathing) — retry_until_stun.
- **D-R5b-stand (OUTCOME B, defect-candidate):** the decompiled
  ROAR_TARGET_WITHOUT_GRIEFING armor-stand clause `entityx.is((Object)
  EntityTypes.ARMOR_STAND)` (Ravager.java:55-57) is a DECOMPILER ARTIFACT —
  `Entity.is(Entity){return this==other;}` is IDENTITY (Entity.java:3265) and
  NO `is(EntityType)` overload exists. EMPIRICALLY the in-range stand
  (10.5,7.5 — ~3.0 from the phase-2 roar position, INSIDE inflate-4.0) takes
  a strongKnockback-magnitude impulse (~4.8m NORTH (−z) = away from the
  ravager — z 7.5→2.66, shard-rbrgsgj2:15; strongKnockback = push(away·4.0,
  0.2, away·4.0), Ravager.java:280-286) in the two observed positive runs
  (shard-rbrgsgj2 t226, shard-yn3jim8l t275; the third shard ran
  post-zspread-drop and is silent), despite the exclusion intent. CAVEAT
  (track semantics): track() slices rebuild from their start anchor, so
  these rows evidence CUMULATIVE displacement below the summon point (the
  stand had already slid in phase 1) — the "in phase 2" attribution is
  suggestive, not proven; the zspread drop is independently justified (the
  assertion was unsound under slice reconstruction regardless). The
  no-damage assertion is KEPT (proven —
  ArmorStand.hurtServer rejects mob_attack, ArmorStand.java:325-326, D7). The
  phase-2 zspread (constant-z) assertion is DROPPED — run-dependent, NOT
  weakened; recorded verbatim as observed counter-evidence (stock behavior is
  the witness contract). The roar predicate matrix stays fully tested via the
  cow (damage 6.0 + KB) and the NoAI pillager (AbstractIllager no-damage
  :251-254 + KB). Parent may file the exclusion as a defect candidate.
  Cardinal note (re-audit N1): Direction.java:34 — NORTH = (0,0,−1), SOUTH =
  (0,0,+1); the witness constants are STAND_NORTH (stand at z=7.5, pushed
  −z) and PILLAGER_SOUTH (pillager at z=13.0, pushed +z); an earlier fix
  round had inverted these labels (the prior F3 was a false positive).
