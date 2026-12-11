# Combat edge cases: data-component combat and effect follow-ups (`edge_components_*`)

Module files: `crates/sessions/src/vanilla_likeness/combat/edge_components_{support,weapon,blocks,resist,env,attrs}.rs`
Run (SmolMC): `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_components`
Run (stock witnesses): `VL_REFERENCE_ROOT=<repo> scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_components -- --ignored --test-threads=2`
Status of every test: **awaiting independent validation**.

Scope: closes the "not yet covered" and open items of
`combat-edge_defense.md` and `combat-edge_effects.md` that stock `/give`,
`/item replace` with components, `/effect ... true`, `/damage ... at|by`
and `/setblock` can set up: custom `weapon`, `blocks_attacks` on
non-shield items, `damage_resistant`, `death_protection` on non-totems,
`attribute_modifiers` slot groups, `minimum_attack_charge`,
`max_damage`/`unbreakable` on weapons, hidden-particle and ambient
effects, Fire Resistance in fire blocks, `bypasses_shield` from straight
above, `no_knockback`/`no_impact` motion, positive Blast/Projectile
Protection, and a totem without `death_protection`.

Every scenario is a `Backend` function generated twice by
`edge_melee_support::dual_cases!` (SmolMC `#[tokio::test]` plus an
`#[ignore = "requires stock vanilla 26.3"]` witness in a `stock` submodule).
Setup reuses `edge_melee_support::{arena, exact, resting, first_motion}`,
`pvp_support::{equip, op_command, living_flags, combat_kills}`,
`pvp_layers::{hit, effect}`, `edge_defense_support::{raise_shield, wear,
step, dtype_names, health_values, removed}`, `edge_death_common::weaken`
and `edge_effects_support::{effect_packets, meta_values}`. Each component
item is checked as a PRECONDITION after `/item replace` by decoding the
synced component (`expect_component`), so a mistyped SNBT argument fails
the stock witness instead of passing for the wrong reason.

## Harness patch (required for `edge_components_attrs`)

`docs/vanilla-likeness/areas/combat-edge_components-harness.patch` adds two
item-component codecs to `harness/packets.rs` (additions only):
`attribute_modifiers` (`ItemAttributeModifiers.STREAM_CODEC`: attribute
registry id, `AttributeModifier` id/amount/operation, slot group, display
dispatch) as `Component::AttributeModifiers`, and `minimum_attack_charge`
(`ByteBufCodecs.FLOAT`) as `Component::Float`. Without it every
`edge_components_attrs` test fails on both backends with a decode error
(`harness has no codec for data component ...`, INFRA). All other modules
use only codecs already in main.

## Results

SmolMC (`edge_components`, 56 tests): **1 pass, 55 fail**. 54 fail at the
operator gate (`grant_operator`: `MISSING FUNCTIONALITY ... cannot grant
operator status`, PRM-01) before any behavior under test, because every
component item needs the vanilla `/item replace` path and every `/damage`
or `/effect ... true` needs a gamemaster source; 1 fails at
`fixture_block` (anvil not representable). The pass is
`edge_components_env::fire_resistance_in_fire_block_ignites_without_damage`.

Stock vanilla 26.3 (56 witnesses, `--test-threads=2`): **56 pass, 0 fail**
(final runs; the harness patch was applied in the copy for the 13
`attrs` witnesses).

## Coverage

