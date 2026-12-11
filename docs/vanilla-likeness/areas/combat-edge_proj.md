# Combat: player projectile edge cases (`edge_proj`)

Module: `crates/sessions/src/vanilla_likeness/combat/edge_proj_*.rs`
Run: `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_proj`
Stock witnesses: `VL_REFERENCE_ROOT=<repo> scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_proj -- --ignored --test-threads=2`
Status of every test: **awaiting independent validation**.

Snapshot: isolated copy `${VL_WORK_DIR:-/tmp/vl-work}/combat-proj`, 2026-12-07.
SmolMC: **34 tests (33 scenarios + 1 pure port self-check): 1 pass, 33 fail.**
Stock 26.3: **33 witnesses, every one passed in at least one of two full runs; the only failures were `INFRA:` catch-up-tick guard trips (ENV)** (see "Stock witness results").

Files:

| File | Content |
| --- | --- |
| `edge_proj_support.rs` | Exact-tick mode with projectiles running on stock (`exact_on`/`exact_off`: driver + `tick unfreeze`), bow power/speed ports, spread bounds (`arrow_speed_bounds`, `crossing_tick`, `point_blank_damage`), decoders (arrow flags, in-ground, burning, arrow count, hit marker, reversed-motion check), third-player setup |
| `edge_proj_draw.rs` | Draw 3/10/15/19/20 against a player: exact damage, crit flag boundary, launch sound; `point_blank_damage_port` self-check |
| `edge_proj_power.rs` | Power I-V exact damage at a 15-tick draw |
| `edge_proj_window.rs` | Arrow inside the damage-cooldown window: difference rule, equal/lower bounce, Flame rollback |
| `edge_proj_guard.rs` | Shield front (exact wear) and back, diamond chestplate, Projectile Protection IV |
| `edge_proj_throwables.rs` | Snowball/egg zero-damage hits, snowball with PvP off, ender pearl on a player, hooking a player, wind charge |
| `edge_proj_lifecycle.rs` | Despawn 1200 in ground, stuck-arrow decay, owner-less arrows (ceil at an exact integer), Infinity creative-only pickup, own weak upward shot |
| `edge_proj_trident.rs` | Trident hits only the first player in line; Impaling V vs players |

## How expectations were derived

All values come from `unz/net/minecraft` and `unz/data/minecraft`.
Main paths: `BowItem.releaseUsing/getPowerForTime`,
`ProjectileWeaponItem.shoot/createProjectile/useAmmo`,
`Projectile.shootFromRotation/getMovementToShoot/checkLeftOwner/canHitEntity`,
`AbstractArrow.tick/stepMoveAndHit/onHitEntity/onHitBlock/tickDespawn/playerTouch/tryPickup/canHitEntity`,
`ProjectileUtil.getManyEntityHitResult/computeMargin`, `ProjectileDeflection.REVERSE`,
`LivingEntity.hurtServer/applyItemBlocking/getDamageAfterArmorAbsorb/getDamageAfterMagicAbsorb/doHurtEquipment/tick`,
`Player.hurtServer/actuallyHurt`, `ServerPlayer.hurtServer/teleport`,
`ServerGamePacketListenerImpl.handleUseItem`, `ThrowableProjectile.tick`,
`Snowball`, `ThrownEgg`, `ThrownEnderpearl`, `FishingHook`, `FishingRodItem`,
`AbstractWindCharge`, `WindCharge`, `ThrownTrident`, `ServerLevel.tick`
(chunk-source sync before entity ticks), `MinecraftServer.tickChildren`
(levels before player connections), `ServerEntity.sendChanges`; data:
enchantments `power`, `flame`, `infinity`, `projectile_protection`,
`impaling`, tag `entity_type/sensitive_to_impaling`, damage types `arrow`,
`ender_pearl`, `wind_charge`, `trident`.

