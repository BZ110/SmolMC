# Combat edge cases: mobs attacking players, and difficulty

Module: `crates/sessions/src/vanilla_likeness/combat/edge_mobs_*.rs`
(`edge_mobs_support.rs`, `edge_mobs_zombie.rs`, `edge_mobs_skeleton.rs`,
`edge_mobs_explosions.rs`)
Run: `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_mobs`
Stock witnesses: `VL_REFERENCE_ROOT=<repo> scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_mobs -- --ignored --test-threads=2`
Status of every test: **awaiting independent validation**.

Result on the snapshot used for authoring (isolated copy
`${VL_WORK_DIR:-/tmp/vl-work}/combat-mobs`, 2026-12-07): **42 SmolMC tests, 8 pass, 34
fail** (identical failure set in three consecutive runs); **38 stock witnesses, 38 pass**. 24 of the 34 SmolMC failures
are fixture failures (MISSING): 21 cannot change the difficulty (no
operator grant) and 3 cannot summon a configured mob (NoAI/ignited/held item).

Every scenario except the three window tests is written once and run on both
backends through `harness::backend::Backend` (macro `dual!`): the SmolMC test
`<name>` and the stock witness `stock_<name>` execute the same code and
assertions.

## Environment and traps found while tracing

- `/summon <type> <pos> <nbt>` calls `SummonCommand.createEntity` with
  `finalize = false`, so no `finalizeSpawn`: no random zombie weapon
  (`Zombie.populateDefaultEquipmentSlots`: 1 % / 5 % on HARD iron
  sword/spear/shovel), no baby roll, no random knockback-resistance or
  leader bonus. A naturally initialised zombie's damage is therefore not
  deterministic for every seed. Stock witnesses always pass NBT
  (`{PersistenceRequired:1b}`), and SmolMC zombies are checked to have an
  empty main hand (`ClientboundSetEquipmentPacket`). A skeleton gets its bow
  only from `finalizeSpawn`, so the stock witness passes it in
  `equipment.mainhand`.
- `AbstractSkeleton.reassessWeaponGoal` fixes the bow interval when the
  skeleton is created/loaded/re-equipped. A later `/difficulty` change does
  not change it (`skeleton_interval_not_updated_by_difficulty_change`).
- The bow cadence is `20 + minAttackInterval`, not the interval alone: the
  goal waits `attackIntervalMin` ticks after a shot, then draws for 20 ticks
  (`getTicksUsingItem() >= 20`). 60 ticks on EASY/NORMAL, 40 on HARD.
- `Player.hurtServer` scales before `LivingEntity.hurtServer`, so the damage
  window (`lastHurt`), shield blocking and shield wear all see the scaled
  value. On EASY a zombie's 2.5 is below the shield wear threshold 3 (no
  wear), on NORMAL it wears 4, on HARD 5.
- A creeper blast and a TNT primed by a player are both `player_explosion`
  (`DamageSources.explosion(direct, Explosion.getIndirectSourceEntity)`: the
  indirect source of a LivingEntity is itself, of PrimedTnt its owner), not
  `explosion`.
- Explosions can be blocked by a shield (`#bypasses_shield` lists no
  explosion type; the source position is the direct entity), and the wear is
  `floor(1 + scaled damage)` (stock-confirmed: 13 for 12.93).
- Exposure: with the explosion center at or above the ground (y ≥ 64) on
  flat terrain every `getSeenPercent` ray is a MISS (`AABB.clip` accepts a
  face only for `0 < s < 1`; rays touch the grass top only at an end point).
  Stock-confirmed by exact health values.
- PEACEFUL is observable for `always`-scaled damage only with a non-hostile
  source: hostile mobs are discarded (`Mob.checkDespawn`) and `/summon`
  refuses them. The player's own TNT is used (`player_explosion`, always).
- `ZombieAttackGoal.tick` overrides the aggressive flag every tick: arms are
  raised only while `ticksUntilNextAttack < 10` (from 11 ticks after a hit)
  and lowered by each hit. (A first draft assumed MeleeAttackGoal's
  `setAggressive(true)` persists; the stock witness refuted it.)
- The server-side motion of a stationary victim is not zero on stock, so
  the knockback a mob hit sends (`old/2 − 0.4·u`) is not predictable from
  the geometry: stock sent (−0.218, 0.275, 0) for a zombie on the +x side.
  (A first draft asserted |horizontal| ≥ 0.4; the stock witness refuted it.)