| Mechanic | Vanilla source (`unz/net/minecraft/...`, `unz/data/minecraft/...`) | Tests (`combat::edge_components_*`) | Boundaries / paths |
| --- | --- | --- | --- |
| `weapon.item_damage_per_attack` | `ItemStack.postHurtEnemy`, `hurtAndBreak`, `applyDamage` | `weapon::weapon_item_damage_per_attack_{zero_keeps_sword_pristine,five_wears_five}` | 0 (no wear), 5; default 1 is already covered |
| `max_damage` on a weapon, break | `ItemStack.setDamageValue` clamp, `isBroken`, `LivingEntity.entityEventForEquipmentBreak` | `weapon::weapon_wear_breaks_sword_at_custom_max_damage_event_47` | wear 5 > max 3 clamps and breaks; event 47 to self and tracker; the hit still lands |
| `unbreakable` on a weapon | `ItemStack.isDamageableItem`, `processDurabilityChange` | `weapon::unbreakable_sword_is_not_worn_or_broken` | damage 1560/1561 stays, no break |
| `weapon.disable_blocking_for_seconds` on a non-axe / non-active item | `LivingEntity.getSecondsToDisableBlocking`, `Player.blockUsingItem`, `BlocksAttacks.disable` | `weapon::stick_weapon_disable_three_seconds_disables_shield_sixty_ticks`, `weapon::disabling_weapon_in_offhand_does_not_disable` | 3 s → 60 ticks on a stick; off-hand disabler inert |
| `blocks_attacks.disable_cooldown_scale` | `BlocksAttacks.disableBlockingForTicks` | `weapon::shield_disable_cooldown_scale_{zero_never_disables,two_doubles_axe_cooldown}` | 0 → no cooldown/stop/sound; 2 → 200 ticks; default item damage (1,0,1) → wear 9 |
| `blocks_attacks` on a non-shield item, codec defaults | `Item.use`, `getUseDuration`, `BlocksAttacks.CODEC` | `blocks::default_blocks_attacks_stick_blocks_without_sound_or_event` | no sound, no DamageEvent, nodamage + hurt sound, no weapon wear |
| `block_delay_seconds` rounding | `blockDelayTicks` (`Math.round`), `getItemBlockingWith`, `updateUsingItem` | `blocks::block_delay_0125_rounds_to_three_ticks_{unblocked_at_two,blocked_at_three}` | 0.125 s → 3 ticks; exact player ticks k = 2 / 3 |
| `damage_reductions` type sets | `DamageReduction.resolve`, `tags/damage_type/is_player_attack.json` | `blocks::reduction_typed_{arrow_does_not_reduce_melee,is_player_attack_tag_blocks_melee}` | direct id excluding / tag including the source |
| `damage_reductions` partial, sum, clamp | `resolveBlockedDamage`, `hurtServer` (`onBlocked` vs DamageEvent, return value) | `blocks::reduction_base_one_factor_half_takes_two_and_a_half`, `blocks::reductions_sum_two_and_three_takes_two`, `blocks::reduction_base_ten_clamps_to_dealt_damage` | 4.5 blocked (2.5 taken, no DamageEvent, weapon worn); 2+3; 10 clamped to 7 |
| `horizontal_blocking_angle` | `applyItemBlocking` (`acos`), `resolve` (`0.017453292F * angle`) | `blocks::angle_45_{blocks_at_40_degrees,does_not_block_at_50_degrees}`, `blocks::angle_180_blocks_from_directly_behind` | 40°/50° around 45°; 180° from behind |
| Position-less source angle (`3.1415927410125732D`) | `applyItemBlocking`, `DamageCommand` | `blocks::positionless_damage_{blocked_by_180_degrees,not_blocked_by_90_degrees}` | exact float tie at 180° blocks |
| `item_damage` threshold/base/factor | `ItemDamageFunction.apply`, `hurtBlockingItem` | `blocks::item_damage_{at_threshold_five_wears_four,below_threshold_wears_nothing}` | 5.0 at threshold → 4; 4.0 below → 0 |
| `bypassed_by` on a non-shield | `applyItemBlocking` | `blocks::bypassed_by_player_attack_lets_melee_through` | direct id |
| Custom block / disabled sounds, cooldown group | `BlocksAttacks.onBlocked`, `disable`, `ItemCooldowns.getCooldownGroup` | `blocks::custom_block_and_disable_sounds_and_stick_cooldown` | volumes 1.0 / 0.8, pitch [0.8, 1.2), source 7, position; group `minecraft:stick` 100 |
| `damage_resistant` on armor | `ItemStack.canBeHurtBy`, `doHurtEquipment`, `getDamageAfterArmorAbsorb` | `resist::damage_resistant_player_attack_chestplate_reduces_but_is_not_worn`, `resist::damage_resistant_is_explosion_skips_only_that_piece` | direct id vs melee; `#is_explosion` with `/damage explosion` (EASY 10 → 6); other piece still worn |
| `death_protection` on a non-totem | `checkTotemDeathProtection`, `DeathProtection`, consume effects | `resist::empty_death_protection_stick_pops_to_one_health_without_effects`, `resist::death_protection_ambient_speed_effect_flags_and_tracker_ambience`, `resist::death_protection_clear_all_and_probability_zero`, `resist::mainhand_death_protection_component_used_before_offhand_totem` | empty list (health 1.0, no effects, stack 2 → 1); ambient/no-icon effect (flags 11, tracker index 11 true); clear_all + probability 0; main hand before off-hand totem |
| Totem without `death_protection` | `checkTotemDeathProtection` | `resist::totem_without_death_protection_component_dies` | `[!death_protection]` → death |
| Blast / Projectile Protection positive | `enchantment/{blast,projectile}_protection.json`, `getDamageAfterMagicAbsorb` | `resist::blast_protection_iv_reduces_command_explosion`, `resist::projectile_protection_iv_reduces_command_arrow` | EPF 8 after armor; explosion EASY-scaled, arrow by a player unscaled |
| Hidden-particle effect | `EffectCommands.giveEffect`, `ClientboundUpdateMobEffectPacket`, `updateSynchronizedMobEffectParticles` | `env::effect_give_hide_particles_sends_blend_only_and_no_tracker_particles` | flags 8; no particles to trackers |
| Ambient effect | as above (`ambient` via a death-protection effect) | `resist::death_protection_ambient_speed_effect_flags_and_tracker_ambience` | flags 11; DATA_EFFECT_AMBIENCE_ID true |
| Fire Resistance vs fire block | `BaseFireBlock.entityInside`/`fireIgnite`, `LivingEntity.hurtServer`, `Entity.baseTick` | `env::fire_resistance_in_fire_block_ignites_without_damage` | ignited (flag bit 0) but no `in_fire`/`on_fire` damage for 40 ticks |
| `bypasses_shield` from straight above | `applyItemBlocking` (zero vector → `acos(0)` inside 90°), `bypasses_shield.json`, `FallingBlockEntity`, `AnvilBlock` | `env::falling_anvil_from_straight_above_bypasses_raised_shield`, `env::falling_block_from_straight_above_is_blocked_by_shield`, `env::real_falling_anvil_bypasses_raised_shield` | `/damage ... at` above: anvil bypasses, falling_block blocked (wear 5); real anvil 8.0 through a raised shield |
| `no_knockback` / `no_impact` motion | `hurtServer` (`markHurt`, `dealDefaultKnockback`), `ServerEntity.sendChanges`, tags | `env::generic_by_entity_is_no_knockback_motion_is_resting`, `env::drown_by_entity_is_no_impact_sends_no_motion`, `env::mob_attack_by_entity_knocks_back_from_the_attacker`, `env::positionless_mob_attack_knockback_has_fixed_magnitude` | resting motion sent; no motion; knockback from the attacker; random direction with fixed 0.4 magnitude and y |
| `attribute_modifiers` slot groups | `ItemAttributeModifiers`, `EquipmentSlotGroup`, `Player.attack` | `attrs::attack_damage_{mainhand_modifier_in_mainhand_applies,mainhand_modifier_in_offhand_is_ignored,hand_modifier_in_offhand_applies}`, `attrs::armor_modifier_{any_on_held_item_counts,armor_group_on_held_item_ignored}` | mainhand/offhand/hand; any vs armor on a held item |
| Item knockback attributes | `LivingEntity.knockback`, `getKnockback`, `Player.causeExtraKnockback` | `attrs::knockback_resistance_one_on_chestplate_cancels_knockback`, `attrs::attack_knockback_two_adds_extra_knockback_one` | resistance 1 (also: component replaces default armor); +2 → extra 1.0 |
| `sweeping_damage_ratio` | `Player.doSweepAttack` | `attrs::sweeping_damage_ratio_half_scales_bystander_damage` | 1 + 0.5 · 7 = 4.5 |
| `entity_interaction_range` | `isWithinAttackRange`, `AttackRange.defaultFor` | `attrs::interaction_range_{plus_two_mainhand_reaches_seven,modifier_in_offhand_does_not_extend_reach}` | distance 7.0 between default 6 and extended 8 |
| `attack_speed` from an item | `getCurrentItemAttackStrengthDelay`, `getAttackStrengthScale` | `attrs::attack_speed_minus_three_scales_second_hit` | delay 20, second hit 10 ticks later at scale 0.525 (also cooldown exactly 10) |
| `minimum_attack_charge` on a sword | `Player.cannotAttackWithItem`, attack handler | `attrs::minimum_attack_charge_one_{drops_attack_at_seven_ticks,allows_attack_at_eight_ticks}` | (k + 5) / 12.5 below / above 1 |