Spread is handled by bounds, never by a single RNG outcome:
`getMovementToShoot` adds `triangle(0, 0.0172275)` per axis to the unit aim,
so a horizontal shot's speed lies in `[s(1-a), s*sqrt((1+a)^2+2a^2)]`.
`point_blank_damage` scales the bounds to the hit tick (`0.99F` drag and
0.05 gravity per earlier tick), multiplies by the base damage and asserts
the whole interval rounds up to one integer. Draws were chosen so it does:
3 -> 1, 10 -> 3, 15 -> 5, 19 -> 6; 15-tick Power I..V -> 7..11. A 20-tick
draw (base 6 or 7 plus crit) is asserted as a range.

### Traps found while tracing (each changes an expected value)

- `Player.hurtServer` returns false for `damage == 0` **before**
  `LivingEntity.hurtServer`. Snowballs, eggs and ender pearls hitting a
  player produce no DamageEvent, hurt animation, knockback or damage
  window. This contradicts two existing tests (see open questions).
- Only `AbstractArrow.canHitEntity` consults `canHarmPlayer`. With PvP off
  an arrow passes through a player, but a snowball still stops and breaks.
- Inside the damage window a higher arrow damage applies only the
  difference with `tookFullDamage = false` (no DamageEvent, knockback or
  hurt sound), yet `hurtServer` returns true: the arrow is consumed and
  counted as stuck, and the shooter gets the hit marker. Equal or lower
  damage returns false: the arrow is reversed with power 0.2 (motion times
  -0.1), kept, and Flame fire ticks are restored.
- Arrows tick in the level phase, before player connections, so a melee
  hit handled in the same packet gap as the release still sees
  `damageCooldownTime = 20` when the arrow lands.
- A fully shield-blocked arrow takes the same rejected branch (kept and
  reversed). Shield wear is `floor(1 + blocked)` (7 for 6); a shield facing
  away blocks nothing (angle 180 degrees) and takes 0 wear.
- `hurtArmor` uses the pre-armor damage: a 6-damage arrow wears a
  chestplate by `(int) max(1, 1.5)` = 1.
- Despawn counts only in-ground ticks: 3 flying ticks plus 1200, so the
  arrow is removed on its 1203rd tick.
- Stuck-arrow decay starts in the hit tick's own player tick: count 0
  appears 579 sync ticks after count 1 (580 player ticks including the
  hit tick).
- The ender pearl teleports its owner to `oldPosition()` (pearl position at
  the start of the hit tick), not the impact point; only rotation is
  relative (flags 24).
- `handleUseItem` snaps the player's rotation to the packet yaw/pitch; the
  bow shoots with that rotation at release.
- A summoned owner-less arrow is its own cause (`arrow(this, this)`): no
  PvP check, no difficulty scaling, no hit marker; `ceil(1.5 * 2.0)` is 3.
- `Vec3Argument` centres integer coordinates (`1` -> `1.5`); summon
  coordinates must carry a decimal point.
- On stock, `tick freeze` stops projectiles but not players. `exact_on`
  unfreezes while the `pvp_support` driver holds 4 TPS so both advance
  together; frozen stepping is used only where players do not matter.

## Coverage

