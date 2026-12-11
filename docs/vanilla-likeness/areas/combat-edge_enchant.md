# Combat edge cases: offensive enchantments and attack effects (`edge_enchant`)

Module files: `crates/sessions/src/vanilla_likeness/combat/edge_enchant_*.rs`
Run (SmolMC): `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_enchant -q`
Run (stock): `VL_REFERENCE_ROOT=<repo> scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_enchant -- --ignored --test-threads=2`
Status of every test: **awaiting independent validation**.

| File | Content |
| --- | --- |
| `edge_enchant_support.rs` | Arena (attacker / defender / bystander, night, regen and mob spawning off on stock), kit fixture (stock `item replace` with components, SmolMC creative-slot packet), precondition read-back of the `enchantments` component, mob table, bit-faithful `melee_ench`, `damage_bonus`, `linear` |
| `edge_enchant_damage.rs` | Sharpness / Smite / Bane I-V vs player, zombie, skeleton, creeper, cow, pig, sheep; spider; axe, stick, trident (Impaling), off-hand; Bane slowness duration on spiders |
| `edge_enchant_stacking.rs` | Crit, Strength, Weakness (zero base), attack charge (ticker 0/5/11/12), sweep with Sharpness / Smite, Sweeping Edge I-III, sweep charge scaling, crit disabling sweep |
| `edge_enchant_knockback_fire.rs` | Knockback I/II with sprint, weak hit, netherite, off hand, axe component; Fire Aspect I/II on every SmolMC mob, vs Fire Resistance, in water, on sweep bystanders |
| `edge_enchant_command.rs` | `/enchant` supported-item and exclusive-set matrix, itemless, level 0 |
| `edge_enchant_items.rs` | Fire Aspect smelted loot, Looting bounds (main / off hand), Mending repair arithmetic, Unbreaking per-hit bounds, melee Channeling in thunder |

## Traps found while tracing (each changes an expected value)

- `magicBoost = s * (enchanted - attr)` is computed from the unscaled attribute,
  scales **linearly** with the charge (the base scales with `0.2 + 0.8 s²`), is
  added **after** the crit ×1.5, and is positive even at ticker 0
  (`s = 0.5 / 12.500001`), so `ServerPlayer.magicCrit` (Animate action 2) is sent
  for spam clicks too.
- The attack gate is `baseDamage > 0 || magicBoost > 0`: Weakness II on a
  diamond sword clamps ATTACK_DAMAGE to 0 (`RangedAttribute` min 0), yet a
  Sharpness V hit still deals exactly 3. With Smite V against a player the same
  hit does nothing at all: no damage, no sound (not even `nodamage`), no wear.
  `onAttack` still resets the charge first.
- `doSweepAttack` applies the **bystander's** enchantment bonus to
  `1 + ratio * baseDamage` and multiplies by `s`. No Animate(2) goes to the
  bystander. It also calls `doPostAttackEffects` for each swept entity, so
  Fire Aspect ignites swept targets. Sweeping Edge never raises the primary hit.