## Traps found while tracing (each changes an expected value)

- A fully blocked hit still takes the first-hit branch of
  `LivingEntity.hurtServer` (`tookFullDamage`), so the hurt sound is played
  even though no damage and no DamageEvent happen (stock: `entity.player.hurt`
  plus `entity.player.attack.nodamage`). My first expectation missed this;
  the stock witness caught it and the expectation was re-derived from
  `hurtServer` lines 1340-1343.
- A partly blocked hit with a BLOCKS_ATTACKS item sends **no** DamageEvent
  (`onBlocked` replaces `broadcastDamageEvent`) although health drops.
- Replacing `blocks_attacks` on a shield drops its sounds, its
  `bypassed_by` and its `(3, 1, 1)` wear unless written explicitly.
- Replacing `attribute_modifiers` drops the item's default modifiers (a
  diamond chestplate with only knockback resistance has 0 armor; a sword
  with only a sweep ratio has attack damage 1).
- A source straight above the player normalises to `Vec3.ZERO`; `acos(0)`
  (1.5707963267948966) is not greater than `0.017453292F * 90F`
  (1.5707963705062866), so it is inside a 90° arc. Only `bypassed_by`
  (anvils) lets it through.
- Position-less sources use angle `3.1415927410125732D`, which equals the
  180° threshold, so a 180° reduction blocks them.
