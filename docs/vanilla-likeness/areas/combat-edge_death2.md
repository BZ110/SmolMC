# Combat edge cases, wave 2: death and respawn follow-ups

Module: `crates/sessions/src/vanilla_likeness/combat/edge_death2_*.rs`
Run: `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_death2`
(stock witnesses: `VL_REFERENCE_ROOT=<repo> ... -- --ignored --test-threads=2`).
Status of every test: **awaiting independent validation**. Builds on
`combat-edge_death.md` (wave 1) and reuses `edge_death_common`,
`edge_mobs_support::{dual!, summon, summon_configured, set_difficulty}`,
`pvp_support` (exact driver, `equip`), `formulas::{mth_atan2, mth_sin, mth_cos}`.

| File | Content |
| --- | --- |
| `edge_death2_support.rs` | `relocate`, `die_by_fall`, `respawn_view` (notice/Respawn/PlayerPosition), bit-faithful `look_at_yaw` (`RespawnPosAngle.calculateLookAtYaw`), `is_facing_angle` (`Direction.isFacingAngle`), `wrap_degrees`, SetPassengers decoder, shared-flags/item/orb readers, `set_xp`, `assert_healthy_except_dimension_chunks`, formula self-check |
| `edge_death2_falls.rs` | water fall location (alt branch), trapdoor-as-ladder, mob attacker/killer assist/finish(.item) |
| `edge_death2_respawn.rs` | bed stand-up/yaw, missing/obstructed bed, `/spawnpoint` angle and obstruction, overworld anchor explosion message+link, nether anchor charge use / forced / depleted, hardcore |
| `edge_death2_misc.rs` | spectator `/kill`, XP points within a level, death while riding, fire flag, effects while dead, open chest, charged creeper heads, oversized death message |
| `edge_death2_combat.rs` | combat Enter/End with zombie / armor stand / minecart sources, measured-gap stock witness for `second_hit_extends_combat_end` |

## STATUS (final, 2026-12-08)

- Done: all 39 scenarios + formula self-check, SmolMC run and **all 39 stock
  witnesses pass** (2 threads; `stock_second_hit_extends_combat_end_measured` alone).
- `stock_hardcore_respawn_switches_to_spectator` uses the `smolmc-flat-hardcore`
  profile (patch `combat-edge_death2-harness.patch`, now applied in main).
- Not covered (by decision): wither rose (mobcfg agent, per brief); beds exploding
  in the nether/end (not overworld-available, per brief). Nothing remains planned.

Stock iterations (each fixed in the TEST, never weakened):
- `stock_{zombie_damage_enters_combat_then_ends, minecart_damage_never_enters_combat}`
  read health right after `/damage`; vanilla sends SetHealth from the next
  `ServerPlayer.doTick`. Added `tick_bulk(2)` before the precondition (also in the
  armor-stand test).
- `stock_armor_stand_damage_enters_combat` (defender at 7.7 HP in `prepare`) and
  `stock_zombie_knocks_off_player_finishes_assist_item` ("defender tracked" in
  `prepare`): ENV (stale player data on a reused port, as noted in wave 1); both
  passed on rerun unchanged.
- `stock_anchor_respawn_uses_one_charge`: every vanilla assertion passed, then the
  harness client closed D's connection ("inbound work budget exceeded", 8 MiB/s
  reader limit in `smolmc_network::transport`). On the second nether visit the
  already-generated chunks are streamed at the harness's acknowledged 64
  chunks/tick. Fix: `slow_chunks` (one `ChunkBatchReceived(1.0)`, auto-ack off; vanilla
  `PlayerChunkSender` then sends at most 1 chunk/tick, 10 batches) plus
  `settle_chunks` pacing; applied also to the forced-anchor test. Harness request below.

## Coverage

