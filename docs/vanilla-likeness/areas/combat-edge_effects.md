# Combat edge cases: status effects in combat (`edge_effects`)

Module files: `crates/sessions/src/vanilla_likeness/combat/edge_effects_*.rs`
Run: `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_effects`
Stock witnesses: `VL_REFERENCE_ROOT=<repo> scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_effects_stock::stock_ -- --ignored --test-threads=2`
Status of every test: **awaiting independent validation**.

| File | Content |
| --- | --- |
| `edge_effects_support.rs` | Bit-faithful ports (attack speed with an ADD_MULTIPLIED_TOTAL effect, Resistance, Java `<<`/`>>` for instant and interval effects, damage-cooldown filter), event decoders, control-enabled `fight_ctl`/`duel_ctl`/`lone` setup, one port self-check test |
| `edge_effects_attack.rs` | Haste / Mining Fatigue attack strength, Strength / Weakness boundaries, sweep, crit vs Slow Falling / Levitation / Darkness, invisible target, effect particles seen by trackers |
| `edge_effects_instant.rs` | Instant Damage / Health amplifier overflow, exact lethal boundary and death message, effect vs melee damage cooldown, Health Boost cap |
| `edge_effects_periodic.rs` | Poison / Wither / Regeneration amplifiers not covered elsewhere, cooldown interplay, Resistance and Absorption vs effect damage, Wither death message and kill-credit window, totem on a Wither death |
| `edge_effects_lifecycle.rs` | Absorption amount at expiry / downgrade / weaker re-application, `MobEffectInstance.update` (identical, infinite, three-level hidden chain via melee damage), Oozing / Wind Charged / Weaving at corpse removal, respawn without effects |
| `edge_effects_stock.rs` | 10 dual-backend scenarios, each a SmolMC test plus an `#[ignore]` stock vanilla 26.3 witness |

Totals: 77 SmolMC tests (66 single-backend, 10 SmolMC twins of the dual scenarios, 1 port self-check), 10 stock witnesses.

## Existing coverage that was not duplicated

`survival/effects.rs` (add packets and flags for every effect, expiry, 600-tick
resync, Regeneration amp 0/1/2/5/6, Poison amp 0/1/5, Wither amp 0/1, Instant
Health amp 0-2, Instant Damage amp 0/1, Saturation, Resistance vs instant
damage and starvation, Absorption amount amp 0/1/3, attribute modifiers incl.
Haste/Fatigue sync, overlap rules for Speed), `survival/effects_matrix.rs`
(Haste/Fatigue mining, Health Boost expiry clamp, Slow Falling/Levitation fall
damage), `survival/fall.rs`, `survival/fire.rs` (Fire Resistance vs lava),
`survival/eating.rs` (golden apples, milk), `survival/exhaustion.rs` (Hunger),
`combat/damage_matrix.rs` (Strength I before crit, Weakness I fist clamp,
Resistance I/II/V melee, Poison III never kills, Wither II kills, undead
inversion by splash, milk), `combat/pvp_layers*.rs` (Strength 0-2 × Weakness 0 ×
Resistance 0-5 × Absorption 0-2 × five armour sets), `combat/crit.rs`
(Blindness), `combat/damage_types_deep.rs` (totem effects, drinking/splash
Harming), `entities/projectiles_deep.rs` (splash distance scaling).

## How expectations were derived

All values come from `unz/net/minecraft` (no client package) and
`unz/data/minecraft`. Main paths: `world/effect/{MobEffects, MobEffect,
MobEffectInstance, HealOrHarmMobEffect, PoisonMobEffect, WitherMobEffect,
RegenerationMobEffect, AbsorptionMobEffect, OozingMobEffect,
WindChargedMobEffect, WeavingMobEffect}.java`,
`world/entity/LivingEntity.java` (`addEffect`, `tickEffects`,
`onEffectUpdated`, `onEffectsRemoved`, `onAttributeUpdated`, `hurtServer`,
`getDamageAfterMagicAbsorb`, `actuallyHurt`, `baseTick`, `tickDeath`,
`remove`, `triggerOnDeathMobEffects`, `aiStep`, `heal`, `setHealth`,
`checkTotemDeathProtection`), `world/entity/player/Player.java` (`attack`,
`canCriticalAttack`, `isMobilityRestricted`, `getAttackStrengthScale`,
`getCurrentItemAttackStrengthDelay`, `doSweepAttack`, `hurtServer`),
`server/level/ServerPlayer.java` (`tick`, `doTick`, `onEffectAdded`,
`onEffectUpdated`, `onEffectsRemoved`, `restoreFrom`),
`world/entity/ai/attributes/{AttributeInstance, Attributes}.java`,
`world/damagesource/{DamageSource, CombatTracker}.java`,
`server/commands/EffectCommands.java`, `server/players/PlayerList.java`
(`respawn`), `world/item/component/DeathProtection.java`,
`data/minecraft/tags/damage_type/*.json`.

