# Combat edge cases: death, respawn, combat tracker, combat game rules

Module: `crates/sessions/src/vanilla_likeness/combat/edge_death_*.rs`
Run: `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_death_`
(stock witnesses: `VL_REFERENCE_ROOT=<repo> ... -- --ignored --test-threads=2`).
Status of every test: **awaiting independent validation**.

Files:

| File | Content |
| --- | --- |
| `edge_death_common.rs` | Shared triggers and decoders: `duelists` (A/D setup), `weaken`, `/damage`, `/gamerule`, `respawn`, client-reported `fall`, combat-status decoder (Enter/Kill/End duration), `CommonPlayerSpawnInfo`, Login and SetDefaultSpawnPosition decoders |
| `edge_death_messages.rs` | Death message of all 51 damage types x 4 attribution variants |
| `edge_death_falls.rs` | CombatTracker fall variants, climbable fall locations, assist/finish/doomed, out_of_world as fall, kill-credit expiry 100/101 |
| `edge_death_tracker.rs` | PlayerCombatEnter/End/Kill timing and order |
| `edge_death_respawn.rs` | Respawn packet fields/order, respawn position and radius, corpse replacement, game-mode retention, effects, death screen, death statistics |
| `edge_death_drops.rs` | Inventory sections, drop origin/motion, XP orbs, curse of vanishing, keep_inventory, mob_drops |
| `edge_death_rules.rs` | show_death_messages, immediate_respawn, fall/fire/drowning/freeze damage (every tag member), pvp, ender_pearls_vanish_on_death, forgive_dead_players |

## How expectations were derived

Only from `unz/net/minecraft/**` and `unz/data/minecraft/**`. Main paths:
`ServerPlayer.die` / `restoreFrom` / `createCommonSpawnInfo` / `doTick`,
`LivingEntity.die` / `dropAllDeathLoot` / `dropExperience` /
`createItemStackToDrop` / `baseTick` (kill credit) / `checkFallDamage` /
`onClimbable`, `Player.dropEquipment` / `getBaseExperienceReward` /
`isInvulnerableTo` / `actuallyHurt`, `CombatTracker` (all methods),
`FallLocation`, `DamageSource.getLocalizedDeathMessage`, `DamageCommand`,
`PlayerList.respawn`, `PlayerSpawnFinder`, `TeleportTransition.createDefault`,
`ExperienceOrb.awardWithDirection` / `getExperienceValue`,
`ThrownEnderpearl.tick`, `NeutralMob.playerDied`, `MinecraftServer
.onGameRuleChanged`, `GameRules`, `Stats`, and the data files
`damage_type/*.json`, `tags/damage_type/{is_fall,is_fire,is_drowning,
is_freezing,always_most_significant_fall}.json`, `tags/block/climbable.json`.

Traps found while tracing (each changes an expected value):

- `Player.actuallyHurt` records the combat entry BEFORE `setHealth`, so a
  one-hit kill still sends PlayerCombatEnter, then CombatKill, then
  PlayerCombatEnd(0) (from `recheckStatus` at the end of `die`).
- Combat end is checked only when `tickCount % 20 == 0`: End comes
  301..320 ticks after the last living-source hit, and the duration field
  equals the elapsed ticks since the FIRST hit of the combat.
- `getMostSignificantFall` returns the entry BEFORE the significant fall
  (the knock-off), requires fall distance strictly `> 5.0F`, and treats
  `out_of_world` (`#always_most_significant_fall`) as an infinite fall even
  with no movement.
- Kill credit (`lastHurtByPlayer`, memory 100) survives exactly 100 player
  ticks and is gone at 101 (`lastHurtByMob` also expires at `> 100`).
- `checkFallDamage` records the fall damage before `lastClimbablePos` is
  cleared on landing, so the climbable touched at the top names the fall.
- Damage cooldown: a second hit within 10 ticks only deals the excess over
  the previous one (`invulnerableTime > 10`). Every scenario that chains two
  hits waits 12 ticks (a naive punch-then-fall loses 1 damage).
- `ServerPlayer.die` does not call `LivingEntity.die`: no DYING pose, so
  death drops spawn at standing eye height - 0.3.
- `getBaseExperienceReward` is 0 with keep_inventory (no orbs, XP kept);
  players ignore `mob_drops` (`isAlwaysExperienceDropper`, unconditional
  `dropEquipment`). Orbs only merge with equal values; the chosen levels
  give distinct values so the split is exact.