| Mechanic | Vanilla source (`unz/net/minecraft/`) | Tests | Boundaries |
| --- | --- | --- | --- |
| Water fall location | `CombatTracker.getMostSignificantFall` (alt branch `altDamage > 5`), `FallLocation.getCurrentFallLocation` | `water_fall_damage_6_accident_water`, `water_fall_damage_5_plain_fall`, `water_largest_located_entry_assist`, `water_larger_fall_entry_wins` | 5 vs 6; largest located entry wins both ways |
| Trapdoor as ladder | `LivingEntity.onClimbable/trapdoorUsableAsLadder`, `FallLocation.blockToFallLocation` (#trapdoors → ladder) | `open_trapdoor_over_ladder_is_ladder`, `open_trapdoor_over_mismatched_ladder_generic`, `open_trapdoor_without_ladder_generic`, `closed_trapdoor_over_ladder_generic` | open/closed, facing match/mismatch, no ladder |
| Mob assist/finish | `CombatTracker.getFallMessage/getMessageForAssistedFall` | `zombie_knock_off_assist_item`, `zombie_finishes_fall_named_item`, `zombie_finishes_fall_unnamed_item`, `zombie_knocks_off_and_finishes_is_finish`, `zombie_knocks_off_player_finishes_assist_item` | named vs unnamed; attacker==killer → finish; item from attacker not killer |
| Bed respawn | `ServerPlayer.findRespawnAndUseSpawnBlock`, `AbstractBedBlock.findStandUpPosition`, `DismountHelper`, `RespawnPosAngle` | `bed_respawn_exact_stand_up_and_yaw`, `missing_bed_notice_before_respawn`, `missing_bed_clears_respawn_point`, `obstructed_bed_notice_and_world_spawn` | exact pos/yaw; notice BEFORE Respawn; config dropped |
| /spawnpoint | `SetSpawnCommand`, forced branch (y + 0.1) | `spawnpoint_forced_angle_wrap_pitch_clamp`, `spawnpoint_head_obstructed_not_valid` | yaw 200 → -160, pitch -100 → -90; head block obstructed |
| Respawn anchor | `RespawnAnchorBlock.useWithoutItem/explode/findStandUpPosition`, `PlayerList.respawn` deplete sound, `CombatTracker` INTENTIONAL_GAME_DESIGN style | `anchor_overworld_explodes_intentional_design`, `anchor_respawn_uses_one_charge`, `forced_spawnpoint_anchor_keeps_charge`, `depleted_anchor_spawn_not_valid` | click/hover link; 2 → 1; forced: no decrement but sound; 0 charges → missing |
| Hardcore | `ServerGamePacketListenerImpl.handleClientCommand`, `ServerPlayer.setGameMode` | `hardcore_respawn_switches_to_spectator` | Respawn survival then GameEvent(3,3.0), abilities 7 |
| Spectator death | `ServerPlayer.die` (`!isSpectator` loot), `restoreFrom` (`old.isSpectator()` keeps inventory/XP) | `spectator_kill_no_drops_keeps_inventory_xp` | |
| XP points | `Player.getBaseExperienceReward` | `xp_level_0_with_points_no_orbs`, `xp_level_14_with_points_still_98` | points ignored |
| Riding | `Entity.setRemoved` (KILLED → stopRiding), `LivingEntity.tickDeath` | `death_keeps_rider_until_corpse_removal` | not at death; by tick 24 |
| Fire / effects at death | `ServerPlayer.die` (`clearFire`, `setSharedFlagOnFire(false)`), `LivingEntity.remove/triggerOnDeathMobEffects` | `death_clears_fire_flag`, `effects_not_removed_while_dead` | no RemoveMobEffect through corpse removal |
| Open container | `Player.remove` → `doCloseContainer` (no packet), `ChestBlockEntity.stopOpen` | `open_chest_closed_silently_at_corpse_removal` | no ContainerClose; close sound at tick 20 |
| Charged creeper heads | `Creeper.killedEntity` (only via `LivingEntity.die`), `loot_table/charged_creeper/*` | `charged_creeper_kill_drops_no_player_head`, `charged_creeper_zombie_head_control` | negative + positive control |
| Oversized death message | `ServerPlayer.die` `exceptionallySend`, `PacketEncoder` skippable, `StringTag.write` `writeUTF` | `oversized_death_message_even_more_magic` | 70000-char marker name |
| Combat with mobs | `CombatTracker.recordDamage/shouldEnterCombat` | `zombie_damage_enters_combat_then_ends`, `armor_stand_damage_enters_combat`, `minecart_damage_never_enters_combat`, `zombie_one_hit_kill_enter_kill_end_zero` | living vs non-living source |
| Combat extension | `CombatTracker.recheckStatus` | `second_hit_extends_combat_end_measured` (+ stock) | End - gap in [301,320] |

Already covered by wave 1 and not duplicated: vines/twisting/weeping/cave
vines/scaffolding fall locations (with stock witnesses), keep_inventory +
vanishing (`vanishing_curse_kept_with_keep_inventory`), XP levels 0/1/3/14/15/30.

## Traps found while tracing

- `PlayerList.respawn` sends GameEvent(NO_RESPAWN_BLOCK_AVAILABLE) BEFORE the
  Respawn packet, and drops the respawn config, so only the first respawn notices.
- A forced spawnpoint (always from `/spawnpoint`) on an anchor does not consume
  charges but still gets the deplete sound (block-type check only).
- Forced non-block spawnpoints respawn at y + 0.1.
- Spectators keep inventory and XP on respawn (`restoreFrom`), and drop nothing.
- Death neither dismounts, nor removes effects, nor closes menus; corpse removal
  (tick 20) dismounts, clears effects silently and closes the menu without a packet.
- A fire-aspect killing blow re-ignites the corpse after `die` (post-attack effects),
  so the fire test kills with sourceless `/damage`.
- `ServerPlayer.die` never calls `killedEntity`: no charged-creeper head for players,
  independently of the loot tables.
- `message_too_long` is reached by any encode failure; the deterministic trigger is a
  component string > 65535 bytes (`writeUTF`). `FriendlyByteBuf.MAX_COMPONENT_STRING_LENGTH`
  (262144) is not used by the encoder. The SystemChat copy is skipped silently.
- Marker entities are never tracked (`clientTrackingRange(0)`), so a huge marker name
  reaches clients only through the death message.
- Second-hit stock witness: players are not frozen; the witness unfreezes the game at
  10 TPS and measures the gap from game times read at tick boundaries.

## Results on the authoring snapshot (copy `${VL_WORK_DIR:-/tmp/vl-work}/combat-death2`)

SmolMC: **40 tests (39 scenarios + self-check), 2 pass, 38 fail.** Pass:
`effects_not_removed_while_dead`, `edge_death2_formula_self_check`.
18 fail at the operator gate (PRM-01). Stock: **39 witnesses, 39 pass**.

## Defects

Repro: `scripts/vanilla_likeness/test.sh vanilla_likeness::combat::edge_death2_<file>::<test>`.

| ID | Class | Test(s) | Vanilla expectation (source) | Observed SmolMC |
| --- | --- | --- | --- | --- |
| CMB-edge_death2-01 | MISSING | 18 op-gated tests (water ×4, spawnpoint ×2, nether anchor ×3, spectator, XP ×2, fire, creeper ×2, oversized message, zombie combat ×2) | gamemaster commands | PRM-01 operator gate |
| CMB-edge_death2-02 | MISSING | zombie assist/finish ×5, riding | `/summon` with NBT (equipment, NoAI), minecart | `summon_configured` panics; `spawn_mob` rejects minecart/armor_stand (`armor_stand_damage_enters_combat`, `minecart_damage_never_enters_combat`) |
| CMB-edge_death2-03 | POLICY | 4 trapdoor tests | `death.fell.accident.{ladder,generic}` | "You were defeated in the arena." (same as CMB-edge_death-02) |
| CMB-edge_death2-04 | DISCREPANCY | 4 bed tests (precondition) | `ServerPlayer.SPAWN_SET_MESSAGE` = translatable `block.minecraft.set_spawn` | literal "[System] Respawn point set." |
| CMB-edge_death2-05 | DISCREPANCY | `open_chest_closed_silently_at_corpse_removal` | no ContainerClose at death (`ServerPlayer.die`, `Player.remove`) | ContainerClose(window 1) sent to the dead player |
| CMB-edge_death2-06 | MISSING | `second_hit_extends_combat_end_measured` | PlayerCombatEnter/End | none (same as CMB-edge_death-03) |
| CMB-edge_death2-07 | MISSING | `anchor_overworld_explodes_intentional_design` | respawn anchor block | `fixture_block` cannot represent respawn_anchor |
| CMB-edge_death2-08 | MISSING | `hardcore_respawn_switches_to_spectator` | `hardcore=true` server | no hardcore setting in `harness::Spec` |
| CMB-edge_death2-09 | MISSING | `oversized_death_message_even_more_magic` (+ stock witness) | 70000-byte `CustomName` marker killed by `/damage ... mob_attack by` it: oversized `death.attack.mob` encode throws, `PacketSendListener.exceptionallySend` fallback (`ServerPlayer.die`, ServerPlayer.java:1001-1010) sends `death.attack.even_more_magic` (en_us.json:3438) + hover `death.attack.message_too_long[<yellow 256-char literal>]` (en_us.json:3477); vanilla frame cap 2^21-1 (netty `Varint21FrameDecoder` via `Connection.java:517`) accepts the ~70 KB summon packet | four production blockers, in order: (A) inbound frame cap 64 KiB (`CONTROL_LIMIT`, transport.rs:21; checked pre- AND post-decompression) rejects the client-command summon and disconnects; (B) `Service::run_console` caps commands at 32,500 chars (lib.rs:1793) — the console setup path is rejected too (current first failure: `MISSING FUNCTIONALITY` at `Server::console`); (C) `/damage ... by <marker>` needs a non-`MobKind` damage source (`selector_mob`, combat.rs:29; `MobKind::from_name` mobs.rs:246 has no marker); (D) no encode-fail death-message fallback anywhere in production (no `even_more_magic`/`message_too_long`). Repro: `test.sh vanilla_likeness::combat::edge_death2_misc::oversized_death_message_even_more_magic` |

## Open questions

- None on vanilla semantics: every expectation is confirmed by its stock witness.
- No existing test was found to be wrong.
- SmolMC terrain fixtures are limited to x,z in [-32, 32) (`generator.rs`
  `generate_world` bounds) and cannot create block entities (`edit_terrain:
  FeatureDisabled` for chests); the chest test places the chest with the item.

## Harness issues and requests

- **t38d (2026-12-22, remediation, base 7caa5c4):** `oversized_death_message_even_more_magic`
  root-caused (CMB-edge_death2-09). The old client-command summon precondition
  failed opaquely: the ~70 KB `ServerboundChatCommand` frame exceeds the
  transport inbound cap (`CONTROL_LIMIT` 64 KiB, transport.rs:21), the frame is
  rejected (`frame exceeds phase budget`, also checked post-decompression) and
  the client is disconnected — visible in the s95 log as
  `closed: Some("read: unexpected end of file")` with no feedback. The test now
  sets the precondition through `Server::console` (symmetric with stock, where
  `op_command` already runs the console), which fails with a precise
  `MISSING FUNCTIONALITY` panic at `Service::run_console`'s 32,500-char cap
  (lib.rs:1793) until production lifts it. All end-to-end assertions unchanged;
  the row stays a valid red until CMB-edge_death2-09 A–D are fixed. Vanilla
  citations: frame cap 2^21-1 (netty `Varint21FrameDecoder` via
  `Connection.java:517`); fallback `ServerPlayer.die` ServerPlayer.java:1001;
  lang keys en_us.json:3438/3477. No harness file was changed.
- `smolmc-flat-hardcore` reference profile (patch: `combat-edge_death2-harness.patch`; applied in main).
- The harness client's inbound work budget (8 MiB/s, `Connection::new(..., ByteBudget)`)
  is too small for vanilla's chunk stream at the auto-acknowledged 64 chunks/tick;
  tests that revisit a generated dimension must pace (`slow_chunks`). Request: a
  larger budget or slower auto-ack for stock clients.
- Chunk decoder uses the overworld section count for every dimension; nether
  chunks become decode errors. Nether tests use `assert_healthy_except_dimension_chunks`
  (tolerates only LevelChunkWithLight decode errors). Request: dimension-aware sections.