### Traps found while tracing (each changes an expected value)

- Java shifts mask the distance to 5 bits and wrap: Instant Damage amp 29/30
  is a negative amount (clamped to 0 by `LivingEntity.hurtServer`, which still
  broadcasts a magic DamageEvent because `Player.hurtServer` only rejects a
  raw 0), amp 31 is exactly 0 (nothing at all), amp 32 equals amp 0. Instant
  Health uses `Math.max(4 << amp, 0)`: amp 28 heals to max, amp 29 heals 0.
  Poison/Wither/Regeneration amp 32 use the amp-0 interval.
- Interval effects count the *remaining* duration, so the first application
  is at k = 1 whenever D is a multiple of the interval.
- `ServerPlayer.tick` (cooldown decrement) runs in the level phase before the
  player's effect tick, so an equal hit k ticks after another sees cooldown
  `20 - k`; exactly 10 is accepted. Wither III (interval 10) therefore lands on
  every due tick, while Poison IV (interval 3) lands every 12 ticks.
- Poison's floor is `getHealth() > 1.0F` *before* the hit: 1.5 → 0.5. At 1.0
  it never touches absorption.
- `addEffect` calls `onEffectStarted` even when `update` changes nothing: a
  weaker Absorption refills the amount without any packet. A downgrade or
  expiry reduces `max_absorption` and clamps the amount.
- A dead player is removed by `tickDeath` 20 ticks after death
  (`remove(KILLED)`), and that is when Oozing / Wind Charged / Weaving fire and
  the effects are cleared (no RemoveMobEffect packets). Respawn creates a new
  player with no effects. For a Wither death, death happens in tick 1's
  `tickEffects`, after that tick's `tickDeath` check, so removal is tick 21.
- Kill credit: the memory decrement and the `lastHurtByMob` 100-tick check in
  `baseTick` run before `tickEffects`: an effect kill 100 ticks after a hit
  still credits the attacker, 101 does not.
- Slow Falling and Levitation reset the fall distance in the player's
  `aiStep` (every tick), not in the movement handler: a fall and a hit handled
  in one gap still crit. `isMobilityRestricted` is Blindness only, so
  Darkness allows crits.
- Mining Fatigue X drives `attack_speed` below 0; `sanitizeValue` clamps to 0,
  the delay is +Infinity and every hit is a 0.2-factor weak hit.
- Weakness that brings attack damage to exactly 0 makes `Player.attack` skip
  every effect after `onAttack()`: no hurt, no sound (not even nodamage).
- Effect particles reach trackers through entity data 10/11, never through
  `UpdateMobEffect`, which goes to the player itself and passengers only.
- Instant effects given by `/effect` (duration 1) apply in the next player
  tick, not in the gap in which they were given.

## Coverage

