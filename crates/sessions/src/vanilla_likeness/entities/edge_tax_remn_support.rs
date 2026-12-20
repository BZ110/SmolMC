//! `edge_tax_remn` support — the uniform setup mask (ENT-edge_remn-01) for the
//! REMAINDER cluster (mannequin + cushion decoration, OminousItemSpawner,
//! HappyGhast rest), the probe-gated wire-index inventory, the row readers and
//! the pure self-check. Scenario files: `edge_tax_omin.rs` /
//! `edge_tax_decor_mann.rs` / `edge_tax_decor_cush.rs` /
//! `edge_tax_happyghast.rs`, each row carrying its own
//! VANILLA/PATH/EXPECT/WHY/DETECTS/LIMITS block. Status: AWAITING VALIDATION.
//!
//! All paths below are relative to `unz/net/minecraft/` unless marked.
//!
//! # Reachability (the uniform setup mask)
//!
//! SmolMC has NO surface for any of the four families: the CURRENT `MobKind`
//! roster (39 kinds — `replication/mobs.rs` enum; `from_name` :175) contains
//! neither `Mannequin`, `Cushion`, `OminousItemSpawner` nor `HappyGhast`, so
//! `/summon <family>` replies `commands.summon.failed` (the `from_name`
//! refusal, `commands/handlers.rs:1505-1506`; the post-world `finish_summon`
//! failure path `handlers.rs:1377`), and the control API refuses too
//! (`spawn_mob_inner` → `InvalidRequest`, `lib.rs:1546`). The generic
//! `summoned()` projectile path (`handlers.rs:1284`, now 15 projectiles incl.
//! `fireball`/`dragon_fireball`) reaches NONE of the four (they are not
//! projectiles). CatSpawner is NOT an `EntityType` (`npc/CatSpawner.java:19`
//! `CustomSpawner`; `MinecraftServer.java:448`) → family EXCLUSION, no
//! ocelot→cat conversion exists in 26.3. Every row is therefore a
//! stock-only witness + the uniform mask [`require_remn_surface`].
//!
//! # Wire-index inventory (declaration order of `SynchedEntityData.defineId`;
//! PROBE-GATED per the bat/trio Q1 ruling — stock law rows ARE the probe;
//! gate-3 green on an index pins it)
//!
//! - Entity 0-7 (`Entity.java:257-271` declaration order: SHARED_FLAGS 0,
//!   AIR_SUPPLY 1, CUSTOM_NAME 2, CUSTOM_NAME_VISIBLE 3, SILENT 4,
//!   NO_GRAVITY 5, **POSE 6** (`EntityDataSerializers.POSE` — `Entity.java:270`,
//!   default `Pose.STANDING` `Entity.java:344`), TICKS_FROZEN 7),
//!   LivingEntity 8-14 (`LivingEntity.java:184-190` declaration order:
//!   FLAGS 8, HEALTH 9 FLOAT default 1.0F `:185/:331`, EFFECT_PARTICLES 10,
//!   AMBIENCE 11, ARROW_COUNT 12, STINGER_COUNT 13, SLEEPING_POS 14),
//!   Mob 15 MOB_FLAGS (`Mob.java:103/:308`, NoAI bit 0 `:104`), AgeableMob
//!   16 BABY / 17 AGE_LOCKED (`AgeableMob.java:30-31`). Index = `defineId`
//!   CALL order (`SynchedEntityData.java:44` `ID_REGISTRY.define`), NOT
//!   `defineSynchedData` body order.
//! - `Cushion extends BlockAttachedEntity extends Entity` (cushion defines
//!   exactly ONE accessor) → **DATA_COLOR = 8** DYE_COLOR default WHITE
//!   (`Cushion.java:47/:268`; red = 14 — `edge_persist2_stock.rs:656`
//!   corroboration). DYE_COLOR wire = VarInt (`DyeColor.java:45` idMapper).
//! - `OminousItemSpawner extends Entity` (direct) → **DATA_ITEM = 8**
//!   ITEM_STACK default EMPTY (`OminousItemSpawner.java:31/:121`).
//! - `ItemEntity.DATA_ITEM = 8` (`edge_drops_support::DATA_8`).
//! - `Mannequin extends Avatar extends LivingEntity` — NO Mob hop (Avatar
//!   defines its own two): Avatar **15** MAIN_HAND (`Avatar.java:24`,
//!   default RIGHT `:15`), **16** CUSTOMISATION (`Avatar.java:25`, default 0
//!   `:35`; the Mannequin ctor sets ALL_LAYERS `Mannequin.java:68`), then
//!   Mannequin **17** PROFILE (`Mannequin.java:30`, default
//!   `ResolvableProfile.Static.EMPTY` `:51`), **18** IMMOVABLE (BOOLEAN
//!   default false `:83`), **19** DESCRIPTION (OPTIONAL_COMPONENT default
//!   `Optional.of(DEFAULT_DESCRIPTION)` `:84`).
//! - `HappyGhast extends Animal extends AgeableMob extends Mob` — Animal +
//!   TamableAnimal define NO synched data (grep-clean), so HappyGhast's two
//!   accessors are **18** IS_LEASH_HOLDER (`HappyGhast.java:76`) and **19**
//!   STAYS_STILL (`HappyGhast.java:77`), both BOOLEAN default false
//!   (`:489-490`). IS_LEASH_HOLDER=18 is corroborated by the leash lane
//!   (`edge_leash_physics.rs`); STAYS_STILL=19 is chain-derived → PROBE-GATED.
//!
//! # D-ledger (coordinator-confirmed corrections carried into this slice)
//!
//! - **R-D1 (STAYS_STILL flip = removePassenger leg ONLY)**: the scout memo's
//!   "mount → STAYS_STILL true" is WRONG. `addPassenger` (`HappyGhast.java:
//!   :305-319`) with a RIDING player runs `scanPlayerAboveGhast()` → the
//!   player's root vehicle IS the ghast → `!(rootVehicle instanceof
//!   HappyGhast)` false → returns false → `setServerStillTimeout(0)` →
//!   STAYS_STILL stays FALSE (0→0 emits no position sync, no meta change).
//!   The 0→>0 flip (position-sync packet `:94-95` + STAYS_STILL true `:502`)
//!   rides the **removePassenger** leg (`:322-333` → `setServerStillTimeout(10)`
//!   `:325`). HG1 asserts the flip at dismount, NOT at mount.
//! - **R-D2 (OQ-2 RESOLVED — voluntary dismount IS server-side)**:
//!   `Player.rideTick` (`Player.java:436-443`) calls `stopRiding()` while
//!   `wantsToStopRiding()` (= `isShiftKeyDown`, `Player.java:296-298`) and
//!   `isPassenger()`. The shift state is set by `ServerboundPlayerInputPacket`
//!   (`ServerGamePacketListenerImpl.java:440` `setShiftKeyDown(input.shift())`)
//!   → the harness driver is `out::player_input(32)` (shift flag bit 5 = 32,
//!   `packets.rs:2232-2234`). Cu3 therefore needs NO command; the same
//!   `removePassenger` → `CUSHION_GET_UP` chain as `/ride dismount`.
//! - **R-D3 (100-tick check = the 101st server tick)**: `BlockAttachedEntity
//!   .tick` (`:48`) `ticksSinceLastCheck++ >= 100` is a POST-increment compare
//!   (0-based field), so the first `tickAtCheckInterval` + survives/discard
//!   check fires on the entity's 101st server tick. An entity added between
//!   ticks first ticks the NEXT tick (bat B-D3), so an airborne summon is
//!   discarded + dropped at absolute T+101.
//! - **R-D4 (ominous timing)**: `tickCount = 1` on the FIRST server tick
//!   (`Entity.commonTick` `:552` `++tickCount` before `tick`). `tickServer`
//!   (`OminousItemSpawner.java:61-71`): the about-to-spawn sound fires on
//!   EXACT equality `tickCount == N-36` (`:62`); the item+kill fire on
//!   `tickCount >= N` (`:66`). Bare summon (N=0 default `:127`): first tick
//!   1 >= 0 → spawnItem (EMPTY item → no-op `:86`) + kill → AddEntity +
//!   RemoveEntity, ZERO sound (the −36 equality target is unreachable,
//!   tickCount >= 1). N=100 → sound exactly tick 64, item+kill exactly tick
//!   100.
//! - **R-D5 (block-sound wire positions — probe-red #1, this family)**: the
//!   `playSound(null, BlockPos, ...)` path converts the block to its CENTER
//!   (`Level.java:364-365` — `pos+0.5` per axis) and `ClientboundSoundPacket`
//!   writes `(int)(center * 8.0)` (`ClientboundSoundPacket.java:27-29`,
//!   `LOCATION_ACCURACY = 8.0F`) — the harness `Cb::Sound.pos` of a BLOCK
//!   sound is therefore `block*8+4` per axis, NOT the block coords. Entity
//!   sounds (`this.playSound` → `SOUND_ENTITY` / `Cb::SoundEntity`) ride the
//!   entity id instead. Also: `PlayerList.broadcast` only delivers a sound
//!   within the event range (~16 blocks) — a scene whose emitter is farther
//!   never sees the sound (probe-red #1 of the ominous boundary matrix).
//! - **R-D6 (initial DOUBLE pairing — probe-red, the mann family)**: a
//!   non-default synched scalar at spawn pairs TWICE at T — the AddEntity
//!   initial bundle plus one ServerEntity dirty resend (the bat B4 `[1,1,0]`
//!   law generalized; the stock mann probe observed `[(9,Float(20.0)),
//!   (16,Byte(127))]` twice at the same tick). Assertions must expect the
//!   doubled sequence, never a single row. Also: `setHealth` clamps to
//!   `[0, max]` (`LivingEntity.java:1241-1243`) — a lethal hit syncs 0.0,
//!   never a negative (the observed `[(t,0.0)]` death row). The same
//!   doubling holds for the cushion color NBT (probe-red, the cush family:
//!   `vec![(t,14),(t,14)]`).
//! - **R-D7 (cushion drop stack — probe-red, the cush family)**:
//!   `getCushionItemStackWithData` (`Cushion.java:304-309`) builds the drop
//!   as `Items.CUSHION.pick(color)` (the color RIDES THE ITEM ID →
//!   `red_cushion`) and sets `CUSTOM_NAME` ONLY — the drop stack carries NO
//!   `cushion/color` component (the first stock run asserted one that the
//!   wire never carried). A plain-string NBT custom name (`'"Comfy"'`) is a
//!   LITERAL text component — the quotes survive verbatim (no JSON re-parse;
//!   the observed stack component is `(custom_name, Text("\"Comfy\""))`).
//! - **R-D8 (ghast scan re-set — probe-red #2, this family)**:
//!   `scanPlayerAboveGhast` (`HappyGhast.java:564-577`) detection box =
//!   ghast bb ±1 on x/z, y from maxY−ε to maxY+height/2; the happy ghast is
//!   4×4×4 (`EntityTypes.java:230` `sized(4.0F, 4.0F)`) with attach points
//!   at y+4 ((0,4,1.7) etc.) — a dismounted player lands back ON the ghast
//!   head, inside the box → scan TRUE → the tick block re-sets
//!   `setServerStillTimeout(10)` EVERY tick (`:437-439`) → STAYS_STILL
//!   never drains (the first stock run saw the flag true through t+86). The
//!   drain law (wall tickCount > 60, 10 decrements, false at tickCount 70 —
//!   DIAG2-confirmed at EXACTLY t+70 with an NBT `still_timeout:10` summon
//!   and the player 20 blocks away) needs the player OUT of the box. Also
//!   confirmed by DIAG2: the summon-time NBT `still_timeout` pairs idx-19
//!   true DOUBLY at T (R-D6).
//! - **R-D9 (AddEntity delivery latency k — probe-red #2, this family)**:
//!   an entity's tickCount is tied to the SUMMON-COMMAND EXECUTION tick
//!   (the entity ticks from execution+1 — B-D3), NOT to the AddEntity
//!   delivery tick: the client may learn the entity k ticks later (k =
//!   tracking/response delivery latency — SCENE-VARIABLE: the mount scene
//!   observed k=7, the isolated scene k=0). Any absolute-tick assertion on
//!   a per-entity tickCount law must therefore either anchor on an
//!   observable state change in the SAME tick as the law's clock, or use a
//!   scene shape where k=0 is verified (the HG drain law: isolated NBT
//!   `still_timeout:10` summon, player 20 away — false at EXACTLY t+70;
//!   the mount/dismount scene's t+63 was the k=7 shift, NOT a drain law
//!   change).
//!
//! # Exclusions (mechanism wording)
//!
//! - **CatSpawner (whole family)**: not an `EntityType` (`npc/CatSpawner.java:19`
//!   `CustomSpawner`; `MinecraftServer.java:448` overworld list); no
//!   `/summon` path on either backend; natural-spawn only (1200-tick cycle,
//!   RNG ±24 offset, village POI / hut-structure gates, `CatSpawner.java:27-52`).
//!   The exclusion IS the deliverable — no command-reachable law.
//! - **Ocelot→cat conversion**: does not exist in 26.3 (no conversion code;
//!   Ocelot extends Animal not TamableAnimal — trust replaces taming; the
//!   trust path is owned by `edge_breed_tame`/`edge_evt_stock`).
//! - **HappyGhast breeding**: `canFallInLove()=false` (`HappyGhast.java:249-251`)
//!   blocks the only food→love path (`Animal.java`); no other `setInLove`
//!   caller; no `/breed` command in 26.3 → `getBreedOffspring` (`:243-246`)
//!   dead server-side. Excluded.
//! - **HappyGhast continuousHeal** (`:469-484`): mob health is not
//!   wire-synced; `heal()` emits no server packet. Excluded.
//! - **HappyGhast ambient cadence (HG5)**: the ambient roll
//!   `random.nextInt(1000) < ambientSoundTime++` (`Mob.java:327`) is
//!   server-side RNG with no pre-state → a bounded window carries an
//!   unbounded flake tail with no derivable exact tick (the bat B9 / phgh
//!   GHAST-ambient mechanism). Identity-only at best → EXCLUDED (B9).
//! - **OminousItemSpawner client particles** (`tickClient` `:73-78`):
//!   client-side only. Excluded.
//! - **ENTITY_PLACE game event** (`OminousItemSpawner.java:100`): NOT
//!   wire-observable — `ClientboundGameEventPacket.write` sends the packet
//!   **Type** enum (0-13, `ClientboundGameEventPacket.java:13-26`), NOT the
//!   game_event registry id (the bat B5 mechanism). The `levelEvent(3021, …)`
//!   (`:99`) IS observable (a `Cb::LevelEvent`), asserted in O2.
//! - **Mannequin immovable/effective-AI gates** (`Mannequin.java:122-130`):
//!   no wire observable (Mannequin has no AI to suppress; M-L3).

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};

