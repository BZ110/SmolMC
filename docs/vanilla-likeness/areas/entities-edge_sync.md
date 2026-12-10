# Entities edge cases: entity replication wire format (`edge_sync`)

Module: `crates/sessions/src/vanilla_likeness/entities/edge_sync_*.rs`
(`edge_sync_support.rs`, `edge_sync_add.rs`, `edge_sync_meta.rs`,
`edge_sync_types.rs`, `edge_sync_events.rs`)
Run: `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_sync -- --test-threads=4`
Stock witnesses: `VL_REFERENCE_ROOT=<repo> ... vanilla_likeness::entities::edge_sync -- --ignored --test-threads=2`
Status of every test: **awaiting independent validation**.

Every scenario is written once and runs on both backends through
`sync_cases!`: the SmolMC test `<file>::<name>` and the stock witness
`<file>::stock::<name>` run the same code and assertions. Inputs are chat
commands from an operator player (`/summon` with NBT, `/data merge entity`,
`/effect`, `/item replace`, `/tp`, `/ride`, `/kill`) plus interact packets,
so both servers take the same command path. The stock server is frozen
(`tick freeze`) after the operator joins; entities tick only when a scenario
steps. All paths below are relative to `unz/net/minecraft/`.

## Coverage

| Mechanic | Vanilla source | Test (`entities::edge_sync_*`) | Boundaries / variants |
| --- | --- | --- | --- |
| AddEntity `data` for falling blocks | `FallingBlockEntity.getAddEntityPacket`, `readAdditionalSaveData`, `BlockState.CODEC` | `add::falling_block_add_entity_data_is_block_state_id` | property state (oak_log axis=x), missing BlockState (sand default), bare-id form (red_sand) |
| AddEntity for hanging entities | `ItemFrame.getAddEntityPacket`/`setDirection`, `Painting.getAddEntityPacket`, `BlockAttachedEntity.setPos` | `add::item_frame_add_entity_data_is_3d_facing_with_block_position`, `add::painting_add_entity_facing_and_variant_metadata_skip_defaults` | all 6 facings (3D data, block position, packed pitch/yaw, head 0), glow item frame; painting variant index 1 vs default index 0, north vs default south |
| Projectile owner | `Projectile.getAddEntityPacket`, `EntityReference.read("Owner")` | `add::projectile_add_entity_data_is_owner_id_or_zero` | arrow and snowball, with and without Owner |
| Velocity quantisation | `network/LpVec3.java`, `Entity.load` Motion clamp | `add::add_entity_velocity_uses_lp_vec3_quantisation_and_load_clamp` | scales 1, 3, partial 5 and 10 (continuation VarInt), 10.0 kept vs 10.000001 zeroed, 3.0e-5 zero vs 3.1e-5 non-zero |
| Rotation and head yaw | `Entity.load` (head copies yaw before `setRot`, pitch clamp), `Mth.packDegrees` | `add::add_entity_rotation_and_head_yaw_use_floor_packing` | negative floor (-10 → -8), 190 → -121, 370/100 → 7/64, non-living head 0 |
| Pairing metadata default skipping | `SynchedEntityData.getNonDefaultValues`, `ServerEntity` constructor/`sendPairingData` | `meta::pairing_metadata_contains_only_non_default_values` | pig, tnt with no metadata at all, tnt fuse 40, invisible armor stand |
| Base `Entity` accessors from NBT | `Entity.load` | `meta::summon_nbt_base_fields_pair_in_index_order` | glowing bit, name, name visible, silent, no gravity, ticks frozen, id order |
| On-fire flag and frost decay | `Entity.baseTick`, `LivingEntity.aiStep` "freezing" | `meta::fire_flag_follows_remaining_fire_and_frost_decays_by_two` | Fire 3 (on at tick 1, off at tick 3) vs Fire 1 (never on); TicksFrozen 5 → 3, 1, 0, then nothing |
| `/data merge entity` deltas | `DataCommands.mergeData`, `EntityDataAccessor.setData`, `SynchedEntityData.packDirty` | `meta::data_merge_entity_sends_only_changed_values` | single field, three fields in one packet, unchanged merge (failure, no packet), mixed changed/unchanged |
| Glowing / invisibility via `/effect` | `LivingEntity.tickEffects`/`updateInvisibilityStatus`/`updateGlowingStatus`/`areAllEffectsAmbient`, `MobEffect` particle factory | `meta::effect_glowing_and_invisibility_set_mob_flags_on_effect_tick`, `meta::effect_glowing_on_player_reaches_self_and_watcher` | hidden vs visible particles, ambience index 11, clearing each effect, player self + watcher |
| Per-type accessors | `AgeableMob`, `Zombie`, `Cow`/`Pig`/`Chicken` variants, `Sheep`, `Creeper` | `types::per_type_accessors_pair_only_non_default_values` | Age -1/0/1, IsBaby, variant vs default temperate, sheep colour 0/14/15 x sheared, powered, ignited |
| Swell dir and colour change | `Creeper.tick`, `Sheep.setColor` | `types::creeper_swell_dir_and_sheep_colour_merge_send_single_values` | swell dir -1 → 1 on first tick; colour change keeps the sheared bit |
| SetEquipment order and change detection | `ServerEntity.sendPairingData`, `ClientboundSetEquipmentPacket`, `LivingEntity.collectEquipmentChanges` | `types::pairing_equipment_is_slot_ordered_and_resent_on_first_tick`, `types::mob_equipment_changes_batch_per_tick_in_slot_order` | NBT order vs slot order, empty slots omitted, first-tick resend, two commands in one tick, unchanged tick, removal, saddle slot 7 |
| UpdateAttributes for mobs | `Zombie.setBaby`, `MobEffects.SPEED`/`SLOWNESS`, `AttributeMap.onAttributeModified`, `ArmorMaterial.createAttributes` | `types::baby_and_effect_speed_modifiers_sync_through_update_attributes`, `types::pairing_equipment_is_slot_ordered_and_resent_on_first_tick` | baby vs adult pairing, amplifier scaling, modifier insertion order, removal, armour modifiers |
| Move packet selection, RotateHead | `TeleportCommand.performTeleport`, `Entity.teleportSetPosition`, `ServerEntity.createMovePacket` | `events::teleported_mob_uses_pos_delta_or_position_sync_never_teleport_packet`, `events::teleport_rotation_sends_rotation_then_rotate_head` | first tp of a NoAI mob (sync), +1 block (Pos), +9 blocks (sync), rotation only (Rot + RotateHead), never TeleportEntity |
| Death and removal events | `KillCommand`, `LivingEntity.hurtServer`/`die`, `ChunkMap.removeEntity` | `events::kill_sends_damage_event_death_event_and_dying_metadata` | living (DamageEvent generic_kill, EntityEvent 3, DYING pose + health 0) vs non-living (RemoveEntities only) |
| Taming events | `Wolf.mobInteract`/`tryToTame` | `events::taming_sends_one_smoke_or_heart_event_per_bone` | smoke 6 per failed bone, hearts 7 once, none after taming |
| SetPassengers | `ServerEntity.sendPairingData`/`sendChanges`, `RideCommand` | `events::summon_passengers_and_ride_command_sync_set_passengers` | summon with Passengers, dismount, mount |
| SetEntityLink (lead) | `Entity.interact`, `Leashable.setLeashedTo`/`dropLeash` | `events::lead_attach_and_release_send_entity_link` | attach to a player, release, dropped lead |

