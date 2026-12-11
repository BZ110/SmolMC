# Combat: projectile follow-ups (`edge_proj2`)

Module: `crates/sessions/src/vanilla_likeness/combat/edge_proj2_*.rs`
Run: `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_proj2`
Stock witnesses: `VL_REFERENCE_ROOT=<repo> scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_proj2 -- --ignored --test-threads=2`
Status of every test: **awaiting independent validation**.

Snapshot: isolated copy `${VL_WORK_DIR:-/tmp/vl-work}/combat-proj2`, 2026-12-07/08. Closes
the "not yet covered" list and open questions of `combat-edge_proj.md`.

## STATUS (final, 2026-12-08)

Complete. The combat shard compiles in the isolated copy with no warnings.
SmolMC side: 56 tests (53 scenario tests + 3 port/design self-checks): 5
pass (`edge_proj2_port_anchors`, `edge_proj2_potion_ports`,
`edge_proj2_loyalty_designs`, `edge_proj2_modes::{ender_pearl_hits_creative_target,
fishing_hook_hooks_creative_target}`), 51 fail (see Defects). Stock: 53
witnesses, all 53 have passed (see Stock witness results). The relaunch
added Punch II vs raised shield and Channeling on ramp step 94 / 95; the
follow-up closed the last three gaps (Punch on an airborne player at
every level, Loyalty I/III with a retreating owner, Loyalty I/III
through still water). No existing expectation was changed.

Files:

| File | Content |
| --- | --- |
| `edge_proj2_support.rs` | Ports (spread grid, `shootFromRotation`, `AABB.clip`/`intersects`/`distanceToSqr`, `computeMargin`, trident throw + Loyalty return, thrown potion flight + splash scale, Punch motion after one travel step), helpers (`takes`, `added_at`, `extra`, `game_mode`, `weather`, `per_tick`), port anchor self-check |
| `edge_proj2_loyalty.rs` | Loyalty I-III exact return/pickup tick, no Loyalty, spectator owner, Loyalty I/III with a retreating owner and through a sealed water tunnel; design self-check |
| `edge_proj2_trident.rs` | Channeling (thunder / rain / clear / roof), Channeling on thunder ramp step 94 vs 95, trident inside the damage window (iron, netherite, trident melee), trident vs front shield |
| `edge_proj2_pickup.rs` | Arrow shake-time boundary (tick 10 = landing 3 + 7), skeleton arrow DISALLOWED, dispenser arrow ALLOWED |
| `edge_proj2_modes.rs` | Snowball, egg, ender pearl, wind charge, fishing hook vs creative and spectator targets |
| `edge_proj2_punch.rs` | Plain, Punch I, Punch II arrow knockback on a resting player and on an airborne player; Punch II arrow blocked by a raised shield |
| `edge_proj2_team.rs` | Non-arrow friendly fire (snowball, egg, pearl, hook, wind charge off/on), crossbow star rocket vs ally (off/on) and creative target |
| `edge_proj2_potions.rs` | Splash poison distance scaling, splash query-box edge, splash harming, lingering poison cloud timeline, lingering harming; potion port self-check |

## How expectations were derived

All values come from `unz/net/minecraft` and `unz/data/minecraft`. Where
spread matters, `edge_proj2_support` ports the flight and evaluates a 9x9x9
grid over the open spread cube `(-0.0172275, 0.0172275)^3`; a scenario
asserts an exact value only when every sample agrees and no sample lies
within 1e-6 of a decision edge (otherwise the port panics "test design").

### Traps found while tracing (each changes an expected value)

- **Dispenser arrows are `Pickup.ALLOWED`, not DISALLOWED.**
  `ArrowItem.asProjectile` sets `arrow.pickup = Pickup.ALLOWED` explicitly.
  Only mob-shot arrows stay DISALLOWED (`AbstractArrow` default, and
  `setOwner` only promotes DISALLOWED to ALLOWED for a `Player` owner). The
  dispenser test therefore asserts that a survival player collects it.
- `ThrownTrident.onHitEntity` plays the hit sound and deflects whether or
  not the hurt succeeded (`projectileReceivesSideEffectsOnHit` is true for
  players), so inside the damage window the health is always
  `20 - max(melee, 8)`; only the DamageEvent and the window outcome differ.