- A player ticks in the level entity list before mobs that were added later,
  so a mob hit in tick T is followed by the player's own decrement only in
  T + 1: an attack handled `k` ticks after the hit sees `damageCooldownTime =
  20 − k`.
- SmolMC never sends `ClientboundChangeDifficultyPacket`. The EASY scenarios
  therefore rely on the vanilla dedicated default (EASY) on SmolMC; the stock
  witnesses check ChangeDifficulty(1) at join.

## Coverage

| Mechanic | Vanilla source (`unz/net/minecraft/...`) | Tests | Boundaries / paths covered |
| --- | --- | --- | --- |
| Zombie melee damage per difficulty | `monster/zombie/Zombie.createAttributes`, `Mob.doHurtTarget`, `player/Player.hurtServer`, `damage_type/mob_attack.json` | `edge_mobs_zombie::zombie_first_hit_{easy,normal,hard}` | 17.5 / 17.0 / 15.5; DamageEvent (mob_attack, zombie, zombie); SwingAnimation in the hit tick |
| Melee interval | `ai/goal/MeleeAttackGoal` (`resetAttackCooldown` 20, `adjustedTickDelay`) | `zombie_second_hit_after_20_ticks_{easy,normal,hard}` | exactly 20 ticks; 15 / 14 / 11 after two hits |
| Mob knockback on player | `LivingEntity.dealDefaultKnockback`, `markHurt`, `ServerEntity.sendChanges` | `zombie_hit_sends_knockback_motion` | SetEntityMotion to the victim within 2 ticks (value: open question) |
| Creative target | `MeleeAttackGoal.canContinueToUse`/`stop`, `ZombieAttackGoal.tick`/`stop`, `Player.canBeSeenAsEnemy` | `zombie_stops_attacking_after_target_turns_creative` | no swing/hit for 60 ticks; arms raised 12 ticks after a hit, lowered ≤ 3 ticks after the switch |
| Held weapon and enchantment of a mob | `Mob.doHurtTarget`, `ToolMaterial.createSwordAttributes`, `enchantment/sharpness.json` | `iron_sword_zombie_first_hit_{easy,normal,hard}`, `sharpness_v_sword_zombie_first_hit_normal` | 8 → 15/12/8 health; Sharpness V 11 → 9 |
| Shield vs mob melee | `LivingEntity.applyItemBlocking`, `BlocksAttacks` (`Items.SHIELD`) | `shield_blocks_zombie_{easy_no_wear,normal_wear_4,hard_wear_5}` | threshold 3 below/at/above with scaled damage |
| Mob axe disables shield | `LivingEntity.getSecondsToDisableBlocking`, `Player.blockUsingItem`, `BlocksAttacks.disable` | `axe_zombie_disables_raised_shield_easy` | cooldown 100, wear 7, break sound |
| Shared damage window (mob then player) | `LivingEntity.hurtServer`, `ServerPlayer.tick` | `sword_9_ticks_after_zombie_hit_deals_difference`, `sword_10_ticks_after_zombie_hit_deals_full`, `fist_9_ticks_after_zombie_hit_rejected` | k = 9 / 10; stronger, weaker hit; nodamage sound |
| Skeleton cadence per difficulty | `AbstractSkeleton.reassessWeaponGoal`, `RangedBowAttackGoal.tick` | `skeleton_shot_interval_{easy_60,normal_60,hard_40}`, `skeleton_interval_not_updated_by_difficulty_change` | 60/60/40; EASY → HARD keeps 60 |
| Skeleton arrow velocity / inaccuracy | `AbstractSkeleton.performRangedAttack`, `RangedAttackMob.rangedAttackUncertainty`, `Projectile.getMovementToShoot` | `skeleton_arrow_launch_speed_{easy,normal,hard}` | speed bounds for uncertainty 10/6/2 |
| Skeleton arrow on player | `AbstractArrow.setBaseDamageFromMob`, `onHitEntity`, `Player.hurtServer` | `skeleton_arrow_hit_{easy,normal,hard}` | DamageEvent (arrow, skeleton, arrow); health-loss lattice per difficulty |
| Shield vs mob arrow | `LivingEntity.applyItemBlocking` | `shield_blocks_skeleton_arrow` | blocked, no DamageEvent |
| Creeper fuse | `monster/Creeper.tick`, `SwellGoal` | `creeper_explodes_29_ticks_after_primed_sound` | primed sound → Explode = 29 ticks, radius 3, creeper removed |
| Creeper explosion center | `Creeper.explodeCreeper` | `creeper_explosion_centered_on_its_feet` | y = feet (64.0) |
| Explosion damage per difficulty | `ServerExplosion.hurtEntities`/`getSeenPercent`, `ExplosionDamageCalculator.getEntityDamageAmount`, `DamageSources.explosion` | `creeper_blast_damage_{easy,normal,hard}`, `ignited_creeper_4_blocks_{easy,normal,hard}` | exact float from the observed center; fixed distance 4 → 13.833333 / 9.666667 / 4.5; death clamp; player_explosion attribution |
| Shield vs explosion | `LivingEntity.applyItemBlocking`, `BlocksAttacks.hurtBlockingItem` | `shield_blocks_creeper_blast_easy` | wear floor(1 + scaled) |
| PEACEFUL and `always` scaling | `Player.hurtServer`, `TntBlock.prime`, `PrimedTnt` | `peaceful_own_tnt_deals_no_damage`, `easy_own_tnt_damages_igniter` | PEACEFUL → no DamageEvent, 20 health; EASY control and attribution |
| Formula ports | as above | `edge_mobs_support::edge_mobs_formula_self_check` | scaling, explosion falloff, shield wear |