- With keep_inventory true, curse of vanishing is NOT applied
  (`destroyVanishingCursedItems` sits inside the `!KEEP_INVENTORY` branch).
- `restoreFrom(old, false)` copies game mode AND previous game mode but not
  effects; Respawn carries `previousGameType` as `OPTIONAL_VAR_INT`.
- During the dead ticks `time_since_rest` keeps counting, `time_since_death`
  does not (`doTick`: only while `isAlive()`).
- pvp=false rejects `/damage ... by <player>` too (`ServerPlayer.hurtServer`
  → `canHarmPlayer`), not only melee and projectiles.
- `immediate_respawn` true does not make the server respawn anyone; it only
  toggles the client death screen (GameEvent 11, 1.0 / 0.0).
- The stock reference script sets `respawn_radius 0`; the default-radius
  test sets 10 explicitly on stock.

## Coverage

| Mechanic | Vanilla source | Tests | Boundaries / paths covered |
| --- | --- | --- | --- |
| Death message per damage type | `DamageSource.getLocalizedDeathMessage`, `CombatTracker.getDeathMessage`, `damage_type/*.json` | `edge_death_messages::{plain,by_player,by_named_item,credited}::<type>` (204) + 4 stock tables | all 51 types; no entity / causing player / named item / kill credit; msgId aliases (campfire→inFire, ender_pearl→fall, spit, wind_charge, mob_attack_no_aggro, mob_projectile→mob, unattributed_fireball→onFire, player_explosion→explosion.player); intentional game design link; FALL_VARIANTS without a significant fall |
| Fall variants | `CombatTracker.getMostSignificantFall/getFallMessage`, `calculateFallDamage` | `edge_death_falls::*` (19) | 5 vs 6 blocks; punch + 5 / + 6 (credited vs assist); named-sword assist `.item`; generic knock-off (doomed); finish and finish `.item`; out_of_world alone and after generic |
| Fall locations | `FallLocation.blockToFallLocation`, `LivingEntity.onClimbable`, `#climbable` | `edge_death_falls::{ladder,vine,weeping_vines,twisting_vines,cave_vines,scaffolding}_*` | 6 locations incl. other_climbable; ladder at 5 blocks (no location message) |
| Kill credit expiry | `LivingEntity.baseTick`, `getKillCredit` | `fall_kill_credit_{kept_at_100,lost_at_101}_ticks` | exact 100/101 boundary (exact player-tick driver on stock) |
| Combat enter/end | `CombatTracker.recordDamage/recheckStatus`, `ServerPlayer.onEnterCombat/onLeaveCombat/die` | `edge_death_tracker::*` (8) | victim-only Enter; none for fall damage; End 301..320 and duration = elapsed; extension by a second hit (501..520); re-entry; death in combat [Enter, Kill, End(30)]; one-hit kill [Enter, Kill, End(0)]; environmental death [Kill] only |
| Respawn packet | `PlayerList.respawn`, `createCommonSpawnInfo`, `restoreFrom` | `edge_death_respawn::{respawn_spawn_info_matches_login, respawn_packet_order_vanilla, respawn_experience_zeroed, adventure_mode_kept_after_respawn}` | every CommonPlayerSpawnInfo field vs Login; previous game mode None and Some(0); packet order Respawn → PlayerPosition → SetDefaultSpawn → ChangeDifficulty → SetExperience; XP (0, 0, 0) |
| Respawn position | `PlayerSpawnFinder.findSpawn`, `TeleportTransition.createDefault` | `respawn_within_default_radius_10`, `respawn_radius_zero_exact_spawn` | radius 10 and 0; bottom-centre; rotation from respawn data |
| Corpse and re-add | `PlayerList.respawn` (`removePlayerImmediately`, `setId`), `tickDeath` | `early_respawn_replaces_corpse_same_id` | respawn at 5 ticks: RemoveEntities, same id re-added at the respawn position, no event 60 |
| Respawn requests | `handleClientCommand` | `double_respawn_request_one_respawn`, `dead_player_not_respawned_without_request` | duplicate request; no server-side auto respawn (100 ticks) |
| Effects on death | `restoreFrom`, `sendActivePlayerEffects` | `effects_not_kept_after_death` | Speed I not re-sent |
| Statistics | `ServerPlayer.die/doTick`, `Stats` | `death_resets_time_since_death_not_rest` | deaths 1, time_since_death 7, time_since_rest 17 (10 dead + 7 alive ticks, exact driver) |
| Death drops | `Player.dropEquipment`, `Inventory.dropAll`, `createItemStackToDrop` | `edge_death_drops::{death_drops_hotbar_main_armor_offhand, death_drop_origin_eye_minus_0_3_toss_0_2, empty_inventory_drops_nothing}` | hotbar, main, armour, offhand; exact origin; toss 0.2, horizontal < 0.5; empty inventory |
| XP drop | `getBaseExperienceReward`, `ExperienceOrb` | `xp_drop_level_{0,1,3,14,15,30}_*` | 0, 7, 21, 98, 100 (cap at 15 and 30); orb split |
| keep_inventory / mob_drops / vanishing | `Player.dropEquipment/destroyVanishingCursedItems`, `GameRules` | `keep_inventory_true_no_orbs_no_items`, `mob_drops_false_does_not_affect_players`, `vanishing_curse_*` | both keep_inventory values with a cursed item; mob_drops false |
| show_death_messages | `ServerPlayer.die` | `show_death_messages_default_then_off_environment` | default and false for an environmental death |
| immediate_respawn | `MinecraftServer.onGameRuleChanged` | `immediate_respawn_on_then_off_game_events`, `immediate_respawn_server_still_waits` | GameEvent 11 with 1.0 and 0.0 to all; no auto respawn |
| Damage rules | `Player.isInvulnerableTo`, damage-type tags | `{fall,fire,drowning,freeze}_damage_rule_*` | false then true for every tag member (3 fall, 8 fire, drown, freeze); generic unaffected |
| pvp rule | `ServerPlayer.hurtServer/canHarmPlayer` | `pvp_rule_blocks_command_damage_by_player` | false (by player rejected, sourceless allowed), true |
| ender_pearls_vanish_on_death | `ThrownEnderpearl.tick` | `ender_pearl_{vanishes_when_owner_dies,kept_when_rule_off}` | both values |
| forgive_dead_players | `ServerPlayer.die`, `NeutralMob.playerDied` | `forgive_dead_players_{default_calms_wolf,off_wolf_stays_angry}` | both values (wolf anger end time) |

