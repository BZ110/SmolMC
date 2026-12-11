# Combat edge cases: configured mobs and mob-side combat follow-ups

Module: `crates/sessions/src/vanilla_likeness/combat/edge_mobcfg_*.rs`
(`edge_mobcfg_support.rs`, `edge_mobcfg_weapons.rs`, `edge_mobcfg_creeper.rs`,
`edge_mobcfg_targets.rs`, `edge_mobcfg_hostiles.rs`, `edge_mobcfg_sweep.rs`)
Run: `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_mobcfg`
Stock witnesses: `VL_REFERENCE_ROOT=<repo> scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_mobcfg -- --ignored --test-threads=2`
Status of every test: **awaiting independent validation**.

## STATUS (final, 2026-12-08)

- Copy `${VL_WORK_DIR:-/tmp/vl-work}/combat-mobcfg`: the full combat shard compiles with
  main's current `combat/mod.rs` (the six `edge_mobcfg_*` lines are already
  registered in main, unchanged file names).
- SmolMC tests: **73** run (71 SmolMC scenarios + 2 formula anchor tests):
  **4 pass** (`edge_mobcfg_support_anchors`, `edge_mobcfg_creeper_anchors`,
  `creeper_ignores_creative`, `skeleton_ignores_creative`), **69 fail**
  (almost all at a MISSING fixture, see Defects).
- Stock witnesses: **69 authored, 69 pass** on stock vanilla 26.3 (see
  "Stock witness results" for the fixes the first run forced).
- Added in this session (the remaining planned rows): vindicator with an
  iron axe (EASY/NORMAL/HARD + axe-vs-shield on EASY), elder guardian beam
  (EASY/NORMAL/HARD), wither skull on a player (owned EASY/NORMAL/HARD,
  owner-less NORMAL).

## Traps found while tracing (new)

- **Mob weapons never wear.** `Mob.doHurtTarget` calls only
  `ItemStack.hurtEnemy` (no durability); the `Weapon.itemDamagePerAttack`
  cost is in `ItemStack.postHurtEnemy`, which only `Player.attack` calls.
  The brief's "mob sword/axe durability on hit" is therefore a negative
  test (no SetEquipment, no damage component).
- **Player-side timers run in real time on stock.** `ServerPlayer.tick`
  (damage window) and `ServerPlayer.doTick` (fire, effects, travel; called
  from `ServerGamePacketListenerImpl.tickPlayer` after the levels) are not
  frozen by `tick freeze` (`TickRateManager.isEntityFrozen` exempts
  players). Dual scenarios therefore assert counts and ordered SetHealth
  sequences for fire/wither ticks, never tick offsets; exact offsets are
  SmolMC-only tests (`fire_aspect_1_zombie_fire_ticks_exact`,
  `two_zombies_share_one_damage_window`).
- **Same-tick fire/effect rejection.** A mob hit in the level phase of tick
  T is followed by the victim's `baseTick` in the connection phase of the
  same T: an ignition (Fire Aspect, small fireball) or effect (wither) whose
  remaining ticks are a multiple of the interval is applied at once and
  rejected by the window the hit just opened (1.0 ≤ lastHurt). Counts:
  Fire Aspect I → 3 accepted fire ticks, II → 7; small fireball (100) → 4;
  wither 200 → 4.
- **Mob-hit knockback is sent after one travel step.** `markHurt` sets
  `syncVelocity`; `ServerEntity.sendChanges` runs at the start of the next
  tick's `ChunkMap` pass, after the victim's `doTick` travel. Sent motion =
  travel(knockback(...)): x·(0.6F·0.91F), (y − 0.08)·0.98F. This resolves
  the wave-1 open question on mob knockback values.
- **Husk on EASY** adds a 0-tick Hunger (`140·(int)0.375…`), which vanilla
  still sends (UpdateMobEffect duration 0) and removes on the next effect
  tick.
- **Guardian beam**: magic 1 (+2 HARD) and then `mob_attack` 6 in the same
  tick; the second lands inside the first's window, so the total is
  scaled(6) with a single DamageEvent (indirect_magic). The elder (+2 magic,
  melee 8, 60 ticks) behaves the same way: total scaled(8). Stock-confirmed.