Already covered elsewhere and not duplicated: hostile mobs discarded on
PEACEFUL (`entities::mobs_deep::peaceful_difficulty_discards_hostile_zombie_but_keeps_cow`,
`entities::attributes_matrix::peaceful_difficulty_despawns_disallowed_monsters_and_keeps_allowed_mobs`),
zombie ignoring a creative player and pathing
(`entities::ai::zombie_navigates_around_solid_wall_and_ignores_creative_player`),
skeleton losing a creative target (`entities::ai_deep::skeleton_stops_shooting_when_target_switches_to_creative`),
creeper swell/abort/flint ignition and radius 3 vs 6
(`entities::ai`, `entities::ai_deep`, `entities::mobs_deep::creeper_normal_radius_3_vs_charged_powered_radius_6`),
husk hunger and stray slowness (`entities::mobs_deep::husk_inflicts_hunger_*`,
`stray_arrow_inflicts_slowness_for_600_ticks`; SmolMC cannot spawn either,
`MobKind::from_name` knows only cow/pig/sheep/zombie/skeleton/creeper).

## Defects

Repro: `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::<test>` in an isolated copy.

| ID | Class | Test(s) | Vanilla expectation (source) | Observed (SmolMC) | Repro |
| --- | --- | --- | --- | --- | --- |
| CMB-edge_mobs-01 | DISCREPANCY | `edge_mobs_zombie::zombie_first_hit_easy`, `zombie_second_hit_after_20_ticks_easy` | EASY scales `mob_attack`: min(3/2 + 1, 3) = 2.5 per hit (`Player.hurtServer`) | 3.0 per hit (17.0, then 14.0); the 20-tick interval is correct | `edge_mobs_zombie::zombie_first_hit_easy` |
| CMB-edge_mobs-02 | DISCREPANCY | `zombie_first_hit_easy` (after 01 is fixed), `edge_mobs_explosions::easy_own_tnt_damages_igniter`, `edge_mobs_skeleton::skeleton_arrow_hit_easy` | DamageEvent cause/direct = the attacking entities (`ClientboundDamageEventPacket(entity, source)`) | zombie melee: cause = direct = entity 0; own TNT: type `explosion` (9) with cause = direct = 0 instead of `player_explosion` (35), victim, TNT; skeleton arrow: direct = the skeleton, not the arrow | `edge_mobs_skeleton::skeleton_arrow_hit_easy` |
| CMB-edge_mobs-03 | DISCREPANCY | `sword_9_ticks_after_zombie_hit_deals_difference`, `fist_9_ticks_after_zombie_hit_rejected` | The damage window is per victim: a zombie hit sets `lastHurt` and `damageCooldownTime = 20`; a player hit 9 ticks later deals only the difference (or nothing) | Player hit after the zombie hit deals full damage (10 instead of 13; 16 instead of 17) | `edge_mobs_zombie::fist_9_ticks_after_zombie_hit_rejected` |
| CMB-edge_mobs-04 | DISCREPANCY | `shield_blocks_zombie_easy_no_wear` | A raised shield facing the zombie blocks its melee (`applyItemBlocking`) | Zombie hit lands through the raised shield (DamageEvent, health drop). Skeleton arrows are blocked (passes) | `edge_mobs_zombie::shield_blocks_zombie_easy_no_wear` |
| CMB-edge_mobs-05 | DISCREPANCY | `creeper_explosion_centered_on_its_feet`, `creeper_blast_damage_easy`, `shield_blocks_creeper_blast_easy` | Blast at the creeper's feet (`explodeCreeper`: getY()); damage `getEntityDamageAmount` scaled by EASY; shield wear floor(1 + scaled) | Center y = 64.49 (feet 64.0); even from SmolMC's own center the health is 9.572787 instead of 7.073843; shield wear 12 instead of 13. The 29-tick fuse and radius 3 are correct | `edge_mobs_explosions::creeper_explosion_centered_on_its_feet` |
| CMB-edge_mobs-06 | MISSING | 21 NORMAL/HARD/PEACEFUL tests (`*_normal*`, `*_hard*`, `peaceful_own_tnt_deals_no_damage`, `skeleton_interval_not_updated_by_difficulty_change`) | `/difficulty` (`DifficultyCommand`, gamemaster level) | `Server::set_difficulty` → `grant_operator`: no operator list or console source (fixture panic) | `edge_mobs_zombie::zombie_first_hit_hard` |
| CMB-edge_mobs-07 | MISSING | `ignited_creeper_4_blocks_easy`, `iron_sword_zombie_first_hit_easy`, `axe_zombie_disables_raised_shield_easy` (and the NORMAL/HARD/Sharpness rows behind 07) | `/summon` with NBT (`NoAI`, `ignited`, `equipment`) | `Service::spawn_mob` takes only a kind and a position | `edge_mobs_explosions::ignited_creeper_4_blocks_easy` |
| CMB-edge_mobs-08 | MISSING (not a test of this slice) | gate removed from the EASY scenarios | `PlayerList.placeNewPlayer` sends ChangeDifficulty(EASY) on join | No `ClientboundChangeDifficultyPacket` ever | see `survival::effects_matrix::easy_difficulty_starvation_stops_at_ten_health` |

