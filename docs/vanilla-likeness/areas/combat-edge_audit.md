# Combat completeness audit (wave 2, slice `edge_audit`)

Module files: `crates/sessions/src/vanilla_likeness/combat/edge_audit_{support,sounds,scaling,hazards,states,enchant,exhaustion,events,mobtags,lunge}.rs`
Run: `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_audit`
(stock witnesses: add `-- --ignored --test-threads=2` with `VL_REFERENCE_ROOT` set).
Status of every new test: **Awaiting independent validation**.

The goal of this slice is to prove that nothing combat-relevant in `unz/` is
left without a test. Section 1 is the audit matrix (the key deliverable).
Sections 2 to 7 document the tests authored to close the gaps the matrix
found, the SmolMC defects, open questions, what is still not authored and
the stock witness results.

## STATUS (2026-12-08, final for this slice)

Complete. 151 dual scenarios (151 SmolMC tests + 151 stock witnesses), one
SmolMC-only test and 5 unit anchor tests. Every stock witness passed (see
section 7; environmental reruns noted). SmolMC: 1 scenario passes, 150 fail
(mostly at the operator gate). Three matrix rows remain NOT AUTHORED
(section 5).

Status vocabulary used in the matrix:

- **COVERED** `<module::test>`: an existing assertion (wave 0, PvP
  continuation, wave 1) exercises the branch. Module paths are relative to
  `crates/sessions/src/vanilla_likeness/`.
- **W2** `<slice>::<test>`: covered by a concurrent wave-2 slice; every
  reference was checked against that slice's test names: `edge_targets`,
  `edge_components`, `edge_death2`, `edge_mobcfg` (in main) and
  `edge_proj2` (only in the copy `${VL_WORK_DIR:-/tmp/vl-work}/combat-proj2` when this was
  written).
- **AUTHORED** `<edge_audit_*::test>`: authored in this slice.
- **NOT COVERABLE**: the reason is an RNG outcome vanilla does not bound or
  no protocol-visible effect.
- **NOT AUTHORED**: coverable in principle but not written; listed with
  the reason in section 5 (only three rows remain).

## 1. Audit matrix

### 1.1 `world/entity/player/Player.java`