Already covered elsewhere and not duplicated: keep_inventory true item/XP
retention, fall/fire/drowning damage false (single type each), natural
regeneration false, immediate_respawn true + Login flag
(`world/gamerules_modes.rs`); PvP death messages, team visibility,
show_death_messages false for PvP, scoreboard and deaths/kills stats
(`combat/pvp_*`); respawn fields, load invulnerability 59/60, corpse removal
at 20 ticks (`combat/death.rs`).

## Results on the authoring snapshot (isolated copy `${VL_WORK_DIR:-/tmp/vl-work}/combat-death`, 2026-12-07)

SmolMC: **267 tests, 8 pass, 259 fail.** 231 of the failures stop at the
operator gate (PRM-01, `/damage`, `/gamerule`, `/experience`, `/enchant`,
`/kill`, component items); every such test carries the full vanilla
assertion after the fixture.

| File | Tests | Pass | Fail (operator / block or mob fixture / behaviour) |
| --- | --- | --- | --- |
| `edge_death_messages` | 204 | 0 | 204 / 0 / 0 |
| `edge_death_falls` | 19 | 0 | 6 / 5 / 8 |
| `edge_death_tracker` | 8 | 2 | 0 / 0 / 6 |
| `edge_death_respawn` | 11 | 5 | 1 / 0 / 5 (incl. stats MISSING) |
| `edge_death_drops` | 13 | 1 | 10 / 0 / 2 |
| `edge_death_rules` | 12 | 0 | 10 / 1 / 1 |

Passing on SmolMC: `empty_inventory_drops_nothing`,
`double_respawn_request_one_respawn`, `early_respawn_replaces_corpse_same_id`,
`effects_not_kept_after_death`, `respawn_within_default_radius_10`,
`dead_player_not_respawned_without_request`,
`environment_death_kill_without_combat`, `fall_damage_never_enters_combat`.