The suite contains no CONCURRENT, ENV, INFRA or INVESTIGATE failures.

## Stock witness results

All 38 witnesses pass (`--ignored --test-threads=2`, 710 s for the full
set). Two expectations were wrong in the first draft and were corrected
from `unz` after the stock run, never weakened to match SmolMC:
`zombie_stops_attacking_after_target_turns_creative` (ZombieAttackGoal arm
raising, see traps) and the knockback test (non-zero server-side base
motion; the magnitude assertion was dropped and recorded as an open
question).

| Witness group | Result | What it confirms |
| --- | --- | --- |
| `stock_zombie_first_hit_{easy,normal,hard}`, `stock_zombie_second_hit_after_20_ticks_*` | 6 pass | 17.5/17/15.5, 20-tick cadence, mob_attack attribution, swing in the hit tick |
| `stock_iron_sword_zombie_first_hit_*`, `stock_sharpness_v_sword_zombie_first_hit_normal` | 4 pass | held-weapon modifier and Sharpness on mob melee, then scaling |
| `stock_shield_blocks_zombie_*`, `stock_axe_zombie_disables_raised_shield_easy` | 4 pass | wear 0/4/5 from scaled damage; axe cooldown 100, wear 7 |
| `stock_zombie_hit_sends_knockback_motion`, `stock_zombie_stops_attacking_after_target_turns_creative` | 2 pass | after the corrections above |
| `stock_skeleton_*` (11) | 11 pass | cadence 60/60/40, interval fixed at spawn, speed bounds, arrow lattice and attribution, shield vs arrow |
| `stock_creeper_*`, `stock_ignited_creeper_4_blocks_*`, `stock_shield_blocks_creeper_blast_easy` | 9 pass | 29-tick fuse, feet center, exposure 1, exact falloff and scaling, player_explosion, shield wear floor(1 + scaled) |
| `stock_peaceful_own_tnt_deals_no_damage`, `stock_easy_own_tnt_damages_igniter` | 2 pass | PEACEFUL zero for `always`, own-TNT attribution |