- `/damage` of a fully blocked hit fails with `commands.damage.invulnerable`
  because `hurtServer` returns false.
- `minimum_attack_charge` rejects before `Player.attack`: no sound, no
  ticker reset. An allowed attack inside the target's damage window plays
  `nodamage`.

## Defects (SmolMC)

Repro: `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::<test> -- --nocapture`.

| ID | Class | Test(s) | Vanilla expectation (source) | Observed (SmolMC) |
| --- | --- | --- | --- | --- |
| CMB-edge_components-01 | MISSING | 54 tests: every `edge_components_{weapon,blocks,resist,attrs}::*` and `edge_components_env::{effect_give_hide_particles_*, falling_anvil_from_*, falling_block_from_*, generic_by_*, drown_by_*, mob_attack_by_*, positionless_mob_attack_*}` | Component items through `/item replace` (`ItemCommands`), `/damage` (`DamageCommand`), `/effect give ... true` (`EffectCommands`), all gamemaster level | `MISSING FUNCTIONALITY: cannot grant operator status` (PRM-01) at setup |
| CMB-edge_components-02 | MISSING | `edge_components_env::real_falling_anvil_bypasses_raised_shield` | `Blocks.ANVIL` falls and deals `falling_anvil` 8.0 | `implementation cannot represent block anvil[facing=north]` |
| CMB-edge_components-03 | INFRA (pending patch) | all 13 `edge_components_attrs::*` (both backends) | n/a | without `combat-edge_components-harness.patch` the client cannot decode `attribute_modifiers` / `minimum_attack_charge` |

SmolMC passes: Fire Resistance in a fire block (ignited, no damage).

## Open questions

- None about vanilla behaviour remain for this slice; every expectation
  was confirmed by its stock witness.
- `edge_effects_attack::strength_particles_shown_to_trackers_without_effect_packets`
  expects index 11 (`DATA_EFFECT_AMBIENCE_ID`) to be present as `false` at
  the tracker. `SynchedEntityData.set` only marks a value dirty when it
  changes, and `false` is the default, so vanilla may never send it unless
  pairing data includes it (`getNonDefaultValues` excludes defaults). Not
  stock-witnessed there; recorded, not edited.

## Not yet covered (with reason)

- `piercing_weapon`, `kinetic_weapon`, `attack_range`, `damage_type`,
  `swing_animation` (`attack_animation`/`interact_animation`) as custom
  components on other items: the harness has no codec for them (the spear
  prototypes are covered by `pvp_spear*`/`pvp_kinetic*` without a patch).
  They need further codecs in `harness/packets.rs`; `swing_animation` has
  no server-side effect visible in a packet beyond the item itself.
- `bypasautomated non-author review session (only `sonic_boom`, a Warden attack).
- `explosion_knockback_resistance` from Blast Protection: `/damage
  explosion` is `no_knockback`; a real explosion's knockback depends on
  TNT drift (random).

## Stock witness results

All 56 witnesses (`edge_components_*::stock::*`) pass on unmodified vanilla
26.3 (`smolmc-flat`, `--test-threads=2`): weapon 8, blocks 17, resist 9,
env 9, attrs 13 (attrs with the harness patch applied in the copy).

## Negative / mutation evidence

No production mutation was run. The stock oracle caught three of my own
errors before the final run, each fixed from `unz/`, not from SmolMC: a
`client.st()` guard held across `slot_damage` (harness deadlock guard), and
the hurt sound on fully blocked hits (two tests). Every component item is
decoded back as a precondition, so a component that failed to apply would
fail the witness rather than pass vacuously.

No shared harness file or existing test was edited in main; the harness
change exists only in the isolated copy and as the patch file.