- **`/summon` centre-corrects integer x/z** (`Vec3Argument.vec3()` →
  `WorldCoordinates.parseDouble(…, centerCorrect = true)`): `13` becomes
  13.5 (y is not corrected). The harness formats f64 with `{}`, so a
  position like `[13.0, 64.0, 0.5]` is sent as `13 64 0.5` and lands at
  x 13.5 on stock while SmolMC's fixture uses 13.0. Never use integral x/z
  in summon positions (stock disproved the first 12.5-block creeper row).
- **A wither skull explodes in the tick it hits** (`WitherSkull.onHit`,
  radius 1, after `onHitEntity`). With griefing, a wither rose planted by
  that kill is broken in the same tick (stock: only the final air
  BlockUpdate plus a block-drop item); the planted-rose row kills with
  `/damage … minecraft:wither_skull by <wither>` instead. On a player the
  explosion lands inside the skull's window (no second DamageEvent; it adds
  only the difference: stock NORMAL 20 → 11.449158).
- **Item-entity data is re-sent**: an ItemEntity's stack (data 8) arrives
  with AddEntity and again with later updates, so count distinct entity
  ids, never EntityData packets.
- **Mobs keep attacking during a watch window**: a zombie blocked by a
  shield attacks again 20 ticks later; per-hit wear must be multiplied by
  the number of `item.shield.block` sounds (stock: 2 blocks, wear 12).

## Coverage