Stock witnesses: **66 added, 66 pass** (4 table witnesses cover all 204
message rows; 62 per-scenario witnesses). `second_hit_extends_combat_end`
has no stock witness (see Not yet covered).

## Defects

Repro: `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_death_<file>::<test>`.

| ID | Class | Test(s) | Vanilla expectation (source) | Observed SmolMC | Repro filter |
| --- | --- | --- | --- | --- | --- |
| CMB-edge_death-01 | MISSING | all 204 `edge_death_messages::*`; falls `fall_finished_*`, `out_of_world_*`, `generic_*`, `named_sword_then_fall_assist_item`; `respawn_radius_zero_exact_spawn`; drops `xp_*`, `mob_drops_*`, `keep_inventory_*`, `vanishing_*`; all rules except `ender_pearl_vanishes_when_owner_dies` and `forgive_dead_players_default_calms_wolf` | gamemaster commands (`DamageCommand`, `GameRuleCommand`, `ExperienceCommand`, `EnchantCommand`, `KillCommand`) | `MISSING FUNCTIONALITY: cannot grant operator status` (PRM-01) | `edge_death_messages::plain::generic` |
| CMB-edge_death-02 | POLICY | `fall_5_blocks_hit_the_ground`, `fall_6_blocks_fell_from_high_place`, `punch_then_6_block_fall_assist`, `punch_then_5_block_fall_credited`, `ladder_8_block_fall`, `ladder_5_block_fall_plain`, `fall_kill_credit_kept_at_100_ticks`, `fall_kill_credit_lost_at_101_ticks` | `CombatTracker.getDeathMessage` fall variants / `death.attack.fall[.player]` | literal `"You were defeated in the arena."` for every fall death (extends CMB-06 to environmental deaths) | `edge_death_falls::fall_6_blocks_fell_from_high_place` |
| CMB-edge_death-03 | MISSING | `edge_death_tracker::{player_hit_enters_combat_victim_only, combat_end_after_300_idle_ticks, second_hit_extends_combat_end, combat_reentered_after_end, death_in_combat_kill_then_end_30, one_hit_kill_enter_kill_end_zero}` | `ServerPlayer.onEnterCombat/onLeaveCombat` → PlayerCombatEnter / PlayerCombatEnd(duration) | never sent (only PlayerCombatKill) | `edge_death_tracker::one_hit_kill_enter_kill_end_zero` |
| CMB-edge_death-04 | MISSING | `vine_8_block_fall`, `weeping_vines_8_block_fall`, `twisting_vines_8_block_fall`, `cave_vines_8_block_fall_other_climbable`, `scaffolding_8_block_fall` | `#climbable` blocks | `fixture_block`: cannot represent vine, weeping/twisting/cave vines plant, scaffolding (ladder works) | `edge_death_falls::vine_8_block_fall` |
| CMB-edge_death-05 | MISSING | `forgive_dead_players_default_calms_wolf` | wolf (`NeutralMob`) | `fixture_mob`: cannot spawn wolf | `edge_death_rules::forgive_dead_players_default_calms_wolf` |
| CMB-edge_death-06 | POLICY | `death_drops_hotbar_main_armor_offhand`, `death_drop_origin_eye_minus_0_3_toss_0_2` | `Player.dropEquipment` (KEEP_INVENTORY false) | no item entity at all (extends CMB-10) | `edge_death_drops::death_drops_hotbar_main_armor_offhand` |
| CMB-edge_death-07 | DISCREPANCY | `respawn_packet_order_vanilla`, `respawn_experience_zeroed` | `PlayerList.respawn`: Respawn, PlayerPosition, SetDefaultSpawnPosition, ChangeDifficulty, SetExperience(0, 0, 0) | Respawn, SetDefaultSpawnPosition, PlayerPosition; no ChangeDifficulty, no SetExperience | `edge_death_respawn::respawn_packet_order_vanilla` |
| CMB-edge_death-08 | DISCREPANCY | `adventure_mode_kept_after_respawn` | `restoreFrom` copies the previous game mode: Respawn (2, previous Some(0)) | (2, previous None) | `edge_death_respawn::adventure_mode_kept_after_respawn` |
| CMB-edge_death-09 | DISCREPANCY | `respawn_spawn_info_matches_login` | last death location (Login dimension, 2 64 0) | absent; every other field equals Login (same as CMB-11) | `edge_death_respawn::respawn_spawn_info_matches_login` |
| CMB-edge_death-10 | FIXED (t37, 2026-12-21) | `death_resets_time_since_death_not_rest` | REQUEST_STATS → AwardStats (deaths 1, time_since_death 7, time_since_rest 17) | WAS intermittent (1, 7, 18) pre-fix 3/12 runs: the connection loop stamped the death anchor with its loop-top cached `now`, which lags the driven 50 ms grid by one boundary when the iteration sampled it before the harness advance that released `Delivery::Died` (instrumented: stale 2400 vs fresh 2450). Fix: Died/Respawn/REQUEST_STATS stamp a fresh `Instant::now()` (grid sample); post-fix 24/24 green; mutation (−50 ms anchor) KILLED 3/3 deterministic | `edge_death_respawn::death_resets_time_since_death_not_rest` |
| CMB-edge_death-11 | DISCREPANCY | `ender_pearl_vanishes_when_owner_dies` | `ThrownEnderpearl.tick`: dead owner + rule true → discard | pearl still tracked 3 ticks after the owner died | `edge_death_rules::ender_pearl_vanishes_when_owner_dies` |