| Mechanic | Vanilla source | Tests | Boundaries / paths covered |
| --- | --- | --- | --- |
| Draw power to damage | `BowItem.getPowerForTime/releaseUsing`, `AbstractArrow.onHitEntity` | `edge_proj_draw::{minimum_draw_three_ticks_deals_one, ten_tick_draw_deals_three_on_second_tick, fifteen_tick_draw_deals_five, nineteen_tick_draw_is_not_critical_and_deals_six}` | minimum firing draw (exact 1); hits on the 6th, 2nd and 1st arrow tick (speed at hit time) |
| Crit flag boundary | `BowItem` (`pow == 1.0F`), `ProjectileWeaponItem.createProjectile` | `edge_proj_draw::{nineteen_..., twenty_tick_draw_is_critical}` | 19 ticks no crit, 20 crit (ID_FLAGS bit 0), crit range 6..=11 |
| Launch sound | `BowItem.releaseUsing` | all `edge_proj_draw` | feet position, PLAYERS, volume 1, pitch range per power |
| Hit feedback | `AbstractArrow.onHitEntity` | all `edge_proj_draw` | DamageEvent cause/direct, arrow count 1, hit marker to shooter only, removal |
| Power I-V | `power.json`, `EnchantmentHelper.modifyDamage` | `edge_proj_power::*` (5) | every level, exact |
| Damage window | `LivingEntity.hurtServer` | `edge_proj_window::*` (5) | lastHurt 1 and 5 (difference), 6 (equal: bounce), 7 (lower: bounce) |
| Rejected-arrow side effects | `AbstractArrow.onHitEntity`, `ProjectileDeflection.REVERSE` | window bounce cases, `edge_proj_guard::front_shield_blocks_arrow_with_exact_wear` | arrow kept, reversed-motion bounds, no count, no marker, Flame fire rolled back |
| Shield vs arrow | `applyItemBlocking`, `Items.SHIELD` `BlocksAttacks` | `edge_proj_guard::{front_shield_blocks_arrow_with_exact_wear, arrow_from_behind_ignores_raised_shield}` | exact wear 7; from behind: full damage, wear 0 |
| Armor / Projectile Protection | `CombatRules`, `doHurtEquipment`, `projectile_protection.json` | `edge_proj_guard::{diamond_chestplate_reduces_arrow, projectile_protection_four_reduces_arrow}` | float-exact health, armor wear 1 |
| Zero-damage throwables | `Snowball`, `ThrownEgg`, `Player.hurtServer` | `edge_proj_throwables::{snowball_breaks_on_player_without_hurt, egg_breaks_on_player_without_hurt, snowball_still_stops_at_player_with_pvp_off}` | event 3 and removal, no DamageEvent/HurtAnimation/motion; PvP-off asymmetry with arrows |
| Ender pearl on a player | `ThrownEnderpearl.onHit`, `ServerPlayer.teleport` | `edge_proj_throwables::ender_pearl_hitting_player_teleports_thrower_only` | teleport bounds at oldPosition, relatives 24, 5 ender_pearl damage, target untouched |
| Fishing hook on a player | `FishingHook`, `FishingRodItem.use` | `edge_proj_throwables::fishing_hook_hooks_player_and_wears_rod_five` | DATA_HOOKED_ENTITY = id + 1, event 31, rod wear 5, no damage |
| Wind charge | `AbstractWindCharge.onHitEntity`, `WindCharge` calculator | `edge_proj_throwables::wind_charge_deals_exactly_one` | exactly 1; the burst damages nobody |
| Despawn in ground | `AbstractArrow.tickDespawn` | `edge_proj_lifecycle::arrow_despawns_1200_ticks_after_landing` | removal at spawn + 1203 exactly, not before |
| Stuck-arrow decay | `LivingEntity.tick` | `edge_proj_lifecycle::stuck_arrow_decays_after_580_player_ticks` | `20 * (30 - 1)` with the hit tick included |
| Owner-less arrows | `AbstractArrow.onHitEntity`, `DamageSource.scalesWithDifficulty` | `edge_proj_lifecycle::{ownerless_arrow_speed_one_deals_two, ownerless_arrow_exact_integer_not_rounded_up}` | self-caused source, owner data 0, ceil at an exact integer |
| Pickup rules | `useAmmo`, `AbstractArrow` constructor, `tryPickup` | `edge_proj_lifecycle::infinity_arrow_is_creative_only_pickup` | survival cannot take an Infinity arrow; creative can (positive control) |
| Own arrow (leftOwner) | `Projectile.checkLeftOwner/canHitEntity` | `edge_proj_lifecycle::weak_upward_shot_never_hits_shooter` | arrow spawned inside the shooter falls back through it harmlessly |
| Trident | `ThrownTrident.onHitEntity/findHitEntity`, `impaling.json` | `edge_proj_trident::*` (2) | one damaging hit, the player behind is untouched; Impaling V adds 0 vs players |

## Defects

Repro: `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::<module>::<test> -- --nocapture` in an isolated copy. First failure only; later assertions of the same test are masked.

