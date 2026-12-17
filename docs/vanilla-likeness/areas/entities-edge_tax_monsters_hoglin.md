# Entities edge slice `edge_tax_monsters_hoglin` — HOGlin/ZOGLIN (PIGLIN FAMILY WAVE 2 of 2: hoglin melee adult/baby contract — event 4 + attack sound + damage 3..8 / 0.5 + throw SetEntityMotion union band [0.18,1.12]×vy[0,0.5] + kb-only exclusion + interval Δ 41 / 16 exact — hoglin→zoglin zombification strict >300 boundary matrix (299-vs-300 tick-diff, NoAI/immune negatives, converted sound, NAUSEA oracle gap cited) — wasHurtBy pair (baby retreat ON→OFF + adult stable + hurt sound) — wire pairing under NON-DEFAULT-value semantics — hoglin adult {9} / baby {9,16} / locked+immune {9,17,18} health 40.0 / zoglin {9}+{9,16} ends-at-16 — repellent pacify (respawn_anchor tag member → PACIFIED flicker OFF + retreat sound; anchor removal + hit re-arms = the wasHurtBy PACIFIED-erase interaction) — hoglin kill matrix (adult XP 5 → {3,1,1} mergeable + porkchop 2-4/leather 0-1 + death sound; baby XP 3 → ONE orb + baby pitch band; /kill no-orb negative) — zoglin melee adult/baby + targeting exclusion (ZOGLIN+CREEPER neighbors never targeted, visible-player control ON+angry) + hurtServer arms ANY LivingEntity attacker (zombie) + kill matrix (adult XP 5 + rotten_flesh 1-3; BABY ZERO-XP boundary `!isBaby()` vs the hoglin override))

Slice: **edge_tax_monsters_hoglin** (entities E-family; entity-type-taxonomy
scout row: `SCOUT_PIGLIN_MAP.md` §1 "Secondary" + §6 rows 3-hoglin/6/7/8 —
hoglin/zoglin fully readable in `unz/`; piglin/piglin_brute = WAVE 1,
INTEGRATED at `7b13ef6` with gate-1 ACCEPT recorded in
`entities-edge_tax_monsters_piglin.md` — cited, not re-derived here).
Mode: EXPAND/TESTS-ONLY (no production, no shared-harness application, no
existing-test edits). Copy: isolated copy `ent-hoglin` under the vl-work dir
(rsync of main HEAD `c63bda1` + the 19 concurrent working-tree production
changes, carried as-is; `unz` read-only symlink; NOT refreshed over
unrecovered work).
Staging: `staging/entities/` in the copy (manifest `staging/entities/
MANIFEST.txt`, sha256; `mutate.sh`; build lock `scratchpad/entities/
build.lock`). All tests are **Awaiting validation**.
The SmolMC reds are the uniform `commands.summon.failed` D1 setup mask —
hoglin/zoglin are absent from BOTH summon rosters (`replication/mobs.rs`
MobKind = 6 mobs cow/pig/sheep/zombie/skeleton/creeper;
`commands/handlers.rs` `summoned()` = tnt/lightning_bolt/snowball/egg/
ender_pearl/arrow) — not weakened; stock carries the contract (the
accepted wave-1 pattern).

Files (all new; registered by inserting a block in the copy's
`entities/mod.rs` AFTER the `edge_tax_monsters_breeze_support` line and
BEFORE the `edge_tax_monsters_melee_creaking` line — the slice sorts
blaze < breeze < hoglin < melee < piglin < ranged against the CURRENT
mod.rs, verified 2026-12-17):

- `crates/sessions/src/vanilla_likeness/entities/edge_tax_monsters_hoglin_support.rs`
  (constants + wire-index derivation for the AgeableMob chain / summon-NBT
  determinism (`Age:-24000` vs `IsBaby:1b` — the two DIFFERENT baby tags) /
  SmolMC mask inventory / melee+throw+targeting+pacify+zombification+XP+loot+
  sound surfaces / exclusions; self-check)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_monsters_hoglin_core.rs`
  (12 dual scenarios + the area-local `event4_ticks`/`health_rows`/
  `nearest_cell_sound` helpers; `damage_hits` imported explicitly from the
  melee slice — the wave-1 `edge_spawn_support::summon` import pattern)

`mod.rs` lines inserted (exact):

```rust
mod edge_tax_monsters_hoglin_core;
mod edge_tax_monsters_hoglin_support;
```

Each `dual!` entry generates one SmolMC test and one
`#[ignore = "requires stock vanilla 26.3"]` stock witness: 13 scenarios →
**26 registered tests** (+1 support self-check = 27 total registrations).

## Feasibility trace (re-verified from unz/, 2026-12-17)

**SmolMC summonability — NEGATIVE (verified, not assumed).** `MobKind::from_name`
covers only cow/pig/sheep/zombie/skeleton/creeper → `hoglin`/`zoglin` =
`InvalidRequest`; `/summon minecraft:hoglin ...` → `summoned()` None →
`commands.summon.failed`. The `summon` helper requires
`commands.summon.success`, so every SmolMC-side test fails at the summon
precondition with the MISSING FUNCTIONALITY message (uniform D1; accepted
pattern — wave-1 live-verified the same shape).