| Mechanic | Vanilla source | Tests | Boundaries |
| --- | --- | --- | --- |
| Haste / Mining Fatigue → attack strength | `MobEffects`, `AttributeInstance.calculateValue`, `RangedAttribute.sanitizeValue`, `Player.getAttackStrengthScale` | `attack::{haste_*, mining_fatigue_*}` (10), `stock::*fatigue_x_fist` | Haste I/II/III, Fatigue I/III/IX/X; the 0.9 threshold (4 ticks Haste I, 5/6 ticks Fatigue III), full charge (Haste II 4 ticks, Fatigue IX 49/50), speed clamp at Fatigue X; sword with Haste II |
| Strength / Weakness | `MobEffects`, `Player.attack`, `doSweepAttack` | `attack::{strength_ii_bonus_is_scaled_by_partial_charge, weakness_i_wooden_sword_exactly_zero_skips_the_attack, weakness_i_stone_sword_deals_one, weakness_ii_diamond_sword_clamps_to_zero, strength_iii_and_weakness_ii_sum_before_clamping, strength_ii_does_not_raise_sweep_damage}`, `stock::*{weakness_wooden_zero, strength_weakness_sum}` | exact-zero vs +1 attack damage; Weakness I vs II on a sword; sum-then-clamp; partial charge; sweep unaffected |
| Crit eligibility | `Player.canCriticalAttack`, `isMobilityRestricted`, `LivingEntity.aiStep` | `attack::{slow_falling_*, levitation_*, darkness_does_not_block_crits}` | fall reset across a tick vs same gap; Darkness ≠ Blindness |
| Invisibility | `MobEffects.INVISIBILITY` | `attack::invisible_target_takes_full_damage` | no damage effect |
| Particles to trackers | `LivingEntity.updateSynchronizedMobEffectParticles`, `ServerPlayer.onEffectAdded` | `attack::strength_particles_shown_to_trackers_without_effect_packets` | colour/alpha, ambient false, no effect packet leak |
| Instant Damage / Health amplifiers | `HealOrHarmMobEffect`, `Player.hurtServer`, `LivingEntity.hurtServer` | `instant::{instant_damage_*amp*, instant_health_*}`, `stock::*{instant_damage_amp_29, instant_damage_amp_32, instant_health_amp_29}` | amp 2, 28, 29, 30, 31, 32 (harm); 28, 29, 32 (heal) |
| Lethal boundary / message | `LivingEntity.isDeadOrDying`, `DamageSource.getLocalizedDeathMessage` | `instant::instant_damage_ii_*` | health 12 vs 12.5 |
| Effect vs melee cooldown | `LivingEntity.hurtServer` | `instant::instant_damage_i_{nine,ten}_*`, `instant_damage_ii_inside_melee_window_deals_the_difference`, `stock::*instant_inside_window` | tick 9 / 10; larger hit → difference, no DamageEvent |
| Health Boost cap | `MobEffects.HEALTH_BOOST`, `setHealth` | `instant::health_boost_i_lets_instant_health_exceed_twenty` | heal above 20 |
| Poison / Wither / Regeneration intervals | `PoisonMobEffect`, `WitherMobEffect`, `RegenerationMobEffect` | `periodic::{poison_*, wither_*, regeneration_*}` | Poison IV/V/amp 31/amp 32, Wither III/IV, Regeneration IV/V; cooldown exactly 10 |
| Poison floor | `PoisonMobEffect` | `periodic::poison_from_one_and_a_half_drops_to_half_a_heart`, `poison_does_not_drain_absorption_at_one_health`, `stock::*poison_one_and_a_half` | 1.5 → 0.5; 1.0 untouched |
| Two DoT effects at once | `LivingEntity.hurtServer` | `periodic::poison_and_wither_due_in_the_same_tick_cost_one_heart` | single heart |
| Resistance / Absorption vs DoT | `getDamageAfterMagicAbsorb`, `actuallyHurt`, `AbsorptionMobEffect` | `periodic::{resistance_i_reduces_*, poison_drains_absorption_before_health}` | 0.8 per tick; absorption 4→0 then effect removed |
| Wither death message / kill credit | `DamageSource`, `LivingEntity.baseTick`, `resolvePlayerResponsibleForDamage` | `periodic::{wither_death_message_without_attacker, wither_kill_100_*, wither_kill_101_*}` | 100 / 101 ticks |
| Totem on effect death | `checkTotemDeathProtection`, `DeathProtection.TOTEM_OF_UNDYING` | `periodic::totem_pops_on_lethal_wither_and_clears_it` | pre-existing Poison/Wither cleared; first heal at k = 2 |
| Absorption lifecycle | `AbsorptionMobEffect`, `onEffectsRemoved`, `onEffectUpdated`, `onAttributeUpdated` | `lifecycle::absorption_*`, `weaker_absorption_reapplication_refills_the_amount`, `stock::*absorption_downgrade` | expiry → 0; II→I downgrade → 4; refill without packet |
| `MobEffectInstance.update` in combat | `MobEffectInstance.update`, `tickServer` | `lifecycle::{identical_*, infinite_*, strength_hidden_chain_controls_melee_damage}` | equal (no packet), infinite, three-level chain and damage at each level |
| Death-triggered effects | `tickDeath`, `remove`, `triggerOnDeathMobEffects`, Oozing/WindCharged/Weaving | `lifecycle::{oozing_*, wind_charged_*, weaving_*}`, `stock::*oozing_wither_death` | at corpse removal (21 / 20 ticks), exact slime count and position, burst centre and radius range, cobweb placement invariants |
| Effects cleared by death | `restoreFrom`, `sendActivePlayerEffects`, `triggerOnDeathMobEffects` | `lifecycle::respawned_player_starts_without_the_corpse_effects` | no removal packets; no effects/damage after respawn |