Observed while authoring (not a failing assertion of this slice): SmolMC
ignores the rotation in `ServerboundUseItemPacket` (`handleUseItem` snaps to
it): a pearl "thrown" with pitch -90 in the use packet alone flew
horizontally, hit A and killed the 1-HP thrower with ender-pearl damage. The
pearl tests now send the rotation first, so they test the rule, not this.

## Open questions and uncertainties

- `fixture_vitals` changes are not synced to the client by SmolMC (no
  SetHealth until something else changes health); this is the same open item
  as `pvp_death_routing::plain_bow_kill_is_arrow` in combat.md.
  `edge_death_common::weaken` therefore verifies the SmolMC precondition by
  reading the fixture state back (`with_game`), not over the wire.
- `pvp_layers::prepare` is not used on SmolMC (see `duelists`); on stock it is.
- No existing test was found to be wrong.

## Not yet covered (investigated, no test)

- `universal_anger`: its only effects are AI target choices of neutral mobs
  (`NeutralMob.isAngryAtAllPlayers`, `HurtByTargetGoal`); no wire-visible
  state distinguishes it without nondeterministic mob pathing.
- `second_hit_extends_combat_end` has no stock witness: stock players tick in
  real time while frozen, so the 200-tick gap is not exact, and the exact
  driver would need ~520 boundaries (> 2 min at 4 TPS).
- On stock `combat_end_after_300_idle_ticks` checks only the duration range,
  for the same reason (the arrival-tick equality is asserted on SmolMC).
- Water fall location (`FallLocation.WATER` through the `altDamage > 5`
  branch), trapdoor-as-ladder, and the `.item` variants of `death.fell.finish`
  with a named item held by a non-player attacker.
- `death.attack.message_too_long` / `even_more_magic` (needs a >256 KiB
  name), wither rose drop on a player killed by a wither, hardcore respawn
  in spectator, respawn at a bed/anchor (`survival/beds.rs` covers part).
- Totem of undying (`enchantments_totem.rs`), spectator death drops.

## Negative / mutation validation evidence

- Stock boundary pairs pass on both sides, so each side detects the other's
  value: kill credit at 100 vs 101 ticks, fall 5 vs 6 blocks, ladder 5 vs 8
  blocks, out_of_world alone vs after generic, keep_inventory false vs true
  for the cursed item, every damage rule false vs true.
- Observed wrong SmolMC values fail the tests (arena message, missing
  combat packets, wrong packet order, surviving pearl).
- Mistakes in my own first drafts were caught by stock and corrected from
  `unz`: the damage-cooldown excess rule (punch then fall within 10 ticks
  deals only the excess), armour durability on the killing blow (drops are
  compared by item and count), real-time player ticks on frozen stock
  (credit/doomed/finish/early-respawn scenarios moved to the exact driver),
  `GameRuleCommand` rejecting an unchanged value, and orb pickup before the
  read (orb values are now read from the pairing entity data).

## Harness issues and requests

- Stock witnesses that reuse a port can inherit the previous world's player
  data (one run saw PvpDefender at 6 HP in `prepare`); a rerun passed. ENV.
- Operator grant (PRM-01) blocks 231 tests in this slice.