Support anchors: `edge_sync_support::tests::edge_sync_support_anchor_values`
checks the `packDegrees` and `LpVec3` ports against hand-derived values.

## Defects

Repro: `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_sync_<file>::<test>`.
The class is the first failure class; later assertions of a test are reached
only once that is fixed.

| ID | Class | Tests | Vanilla expectation (source) | Observed on SmolMC |
| --- | --- | --- | --- | --- |
| ENT-edge_sync-01 | MISSING | `add::falling_block_*`, `add::item_frame_*`, `add::painting_*`, `events::taming_*` (wolf), `types::per_type_*` (chicken row first) | `/summon` creates falling_block, item_frame, glow_item_frame, painting, wolf, chicken (`SummonCommand.createEntity`) | `commands.summon.failed` |
| ENT-edge_sync-02 | MISSING | `meta::data_merge_*`, `meta::effect_glowing_and_invisibility_*`, `types::mob_equipment_*`, `events::teleport*`, `events::kill_*`, `events::summon_passengers_*` (`/ride`) | Entity selectors (`@e[type=...]`) match mobs; `/data merge entity`, `/effect`, `/item replace entity`, `/tp`, `/kill`, `/ride` act on them | `argument.entity.notfound.entity` for every `@e[type=<mob>]` selector |
| ENT-edge_sync-03 | MISSING | `events::lead_attach_*` | `/item replace entity @s weapon.mainhand with minecraft:lead` succeeds for the executing player (`EntityItemAccessor`) | `argument.entity.notfound.entity` for `@s` |
| ENT-edge_sync-04 | MISSING | `meta::pairing_metadata_*`, `meta::summon_nbt_base_fields_*`, `types::baby_and_effect_*` | Summon NBT is loaded (`Entity.load`, `Mob.readAdditionalSaveData`): NoAI mob flag (15 = 1), Glowing/Silent/NoGravity/CustomName/CustomNameVisible/TicksFrozen, IsBaby | Pig pairing metadata is only `[(9, 10.0)]`; no NBT field reaches the wire; baby zombie pairs without a movement_speed attribute |
| ENT-edge_sync-05 | MISSING | `add::projectile_*` | AddEntity data = owner id for a summoned projectile with `Owner` (`Projectile.getAddEntityPacket`) | data 0 |
| ENT-edge_sync-06 | DISCREPANCY | `add::add_entity_velocity_*` | `Entity.load` zeroes only the component with `|v| > 10` (Motion [10.000001, 0.5, 0] → [0, 0.5, 0]); rows below the bound pass | velocity [0, 0, 0] (whole vector dropped) |
| ENT-edge_sync-07 | MISSING | `add::add_entity_rotation_*` | Summon `Rotation` sets yaw/pitch/head yaw (`Entity.load`, `packDegrees`) | (0, 0, 0) |
| ENT-edge_sync-08 | MISSING | `meta::fire_flag_*` | `Fire` / `TicksFrozen` NBT drive flag bit 0 and index 7 per tick | no packets in 4 ticks |
| ENT-edge_sync-09 | MISSING | `types::pairing_equipment_*`, `types::creeper_*` | Mob `equipment` NBT pairs a SetEquipment; `ignited` creeper sends swell dir 1 on its first tick | no SetEquipment; no swell dir |
| ENT-edge_sync-10 | DISCREPANCY | `meta::effect_glowing_on_player_*` | A hidden (`/effect ... true`) glowing effect sets bit 6 and sends no particle list (`MobEffectInstance.isVisible`) | watcher receives `(10, [entity_effect 0xFF94A061])` (the glowing colour) plus `(11, false)` for the hidden effect, and a redundant `(6, Pose 0)` |