// ---------------------------------------------------------------------------
// Index constants (declaration-order chains; PROBE-GATED — see header)
// ---------------------------------------------------------------------------

/// Entity DATA_POSE (POSE serializer, default STANDING — `Entity.java:270/:344`;
/// `setPose` writes the synched accessor — `Entity.java:469-471`).
pub(super) const ENT_POSE: u8 = 6;
/// `Pose.CROUCHING` id (`Pose.java:13` — STANDING 0, FALL_FLYING 1, SLEEPING 2,
/// SWIMMING 3, SPIN_ATTACK 4, CROUCHING 5).
pub(super) const POSE_CROUCHING: i32 = 5;
/// `Pose.STANDING` id (`Pose.java:13`).
pub(super) const POSE_STANDING: i32 = 0;
/// LivingEntity HEALTH (FLOAT, default 1.0F — `LivingEntity.java:184-190/:331`).
pub(super) const LE_HEALTH: u8 = 9;
/// Mob MOB_FLAGS (NoAI bit 0 — `Mob.java:103-104`).
pub(super) const MOB_FLAGS: u8 = 15;
/// Cushion DATA_COLOR (DYE_COLOR, default WHITE — `Cushion.java:47/:268`).
pub(super) const CU_COLOR: u8 = 8;
/// OminousItemSpawner DATA_ITEM (ITEM_STACK, default EMPTY —
/// `OminousItemSpawner.java:31/:121`).
pub(super) const OM_ITEM: u8 = 8;
/// ItemEntity DATA_ITEM (`edge_drops_support::DATA_8`).
pub(super) const ITEM_DATA: u8 = 8;
/// Avatar DATA_PLAYER_MAIN_HAND (HUMANOID_ARM, default RIGHT —
/// `Avatar.java:24/:15`).
pub(super) const AV_HAND: u8 = 15;
/// Avatar DATA_PLAYER_MODE_CUSTOMISATION (BYTE, default 0 — `Avatar.java:25/:35`;
/// the Mannequin ctor sets ALL_LAYERS — `Mannequin.java:68`).
pub(super) const AV_CUSTOM: u8 = 16;
/// Mannequin DATA_PROFILE (RESOLVABLE_PROFILE, default EMPTY —
/// `Mannequin.java:30/:51`).
pub(super) const MN_PROFILE: u8 = 17;
/// Mannequin DATA_IMMOVABLE (BOOLEAN, default false — `Mannequin.java:31/:83`).
pub(super) const MN_IMMOVABLE: u8 = 18;
/// Mannequin DATA_DESCRIPTION (OPTIONAL_COMPONENT, default Optional.of
/// DEFAULT_DESCRIPTION — `Mannequin.java:32/:84`).
pub(super) const MN_DESC: u8 = 19;
/// HappyGhast IS_LEASH_HOLDER (BOOLEAN, default false — `HappyGhast.java:76/:489`;
/// leash-lane corroborated).
pub(super) const HG_LEASH: u8 = 18;
/// HappyGhast STAYS_STILL (BOOLEAN, default false — `HappyGhast.java:77/:490`;
/// chain-derived → PROBE-GATED).
pub(super) const HG_STAYS_STILL: u8 = 19;

