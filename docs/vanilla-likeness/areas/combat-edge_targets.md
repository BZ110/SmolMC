# Combat edge cases: non-player / special targets and mounted combat (`edge_targets`)

Module: `crates/sessions/src/vanilla_likeness/combat/edge_targets_*.rs`
Run (SmolMC): `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_targets_`
Run (stock witnesses): `VL_REFERENCE_ROOT=<repo> scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_targets_ -- --ignored --test-threads=2`
Status of every test: **awaiting independent validation**.

Every scenario is one `async fn(&Backend, ...)`; `edge_melee_support::dual_cases!`
generates a SmolMC test `edge_targets_<file>::<case>` and a stock witness
`edge_targets_<file>::stock::<case>` with the same body. Targets SmolMC cannot
spawn are created with vanilla `/summon` (`SummonCommand.createEntity`, no
`finalizeSpawn`) through the operator gate (`pvp_support::op_command`):
stock console on stock, `grant_operator` on SmolMC.

| File | Content | SmolMC tests |
| --- | --- | --- |
| `edge_targets_support.rs` | `solo` arena, `summon`, `mode`, `hit`, decoders (drops via `ItemEntity.DATA_ITEM`, entity data by index, particles, SetPassengers, Animate, `CRIT_ANIM` = `ClientboundAnimatePacket.CRITICAL_HIT` = 1), `look_angle` port, UUID int-array | 1 unit test |
| `edge_targets_stands.rs` | Armor stands: wobble/break window 1/5/6, creative, invisible/marker/invulnerable/adventure, sword wear + sweep, crit, arrow, explosion, soul fire (exact per-tick health) | 15 |
| `edge_targets_vehicles.rs` | Boats and minecarts: ×10 damage + decay, 40/50 boundary, accumulation, creative discard, invulnerable, no crit, sprint push; riders: passenger knockback (x, y, z), own vehicle, isPassenger crit disqualifier, sweep from a moving / resting minecart and one tick after mounting | 20 |
| `edge_targets_hanging.rs` | Item frames, glow item frames (item first, frame second), creative, fixed, invulnerable, paintings, leash knots | 12 |
| `edge_targets_special.rs` | End crystal explosion, deflectable vs non-deflectable hurting projectiles, wind charge 5-tick deflection grace (4 vs 5 own ticks), shulker bullet, display entities, marker by id, interaction attack record, ender dragon parts, lightning strike radius | 23 |

Totals: **70 SmolMC scenario tests (+1 arithmetic unit test), 70 stock witnesses.**

## STATUS (final, 2026-12-08)

- Authoring complete: 70 scenarios (15 stands, 20 vehicles, 12 hanging,
  23 special) + 1 unit test; the combat shard compiles in the copy with no
  warnings in `edge_targets_*`.
- SmolMC: 1 pass (unit test), 70 fail: 69 at the operator gate (PRM-01,
  MISSING) and `fire_burns_stand_without_item` at the `soul_sand` block
  fixture (MISSING) before any vanilla assertion.
- Stock: **70/70 witnesses pass** (66 in the full `--test-threads=2` run;
  the other 4 failed there only on environment and pass alone, see
  "Stock witness results").
- Resumed-run fixes (all re-derived from `unz/`, none weakened):
  - `punch_deflects_wind_charge_along_look` was wrong: `WindCharge.noDeflectTicks`
    (5, decremented per own tick) refuses deflection of a fresh charge.
    Replaced by the boundary pair `wind_charge_after_4_ticks_not_deflected` /
    `wind_charge_after_5_ticks_deflected_along_look`.
  - `falling_hit_crits_armor_stand` asserted Animate action 4; 26.3's
    `ClientboundAnimatePacket.CRITICAL_HIT` is 1 (`CRIT_ANIM`). The two
    "no crit animation" checks in vehicles used 4 too (vacuous); fixed, and
    the passenger-crit control now also asserts the crit animation.
  - `fire_burns_stand_without_item`: the step set {0.15, 4.0, 4.15} was
    wrong in principle (on_fire hits every tick because `fireIgnite`
    re-raises fire ticks to 160); now asserts the exact f32 per-tick health
    sequence 19.85, 15.7, 11.55, 7.4, 3.25 and the break.
  - `adventure_attacker_nodamage` passes alone and in the full run; the
    earlier failure was environmental (no panic text was captured).
