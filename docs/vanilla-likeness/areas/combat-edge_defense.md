# Combat edge cases: defensive damage pipeline (`edge_defense_*`)

Module files: `crates/sessions/src/vanilla_likeness/combat/edge_defense_{support,tags,shield,totem,wear,enchant,components}.rs`
Run (SmolMC): `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_defense`
Run (stock witnesses): `VL_REFERENCE_ROOT=<repo> scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_defense -- --ignored --test-threads=2`
Status of every test: **awaiting independent validation**.

Scope: `LivingEntity.hurtServer` / `actuallyHurt` / `getDamageAfterArmorAbsorb` /
`getDamageAfterMagicAbsorb` / `doHurtEquipment`, `Player.hurtArmor` /
`hurtHelmet`, `CombatRules`, damage-type tags, protection-family
enchantments and Thorns, Resistance, Absorption, shields (`BlocksAttacks`)
and the Totem of Undying. Only cases not already asserted by
`combat/{armor,armor_catalog,shield,damage_types_deep,damage_matrix,enchantments_totem,pvp_layers*,pvp_shield*,pvp_breaks*}.rs`
and `survival/{effects,fall,fire}.rs` were added.

Every scenario is a `Backend` function, so SmolMC and stock vanilla 26.3
run the same body. Setup reuses `pvp_layers::{prepare, effect, hit}`,
`pvp_support::{equip, op_command, living_flags}` and its exact player-tick
driver, and `pvp_breaks::damaged`. Float expectations use
`formulas::after_armor` and vanilla's f32 operation order, so equality is
exact.

## Results

SmolMC (`edge_defense`, 56 tests): **12 pass, 44 fail**. 35 of the 44 are
fixture/gate failures (`MISSING`): 20 operator-gate panics (`PRM-01`), 7
`totem_of_undying`, 4 `magma_block`, 2 `anvil`, 1 `cactus`, 1 `elytra`
(counted once per test). The other 9 are behavioral (table below).

Stock vanilla 26.3 (42 witnesses, `--test-threads=2`): **42 pass, 0 fail** (final full run; earlier runs and fixes are described under "Negative / mutation evidence").

## Coverage