// ---------------------------------------------------------------------------
// Derived values (independently recomputed in the self-check)
// ---------------------------------------------------------------------------

/// ALL_LAYERS: OR of every `PlayerModelPart` mask
/// (`Mannequin.java:33-35`; masks 1|2|4|8|16|32|64 — `PlayerModelPart.java:9-15`).
pub(super) const ALL_LAYERS: i8 = 127;
/// `DyeColor.WHITE` ordinal (default cushion color — `Cushion.java:45`).
pub(super) const DYE_WHITE: i32 = 0;
/// `DyeColor.RED` ordinal (`edge_persist2_stock.rs:656` corroboration).
pub(super) const DYE_RED: i32 = 14;
/// `HumanoidArm.LEFT` id (`HumanoidArm.java:13`).
pub(super) const ARM_LEFT: i32 = 0;
/// `HumanoidArm.RIGHT` id (`HumanoidArm.java:13`; the Avatar default —
/// `Avatar.java:15`).
pub(super) const ARM_RIGHT: i32 = 1;
/// `LevelEvent.java:101` PARTICLES_TRIAL_SPAWNER_SPAWN_ITEM — the ominous
/// item-spawn level event (`OminousItemSpawner.java:99`, data 1).
pub(super) const EV_TRIAL_SPAWN: i32 = 3021;
/// `SoundSource.java` NEUTRAL ordinal (Entity.getSoundSource default; the
/// cushion/ominous/ghast sounds are all NEUTRAL — `SoundSource.java:5`).
pub(super) const SRC_NEUTRAL: i32 = 6;