| Mechanic | Vanilla source (`unz/net/minecraft/...`) | Tests (SmolMC / `stock_*`) | Boundaries |
| --- | --- | --- | --- |
| Fire Aspect I/II on a mob weapon | `Mob.doHurtTarget`, `EnchantmentHelper.doPostAttackEffects`, `enchantment/fire_aspect.json`, `Ignite`, `Entity.baseTick` | `edge_mobcfg_weapons::fire_aspect_{1,2}_zombie_ignites_victim`, `fire_aspect_1_zombie_fire_ticks_exact` (SmolMC-only) | 3 / 7 accepted fire ticks; SetHealth 15→12 / 15→8; flag set T+1, clear T+80 |
| Knockback 0/I/II on mob weapon | `LivingEntity.getKnockback`, `causeExtraKnockback`, `knockback`, `travelInAir`, `aiStep`, `ServerEntity.sendChanges` | `zombie_knockback_motion_exact`, `knockback_{1,2}_zombie_motion` | (−0.2184, 0.27516, 0), (−0.3822, 0.3136, 0), (−0.6552, 0.3136, 0) |
| Mob weapon durability | `ItemStack.hurtEnemy` vs `postHurtEnemy`, `LivingEntity.detectEquipmentUpdates` | `zombie_iron_{sword,axe}_never_wears` | no SetEquipment after hit; 2 hits 10.0 / 7.0 |
| Blocked hit has no post-attack effect | `LivingEntity.hurtServer` (`success`), `Mob.doHurtTarget` | `fire_aspect_zombie_blocked_by_shield_no_fire` | no fire flag, wear 6 per blocked hit |
| Mob axe disables shield per difficulty | `getSecondsToDisableBlocking`, `BlocksAttacks.disable` | `axe_zombie_disables_shield_{normal_wear_12,hard_wear_17}` | cooldown 100, wear 12/17 |
| Fire Aspect on fire-immune mobs | `Entity.baseTick` (`clearFire`), `EntityTypes` `.fireImmune()` | `fire_aspect_does_not_burn_{blaze,wither_skeleton}` | health 13, no fire flag, no on_fire |
| Powered creeper per difficulty | `Creeper.explodeCreeper`, `ServerExplosion.hurtEntities`, `ExplosionDamageCalculator` | `edge_mobcfg_creeper::powered_creeper_10_blocks_{easy,normal,hard}` | 14.416667 / 10.833333 / ≈6.25 |
| 2·radius edge | `ServerExplosion.hurtEntities` (`dist <= 1`) | `powered_creeper_exactly_12_blocks_deals_1`, `powered_creeper_12_25_blocks_no_damage`, `unpowered_creeper_10_blocks_no_damage` | 12.0 → 1.0; 12.25 → 0; unpowered 10 → 0 |
| Shield vs powered blast | `applyItemBlocking`, `BlocksAttacks` | `shield_blocks_powered_creeper_wear_6` | wear 6 |
| Fuse / ExplosionRadius NBT | `Creeper.readAdditionalSaveData`, `tick` | `creeper_fuse_10_explodes_9_ticks_after_primed`, `creeper_explosion_radius_1_powered_is_2` | 9 ticks; radius 2 |
| Spectator / creative targets | `TargetingConditions.test`, `LivingEntity.canBeSeenByAnyone`, `Player.canBeSeenAsEnemy`, `SwellGoal` | `edge_mobcfg_targets::{zombie,skeleton,creeper}_ignores_spectator`, `{creeper,skeleton}_ignores_creative` | 160 ticks: no hit, swing, arrow, primed, aggressive flag |
| Window shared by two mobs | `LivingEntity.hurtServer`, `MeleeAttackGoal.checkAndPerformAttack` | `two_zombies_share_one_damage_window` (SmolMC-only) | gaps ≥ 10, health = 20 − n·L, swing ⇒ hit in [t−9, t] |
| Wither skeleton per difficulty | `WitherSkeleton.doHurtTarget`, `AbstractSkeleton.createAttributes`, `WitherMobEffect`, `MobEffectInstance.tickServer` | `edge_mobcfg_hostiles::wither_skeleton_hit_{easy,normal,hard}` | 18/18/17; wither (0, 200); 4 wither ticks |
| Husk hunger per difficulty | `Husk.doHurtTarget`, `DifficultyInstance.calculateDifficulty`, `LivingEntity.addEffect`/`tickEffects` | `husk_hunger_{easy_zero_ticks,normal_140,hard_280}` | 0 (+removal) / 140 / 280 |
| Drowned trident | `Drowned.performRangedAttack`, `ThrownTrident.onHitEntity`, `damage_type/trident.json` | `drowned_trident_{easy,normal,hard}` | 15 / 12 / 8, attribution |
| Blaze small fireball | `SmallFireball.onHitEntity`, `DamageSources.fireball` | `{blaze,unowned}_small_fireball_easy` | 16.5→12.5 / 15→11 (unattributed, unscaled) |
| Evoker fangs | `EvokerFangs.tick`/`dealDamageTo` | `unowned_evoker_fangs_{easy,hard}`, `evoker_fangs_{easy,normal,hard}` | +7 ticks; magic 14 unscaled; indirect 16/14/11 |
| Guardian spikes | `Guardian.hurtServer`, `tags/damage_type/avoids_guardian_thorns.json` | `guardian_spikes_{easy,normal,hard}` | 18 / 18 / 17 |
| Guardian beam | `Guardian.GuardianAttackGoal.tick` | `guardian_beam_{easy,normal,hard}` | +80 ticks; 16 / 14 / 11; one DamageEvent |
| Elder guardian beam | `GuardianAttackGoal.tick` (`elder`), `ElderGuardian.getAttackDuration`/`createAttributes` | `elder_guardian_beam_{easy,normal,hard}` | +60 ticks; 15 / 12 / 8; one DamageEvent |
| Wither skull on a player | `WitherSkull.onHitEntity`/`onHit`, `damage_type/{wither_skull,magic}.json` | `wither_skull_player_{easy_no_wither,normal_wither_200,hard_wither_800}`, `unowned_wither_skull_player_normal` | wither amp 1: none / 200 / 800; health ≤ 15 / 12 / 8 (explosion inside the window); owner-less magic 5 unscaled |
| Vindicator with an axe | `Vindicator.createAttributes`/`registerGoals`, `Mob.doHurtTarget`, `Items.IRON_AXE`, `ToolMaterial.IRON` | `edge_mobcfg_weapons::vindicator_iron_axe_{easy,normal,hard}`, `vindicator_axe_disables_shield_easy_wear_8` | 13 → 12.5 / 7.0 / 0.5; cooldown 100, wear 8 |
| Iron golem | `IronGolem.doHurtTarget` | `iron_golem_retaliation_damage_and_knockup` | lattice 15.25…8.25; knock-up y and horizontal length |
| Tamed wolf | `TamableAnimal.readAdditionalSaveData`, `OwnerHurtByTargetGoal`, `Wolf.wantsToAttack` | `tamed_wolf_bites_owners_attacker` | none before provocation; 17 after |
| Wither rose | `LivingEntity.die`/`createWitherRose`, `WitherSkull.onHitEntity`, `DamageCommand` | `wither_kill_plants_wither_rose`, `wither_kill_drops_rose_item_without_griefing`, `zombie_owned_skull_kill_no_rose` | block / item / none |
| Sweep bystander mobs | `Player.doSweepAttack`, `smite.json`, `bane_of_arthropods.json` | `edge_mobcfg_sweep::smite_5_sweep_{hurts_bystander_zombie_with_bonus,bystander_cow_no_bonus}`, `bane_{1,5}_sweep_*` | after_armor(13.5, 2); 9; spider 12.5 / 2.5; slowness 30 / [30, 70] |
| Density IV | `MaceItem.getAttackDamageBonus`, `density.json` | `density_four_at_two_blocks` | 18 → health 2 |