- Remaining planned cases closed: rider knockback y (exact, passenger is
  airborne: `Player.tick`) and sweep while riding a moving minecart (three
  rows).

## Traps found while tracing (each changes an expected value)

- Hanging entities (`BlockAttachedEntity.skipAttackInteraction`) process a
  player's hit inside the skip check (`hurtOrSimulate(playerAttack, 0)`)
  and return true, so `Player.attack` does nothing more: **no attack sound
  at all**, no ticker reset. Only a refused hit (fixed frame, invulnerable)
  falls through to `Player.attack` and plays NODAMAGE.
- `ArmorStand.lastHit` is compared with the level game time, which does not
  advance under `tick freeze`; timed stand rows unfreeze stock.
- An armor stand is a `LivingEntity`: crits apply (Animate 4) and swords
  wear on it, although it never takes LivingEntity damage. Boats, minecarts
  and dragon parts are not: no crit (boat damage stays 10, not 15), but a
  dragon part still wears the weapon (`itemAttackInteraction` uses the
  parent).
- Vehicle damage is sent by `sendChanges` before the vehicle's own tick
  (`ServerLevel.tick`: chunk source before entity list), so the first value
  on the wire is the undecayed `damage × 10`.
- Mounting by interaction resets the attack ticker
  (`handleInteract` → `swingAndResetAttackStrength`) and a passenger's fall
  distance is reset by every `rideTick`, so the `isPassenger()` crit
  disqualifier is only observable with a forced console `/ride` executed at
  the end of the tick right before the attack (console inputs run after the
  player ticks, `DedicatedServer.tickConnection`).
- A NoAI ender dragon never calls `tickPart`: its parts stay at the world
  origin where they were constructed, so they are attacked there (part ids
  are dragon id + 1..8, `ServerLevel.getNextEntityId` sequential).
- A lightning strike does not ignite a server player: players not on fire
  are reset to `-getFireImmuneTicks()` = −20 fire ticks every tick
  (`Entity.applyEffectsFromBlocks`), and `thunderHit` only ignites when +1
  makes it exactly 0.
- `/summon` of a block-attached entity sets its block position through
  `BlockAttachedEntity.setPos` (`snapTo`), so no `block_pos` NBT is needed.
- Redirectable projectiles (`#redirectable_projectile`: fireball,
  wind_charge, breeze_wind_charge) are deflected **before** the damage
  branch and play NODAMAGE too; the distinguishing signal is the motion
  packet with the attacker's look angle.
- `WindCharge.noDeflectTicks` starts at 5 for every instance (not saved, so
  `/summon` gets a fresh 5) and `WindCharge.deflect` refuses while it is
  > 0: a wind charge younger than 5 own ticks falls through to the damage
  branch (`hurtServer` false → NODAMAGE, no motion). `breeze_wind_charge`
  has no such counter. Under stock `tick freeze` only stepped ticks run it.
- `ClientboundAnimatePacket.CRITICAL_HIT` is **1** in 26.3 (WAKE_UP 0,
  MAGIC_CRITICAL_HIT 2; `ServerPlayer.crit`). Asserting action 4 makes a
  crit-animation check vacuous.
- `Player.tick` sets `onGround = false` for every passenger
  (`isSpectator() || isPassenger()`), and `Entity.move` with a zero delta
  never recomputes it for a (client-authoritative) server player. A rider
  is therefore airborne for knockback (y = old y = −0.0784…) and never
  sweeps — except in the packet gap right after a forced console `/ride`
  (which runs after the player tick), when it still has the `onGround`
  it had standing.
- A passenger's sweep speed is the vehicle's known movement
  (`ServerPlayer.getKnownMovement`: vehicle not controlled by it); a
  minecart has no controlling passenger, so that is its delta movement.