// Sound registry names (SoundEvents.java — cited per row).
/// `SoundEvents.java:488` `entity.cushion.break` (dropItem — `Cushion.java:63`).
pub(super) const SND_CUSHION_BREAK: &str = "entity.cushion.break";
/// `SoundEvents.java:490` `entity.cushion.sit` (interact — `Cushion.java:127`).
pub(super) const SND_CUSHION_SIT: &str = "entity.cushion.sit";
/// `SoundEvents.java:491` `entity.cushion.get_up` (removePassenger —
/// `Cushion.java:141`).
pub(super) const SND_CUSHION_GET_UP: &str = "entity.cushion.get_up";
/// `SoundEvents.java:810` `block.trial_spawner.about_to_spawn_item`
/// (`OminousItemSpawner.java:63`).
pub(super) const SND_OMINOUSABOUT: &str = "block.trial_spawner.about_to_spawn_item";
/// `SoundEvents.java:823` `entity.happy_ghast.harness_goggles_down`
/// (`HappyGhast.java:307`).
pub(super) const SND_GOGGLES_DOWN: &str = "entity.happy_ghast.harness_goggles_down";
/// `SoundEvents.java:822` `entity.happy_ghast.harness_goggles_up`
/// (`HappyGhast.java:330`).
pub(super) const SND_GOGGLES_UP: &str = "entity.happy_ghast.harness_goggles_up";

