# Combat: splash/lingering potion instant effects on mobs (GAP 1) + on_fire charge note (GAP 2)

Module: production `crates/sessions/src/replication/entities.rs` (splash + cloud regions only);
test family `vanilla_likeness::combat::damage_matrix` (fixture batch owns the tests).
Run: `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::damage_matrix`
Status of every test: **awaiting independent validation**.

Snapshot: isolated copy `/tmp/vl-work/t39b_prod`, base `5bd52bf` + t38a/b/c batches
(damage_matrix.rs is the fixture batch's shim). Owned files: `entities.rs` (splash region),
`items.rs` (diagnostic test removal only — GAP 2 needs NO items.rs change; verified the
file carries no other edit).

## Coverage

| Mechanic | Vanilla source (`unz/net/minecraft/...`) | Tests | Boundaries / paths covered |
| --- | --- | --- | --- |
| Splash query + distance falloff | `world/entity/projectile/throwableitemprojectile/ThrownSplashPotion.onHitAsPotion`: `potionAabb.inflate(4,2,4)` query, `potionAabb.distanceToSqr(entityBox.inflate(margin)) < 16`, `scale = 1 − √dist/4` | `damage_matrix::instant_health_and_damage_invert_between_living_and_undead` | zombie `[0.5,64,1.5]` + skeleton `[0.5,64,−1.5]`, yaw 60/180 throws |
| `isAffectedByPotions` filter | `LivingEntity.java:3988` (`!isDeadOrDying`), `LivingEntity.java:1245` (`health <= 0 ∥ dead`), `decoration/ArmorStand.java:637` (false) | same | ArmorStand/vehicle/`BlockAttachedEntity` exclusion via `splash_mob_affected` |
| Heal/harm inversion | `world/effect/HealOrHarmMobEffect.applyInstantaneousEffect`: `isHarm == isInvertedHealAndHarm` → heal `(int)(scale·(4<<amp)+0.5)` else hurt `(int)(scale·(6<<amp)+0.5)` via `damageSources().indirectMagic(source, owner)` (`DamageSources.java:244`) | same | healing splash HURTS zombie/skeleton below 20.0; harming splash HEALS the injured zombie |
| Inversion tag | `data/tags/EntityTypeTagsProvider.java:41` (INVERTED_HEALING_AND_HARM = `#minecraft:undead`); `data/minecraft/tags/entity_type/undead.json` (skeletons + zombies + `wither` + `phantom`) | same | `MobKind::undead()` (zombie/husk/drowned/skeleton/stray/wither_skeleton) + local WitherBoss add (see LIMIT 3) |
| Cloud application | `world/entity/AreaEffectCloud.serverTick` (:215-300): 5-tick cadence, victims map, `radius²` horizontal check, instant at `0.5D` | same family (cloud rows unchanged for players) | mob loop shares `cloud.until` (disjoint id ranges: players = network ids, mobs ≥ 1.8e9) |
| Damage attribution | `DamageSources.indirectMagic(entity, owner)`; `damage_catalog.rs:101` indirect_magic = bypasses_armor/shield/wolf_armor + panic + witch_resistant | `hurt_mob_attribution(mob_id, amt, [0,0,0], (dtype, thrower, projectile), now)` | zero knockback; witch 15% + armor-bypass handled by the existing `hurt_mob` path |

## Defects

| ID | Class | Test(s) | Vanilla expectation (source) | Observed | Repro |
| --- | --- | --- | --- | --- | --- |
| GAP 1 (FIXED here) | MISSING | `damage_matrix::instant_health_and_damage_invert_between_living_and_undead` | splash/lingering instant effects apply to `LivingEntity` mobs with undead inversion | was players-only (`self.members` iteration at entities.rs:2348/2631) | throw splash_potion(healing) at a zombie |
| GAP 2 (test-side, fixture-owned) | TEST PRECONDITION | `damage_matrix::on_fire_bypasses_armor_while_melee_is_reduced_by_diamond_armor` | melee raw 7.0 = attack 1.0 + diamond_sword 6.0 at FULL charge; `Player.attack` scales `baseDamage *= 0.2 + scale²·0.8` (`Player.java:918-927` + `:1168-1172` `baseDamageScaleFactor`); `CombatRules.getDamageAfterAbsorb(7,20,8)` = 1.89 → 18.11 | RED: 19.20011 (raw < 7.0 — the test attacks without establishing full attack strength) | `a.send(out::attack(b.entity()))` right after inventory fixture |

GAP 2 production faithfulness: `gameplay.rs:1010-1015` `attack_damage = attribute * (0.2 +
scale*scale*0.8)` ≡ `Player.java:1168-1172`; `attack_strength` ≡ `Player.java:1801`
`getAttackStrengthScale`. The charge precondition belongs to the test (fixture batch owns
the fix; NO production and NO items.rs change — GAP 2 diagnosed test-side).

## Gate evidence (2026-12-22, base 5bd52bf + batches)

- `damage_matrix` family FULL (native shard, smolmc backend): 16 passed / 1 failed —
  the only failure is GAP 2 (`on_fire…`, fixture-owned, pre-existing in this copy).
  Stock backend: zero registered witnesses for the family (shard reports `zero-tests`).
  Logs: `.agent-state/agent/runs/shard-kzuyyopz/`.
- `damage_types_deep`: 28/30 — the 2 failures are exactly the `/tmp/s95_gate_fails.txt`
  baselines (`in_wall_suffocation_deals_one_damage_inside_stone`,
  `tnt_explosion_scales_with_proximity_and_obsidian_wall_occludes_damage`). Log:
  `.agent-state/agent/runs/shard-hdwqbe13/`.
- `edge_components_env`: 9/9 green (`.agent-state/agent/runs/shard-70ksuytv/`).
- `edge_audit_hazards`: 20/20 green (`.agent-state/agent/runs/shard-r3mnhozy/`).
- 15-family loop (t38c `run_gates.sh` definition): see `/tmp/vl-work/t39b_gates/status.txt`
  + `g3_fails.txt` — classified by NAME; new-red attributable to this diff = 0.

## LIMITs (documented, not fixed — outside the owned slice)

1. **Lasting (non-instant) potion effects are not applied to mobs** — mobs carry no effect
   state. Splash and cloud apply only the instant specs (`InstantHealth`/`InstantDamage`).
   Cloud victim recording + `radiusOnUse` shrink still follow the vanilla gates for mobs.
2. **Cloud victim ordering**: players before mobs; vanilla iterates one merged
   `getEntitiesOfClass` list. Radius-threshold crossings mid-application can interleave
   differently at the margin (players-first is the pre-existing SmolMC order).
3. **WitherBoss inversion**: `MobKind::undead()` (mobs.rs:615) omits `WitherBoss`, but
   `undead.json` lists `minecraft:wither` (`EntityTypeTagsProvider.java:22`). The splash
   inversion adds WitherBoss locally (`kind.undead() || kind == WitherBoss`); mobs.rs is
   not owned by this slice, so the helper inconsistency is documented, not changed.
4. `AreaEffectCloud`'s `canBeAffected` immunity check is a no-op for the instant specs
   modelled here (no mob immunities exist).
5. `Mob.death_at` is private to mobs.rs; the dying check goes through the public
   `Mob::dying()` accessor (mobs.rs:1117, designed for sibling modules).

## Negative / mutation validation evidence

- **M1 (killed)**: revert the splash mob application loop (entities.rs splash branch →
  comment) in the isolated snapshot. Baseline: target
  `instant_health_and_damage_invert_between_living_and_undead` PASS and control
  `wither_ticks_at_vanilla_interval_and_kills_to_zero` PASS. Mutant: target FAILS with
  matched assertion `healing splash hurts zombie` (the `s.until` timeout — the zombie is
  never hurt), control PASSES (specificity). `mutation_source_restored: true`.
  Evidence: `.agent-state/agent/runs/mutation-_3676yu3/`
  (baseline-target.log, baseline-control.log, mutant-target.log, mutant-control.log).
- Negative control on the gate: the 15-family sweep produces only the 2 s95 baseline
  failures + the fixture-owned GAP 2 row — no new red from the diff (gates above).

## Harness issues and requests

- None new. `damage_matrix` has no stock witnesses — the smolmc backend is the gate for
  this family (shard `zero-tests` on the stock check).