- Sweeping Edge II is `2f/3f = 0.6666667f` (float `LevelBasedValue.Fraction`).
- Enchantment effects run through `runIterationOnItem`, which has no
  supported-item or slot check. A component-applied Sharpness on a stick or
  Knockback on an axe works, while an off-hand Sharpness / Knockback / Looting
  does nothing (the weapon is the main hand, and Looting's slot is `mainhand`).
- The first Fire Aspect tick (remaining `80 L`, one tick after the hit) falls in
  the hit's damage window (`damage <= lastHurt`): level I deals 3 fire hits and
  level II deals 7. On a sweep bystander the fire tick (1.0) equals its
  `lastHurt` (sweep 1.0), so it is also rejected. `on_fire` bypasses armour.
- A one-hit Fire Aspect kill drops **cooked** meat even though the victim is
  ignited only after death (`itemAttackInteraction` runs after
  `hurtOrSimulate`). The smelting comes from the loot table's second branch,
  the direct attacker's main hand holding `#smelts_loot` (= fire_aspect).
- Bane slowness: amplifier exactly 3. Duration is
  `round(randomBetween(1.5, 1.5 + 0.5(L-1)) * 20)`, so level I is exactly 30
  ticks. The modifier add and removal reach trackers exactly `duration` ticks
  apart (`ChunkMap.tick` runs before entity ticks in `ServerLevel.tick`). Mob
  effects are not sent as UpdateMobEffect to non-passengers, so the
  `movement_speed` modifier `minecraft:effect.slowness` (-0.6000000238418579,
  op 2) is the observable.
- Channeling's post_attack requires `direct_attacker` of type trident, so a
  melee hit never summons lightning even in a thunderstorm.
- `/enchant` rejects re-applying an enchantment that is already present
  (`Enchantment.areCompatible` is false for the same holder), even at a higher
  level. Level 0 reports success but changes nothing
  (`ItemEnchantments.Mutable.upgrade` ignores level <= 0).
- Knockback: for any extra power >= 0.22 the final y is 0.4 whatever the
  victim's resting y (`min(0.4, y/2 + power)`), so the enchantment knockback
  expectations do not depend on the open "resting motion" question from
  `combat.md`. A plain default knockback (off-hand row) does depend on it, so
  that row asserts x and z only.
- On stock, players keep ticking in real time while the level is frozen. Rows
  that need exact player ticks (charge, weak knockback) use the `pvp_support`
  exact driver. Player fire rows sample flags at times whose truth does not
  depend on extra player ticks (+40 burning, +90 clear for an 80-tick burn).

## Coverage

| Mechanic | Vanilla source (`unz/...`) | Tests | Boundaries / paths |
| --- | --- | --- | --- |
| Sharpness / Smite / Bane damage | `data/minecraft/enchantment/{sharpness,smite,bane_of_arthropods}.json`; `Player.attack`; `ServerPlayer.getEnchantedDamage`; `EnchantmentHelper.modifyDamage`; `tags/entity_type/{sensitive_to_smite,undead,sensitive_to_bane_of_arthropods,arthropod}.json`; `CombatRules.getDamageAfterAbsorb` | `edge_enchant_damage::{player,zombie,skeleton,creeper,cow,pig,sheep}_{sharpness,smite,bane}_{1..5}` (104; player Sharpness V already in `enchantments_totem`) | every level × every SmolMC mob; undead (zombie with 2 armour, skeleton), neither (creeper, animals); Smite / Bane add 0 to non-matching targets; Animate(2) iff bonus > 0; no slowness on non-arthropods |
| Arthropod path | `Spider.createAttributes` (16 hp) | `spider_{sharpness,smite}_5`, `spider_bane_5_is_lethal`, `spider_bane_{1..4}_slowness_*` | Bane V lethal (16.5 ≥ 16); slowness amp 3; level I exactly 30 ticks, level L in [30, 30 + 10(L-1)] |
| Weapon classes | `tags/item/enchantable/*.json`; `TridentItem.createAttributes`; `impaling.json` + `sensitive_to_impaling` (`#aquatic`) | `axe_sharpness_5_vs_player`, `axe_smite_1_vs_zombie`, `stick_sharpness_5_still_applies`, `trident_impaling_5_vs_{player,zombie,cow}`, `offhand_sharpness_5_does_not_apply` | axe 9 + bonus; enchantment on an unsupported item still applies; Impaling 0 on non-aquatic targets; off hand ignored |
| Crit stacking | `Player.attack`, `canCriticalAttack`, `ServerPlayer.crit/magicCrit` | `edge_enchant_stacking::crit_*` (3) | bonus not ×1.5; Animate 1 and 2 together; Bane on crit vs player: Animate 1 only |
| Strength / Weakness | `MobEffects.STRENGTH/WEAKNESS`, `Attributes.ATTACK_DAMAGE` clamp | `strength_2_plus_sharpness_5`, `strength_1_crit_plus_sharpness_5`, `weakness_2_zero_base_still_deals_sharpness_bonus`, `weakness_2_smite_5_vs_player_is_no_attack` | zero base passes the gate through magicBoost; zero/zero does nothing (no sound, no wear) |
| Charge scaling | `getAttackStrengthScale`, `handlePunch` | `charge_ticker_{0,5,11,12}_sharpness_5`, `charge_ticker_5_smite_5_vs_{zombie,player}` | ticker 0 (s = 0.04, still Animate 2), 11 (just above 0.9), 12 (s < 1) |
| Sweep / Sweeping Edge | `doSweepAttack`, `sweeping_edge.json`, `Attributes.SWEEPING_DAMAGE_RATIO` | `sweep_*` (2), `sweeping_edge_*` (6) | I, II (0.6666667f), III; + Sharpness V; charge 11; crit disables sweep; bystander bonus / no Animate 2 |
| Knockback | `knockback.json`, `LivingEntity.getKnockback/knockback`, `Player.causeExtraKnockback` | `edge_enchant_knockback_fire::knockback_*` (7) | I / II + sprint 0.5; weak hit keeps full enchantment knockback; netherite ×0.6; off hand none; axe component |
| Fire Aspect | `fire_aspect.json`, `Ignite`, `Entity.igniteForSeconds/baseTick`, `LivingEntity.igniteForTicks/hurtServer`, `WaterFluid.entityInside` | `fire_aspect_{1,2}_{zombie,skeleton,creeper,cow,pig,sheep}*` (12), `fire_aspect_1_vs_fire_resistance_*`, `fire_aspect_1_vs_player_in_water_*`, `fire_aspect_1_ignites_sweep_bystander` | 80 L ticks; first tick in the window; armour bypass; death by fire for II on 8-10 hp animals; Fire Resistance; water; sweep |
| `/enchant` | `EnchantCommand.enchant`, `Enchantment.canEnchant/areCompatible`, `tags/enchantment/exclusive_set/damage.json` | `edge_enchant_command::*` (21) | all damage-set exclusions incl. mace density/breach/smite; same-enchantment re-apply; axe / mace / trident / stick tag limits; itemless; level 0; full compatible sword (7 enchantments) |
| Loot | `loot_table/entities/{cow,pig}.json`, `EnchantedCountIncreaseFunction`, `tags/enchantment/smelts_loot.json` | `edge_enchant_items::fire_aspect_kill_*`, `looting_{1,2,3}_cow_bounds`, `looting_3_offhand_does_not_raise_bounds` | cooked only; Looting bounds [1, 3+L] / [0, 2+L]; off-hand bounds [1, 3] |
| Mending | `ExperienceOrb.playerTouch/repairPlayerItems`, `mending.json` | `mending_*` (4) | 2 durability per point; leftover XP `v - r*v/(2v)`; heavy damage consumes all XP; off hand (`slots: any`); undamaged item |
| Unbreaking | `ItemStack.hurtAndBreak/processDurabilityChange`, `RemoveBinomial` | `unbreaking_3_{sword,axe}_wear_per_hit_bounded` | per-hit wear in [0, 1] / [0, 2] (only seed-independent bounds) |
| Channeling (melee) | `channeling.json`, `Level.isThundering` | `channeling_melee_in_thunder_summons_no_lightning` | thunder gate observed via GameEvent 7/8 |

Mace enchantments (Breach I-IV, Density I/II/III/V, Wind Burst I-III) are
already covered by `pvp_mace.rs` and `pvp_mace_tiers.rs` and are not duplicated.

## SmolMC result (isolated copy `${VL_WORK_DIR:-/tmp/vl-work}/combat-enchant`, 2026-12-07)

**195 SmolMC tests: 0 pass, 195 fail. 26 stock witnesses (ignored by default).**

| ID | Class | Tests | Vanilla expectation | SmolMC | Repro |
| --- | --- | --- | --- | --- | --- |
| CMB-edge_enchant-01 | MISSING | 180 tests: every damage, stacking, knockback, fire, loot, mending and unbreaking row | `ServerGamePacketListenerImpl.handleSetCreativeModeSlot` accepts any component patch (`ItemStack.OPTIONAL_UNTRUSTED_STREAM_CODEC`). The stack keeps its `minecraft:enchantments` component, and every effect above follows from it | A creative-slot stack carrying `enchantments` (or `enchantments` + `damage`) arrives **empty**: SmolMC's creative decoder maps any unsupported component to "no item" (`PRECONDITION ... got empty`). SmolMC has no enchantment support at all, so no behaviour row is reachable | `...::combat::edge_enchant_damage::zombie_smite_3` |
| PRM-01 (extended) | MISSING | 11 `edge_enchant_command::*` with representable items | operator `/enchant` (`EnchantCommand`, gamemaster) | `cannot grant operator status` | `...::edge_enchant_command::smite_on_sharpness_sword` |
| CMB-01 (extended) | MISSING | 4 `edge_enchant_command::{sharpness_on_mace, smite_on_mace, fire_aspect_on_mace, sharpness_on_trident}` (plain mace or trident through `fixture_inventory`; enchanted maces and tridents fail as CMB-edge_enchant-01) | `Items.MACE`, `Items.TRIDENT` | `implementation cannot represent item mace/trident` | `...::edge_enchant_command::sharpness_on_mace` |

Rows behind the first precondition (spider fixture, operator `/summon`,
`/weather`) would fail later with existing ledger entries: no spider in
`Service::spawn_mob` and no operator source (PRM-01).

## Stock witness results

All 26 witnesses pass on unmodified vanilla 26.3 (`smolmc-flat`, 2 threads).
Each witness runs every row of its table on one server:

| Witness | Rows | Result |
| --- | --- | --- |
| `edge_enchant_damage::stock_{player,zombie,skeleton,creeper,cow,pig,sheep}_matrix` | 7 × 15 (Sharpness, Smite, Bane I-V) | pass |
| `edge_enchant_damage::stock_weapon_classes`, `stock_weapon_classes_mobs`, `stock_spider_bane` | axe, stick, trident, off hand; spider Sharpness / Smite / Bane V; Bane I-IV slowness | pass (Bane I measured exactly 30 ticks) |
| `edge_enchant_stacking::stock_crits_and_effects`, `stock_crit_zombie_and_charge_zombie`, `stock_charge_rows`, `stock_sweep_rows` | every stacking, charge and sweep row | pass |
| `edge_enchant_knockback_fire::stock_knockback_rows`, `stock_knockback_netherite`, `stock_fire_{resistance,water,sweep}`, `stock_fire_undead_and_creeper`, `stock_fire_animals` | every knockback and fire row | pass |
| `edge_enchant_command::stock_enchant_command_matrix` | all 21 `/enchant` rows | pass |
| `edge_enchant_items::stock_{loot,mending,unbreaking}_rows`, `stock_channeling_melee` | every item row | pass |

The first full run failed `stock_mending_rows` with an INFRA defect in the
test, not in the expectation: `xp set <p> 0 points` does not reset
`totalExperience`. The test now compares the increase of SetExperience
`total` across the pickup, and the witness passes.

ENV observation: in one of six stock runs of `stock_crits_and_effects` (a
mutation run, while other agents' stock servers were also running) the first
airborne attack was not a crit (B at 11 = 20 - 9). The three later unmutated
reruns all passed, so this is not a deterministic expectation error. The stock
crit setup depends on real-time player ticks (players are not frozen by `tick
freeze`). SmolMC runs are unaffected.

### Mutation evidence (scratch copy, each reverted and checked with `diff -q`)

- `melee_ench`: the enchantment bonus multiplied by 1.5 on crits made
  `stock_crits_and_effects` fail (expected total 13.5).
- `ratio()`: Sweeping Edge as L/(L+2) made `stock_sweep_rows` fail
  (`sweeping_edge 1` bystander: expected 16.666666, stock gave 15.5 = 20 - 4.5,
  the unmutated vanilla value).

SmolMC reaches no behaviour assertion (every row stops at the enchantment
precondition), so no production mutation could be scored.

## Open questions

- `enchantments_totem::unbreaking_iii_skips_tool_durability_damage` asserts
  `0 < damage < 40` after 40 blocks with Unbreaking III. Vanilla only guarantees
  `0 <= damage <= 40`. Each point is removed independently with probability 3/4
  (`RemoveBinomial.process`, n = 1 per block), so 0 happens with probability
  (3/4)^40 ≈ 1e-5 and 40 with probability (1/4)^40. The assertion is almost
  always true but is not seed-independent (AUTHORING.md §3). The test was left
  unchanged.
- `damage_types_deep::smite_v_adds_12_5_against_zombie_only` compares zombie
  health with a 1e-3 tolerance, but the value is exact in binary32 (`20 -
  after_armor(16.5, 2, 0)`). It is not wrong, only looser than necessary.
- Existing `enchantments_totem::knockback_ii_adds_horizontal_velocity` and
  `damage_types_deep::knockback_i_via_component_adds_extra_impulse` assume a
  zero resting motion. For Knockback ≥ I the final vector does not depend on
  it (see traps), so they are unaffected by the `combat.md` open question.

## Not yet covered

- Bane slowness, Smite and Bane on sweep **bystander mobs** (the stock arena
  would need two summoned mobs inside the sweep box).
- Knockback motion on mobs: the mob's own tick integrates the impulse before
  the motion is sent, so there is no exact wire value.
- Looting `equipment_drops` (+0.01 per level for mob-held equipment): needs a
  mob with equipment and is only probabilistic.
- Density IV (the other Density levels are in `pvp_mace_tiers`). Loyalty and
  ranged Channeling / Impaling are not melee and belong to the trident slice.
- Fire Aspect on fire-immune mobs (no SmolMC mob is fire-immune).
- The one-tick on-fire flag flicker of a target standing in water is derived,
  but its exact tick is not asserted.