- A stand in fire takes `on_fire` 4.0 **every** tick, not every 20: each
  tick `fireIgnite` re-raises its fire ticks to 160 (`igniteForTicks`) and
  `Entity.baseTick` sees 160 % 20 == 0 first. Per tick 4.0 + 0.15 (first
  tick only 0.15: a summoned stand starts at 0 fire ticks).

## Coverage

| Mechanic | Vanilla source (`unz/net/minecraft/...`) | Tests | Boundaries / paths covered |
| --- | --- | --- | --- |
| Armor stand break window | `world/entity/decoration/ArmorStand.java` `hurtServer`, `handleEntityEvent`, `showBreakingParticles`, `brokenByPlayer`, `brokenByAnything` | `stands::first_punch_*`, `second_punch_{1,5,6}_*` | event 32 only on the first hit; second hit 1 / 5 ticks (break, item, particles ×10, break sound) vs 6 ticks (second wobble); weak vs strong second hit |
| Armor stand refusals | same, `Entity.isInvulnerableToBase`, `GameType` (`mayBuild`) | `stands::{invisible,marker,invulnerable}_stand_*`, `adventure_attacker_nodamage` | NODAMAGE for invisible, marker, invulnerable (survival), adventure |
| Armor stand creative | same (`isCreativePlayer`) | `stands::creative_punch_*` | instant break without item, also through `Invulnerable` |
| Armor stand as LivingEntity | `Player.attack` (`canCriticalAttack`, `itemAttackInteraction`, `isSweepAttack`) | `stands::sword_wobble_*`, `falling_hit_crits_armor_stand` | sword wear 1 + sweep sound; crit sound + Animate CRITICAL_HIT (1) |
| Armor stand non-player sources | `#always_kills_armor_stands`, `#is_explosion`, `#ignites_armor_stands`, `#burns_armor_stands`, `BaseFireBlock.entityInside` | `stands::arrow_breaks_*`, `explosion_breaks_*`, `fire_burns_*` | arrow: immediate break with item; TNT: break without item; soul fire: exact f32 health per tick 19.85, 15.7, 11.55, 7.4, 3.25, break at the sixth tick without item |
| Vehicle damage | `world/entity/vehicle/VehicleEntity.java` `hurtServer`, `destroy`; `AbstractBoat.tick`, `AbstractMinecart.tick` | `vehicles::{boat,minecart}_*` | fist 10 then decay 9, 8; 40.0 kept (wooden sword) vs 50.0 destroyed (stone sword) with drop item; boat and minecart |
| Vehicle accumulation | same | `vehicles::boat_damage_decays_and_accumulates` | 10, 9, 8, 7, 6, 15, 14, 13; hurt time restarts; hurt dir −1 → 1 |
| Vehicle creative / invulnerable | same, `Entity.isInvulnerableToBase` | `vehicles::creative_discards_*`, `invulnerable_boat_*` | creative discard (no item) also when invulnerable; survival NODAMAGE, no data |
| Non-living target effects | `Player.attack`, `causeExtraKnockback` (`Entity.push`) | `vehicles::falling_hit_on_boat_*`, `sprint_hit_pushes_boat` | no crit on a boat; sprint push (0.5·dir, 0.1) on the resting boat |
| Passengers | `ServerPlayer.startRiding`/`removeVehicle`, `LivingEntity.knockback`, `Entity.rideTick`, `RideCommand` | `vehicles::boat_rider_*`, `punching_own_boat_*`, `breaking_own_boat_*`, `passenger_falling_hit_*`, `falling_hit_without_ride_*` | rider knockback exact (0.4, −0.0784…, 0) (passenger airborne), still mounted; own vehicle damaged / destroyed (SetPassengers(boat, [])); `isPassenger()` blocks the crit (control crits, Animate CRITICAL_HIT) |
| Sweep while riding | `Player.isSweepAttack`, `ServerPlayer.getKnownMovement`, `Player.tick` (passenger `onGround`), `AbstractMinecart.comeOffTrack` | `vehicles::sword_from_moving_minecart_*`, `sword_right_after_mounting_*`, `sword_one_tick_after_mounting_*` | gap right after a forced mount: moving cart (≈0.38/tick) no sweep vs resting cart sweep; one player tick later: no sweep |
| Item frames | `world/entity/decoration/ItemFrame.java` `hurtServer`, `dropItem`; `GlowItemFrame.java`; `BlockAttachedEntity.skipAttackInteraction` | `hanging::*item_frame*` | item first (frame kept, DATA_ITEM empty, remove-item sound), empty frame breaks with frame item; creative: no drops; fixed: survival NODAMAGE / creative removal without drops; invulnerable NODAMAGE; glow variant sounds and item |
| Paintings / leash knots | `painting/Painting.java` `dropItem`, `LeashFenceKnotEntity.dropItem` | `hanging::painting_*`, `creative_breaks_painting_*`, `leash_knot_*` | painting item (survival) / none (creative); knot: lead untied sound, no item |
| End crystal | `boss/enderdragon/EndCrystal.java` `hurtServer`, `ServerExplosion.hurtEntities`, `ExplosionDamageCalculator`, `DamageSources.explosion` | `special::end_crystal_*`, `invulnerable_end_crystal_*` | explosion power 6 at the crystal, player_explosion (cause A, direct crystal), A at 2.75 on EASY, exact knockback; invulnerable: NODAMAGE, no explosion |
| Hurting projectiles | `Player.deflectProjectile`, `ProjectileDeflection.AIM_DEFLECT`, `windcharge/WindCharge.java` `deflect`/`tick`, `AbstractHurtingProjectile.hurtServer`, `ShulkerBullet.hurtServer` | `special::punch_deflects_*`, `wind_charge_after_*`, `*_not_deflected_*`, `punch_destroys_shulker_bullet` | fireball / breeze_wind_charge deflected along the look angle; wind_charge refused after 4 own ticks, deflected after 5 (`WindCharge.noDeflectTicks`); small_fireball / dragon_fireball / wither_skull NODAMAGE, no motion; shulker bullet destroyed (sound, CRIT ×15) |
| Display / marker / interaction | `Display.hurtServer`, `Marker.hurtServer`, `Marker.getAddEntityPacket`, `Interaction.skipAttackInteraction` | `special::*_display_nodamage`, `unsent_marker_id_nodamage`, `interaction_records_attacker_uuid` | NODAMAGE for three display types and a never-sent marker; `attack.player` recorded |
| Ender dragon parts | `EnderDragon.hurt(part, ...)`, `aiStep` (NoAI), `EnderDragonPart.hurtServer`, `ServerLevel.getEntityOrPart` | `special::dragon_*` | head / neck full, body / wing `d/4 + min(d, 1)`; sword on body 2.75 + wear 1 |
| Lightning | `LightningBolt.tick`, `Entity.thunderHit`, `damage_type/lightning_bolt.json` | `special::lightning_*` | box edge x±3: 3.25 hit / 3.35 miss; 5 unscaled, type lightning_bolt; no ignition |