## Defects

Repro for any row: `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::<test> -- --nocapture`.
Observed values are from the isolated copy `${VL_WORK_DIR:-/tmp/vl-work}/combat-effects`
(snapshot of 2026-12-07).

Result on the snapshot: **77 SmolMC tests: 15 pass, 62 fail**; 10 stock
witnesses: **10 pass**. First failure of each failing test, grouped:

| ID | Class | Tests | Vanilla expectation (source) | Observed SmolMC | Repro |
| --- | --- | --- | --- | --- | --- |
| CMB-edge_effects-01 | MISSING | 21: `attack::{haste_*, mining_fatigue_*, slow_falling_*, levitation_*, darkness_*}` (14), `instant::health_boost_i_*`, `lifecycle::{oozing_* (2), wind_charged_*, weaving_*}`, `stock::edge_effects_stock_fatigue_x_fist` | all registered in `world/effect/MobEffects.java` | `fixture_effect`: `cannot give effect <name>: InvalidRequest` | `...::edge_effects_attack::haste_ii_fist_four_ticks_is_fully_charged` |
| CMB-edge_effects-02 | DISCREPANCY | `instant::instant_damage_amp_{29,30,31,32}_*`, `instant::instant_health_amp_{29,32}_*`, `periodic::poison_amp_32_wraps_to_interval_25`, `stock::edge_effects_stock_instant_damage_amp_{29,32}` | Java masked/wrapping shifts in `HealOrHarmMobEffect` and `PoisonMobEffect` (amp 29/30 harmless, 31 no-op, 32 = amp 0); stock confirms 20 / 14 / 10 | amplifier capped at 10 (`6 << 10`): lethal for amp 29-32, heal to max for heal amp 29/32, Poison amp 32 every tick (1, 11, 21, ...) | `...::edge_effects_instant::instant_damage_amp_29_overflows_to_harmless_hit` |
| CMB-edge_effects-03 | DISCREPANCY | `instant::{instant_damage_iii_kills_from_full_health, instant_damage_amp_28_is_lethal, instant_damage_ii_equal_to_health_kills_with_magic_message, instant_damage_ii_half_heart_over_survives, instant_health_amp_28_heals_to_max, instant_damage_i_ten_ticks_after_melee_lands}` | duration-1 instant effect applies in the next player tick (`InstantaneousMobEffect`, `tickEffects`) | applied in the gap it was given (k = 0); at 10 ticks after a hit it therefore meets cooldown 11 and is rejected (13 instead of 7) | `...::edge_effects_instant::instant_damage_i_ten_ticks_after_melee_lands` |
| CMB-edge_effects-04 | DISCREPANCY | `periodic::{poison_iv_*, wither_iii_*, wither_iv_*, regeneration_iv_*, regeneration_v_*, resistance_i_reduces_poison_*, resistance_i_reduces_wither_*, poison_and_wither_*, poison_drains_absorption_before_health, wither_death_message_without_attacker, wither_kill_100_*, wither_kill_101_*}` | `shouldApplyEffectTickThisTick(remaining)`: first application at k = 1 when D is a multiple of the interval | counts elapsed ticks: first hit/heal at k = interval (Poison 25, Wither 40/10/5, Regeneration 6/3); no Wither death within 3 ticks | `...::edge_effects_periodic::wither_iii_lands_every_ten_ticks_at_the_cooldown_boundary` |
| CMB-edge_effects-05 | DISCREPANCY | `periodic::poison_from_one_and_a_half_drops_to_half_a_heart` (also first fails on -04) | `getHealth() > 1.0F` then 1.0 damage: 1.5 → 0.5 | health set to 1.0 | same |
| CMB-edge_effects-06 | DISCREPANCY | `attack::weakness_i_wooden_sword_exactly_zero_skips_the_attack`, `stock::edge_effects_stock_weakness_wooden_zero` | `Player.attack` skips everything when damage is 0 (stock: no sound) | `entity.player.attack.nodamage` played | `...::edge_effects_attack::weakness_i_wooden_sword_exactly_zero_skips_the_attack` |
| CMB-edge_effects-07 | MISSING | `attack::strength_particles_shown_to_trackers_without_effect_packets` | `DATA_EFFECT_PARTICLES` (10) = entity_effect ARGB 0xFFFFC700, `DATA_EFFECT_AMBIENCE_ID` (11) false, synced to trackers | index 10 never sent | same |
| CMB-edge_effects-08 | DISCREPANCY | `lifecycle::absorption_amount_cleared_when_the_effect_expires` | absorption data sent by the next `sendChanges` (k = 1 and 21) | sent in the same gap/tick (k = 0 and 20); the clear-to-0 itself is correct | same |
| CMB-edge_effects-09 | DISCREPANCY | `lifecycle::{absorption_downgrade_to_hidden_effect_clamps_the_amount, strength_hidden_chain_controls_melee_damage}`, `stock::edge_effects_stock_absorption_downgrade` | `MobEffectInstance.update` keeps the weaker effect hidden and restores it (stock: Absorption I, amount 4) | no hidden effect: Absorption removed at t0+20 (amount 0); Strength gone after III expires (hit at t0+50 deals 7, not 13) | `...::edge_effects_lifecycle::strength_hidden_chain_controls_melee_damage` |
| CMB-edge_effects-10 | DISCREPANCY | `lifecycle::weaker_absorption_reapplication_refills_the_amount` | `addEffect` always calls `onEffectStarted` → amount max(2, 4) = 4 | amount stays 2 | same |
| CMB-edge_effects-11 | DISCREPANCY | `lifecycle::identical_strength_reapplication_sends_no_update` (the no-update check passes; fails on flags) | add packet flags visible + icon + blend = 14 (`ServerPlayer.onEffectAdded`, blend = true) | flags 6; probably the same defect as the `survival::effects::add_packet_*` rows | same |
| CMB-edge_effects-12 | MISSING | `lifecycle::infinite_strength_extends_a_finite_one`, `periodic::totem_pops_on_lethal_wither_and_clears_it` | infinite duration -1 (`MobEffectInstance.INFINITE_DURATION`); `Items.TOTEM_OF_UNDYING` | `fixture_effect` rejects duration <= 0 (`InvalidRequest`); totem not representable (CMB-01 family) | `...::edge_effects_lifecycle::infinite_strength_extends_a_finite_one` |
| CMB-edge_effects-13 | INFRA (open) | `stock::edge_effects_stock_{instant_health_amp_29, poison_one_and_a_half, oozing_wither_death}` (SmolMC twins only) | precondition: SetHealth at the fixture health | under `Backend::smolmc` + `pvp_layers::prepare`, `fixture_vitals` on PvpDefender produced no SetHealth even with a food toggle; the same fixture works in `lone`/`duel_ctl`. Matches the "(fixture) OPEN" row of `combat.md`. The stock witnesses pass. | `...::edge_effects_stock::edge_effects_stock_poison_one_and_a_half` |

