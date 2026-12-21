# Combat edge slice: `edge_advancements_mobvictim` (arrow hits on MOB victims)

Module file: `crates/sessions/src/vanilla_likeness/combat/edge_advancements_mobvictim.rs`
Author: t33 (validator residual F83-1). Base: main `f6a89aa` (s86), isolated copy
`/tmp/vl-work/t33_advmob`. Status of every test: **awaiting independent validation**.

## Slice

s83 wired the `PLAYER_HURT_ENTITY` / `ENTITY_HURT_PLAYER` advancement triggers
into the PLAYER-victim arrow path (`replication/combat.rs::apply_arrow_hit` →
`arrow_advancement_triggers`). Fresh validator finding (V2): the arrow→MOB
branch (`replication/entities.rs`, the `else if self.mobs.entities.contains_key(&target)`
arm of the arrow tick loop) called `mob_hurt` with NO award, so shooting a cow/
zombie never granted Take Aim — while vanilla fires `PLAYER_HURT_ENTITY` for ANY
victim and `shoot_arrow.json` has no victim condition.

Production fix (this copy, owned region only):

- `replication/entities.rs` arrow→mob branch: snapshot `hanging` before the hit,
  capture `hurt = self.mob_hurt(...)`, then
  `if hurt && !hanging { self.arrow_advancement_triggers(if arrow.shooter == 0 { id } else { arrow.shooter }, target, arrow.trident, false); }`.
  `mob_hurt` false ⇔ a `LivingEntity.hurtServer` early return (dead / damage-cooldown
  rejection via `Mob::accepts_damage`), which fires no trigger in vanilla either.
  Hanging victims (item frame, glow item frame, painting, leash knot) are NOT
  LivingEntities (`decoration/ItemFrame.java` `hurtServer` →
  `decoration/BlockAttachedEntity.hurtServer`: kill + drop, no trigger) → never award.
- `replication/combat.rs`: one-line visibility `fn` → `pub(super) fn
  arrow_advancement_triggers` (s83 hunks untouched; broadcast gating and
  once-per-criterion semantics are the s83 machinery itself).

## Vanilla sources

| Path | Rule used |
| --- | --- |
| `world/entity/LivingEntity.java` `hurtServer` (:1254, trigger block ~:1368–1374) | `source.getEntity() instanceof ServerPlayer` fires `PLAYER_HURT_ENTITY` for ANY victim; early returns (invulnerable, dead/dying, fire-resist, `damage <= lastHurt` cooldown) fire none |
| `data/minecraft/advancement/adventure/shoot_arrow.json` | trigger `player_hurt_entity`; ONLY damage condition (direct entity `#minecraft:arrows` = arrow/spectral_arrow; damage type `#minecraft:is_projectile` incl. `minecraft:arrow`); NO victim condition |
| `advancements/triggers/PlayerHurtEntityTrigger.java` `TriggerInstance.matches` | optional `entity` condition absent → matches any victim |
| `server/PlayerAdvancements.java` `award` (~:218–243) | idempotent grant; announce only `!wasDone && isDone`, gated `announceToChat()` + `SHOW_ADVANCEMENT_MESSAGES`, `PlayerList.broadcastSystemMessage(component, false)` to ALL players |
| `world/entity/EntityTypes.java` `ZOMBIE` (0.6×1.95, eyeHeight 1.74); `monster/zombie/Zombie.java` `createAttributes` (ARMOR 2.0); `Mob.createMobAttributes` chain (20 HP) | zombie witness geometry/health precondition |
| `decoration/BlockAttachedEntity.hurtServer` (:97) | hanging victims: no `PLAYER_HURT_ENTITY` → award gate |

## Coverage table

| Mechanic | Vanilla source | Test | State |
| --- | --- | --- | --- |
| Arrow hit on mob victim announces Take Aim once (shooter + broadcast to all players) | `LivingEntity.hurtServer` + `shoot_arrow.json` + `PlayerAdvancements.award` | `arrow_hit_on_mob_announces_take_aim_once` (+ stock witness) | pre-fix RED proven, post-fix GREEN |
| No deflect announcement for a mob victim (`ENTITY_HURT_PLAYER` needs a player victim) | `EntityHurtPlayerTrigger` recipient check | same test, exact `seen_d == [TAKE_AIM]` | GREEN |
| Second (landed) hit silent — once per criterion | `PlayerAdvancements.award` `!wasDone && isDone` | same test round 1 (hit proven by strict health drop) | GREEN |
| Criterion state shared across victim kinds (player hit first → mob hit silent) | per-player `Progress` | `take_aim_criterion_is_shared_across_victim_kinds` (+ stock witness) | GREEN (also passes pre-fix by design — the player path alone satisfies it) |
| Hit actually landed (non-vacuity) | — | `tracked_health` strict decrease precondition before each announcement assertion | enforced |