## Stock witness results

Full run (`VL_REFERENCE_ROOT=<repo> ... edge_targets_ -- --ignored --test-threads=2`,
591 s): 66 pass, 4 fail; each of the 4 passes alone (`--test-threads=1`):

| Witness | Failure in the 2-thread run | Alone |
| --- | --- | --- |
| `stands::second_punch_6_ticks_later_wobbles_again` | `INFRA: stock tick boundaries 22 ms apart (catch-up tick)` | pass |
| `hanging::empty_item_frame_breaks_with_item` | shared `arena` PRECONDITION: PvpDefender at 14.26 before the scenario started | pass |
| `stands::second_punch_1_tick_later_breaks` | shared `arena` PRECONDITION: PvpDefender at 16.4 before the scenario started | pass |
| `special::punch_deflects_fireball_along_look` | "fireball survives the deflection" (fireball removed within the 3 stepped ticks) | pass (also passed in the previous checkpoint run) |

Every other witness (66) passed in the full run, including all new and
re-derived rows (wind-charge pair, stand crit, soul fire, rider
knockback, the three minecart sweep rows).

## Defects (SmolMC, first failure per test)

Repro: `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::<test> -- --nocapture`.

| ID | Class | Test(s) | Vanilla expectation (source) | Observed | Repro filter |
| --- | --- | --- | --- | --- | --- |
| PRM-01 (extended) | MISSING | 69 `edge_targets_*` scenario tests | `/summon`, `/ride`, `/data` need operator permission (`SummonCommand`, `RideCommand`, `DataCommands`, gamemaster level) | `MISSING FUNCTIONALITY: cannot grant operator status to PvpAttacker` at the first `summon` | `edge_targets_stands::first_punch_wobbles_with_event_32` |
| CMB-edge_targets-01 | MISSING | `stands::fire_burns_stand_without_item` | soul fire on soul sand (`SoulFireBlock`, `#soul_fire_base_blocks`) as the burning fixture | `MISSING FUNCTIONALITY: implementation cannot represent block soul_sand` (fixture, before the operator gate) | `edge_targets_stands::fire_burns_stand_without_item` |
| CMB-edge_targets-02 | MISSING | `interaction_records_attacker_uuid` | `Interaction.skipAttackInteraction` records `attack = PlayerAction(uuid, gameTime)` (`Interaction.java:102-113`, saved `attack:{player:[I;..],timestamp:..}` :67/:181-186); `/data get entity @e[type=minecraft:interaction,limit=1] attack.player` prints it via `commands.data.entity.query` (`EntityDataAccessor.java:78`, `NbtPredicate.getEntityTagToCompare` for ANY entity :66-69) | the attack IS recorded (`s.attack = Some((uuid, 0))`, replication/combat.rs:8219-8236 — but timestamp `0`, not `getGameTime()`: minor DISCREPANCY), yet the query path is player-only: `select()` iterates `ops.online()` (handlers.rs:65-70) and `/data get entity` builds `player_tag` only (data.rs:1271-1278) → red `argument.entity.notfound.entity` (s95 log). Test correctly sourced; stays a valid red. | `edge_targets_special::interaction_records_attacker_uuid` |
| CMB-edge_targets-03 | ENV (flake, root-caused t38d) | `unsent_marker_id_nodamage` | ids contiguous within a quiet level (`ServerLevel.getNextEntityId`, ServerLevel.java:284: global counter + per-level `hasEntityWithId` scan) | SmolMC allocates sim ids from a process-global counter (`NEXT_SIM`, replication/entities.rs:18) shared by all tests in the libtest process; a parallel test's allocation inside the (i1, i2) window breaks strict adjacency (s95: i2 = i1+3). Green standalone (10/10 pre-fix per combat-edge_advancements_mobvictim.md). Test hardened with a bounded contamination retry (same arena, re-summon triple, ≤6 attempts; adjacency stays the exact loop-exit condition; exhaustion panics with the root cause); all behavioral assertions unchanged. Production observation (not required for parity): per-world id isolation would remove this flake class. | `edge_targets_special::unsent_marker_id_nodamage` |