Passing on SmolMC (15): `attack::{invisible_target_takes_full_damage,
strength_ii_bonus_is_scaled_by_partial_charge,
strength_iii_and_weakness_ii_sum_before_clamping,
strength_ii_does_not_raise_sweep_damage, weakness_i_stone_sword_deals_one,
weakness_ii_diamond_sword_clamps_to_zero}`,
`instant::{instant_damage_ii_inside_melee_window_deals_the_difference,
instant_damage_i_nine_ticks_after_melee_is_rejected}`,
`periodic::{poison_amp_31_zero_interval_hits_every_ten_ticks,
poison_v_interval_one_hits_every_ten_ticks,
poison_does_not_drain_absorption_at_one_health}`,
`lifecycle::respawned_player_starts_without_the_corpse_effects`,
`stock::{edge_effects_stock_instant_inside_window,
edge_effects_stock_strength_weakness_sum}`, and the port self-check.


## Open questions

- `poison_drains_absorption_before_health` and
  `poison_and_wither_due_in_the_same_tick_cost_one_heart` depend on the order
  in which `tickEffects` iterates `activeEffects` (a HashMap keyed by
  `Holder`). The tests assert only what holds for every order (removal at 76
  or 77; health per tick; one DamageEvent at k = 1).
- `totem_pops_on_lethal_wither_and_clears_it` relies on the tick-1 effect loop
  ending after the totem replaces the map (`ConcurrentModificationException`
  caught in `tickEffects`, or the iterator was at its end), so the new
  Regeneration first heals at k = 2. Not stock-witnessed (totem fixture is
  unrepresentable in SmolMC; a stock witness needs exact player ticks).