Already covered elsewhere and not duplicated: stray slowness 600
(`entities::mobs_deep::stray_arrow_inflicts_slowness_for_600_ticks`; checked:
a plain arrow item has no `POTION_DURATION_SCALE`, so 600 is right), creative
target switching for zombie/skeleton (wave 1, `entities::ai_deep`), the EASY
axe/shield row (wave 1), Density I/II/III/V (`pvp_mace`, `pvp_mace_tiers`).

## Defects (SmolMC, first-failure class)

Repro: `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_mobcfg_<file>::<test>`.

| ID | Class | Test(s) | Vanilla expectation (source) | Observed | Repro |
| --- | --- | --- | --- | --- | --- |
| CMB-edge_mobcfg-01 | DISCREPANCY | `edge_mobcfg_weapons::zombie_knockback_motion_exact` | Motion sent after the victim's travel step: (−0.2184, 0.27516, 0) (`ServerPlayer.doTick` → `travelInAir`, then `ServerEntity.sendChanges`) | (−0.39999, 0.34999, 0): pre-travel x and a y of 0.35 instead of min(0.4, −0.0392 + 0.4) | `…::zombie_knockback_motion_exact` |
| CMB-edge_mobcfg-02 | MISSING | `two_zombies_share_one_damage_window` | `MeleeAttackGoal.checkAndPerformAttack` swings (SwingAnimation) in every attack tick | no SwingAnimation at all from SmolMC zombies; the window invariants themselves (gaps ≥ 10, health = 20 − n·L) hold. Also L = 3.0 instead of 2.5 (CMB-edge_mobs-01) | `…::two_zombies_share_one_damage_window` |
| CMB-edge_mobcfg-03 | MISSING | 3 tests: `{zombie,skeleton,creeper}_ignores_spectator` | spectator game mode | `fixture_game_mode(3)` → `set_game_mode: InvalidRequest` | `…::zombie_ignores_spectator` |
| CMB-edge_mobs-07 (extended) | MISSING | 29 tests needing `/summon` with NBT (armed/enchanted zombies, axe vindicators, NoAI/ignited/powered/Fuse creepers, drowned, owned blaze/evoker/wither/zombie, fangs, fireballs, wither skulls, guardian, wolf with Owner) | `SummonCommand.createEntity` | `Service::spawn_mob` takes only kind + position | `…::powered_creeper_10_blocks_easy` |
| CMB-edge_mobs-06 (extended) | MISSING | 26 NORMAL/HARD rows | `/difficulty` | operator gate (`grant_operator`) | `…::wither_skeleton_hit_hard` |
| CMB-edge_mobcfg-04 | MISSING | `husk_hunger_easy_zero_ticks`, `wither_skeleton_hit_easy`, `iron_golem_*`, `guardian_beam_easy`, `elder_guardian_beam_easy` | husk, wither_skeleton, iron_golem, guardian, elder_guardian exist | `cannot spawn mob <kind>: InvalidRequest` | `…::wither_skeleton_hit_easy` |
| CMB-edge_enchant-01 (extended) | MISSING | 4 sweep rows, 2 fire-immune rows | creative-slot enchanted stacks keep `enchantments` | `PRECONDITION … got empty` | `…::smite_5_sweep_bystander_cow_no_bonus` |
| CMB-01 (extended) | MISSING | `density_four_at_two_blocks` | `Items.MACE` | `implementation cannot represent item mace` | `…::density_four_at_two_blocks` |
| (console) | MISSING | `wither_kill_drops_rose_item_without_griefing` (and every `kill_all` after a first-hit assertion, and the `/damage … by` kill of `wither_kill_plants_wither_rose` behind its summon) | console `/gamerule`, `/kill`, `/damage` | `Server::console` has no source | — |

Passing on SmolMC: `creeper_ignores_creative`, `skeleton_ignores_creative`,
plus the two anchor tests.

## Open questions