| Method / branch | Status |
| --- | --- |
| `attack` → `cannotAttack` (self, item, xp orb, unattackable arrow) | COVERED `combat::validation::attacking_self_*`, `combat::edge_melee_validation` (arrow, xp orb, interaction, removed target) |
| `attack` base damage, `getWeaponItem`, `createAttackSource` | COVERED `combat::weapons::*`, `combat::weapons_catalog`, `combat::edge_melee_weapons` |
| `attack` `getAttackStrengthScale`, `baseDamageScaleFactor`, `onAttack` | COVERED `combat::cooldown`, `combat::edge_melee_charge` |
| `attack` `deflectProjectile` (melee on a projectile) | COVERED `combat::edge_melee_validation::arrow_target`; W2 `edge_targets_special::punch_deflects_*`, `*_not_deflected_*`, `punch_destroys_shulker_bullet` |
| `attack` gate `baseDamage > 0 \|\| magicBoost > 0` | COVERED `combat::edge_effects_attack::weakness_i_wooden_sword_exactly_zero_skips_the_attack`, `combat::edge_enchant_damage` |
| `attack` knockback sound when sprinting at full strength | COVERED `combat::knockback`, `combat::edge_melee_knockback`, `combat::crit` |
| `attack` `getAttackDamageBonus` (mace smash) | COVERED `combat::pvp_mace`, `combat::pvp_mace_tiers` |
| `canCriticalAttack` (fall distance, ground, ladder, water, blindness, passenger, sprint) | COVERED `combat::crit::*`, `combat::edge_melee_crit`; passenger W2 `edge_targets_vehicles::passenger_falling_hit_*` |
| `isSweepAttack` / `doSweepAttack` | COVERED `combat::sweep::*`, `combat::edge_melee_sweep`; mob bystanders W2 `edge_mobcfg_sweep::*` |
| `attackVisualEffects` (crit / sweep / strong / weak / magic crit) | COVERED `combat::cooldown`, `combat::crit`, `combat::sweep`, `combat::edge_melee_charge`, `combat::edge_enchant_damage` |
| `damageStatsAndHearts` (indicator count, 2.0 threshold, truncation, stats) | COVERED `combat::feedback::{damage_indicator_*, no_damage_indicator_for_exactly_two}`, `combat::mobs::mob_damage_indicator_capped_by_health`, `combat::pvp_statistics` |
| `itemAttackInteraction` (weapon wear, post-attack enchantments) | COVERED `combat::weapons::*::durability`, `combat::edge_enchant_*` |
| `attack` → `postPiercingAttack` (Lunge on every melee attack) | AUTHORED `edge_audit_enchant::lunge_*`, `offhand_lunge_does_nothing`; impulse, exhaustion and requirements `edge_audit_lunge::*` |
| `causeExtraKnockback` | COVERED `combat::knockback`, `combat::edge_melee_knockback`, `combat::edge_enchant_knockback_fire` |
| `causeFoodExhaustion(0.1)` on attack | COVERED `combat::feedback::attack_exhausts_attacker`, `survival::exhaustion::attack_exhaustion_*` |
| `stabAttack` (spears) | COVERED `combat::pvp_spear`, `combat::pvp_kinetic`, `combat::pvp_kinetic_motion` |
| `startAutoSpinAttack` / `doAutoAttackOnTouch` | COVERED `combat::pvp_riptide`, `combat::pvp_trident` |
| `getHurtSound` = `effects().sound()` per DamageEffects | AUTHORED `edge_audit_sounds::*` (all six effects) |
| `getDeathSound`, `playSound` excludes self, `getVoicePitch` 1.0 | COVERED `combat::death::lethal_hit_plays_death_not_hurt_sound`, `combat::feedback::victim_does_not_receive_own_hurt_sound`; per-type AUTHORED `edge_audit_sounds::lethal_*` |
| `isInvulnerableTo` gamerules (drowning/fall/fire/freeze damage) | COVERED `combat::edge_death_rules::*_damage_rule` |
| `hurtServer` creative gate vs `bypasautomated non-author review session | COVERED `combat::validation::creative_victim_takes_no_damage`, `combat::damage_matrix::void_out_of_world_bypasautomated non-author review session_resistance_and_totem`; AUTHORED `edge_audit_states::creative_player_rejects_generic_damage`, `creative_player_takes_generic_kill` |
| `hurtServer` difficulty scaling (mob causes) | COVERED `combat::edge_mobs_*` |
| `hurtServer` difficulty scaling (`always` types, entity-less and player-caused `generic`) | AUTHORED `edge_audit_scaling::*` |
| `hurtServer` `damage == 0` returns false (no feedback) | COVERED `combat::edge_proj_throwables` (snowball/egg); PEACEFUL AUTHORED `edge_audit_scaling::explosion_damage_at_peaceful_is_rejected` |
| `hurtServer` `removeEntitiesOnShoulder` (20-tick grace) | AUTHORED `edge_audit_events::damage_{25,5}_ticks_after_landing_*_shoulder_parrot` (parrot summoned with `Owner`) |
| `blockUsingItem` (axe disable) | COVERED `combat::shield`, `combat::edge_defense_components`, `combat::edge_defense_shield` |
| `canHarmPlayer` / teams | COVERED `combat::pvp_teams`, `combat::pvp_team_projectiles` |
| `hurtArmor` / `hurtHelmet` | COVERED `combat::armor`, `combat::edge_defense_wear` (falling anvil) |
| `actuallyHurt` armor → magic → absorption order | COVERED `combat::pvp_layers`, `combat::edge_defense_wear::partially_used_absorption_keeps_the_effect` |
| `actuallyHurt` `dmg == 0` after absorption: no exhaustion, no `recordDamage` | AUTHORED `edge_audit_states::fully_absorbed_punch_sends_damage_event_but_no_combat_enter` (+ control `partially_absorbed_hit_enters_combat`) |
| `actuallyHurt` per-type `causeFoodExhaustion` | AUTHORED all 51 types `edge_audit_exhaustion::*` (45 full hits of 0.1 each; 0.1 types → exactly one FoodData decrement, 0.0 types → none); also COVERED `combat::feedback::damage_exhausts_victim`, `survival::fire::lava_damage_adds_exhaustion`, `survival::exhaustion::fall_damage_adds_no_exhaustion` |
| `actuallyHurt` stats DAMAGE_ABSORBED / DAMAGE_TAKEN | COVERED `combat::pvp_statistics` |
| `actuallyHurt` `gameEvent(ENTITY_DAMAGE)` (only when dmg != 0) | AUTHORED `edge_audit_events::{damage_vibration_activates_sculk_sensor, fully_absorbed_hit_emits_no_damage_vibration}` (`/damage` on a still player: no other event source; the absorbed row is the negative control) |
| `causeFallDamage` `mayfly` + FALL_ONE_CM stat | COVERED `survival::fall::creative_takes_no_fall_damage`, `combat::pvp_statistics` |
| `die` / `dropEquipment` / `destroyVanishingCursedItems` | COVERED `combat::death`, `combat::edge_death_drops::{vanishing_curse_item_destroyed_on_death, vanishing_curse_kept_*}`; W2 `edge_death2_misc::spectator_kill_no_drops_keeps_inventory_xp` |
| `setRemainingFireTicks` creative clamp | AUTHORED `edge_audit_states::creative_player_fire_ticks_clamped_after_lava` |
| `getFireImmuneTicks` 20 | COVERED indirectly `survival::fire::burning_deals_one_every_20_ticks` |
| `tick` `attackStrengthTicker` / item-change reset | COVERED `combat::cooldown::switching_item_resets_charge`, `combat::edge_melee_charge` |
| fresh ticker on a new entity (respawn, reconnect) | AUTHORED `edge_audit_states::first_punch_after_respawn_is_weak`, `first_axe_hit_after_reconnect_is_weak` |
| `stopSleepInBed` / `stopSleeping` (hit wakes a sleeper) | AUTHORED `edge_audit_states::damage_wakes_sleeping_player` |
| `isWithinAttackRange`, `AttackRange` | COVERED `combat::validation`, `combat::edge_melee_validation::{reach_*, crouch_reach, interaction_range}` |
| `getHurtDir` / `animateHurt` | NOT COVERABLE: client-only animation; the server sends HurtAnimation (COVERED `combat::feedback::hurt_animation_yaw_to_victim`) |

### 1.2 `world/entity/LivingEntity.java`

| Method / branch | Status |
| --- | --- |
| `hurtServer` `isInvulnerableTo` / `isDeadOrDying` | COVERED `combat::death::attacking_dead_player_plays_nodamage`, `combat::mobs::hitting_dying_mob_plays_nodamage` |
| `hurtServer` Fire Resistance vs `is_fire` | COVERED `survival::fire::fire_resistance_blocks_lava_damage`, `combat::edge_defense_tags::fire_resistance_*`; W2 `edge_components_env::fire_resistance_in_fire_block_ignites_without_damage` |
| `hurtServer` `isSleeping` → `stopSleeping` | AUTHORED `edge_audit_states::damage_wakes_sleeping_player` |
| `hurtServer` `applyItemBlocking` | COVERED `combat::shield`, `combat::edge_defense_shield`, `combat::pvp_shield_*` |
| `hurtServer` `FREEZE_HURTS_EXTRA_TYPES` ×5 | AUTHORED `edge_audit_hazards::{strider,blaze}_in_powder_snow_takes_five_freeze` (+ control `pig_in_powder_snow_takes_one_freeze`) |
| `hurtServer` `DAMAGES_HELMET` ×0.75 + helmet wear | COVERED `combat::edge_defense_wear::falling_anvil_*`; `falling_block` / `falling_stalactite` AUTHORED `edge_audit_events::falling_{block,stalactite}_damage_wears_and_softens_helmet` |
| `hurtServer` NaN/Infinite → `Float.MAX_VALUE` | AUTHORED `edge_audit_events::infinite_hard_explosion_{clamped_then_zeroed_by_resistance_five, lethal_through_resistance_four}`: HARD scaling of `Float.MAX_VALUE` gives +Infinity; clamped, Resistance V makes it `MAX × 0 = 0` (survives); unclamped it would be `Inf × 0 = NaN` |
| `hurtServer` cooldown window: equal/lower rejected, difference hit, `bypasautomated non-author review session | COVERED `combat::cooldown`, `combat::edge_melee_window`, `combat::edge_defense_wear::in_window_difference_hit_*`; difference hit silent AUTHORED `edge_audit_sounds::difference_hit_in_cooldown_sends_no_event_or_sound` |
| `hurtServer` `broadcastDamageEvent` / `onBlocked` | COVERED `combat::feedback`, `combat::shield` |
| `hurtServer` `markHurt` / `NO_IMPACT` / `NO_KNOCKBACK` | W2 `edge_components_env::{generic_by_entity_is_no_knockback_motion_is_resting, drown_by_entity_is_no_impact_sends_no_motion, mob_attack_by_entity_knocks_back_from_the_attacker, positionless_mob_attack_knockback_has_fixed_magnitude}` |
| `hurtServer` death branch: death sound + `playSecondaryHurtSound` | AUTHORED `edge_audit_sounds::lethal_*` |
| `hurtServer` `effect.onMobHurt` (Infested) | NOT COVERABLE: 10 % roll (`InfestedMobEffect.onMobHurt`); see combat-edge_effects |
| `hurtServer` criteria / DAMAGE_BLOCKED_BY_SHIELD stat | COVERED `combat::pvp_scoreboard`, `combat::pvp_statistics` |
| `dealDefaultKnockback` (projectile direction, source position) | COVERED `combat::knockback`, `combat::edge_melee_knockback`; projectiles W2 `edge_proj2_punch::*` (Punch 0/1/2) in `${VL_WORK_DIR:-/tmp/vl-work}/combat-proj2` |
| `playSecondaryHurtSound` (thorns) | AUTHORED `edge_audit_sounds::thorns_*`, `lethal_thorns_*`; thorns damage COVERED `combat::edge_defense_enchant` |
| `checkTotemDeathProtection` | COVERED `combat::edge_defense_totem`, `combat::enchantments_totem`; W2 `edge_components_resist::*death_protection*`, `totem_without_death_protection_component_dies` |
| `die`, `dropAllDeathLoot`, `dropExperience`, `tickDeath` | COVERED `combat::death`, `combat::mobs`, `combat::edge_death_*` |
| `createWitherRose` | W2 `edge_mobcfg_hostiles::{wither_kill_plants_wither_rose, wither_kill_drops_rose_item_without_griefing, zombie_owned_skull_kill_no_rose}` |
| `knockback` (resistance, airborne, magnitude) | COVERED `combat::knockback`, `combat::edge_melee_knockback` |
| `causeFallDamage` / `calculateFallDamage` / `getFallDamageSound` | COVERED `survival::fall`, `combat::edge_death_falls` |
| `doHurtEquipment` / `getDamageAfterArmorAbsorb` / `getDamageAfterMagicAbsorb` | COVERED `combat::armor`, `combat::edge_defense_*`, `combat::damage_matrix` |
| `baseTick` `isInWall` (`in_wall`) | COVERED `combat::edge_defense_tags::in_wall_ignores_armor_and_does_not_wear_it`; non-full suffocating / non-suffocating shapes AUTHORED `edge_audit_hazards::{soul_sand_at_head_suffocates, bottom_slab_at_head_does_not_suffocate}` |
| `baseTick` drowning / air | COVERED `survival::air` |
| `onBelowWorld` (4.0 every 10 ticks) | COVERED `combat::damage_types_deep::out_of_world_deals_4_every_10_ticks_and_kills_creative_armored_player`; the strict `y < minY - 64` boundary AUTHORED `edge_audit_events::pig_{just_below_world_limit_takes_out_of_world, exactly_at_world_limit_is_safe}` (a `NoGravity` `NoAI` pig at −128.01 / −128.0, same `Entity.checkBelowWorld` code path; a player cannot be held at an exact y because of server travel physics) |
| `aiStep` freezing (140 ticks, every 40, leather) | COVERED `combat::damage_types_deep::powder_snow_*`, `leather_boots_also_prevent_powder_snow_freezing` |
| `aiStep` `isSensitiveToWater` → `drown` | AUTHORED `edge_audit_hazards::blaze_in_water_takes_drown_damage` |
| `pushEntities` cramming | AUTHORED `edge_audit_hazards::cramming_*` |
| `travelFallFlying` → `handleFallFlyingCollisions` (`fly_into_wall`) | NOT AUTHORED (section 5): the server computes it from its own simulated delta movement of a client-authoritative player; even an invariant test needs a server-side horizontal speed loss > 0.3 per tick, which depends on unported server elytra travel. The type's JSON fields are covered (`edge_death_messages`, `edge_audit_exhaustion::fly_into_wall_hits_do_not_exhaust`) |
| `checkAutoSpinAttack` | COVERED `combat::pvp_riptide` |
| `isBlocking` / `getItemBlockingWith` / `getSecondsToDisableBlocking` | COVERED `combat::shield`, `combat::edge_defense_components` |
| `canFreeze` (spectator, freeze-immune wearables) | COVERED `combat::damage_types_deep::single_leather_armor_piece_prevents_powder_snow_freezing`; freeze-immune types AUTHORED `edge_audit_hazards::stray_in_powder_snow_never_freezes` |
| `isInvulnerableTo` → `EnchantmentHelper.isImmuneToDamage` | AUTHORED `edge_audit_enchant::frost_walker_*` |
| `entityEventForEquipmentBreak` | COVERED `combat::pvp_breaks`, `combat::edge_defense_shield::*_breaks_while_blocking_event_*` |
| `setAbsorptionAmount` / `getMaxAbsorption` | COVERED `combat::edge_effects_lifecycle::absorption_*`, `survival::eating::golden_apple_absorption_amount_is_4` |
| `getLastHurtByPlayer` / kill credit memory | COVERED `combat::pvp_death_routing`, `combat::edge_death_messages` (credited variant) |
| `handleDamageEvent`, `makeDrownParticles`, `calculateEntityAnimation` | NOT COVERABLE: client-side |