**Stock reachability — POSITIVE.** `/summon <type> <pos> <nbt>` with NBT
runs `SummonCommand.createEntity(..., finalize = false)`
(`SummonCommand.java:39-47`) → `finalizeSpawn` NEVER runs → the 20% baby
roll (`Hoglin.java:195-201`, `Zoglin.java:134-140`) is SKIPPED; the NBT
is read by `loadEntityRecursive`: `Age` (`AgeableMob.java:176-182`),
`IsBaby` (`Zoglin.java:306`), `IsImmuneToZombification` +
`TimeInOverworld` (`Hoglin.java:282-283`), `NoAI` (`Mob.java:459`),
`CustomName` (the `/damage @e[name=...]` disambiguation — wave-1 trap #9).

**The two baby fixtures are NOT interchangeable** — hoglin: `{Age:-24000}`
(`BABY_START_AGE` `AgeableMob.java:32`; `setAge :145-151` crosses the
boundary → `ageBoundaryReached` → `Hoglin.ageBoundaryReached :179-188`
sets ATTACK_DAMAGE 0.5 + xpReward 3 — the load path; hoglin has NO
`IsBaby` NBT tag); zoglin: `{IsBaby:1b}` (`Zoglin.java:306` → `setBaby
:230-236` → ATTACK_DAMAGE 0.5; zoglin is not ageable). The
`lifecycle_deep.rs:232-260` cow `{Age:-24000}` precedent pins the hoglin
form.

**Deterministic fixtures.** Hit: `/damage @e[type=...,limit=1] 1
minecraft:player_attack by @e[type=minecraft:blaze,limit=1,sort=nearest]`
(the attacker-blaze arms `maybeRetaliate`/`hurtServer` deterministically —
`BehaviorUtils.isOtherTargetMuchFurtherAwayThanCurrentAttackTarget
:129-140` returns FALSE for a CLOSER attacker, so the hoglin's pre-armed
auto-target against the op never blocks the switch; re-read 2026-12-17).
Kill: `/damage @e[name=...,limit=1] 100 minecraft:generic by @s`
(op attribution arms `lastHurtByPlayerMemoryTime`; the `by` leg is `@s` —
the round-2 probe showed a bare player name fails
`argument.entity.notfound.entity`; wave-1's proven form is
`edge_tax_monsters_melee_creaking.rs:632`). Repellent:
`/fill`/`set_block` `respawn_anchor` — a `hoglin_repellents.json` tag
member (the sensor predicate is PURE tag membership —
`HoglinSpecificSensor.findNearestRepellent`; the anchor is the
unambiguous-to-place member: warped_fungus/potted/portal carry
placement-support/structure fixture risk). Melee target: NoAI BLAZE
(stationary; ARMOR 0 — the zombie species carries `Attributes.ARMOR 2.0`
(`Zombie.java:136`) which scales every hit by
`1 − clamp(2 − d/2, 0.4, 20)/25` = 0.984/0.93, hiding the exact law —
round-2 probe + wave-1 `edge_mobcombat_reinforce.rs:91`; and the blaze is
`.fireImmune()` (`EntityTypes.java:177`) — a sunlight-burning NoAI
monster interleaved Δ1.0 rows into the hit rows, round-2 H1); the victim
cell sits 1.5 blocks east — surface gap 0.75: the monster's idle-wander
drift (RandomStroll 0.4 speed, up to ~0.5 over the ≤20-tick sensor window —
round-4 H1: the drifting v̂ contaminated the hit row to 0.44 diagonal) can
no longer reach the bboxes, while the 0.8283-expanded reach still contains
the gap (margin ≥ 0.078 — trap #22). H4/H6 hoglins carry `IsImmuneToZombification:1b` — the
`PIGLINS_ZOMBIFY` env attribute (default TRUE,
`EnvironmentAttributes.java:59`) makes non-immune hoglins `isConverting()`
→ every activity sound is RETREAT, hiding the FIGHT-entry angry (trap
#18). The throw
slide ≤ 0.7 < the 0.8283 reach keeps it in range for the second hit;
`Mob.DEFAULT_ATTACK_REACH = sqrt(2.04) − 0.6`, `Mob.java:117`).

## Coverage

| # | Mechanic | Vanilla source (`unz/`) | Test(s) | Boundaries / paths covered |
| --- | --- | --- | --- | --- |
| H1 | hoglin adult melee: event 4 + attack sound + damage 3..8 + throw + Δ 41 | `Hoglin.doHurtTarget :97-107`, `HoglinBase.hurtAndThrowTarget :18-39` (`:22-26` damage law), `throwTarget :41-57` (eff = 1.0 − TARGET resistance), `MeleeAttack.java:20-38` + `:34` ttl, `HoglinAi.java:49,74`, `Mob.java:117,1459-1475`, `ServerEntity.java:258-260` | `sc_/stock_hoglin_melee_adult_event4_sound_damage_3_8_throw_interval41` | EntityEvent 4 ≤20t; `entity.hoglin.attack` vol 1.0 pitch (0.8,1.2); DamageEvent ("minecraft:mob_attack", hoglin, hoglin); d1 ∈ [3,8] f32-exact (blaze ARMOR 0 — raw); throw motion horiz ∈ [0.18,1.12], vy ∈ [−LP, 0.5+LP] at [t4, t4+1], kb-only signature (≈0.4, vy 0) excluded (trap #29); Δ == 41 EXACT; d2 ∈ [3,8]; blaze survives |
| H2 | hoglin baby melee: 0.5 exact, NO throw, Δ 16, baby pitch | `HoglinBase.java:22-26` (isBaby branch), `:33-35` (throw gated), `Hoglin.java:65,179-188` (Age load path), `HoglinAi.java:74` (baby trigger 15), `LivingEntity.java:2457-2459` (baby band) | `sc_/stock_hoglin_melee_baby_half_damage_no_throw_interval16` | health 19.5/19.0 f32-EXACT; EVERY motion \|v\| < 0.1 (markHurt-only — `Entity.java:2066-2068`); Δ == 16 EXACT; pitch (1.3,1.7); event 4 + sound present for babies |
| H3 | hoglin→zoglin zombification strict >300 matrix | `Hoglin.customServerAiStep :145-162` (`:154` STRICT), `isConverting :295-297`, `finishConversion :250-254`, `Mob.convertTo :1338-1364`, `ConversionParams.single(this,true,false)` (`ConversionParams.java:8-10`), `EnvironmentAttributes.java:59`, `Mob.isEffectiveAi :1417-1419` | `sc_/stock_hoglin_zombification_strict_300_boundary_matrix` | 299-vs-300 tick-diff == 1 (B first); AddEntity(zoglin) FIRST + RemoveEntity(hoglin); EXACTLY 2 converted sounds (ungated — unlike wave-1 P3) pitch (0.8,1.2); NoAI + immune negatives survive |
| H4 | wasHurtBy pair: baby retreat ON→OFF, adult stable, hurt sound | `Hoglin.hurtServer :118-132`, `HoglinAi.wasHurtBy :158-168`, `retreatFromNearestTarget :119-125`, `setAvoidTarget :127-131` (ERASES ATTACK_TARGET), `RETREAT_DURATION :45` + `TimeUtil.java:16-18`, `maybeRetaliate :170-181`, `updateActivity :85-100`, `getSoundForActivity :212-214`, `LivingEntity.java:1341,1557` | `sc_/stock_hoglin_hit_baby_retreat_adult_stable_hurt_sound` | pre-hit: both ON + angry ×2 (auto-target, FOLLOW_RANGE 32); hit: baby retreat ×1 + wire-15 latest OFF + hurt ×1 at baby cell; adult latest ON; NO second angry |
| H5 | hoglin wire pairing — NON-DEFAULT semantics | chain Entity 0-7 / LivingEntity 8-14 / Mob 15 / `AgeableMob.java:30-31` (16/17) / `Hoglin.java:58` (18); `Animal` defines nothing (grep); `ServerEntity.java:97,415` + `SynchedEntityData.getNonDefaultValues :103-115`; `AgeableMob.java:176-182` (Age/AgeLocked reads) | `sc_/stock_hoglin_wire_pairing_health40_baby16_agelock17_immune18` | adult `{}`: set == {9} EXACTLY (false defaults never sync) + 40.0; baby `{Age:-24000}`: set == {9,16} + 16 TRUE; locked+immune `{AgeLocked:1b,IsImmuneToZombification:1b}`: set == {9,17,18} + 17/18 TRUE + 16 ABSENT (accessor independence) |
| H5b | zoglin wire pairing {9}/{9,16} ENDS AT 16 | `Zoglin.java:61,63,119-122,300,306`; `Monster` defines nothing (grep); same non-default semantics | `sc_/stock_zoglin_wire_pairing_health40_baby16_ends_at_16` | adult: set == {9} EXACTLY + 40.0; baby `{IsBaby:1b}`: set == {9,16} + 16 TRUE; NO index ≥17 in either |
| H6 | repellent pacify + PACIFIED-erase re-arm | `HoglinSpecificSensor.doTick` (Manhattan 8/4, tag `hoglin_repellents.json` — 4 members), `BecomePassiveIfMemoryPresent.java:12-22` (group: TARGET+ABSENT PACIFIED+REPELLENT → PACIFIED 200 + erase), `HoglinAi.java:51,70,74`, `findNearestValidAttackTarget :133-135`, `wasHurtBy :161` (erase), `Brain.tick :455-468` (forget→sensors→behaviors) | `sc_/stock_hoglin_pacify_repellent_flicker_off_hit_rearms` | anchor block row (anti-vacuity); C: ≥1 ON row + angry ×1 at C cell (deterministic); P: pacified = retreat ×1 at P cell OR latest OFF row (disjoined await — the ON→OFF flicker is a sensor race, round-2 probe; P angry NOT asserted); phase 2: anchor air-fill + stone wall x=13 (z 7..12, y 64..66) holds P's LOS off the op 25t (> the 20t worst-case NEAREST_REPELLENT refresh — the stale memory would RE-PACIFY an early hit, round-6 seed), wall down 2t before the hit → P ON stays ON (PACIFIED erased, no re-pacify) + hurt ×1 nearest P |
| H7 | hoglin kill matrix: XP 5/3 + loot + death + /kill | `Hoglin.java:79,179-188,241-248`, `LivingEntity.dropExperience :1663-1667`, `ExperienceOrb.java:357-359` (Fibonacci) + `:222-235` (1/40 merge), `hurtServer :1331-1334` (lethal branch), `hoglin.json` (porkchop 2-4 smelt-conditional + leather 0-1), `LivingEntity.kill :320-322` | `sc_/stock_hoglin_kill_matrix_xp5_loot_baby_xp3_kill_negative` | adult: orbs ∈ {2,3} — sum 5 ⟺ [3,1,1], sum 4 ⟺ [3,1] (vanilla's 1/40 spawn-time merge absorption — trap #30); values {3,1}; death ×1 adult band; NO hurt sound; removed ≤30t; porkchop ×[2,4] + leather [0,1] only; baby: EXACTLY ONE orb value 3 + death band (1.3,1.7) + removed; /kill: removed ≤30t + ZERO orbs |
| H8 | zoglin adult melee (same contract as H1) | `Zoglin.doHurtTarget :151-160`, `Zoglin.hurtServer :176-194` (`:185-187` arm + `:189` return-true), `Zoglin.java:70,109`, `LivingEntity.java:989-991` | `sc_/stock_zoglin_melee_adult_event4_sound_damage_3_8_throw_interval41` | as H1 with `entity.zoglin.attack` + Δ 41 + 3..8 + throw band |
| H9 | zoglin baby melee (IsBaby tag) | `Zoglin.java:69,109,230-236,306`, `HoglinBase.java:22-26,33-35` | `sc_/stock_zoglin_melee_baby_half_damage_no_throw_interval16` | 0.5 exact via `{IsBaby:1b}` (NOT Age); no throw; Δ 16; baby pitch |
| H10 | zoglin targeting exclusion ZOGLIN+CREEPER + control | `Zoglin.findNearestValidAttackTarget :112-116` (`:114` predicate), `updateActivity :206-217`, `playAngrySound :288-290`, `PlayerSensor.doTick` (LOS+range) | `sc_/stock_zoglin_targeting_excludes_zoglin_creeper_control_angry` | wall-blocked A with NoAI creeper+zoglin neighbors: NO ON row in +20t (AddEntity+pairing positives); control C (LOS clear): ON ≤8t + angry ×1 at C cell, stays ON |
| H11 | zoglin hurtServer arms ANY LivingEntity attacker | `Zoglin.hurtServer :176-194`, `canAttack` `LivingEntity.java:989-991`, `setAttackTarget :196-199` (ttl 200) | `sc_/stock_zoglin_hurt_arms_any_living_attacker` | zombie attacker 3 blocks east → ON ≤8t + angry ×1 + NO event 4 (reach gate — the arming precedes the melee) |
| H12 | zoglin kill matrix: adult AND baby both XP 5 + rotten_flesh | `Monster.shouldDropExperience :121` (override **TRUE** — the base `LivingEntity :588-590` `!isBaby()` gate does NOT apply to Monster descendants; `Hoglin.java:241-243` is the redundant hoglin copy), `Zoglin.java:83` (constructor xpReward 5 — `setBaby :230-236` is FLAG-ONLY, no ageBoundaryReached override), `Mob.getBaseExperienceReward :346-365` (empty hands → exactly 5), `zoglin.json` (rotten_flesh 1-3), `Zoglin MAX_HEALTH 40 always (:65,143)` | `sc_/stock_zoglin_kill_matrix_adult_baby_xp5_flesh` | spawn: both 40.0 HP (baby-ness = wire-16 flag alone); adult: orbs ∈ {2,3} — sum 5 ⟺ [3,1,1], sum 4 ⟺ [3,1] (vanilla's 1/40 spawn-time merge absorption — trap #30); values {3,1}; death ×1 nearest adult cell; removed ≤30t; flesh [1,3]; baby: SAME orb law + death ≥1 (cell NOT asserted — it walks toward the op) + removed + flesh [1,3] |

Dedup (cited, not duplicated): attributes hoglin `attr_base_rows.rs:6383`
/ zoglin `:15245`; zoglin-baby ATTACK_DAMAGE load-time override
`attr_base_matrix.rs:1443-1574` (R-5 — H9 asserts the BEHAVIOR, not the
attribute); `edge_leash_matrix.rs:39-43` (canBeLeashed true);
`edge_phys_motion.rs:465-467,590` (hoglin kb-resistance 0.6 — the
SmolMC-masked defect ENT-edge_phys-02, `entities-edge_phys.md:50`);
`edge_evt_rows.rs:128-177` (event-4 INVENTORY — the positive hoglin
(`Hoglin.java:100`) / zoglin (`Zoglin.java:154`) event-4 ROWS are the gap
H1/H2/H8/H9 FILL); `edge_persist2_stock.rs:22-69` (leashed hoglin
persistence); `edge_loot2_rows.rs:1483` (hoglin) / `:4329` (zoglin) —
loot TABLE inventory rows (H7/H12 assert the KILL-DROP rows); peaceful
summon refusal `edge_spawn_summon.rs:195` + `edge_spawn_support.rs`
NOT_IN_PEACEFUL (hoglin+zoglin both listed — verified in this copy);
fire-immunity lava row `attributes_matrix.rs:380` (zombified_piglin —
same `EntityTypes.java:348` `fireImmune()` registry path); piglin
wave-1 surfaces (`entities-edge_tax_monsters_piglin.md` — integrated
`7b13ef6`).

## Traps found while tracing

1. **The throw reads the TARGET's knockback resistance, not the
   attacker's** — `HoglinBase.throwTarget :42-44`: eff = ATTACK_KNOCKBACK
   (body) − KNOCKBACK_RESISTANCE (TARGET). The scout map's "1.0 − 0.6 =
   0.4" describes a HOGlin target; the blaze-target fixture gives eff =
   **1.0** → the horizontal band is [0.2, 0.7) (NOT [0.4×…]). Re-verified
   from source 2026-12-17 before authoring.
2. **The hoglin baby tag is `Age`, NOT `IsBaby`** — `AgeableMob` has no
   IsBaby NBT pairing (`AgeableMob.java:161-182` writes/reads
   `Age`/`ForcedAge`/`AgeLocked`); `{Age:-24000}` crosses the boundary in
   `setAge :145-151` → `ageBoundaryReached` → the 0.5/3 overrides
   (`Hoglin.java:179-188`). `IsBaby:1b` on a hoglin summon would be
   SILENTLY IGNORED (the hoglin would be an adult with 6.0 damage) — the
   H2/H7 fixtures use `Age:-24000`; the zoglin uses `IsBaby:1b`
   (`Zoglin.java:306`). The two families' baby tags are NOT interchangeable.
3. **A baby ZOGLIN drops NO XP — the hoglin's override is the exception** —
   `LivingEntity.shouldDropExperience :588-590` = `!isBaby()`; `Hoglin`
   overrides it TRUE (`:241-243`); `Zoglin` does NOT → the `dropExperience
   :1664` gate fails for a baby-zoglin player kill (zero orbs) while the
   loot + death still happen. H12 asserts the boundary with the positives
   in the same window.
4. **`markHurt` also syncs velocity** — `Entity.java:2066-2068`: ANY hit
   emits a SetEntityMotion row (the target's current delta movement ≈ 0
   for a stationary NoAI target) → the throw negative (H2/H9) is the
   MAGNITUDE band (|v| < 0.1), not the row's absence; the throw positive
   (H1/H8) is the [0.2, 0.7) horizontal band.
5. **The hoglin auto-targets any visible player (FOLLOW_RANGE 32) BEFORE
   any hit** — `PlayerSensor.getFollowDistance` + `Hoglin.createAttributes
   :92-94` (no FOLLOW_RANGE override) → the pre-hit state is already
   FIGHT/aggressive-ON for an adjacent op → the adult `wasHurtBy` leg is
   a same-target ttl refresh (NO wire transition) — H4 asserts the
   ADULT-stable negative + the BABY retreat transition (the
   `setAvoidTarget :128` ATTACK_TARGET erase is the visible leg).
6. **The closer-attacker switch is deterministic** —
   `BehaviorUtils.isOtherTargetMuchFurtherAwayThanCurrentAttackTarget
   :129-140` returns `d(other)² > d(current)² + 16` → a CLOSER zombie
   attacker (1 block vs the op's 6) returns FALSE → `!false` → the
   retarget proceeds (H1/H2/H8/H9 re-arm).
7. **The converted sound is UNGATED for hoglin** — `Hoglin.java:155`
   plays `entity.hoglin.converted_to_zombified` unconditionally (no
   difficulty check — unlike wave-1's `AbstractPiglin.playConvertedSound`
   P3); the peaceful CREATE-gate contrast is unreachable for hoglin
   anyway (trap 8) → H3 asserts the sound unconditionally.
8. **Peaceful is doubly unreachable for hoglin/zoglin** — `/summon`
   refuses `notInPeaceful` types (`SummonCommand.java:34,55-56`) AND
   `Mob.checkDespawn :753-756` discards them every peaceful tick → the
   wave-1 P4 "peaceful convert-create gate" row has NO hoglin analogue
   (the hoglin itself cannot exist) — recorded, not asserted.
9. **The sound-attribution band must follow the walk** — fighting
   hoglins/zoglins WALK toward their auto-targeted op (FOLLOW_RANGE 32)
   → the wave-1 static ±1-wire-int band (±0.125 blocks — a NEUTRAL-piglin
   premise: piglins do not walk toward players) misses → H1/H2/H3/H8/H9/
   H11 use `sounds_named` (the sound id is scenario-unique) and H4/H6/H7/
   H10/H12 use nearest-cell attribution over the (≥5-block separated)
   scenario cells.
10. **`/damage @e[type=...]` is ambiguous with multiple victims** —
    H4/H7/H12 carry unique CustomNames (wave-1 trap #9 pattern).
11. **SmolMC's builtin `flat` world spans only [-32..32] horizontally** —
    `world/src/generator.rs:170-173` ImportBounds; `set_block` outside the
    terrain bounds → `WorldError::InvalidPosition` (round-1 H6 gate-2
    failure: `edit_terrain: InvalidPosition`), and an out-of-bounds SUMMON
    would fail for a second reason, confounding the uniform D1 roster
    mask. EVERY cell in this slice is inside ±31 (the cell table header in
    the support file documents the bounds + the per-scenario spacings).
    The stock `smolmc-flat` (real 26.3 server) is unbounded by comparison —
    the constraint is SmolMC-side only, but the fixtures must be valid on
    BOTH backends for the D1 mask to be honest.
12. **The pairing bundle syncs ONLY NON-DEFAULT values** — round-1 probe
    (`probe-h5-pairing.log`): the adult hoglin's synced set was {9}, NOT
    the registered-accessor set {9,16,17,18} the round-1 derivation
    assumed. `ServerEntity.java:97,415` → `SynchedEntityData.
    getNonDefaultValues :103-115` (`!isSetToDefault()`): false defaults
    (baby/age-locked/immune) NEVER appear; health is always non-default.
    Fixed by the wave-1 P8 pattern — TRUE fixtures make each accessor
    observable: adult {9} / baby {9,16} / locked+immune {9,17,18} with 16
    ABSENT (accessor independence), zoglin {9}/{9,16} ends-at-16.
13. **The ZOMBIE species carries ARMOR 2.0** — `Zombie.java:136`
    (`Monster.createMonsterAttributes().…add(Attributes.ARMOR, 2.0D)`).
    26.3's `CombatRules.getDamageAfterAbsorb` clamps
    `realArmor = clamp(A − d/(2+T/4), 0.2A, 20)` → for A=2: d≥4 → floor
    0.4 → ×0.984; d=0.5 → 1.75 → ×0.93. Round-2 probe: hoglin hits
    landed 7.872/3.936 (not the integers 8/4) and the baby zoglin 0.465
    (not 0.5) — the exact 3..8 / 0.5 law was invisible. Wave-1 documented
    the same factor (`edge_mobcombat_reinforce.rs:91` — "≈ 0.984/hit after
    the zombie's ARMOR 2.0"; `lifecycle_deep.rs:671` 7.0→6.888). FIX: the
    melee victim is a BLAZE (ARMOR 0 — `Monster.createMonsterAttributes()`
    adds no ARMOR; 20 HP via `Mob.createMobAttributes` →
    `LivingEntity.createLivingAttributes`) → raw values land f32-exact.
14. **NoAI monsters still burn in sunlight** — the ON_FIRE tick runs in
    `LivingEntity`'s base tick (`:587`), NOT gated on NoAI/aiStep → the
    round-2 NoAI zombie interleaved Δ1.0 health rows (t48/t68) between the
    melee rows and broke the d2 arithmetic. FIX: the blaze victim is
    `.fireImmune()` (`EntityTypes.java:177` builder flag) → zero burn rows.
15. **The op must NOT stand between the mob and its victim** — the
    aggressive family auto-aggros the visible op and WALKS toward it; with
    the op east (victim between), the pre-hit walk SHOVED the NoAI victim
    out of melee range and the chase ran past the window (round-2 H2/H8
    event-4 timeouts; the H8 dump showed the victim being collision-pushed
    with rising velocity). FIX: OP_M/OP_M2 moved WEST — the pre-hit walk
    moves the mob AWAY from the untouched victim, so the re-arm hit leaves
    the victim at the exact 1.0 centre distance the round-2 H1/H9
    successes attacked from.
16. **`/damage … by <bare player name>` fails** — round-2 H7/H12:
    `argument.entity.notfound.entity` (the `by` leg rejected `TaxHg`).
    Wave-1's proven form is `by @s` (`edge_tax_monsters_melee_creaking.rs:
    632`) — `damage_by_name` now emits it (the op executor IS the attribution
    target for the kill-matrix XP legs).
17. **The H6 pacify flicker is a sensor RACE, not a fixed sequence** —
    `BecomePassiveIfMemoryPresent(NEAREST_REPELLENT, 200)` is FIRST in BOTH
    IDLE and FIGHT (`HoglinAi.java:51,70,74`): when the sensor sets
    REPELLENT before StartAttacking lands, P is pacified WITHOUT ever
    entering FIGHT — no angry, no ON row — and per trap #12 its default-0
    flag never syncs, so the round-2 flag-combo predicate deadlocked. FIX:
    the pacify observable is the retreat SOUND (fires on every pacify
    transition — `getSoundForActivity :213`: IDLE/AVOID + isNearRepellent →
    RETREAT) disjoined with an OFF row; P's angry is NOT asserted; the
    anti-vacuity moves to C's ON rows (C has no anchor → deterministic
    FIGHT + angry ×1).
18. **A non-immune overworld hoglin NEVER plays angry** —
    `Hoglin.isConverting()` (`Hoglin.java:295`) = `!immune && !NoAI &&
    environmentAttributes().getValue(PIGLINS_ZOMBIFY, pos)` and that
    attribute's DEFAULT is TRUE (`EnvironmentAttributes.java:59`) →
    `getSoundForActivity :213` (`... && !body.isConverting() ? ... :
    RETREAT`) returns RETREAT for EVERY activity → the FIGHT-entry ANGRY
    is unreachable (round-1/3: zero 830 rows while flags synced ON; the
    observed 835s were the ambient path `Mob.baseTick :327` →
    `Hoglin.getAmbientSound :330` → the same gated function). FIX:
    `IsImmuneToZombification:1b` summon NBT (H5's proven form) — the gate
    opens and the transition sound is reachable; assert ≥1-per-cell
    (ambient-during-FIGHT = ANGRY for immune hoglins at an RNG cadence).
19. **Every brain timing is a random 0..19-tick sensor draw, and the stock
    seed is RANDOM per session** — `Sensor` first-fires at
    `nextInt(scanRate=20)` then every 20 ticks (`Sensor.java:26-40`); the
    MeleeAttack group requires `present(NEAREST_VISIBLE_LIVING_ENTITIES)`
    and StartAttacking the attackable-player sensor → the first FIGHT/
    attack can land up to ~20 ticks after spawn REGARDLESS of geometry
    (round-3 H1: t38 = spawn + draw 17; round-1 vs round-3 Login seeds
    differ → single-seed window tuning is structurally flaky). FIX: all
    sensor-gated windows ≥45t; second-hit windows = first+interval+margin.
20. **The hit-tick motion row is knockback PLUS throw, not throw alone** —
    `dealDefaultKnockback` (`LivingEntity.java:1380-1394`) lands on every
    hit: `knockback :1748-1763` sets `delta = current/2 −
    normalize(source−this)×0.4` (kbres 0; the vy pop-up `min(0.4, vy/2+
    power)` branch applies ONLY when onGround — the NoAI blaze rows show
    on_ground false, vy stays 0) and `throwTarget`'s `push` is ADDITIVE in
    the same horizontal direction (±10° yRot — magnitude-preserving) →
    the adult row spans [0.4+0.2·cos10°, 0.4+0.7) ≈ [0.59,1.1]; a baby
    row is the knockback alone (0.4 — round-3 H9 caught [0.399,0,0]).
    ROUND-8 (trap #29): the round-7 H8 seed's hit-tick row satisfied ONLY
    the pure push law (0.465 × vy 0.372 — no detectable 0.4 kb component,
    no pre-hit residual row) — the composite band was calibrated on
    kb+residual runs and rejected it. The H1/H8 predicate now takes the
    UNION [0.18,1.12] × vy [0,0.5] with the kb-only signature (horizontal
    ∈ [0.36,0.44] AND vy ≤ 0.02) excluded explicitly — a no-throw
    regression stays red while the pure-push row is accepted.
21. **CustomName SNBT: one quote layer too many silently corrupts the
    name** — `CustomName:'"HgK1"'` parses the component as the literal
    string `"HgK1"` INCLUDING the quote chars (the H6 dump showed wire-2
    `String("\"HgP\"")`) → `@e[name=HgK1]` never matches (round-3 H7/H12
    notfound — and the round-1 "by-leg" diagnosis was incomplete: the
    name leg was already broken). The wave-1 form `CustomName:"HgK1"`
    (`edge_tax_monsters_piglin_core.rs:1492`) is proven.
22. **The melee victim needs a SURFACE GAP sized against WANDER DRIFT** —
    the clean throw row requires the victim stationary at the hit tick:
    bboxes must NOT touch (overlap → spawn separation + repeated collision
    — round-4 probe: a 0.7-gap OVERLAPPING cell pushed the blaze to 0.66
    and the row landed at 0.264), AND the gap must exceed the monster's
    idle-wander reach (RandomStroll at 0.4 speed covers ~0.5 blocks in the
    ≤20-tick sensor window — round-4 H1 at gap 0.25: the drifting hoglin
    contaminated v0 → a 0.44 DIAGONAL row) while the 0.8283-expanded
    attack reach must contain the gap (no approach walk). The 1.5-block
    cell (hoglin half-width ≥0.45 + blaze 0.3 → surface gap 0.75, wander
    margin ≥0.25, reach margin ≥0.078) satisfies all three.
23. **A hoglin BABY never retaliates against a hit — it flees** —
    `wasHurtBy` (`HoglinAi.java:158-168`): the adult branch arms
    `maybeRetaliate`, the BABY branch calls `retreatFromNearestTarget`
    (AVOID) — so the round-1..4 H2 premise (re-arm hit → baby attacks the
    victim) was STRUCTURALLY wrong: every round timed out on the event-4
    await, not on timing. The baby melee contract runs through the
    AUTO-AGGRO path: the op stands adjacent (inside the 0.8283-expanded
    reach at spawn), the NEAREST_VISIBLE_ATTACKABLE_PLAYER sensor (random
    0..19 first fire) arms FIGHT, `MeleeAttack.create(15)` hits the op.
24. **The player victim's passive regen erases the damage law** — with food
    20 (saturation ≥ 4) the op heals 1 HP per ~4 ticks
    (`natural_health_regeneration`, default TRUE —
    `GameRules.java:57`): the Δ16 second-hit health row never appears
    (probe r5: 19.5 → 20.0 between hits). FIXTURE: `/gamerule
    natural_health_regeneration false` BEFORE the observation mark. NOTE:
    the 26.3 rule id is SNAKE_CASE (the camelCase form gives
    `command.unknown.argument` — probe r5c) and the success key is the
    PARAMETERIZED `commands.gamerule.set[...]` whose `translate_key()`
    strips the args (probe r5e — match the base key).
25. **A mergeable XP-orb tail bleeds into a LATER window** — the adult's
    [3,1,1] spawn merges {1,1} up to ~10 ticks after death
    (`XpOrb` merge cadence); the round-4 H12 zero-orb negative (marked
    after the adult's 30t removal await) caught the merge row at t41.
    FIX: settle with `steps(b, 20)` BEFORE the baby's mark, so the adult
    tail cannot contaminate the baby window.
26. **The base XP gate is OVERRIDDEN for every Monster — trace the whole
    hierarchy** — `LivingEntity.shouldDropExperience :588-590` = `!isBaby()`
    is the BASE, but `Monster :121` overrides it **TRUE** and Zoglin extends
    Monster (no override of its own; `Hoglin.java:241-243` is a redundant
    copy) → player-killed BABY zoglins drop the SAME [3,1,1] + flesh law
    as adults (`Zoglin.setBaby :230-236` is FLAG-ONLY — no age boundary →
    xpReward stays the CONSTRUCTOR 5, unlike the hoglin's 3). The round-5
    H12 "baby ZERO orbs" assert was a FALSE contract — the observed
    [3,1,1] WAS vanilla. LESSON: an expected value that hinges on an
    override must be traced through the FULL superclass chain, not just
    the named class.
27. **Flag rows sync DIRTY-ON-CHANGE ONLY — a no-op transition emits
    nothing** — the H6 phase-1 pacify predicate (retreat sound OR OFF row)
    deadlocked on the round-6 seed: when the NEAREST_REPELLENT sensor
    preempts StartAttacking, P NEVER enters FIGHT — no transition (no
    retreat sound) and the default-0 flag never syncs (no OFF row). The
    SILENT path is observable only as the ABSENCE of FIGHT evidence (no ON
    row + no angry at P's cell; anti-vacuity: C's ON row + P's wander).
    Phase 2 mirrors it: a pre-hit ON (flicker race) makes the hit's re-arm
    a flag NO-OP → the re-arm predicate disjoins the pre-hit state, and
    the flag reads span the FULL window (rows can predate the hit mark).
28. **Brain memories OUTLIVE their source fixture — sensor refresh is
    periodic, not event-driven** — removing the anchor block does NOT clear
    NEAREST_REPELLENT immediately: HoglinSpecificSensor refreshes it every
    `Sensor.DEFAULT_SCAN_RATE` = 20t with a random phase 0-19 (trap #19), so
    the stale `Some(anchor)` survives ≤20t and every behavior gated on the
    memory keeps firing — `BecomePassiveIfMemoryPresent` RE-PACIFIED P
    within ticks of the round-6 shard's +2t hit (angry t42 → re-pacify →
    step t45+, no ON row ever synced). A probe that passes once proves only
    the lucky sensor phase. FIX pattern: hold the fixture's CONSEQUENCE off
    the actor for > the worst-case refresh (25t LOS wall hold — the wall
    must come down before the hit because `isEntityAttackable` checks LOS
    while `StopAttackingIfTargetInvalid` does NOT), or wait out a full
    cycle before acting on "the source is gone". LESSON: for any
    sensor-set memory, the safe window starts at (fill + scanRate), not at
    the fill.
29. **Empirical bands calibrated on ONE residual state are overfit —
    derive the component laws and take the union** — the H1/H8 throw band
    [0.597,1.1) (trap #20) assumed every hit-tick row = kb 0.4 + push;
    the round-7 H8 seed produced a row satisfying ONLY the pure push law
    (0.465 × vy 0.372, no pre-hit residual row in the dump). The source
    laws are exact per component (push [0.2,0.7) × vy [0,0.5); kb 0.4
    away-from-attacker) — assert the UNION [0.18,1.12] × vy [0,0.5] with
    the OTHER state's signature (kb-only: ≈0.4, vy 0) excluded explicitly,
    so the band proves "a throw happened" under either composition.
    RESIDUAL FLAKE NOTE (gate-1 R1): the kb-only exclusion region
    (horiz ∈ [0.36,0.44] ∧ vy ≤ 0.02) overlaps the pure-throw region
    ([0.36,0.44] ⊂ [0.2,0.7), vy ∈ [0,0.5)) → ~0.6%/row chance a genuine
    throw row is misclassified as kb-only → occasional false "no throw
    row" failure. Flake, not a wrong contract; round-8 passed 13/13.
30. **Vanilla's probabilistic branches belong in the expected multiset —
    trace `tryMergeToExisting`'s 1/40** — `ExperienceOrb.awardWithDirection`
    (:206-220) spawns the XP ladder [3],[1],[1] chunk-by-chunk; each
    chunk's `tryMergeToExisting` (:222-235) ABSORBS it into a same-value
    orb within 1.0³ ((id−roll)%40==0 — 1/40 per chunk) — an absorbed
    chunk has NO AddEntity row. A "sums to 5" assert is therefore 1/40
    FALSE per section (round-7 H12 seed: [1,3] sum 4 — the third [1]
    absorbed into its sibling). The true law: sum 5 ⟺ [3,1,1]; sum 4 ⟺
    [3,1]. LESSON: when the reference implementation has a random branch
    on the asserted quantity, the assert must cover every reachable
    outcome — a one-outcome assert is a flake, not a contract.

## Defects

Classification ledger (AUTHORING.md §6). Every entry below is an
AUTHORING defect (my fixture/derivation) caught by a gate round and
fixed — no PRODUCTION defect was observed or claimed:

- **D1 (round-1 gate-2, ENV/FIXTURE)**: H6 `edit_terrain: InvalidPosition`
  — cells outside SmolMC's builtin flat bounds [-32..32]
  (`world/src/generator.rs:170-173`). FIXED R6: all cells ≤±31.
- **D2 (round-1 probe, DERIVATION)**: H5/H5b assumed the pairing bundle
  carries every registered accessor — it carries NON-DEFAULT values only
  (`SynchedEntityData.getNonDefaultValues :103-115`). FIXED R7 (TRUE
  fixtures, wave-1 P8 pattern). Trap #12.
- **D3 (round-2 probe, DERIVATION)**: melee damage expected integer/raw —
  the ZOMBIE victim species carries ARMOR 2.0 (`Zombie.java:136`) →
  ×0.984/×0.93 scaled rows (7.872/3.936/0.465 observed). Wave-1 had the
  precedent (`edge_mobcombat_reinforce.rs:91`). FIXED R8: blaze victims
  (ARMOR 0). Trap #13.
- **D4 (round-2 probe, FIXTURE)**: NoAI zombie victims burn in sunlight
  (`LivingEntity.java:587` — not NoAI-gated) → Δ1.0 rows interleaved the
  hit rows (H1 d2=1 failure). FIXED R8: fire-immune blaze victims.
  Trap #14.
- **D5 (round-2 probe, COMMAND FORM)**: `/damage … by TaxHg` (bare player
  name) → `argument.entity.notfound.entity` (H7/H12 SETUP). FIXED R8:
  `by @s` (wave-1 `melee_creaking.rs:632`). Trap #16.
- **D6 (round-2 probe, FIXTURE GEOMETRY)**: op stood EAST (between mob and
  victim) → the pre-hit auto-aggro walk shoved the victim out of reach →
  H2/H8 event-4 timeouts. FIXED R8: op WEST. Trap #15.
- **D7 (round-2 probe, PREDICATE DESIGN)**: H6 phase-1 flag-combo
  predicate deadlocked — `BecomePassiveIfMemoryPresent` races
  StartAttacking; a never-FIGHTed P has no ON row and its default-0 flag
  never syncs (trap #12 semantics). FIXED R8: disjoined await on the
  retreat sound / OFF row; anti-vacuity on C. Trap #17.
- **D8 (round-1/3 probe, DERIVATION — RESOLVED round-4)**: H4/H6
  `entity.hoglin.angry` ×0 despite both flag rows ON — the sound was
  genuinely never played: `Hoglin.isConverting()` (`Hoglin.java:295`)
  checks `EnvironmentAttributes.PIGLINS_ZOMBIFY` whose DEFAULT is TRUE
  (`EnvironmentAttributes.java:59`) → every overworld hoglin is
  "converting" → `getSoundForActivity :213` returns RETREAT for ALL
  activities → the FIGHT-entry ANGRY is unreachable for non-immune
  hoglins. FIXED R9: H4/H6 hoglins carry `IsImmuneToZombification:1b`
  (H5's proven NBT) → the gate opens; asserts relaxed to ≥1-per-cell
  (ambient-during-FIGHT also plays angry at an RNG cadence). Trap #18.
- **D9 (round-3 probe, DERIVATION)**: H1/H8 throw band [0.2,0.7) ignored
  `dealDefaultKnockback` — every hit ALSO adds 0.4
  (`LivingEntity.java:1380-1394`; `knockback :1748-1763` =
  current/2 − normalize(source−this)×0.4; the vy pop-up branch needs
  onGround — the NoAI blaze rows show on_ground false) — the throw `push`
  is additive in the same direction → the adult row spans ≈[0.59,1.1]
  (round-3 H1 measured 1.207 = knockback+throw+collision). FIXED R9:
  combined band constants + the clean-state victim cell. Traps #20/#22.
- **D10 (round-3 probe, FIXTURE)**: H7/H12 `@e[name=HgK1]` notfound —
  the summon NBT `CustomName:'"HgK1"'` wrapped the component string in an
  extra quote layer: the entity's plain name became `"HgK1"` WITH literal
  quote chars (H6's dump: wire-2 `String("\"HgP\"")`) → the selector
  never matched. FIXED R9: wave-1's proven `CustomName:"HgK1"` form
  (`edge_tax_monsters_piglin_core.rs:1492`). Trap #21.
- **D11 (round-3 probe, DERIVATION)**: H2/H9 "babies never throw"
  negative (`norm3 < 0.1`) caught the knockback row itself ([0.399,0,0]
  — every hit lands one). FIXED R9: `norm3 < 0.55` (the knockback 0.4
  stays under; any throw row ≥ 0.597 is caught).
- **D12 (round-3 probe, TIMING)**: all brain-timing windows were tuned to
  single-seed draws — the stock server seed is RANDOM per session (round-1
  vs round-3 Login rows differ) and every sensor first-fires at
  `nextInt(scanRate=20)` (`Sensor.java:26-40`) → H4's 10t ON predicate
  deadlocked (the baby's sensor drew late), H1/H2's 20t hit windows timed
  out. FIXED R9: all sensor-gated windows ≥45t (one full sensor period +
  margin); the second-hit windows cover first+interval. Trap #19.
- **D13 (round-4 probe, FIXTURE GEOMETRY — REVERTED)**: the D9 clean-state
  attempt moved the victim to a 0.7-gap bbox-OVERLAPPING cell — spawn
  separation + repeated collision pushed the blaze to 0.66 before the hit
  (the row landed at 0.264 = v0/2 − knockback + throw). Then the 1-block
  cell (gap 0.25) STILL failed round-4: the idle-wander drift reached the
  victim (row 0.44 diagonal). FIXED R10: the 1.5-block cell (gap 0.75 —
  wander-proof, reach-safe) → H1/H9 rows clean. Traps #22/#24.
- **D14 (round-5 probe, PREMISE — RESOLVED)**: H2's re-arm-hit premise was
  structurally impossible — `wasHurtBy` sends BABY hoglins to
  `retreatFromNearestTarget`, never `maybeRetaliate` (rounds 1-4 timed out
  on this). FIXED R10: the op stands adjacent as the auto-agro victim
  (`OP_M_BABY`), `MeleeAttack.create(15)` hits the op; the blaze fixture is
  removed from H2. Trap #23.
- **D15 (round-5 probe, FIXTURE — RESOLVED)**: the op's passive regen
  (food 20) erased the second 0.5 (19.5 → 20.0 between the Δ16 hits —
  probe r5b). FIXED R10: `/gamerule natural_health_regeneration false`
  before the mark (snake_case id; parameterized success key — probe
  r5c/r5d/r5e). H2 probe GREEN (probe-r5f-h2.log). Trap #24.
- **D16 (round-4 shard, TIMING — RESOLVED)**: H12's baby zero-orb negative
  caught the adult's late {1,1} orb merge (t41, after the 30t removal
  await). FIXED R10: `steps(b, 20)` settle before the baby mark. Trap #25.
- **D17 (round-5/6 probe, FALSE CONTRACT — RESOLVED)**: H12's baby
  zero-orb negative asserted a gate vanilla does not have — the base
  `!isBaby()` is overridden TRUE by `Monster :121` for every Monster
  descendant. The observed [3,1,1]+flesh WAS vanilla. FIXED R11: the baby
  section asserts the SAME positive law as the adult (renamed
  `zoglin_kill_matrix_adult_baby_xp5_flesh`); spawn-time health law
  (both 40.0) asserted first. Trap #26. Probe-r6e GREEN.
- **D18 (round-6 probe, RACE — RESOLVED)**: H6 phase-1's two-observable
  pacify predicate deadlocked on the silent-preempt seed; phase-2's flag
  reads assumed a post-hit row (the flicker no-op case emits none). FIXED
  R11: silent-path disjunct + pre-hit-state disjunct + full-window reads +
  C's angry ≥1 (ambient cadence). Trap #27 (extends #17). Probe-r6d GREEN.
- **D19 (round-6 shard, STALE-MEMORY RE-PACIFY — RESOLVED)**: H6's phase-2
  hit at fill+2t landed while the stale NEAREST_REPELLENT (sensor refresh
  ≤20t, random phase) was still present → `BecomePassiveIfMemoryPresent`
  re-pacified P between the hit and the first flag sync (dump: angry t42 →
  re-pacify → steps t45+, zero ON rows); probe-r6d had passed only on a
  lucky sensor phase. FIXED R12: 25t stone-wall LOS hold (> the 20t worst
  case) before the hit; wall down 2t before it (maybeRetaliate's
  isEntityAttackable checks LOS). Trap #28. 3× probe-r7b on final bytes.
- **D20 (round-7 shard, FALSE CONTRACT-ADJACENT — RESOLVED)**: H12's baby
  orb sum-5 assert ignored vanilla's own 1/40 spawn-time merge absorption
  (round-7 seed: [1,3] sum 4 — the third [1] chunk absorbed into its
  sibling, no AddEntity row). FIXED R13: sum ∈ {4,5} with the exact shapes
  ([3,1,1] / [3,1]) on ALL THREE 5-XP sections (H7 adult, H12 adult, H12
  baby — identical exposure). Trap #30. H7 baby's single [3] chunk keeps
  count==1 — absorption would need the adult's [3] orb within 1.0³ of the
  baby's death (cells 5+ apart — geometrically excluded; documented as an
  uncovered branch).
- **D21 (round-7 shard, OVERFIT BAND — RESOLVED)**: H8's hit-tick row was
  a pure-push row (0.465 × vy 0.372) rejected by the composite band
  [0.597,1.1). FIXED R13: union band [0.18,1.12] × vy [0,0.5] + explicit
  kb-only exclusion (trap #29). H1 same predicate.
- **Gate-2 uniform D1 ×13** (hoglin/zoglin ∉ MobKind → summon refusal at
  `edge_spawn_support.rs:356`): the accepted MISSING-FUNCTIONALITY mask —
  not a defect of this slice (stock-only witnesses carry the contract).

## Oracle gaps (investigated, NOT asserted — with mechanism)

- NAUSEA 200-t conversion leg (H3): wave-1 P3 oracle gap —
  UpdateMobEffect is never tracker-broadcast to mobs
  (`ServerPlayer.java:1850-1853` pattern) — CITED, not re-derived.
- `Zoglin.hurtServer :189` return-true leg: memory/return internals — no
  direct wire row (the ATTACK_TARGET arming IS asserted — H11).
- PACIFIED / ATTACK_TARGET / AVOID_TARGET / NEAREST_REPELLENT memory
  expiries: brain-internal (the transitions + sounds are the observables).
- Repellent walk-away (SetWalkTargetAwayFrom): brain-internal WALK_TARGET
  (wave-1 trap #7 pattern).
- Ambient/step sounds: RNG `Mob.baseTick :322-331` cadence (wave-1
  exclusion).
- `removeWhenFarAway` despawn (hoglin override `Hoglin.java:204-206`
  always-true; zoglin inherits the Mob default `Mob.java:745-747` —
  behaviorally IDENTICAL): the instant-despawn path
  (`Mob.checkDespawn :753-780`, MONSTER 128 — `MobCategory.java:8`) is
  wire-CONFOUNDED with untrack/chunk-unload removal (both emit
  RemoveEntities) → no discriminating row exists.
- Fire-immunity behavior rows: dedup `attributes_matrix.rs:380` path
  (`EntityTypes.java:348` `fireImmune()` — zoglin yes / hoglin no).
- Shield-blocked throw (`blockedByItem` `Hoglin.java:110-115` /
  `Zoglin.java:168-173` — adult blocked hits STILL throw): needs a
  shield-block fixture pair (client block-state ack) — not cheap; the
  adult throw branch is covered positively (H1/H8).
- NETHER zombification gate: `the_nether.json:11` — no
  dimension-switch fixture (wave-1 P3 exclusion, same citation).
- Celebrate/hunt tail (piglin-side: hoglin death → CELEBRATE_LOCATION
  300, dance ⊆ hoglin-kill invariant, StartHuntingHoglin re-arm):
  OPTIONAL wave-2 tail — SKIPPED for step budget; recorded.

## Not yet covered (investigated or known, no test)

- The wave-2 OPTIONAL celebrate/hunt tail (above).
- Hoglin RIDE/baby-riding interactions (piglin rides baby hoglin —
  `Piglin.java:394-407` — wave-1 excluded; cross-family, not cheap).
- Hoglin breeding (HOGLIN_FOOD tag / AnimalMakeLove `HoglinAi.java:70`):
  breed-area scope (`entities-edge_breed*` family), not this slice.

## Negative / mutation validation evidence

- **Gate-3 (stock shard, FINAL — round-8)**: 13/13 PASSED, rc=0,
  `--ignored --test-threads=1`, `VL_REFERENCE_ROOT=<main>`, 301.03s —
  `scratchpad/entities/logs/round-8-gate3-stock.log`. Rounds 4-7 each
  ended 11/2 with every red root-caused and probe-green BEFORE the final
  shard (probes r5f, r6d, r6e, r7×3, r7b×3, r8×3); the round-7 pair
  (H12 sum-4 = vanilla's own 1/40 merge absorption; H8 pure-push row vs
  the overfit composite band) is D20/D21, fixed R13 (traps #29-#30).
- **Gate-2 (SmolMC self-check + uniform D1)**: rc=101 — self-check `ok`;
  13/13 scenario panics ALL at `edge_spawn_support.rs:356`
  (`commands.summon.failed` — hoglin/zoglin absent from BOTH the MobKind
  roster (`replication/mobs.rs`, 6 mobs) and the summon handler roster
  (`commands/handlers.rs` `summed()`)); 13 stock witnesses ignored —
  `scratchpad/entities/logs/round-8-gate2-smolmc.log`. The D1 mask is the
  accepted MISSING-FUNCTIONALITY class (wave-1 pattern) — NOT weakened;
  the stock witnesses carry the contract.
- **Gate-4 (mutation, throwaway copy `ent-hoglin-mut`)**: M1 (support
  `ADULT_INTERVAL_GAP` 41→42) CAUGHT by
  `stock_hoglin_melee_adult_event4_sound_damage_3_8_throw_interval41`
  (rc=101 — the Δ41 exact assert can never match 42); M2 (core
  `(f - 40.0).abs()`→`(f - 20.0).abs()`, H5/H12 pairing literal) CAUGHT
  by `stock_zoglin_wire_pairing_health40_baby16_ends_at_16` (rc=101 —
  the wire-9 40.0 assert can never match 20.0). Authoring bytes verified
  unchanged after each form (`shasum -c` vs the per-run baseline);
  throwaway copy deleted — `gate4-m1-stdout.log`, `gate4-m2-stdout.log`,
  witness logs `gate4-mutation-M1.log`, `gate4-mutation-M2.log`.
- **Staging**: `staging/entities/MANIFEST.txt` (sha256, copy-relative
  paths; `shasum -c` from the copy root OK ×3); build lock
  `scratchpad/entities/build.lock` (serial discipline — one cargo
  invocation at a time against `target/vanilla-likeness-opt`). No
  production, existing-test, shared-harness, or main-checkout edit; all
  tests remain **Awaiting validation** (parent alone integrates).