| Mechanic | Vanilla source (`unz/net/minecraft/...`, `unz/data/minecraft/...`) | Tests (`combat::edge_defense_*`) | Boundaries / paths |
| --- | --- | --- | --- |
| `bypasses_armor` absent: block damage reduced by armor and wears it | `LivingEntity.getDamageAfterArmorAbsorb`, `Player.hurtArmor`, `doHurtEquipment`; `MagmaBlock.stepOn`, `Entity.lavaHurt`, `CactusBlock.entityInside`; `tags/damage_type/bypasses_armor.json` | `tags::magma_reduced_by_{diamond,netherite}_*`, `tags::lava_reduced_by_{diamond,netherite}_*`, `tags::fire_resistance_does_not_prevent_cactus_*` | 1.0 and 4.0 sources; wear `(int) max(1, d/4)` = 1; first-hit health and the armor slots synced after that hit |
| `DamageResistant(#is_fire)` (netherite) | `Item.Properties.fireResistant`, `ItemStack.canBeHurtBy`, `Items.NETHERITE_*` | `tags::{magma,lava}_reduced_by_netherite_armor_without_wear` | reduction kept, wear 0, for two `is_fire` sources |
| `is_fire` + Fire Resistance gate | `LivingEntity.hurtServer` (first checks), `tags/damage_type/is_fire.json` | `tags::fire_resistance_prevents_magma_damage_and_armor_wear`, `tags::fire_resistance_does_not_prevent_cactus_*`, `totem::totem_fire_resistance_blocks_further_lava` | has tag (hot_floor, lava, on_fire) vs lacks (cactus); no DamageEvent, no wear |
| `bypasses_armor` present but not `bypasses_effects` | `getDamageAfterMagicAbsorb`, `PoisonMobEffect`, `WitherMobEffect`, `HealOrHarmMobEffect`, `LivingEntity.calculateFallDamage`, `baseTick` (`in_wall`) | `tags::poison_*`, `tags::wither_*`, `tags::instant_damage_*`, `tags::fall_with_armor_and_resistance_{ii,iii,iv}`, `tags::fall_with_resistance_v_*`, `tags::in_wall_*` | Resistance I/II/III/IV/V on bypassing sources; no armor reduction and no wear; Resistance V still sends the DamageEvent |
| Resistance before Absorption on a bypassing source | `Player.actuallyHurt` order | `wear::resistance_scales_fall_before_absorption_takes_it` | absorption left = 4 - 3.2 (f32), effect kept |
| Absorption pool and effect life cycle | `AbsorptionMobEffect.applyEffectTick/onEffectStarted`, `MobEffectInstance.tickServer`, `LivingEntity.tickEffects`; absorption at entity-data index 17 | `wear::partially_used_absorption_keeps_the_effect`, `totem::exactly_lethal_*` (index 17 = 8.0) | partial use keeps the effect (complements `survival::fall::absorption_soaks_fall_and_effect_ends_when_depleted`) |
| In-window difference hit through armor | `LivingEntity.hurtServer` window branch, `actuallyHurt(damage - lastHurt)` | `wear::in_window_difference_hit_is_armor_reduced_and_wears_by_difference` | reduction and wear from the 5.0 difference, not the 9.0 hit |
| Armor slots and `damageOnHurt` | `Player.hurtArmor` (FEET..HEAD), armor attribute slot groups, `Items.ELYTRA` (`setDamageOnHurt(false)`) | `wear::chestplate_in_offhand_*`, `wear::worn_elytra_takes_no_hit_wear` | off hand never counted or worn; elytra in the chest slot never worn |
| `damages_helmet` | `LivingEntity.hurtServer` (`hurtHelmet(damage)`, `damage *= 0.75`), `FallingBlockEntity.causeFallDamage`, `AnvilBlock`, `Entity.checkFallDamage` | `wear::falling_anvil_wears_helmet_twice_and_quarters_damage`, `wear::falling_anvil_on_bare_head_deals_full_damage` | helmet worn 2 + 1 = 3; 8 → 6 → after_armor; bare head 8; fall distance 4.5 on a slab keeps `ceil` away from float error |
| `CombatRules` 20 cap and `getArmorValue` floor | `CombatRules.getDamageAfterAbsorb`, `LivingEntity.getArmorValue`, `AttributeCommand` | `components::armor_thirty_is_capped_at_twenty`, `components::fractional_armor_is_floored` | armor 30 (uncapped would give 0 damage); 7.9 → 7 |
| Shield full block vs armor and window | `LivingEntity.hurtServer` (`lastHurt = damage` after blocking), `doHurtEquipment(0)` | `shield::full_shield_block_wears_no_armor`, `shield::fully_blocked_hit_opens_window_with_zero_last_hurt` | blocked hit sets `lastHurt = 0` and a 20-tick window; next unblocked punch is a 1.0 difference hit with no DamageEvent |
| Shield breaking while blocking | `BlocksAttacks.hurtBlockingItem`, `ItemStack.hurtAndBreak`, `entityEventForEquipmentBreak`, `DataComponentHolder.get` / `ItemStack.getComponents` | `shield::offhand_shield_breaks_while_blocking_event_48`, `shield::mainhand_shield_breaks_while_blocking_event_47` | events 48/47 to self and tracker; empty use stack → DamageEvent instead of block sound (trap below) |
| Shield vs explosion and position-less sources | `ServerExplosion.hurtEntities`, `PrimedTnt.explode`, `DamageSources.explosion`, `applyItemBlocking` (angle π without a source position) | `shield::raised_shield_blocks_tnt_in_front`, `shield::raised_shield_does_not_block_tnt_behind`, `shield::raised_shield_does_not_block_magma` | front blocked (no DamageEvent, wear > 0, armor 0), behind `player_explosion`, magma unblocked |
| Shield disable gate on the attacker's active item | `LivingEntity.getSecondsToDisableBlocking` (`weaponItem == getActiveItem()`), `Player.blockUsingItem` | `components::axe_does_not_disable_shield_while_attacker_uses_its_own_shield` | axe holder raising its own shield never disables; blocked 9.0 wears 10 |
| Totem lethality boundary and pipeline order | `LivingEntity.hurtServer` → `isDeadOrDying` (`<= 0`) → `checkTotemDeathProtection`; `DeathProtection.TOTEM_OF_UNDYING`; `RegenerationMobEffect`; `ServerPlayer.doTick` order | `totem::exactly_lethal_hit_pops_totem_and_first_health_is_two`, `totem::hit_leaving_one_ulp_does_not_pop_totem`, `totem::armored_damage_{equal_to,one_ulp_below}_health_*`, `totem::blocked_lethal_sized_hit_keeps_totem`, `totem::equal_hit_after_totem_pop_is_rejected_by_window` | health exactly 0 vs one ulp above; after armor; blocked; first SetHealth 2.0; window kept after the pop |
| Protection-family EPF and conditions | `getDamageAfterMagicAbsorb`, `EnchantmentHelper.getDamageProtection` / `runIterationOnItem` (`matchingSlot`), `CombatRules.getDamageAfterMagicAbsorb`; `enchantment/{protection,fire_protection,blast_protection,projectile_protection,feather_falling}.json` | `enchant::protection_{i,ii,iii,iv}_melee`, `enchant::{fire,blast,projectile}_protection_iv_ignored_for_melee`, `enchant::protection_on_held_chestplate_is_ignored`, `enchant::feather_falling_{i,ii,iii}_fall`, `enchant::epf_{19_just_below_cap,20_at_cap,28_capped_at_20}_fall`, `enchant::fire_protection_iv_reduces_lava_after_armor`, `enchant::protection_does_not_reduce_out_of_world` | every Protection level; FF I-III (IV exists); EPF 19/20/28 around the cap; armor before EPF; slot `armor` only; `bypasautomated non-author review session condition |
| Thorns | `enchantment/thorns.json`, `EnchantmentHelper.doPostAttackEffectsWithItemSource`, `DamageEntity`, `LivingEntity.playSecondaryHurtSound` | `enchant::thorns_never_reflects_thorns`, `enchant::thorns_on_held_item_procs_and_wears_two_per_proc` | no thorns from thorns; cause/direct = wearer; exact wear 20 + 2·procs and procs; held item (slot `any`) procs; loss in [1, 5); one `enchant.thorns.hit` per proc |

Tag pairs (has / lacks) exercised: `bypasses_armor` (fall, magic, wither,
in_wall / hot_floor, lava, cactus, falling_anvil, player_attack);
`bypasses_effects` (starve, existing `survival::effects` / fall, magic);
`bypasautomated non-author review session (out_of_world, existing / fall, magic);
`bypasautomated non-author review session (out_of_world with Protection / player_attack
with Protection); `bypasses_shield` (hot_floor / player_explosion);
`damages_helmet` (falling_anvil / player_attack); `is_fire` (hot_floor, lava
/ cactus); `is_fall` (fall with Feather Falling / player_attack);
`is_explosion`, `is_projectile` (lacking only: melee with Blast and
Projectile Protection).

## Traps found while tracing (each changes an expected value)

- A shield that breaks while blocking leaves `itemInUse` empty.
  `hurtServer` reads `itemInUse.get(BLOCKS_ATTACKS)`, and
  `DataComponentHolder.get` goes through `ItemStack.getComponents()`, which
  is `DataComponentMap.EMPTY` for an empty stack. So `blocksAttacks` is
  null: vanilla plays no block sound and sends a `player_attack`
  DamageEvent at full health (and the hurt sound). Confirmed on stock.
- A fully blocked hit still takes the first-hit branch with the post-block
  damage: `lastHurt = 0`, `damageCooldownTime = 20`. An unblocked hit in
  the next 10 ticks is then a difference hit (no DamageEvent).
- `getSecondsToDisableBlocking` requires the weapon to be the attacker's
  active item; an attacker raising its own shield never disables.
- Mace, trident and spears carry `Weapon(1)`, so their
  `disable_blocking_for_seconds` is 0; only axes (5 s) disable shields.
- After a totem pop the first SetHealth is 2.0, not 1.0: Regeneration II
  (900, `900 % 25 == 0`) heals in `tickEffects` before `ServerPlayer.doTick`
  compares `lastSentHealth`. Confirmed on stock.
- Player absorption is entity-data index 17 (Entity 8 + LivingEntity 7 +
  Avatar 2). Confirmed on stock.
- A primed TNT drifts randomly (`PrimedTnt` constructor), so its explosion
  centre is not the block centre; angles stay far from the 90° boundary at
  two blocks.
- An unblocked TNT at two blocks deals about 19.9 at Easy without armor and
  can kill the defender, dropping the shield.
- Stock players keep ticking in real time (`tick freeze` does not freeze
  them), and the server-side player was observed to stay in a lava pit
  after a client exit packet. Hazard tests therefore enter for one exact
  player tick and judge only the SetHealth and the armor slots synced right
  after the first hit.
- A client move into stone is rejected by `handleMovePlayer`
  (`isEntityCollidingWithAnythingNew` → teleport back), so suffocation
  must be set up by placing the block into the player.

## Defects (SmolMC)

Repro: `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::<test> -- --nocapture`.

| ID | Class | Test(s) | Vanilla expectation (source) | Observed (SmolMC) |
| --- | --- | --- | --- | --- |
| CMB-edge_defense-01 | DISCREPANCY | `edge_defense_shield::fully_blocked_hit_opens_window_with_zero_last_hurt` | Blocked punch sets `lastHurt = 0` and the window; the unblocked punch 6 ticks later is a 1.0 difference hit: health 19, no DamageEvent, no hurt sound (`LivingEntity.hurtServer`) | Health 19 but a full hit: `player_attack` DamageEvent and EntityMotion knockback |
| CMB-edge_defense-02 | DISCREPANCY | `edge_defense_shield::{offhand,mainhand}_shield_breaks_while_blocking_event_{48,47}` | Break event 48/47 to self and tracker; no block sound; `player_attack` DamageEvent at 20 health (`hurtBlockingItem`, `entityEventForEquipmentBreak`, empty-stack `getComponents`) | Shield removed, health 20, but `item.shield.block` played; first run also showed no entity event 47/48 |
| CMB-edge_defense-03 | DISCREPANCY | `edge_defense_shield::raised_shield_does_not_block_tnt_behind` | Flint-and-steel TNT: `player_explosion` with cause = igniter, direct = TNT (`DamageSources.explosion`) | `minecraft:explosion`, cause and direct absent (0) |
| CMB-edge_defense-04 | DISCREPANCY | `edge_defense_tags::lava_reduced_by_netherite_armor_without_wear` | Netherite `DamageResistant(#is_fire)`: lava does not wear it (`ItemStack.canBeHurtBy`) | Each netherite piece worn 1 by the lava hit (health correct 19.072) |
| CMB-edge_defense-05 | DISCREPANCY | `edge_defense_wear::partially_used_absorption_keeps_the_effect` | Punch fully absorbed: absorption 4 → 3, index 17 synced | Health 20 correct; absorption still reported 4.0 |
| CMB-edge_defense-06 | DISCREPANCY | `edge_defense_components::axe_does_not_disable_shield_while_attacker_uses_its_own_shield` | No cooldown when the attacker's active item is not the axe (`getSecondsToDisableBlocking`); hit blocked | Shield disabled (cooldown, `item.shield.break`, use stopped), no block sound |
| CMB-edge_defense-07 | DISCREPANCY | `edge_defense_tags::wither_bypasses_armor_but_not_resistance` | Wither I with duration 1200: first tick immediately (`1200 % 40 == 0`), 0.8 after Resistance I | No wither damage within 30 ticks (Poison under the same setup lands and is correct) |
| CMB-edge_defense-08 | MISSING | 20 tests: all `edge_defense_enchant::*`, `edge_defense_components::{armor_thirty_is_capped_at_twenty,fractional_armor_is_floored}` | `/item replace` with components and `/attribute` (gamemaster) | `cannot grant operator status` (PRM-01) |
| CMB-edge_defense-09 | MISSING | all `edge_defense_totem::*` (7), `edge_defense_wear::worn_elytra_takes_no_hit_wear`, `edge_defense_wear::falling_anvil_*` (2), `edge_defense_tags::{magma_*, fire_resistance_*}` (4), `edge_defense_shield::raised_shield_does_not_block_magma` | `Items.TOTEM_OF_UNDYING`, `Items.ELYTRA`, `Blocks.ANVIL`, `Blocks.MAGMA_BLOCK`, `Blocks.CACTUS` | `implementation cannot represent item/block <name>` |
| CMB-edge_defense-10 | MISSING | `edge_defense_tags::in_wall_ignores_armor_and_does_not_wear_it` | `/setblock` into an occupied space works; then `in_wall` 1.0, no wear | `fixture_block` refuses to place stone inside the player (edit stays `Busy`) |

SmolMC passes: full block wears no armor; fall with armor and Resistance
II-V (including the DamageEvent at Resistance V); instant damage with armor
and Resistance II; lava through diamond armor (health and wear); Poison
through armor and Resistance I; shield blocks TNT in front; off-hand
chestplate; in-window difference through armor; Resistance before
Absorption on a fall.

## Open questions

- `combat/enchantments_totem.rs::totem_saves_from_lethal_melee_hit_in_mainhand`
  reads absorption at `self_meta` index **15**. Index 15 is
  `Avatar.DATA_PLAYER_MAIN_HAND`; `Player.DATA_PLAYER_ABSORPTION_ID` is
  index 17 (`world/entity/{Entity,LivingEntity,Avatar,player/Player}.java`
  `defineId` order; `survival/mod.rs` `META_ABSORPTION = 17`;
  `edge_defense_totem::stock_exactly_lethal_*` reads 8.0 at 17 on stock).
  Not edited; recorded for the suite owner.
- The same file and `damage_types_deep.rs` accept health 1.0 or 2.0 after a
  pop; stock shows the first SetHealth is exactly 2.0.
- `combat/damage_types_deep.rs::in_wall_suffocation_deals_one_damage_inside_stone`
  moves the player into stone with a client packet. Vanilla rejects that
  move (`ServerGamePacketListenerImpl.handleMovePlayer`,
  `isEntityCollidingWithAnythingNew`, line 1340) and teleports back, which
  SmolMC also does (`PlayerPosition` to 2.7 in its failure). The test's
  setup, not SmolMC, appears wrong.
- `combat/enchantments_totem.rs::thorns_iii_recoils_damage_and_wears_armor`
  accepts thorns damage up to 5.0 inclusive; `Mth.randomBetween(random,
  1, 5)` is `[1, 5)`.
- The brief listed maces and spears as shield disablers; in `unz/` they
  carry `Weapon(1)` (no disable time). Covered only generically.

## Not yet covered (with reason)

- Custom `minecraft:weapon` `disable_blocking_for_seconds` and shield
  `blocks_attacks.disable_cooldown_scale` rows: authored, then removed. The
  shared harness item decoder (`harness/packets.rs` `read_component`)
  does not decode `weapon` or `blocks_attacks`, so the stock precondition
  read the slots as empty (INFRA). Request: decode `Weapon.STREAM_CODEC`
  (VarInt, float) and `BlocksAttacks.STREAM_CODEC`.
- `bypasautomated non-author review session (only `sonic_boom`, a Warden attack).
- `bypasses_shield` with a positioned source (`falling_anvil` from above,
  `indirect_magic` from a splash potion): splash throws are inaccurate
  (random), anvils need a raised shield exactly at the 90° vertical case.
- `no_knockback` / `no_impact`: the resulting velocity depends on the
  server-side travel physics of a player (see the combat.md trap).
- Blast and Projectile Protection positive cases: explosion damage depends
  on difficulty scaling and TNT drift, arrow damage on a random crit bonus.
- Thorns proc chance per level: random; only invariants are asserted.
- Death-protection component on non-totem items; difficulty scaling of
  `always`-scaled sources.
- Blocking while sneaking: no server code in `unz/` treats sneaking
  differently for `BlocksAttacks`.

## Stock witness results

| Module | Witness | Result |
| --- | --- | --- |
| `edge_defense_components` | `stock_armor_thirty_is_capped_at_twenty` | pass |
| `edge_defense_components` | `stock_axe_does_not_disable_shield_while_attacker_uses_its_own_shield` | pass |
| `edge_defense_components` | `stock_fractional_armor_is_floored` | pass |
| `edge_defense_enchant` | `stock_blast_protection_iv_ignored_for_melee` | pass |
| `edge_defense_enchant` | `stock_epf_19_just_below_cap_fall` | pass |
| `edge_defense_enchant` | `stock_epf_28_capped_at_20_fall` | pass |
| `edge_defense_enchant` | `stock_feather_falling_ii_fall` | pass |
| `edge_defense_enchant` | `stock_fire_protection_iv_ignored_for_melee` | pass |
| `edge_defense_enchant` | `stock_fire_protection_iv_reduces_lava_after_armor` | pass |
| `edge_defense_enchant` | `stock_projectile_protection_iv_ignored_for_melee` | pass |
| `edge_defense_enchant` | `stock_protection_does_not_reduce_out_of_world` | pass |
| `edge_defense_enchant` | `stock_protection_i_melee` | pass |
| `edge_defense_enchant` | `stock_protection_ii_melee` | pass |
| `edge_defense_enchant` | `stock_protection_iii_melee` | pass |
| `edge_defense_enchant` | `stock_protection_iv_melee` | pass |
| `edge_defense_enchant` | `stock_protection_on_held_chestplate_is_ignored` | pass |
| `edge_defense_enchant` | `stock_thorns_never_reflects_thorns` | pass |
| `edge_defense_enchant` | `stock_thorns_on_held_item_procs_and_wears_two_per_proc` | pass |
| `edge_defense_shield` | `stock_full_shield_block_wears_no_armor` | pass |
| `edge_defense_shield` | `stock_fully_blocked_hit_opens_window_with_zero_last_hurt` | pass |
| `edge_defense_shield` | `stock_offhand_shield_breaks_while_blocking_event_48` | pass |
| `edge_defense_shield` | `stock_raised_shield_blocks_tnt_in_front` | pass |
| `edge_defense_shield` | `stock_raised_shield_does_not_block_magma` | pass |
| `edge_defense_shield` | `stock_raised_shield_does_not_block_tnt_behind` | pass |
| `edge_defense_tags` | `stock_fall_with_armor_and_resistance_ii` | pass |
| `edge_defense_tags` | `stock_fall_with_resistance_v_still_sends_damage_event` | pass |
| `edge_defense_tags` | `stock_fire_resistance_prevents_magma_damage_and_armor_wear` | pass |
| `edge_defense_tags` | `stock_in_wall_ignores_armor_and_does_not_wear_it` | pass |
| `edge_defense_tags` | `stock_instant_damage_ignores_armor_but_resistance_ii_scales_it` | pass |
| `edge_defense_tags` | `stock_lava_reduced_by_diamond_armor_and_wears_each_piece` | pass |
| `edge_defense_tags` | `stock_lava_reduced_by_netherite_armor_without_wear` | pass |
| `edge_defense_tags` | `stock_magma_reduced_by_diamond_armor_and_wears_each_piece` | pass |
| `edge_defense_tags` | `stock_magma_reduced_by_netherite_armor_without_wear` | pass |
| `edge_defense_tags` | `stock_wither_bypasses_armor_but_not_resistance` | pass |
| `edge_defense_totem` | `stock_exactly_lethal_hit_pops_totem_and_first_health_is_two` | pass |
| `edge_defense_totem` | `stock_totem_fire_resistance_blocks_further_lava` | pass |
| `edge_defense_wear` | `stock_chestplate_in_offhand_gives_no_armor_and_takes_no_wear` | pass |
| `edge_defense_wear` | `stock_falling_anvil_on_bare_head_deals_full_damage` | pass |
| `edge_defense_wear` | `stock_falling_anvil_wears_helmet_twice_and_quarters_damage` | pass |
| `edge_defense_wear` | `stock_partially_used_absorption_keeps_the_effect` | pass |
| `edge_defense_wear` | `stock_resistance_scales_fall_before_absorption_takes_it` | pass |
| `edge_defense_wear` | `stock_worn_elytra_takes_no_hit_wear` | pass |

## Negative / mutation evidence

No production mutation was run. Every SmolMC DISCREPANCY above is a wrong
value failing its test (observed value in the table). During authoring
the stock oracle caught four of my own expectation or harness-use errors,
each fixed from `unz/` before the final run: reading the latest health on
stock (real-time player ticks), the empty-stack shield break (no block
sound), TNT lethality without armor, and the `/attribute` console text.

No shared harness file or existing test was edited.

## Production fix (t40_totem, 2026-12-22): totem-pop SetHealth leak via the food-tick compare

**Defect (resolved in this copy):** `edge_defense_totem::exactly_lethal_hit_pops_totem_and_first_health_is_two`
was deterministically red at cbcee4e (observed health_values `[1.0, 2.0]`; the vanilla contract
requires the first post-pop SetHealth to be exactly `2.0`). The s95 baseline (2026-12-21 23:30)
predates the regression: the row passed there and first broke with the post-s95 per-tick
`FoodData.tick` stream commits (e.g. `fb7617b` SF-1), so it never appears in `/tmp/s95_full_fails.txt`.

**Vanilla contract:** `LivingEntity.checkTotemDeathProtection`
(`unz/net/minecraft/world/entity/LivingEntity.java:1510-1545`) sets health 1.0, applies the
`DeathProtection` effects and broadcasts entity event 35 — it sends NO SetHealth at the pop.
`ServerPlayer.doTick` (`unz/net/minecraft/server/level/ServerPlayer.java:741-778`) runs
`super.tick()` (which ticks effects: Regeneration II, duration 900, interval `50 >> amp` = 25,
`900 % 25 == 0` → heal 1.0 on the first effect tick — `RegenerationMobEffect.java`) BEFORE its
single `lastSentHealth` compare, so the first synced health is 2.0; 1.0/0.0 are never sendable
because the effects run inside the SAME doTick as the health compare.

**Root cause (SmolMC):** one doTick is split into independent deadline branches in
`process_block_deadlines` (`replication/combat.rs`): effects-tick → pending-pop → absorption →
food-tick. A food-tick pass (chain branch `food_sync` call, or the move-path twin `lib.rs`) that
lands while the pop is unresolved (`pending_pop_health_at` set and health still the pop value)
compared the post-pop health (1.0) against the pre-pop `last_sent_health` (7.0) and emitted
SetHealth(1.0) before the effects/pending-pop branches carried the post-heal sync. Observed
instance (probe log `/tmp/vl-work/t40_probe1.log` lines 355-364): the `SetVitals` control op
(`replication/ui.rs:763-787`) arms `food_tick_at` via `arm_food_tick` WITHOUT a
`sync_block_deadline` heap registration, so for an idle player the armed deadline stays stale
until the next sync trigger; the totem pop's damage path is that trigger — its
`sync_block_deadline` re-registers `min(next_survival_deadline)`, which is the stale
`food_tick_at` (3.3 s in the past), and the due pass consumes it AFTER the pop: effects branch
skipped (`next_due` = pop+50 ms > now), pending-pop skipped (`pop_at` > now), food branch fired
(`food_tick_at == at`) → SetHealth(1.0) leaked while `pending_pop_health_at` was still in the
future. Both players' fixture-armed food entries were consumed in the same post-pop burst, so
this is the general fixture pattern, not a one-off race.

**Fix (owned regions only):** `gameplay.rs::food_sync` — while
`pending_pop_health_at.is_some() && pending_pop_health == Some(health)`, the compare suppresses
the emission (the pre-heal post-pop health is never sendable); the effects/pending-pop branch
carries that doTick's health sync, and its `health_packet` also carries the current food/sat, so
no food-only delta is lost. `food_sync` is the only SetHealth compare shared by both loci
(`replication/combat.rs` food-tick branch and the `lib.rs` move-path twin), so both are covered
by the single change; `replication/combat.rs` and `lib.rs` are byte-identical to their `.pre`
snapshots. No drain budget, wake throttle or AIMD knob touched. Food-only deltas
(starvation/saturation flips) with NO pending pop still emit.

**Evidence (all on the fixed copy; revision cbcee4e + this one hunk):**
- Baseline (no fix): target row red `first SetHealth after the pop ...: [1.0, 2.0]`, exit 101
  (runner `test-fzqanqp_`). Fixed: green, exit 0 (runner `test-reif94hm`).
- Mutation (gate 5, `smolmc_mutation`, status `killed`, evidence `mutation-ib83jt31`):
  baseline-target pass; baseline-control `hit_leaving_one_ulp_does_not_pop_totem` pass;
  mutant-target expected-failure matched `first SetHealth after the pop`; mutant-control pass;
  source restored.
- Phase pair, move-path phase (throwaway `/tmp/vl-work/t40_phase`, test added THERE only, never
  integrated): defender move packet processed at the pop instant → the `lib.rs` move-path
  `food_sync` runs while the pop is unresolved. With gate: green (`test-baklb7th`); gate removed:
  red `[1.0, 2.0]` (`/tmp/vl-work/t40_mut_v2.log`) — positive evidence the move-path food pass
  ran and leaked without the gate.
- Phase analysis: in the paused-clock harness the hit instant is boundary-aligned and every food
  deadline is a boundary, so the reachable leak phases are (a) a stale food entry fired after the
  pop (chain branch — the observed deterministic phase) and (b) an inline food pass at the pop
  instant (move-path twin). The tie phase (food boundary == pop+50 ms) cannot leak even ungated:
  the effects branch precedes the food branch in the same pass and records the post-heal health
  first. The gate is state-based (pop unresolved), not window-based, so it covers every phase.
- Families (fixed copy): `edge_defense_totem` 7 passed / 0 failed / 2 ignored;
  `enchantments_totem` 13/14 — the single failure
  `fire_protection_iv_reduces_fire_damage_and_burn_time` is pre-existing at cbcee4e (fails
  identically on a pure `git archive cbcee4e` copy with no WIP and no fix; s95 recorded it `ok`,
  so a post-s95 committed change introduced it; NOT t40-attributable).
  `survival::food` + `survival::exhaustion` + `damage_matrix`: 64/67 — all 3 failures pre-existing
  (2 `damage_matrix` fixture panics `set_game_mode: World(UnknownPlayer)` are in the s95 baseline;
  `survival::exhaustion::damage_taken_from_player_attack_adds_exhaustion` fails identically on the
  pure cbcee4e copy).
- 14-family gate: 236 passed / 2 failed — exactly the s95 baseline (`GATE3_NO_DIFF`), new reds 0.
- Full `vanilla_likeness::combat::`: 2661 passed / 9 failed; NEW RED vs s95 = the
  `fire_protection_iv` row only (pre-existing, above); FIXED vs s95 = 14 rows (t38a idx-17 and
  the knockback/spear/death/edge-targets WIP batches).
- Stock mirror (gate 6, shard `shard-d1agahm2`, `--test-threads=1`): both `edge_defense_totem`
  stock witnesses pass unchanged (2/2), incl. `stock_exactly_lethal_hit_pops_totem_and_first_health_is_two`.