- The Wither kill-credit boundary (100 / 101) and the exact corpse-removal tick
  (20 / 21) were derived from the tick order, not stock-witnessed: on stock,
  players tick in real time while frozen, so these need the exact-tick driver
  of `pvp_support`, which was not used here.
- `fixture_vitals` on `PvpDefender` under `Backend::smolmc` produced no
  SetHealth, even when the dual-backend `set_health` toggles food 16 → 17
  (CMB-edge_effects-13; also "(fixture) OPEN" in `combat.md`). It is unclear
  whether this is a harness or a SmolMC issue; the same fixture syncs in
  `lone` and `duel_ctl`.

## Not yet covered (with reason)

- Exact splash Harming/Healing on undead mobs (zombie heal / hurt values):
  the existing `damage_matrix` test covers the inversion qualitatively; exact
  values depend on direct-hit vs distance scaling of the thrown potion and on
  random spawn equipment of summoned zombies (armour enchantments reduce
  magic damage). Needs a mob `/effect` path, which SmolMC lacks.
- Lingering potions (`AreaEffectCloud` instant application): no harness path
  to throw them in SmolMC (creative-slot fixture is MISSING, CMB-26).
- Infested: 10 % chance per hurt (`InfestedMobEffect.onMobHurt`); only the
  trivial 0-2 silverfish range is seed-independent.
- Fire Resistance vs Fire Aspect / fire blocks in melee: Fire Aspect needs an
  enchanted weapon (operator gate, PRM-01); Fire Resistance vs lava is in
  `survival/fire.rs`.
- Bad Omen: no combat effect.
- Ambient effects (beacon) and hidden particles (`/effect ... true`): no
  fixture can create ambient or particle-less instances.
- Mob targeting of invisible players (`getVisibilityPercent`): needs hostile
  mob AI ticks; not a deterministic packet-level check here.

## Stock witness results

All 10 witnesses pass on unmodified vanilla 26.3 (`smolmc-flat`, run with
`--test-threads=2`, about 100 s):
`stock_edge_effects_{absorption_downgrade, fatigue_x_fist,
instant_damage_amp_29, instant_damage_amp_32, instant_health_amp_29,
instant_inside_window, oozing_wither_death, poison_one_and_a_half,
strength_weakness_sum, weakness_wooden_zero}`.

The first version of `instant_inside_window` failed on stock (health 7, not
13): it used `pvp_layers::hit`, whose quiet waits take more than 10 real-time
player ticks before the console command, so the window had closed. This was a
harness-use error, not a vanilla verdict; the scenario now sends the attack
and both console commands back to back and asserts the whole SetHealth
sequence [13, 8], and passes on both backends.

Not stock-witnessed (need exact player ticks or unrepresentable setup): the
Haste/Fatigue tick boundaries, crit vs Slow Falling/Levitation/Darkness, the
interval phase tests, kill credit 100/101, corpse removal tick 20/21, totem
on Wither, hidden chain timing, Wind Charged and Weaving.


## Negative / mutation evidence

The observed wrong SmolMC values fail the tests (see Defects). Three tests
were corrected during authoring after re-reading vanilla, not to match SmolMC:
the instant-effect tests first filtered SetHealth strictly after the fixture
gap, which let SmolMC's in-gap lethal hit for amp 29 pass for the wrong
reason; they now include the fixture gap as k = 0. The dual-backend
`set_health` precondition was given a food toggle (setup only; it did not
cure CMB-edge_effects-13). The
`fight_ctl`/`duel_ctl` copies of `fight_with`/`duel` exist only because
`fixture_effect` needs `Service::enable_control` before the first join.

## Harness notes

- `fixture_effect` returns `ControlError::Disabled` unless
  `Service::enable_control` ran before the first player joined; the shared
  `fight_with`/`duel` do not call it. `edge_effects_support::fight_ctl` is a
  copy with that one call (request: an option on `fight_with`).
- `fixture_effect` rejects durations <= 0, so infinite (-1) effects cannot be
  set up (`infinite_strength_extends_a_finite_one` fails at the fixture).
- No shared harness file and no existing test file was edited.