## Open questions

- Two shared-`arena` preconditions (PvpDefender below 20 before the
  scenario starts) and one fireball removal occurred only under the
  2-thread stock run (other agents' stock servers running too) and never
  alone. Not attributable to this slice's expectations; worth watching if
  they recur in other slices.
- No existing test was found to be wrong.

## Not yet covered (with reason)

- Armor stand `BYPASSES_INVULNERABILITY` (`/kill`) path: not an attack.
- Attacking a stuck trident / spectral arrow (`AbstractArrow.isAttackable`):
  same branch as the stuck arrow covered by `edge_melee_validation`.
- The exact minecart speed after its one off-rail step tick is not
  asserted (only the side of the sweep threshold matters, 0.38 vs 0).

## Negative / mutation validation evidence

Every SmolMC run fails at the operator gate (or the soul sand fixture), so
no SmolMC value reached the assertions. The stock witnesses run the identical bodies; pairs with
opposite outcomes on stock (second stand hit at 5 vs 6 ticks; wooden 40 vs
stone 50; lightning at 3.25 vs 3.35; passenger vs control crit; deflected
vs non-deflected projectiles; wind charge after 4 vs 5 own ticks; moving vs
resting minecart and 1 vs 2 ticks after mounting; survival vs
creative/fixed frames) show the assertions discriminate.

## Harness notes

- No shared harness file was changed.