## Traps found while tracing (several changed expectations; all stock-confirmed)

1. **`BlockState` NBT uses the 26.3 codec.** `BlockState.CODEC` is a bare
   block id or `{id, properties}` (lowercase); the legacy
   `{Name, Properties}` silently falls back to sand (stock sent state 121).
2. **Painting variants are written as `id + 1`.** `PaintingVariant.STREAM_CODEC`
   is `ByteBufCodecs.holder` (0 = inline value); the mob variants use
   `holderRegistry` (raw id). Synchronised index 1 → wire value 2.
3. **NoAI mobs never update `onGround`.** `LivingEntity.aiStep` travels only
   with `isEffectiveAi()`; `Entity.load` leaves `OnGround` false, so the
   first `/tp` of a NoAI mob is an `EntityPositionSync` even at distance 0
   (`wasOnGround != onGround`). The movement scenarios prime with one tp.
4. **SetPassengers is sent three times for a summoned vehicle.** Vehicle
   pairing, passenger pairing, then the first `sendChanges` (its
   `lastPassengers` starts empty and pairing does not update it).
5. **Equipment loaded from NBT is re-sent on the first tick.**
   `lastEquipmentItems` starts as all `EMPTY`; armour modifiers are applied
   (and synced) at that tick, not at load.
6. **A hidden-only effect set is "ambient".** `areAllEffectsAmbient` ignores
   invisible effects, so the first hidden effect sends `(11, true)`; clearing
   the last effect does not reset it.
