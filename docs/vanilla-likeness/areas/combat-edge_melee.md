# Combat edge cases: melee core (`edge_melee`)

Module: `crates/sessions/src/vanilla_likeness/combat/edge_melee_*.rs`
Run (SmolMC): `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_melee_`
Run (stock witnesses): `VL_REFERENCE_ROOT=<repo> scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_melee_ -- --ignored --test-threads=2`
Status of every test: **awaiting independent validation**.

Every scenario is one `async fn(&Backend, ...)`; the `dual_cases!` macro
(`edge_melee_support.rs`) generates a SmolMC test `edge_melee_<file>::<case>`
and a stock witness `edge_melee_<file>::stock::<case>` with the same body.
Tick-sensitive steps use the exact player-tick driver of `pvp_support`
(`begin_exact` … `end_exact`); on SmolMC it maps to the virtual clock. Every
move is followed by a ClientTickEnd in the same batch (vanilla disconnects on
two position packets without one: `handleMovePlayer`, `receivedPositionThisTick`).

| File | Content | SmolMC tests |
| --- | --- | --- |
| `edge_melee_support.rs` | `arena` (2–3 players, equipment, no regeneration, charge), `exact` driver wrapper, `dual_cases!`, ports: sweep speed limit, netherite knockback resistance, eye-to-box reach, resting motion | 1 unit test |
| `edge_melee_charge.rs` | Punch/attack ticker, same-gap hotbar and offhand switches, empty-slot switch, offhand weapons, Weakness zero damage, non-weapon charge, sweep and crit strength thresholds | 22 |
| `edge_melee_window.rs` | Damage-cooldown window: higher hit at 9/10, half-point crit difference, restarted window 9/10, mob 9-tick equal hit, mob half point, mob lower hit | 8 |
| `edge_melee_crit.rs` | Airborne without fall, STOP_SPRINTING, Slow Falling / Levitation reset timing, vine / twisting / weeping vines, open-air control | 11 |
| `edge_melee_sweep.rs` | Known-movement limit (walk, diagonal, Speed I, Slowness I, vertical-only, ClientTickEnd clearing), box inflation in y, distance² 9, every sword, non-sword items | 29 |
| `edge_melee_knockback.rs` | Netherite resistance 1–4 pieces, sprint bonus with resistance, observer sprint flag, zero horizontal offset, ATTACK_KNOCKBACK attribute, Knockback I, full resistance | 14 |
| `edge_melee_validation.rs` | Exact 6.0 reach, diagonal reach, crouching eye, ENTITY_INTERACTION_RANGE, world border, spectator target, arrow, experience orb, interaction entity, armor stands, removed entity | 18 |
| `edge_melee_weapons.rs` | Cow vs 16 weapon classes (damage + wear), 8 non-weapon items in PvP | 24 |

Totals: **126 SmolMC scenario tests (+1 arithmetic unit test), 126 stock witnesses.**

Result on the isolated copy (2026-12-07): SmolMC **73 pass, 53 fail** (plus
the unit test passing); the failure set was identical in three consecutive
runs. Stock **126 / 126 pass**.

## Coverage