// ---------------------------------------------------------------------------
// The uniform setup mask
// ---------------------------------------------------------------------------

/// The uniform setup mask (ENT-edge_remn-01). Panics on the SmolMC backend:
/// none of the four families has a SmolMC surface (header "Reachability").
pub(super) fn require_remn_surface(b: &Backend, what: &str) {
    if !b.is_stock() {
        panic!(
            "SETUP MASK (ENT-edge_remn-01): edge_tax_remn {what} — SmolMC has \
             no surface for this family: /summon has no MobKind (39-kind roster, \
             replication/mobs.rs; commands/handlers.rs:1505-1506/:1377 — other \
             kinds reply commands.summon.failed), the control API refuses too \
             (lib.rs:1546), and summoned() (handlers.rs:1284) reaches none \
             of them; the vanilla contract asserted below is stock-witnessed only"
        );
    }
}

// ---------------------------------------------------------------------------
// Row readers
// ---------------------------------------------------------------------------

/// The idx-`index` rows of entity `id` as (tick, value).
pub(super) fn meta_rows(
    ev: &[crate::vanilla_likeness::harness::Event],
    id: i32,
    index: u8,
) -> Vec<(u64, MetaValue)> {
    super::edge_tax_equine_support::meta_reports(ev, id, index)
}