- Loyalty pickup happens from the air: `AbstractArrow.playerTouch` accepts
  `isNoPhysics()`, and `ThrownTrident.tryPickup` adds the stack for its
  owner. The returning trident is taken on the first tick its 0.5 box meets
  the owner's `inflate(1, 0.5, 1)` pickup area (x < 2.05), long before it
  reaches the owner.
- The return sound is played once (`clientSideReturnTridentTickCount == 0`)
  at volume 10 on the trident's own NEUTRAL source, at the position after
  the y nudge of the first return tick.
- A Loyalty trident whose owner is a spectator is not lost: with
  `pickup == ALLOWED` it is dropped as an item 0.1 above its position.
- Channeling needs `isThundering()`, i.e. `thunderLevel * rainLevel > 0.9`;
  both ramp by 0.01 per tick, so lightning is possible only 95 ticks after
  `/weather thunder`. `/weather rain` never qualifies. The lightning's 5
  damage lands inside the trident's 20-tick window (lastHurt 8) and is
  rejected for its first strikes.
- The thunder ramp is protocol-visible: `advanceWeatherCycle` runs in the
  level tick before the entities and broadcasts THUNDER_LEVEL_CHANGE (8)
  and RAIN_LEVEL_CHANGE (7) every tick the level changes, so the tick a
  trident hits carries the exact level `isThundering` reads. `Mth.lerp(1,
  o, t)` returns `t` exactly (the difference is exact), so the test is
  `ramp(k)^2 > 0.9`: step 94 gives 0.8836, step 95 gives 0.9025. Stock is
  frozen between exact phases and the ramp only runs while the level
  `runsNormally`, so it starts with the exact driver.
- Server players never move by their own physics:
  `ServerGamePacketListenerImpl.tickPlayer` runs `doTick` and then
  `absSnapTo(firstGood...)`. Their motion and `onGround` do evolve. A
  victim lifted by `/tp` (absolute: motion zeroed; the accepted teleport
  sets `onGround` false) therefore stays at y 65 while its motion becomes
  `(0 - 0.08) * 0.98F` after one tick, and the knockback keeps that
  vertical motion instead of the grounded `min(0.4, y / 2 + 0.4)`.
- A trident's water inertia (0.99F) equals its air drag, and
  `AbstractArrow.tick` applies the water inertia before the move (which
  uses the motion captured at tick start) and the air drag after it, so
  the flight is identical in still water. To keep players dry the water
  sits in a tunnel closed by glass and by `light` blocks: a light block
  accepts only source water (`SimpleWaterloggedBlock.canPlaceLiquid`), so
  flowing water cannot enter it, and its shape is empty for projectiles.
- Loyalty steers to the owner's eye on every tick and the pickup area
  follows the owner; position packets are applied before the next tick.
- A fully shield-blocked arrow (`damage <= 0` after blocking) neither
  marks the victim hurt nor deals the default knockback, and `hurtServer`
  returns false, so `AbstractArrow.doKnockback` (Punch) never runs.
- Splash potions select candidates with `getEntitiesOfClass(potionAabb
  .inflate(4, 2, 4))` on the entity's real box, but measure the distance to
  the box inflated by the projectile margin. A player whose body starts
  just beyond the query box gets nothing although its measured distance is
  < 4 (x 6.53 case); the `endsWithin(20)` cutoff is therefore unreachable
  along the throw line with margin 0.1.
- The splash potion's thrower is affected by its own splash (no owner
  exclusion): 658 poison ticks / 4 harming at 2 blocks.