| ID | Class | Test(s) | Vanilla expectation (source) | Observed (SmolMC) |
| --- | --- | --- | --- | --- |
| CMB-edge_proj-01 | DISCREPANCY | `edge_proj_draw::{minimum_draw_three_ticks_deals_one, ten_tick_draw_deals_three_on_second_tick, fifteen_tick_draw_deals_five, nineteen_tick_draw_is_not_critical_and_deals_six}` | ARROW_SHOOT at `player.getX/Y/Z` (feet): sound pos (4, 512, 4) (`BowItem.releaseUsing`) | (4, 524, 4): y 65.5 |
| CMB-edge_proj-02 | DISCREPANCY | `edge_proj_draw::twenty_tick_draw_is_critical` | full draw sets ID_FLAGS bit 0 (`ProjectileWeaponItem.createProjectile`) | no crit flag |
| CMB-edge_proj-03 | DISCREPANCY | `edge_proj_guard::{arrow_from_behind_ignores_raised_shield, diamond_chestplate_reduces_arrow}` | DamageEvent direct = arrow (`damageSources().arrow(this, owner)`) | direct = shooter `(0, 1, 1)`; same root as CMB-31 |
| CMB-edge_proj-04 | DISCREPANCY | `edge_proj_window::{arrow_after_fist_deals_the_difference, arrow_one_above_stone_sword_deals_one}` | a difference hit still increments the arrow count and sends the hit marker (`onHitEntity`: hurt returned true) | health 14 correct; arrow count stays 0 |
| CMB-edge_proj-05 | DISCREPANCY | `edge_proj_window::{arrow_equal_to_iron_sword_bounces, arrow_below_diamond_sword_bounces}`, `edge_proj_guard::front_shield_blocks_arrow_with_exact_wear` | rejected or blocked arrow is reversed and kept (`deflect(REVERSE, 0.2)`) | arrow removed on the rejected hit (health correct) |
| CMB-edge_proj-06 | DISCREPANCY | `edge_proj_lifecycle::arrow_despawns_1200_ticks_after_landing` | arrow lodges in the x 8 wall on its 3rd tick (IN_GROUND true) | no IN_GROUND within 5 ticks; last sync at x 6.47 moving 2.94/tick |
| CMB-edge_proj-07 | DISCREPANCY | `edge_proj_lifecycle::stuck_arrow_decays_after_580_player_ticks` | arrow count 1 after the hit, 0 579 ticks later | count never reached 1 in 620 ticks |
| CMB-edge_proj-08 | DISCREPANCY | `edge_proj_lifecycle::weak_upward_shot_never_hits_shooter` | `handleUseItem` applies the packet pitch (-90): upward launch | horizontal launch `[0.3225, 0, 0]`: use-packet pitch ignored |
| CMB-edge_proj-09 | DISCREPANCY | `edge_proj_throwables::{snowball_breaks_on_player_without_hurt, snowball_still_stops_at_player_with_pvp_off, egg_breaks_on_player_without_hurt}` | entity event 3, then removal, on hitting the player (`Snowball/ThrownEgg.onHit`) | no entity event 3 |
| CMB-edge_proj-10 | DISCREPANCY | `edge_proj_throwables::ender_pearl_hitting_player_teleports_thrower_only` | owner teleported to `oldPosition()`: x in [1.959, 2.011] | x 2.37125 (impact point) |
| CMB-edge_proj-11 | MISSING | `edge_proj_throwables::fishing_hook_hooks_player_and_wears_rod_five` | reeling a hooked entity sends entity event 31 (`FishingHook.retrieve`) | hook attaches (data = target + 1) but no event 31 |
| CMB-edge_proj-12 | MISSING (CMB-01) | `edge_proj_throwables::wind_charge_deals_exactly_one`, `edge_proj_trident::*` (2) | `wind_charge`, `trident` exist in `Items.java` | `implementation cannot represent item <name>` |
| CMB-edge_proj-13 | MISSING (PRM-01) | `edge_proj_power::*` (5), `edge_proj_window::flame_arrow_bouncing_off_window_leaves_no_fire`, `edge_proj_guard::projectile_protection_four_reduces_arrow`, `edge_proj_lifecycle::{ownerless_arrow_speed_one_deals_two, ownerless_arrow_exact_integer_not_rounded_up, infinity_arrow_is_creative_only_pickup}` | `/enchant`, `/item`, `/summon` need operator | `cannot grant operator status` |