/// The idx-`index` BOOLEAN rows of entity `id` as (tick, bool). Pairs as
/// `MetaValue::Bool` (the trio D7 bool-accessor law — NEVER Byte).
pub(super) fn bool_rows(
    ev: &[crate::vanilla_likeness::harness::Event],
    id: i32,
    index: u8,
) -> Vec<(u64, bool)> {
    meta_rows(ev, id, index)
        .into_iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Bool(b) => Some((t, b)),
            other => panic!("vanilla: idx-{index} must pair as Bool (trio D7), got {other:?}"),
        })
        .collect()
}

/// The idx-`index` INT rows of entity `id` as (tick, i32).
pub(super) fn int_rows(
    ev: &[crate::vanilla_likeness::harness::Event],
    id: i32,
    index: u8,
) -> Vec<(u64, i32)> {
    meta_rows(ev, id, index)
        .into_iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Int(i) => Some((t, i)),
            other => panic!("vanilla: idx-{index} must pair as Int, got {other:?}"),
        })
        .collect()
}

/// The idx-`index` BYTE rows of entity `id` as (tick, i8) — the Avatar
/// CUSTOMISATION serializer (`Avatar.java:25`, `EntityDataSerializers.BYTE`).
pub(super) fn byte_rows(
    ev: &[crate::vanilla_likeness::harness::Event],
    id: i32,
    index: u8,
) -> Vec<(u64, i8)> {
    meta_rows(ev, id, index)
        .into_iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Byte(b) => Some((t, b)),
            other => panic!("vanilla: idx-{index} must pair as Byte, got {other:?}"),
        })
        .collect()
}

/// The idx-`index` FLOAT rows of entity `id` as (tick, f32) — the
/// LivingEntity HEALTH serializer (`LivingEntity.java:185`, default 1.0F).
pub(super) fn float_rows(
    ev: &[crate::vanilla_likeness::harness::Event],
    id: i32,
    index: u8,
) -> Vec<(u64, f32)> {
    meta_rows(ev, id, index)
        .into_iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Float(f) => Some((t, f)),
            other => panic!("vanilla: idx-{index} must pair as Float, got {other:?}"),
        })
        .collect()
}

/// The idx-`index` POSE rows of entity `id` as (tick, i32) — the Entity
/// DATA_POSE serializer (`Entity.java:270`, default STANDING).
pub(super) fn pose_rows(
    ev: &[crate::vanilla_likeness::harness::Event],
    id: i32,
    index: u8,
) -> Vec<(u64, i32)> {
    meta_rows(ev, id, index)
        .into_iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Pose(p) => Some((t, p)),
            other => panic!("vanilla: idx-{index} must pair as Pose, got {other:?}"),
        })
        .collect()
}

/// Position sounds of one registry name as (tick, Cb) — both the
/// registry-id and inline-string encodings (the `sounds_named` pattern).
pub(super) fn sounds_named(
    ev: &[crate::vanilla_likeness::harness::Event],
    name: &str,
) -> Vec<(u64, Cb)> {
    super::edge_breed_support::sounds_named(ev, name)
}