## Defects

| ID | Class | Test(s) | Vanilla expectation + source | Observed (base f6a89aa) | Repro |
| --- | --- | --- | --- | --- | --- |
| CMB-AMV-01 | DISCREPANCY (fixed in this copy) | `arrow_hit_on_mob_announces_take_aim_once` | `LivingEntity.hurtServer` fires `PLAYER_HURT_ENTITY` for any victim; `shoot_arrow.json` has no victim condition → mob hit grants Take Aim | pre-fix: no announcement on a mob hit (witness RED: `left: []`); post-fix: GREEN | `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_advancements_mobvictim` |

## Negative control / mutation

`smolmc_mutation` refused this copy ("unsupported executable-mode change:
scripts/vanilla_likeness/test_agent_harness.py" — rsync artifact). Manual
equivalent: reverted the award hunk → witness FAILED with exactly
"shooter sees the mob-victim announcement / left: [] / right: [Take Aim]"
(`/tmp/vl-work/t33_advmob-prefix-red.log`, exit 101); restored hunk → SHA-256
match with the fixed bytes (`/tmp/vl-work/t33_fixed_hashes.txt` ==
`t33_restored_hashes.txt`) and GREEN re-run (`t33_advmob-postfix2.log`).

## Not yet covered (reason)

- Arrow vs ARMOR STAND victim: SmolMC's arrow→stand branch (`break_stand`) never
  models `ArmorStand.hurtServer` (pre-existing divergence; `ArmorStand extends
  LivingEntity` per `decoration/ArmorStand.java:56`, so vanilla would fire the
  trigger) — needs its own trace, out of this slice's owned region.
- Hanging-victim no-award gate: source-derived, no witness authored (frame-arrow
  scenario would add fixture surface; the gate is a negative-only guard).
- Owner-less arrow / mob-shooter (skeleton) arrows: award correctly inert via
  `members.contains_key(&shooter)`; unasserted.
- Exact arrow damage vs the zombie's 2 armor points: separate damage-matrix
  slice; this witness asserts strict decreases only.

## Gate results (this copy, base f6a89aa + fix; logs /tmp/vl-work/t33_gates, /tmp/vl-work/t33_flakes)

- Pre-fix RED / post-fix GREEN: see negative control above.
- pvp_scoreboard family: 6 passed, 0 failed, 6 ignored (both s83 arrow rows green).
- 14-family gate loop: new-red = 0 vs `/tmp/s86_gate_fails.txt`; only
  `damage_types_deep` fails (exit 101), exactly the 2 baseline rows
  (`in_wall_suffocation_deals_one_damage_inside_stone`,
  `tnt_explosion_scales_with_proximity_and_obsidian_wall_occludes_damage`).
- Full `vanilla_likeness::combat::`: 2637 passed, 33 failed, 959 ignored
  (256.55 s) vs `/tmp/s86_full_fails.txt` (31): the 2 extra failures are
  `edge_targets_special::unsent_marker_id_nodamage` and
  `edge_death_respawn::death_resets_time_since_death_not_rest` — both on the
  known flake list, both GREEN standalone (load flakes). No baseline row gone;
  t28's 4 corpse rows (`edge_effects_lifecycle::oozing_on_melee_death_spawns_two_slimes_twenty_ticks_later`,
  `oozing_spawns_two_slimes_when_the_corpse_is_removed`,
  `wind_charged_bursts_when_the_corpse_is_removed`,
  `edge_effects_stock::edge_effects_stock_oozing_wither_death`) remain red —
  copy-age (base f6a89aa predates t28's main fix), not this slice.
- Flake standalone list: `unsent_marker_id_nodamage` ✓,
  `death_resets_time_since_death_not_rest` ✓,
  `shield_blocks_skeleton_arrow` ✓,
  `lightning_at_easy_ignites_only_on_reflash` ✓,
  `skeleton_arrow_hit_easy` ✓, `pvp_shield_tools` family 154/154 ✓,
  dragon parts 6/6 ✓, `mob_death_drops_within_vanilla_loot_table_bounds` ✓.
  `husk_inflicts_hunger_on_melee_and_does_not_burn_in_daylight` FAILED
  deterministically (2 standalone runs, 0.8 s each) — recorded
  PRE-EXISTING in main `.agent-state/SESSION_STATE.md` ("husk_inflicts_hunger
  flake EXISTS"); entities-area row outside this slice's diff (arrow→mob
  branch only); no causal path from the production fix.
- Stock witnesses: 2/2 PASSED against unmodified vanilla 26.3
  (`VL_REFERENCE_ROOT=<main>`, `-- --ignored --test-threads=2`, 44.57 s,
  `/tmp/vl-work/t33_stock_witness.log`) — the expectations (mob hit grants
  Take Aim; criterion shared across victim kinds) are independently witnessed
  on stock.