- The direct-hit splash distance is 0 (the potion box at the hit point
  overlaps the target's inflated box): full strength.
- Lingering cloud: each application shrinks the radius by 0.5, so the
  thrower (2 blocks) is affected once and the target four times (10, 30,
  50, 70 ticks after the hit); the cloud is discarded at tick 70 when the
  fourth application drops the radius below 0.5, long before its 600-tick
  duration.
- Non-arrow projectiles ignore teams in `canHitEntity`: snowballs, eggs,
  pearls, hooks, wind charges and rockets all stop at an ally. Only damage
  with the owner as source entity (wind charge, firework explosion) is
  filtered by friendlyFire; the pearl's own 5 damage has no source entity.
- Projectile knockback on a player reaches the client only through
  `syncVelocity` at the next tick's `ServerEntity.sendChanges`, after the
  victim's own player tick ran `travelInAir` once. The first motion packet
  is the knockback after friction `0.6F * 0.91F` and gravity/drag
  (`punch_motion`), unlike melee, where `Player.attack` sends the motion
  immediately.

## Coverage

| Mechanic | Vanilla source | Tests | Boundaries / paths covered |
| --- | --- | --- | --- |
| Loyalty return | `ThrownTrident.tick/tryPickup/playerTouch`, `loyalty.json` | `edge_proj2_loyalty::loyalty_{one,two,three}_returns_on_ported_tick` | every level; ID_LOYALTY meta; return sound tick/volume/source/position; exact pickup tick, not earlier; slot and wear of the returned trident |
| Loyalty, moving owner | `ThrownTrident.tick` (owner eye every tick), `ServerGamePacketListenerImpl.handlePlayerPositionChange`, `Player.aiStep` | `edge_proj2_loyalty::loyalty_{one,three}_follows_retreating_owner` | owner steps (-0.3, 0, +0.3) per tick for 10 ticks from the first return tick; ported pickup tick (later than a standing owner's, asserted in test design), sound, removal, slot |
| Loyalty in water | `ThrownTrident.getWaterInertia` (0.99F = air drag), `AbstractArrow.tick`, `FlowingFluid.getFlow/spread`, `LightBlock` | `edge_proj2_loyalty::loyalty_{one,three}_returns_through_still_water` | sealed 2-block tunnel on the flight line (outbound and return); same ticks as dry air; every spread sample is in water on the return |
| No Loyalty | same | `edge_proj2_loyalty::trident_without_loyalty_stays` | negative: no sound, no pickup, not removed |
| Return owner unacceptable | `ThrownTrident.isAcceptibleReturnOwner`, `Entity.spawnAtLocation` | `edge_proj2_loyalty::loyalty_trident_drops_for_spectator_owner` | drop as item at hit point + 0.1, removal tick |
| Channeling | `channeling.json`, `WeatherCheck`, `Level.isThundering`, `SummonEntityEffect`, `PlaySoundEffect`, `LightningBolt.tick` | `edge_proj2_trident::channeling_{strikes_in_thunder_under_open_sky, does_not_strike_in_plain_rain, does_not_strike_in_clear_weather, does_not_strike_a_roofed_target}` | thunder + sky (positive), rain, clear, roof; bolt position; sound; lightning inside the window |
| Channeling thunder threshold | `ServerLevel.advanceWeatherCycle` (ramp +0.01F, THUNDER_LEVEL_CHANGE packet), `Level.isThundering/getThunderLevel` | `edge_proj2_trident::{channeling_not_on_ramp_step_94, channeling_waits_for_ramp_step_95}` | ramp step 94 (0.8836, no bolt) / 95 (0.9025, bolt); hit tick aligned on the observed ramp packet |
| Trident in damage window | `LivingEntity.hurtServer`, `ThrownTrident.onHitEntity` | `edge_proj2_trident::trident_{after_iron_sword_adds_the_difference,equal_to_netherite_sword_is_rejected,below_trident_melee_is_rejected}` | lower (difference), equal, higher melee |
| Trident vs shield | `applyItemBlocking`, `Items.SHIELD` | `edge_proj2_trident::front_shield_blocks_trident_with_exact_wear` | wear 9, sounds, reversal |
| Shake time | `AbstractArrow.onHitBlock/tick/playerTouch` | `edge_proj2_pickup::arrow_pickup_waits_exactly_seven_shake_ticks` | not on tick 9, exactly tick 10 |
| Pickup rules | `AbstractArrow.setOwner/tryPickup`, `ArrowItem.asProjectile`, `ProjectileUtil.getMobArrow` | `edge_proj2_pickup::{skeleton_arrow_cannot_be_picked_up, dispensed_arrow_can_be_picked_up}` | DISALLOWED in survival and creative; ALLOWED owner-less |
| Throwables vs modes | `Entity.canBeHitByProjectile`, `Player.isPickable/hurtServer` | `edge_proj2_modes::*` (10) | 5 projectiles x creative / spectator |
| Punch | `AbstractArrow.doKnockback`, `punch.json`, `LivingEntity.knockback/travelInAir`, `ServerEntity.sendChanges` | `edge_proj2_punch::{plain_arrow_knockback_after_one_travel_step, punch_one_arrow_knockback, punch_two_arrow_knockback}` | levels 0, 1, 2 |
| Punch on an airborne player | `LivingEntity.knockback` (`onGround ? ... : y`), `travelInAir` (airborne drag), `TeleportCommand`/`teleportSetPosition`, `ServerGamePacketListenerImpl.tickPlayer` | `edge_proj2_punch::{plain_arrow,punch_one,punch_two}_knockback_on_airborne_player` | levels 0, 1, 2; one airborne travel step before and after the hit |
| Punch vs raised shield | `LivingEntity.hurtServer` (fully blocked: no `markHurt`, no knockback, returns false), `AbstractArrow.onHitEntity` (`doKnockback` only on success) | `edge_proj2_punch::shield_blocks_punch_arrow_without_knockback` | negative: no SetEntityMotion to the victim, no DamageEvent, crit-bounded shield wear |
| Non-arrow friendly fire | `Projectile.canHitEntity`, `ServerPlayer.hurtServer/canHarmPlayer` | `edge_proj2_team::*_ally_*` (6) | each throwable with ff off; wind charge off/on |
| Crossbow rocket vs ally / creative | `FireworkRocketEntity` | `edge_proj2_team::crossbow_rocket_*` (3) | ff off, ff on (bounded damage), creative |
| Splash distance | `ThrownSplashPotion.onHitAsPotion` | `edge_proj2_potions::{splash_poison_duration_scales_with_box_distance, splash_poison_skips_player_outside_query_box, splash_harming_scales_damage_per_player}` | direct 900/6, thrower 658/4, 1.875 gap 478/3, query edge in (24) / out (0) |
| Lingering cloud | `ThrownLingeringPotion.onHitAsPotion`, `AreaEffectCloud.serverTick` | `edge_proj2_potions::{lingering_poison_cloud_timeline, lingering_harming_cloud_half_strength_every_twenty_ticks}` | wait 10, reapplication 20, radiusOnUse shrink, discard tick, scale 0.25 durations, instant effect at 0.5 |

## Defects

Repro: `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::<module>::<test> -- --nocapture` in an isolated copy. First failure only; later assertions of the same test are masked.

| ID | Class | Test(s) | Vanilla expectation (source) | Observed (SmolMC) |
| --- | --- | --- | --- | --- |
| CMB-edge_proj2-01 | MISSING (CMB-01) | `edge_proj2_loyalty::*` (9), `edge_proj2_trident::*` (10), `edge_proj2_modes::wind_charge_{cannot_hurt_creative_target, pasautomated non-author review session_target}`, `edge_proj2_team::wind_charge_{spares_ally_without_friendly_fire, hurts_ally_with_friendly_fire}` (23) | `trident`, `wind_charge` exist (`world/item/Items.java`) | `implementation cannot represent item trident x1` / `wind_charge x1` |
| CMB-edge_proj2-02 | MISSING (PRM-01) | `edge_proj2_pickup::{skeleton_arrow_cannot_be_picked_up, dispensed_arrow_can_be_picked_up}`, `edge_proj2_potions::*` (5), `edge_proj2_punch::{punch_one_arrow_knockback, punch_two_arrow_knockback, shield_blocks_punch_arrow_without_knockback, plain_arrow_knockback_on_airborne_player, punch_one_knockback_on_airborne_player, punch_two_knockback_on_airborne_player}`, `edge_proj2_team::{snowball,egg,ender_pearl,fishing_hook}_*_ally_without_friendly_fire`, `edge_proj2_team::crossbow_rocket_*` (3) (20) | `/summon`, `/give` with components, `/enchant`/`/item`, `/team`, `/tp` need operator (`PlayerList.op`) | `cannot grant operator status` |
| CMB-edge_proj2-03 | MISSING | `edge_proj2_modes::{snowball,egg,ender_pearl,fishing_hook}_pasautomated non-author review session_target` (4) | spectator game mode (`GameType.SPECTATOR`, `/gamemode spectator`) | fixture `set_game_mode: InvalidRequest` (spectator unsupported) |
| CMB-edge_proj2-04 | DISCREPANCY | `edge_proj2_modes::{snowball_breaks_on_creative_target, egg_breaks_on_creative_target}` | creative players are pickable: the projectile breaks with entity event 3 and is removed; `Player.hurtServer` returns false for `abilities.invulnerable`, so no DamageEvent (`Snowball/ThrownEgg.onHit`, `Entity.canBeHitByProjectile`) | no entity event 3 (same root as CMB-edge_proj-09); masked by it: the dump shows a DamageEvent and HurtAnimation for the creative target |
| CMB-edge_proj2-05 | DISCREPANCY | `edge_proj2_punch::plain_arrow_knockback_after_one_travel_step` | first SetEntityMotion after one victim travel step: (0.2184, 0.27518, ~0) (`LivingEntity.knockback` then `travelInAir`, sent by the next `ServerEntity.sendChanges`) | (0.39999, 0.36074, 0): the raw knockback, sent before the victim's travel step |
| CMB-edge_proj2-06 | DISCREPANCY | `edge_proj2_pickup::arrow_pickup_waits_exactly_seven_shake_ticks` | the full-draw arrow lodges in the x 8 wall on its 3rd tick (IN_GROUND, `AbstractArrow.onHitBlock`) | never reported in ground within 12 ticks (PRECONDITION; same root as CMB-edge_proj-06) |

## Open questions

- None on vanilla behaviour. Harness note: under stock contention the
  exact driver appears able to see a projectile hit one tick late without tripping
  the `INFRA:` guards (they check the sender's timing, not when the
  server handled the packet); see the run-1 note under Stock witness
  results. One correction to the brief: the request
  asked for `Pickup.DISALLOWED` on dispenser arrows; vanilla sets ALLOWED
  (`world/item/ArrowItem.java` `asProjectile`), so the test asserts the
  vanilla rule.

## Not yet covered (with reason)

- Channeling's lightning damage after the window: RNG. Later flashes are
  random (`LightningBolt.tick`: `flashes = random.nextInt(3) + 1`, each
  re-strike gated on `random.nextInt(10)`), so the tick of any strike after
  the 20-tick window is not bounded usefully.
- Splash `endsWithin(20)` cutoff: unreachable along the throw line (see
  traps); a target offset in z gives a distance that depends on the throw
  spread (RNG), so the cutoff side is not fixed for every seed.
- Lingering clouds against several bystanders: which bystander shrinks
  the radius first depends on the iteration order of
  `getEntitiesOfClass` over entity sections (an internal ordering with no
  protocol-visible definition); only order-independent layouts were used.
- Players standing in water (as opposed to the trident flying through
  it) are not used: only the trident's own fluid behaviour belongs to
  this slice, and the tunnel keeps both players dry.

## Stock witness results

53 witnesses (`VL_REFERENCE_ROOT=<repo> ... -- --ignored`): 46 in runs 1-2, the 7 gap-closing ones in run 3.

- Run 1 (2026-12-07, 43 witnesses, `--test-threads=2`, 585 s): 42 passed.
  `stock_loyalty_trident_drops_for_spectator_owner` failed: the trident's
  hit packets (DamageEvent, hit sound) arrived in the same per-tick bucket
  as, and after, the spectator flags that the next tick's `sendChanges`
  sends: consistent with the hit running one tick late under load
  (hypothesis). Rerun alone it passed
  (24 s), and it passed again in run 2; no expectation was changed (the
  assertion message now dumps every observed tick).
- Run 2 (2026-12-08, 46 witnesses, `--test-threads=2`, 589 s): 44 passed.
  `stock_shield_blocks_punch_arrow_without_knockback` panicked in test
  design: the point-blank damage port spans 6..7 over the spread, so the
  wear bound now uses the whole ported range (`1 + [6, 7 + 3 + 1]`); rerun
  alone: passed. `stock_channeling_not_on_ramp_step_94` failed in the
  shared `prepare` fixture (`PRECONDITION: defender tracked not reached
  within 10 ticks`, environmental, before any assertion of the test);
  rerun alone: passed (41 s).
- Run 3 (2026-12-08, the 7 gap-closing witnesses, `--test-threads=2`):
  6 passed; `stock_loyalty_three_follows_retreating_owner` tripped the
  `INFRA:` catch-up guard (boundaries 22 ms apart, environmental) and
  passed rerun alone (26 s).
- Net: every witness has passed on stock; none was weakened. The exact-
  tick witnesses (Loyalty, Channeling, shake time) are the slowest
  (20-40 s each); run them with `--test-threads=1` when a failure needs a
  rerun.