- `stock_elder_guardian_beam_hard` failed once in a 2-thread batch
  ("guardian beam damage not reached within 600 ticks") and passed when
  rerun alone. The elder sits on land and hops randomly
  (`Guardian.aiStep` out of water), and `GuardianAttackSelector` needs the
  target > 3 blocks away, so target acquisition can be delayed or lost;
  this is a scenario-geometry flake risk (stock-side), not a disproved
  expectation. A water arena would remove it; the harness has no water
  fixture for SmolMC, so it was left on land. The guardian rows share the
  geometry and passed every run.
- `knockback_{1,2}` assume the zombie faces exactly −x when it hits
  (tolerance 1e-4); stock confirmed both.
- Husk rows assume stock game time < 72000 and a small inhabited time
  (fresh reference world per port); a reused work directory could raise
  the effective difficulty. Stock confirmed 0 / 140 / 280.
- The wither skull rows assert only an upper health bound because the
  skull's own explosion (same tick, inside the window) adds an amount that
  depends on the exact hit point (stock NORMAL: 20 → 11.449158).

## Not coverable / not covered (with reason)

- Zombie fire spread to the target (`Zombie.doHurtTarget`,
  `random < effectiveDifficulty·0.3`): RNG not usefully bounded at day 0.
- Charged-creeper skull drop: explicitly out of scope of this slice.
- Looting `equipment_drops`: probabilistic only.
- Mob Knockback/Fire Aspect on non-zombie wielders (skeleton melee,
  piglin): same `Mob.doHurtTarget` path as the zombie rows; not added
  (the slice's remaining-row list did not include them).
- Exact wither-tick offsets of the victim on stock: players are not
  frozen by `tick freeze`, so only counts/sequences are asserted there
  (exact offsets are SmolMC-only tests).

## Stock witness results (stock vanilla 26.3, `--test-threads=2`)

Final: **69 / 69 pass**.

- Run 1 (58 original witnesses): 54 pass, 4 failed; each failure was a
  test defect, fixed from `unz/`, never weakened:
  - `stock_powered_creeper_12_5_blocks_no_damage`: explosion centre
    13.5 vs 13.0 (`/summon` centre-corrects integer x/z). Moved to x 12.75
    (12.25 blocks) and renamed `…_12_25_blocks_no_damage`; passes. The
    same trap moved the Bane bystander spider from z 2.0 (stock 2.5) to
    1.99; both Bane rows re-pass.
  - `stock_wither_kill_plants_wither_rose`: the rose was planted and then
    broken by the skull's own explosion in the same tick. Now kills with
    `/damage … minecraft:wither_skull by <wither>`; passes (BlockUpdate
    wither_rose at the chicken's block).
  - `stock_wither_kill_drops_rose_item_without_griefing`: counted 2 rose
    items because the item's EntityData is re-sent; now counts distinct
    entities; passes.
  - `stock_fire_aspect_zombie_blocked_by_shield_no_fire`: shield damage 12
    = two blocked hits during the 30-tick watch; now 6 × blocked hits;
    passes (no fire flag confirmed).
- Run 2 (fixed + 11 new): vindicator ×4, elder EASY/NORMAL, skull EASY
  pass; skull NORMAL/HARD/owner-less failed because the victim's own
  wither ticks (real time on stock) appeared within the 5-tick window:
  the assertion now excludes `wither`-type DamageEvents and requires the
  skull's event first. Elder HARD: see Open questions.
- Run 3 (alone): skull ×4 and elder HARD pass.
- Confirmed derived values worth noting: mob-hit knockback after the
  victim's travel step (−0.2184, 0.27516, 0) and Knockback I/II;
  Fire Aspect I/II fire-tick counts 3 / 7; husk 0-tick hunger on EASY;
  guardian 80-tick and elder 60-tick beams; evoker fangs +7 ticks; spectator
  and creative targets ignored (so the two SmolMC passes are non-vacuous).

## Negative / mutation validation evidence

- SmolMC's knockback value (−0.4, 0.35) fails the exact-motion test, so the
  test distinguishes pre-travel from post-travel motion.
- The two-zombie window test passes its window invariants on SmolMC with
  the amount taken from the first hit, and fails on the missing swing and
  on the unscaled per-hit amount, so it does not hide behind CMB-edge_mobs-01.
- `creeper_ignores_creative` / `skeleton_ignores_creative` pass on SmolMC
  and on stock; their stock twins `*_ignores_spectator` share the
  scenario, and the aggressive-flag / swing / arrow / primed checks are
  the same ones that observe attacks in the other rows.