| Mechanic | Vanilla source (`unz/net/minecraft/...`) | Tests | Boundaries / paths covered |
| --- | --- | --- | --- |
| Punch reset | `ServerGamePacketListenerImpl.handlePunch`, `Player.resetAttackStrengthTicker` | `charge::punch_*` | same gap (s 0.1), 4 ticks (s 0.9 weak), 5 ticks (strong) |
| Attribute timing on switches | `Player.tick` (super.tick → `LivingEntity.detectEquipmentUpdates` before `++attackStrengthTicker`), `handleSetCarriedItem`, `handlePlayerAction(SWAP_ITEM_WITH_OFFHAND)`, `Player.attack` (`getWeaponItem`, `isSweepAttack` reads the hand at attack time) | `charge::select_*`, `offhand_swap_*`, `empty_slot_*` | switch+attack in one gap uses OLD attributes and ticker with the NEW stack (both directions); switch away and back in one gap: no reset; empty slot k = 3 / 6 (ticker k−1); swap to dirt, identical sword (no reset), swap+attack same gap |
| Offhand/non-weapons | `ToolMaterial.createSwordAttributes` (MAINHAND group), `ItemStack.hurtEnemy`/`postHurtEnemy` (`DataComponents.WEAPON`) | `charge::offhand_sword_gives_fist_damage`, `weapons::pvp_*`, `weapons::cow_{stick,shears,bow,fishing_rod}`, `charge::stick_4_ticks_after_punch` | offhand sword ignored; stick, dirt ×64, shears, bow, fishing rod, flint and steel, shield, chestplate in hand: 1.0 damage, strong sound, no wear |
| Zero base damage | `Player.attack` (`if (baseDamage > 0.0F \|\| magicBoost > 0.0F)`), `MobEffects.WEAKNESS`, `RangedAttribute.sanitizeValue` | `charge::weakness_*` | fist and wooden sword (0: no sound, no event), stone sword (1.0) |
| Sweep / crit strength thresholds | `Player.attack` (`> 0.9F`), `doSweepAttack` (`× attackStrengthScale`) | `charge::sword_{10,11}_*`, `charge::{fist,axe}_*_falling_*` | sword 10/11 ticks after punch; fist 4/5 and axe 17/18 falling |
| Damage-cooldown window | `LivingEntity.hurtServer`, `ServerPlayer.tick`, `LivingEntity.baseTick` | `window::*` | higher hit at 9 (difference, no DamageEvent) / 10 (full); 0.5 difference crit keeps crit sound + Animate; window restarted by a full hit, 9/10; mob equal at 9, mob half point, mob weaker hit (NODAMAGE) |
| Crit disqualifiers | `Player.canCriticalAttack`, `Entity.checkFallDamage`, `handlePlayerPositionChange`, `LivingEntity.aiStep` (Slow Falling/Levitation reset), `LivingEntity.onClimbable`, `tags/block/climbable.json` | `crit::*` | airborne with fall distance 0 (no crit, no sweep); STOP_SPRINTING; fall kept across a tick (control); Slow Falling / Levitation same gap (crit) vs after a tick (no crit); vine, twisting vines, weeping vines; open-air control |
| Sweep movement limit | `Player.isSweepAttack` (`getSpeed() * 2.5`, `Mth.square`), `handlePlayerKnownMovement`, `handleClientTickEnd`, `MobEffects.SPEED/SLOWNESS` | `sweep::move_*`, `diagonal_*`, `speed_*`, `slowness_*`, `no_effect_*`, `vertical_only_*`, `extra_tick_end_*`, `known_movement_kept_*` | 0.25 sweeps (limit 0.2500000037²), 0.2500001 not; diagonal 0.17 / 0.18; Speed I 0.30 / 0.31; Slowness I 0.21 / 0.22 with control; y ignored; second ClientTickEnd clears movement |
| Sweep area | `doSweepAttack` (`inflate(1, 0.25, 1)`, `distanceToSqr < 9`, marker exclusion) | `sweep::bystander_*`, `validation::*armor_stand*` | bystander at y 66.0 (swept) / 66.5 (not); distance² exactly 9 (not) / 8.41 (swept); armor stand event 32 vs marker |
| Sweep item tag | `tags/item/swords.json` | `sweep::*_sword_sweeps`, `sweep::*_no_sweep` | 6 swords (diamond already covered), fist, stick, pickaxe, shovel, hoe, trident, mace |
| Knockback | `LivingEntity.knockback`/`dealDefaultKnockback`, `Player.causeExtraKnockback`, `LivingEntity.getKnockback`, `ArmorMaterials.NETHERITE`, `enchantment/knockback.json`, `Entity.markHurt` | `knockback::*` | resistance 1/2/3 pieces, sprint with 0/1/4 pieces, all on the resting motion (0, −0.08·0.98F, 0); observers see sprint cleared (full) / kept (weak); zero offset → random unit direction; ATTACK_KNOCKBACK 1 (±sprint), Knockback I (±sprint); resistance 1.0 → motion packet with the unchanged resting motion |
| handleAttack validation | `handleAttack`, `AttackRange.isInRange`, `WorldBorder.isWithinBounds(BlockPos)`, `Interaction.skipAttackInteraction`, `AbstractArrow.isAttackable`, `GameType.updatePlayerAbilities`, `Avatar.POSES` | `validation::*` | reach exactly 6.0 (inclusive) / +1 ulp; diagonal 5.94 / 6.01; standing vs crouching eye (5.81 / 6.14); interaction range 1 → 3.9 / 4.1; border size 5 (block 2 < 2.5 inside) / 4; spectator target NODAMAGE; stuck arrow and experience orb disconnect; interaction entity response 0 (silent) / 1 (NODAMAGE); removed mob id ignored |
| Weapon classes vs mobs | `Items.java`, `ToolMaterial.java`, `Weapon`, `AbstractCow.createAttributes` | `weapons::cow_*` | 4 swords, 2 axes, 2 pickaxes, 2 shovels, 2 hoes (damage + wear 1/2), 4 non-weapons (wear 0) |