7. **`/item replace ... with <item>` answers `...single.known_item`**, not
   `...single` (`EntityItemAccessor.RESPONSE_SET_KNOWN_ITEM`).

## Open questions

- None on expectations. The SmolMC pairing framing (`pairing()`): vanilla
  bundles the pairing group; SmolMC sends no bundle delimiters, so the group
  is the run of same-tick packets addressed to the entity. Bundling itself
  is asserted in `world::edge_chunks_track`.

## Not covered (with reasons)

- Animate (WAKE_UP 0, CRITICAL_HIT 1, MAGIC_CRITICAL_HIT 2) and
  SwingAnimation: covered by `combat::crit`, `combat::edge_melee_window`,
  `combat/world feedback` and `world::edge_env_sleep`.
- Love hearts (EntityEvent 18), death 3 → poof 60 → removal timing, crouch
  flag/pose timing, player move-packet thresholds (32767 vs 32768 deltas,
  60-tick refresh, rotation quantisation), leash restore/knot pairing,
  passengers in a late watcher's pairing, arrow/minecart/fireball move
  packets: already asserted in `entities::ai_deep`, `entities::lifecycle`,
  `world::edge_chunks_track`, `world::edge_waudit_trk_*`.
- Sprinting / swimming / fall-flying flag bits: swimming and fall flying
  need water/elytra physics (physics/vehicle slices); sprinting is driven by
  the player-command path covered by combat (`FLAG_SPRINTING`).
- RemoveEntities on leaving range and re-pairing on re-entry: tracking-range
  removal is asserted by `world::edge_chunks_track` and
  `entities::attributes_matrix`; the re-pair content case was dropped for
  stock instability (see Stock witness results).
- Tick of arrival of effect-driven metadata on stock: the stock witness got
  the glowing update before its `tick step` returned, so
  `meta::effect_glowing_and_invisibility_*` asserts the window "command +
  one tick" (content and packet count), not the exact tick.

## Stock witness results

24 stock witnesses. Final run (`sync-stock4.log`): see STATUS. Earlier runs
found the eight traps above; every stock failure was traced to the
expectation or input and fixed from `unz/` (NBT codec, holder encoding,
item-command key, passenger resend, NoAI ground state, ambience index).

ENV (dropped scenario): re-pairing after leaving tracking range (watcher
teleported to x = 300.5 and back while the operator renamed the pig) was
authored and removed. Stock was not stable: frozen, the returning watcher
got no spawn chunks in 25 s; unfrozen, 1 pass in 4 runs (the other runs saw
only two SetTime packets in 36 s after the return, and once a different,
chunk-generated pig). A witness that cannot pass reliably would mislead, so
the case is listed under "Not covered".

## STATUS

Original authoring: SmolMC 25 tests (24 scenarios + 1 anchor); stock 24
witnesses. After the ENV removal below, the module registers 47 tests: 23
scenarios + 1 anchor + 23 stock witnesses.

Coordinator-reconstructed final state, 2026-12-10 (the authoring agent was cut
off before filling in the numbers):

- Integrated-tree SmolMC run 2026-12-10 (`scratchpad/recovered-entities-run1.log`,
  `--test-threads=4`): **47 registered — 1 passed, 23 failed, 23 ignored**. The
  single pass is the support anchor
  `edge_sync_support::tests::edge_sync_support_anchor_values`; every scenario
  fails at its first-failure class ENT-edge_sync-01..10 above (summon types,
  entity selectors, summon NBT, projectile owner, velocity clamp, rotation,
  fire/frost, equipment, hidden-glowing particles), so the later assertions of
  each scenario never ran.
- Stock: final recorded run `scratchpad/entities/sync-stock4.log` — **23 passed /
  1 failed**, where the single failure is the ENV scenario
  `events::leaving_and_reentering_range_repairs_with_current_metadata`, which
  the author then removed from the module as stock-unstable (see "Stock witness
  results" above; the recovered tree no longer contains it — verified by grep).
  The 23 surviving witnesses are therefore all green. Two later single-test
  reruns of the dropped scenario (`sync-stock5-1.log`, `sync-stock5-2.log`)
  still failed and are the evidence for the ENV classification.
- **Awaiting independent validation.** The stock evidence covers the wire-format
  expectations; the SmolMC side is entirely blocked at setup gates, which are
  themselves defect reports.