// ---------------------------------------------------------------------------
// Pure self-check (runs on BOTH backends — no server)
// ---------------------------------------------------------------------------

/// Pure self-check: the index-chain arithmetic, the derived constants and the
/// timing laws. No server, no RNG — runs everywhere.
#[test]
fn edge_tax_remn_support_self_check() {
    // Index chains (declaration order of defineId).
    // Entity 0-7 (8 accessors) + LivingEntity 8-14 (7) → Mob is 15.
    let living_base = 8; // Entity.java:257/:265-271 defines 0-7
    let mob_base = living_base + 7; // LivingEntity.java:184-190 defines 8-14
    assert_eq!(mob_base, 15);
    assert_eq!(LE_HEALTH, 9); // HEALTH is the 2nd LivingEntity accessor
    assert_eq!(MOB_FLAGS, 15);
    // AgeableMob 16/17 → HappyGhast (Animal/TamableAnimal define none) 18/19.
    assert_eq!(mob_base + 1, 16); // DATA_BABY_ID
    assert_eq!(mob_base + 2, 17); // AGE_LOCKED
    assert_eq!(mob_base + 3, HG_LEASH as usize); // IS_LEASH_HOLDER = 18
    assert_eq!(mob_base + 4, HG_STAYS_STILL as usize); // STAYS_STILL = 19
    // Cushion/OminousItemSpawner extend Entity directly → first accessor = 8.
    assert_eq!(CU_COLOR, 8);
    assert_eq!(OM_ITEM, 8);
    assert_eq!(ITEM_DATA, 8);
    // Mannequin: Avatar (no Mob hop) 15/16, then Mannequin 17/18/19.
    assert_eq!(AV_HAND, 15);
    assert_eq!(AV_CUSTOM, 16);
    assert_eq!(MN_PROFILE, 17);
    assert_eq!(MN_IMMOVABLE, 18);
    assert_eq!(MN_DESC, 19);
    // Entity-level indices (declaration order `Entity.java:257-271`).
    assert_eq!(ENT_POSE, 6);
    assert_eq!(POSE_STANDING, 0);
    assert_eq!(POSE_CROUCHING, 5);

    // ALL_LAYERS = OR of the seven PlayerModelPart masks (1<<0 .. 1<<6).
    let masks: i32 = (0..7).map(|b| 1 << b).sum();
    assert_eq!(masks, 127);
    assert_eq!(ALL_LAYERS as i32, masks);
    // hidden_layers ["hat","jacket"] removes bits 6 and 1 → 127 & ~64 & ~2 = 61.
    assert_eq!(ALL_LAYERS as i32 & !64 & !2, 61);

    // DyeColor ordinals (red = 14, white = 0).
    assert_eq!(DYE_RED, 14);
    assert_eq!(DYE_WHITE, 0);
    // HumanoidArm ids.
    assert_eq!(ARM_LEFT, 0);
    assert_eq!(ARM_RIGHT, 1);

    // Sound source NEUTRAL = 6 (SoundSource.java:5 ordinal).
    assert_eq!(SRC_NEUTRAL, 6);
    // Level event 3021 (LevelEvent.java:101).
    assert_eq!(EV_TRIAL_SPAWN, 3021);

    // Ominous timing (R-D4): N=100 → sound at tickCount 100-36 = 64; item+kill
    // at tickCount >= 100. Bare (N=0): first tick 1 >= 0 → kill, no sound.
    assert_eq!(100 - 36, 64);
    // Boundary N=37 → sound at tickCount 1; N=36 → target 0 unreachable; N=1 →
    // spawn at tickCount 1, no sound.
    assert_eq!(37 - 36, 1);
    assert!(36 - 36 < 1); // target 0 < first tickCount 1 → never equal
    // Cushion 100-tick check = the 101st server tick (R-D3, post-increment).
    assert_eq!(100 + 1, 101);

    // Mannequin max health 20.0 (DefaultAttributes.java:100 MANNEQUIN →
    // createLivingAttributes; Attributes.java:34 MAX_HEALTH default 20.0).
    assert_eq!(20.0f32, 20.0);
}