## Stock witness results

All 126 witnesses were run on unmodified vanilla 26.3 (`smolmc-flat`, two
threads): **126 / 126 pass** on the final code.

| File | Stock |
| --- | --- |
| charge | 22 / 22 pass |
| window | 8 / 8 pass (`restarted_window_rejects_at_9` tripped the driver's `INFRA: … catch-up tick` guard twice under load from parallel stock servers; it passed on the third run) |
| crit | 11 / 11 pass |
| sweep | 29 / 29 pass |
| knockback | 14 / 14 pass |
| validation | 18 / 18 pass (the two border rows first failed with `ENV: no console line` because `worldborder center 0.0 0.0` fails as a no-op on the default centre; the command was removed and both rows pass) |
| weapons | 24 / 24 pass |

The knockback witnesses confirm that a grounded server player's motion
between ticks is (0, −0.08·0.98F, 0) and that every knockback adds to it.

## Defects (SmolMC, first failure per test)

Repro: `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::<test> -- --nocapture`.

| ID | Class | Test(s) | Vanilla expectation (source) | Observed | Repro filter |
| --- | --- | --- | --- | --- | --- |
| CMB-edge_melee-01 | DISCREPANCY | `edge_melee_charge::{select_sword_and_attack_same_gap_uses_old_attributes, select_dirt_and_attack_same_gap_uses_old_attributes, offhand_swap_and_attack_same_gap}` | Hand attributes and the ticker change only in the next `Player.tick` (`detectEquipmentUpdates`, then the reset): dirt→sword same gap 1.0 dmg + sweep + sword wear 1; sword→dirt 7.0 + strong; swap→empty 7.0 + strong | 18.59104 (sword attributes, reset ticker), 19.792 and 19.792 (reset ticker, new attributes) | `edge_melee_charge::select_dirt_and_attack_same_gap_uses_old_attributes` |
| CMB-edge_melee-02 | DISCREPANCY | `edge_melee_charge::select_away_and_back_same_gap_keeps_charge` | `ItemStack.matches(last, main)` at the tick → no reset → 7.0 (D 13) | 18.376 (ticker 2: reset on the SetCarriedItem packet itself) | `…::select_away_and_back_same_gap_keeps_charge` |
| CMB-edge_melee-03 | DISCREPANCY | `edge_melee_charge::{empty_slot_3_ticks_after_select, offhand_swap_to_dirt_resets_charge}` | increment then reset → ticker k−1 = 2 → 0.4 (D 19.6) | 19.408 (ticker 3); same root as CMB-03 | `…::empty_slot_3_ticks_after_select` |
| CMB-edge_melee-04 | DISCREPANCY | `edge_melee_charge::{weakness_fist_skips_attack, weakness_wooden_sword_skips_attack}` | base damage 0 skips the whole branch: no sound at all | `entity.player.attack.nodamage` played (health correct) | `…::weakness_fist_skips_attack` |
| CMB-edge_melee-05 | DISCREPANCY | `edge_melee_crit::airborne_without_fall_no_crit_no_sweep` | `onGround()` false after an on_ground=false move → no sweep → `[strong]` | `[sweep]` (health correct, no crit) | `…::airborne_without_fall_no_crit_no_sweep` |
| CMB-edge_melee-06 | DISCREPANCY | `edge_melee_sweep::{move_just_over_quarter_block_no_sweep, diagonal_move_0_18_no_sweep, speed_i_move_0_31_no_sweep, slowness_i_move_0_22_no_sweep, known_movement_kept_no_sweep}` | the ClientTickEnd right after a move keeps the known movement (`handleClientTickEnd`), so moves above the limit block the sweep | bystander swept (19) in every row. All rows send move + ClientTickEnd; the plain-move test `sweep::no_sweep_after_fast_move` (no ClientTickEnd) does not sweep, so SmolMC most likely clears the known movement on every ClientTickEnd. The passing "sweeps" rows of the same table may therefore pass for the wrong reason | `…::known_movement_kept_no_sweep` |
| CMB-edge_melee-07 | DISCREPANCY | `edge_melee_window::{mob_equal_hit_9_ticks_rejected, mob_weaker_sword_hit_rejected}` | rejected hit (`hurtServer` false) → PLAYER_ATTACK_NODAMAGE | health correct, no nodamage sound for mobs (players get it) | `…::mob_equal_hit_9_ticks_rejected` |
| CMB-edge_melee-08 | DISCREPANCY | `edge_melee_validation::reach_exactly_6_hits` | `distance <= maxReach` (inclusive): exactly 6.0 hits | ignored (D 20): strict comparison or different arithmetic | `…::reach_exactly_6_hits` |
| CMB-edge_melee-09 | DISCREPANCY | `edge_melee_knockback::{one_netherite_piece_resists, three_netherite_pieces_resist, sprint_hit_full_netherite, zero_horizontal_offset_random_direction}` | exact wire values on the resting motion (stock-confirmed) | off by 1–4 LpVec3 steps: y 0.3207593 vs 0.3208204 (1 piece), 0.2407373 vs 0.2407984 (3 pieces), x 0.4198865 vs 0.4200085 (4 pieces + sprint), y 0.3607398 vs 0.3607887 (zero offset). Rows 0, 2 pieces and sprint with 1 piece match exactly. Precision of the resistance or resting-motion arithmetic | `…::one_netherite_piece_resists` |
| CMB-01 (extended) | MISSING | `edge_melee_sweep::{copper,golden,netherite}_sword_sweeps`, `edge_melee_sweep::{trident,mace}_no_sweep`, `edge_melee_weapons::cow_{golden_axe,golden_hoe,golden_sword}` | items exist in `Items.java` | `implementation cannot represent item …` | `…::cow_golden_sword` |
| CMB-02 (extended) | DISCREPANCY | `edge_melee_weapons::cow_wooden_axe` | full strength after `CHARGE`: cow 10 − 7 = 3 | 4.8345604 (charge capped) | `…::cow_wooden_axe` |
| CMB-05 (extended) | MISSING | `edge_melee_crit::{slow_falling,levitation}_*` (4) | `MobEffects.SLOW_FALLING`, `LEVITATION` | `cannot give effect …: InvalidRequest` | `…::slow_falling_same_gap_crits` |
| CMB-edge_melee-10 | MISSING | `edge_melee_crit::no_crit_in_{vine,twisting_vines,weeping_vines}` | blocks in `#climbable` | `implementation cannot represent block …` | `…::no_crit_in_vine` |
| PRM-01 (extended) | MISSING | 14: `edge_melee_knockback::{attack_knockback_*, knockback_i_*, full_knockback_resistance_*}`, `edge_melee_validation::{interaction_range_*, border_size_*, attacking_experience_orb_disconnects, interaction_*, *armor_stand*}` | console/operator commands (`attribute`, `enchant`, `worldborder`, `summon`) | `cannot grant operator status` | `…::border_size_4_target_block_outside_ignored` |
| CMB-26 (extended) | MISSING | `edge_melee_validation::spectator_target_nodamage` | `GameType.SPECTATOR` | `set_game_mode: InvalidRequest` | `…::spectator_target_nodamage` |
| CMB-edge_melee-11 | DISCREPANCY | `edge_melee_validation::attacking_stuck_arrow_disconnects` | stuck arrow not attackable (`AbstractArrow.isAttackable`) → disconnect `multiplayer.disconnect.invalid_entity_attacked` | no Disconnect (silently ignored). Also seen: the arrow rests at x 4.2425, inside the wall block | `…::attacking_stuck_arrow_disconnects` |

No CONCURRENT, INFRA or INVESTIGATE failures on SmolMC.

## Open questions

- **Existing `knockback.rs` expectations.** `default_knockback_velocity`,
  `default_knockback_along_z`, `sprint_knockback_velocity`,
  `sprint_knockback_uautomated non-author review session_yaw` and `netherite_knockback_resistance`
  start from zero motion. The stock witnesses here (all 14 knockback rows,
  including `sprint_hit_unarmored_on_resting_motion`) pass only with the
  resting motion (0, −0.08·0.98F, 0) from `LivingEntity.travelInAir`
  (server players run travel: `Player.getMoveSimulationType` =
  AUTHORITATIVE_SIDE_AND_SERVER). The y component SmolMC sends in CMB-20
  (0.36073979…) is within LpVec3 steps of the corrected value. Those
  existing tests were not edited; the suite owner should re-check them.
- **`knockback::airborne_victim_gets_no_vertical_knockback`.** The victim
  reports on_ground=false one tick before the hit. Server travel moves it
  into the floor on that tick (`Entity.move` sets onGround when moving
  vertically), so vanilla probably treats it as grounded again. Not
  stock-tested here.
- `crit.rs` tests send the falling move and the attack in different gaps
  (`jump_and_fall`). Server travel moves the player between packets; the
  fall distance stays positive (`no_effect_fall_kept_across_tick_crits`
  passes on stock), so they remain valid as far as checked.

## Not yet covered (with reason)

- `isPassenger` crit disqualifier and `getKnownMovement` of a ridden
  vehicle: needs mounting (operator `ride`/`summon`), and the exact
  vehicle-movement path is a separate slice (kinetic weapons cover riding).
- Blindness crit disqualifier: already `crit::no_crit_while_blind`.
- Team allies in sweeps: already `pvp_teams::sweep_ally`.
- Non-living targets (no crit on boats/minecarts, `entity.push` knockback):
  needs operator `summon`; left for an entity-target slice.
- `PIERCING_WEAPON` / `MINIMUM_ATTACK_CHARGE` (spears): already `weapons::spears`.
- Sweeping Edge, Fire Aspect, Sharpness magic crit: enchantment slice.
- Bystander sweep knockback motion and attacker motion ×0.6 after a sprint
  hit: the attacker receives no motion packet in vanilla for its own ×0.6
  (`setDeltaMovement` on a client-authoritative player), so it is not
  protocol-visible; bystander motion goes through `ServerEntity.sendChanges`
  with an unsettled tick phase (open in `combat.md`).
- Mob decrement path for zombies/skeletons: random equipment and leader
  health make their values seed-dependent; sheep/cow cover the
  `LivingEntity.baseTick` path.
- Scaffolding as a climbable: its collision shape depends on the player
  being above the block, which interferes with the move check; vines cover
  the tag.

## Negative / mutation validation evidence

No production mutations were run (SmolMC already fails the detection
rows). The observed wrong values listed under Defects fail their tests, and
each matching stock witness passes on the same scenario, so every failing
row is a real difference between the backends. Row self-checks
(`ROW SELF-CHECK` asserts in `sweep::moved` and `validation::crouch_reach`)
recompute each boundary from the ported formula before the scenario runs,
and `edge_melee_support::tests::edge_melee_support_anchor_values` pins
the ports.

## Harness notes

- No shared harness file was changed.
- Stock `tp` centres integer x/z (`WorldCoordinate.parseDouble`); every
  scenario follows the teleport with a real move packet at the exact
  position, so the final position is exact on both backends.
- Mob scenarios on stock must `tick unfreeze` (frozen entities do not run
  `baseTick`) and re-freeze before using `tick step`.