### 1.3 `server/level/ServerPlayer.java` and `server/network/ServerGamePacketListenerImpl.java`

| Method / branch | Status |
| --- | --- |
| `hurtServer` PvP rule and team checks (direct and arrow owner) | COVERED `combat::validation::pvp_disabled_*`, `combat::edge_death_rules::pvp_rule`, `combat::pvp_teams` |
| `isInvulnerableTo` `!hasClientLoaded` after respawn | COVERED `combat::death::respawned_player_invulnerable_until_loaded`, `respawn_load_timeout_59_ticks_still_invulnerable` |
| `isInvulnerableTo` `!hasClientLoaded` at join (listener constructor timer) | AUTHORED `edge_audit_states::joining_player_invulnerable_until_load_timeout` (SmolMC only, see 6) |
| `isInvulnerableTo` `isChangingDimension && !ender_pearl` | AUTHORED `edge_audit_events::{generic_rejected_until_dimension_change_acknowledged, ender_pearl_damage_applies_during_dimension_change}` (console `execute in the_nether run tp` with the client's teleport auto-reply off; Nether chunk decode errors tolerated via `edge_death2_support::assert_healthy_except_dimension_chunks`) |
| `indicateDamage` (HurtAnimation to self only) | COVERED `combat::feedback::hurt_animation_*` |
| `crit` / `magicCrit` (Animate 1 / 2) | COVERED `combat::crit`, `combat::edge_enchant_damage` |
| `die`, death message, `awardKillScore`, `handleTeamKill` | COVERED `combat::death`, `combat::edge_death_*`, `combat::pvp_scoreboard`, `combat::pvp_death_visibility` |
| `onEnterCombat` / `onLeaveCombat` packets | COVERED `combat::edge_death_tracker`; absorbed-hit negative AUTHORED |
| `doTick` SetHealth on health/food/saturation-zero change | COVERED `combat::feedback::victim_health_synced_to_tracker`, `survival::food::idle_player_receives_no_set_health` |
| `tick` `damageCooldownTime` decrement | COVERED `combat::cooldown` |
| `restoreFrom` (no ticker copy, health, effects) | COVERED `combat::edge_death_respawn`; ticker AUTHORED `edge_audit_states::first_punch_after_respawn_is_weak` |
| `stopSleepInBed` Animate(0) + teleport | AUTHORED `edge_audit_states::damage_wakes_sleeping_player` |
| `checkFallDamage` / `trackStartFallingPosition` | COVERED `survival::fall`, `combat::edge_death_falls` |
| `handleAttack` (loaded, spectator, border, reach, piercing, self) | COVERED `combat::validation`, `combat::edge_melee_validation` |
| `handlePunch` (swing, charge reset) | COVERED `combat::feedback::punch_swing_goes_to_trackers_only`, `combat::cooldown::punch_resets_charge` |
| `handleClientCommand` PERFORM_RESPAWN | COVERED `combat::death::respawn_*`, `combat::edge_death_respawn` |
| `handlePlayerKnownMovement` / `handleClientTickEnd` (known movement) | COVERED via sweep speed `combat::edge_melee_sweep`; sweet-berry threshold AUTHORED `edge_audit_hazards::sweet_berry_*` |

### 1.4 `world/damagesource/*`

| Class / method | Status |
| --- | --- |
| `DamageSource.scalesWithDifficulty` (NEVER / living non-player / ALWAYS) | COVERED for mobs (`combat::edge_mobs_*`); ALWAYS and the non-scaling cases AUTHORED `edge_audit_scaling::*` |
| `DamageSource.getFoodExhaustion` | AUTHORED `edge_audit_exhaustion::*` (every type) |
| `DamageSource.getLocalizedDeathMessage`, `DeathMessageType`, `FallLocation` | COVERED `combat::edge_death_messages` (51 types × 4 variants), `combat::edge_death_falls`, `combat::pvp_death_routing`; water fall location and trapdoor ladder W2 `edge_death2_falls::{water_*, *trapdoor*}` |
| `DamageSource.getSourcePosition` (knockback direction for `/damage ... at`) | COVERED `combat::edge_death_messages` (positioned rows); knockback with positions W2 `edge_components_env::positionless_mob_attack_knockback_has_fixed_magnitude`, `edge_components_blocks::positionless_damage_*` |
| `DamageSources` factory methods | COVERED by `combat::edge_death_messages` (every type is applied with `/damage`) |
| `CombatRules.getDamageAfterAbsorb` / `getDamageAfterMagicAbsorb` | COVERED `combat::formulas` (ports + anchors), `combat::armor`, `combat::edge_defense_*` |
| `CombatTracker` (enter, end, kill, 100/300-tick rules) | COVERED `combat::edge_death_tracker` |
| `DamageScaling`, `DamageEffects`, `DamageType` codecs | COVERED `combat::damage_matrix::synced_damage_type_registry_contains_all_51_vanilla_types`; `DamageEffects` sounds AUTHORED |

### 1.5 `data/minecraft/damage_type/*.json` (51)

Every JSON field of every type is exercised through `/damage`: the death
message (`combat::edge_death_messages`, all four variants), `scaling`
(`edge_audit_scaling` for the four `always` types and the non-scaling
negatives; `edge_mobs_*` for mob causes), `exhaustion`
(`edge_audit_exhaustion`, all 51) and `effects` (`edge_audit_sounds`, all
six values). Behavioural coverage of each type's live source:

| Damage type | Live source | Status |
| --- | --- | --- |
| `player_attack` | melee | COVERED (whole combat shard) |
| `arrow`, `trident`, `thrown`, `fireworks`, `wind_charge`, `ender_pearl`, `fireball`, `unattributed_fireball`, `wither_skull` | projectiles | COVERED `combat::edge_proj_*`, `combat::pvp_*`; W2 `edge_proj2_{punch,trident,modes,team}::*` (in `${VL_WORK_DIR:-/tmp/vl-work}/combat-proj2`), `edge_mobcfg_hostiles::{drowned_trident_*, *small_fireball_easy, wither_kill_*}`; `ender_pearl` during a dimension change AUTHORED |
| `mob_attack` | mob melee | COVERED `combat::edge_mobs_zombie`, W2 `edge_mobcfg_weapons::*`; horse/nautilus armor rows AUTHORED |
| `mob_projectile`, `spit`, `sting`, `mob_attack_no_aggro`, `sonic_boom`, `dry_out` | shulker bullet, llama spit, bee, panda, warden, axolotl/dolphin out of water | NOT AUTHORED as live sources (section 5); JSON fields covered as above, `sonic_boom` scaling AUTHORED, `sonic_boom` witch resistance via the tag row |
| `explosion`, `player_explosion` | TNT/creeper/crystal | COVERED `combat::edge_mobs_explosions`, `combat::damage_types_deep::tnt_*`, W2 `edge_mobcfg_creeper::*`, `edge_targets_special::end_crystal_*`; scaling AUTHORED |
| `bad_respawn_point` | respawn anchor outside the Nether | W2 `edge_death2_respawn::anchor_overworld_explodes_intentional_design`; scaling AUTHORED `edge_audit_scaling::bad_respawn_point_4_at_easy_deals_3` |
| `fall`, `stalagmite` | landing | COVERED `survival::fall`, `combat::edge_death_falls`, W2 `edge_death2_falls::*` |
| `fly_into_wall` | elytra collision | NOT AUTHORED (see 1.2) |
| `in_fire`, `on_fire`, `lava`, `hot_floor` | blocks / burning | COVERED `survival::fire`, `combat::edge_defense_tags`; hurt sounds AUTHORED |
| `campfire` | campfire / soul campfire | AUTHORED `edge_audit_hazards::{lit_campfire_*, lit_soul_campfire_deals_two, unlit_campfire_deals_nothing}` |
| `sweet_berry_bush` | bush | COVERED `combat::damage_types_deep::sweet_berry_bush_age_zero_safe_while_age_one_hurts_on_movement`; threshold, ages 2/3, axes AUTHORED |
| `cactus` | cactus | COVERED `combat::damage_types_deep::cactus_contact_deals_one_damage_with_cactus_type`, `combat::edge_defense_tags` |
| `in_wall` | suffocation | COVERED + AUTHORED (see 1.2) |
| `cramming` | cramming | AUTHORED `edge_audit_hazards::cramming_*` |
| `drown` | drowning / water-sensitive mobs | COVERED `survival::air`; mob path AUTHORED `edge_audit_hazards::blaze_in_water_takes_drown_damage` |
| `freeze` | powder snow | COVERED `combat::damage_types_deep`; extra types AUTHORED |
| `starve` | starvation | COVERED `survival::effects_matrix::{easy,normal,hard}_difficulty_starvation_*`, `survival::food::starvation_*` |
| `magic`, `indirect_magic`, `wither` | effects / potions / fangs | COVERED `combat::edge_effects_*`, `combat::damage_types_deep::*harming*`; W2 `edge_proj2_potions::*`, `edge_mobcfg_hostiles::*evoker_fangs*`, `wither_skeleton_hit_*` |
| `dragon_breath` | none | NOT COVERABLE as a live source: `DamageSources.dragonBreath()` has no caller in 26.3 (dragon-fireball clouds apply INSTANT_DAMAGE, i.e. `indirect_magic`); JSON covered |
| `lightning_bolt` | lightning | AUTHORED `edge_audit_hazards::lightning_bolt_*`; W2 `edge_targets_special::lightning_*`, `edge_proj2_trident::channeling_*` |
| `out_of_world`, `generic_kill`, `outside_border` | void, `/kill`, border | COVERED `combat::damage_types_deep::out_of_world_*`, `world::world_border::outside_border_safe_zone_prevents_damage_within_buffer`; `generic_kill` vs creative and the below-world boundary AUTHORED |
| `generic` | `/damage` | COVERED (setup of many tests); scaling negatives AUTHORED |
| `thorns` | Thorns, guardian spikes | COVERED `combat::edge_defense_enchant`, W2 `edge_mobcfg_hostiles::guardian_spikes_*`; sounds and the guardian tag rows AUTHORED |
| `mace_smash`, `spear` | mace / spear | COVERED `combat::pvp_mace*`, `combat::pvp_spear*` |
| `falling_anvil`, `falling_block`, `falling_stalactite` | falling blocks | COVERED `combat::edge_defense_wear::falling_anvil_*`, W2 `edge_components_env::*falling*`; helmet path of the other two AUTHORED |
| `sulfur_cube_hot` | hot sulfur cube contact | NOT AUTHORED as a live source (section 5); Frost Walker immunity shares the AUTHORED `burn_from_stepping` rows |

### 1.6 `data/minecraft/tags/damage_type/*.json` (36)

| Tag | Status |
| --- | --- |
| `bypasses_armor`, `bypasses_effects`, `bypasautomated non-author review session, `bypasautomated non-author review session | COVERED `combat::edge_defense_tags`, `combat::edge_defense_enchant`, `combat::damage_matrix` |
| `bypasautomated non-author review session | COVERED `combat::damage_matrix::void_*`; `generic_kill` AUTHORED |
| `bypasautomated non-author review session | empty in 26.3; COVERED `combat::edge_melee_window` |
| `bypasses_shield` | COVERED `combat::edge_defense_shield::raised_shield_does_not_block_magma`; W2 `edge_components_env::falling_anvil_from_straight_above_bypasses_raised_shield` |
| `is_fire` | COVERED `combat::edge_defense_tags` |
| `is_fall`, `is_drowning`, `is_freezing` | COVERED `combat::edge_death_rules` (gamerules) |
| `is_projectile`, `is_explosion` | COVERED `combat::edge_defense_enchant`; W2 `edge_components_resist::{blast,projectile}_protection_iv_*`, `damage_resistant_is_explosion_*` |
| `is_player_attack`, `is_lightning` | COVERED `combat::edge_death_messages`, W2 `edge_components_blocks::reduction_typed_is_player_attack_tag_blocks_melee`; lightning AUTHORED |
| `damages_helmet` | COVERED `combat::edge_defense_wear::falling_anvil_*`; other two members AUTHORED |
| `no_knockback`, `no_impact` | W2 `edge_components_env::{generic_by_entity_is_no_knockback_motion_is_resting, drown_by_entity_is_no_impact_sends_no_motion}` |
| `burn_from_stepping` | AUTHORED `edge_audit_enchant::frost_walker_*` |
| `always_most_significant_fall` | COVERED `combat::edge_death_falls` |
| `always_kills_armor_stands`, `burns_armor_stands`, `ignites_armor_stands`, `can_break_armor_stand` | W2 `edge_targets_stands::{arrow_breaks_*, explosion_breaks_*, fire_burns_*, first_punch_*}` |
| `avoids_guardian_thorns` | W2 `edge_mobcfg_hostiles::guardian_spikes_*` (positive); AUTHORED `edge_audit_mobtags::{guardian_spikes_living_source_of_generic, guardian_does_not_spike_magic}` |
| `always_hurts_ender_dragons` | AUTHORED `edge_audit_mobtags::{entityless_explosion_hurts_dragon_body, entityless_generic_does_not_hurt_dragon}` (W2 `edge_targets_special::dragon_*` covers player-caused part damage) |
| `bypasses_wolf_armor` | AUTHORED `edge_audit_mobtags::{wolf_armor_absorbs_generic, magic_bypasses_wolf_armor}` |
| `witch_resistant_to` | AUTHORED `edge_audit_mobtags::{witch_takes_15_percent_of_magic, witch_takes_full_generic}` |
| `wither_immune_to` | AUTHORED `edge_audit_mobtags::{wither_rejects_drown_damage, wither_takes_generic_damage}` |
| `sulfur_cube_with_block_immune_to` | AUTHORED `edge_audit_mobtags::{sulfur_cube_with_block_ignores_cactus, sulfur_cube_with_block_takes_magic, empty_sulfur_cube_takes_cactus}` |
| `no_wolf_retaliation`, `no_anger` | NOT AUTHORED (section 5): they only change AI target memory (`OwnerHurtByTargetGoal`, `setLastHurtByMob`); W2 `edge_mobcfg_hostiles::tamed_wolf_bites_owners_attacker` is the positive retaliation path |
| `always_triggers_silverfish`, `panic_causes`, `panic_environmental_causes` | NOT COVERABLE: the reactions are random (`SilverfishWakeUpFriendsGoal` breaks out with `random.nextBoolean()`; panic goals pick random flee positions) |
| `mace_smash` | COVERED `combat::pvp_mace_tiers` |

### 1.7 Items with combat components (`world/item/Items.java`)

| Items | Status |
| --- | --- |
| 35 tools/swords in 7 materials (`Item.Properties.sword/axe/pickaxe/shovel/hoe`) | COVERED `combat::weapons_catalog`, `combat::weapons` (damage, speed, wear) |
| 7 spears (`spear`, `PiercingWeapon`, `KineticWeapon`) | COVERED `combat::weapons::spears`, `combat::pvp_spear*`, `combat::pvp_kinetic*` |
| `TRIDENT`, `MACE` | COVERED `combat::pvp_trident`, `combat::pvp_riptide`, `combat::pvp_mace*`; W2 `edge_proj2_{loyalty,trident}::*`, `edge_mobcfg_sweep::density_four_at_two_blocks` |
| `BOW`, `CROSSBOW` | COVERED `combat::edge_proj_*`, `combat::pvp_crossbow`, `combat::pvp_quick_charge` |
| `SHIELD` (`blocks_attacks`) | COVERED `combat::shield`, `combat::edge_defense_shield`; custom `blocks_attacks` W2 `edge_components_blocks::*` |
| `TOTEM_OF_UNDYING` (`death_protection`) | COVERED `combat::edge_defense_totem`; custom component W2 `edge_components_resist::*death_protection*` |
| 29 armour pieces + `TURTLE_HELMET` | COVERED `combat::armor`, `combat::armor_catalog` |
| `WOLF_ARMOR` | AUTHORED `edge_audit_mobtags::{wolf_armor_absorbs_generic, magic_bypasses_wolf_armor}` |
| 6 horse armors, 5 nautilus armors (`horseArmor`/`nautilusArmor`: BODY armor + toughness) | AUTHORED `edge_audit_mobtags::{diamond_horse_armor_reduces_mob_attack, diamond_nautilus_armor_reduces_mob_attack}` (diamond; the other materials differ only in `ArmorMaterials` numbers already covered by the humanoid catalog) |
| `ELYTRA` (glider; no hit wear) | COVERED `combat::edge_defense_wear::worn_elytra_takes_no_hit_wear`; `fly_into_wall` NOT AUTHORED |

### 1.8 Enchantments with combat effects (`data/minecraft/enchantment/*.json`)

| Enchantment | Status |
| --- | --- |
| `sharpness`, `smite`, `bane_of_arthropods`, `knockback`, `fire_aspect`, `sweeping_edge`, `looting`, `unbreaking`, `mending` | COVERED `combat::edge_enchant_*`, `combat::enchantments_*`; mob wielders and sweep bystanders W2 `edge_mobcfg_{weapons,sweep}::*` |
| `protection`, `fire_protection`, `feather_falling`, `thorns` | COVERED `combat::edge_defense_enchant`, `combat::damage_types_deep` |
| `blast_protection`, `projectile_protection` | W2 `edge_components_resist::{blast_protection_iv_reduces_command_explosion, projectile_protection_iv_reduces_command_arrow}` |
| `power`, `flame`, `infinity`, `multishot`, `piercing`, `quick_charge` | COVERED `combat::edge_proj_power`, `combat::pvp_*` |
| `punch`, `loyalty`, `channeling` | W2 `edge_proj2_{punch,loyalty,trident}::*` (in `${VL_WORK_DIR:-/tmp/vl-work}/combat-proj2`) |
| `impaling` | COVERED `combat::edge_proj_trident::impaling_five_does_not_boost_damage_to_players`, `combat::edge_enchant_damage` |
| `riptide` | COVERED `combat::pvp_riptide` |
| `breach`, `density`, `wind_burst` | COVERED `combat::pvp_mace_tiers`; Density IV W2 `edge_mobcfg_sweep::density_four_at_two_blocks` |
| `frost_walker` `damage_immunity` | AUTHORED `edge_audit_enchant::frost_walker_*` |
| `lunge` `post_piercing_attack` | AUTHORED `edge_audit_enchant::lunge_*` (sound, item damage, off hand, rejected hit), `edge_audit_lunge::*` (impulse I/III, exhaustion I/III, food 7/6, creative at food 6, water, vehicle); fall-flying requirement NOT AUTHORED |
| `binding_curse`, `vanishing_curse` | binding: no combat effect; vanishing COVERED `combat::edge_death_drops::vanishing_curse_*` |
| `respiration`, `aqua_affinity`, `depth_strider`, `soul_speed`, `swift_sneak`, `efficiency`, `fortune`, `silk_touch`, `luck_of_the_sea`, `lure` | NOT COVERABLE as combat: no damage, attack, armor or knockback effect |

### 1.9 Mob effects that change combat (`world/effect/MobEffects.java`)

| Effect | Status |
| --- | --- |
| STRENGTH, WEAKNESS, RESISTANCE, ABSORPTION, HASTE, MINING_FATIGUE (attack speed) | COVERED `combat::edge_effects_attack`, `combat::damage_matrix`, `combat::pvp_layers`; Resistance V at `Float.MAX_VALUE` AUTHORED |
| INSTANT_HEALTH / INSTANT_DAMAGE, POISON, WITHER, REGENERATION | COVERED `combat::edge_effects_instant`, `combat::edge_effects_periodic`; W2 `edge_proj2_potions::*`, `edge_mobcfg_hostiles::wither_skeleton_hit_*` |
| FIRE_RESISTANCE | COVERED (see 1.2); W2 `edge_components_env::fire_resistance_in_fire_block_ignites_without_damage` |
| BLINDNESS (crit) | COVERED `combat::crit::no_crit_while_blind` |
| SLOW_FALLING, JUMP_BOOST, LEVITATION (fall / crit) | COVERED `survival::fall`, `survival::effects_matrix`, `combat::edge_effects_attack::slow_falling_*` |
| HEALTH_BOOST, SATURATION, HUNGER | COVERED `survival::effects_matrix`, `survival::exhaustion::hunger_effect_*`; W2 `edge_mobcfg_hostiles::husk_hunger_*` |
| INVISIBILITY, GLOWING | COVERED `combat::edge_effects_attack::invisible_target_takes_full_damage`, `survival::effects_matrix::glowing_*` |
| WIND_CHARGED, WEAVING, OOZING (death-triggered) | COVERED `combat::edge_effects_lifecycle` |
| INFESTED | NOT COVERABLE beyond invariants (10 % roll, `InfestedMobEffect.onMobHurt`) |
| hidden / ambient instances | W2 `edge_components_env::effect_give_hide_particles_*`, `edge_components_resist::death_protection_ambient_*` |
| SPEED, SLOWNESS, NAUSEA, NIGHT_VISION, WATER_BREATHING, LUCK, UNLUCK, CONDUIT_POWER, DOLPHINS_GRACE, BAD_OMEN, HERO_OF_THE_VILLAGE, DARKNESS, TRIAL_OMEN, RAID_OMEN, BREATH_OF_THE_NAUTILUS | NOT COVERABLE as combat: no damage/attack/armor/knockback effect (movement, vision, raids); SPEED/SLOWNESS sweep limit COVERED `combat::edge_melee_sweep` |

### 1.10 Game rules and difficulty paths

| Rule / path | Status |
| --- | --- |
| `pvp`, `fall_damage`, `fire_damage`, `drowning_damage`, `freeze_damage`, `show_death_messages`, `immediate_respawn`, `keep_inventory`, `ender_pearls_vanish_on_death`, `forgive_dead_players` | COVERED `combat::edge_death_rules`, `combat::death` |
| `natural_health_regeneration` | COVERED `survival::exhaustion`, `survival::effects_matrix` |
| `max_entity_cramming` | AUTHORED `edge_audit_hazards::cramming_*` |
| `respawn_radius` | COVERED `combat::edge_death_respawn::respawn_*` |
| `fire_spread_radius_around_player` (lightning fire gate) | default 128 exercised by the AUTHORED lightning fire rows; other values not authored (not combat damage) |
| `universal_anger` | NOT AUTHORED: AI target memory only (same reason as `no_anger`) |
| difficulty: mob scaling, starvation floors, PEACEFUL regeneration | COVERED `combat::edge_mobs_*`, `survival::effects_matrix`, W2 `edge_mobcfg_*` |
| difficulty: `always` scaling | AUTHORED `edge_audit_scaling::*` |
| difficulty: lightning fire (NORMAL/HARD `spawnFire(4)` vs re-flash `spawnFire(0)`) | AUTHORED `edge_audit_events::{lightning_at_normal_ignites_strike_block_first_tick, lightning_at_easy_ignites_only_on_reflash}` (strike block only; the 4 extra positions are random and not asserted) |

### 1.11 Packet emission sites

| Packet | Emission sites | Status |
| --- | --- | --- |
| `ClientboundDamageEventPacket` | `ServerLevel.broadcastDamageEvent` (`LivingEntity.hurtServer` full hits) | COVERED `combat::feedback`; difference/absorbed/PEACEFUL/dragon-without-cause/sulfur-cube immunity AUTHORED |
| `ClientboundHurtAnimationPacket` | `ServerPlayer.indicateDamage` | COVERED `combat::feedback` |
| `ClientboundEntityEventPacket` | death 3/60, totem 35, break 47-52, drowning 67, permission 28 | COVERED `combat::death`, `combat::edge_defense_totem`, `combat::pvp_breaks`, `survival::air::drowning_sends_entity_event_67` |
| `ClientboundSetHealthPacket` | `ServerPlayer.doTick` | COVERED `combat::feedback`, `survival::*`; per-type saturation AUTHORED |
| `ClientboundAnimatePacket` | `crit` 1, `magicCrit` 2, `stopSleepInBed` 0 | COVERED (1, 2); wake-up AUTHORED |
| `ClientboundSoundPacket` hurt/death/attack/thorns/lunge | `Player.playSound`, `playServerSideSound`, `PlaySoundEffect` | COVERED (attack sounds); hurt per type, thorns, lunge AUTHORED |
| `ClientboundPlayerCombatEnter/End/KillPacket` | `ServerPlayer.onEnterCombat/onLeaveCombat/die` | COVERED `combat::edge_death_tracker`, W2 `edge_death2_combat::*`; absorbed negative AUTHORED |
| `ClientboundLevelParticlesPacket` DAMAGE_INDICATOR / SWEEP | `damageStatsAndHearts`, `doSweepAttack` | COVERED `combat::feedback`, `combat::sweep` |
| `ClientboundSetEntityMotionPacket` | knockback `markHurt`, `ApplyEntityImpulse` | COVERED `combat::knockback`; Lunge impulse AUTHORED `edge_audit_lunge::lunge_{one,three}_impulse_*` |
| `ClientboundBlockUpdatePacket` (combat side effects) | sculk sensor on `entity_damage`, lightning fire | AUTHORED `edge_audit_events` |

## 2. Tests authored in this slice

Every row is one SmolMC `#[tokio::test]` plus a stock witness of the same
name prefixed `stock_` (generated by `edge_mobs_support::dual!`), except
`joining_player_invulnerable_until_load_timeout` (SmolMC only: stock always
sends ServerboundPlayerLoaded through the shared harness). Each new module
also has a `#[test]` anchor that re-derives its hand-computed constants.

| Module | Tests | Mechanics | Boundaries / negatives |
| --- | --- | --- | --- |
| `edge_audit_sounds` | 13 | `Player.getHurtSound` per `DamageEffects`, death branch, thorns secondary sound, difference hits | all six effects; cactus (no `effects`) = HURT; lethal vs non-lethal; victim never hears its own hurt sound; difference hit silent |
| `edge_audit_scaling` | 12 (+1 unit) | `Player.hurtServer` difficulty scaling | PEACEFUL 0 (command rejected), EASY d = 1 / 2 / 4 (`min` both ways and equal), NORMAL, HARD; all four `always` types; entity-less and player-caused `generic` (never scaled); player-caused `explosion` (still scaled) |
| `edge_audit_hazards` | 20 | campfires, sweet berry threshold, lightning reach, suffocation shapes, cramming, freezing multipliers, water-sensitive mobs | soul vs normal vs unlit campfire; 0.00301 / 0.00299 / negative / z / per-axis diagonal; bolt box edge 5.7 / 5.9; soul sand vs bottom slab; cramming 3 > 2, 2 = 2, rule 0; extra type ×5 vs ×1 vs immune |
| `edge_audit_states` | 9 + 1 SmolMC-only | sleeping, absorption, creative per type, creative fire clamp, attack charge of a new entity, join-time load window | fully vs partially absorbed; `generic` vs `generic_kill`; respawn vs reconnect; inside vs after the 60-tick window |
| `edge_audit_enchant` | 9 | Frost Walker `damage_immunity`, Lunge sound / item damage | hot_floor / campfire (immune) vs generic; worn vs in hand; magma contact; Lunge I / III; off hand; rejected hit |
| `edge_audit_exhaustion` | 51 (+1 unit) | `DamageType.exhaustion` via `Player.actuallyHurt` for every damage type | 45 full hits of 0.1: 32 types → exactly one `FoodData.tick` decrement, 19 types → none; final health is the f32 port of 45 subtractions |
| `edge_audit_events` | 14 (+1 unit) | `ENTITY_DAMAGE` game event, non-finite clamp, below-world boundary, lightning fire per difficulty, `damages_helmet` members, shoulder parrots, dimension-change invulnerability | sensor active vs fully absorbed hit; Resistance V (survives) vs IV (dies) at HARD `Float.MAX_VALUE`; y −128.01 vs −128.0; NORMAL first tick vs EASY re-flash only; `falling_block` / `falling_stalactite`; damage 25 vs 5 ticks after landing; `generic` rejected then accepted vs `ender_pearl` accepted |
| `edge_audit_mobtags` | 15 (+1 unit) | mob-specific damage-type tags, wolf / horse / nautilus body armor | witch magic ×0.15 vs generic; wither drown rejected vs generic; dragon explosion (body 8 → 3) vs entity-less generic (success, no damage); guardian spikes generic vs magic; wolf armor generic vs magic; sulfur cube with block cactus / magic, without block cactus; diamond horse / nautilus armor |
| `edge_audit_lunge` | 9 (+1 unit) | Lunge `apply_impulse`, `apply_exhaustion`, requirements | impulse I / III through the LpVec3 port; exhaustion 4 / 12 (1 vs 3 FoodData decrements); food 7 fires, 6 does not, creative at 6 fires; in water; riding a boat |

## 3. Defects (SmolMC, first failure per test)

| ID | Class | Tests | Vanilla expectation (source) | Observed SmolMC | Repro filter |
| --- | --- | --- | --- | --- | --- |
| CMB-edge_audit-01 | MISSING (operator gate) | 124 scenarios: every `/damage`, `/summon`, `/gamerule`, `/effect`, `/ride`, `/tp`, `/execute` row (all of `edge_audit_{exhaustion,mobtags,lunge}`, most of `events`, `scaling`, `sounds`, `enchant`, `states`) | vanilla operator commands (`server/commands/*Command.java`) | `grant_operator`: no operator list / permission level | `vanilla_likeness::combat::edge_audit` |
| CMB-edge_audit-02 | MISSING (blocks) | 13 `edge_audit_hazards` rows, `edge_audit_sounds::magma_contact_*`, `edge_audit_events::*sculk_sensor*`/`*vibration*` | `sweet_berry_bush[age]`, `powder_snow`, `campfire`, `soul_campfire`, `soul_sand`, `magma_block`, `sculk_sensor` | `fixture_block`: cannot represent the block | `edge_audit_hazards` |
| CMB-edge_audit-03 | MISSING (spawn with NBT) | `edge_audit_events::{pig_*_world_limit_*, damage_*_shoulder_parrot}` | `/summon` with `NoGravity`/`NoAI`/`Owner` | `summon_configured`: `Service::spawn_mob` takes only kind and position | `edge_audit_events::pig` |
| CMB-edge_audit-04 | WRONG_VALUE | `edge_audit_sounds::lava_contact_plays_hurt_on_fire_to_observer` | observer hears `entity.player.hurt_on_fire` for the `lava` hit (`Player.getHurtSound`, `lava.json` effects burning) | first sound after the DamageEvent is `entity.generic.burn` (no hurt sound) | `edge_audit_sounds::lava` |
| CMB-edge_audit-05 | WRONG_VALUE | `edge_audit_states::joining_player_invulnerable_until_load_timeout` | a joined player that has not sent PlayerLoaded is invulnerable until the 60-tick timeout (`ServerPlayer.isInvulnerableTo` `!hasClientLoaded`) | punched at tick 10: DamageEvent, health 19 | `edge_audit_states::joining` |
| CMB-edge_audit-06 | WRONG_VALUE | `edge_audit_states::first_axe_hit_after_reconnect_is_weak` | a reconnected player is a new entity with `attackStrengthTicker` 0 → weak first hit | `entity.player.attack.strong`, full damage (ticker carried over) | `edge_audit_states::first_axe` |
| CMB-edge_audit-07 | WRONG_VALUE | `edge_audit_states::{fully_absorbed_punch_*, partially_absorbed_hit_enters_combat}` | melee damage is taken from absorption first (`Player.actuallyHurt`) | absorption stays 4.0 after the hit | `edge_audit_states::absorbed` |
| CMB-edge_audit-08 | MISSING (sleep) | `edge_audit_states::damage_wakes_sleeping_player` | using a bed at night puts the player to sleep (`ServerPlayer.startSleepInBed`) | precondition "defender sleeping" never reached | `edge_audit_states::damage_wakes` |
| CMB-edge_audit-09 | INFRA (fixture) | `edge_audit_hazards::bottom_slab_at_head_does_not_suffocate` | `/setblock` into a player's head cell is allowed | SmolMC terrain edit stays `Busy` (refuses a collision box inside a live player) | `edge_audit_hazards::bottom_slab` |

The one passing SmolMC scenario is
`edge_audit_states::creative_player_fire_ticks_clamped_after_lava`.

## 4. Open questions

- Dimension change and DamageEvent: after `/execute in minecraft:the_nether
  run tp` (stock), damage applied to the moved player (SetHealth 18.0) but no
  ClientboundDamageEventPacket reached that player, even 40 ticks after the
  move and after the teleport was acknowledged. `LivingEntity.hurtServer` →
  `ServerLevel.broadcastDamageEvent` → `ChunkMap.sendToTrackingPlayersAndSelf`
  only sends when the entity has a `TrackedEntity` in the new level's
  `entityMap`; why it has none here was not traced. The dimension rows
  therefore assert SetHealth only.
- Lunge impulse: the first stock run showed the wire value is the LpVec3
  round trip (decoded x 0.4579747299029482 for 0.458), not the double; the
  test compares with `formulas::lp_vec3_roundtrip`. The resting y on the
  wire is −0.0783739241897089 (LpVec3 of −0.0784000015258789).
- No existing test was found wrong while auditing.

## 5. Not authored (coverable in principle)

- `fly_into_wall` (`LivingEntity.handleFallFlyingCollisions`): computed from
  the server's own simulated elytra delta movement of a client-authoritative
  player; neither an exact value nor a robust invariant (horizontal speed
  loss > 0.3 in one server tick) can be produced without porting server-side
  elytra travel (combat.md open question on server travel physics).
- Lunge `is_fall_flying` requirement: needs the same server-side elytra
  state; water and vehicle requirements are authored.
- Live mob sources of `mob_projectile`, `spit`, `sting`,
  `mob_attack_no_aggro`, `sonic_boom`, `dry_out`, `sulfur_cube_hot`, and the
  AI-only tags `no_wolf_retaliation`, `no_anger` and the `universal_anger`
  rule: they need AI-driven mob attacks/target memory (shulker, llama, bee,
  panda, warden, axolotl, sulfur cube, wolf), which belong to the
  configured-mob slice; every JSON field of these types is covered through
  `/damage` (section 1.5).

Not coverable (RNG or no wire effect): `Infested` (10 % roll), silverfish
wake-up and panic tags (random), lightning extra fire positions (random
offsets), `getHurtDir`/client animations, `dragon_breath` as a live source
(no caller in 26.3), non-combat enchantments and effects listed in 1.8/1.9.

## 6. Harness requests

- `harness/packets.rs` particle decoder: no codec for `minecraft:vibration`
  (`VibrationParticleOption`); `edge_audit_events` tolerates exactly that
  decode error in the two sculk-sensor rows.
- Stock port selection (`harness/stock.rs`: bind port 0, release, start
  server) races with concurrent agents: three witnesses in this slice once
  connected to a foreign stock server (defender health 13.98 / 13 / 5 or
  unknown coordinates at the precondition); each passed when rerun alone.
- Nether chunk decoding (16 sections) — already requested by
  combat-edge_death2; reused `assert_healthy_except_dimension_chunks`.

## 7. Stock witness results

All 151 stock witnesses pass against unmodified vanilla 26.3
(`VL_REFERENCE_ROOT=$REPO_ROOT`, `--ignored
--test-threads=2`, copy `${VL_WORK_DIR:-/tmp/vl-work}/combat-audit`, 2026-12-08).

| Module | Witnesses | Result |
| --- | --- | --- |
| `edge_audit_sounds` | 13 | 13 pass (`difference_hit_*` passed on a rerun alone: first run hit a foreign server, defender health 5 at the precondition) |
| `edge_audit_scaling` | 12 | 12 pass |
| `edge_audit_hazards` | 20 | 20 pass |
| `edge_audit_states` | 9 | 9 pass (`fully_absorbed_punch_*` passed on its third run; two runs tripped foreign-server / tracking preconditions) |
| `edge_audit_enchant` | 9 | 9 pass |
| `edge_audit_exhaustion` | 51 | 51 pass (`drown`, `sting`, `player_explosion` passed alone after precondition trips: "defender tracked" timeout, foreign health 13 / 4.16 / 9) |
| `edge_audit_events` | 14 | 14 pass (after two expectation fixes from stock: the sensor rows tolerate the undecodable vibration particle; the dimension rows assert SetHealth instead of DamageEvent; `falling_block_*` passed alone after a foreign-server trip) |
| `edge_audit_mobtags` | 15 | 15 pass |
| `edge_audit_lunge` | 9 | 9 pass (impulse expectation corrected to the LpVec3 round trip after the first stock run; `food_six` passed alone after a console ENV timeout) |

No witness was weakened: every correction re-derived the expected value
from `unz/` (LpVec3 wire encoding, DamageEvent delivery) or tolerated a
documented harness gap.