## Open questions and uncertainties

- Arrow damage per difficulty is asserted only as a lattice (EASY
  `min(r/2+1, r)`, NORMAL `r`, HARD `1.5·r` for an integer r). The raw r
  depends on two random draws (`triangle` base damage and inaccuracy) and on
  the strafing skeleton's distance, so no exact value or tight bound holds
  for every seed. A tighter rigorous bound would need the full arrow flight
  physics.
- The knockback value of a mob hit on a stationary player is not asserted:
  it depends on the server-side base motion, which stock showed to be
  non-zero (first zombie hit: (−0.218, 0.275, 0) on stock vs
  (−0.39998779, 0.34999695, 0) on SmolMC). Same open question as combat.md's
  "server players run travel physics" trap.
- On NORMAL/HARD an AI creeper that triggers within 3 blocks usually kills an
  unarmoured player, so `creeper_blast_damage_{normal,hard}` mostly assert the
  0-health clamp. The exact NORMAL/HARD falloff is covered by
  `ignited_creeper_4_blocks_*` (stock-only until SmolMC can summon configured
  mobs).
- `fist_9_ticks_after_zombie_hit_rejected` and the two sword window tests
  compute the expectation from A's health after the zombie hit (L = 20 − H)
  so that CMB-edge_mobs-01 does not mask the window behaviour. They have no
  stock witness: under `tick freeze` stock players keep ticking in real time
  while mobs only tick on `tick step`, so the 9/10-tick offset cannot be
  pinned (`pvp_support` driver handles player-only timing).

## Not yet covered (investigated or known, no test)

- Zombie fire spread (`Zombie.doHurtTarget`: burning, empty-handed zombie,
  `random < effectiveDifficulty·0.3`): random and needs a burning zombie.
- Fire Aspect / Knockback enchantments on mob weapons
  (`EnchantmentHelper.doPostAttackEffects`, `modifyKnockback`): need
  configured summons (stock-only today); only Sharpness is covered.
- Weapon durability of a mob's sword (`ItemStack.hurtEnemy` → SetEquipment
  damage 1): same fixture gap.
- Powered creeper (radius 6) damage: needs lightning or NBT `powered` (the
  radius itself is covered in `entities::mobs_deep`).
- Husk hunger / stray slowness / drowned / other hostile types: SmolMC
  cannot spawn them (existing `entities::mobs_deep` tests fail at
  `fixture_mob`).
- Spectator target: mobs never target spectators
  (`EntitySelector.NO_CREATIVE_OR_SPECTATOR`) and spectators are
  `abilities.invulnerable`; the spectator game mode is not available on
  SmolMC (combat CMB-26), and the creative case covers the same branch of
  `MeleeAttackGoal.canContinueToUse`.
- Zombie reinforcements (`SPAWN_REINFORCEMENTS_CHANCE`) and setLastHurtMob
  (no protocol-visible effect without a second mob's response).
- Exact own-TNT damage: the PrimedTnt horizontal launch is random
  (`PrimedTnt` constructor), so only attribution and the PEACEFUL zero are
  asserted.

## Negative / mutation validation evidence

The current SmolMC values fail the assertions they should fail, which shows
the tests detect wrong behaviour:
- unscaled EASY zombie damage (17.0 vs 17.5, 14.0 vs 15.0);
- anonymous or mis-attributed DamageEvents (cause 0, wrong damage type,
  skeleton as direct entity);
- a missing per-victim window (sword 10.0 vs 13.0, fist 16.0 vs 17.0);
- a raised explosion center (64.49) and wrong blast damage/wear.
Conversely the passing SmolMC tests (knockback motion sent, creative
target dropped, 60-tick bow cadence on EASY, arrow speed bounds, shield vs
arrow, 29-tick fuse, window end at 10 ticks) are confirmed by their stock
witnesses with the same code, so they are not vacuous.

## Harness issues and requests

- `Backend::summon_mob` always passes `{NoAI:1b}` on stock, which disables
  the AI under test; this slice uses its own `summon` helper with
  `{PersistenceRequired:1b}` instead.
- A SmolMC fixture for configured summons (NoAI, ignited, equipment) and a
  difficulty fixture independent of the operator gate would turn 24 MISSING
  failures into real verdicts.