## Open questions and uncertainties

- **Existing tests contradicted by source (not edited):**
  `entities::projectiles::snowball_hit_on_player_triggers_knockback_and_zero_damage`
  and `entities::projectiles_deep::thrown_egg_deals_zero_damage_and_hatches_baby_chicken_statistically`
  require a HurtAnimation or DamageEvent on the hit player. `Player.hurtServer`
  (`world/entity/player/Player.java`: `return damage == 0.0F ? false :
  super.hurtServer(...)`) returns before `LivingEntity.hurtServer`, the
  only place that broadcasts a DamageEvent, knockback or HurtAnimation. The
  stock witnesses `stock_snowball_breaks_on_player_without_hurt` and
  `stock_egg_breaks_on_player_without_hurt` pass on unmodified 26.3 while
  asserting no DamageEvent, HurtAnimation or motion. The owner of those
  modules should re-check them.
- Fishing-rod pull of a player: `FishingHook.pullEntity` calls
  `setDeltaMovement` on the player but sets neither `syncVelocity` nor
  `needsSync`; whether any motion reaches the hooked client is not asserted.
- Punch knockback magnitude on players depends on the server player's
  delta movement at hit time and on whether travel physics runs before the
  motion sync (combat.md trap on resting players). Not asserted.

## Not yet covered (investigated or known, no test)

- Punch I/II exact knockback (open question above). Flame on a successful
  hit and Infinity ammo are existing `pvp_projectiles` cases.
- Piercing levels/ignored entities, multishot spread, quick charge,
  firework explosion damage and crossbow vs shield: existing
  `pvp_crossbow`, `pvp_quick_charge`, `pvp_ammo`.
- Trident Loyalty return and Channeling (thunder state and return timing
  need more setup); trident inside the damage window.
- Arrow pickup `shakeTime` 7-tick boundary and `Pickup.DISALLOWED` from a
  dispenser or skeleton (needs a block-entity or mob shooter).
- A strong upward shot that leaves and then hits its shooter (the landing
  point depends on spread over ~100 ticks; not deterministic).
- Team friendly fire for non-arrow projectiles (zero damage makes it
  unobservable except for breaking); creative/spectator targets for
  throwables.

## Negative / mutation validation evidence

- Every SmolMC failure above is a concrete wrong value the assertion
  caught (sound y 65.5, no crit flag, direct = shooter, arrow consumed on a
  rejected hit, pearl to the impact point, horizontal launch for pitch -90).
- `edge_proj_draw::point_blank_damage_port` panics with "test design" if a
  draw/Power pair is changed to one whose spread interval straddles an
  integer (e.g. draw 16 with Power III gives 9..10).
- Window boundary: the stone-sword (5) and iron-sword (6) cases differ by
  one melee damage and pass on stock with opposite outcomes (arrow
  consumed vs reversed).

## Stock witness results

33 witnesses, `--test-threads=2`. First run: 31 passed (516 s).
`stock_nineteen_tick_draw_is_not_critical_and_deals_six` tripped the
driver's `INFRA:` catch-up guard (ENV: tick boundaries 22 ms apart; not a
verdict). `stock_infinity_arrow_is_creative_only_pickup` hit the harness
deadlock guard (two `client.st()` guards in one expression: a test bug,
fixed). Second full run (498 s): 31 passed, including both of those;
`stock_arrow_from_behind_ignores_raised_shield` and
`stock_arrow_equal_to_iron_sword_bounces` tripped the same `INFRA:` guard
(boundaries 22 ms and 21 ms apart) and had passed in the first run. No
witness has ever failed on an assertion. The guard trips may be more
frequent under `exact_on` (unfrozen at 4 TPS, so a slow tick triggers a
catch-up tick) and with other agents' stock servers on the machine. The stuck-arrow decay witness drives
about 600 exact ticks at 4 TPS (about 2.5 minutes).

## Harness issues and requests

- None blocking. `exact_on`/`exact_off` in `edge_proj_support.rs` wrap the
  `pvp_support` driver with `tick unfreeze`/`tick freeze` so projectile and
  player ticks interleave as in vanilla; this could move into `pvp_support`.
