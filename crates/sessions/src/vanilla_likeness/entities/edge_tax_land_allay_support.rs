//! `edge_tax_land_allay` support — the ALLAY interaction family (give /
//! take / duplicate hand-offs, the jukebox dance flag, and the sound
//! contracts). Status: AWAITING VALIDATION.
//!
//! All paths below are relative to `unz/net/minecraft/` (and `unz/data/`
//! for tags). This module holds ONLY helpers + constants + the wire-shape
//! inventory; every scenario lives in `edge_tax_land_allay_interact.rs`
//! with its own VANILLA/PATH/EXPECT/WHY/DETECTS/LIMITS block.
//!
//! # Reuse (established cross-slice chain)
//!
//! `edge_tax_land_allay_support` chains `edge_tax_equine_support::*`,
//! which chains `edge_tame2_support::*` → `edge_breed_support::*` →
//! `edge_drops_support::*` (the same chain the other tax families use).
//! Available from the chain: `dual!` (one SmolMC test + one `#[ignore]`d
//! stock witness per scenario), `op_player`, `cmd`, `poke`, `steps`,
//! `await_event`, `await_event_bulk`, `bulk_steps`, `summon_wait_frac`,
//! `frac_coord`, `pen3`, `meta_reports`, `meta_bool`, `sound_reports`,
//! `assert_one_sound_exact`, `assert_one_sound_volume_range`,
//! `sounds_named`, `added`, `removed_at`, `item_data`, `inventory`,
//! `clear`, `slot`, `event_codes`, `has_event`, `gamerule`. The scenario
//! files import `edge_spawn_support::summon` directly (the
//! `{id, uuid, tick, feedback, events}` form the tax files use).
//!
//! # Wire-index inventory (declaration order — `SynchedEntityData.defineId`
//! # assigns ids through the class tree; the layout is VERIFIED against the
//! # committed `edge_tax_land_armadillo` / `edge_spawn_nbt` / `edge_tame2`
//! # layouts and re-derived from source here)
//!
//! - Entity 0-7 (SHARED_FLAGS 0, AIR_SUPPLY 1, CUSTOM_NAME 2,
//!   CUSTOM_NAME_VISIBLE 3, SILENT 4, NO_GRAVITY 5, POSE 6, TICKS_FROZEN 7
//!   — `Entity.java:257-271`).
//! - LivingEntity 8-14 (static-field order, `LivingEntity.java:184-190`,
//!   `defineSynchedData` `:326-332`: flags 8, health 9, particles 10,
//!   ambience 11, arrow 12, stinger 13, sleeping 14).
//! - Mob 15 (`Mob.DATA_MOB_FLAGS_ID`, `Mob.java:103,308-310`).
//! - `PathfinderMob` defines NO synched data (grep-verified — the allay
//!   extends `PathfinderMob`, `Allay.java:73`).
//! - `Allay.DATA_DANCING` **16** and `Allay.DATA_CAN_DUPLICATE` **17**
//!   (`Allay.java:83-84,137-141`: `defineSynchedData` calls `super` then
//!   defines the two BOOLEAN accessors in that order). Both are
//!   `EntityDataSerializers.BOOLEAN` → `MetaValue::Bool` rows.
//!
//! # Held-item (equipment) wire contract
//!
//! - The allay stores the given item in `EquipmentSlot.MAINHAND`
//!   (`Allay.mobInteract` `:289` `setItemInHand(MAIN_HAND, …)`). Equipment
//!   is NOT a synched accessor: `LivingEntity.detectEquipmentUpdates`
//!   (`:3093-3103`, per entity tick) collects changed slots via
//!   `equipmentHasChanged` (`:3116`; the allay override
//!   `Allay.java:404-407` = `!allayConsidersItemEqual`) and
//!   `handleEquipmentChanges` (`:3180-3190`) sends EVERY changed slot —
//!   INCLUDING one just emptied (`:3186` adds the pair unconditionally) —
//!   through `updatePlayersWithNewEquipment` →
//!   `ClientboundSetEquipmentPacket` (`:3192-3193`) to tracking players.
//!   Wire slot id: `EquipmentSlot.MAINHAND` = **0**
//!   (`EquipmentSlot.java:14`; harness decodes `Cb::Equipment
//!   { id, slots: Vec<(u8, Stack)> }`, `packets.rs:1879-1890`). The
//!   initial PAIRING bundle also carries non-empty slots
//!   (`ServerEntity.sendPairingData` `:354-371`), so a freshly summoned
//!   EMPTY-handed allay pairs with NO equipment row.
//!
//! # Sound exclusion (the actor never hears its own hand-off)
//!
//! - Every allay interaction sound is played with
//!   `level().playSound(player, (Entity) this, sound, NEUTRAL, 2.0F, 1.0F)`
//!   (`Allay.java:283,291,296`). The FIRST argument is the EXCLUDED
//!   player: `Level.playSound(except, sourceEntity, …)` (`Level.java:388`)
//!   → `ServerLevel.playSeededSound` (`:1131-1141`) →
//!   `PlayerList.broadcast(except, …)` (`PlayerList.java`), which skips
//!   `player == except`. So the interacting operator does NOT receive the
//!   sound; a SECOND player in the same dimension within the sound range
//!   does (positive evidence of the exclusion). Range =
//!   `sound.getRange(volume 2.0)`; the observers are placed a few blocks
//!   away (well inside any ≥ 16·2 range).
//!
//! # Dance / duplicate contracts (traced 2026-12-16, tier-2 rows)
//!
//! - Dance START: disc insert `JukeboxBlock.useItemOn:67-76` (no
//!   HAS_RECORD) → `JukeboxPlayable.tryInsertIntoJukebox:37-65` →
//!   `JukeboxBlockEntity.setTheItem:121-133` → `JukeboxSongPlayer.play`
//!   (ticksSinceSongStarted=0) → `JukeboxSongPlayer.tick:66-79` emits
//!   `GameEvent.JUKEBOX_PLAY` when `ticksSinceSongStarted % 20 == 0`
//!   (`:81-83`; first at 0 → the jukebox's NEXT block-entity tick) at the
//!   block pos, notificationRadius 10 (`GameEvent.java:48`). The allay's
//!   `JukeboxListener` (radius = the same 10, `Allay.java:109`) handles it
//!   (`:597-607`) → `setJukeboxPlaying(pos, true)` (`:314-325`: !isDancing →
//!   jukeboxPos=pos + setDancing(true)) → `setDancing:380-384`
//!   (server-side && isEffectiveAi && !panicking) → `entityData.set`
//!   DATA_DANCING (index 16, BOOLEAN). The exact tick is NOT pinnable
//!   (insert lands between ticks; the song-player tick is the next
//!   block-entity tick; the sync rides the next tracking send) — bounded
//!   wait only.
//! - Dance STOP: empty-main-hand `use_item_on` → `JukeboxBlock.useItemOn`
//!   HAS_RECORD → `TRY_WITH_EMPTY_HAND` (`:68-69`) →
//!   `ServerPlayerGameMode:432-437` (`TryEmptyHandInteraction` + MAIN_HAND)
//!   → `useWithoutItem` (`JukeboxBlock:52-64`) → `popOutTheItem:51-67` →
//!   `removeTheItem` → `setTheItem(EMPTY)` → `JukeboxSongPlayer.stop:56-64`
//!   → `JUKEBOX_STOP_PLAY` → `JukeboxListener:601-603` →
//!   `setJukeboxPlaying(pos, false)` (`:320-323` jukeboxPos match) →
//!   setDancing(false) → index-16 Bool(false) row (false is a CHANGE from
//!   true, so it syncs).
//! - Duplicate: `Allay.mobInteract:280-285` gate
//!   `isDancing() && interactionItem.is(ItemTags.DUPLICATES_ALLAYS) &&
//!   canDuplicate()`; DUPLICATES_ALLAYS = amethyst_shard
//!   (`unz/data/minecraft/tags/item/duplicates_allays.json`). Actions:
//!   `duplicateAllay:462-473` (EntityTypes.ALLAY.create BREEDING → snapTo
//!   position → setPersistenceRequired → resetDuplicationCooldown on BOTH →
//!   addFreshEntity), `broadcastEntityEvent(this, 18)` (→
//!   `ServerLevel:1263-1265` sendToTrackingPlayersAndSelf — the ACTOR
//!   tracking the allay receives code 18; hearts are client-side
//!   `handleEntityEvent:493-502`), `playSound(player, this,
//!   AMETHYST_BLOCK_CHIME=block.amethyst_block.chime, NEUTRAL, 2.0F, 1.0F)`
//!   (`:283` — actor EXCLUDED per the sound-exclusion trace above; range
//!   `SoundEvent.getRange(2.0)` = 16·2 = 32, `SoundEvent.java:40-42`),
//!   `removeInteractionItem` consume(1) (`:284`).
//! - Cooldown: `resetDuplicationCooldown:475-477` →
//!   `setDuplicationCooldown(6000)` (`DUPLICATION_COOLDOWN_TICKS=6000`,
//!   `:80`) → `entityData.set(DATA_CAN_DUPLICATE, 6000 == 0)` = false
//!   (`:457-460`). `updateDuplicationCooldown` (`:450-455`, called from
//!   aiStep `:219`) decrements once per tick server-side; the boolean only
//!   flips at 0 (6000 ticks — outside any test window; `SynchedEntityData`
//!   dirties on change only, so no repeat rows). `canDuplicate` (`:479-481`)
//!   is JUST the index-17 boolean — no population/baby cap in the gate;
//!   `EntityType.create` MAY return null at a world spawn cap
//!   (`:465` null-check) — unreachable with two allays, excluded.
//! - Ordering negative: a second duplicate-attempt during cooldown fails the
//!   `canDuplicate()` gate → falls to the GIVE branch (`:286`, allay
//!   empty-handed + amethyst in hand) — the allay RECEIVES the shard instead
//!   of duplicating.
//!
//! # SmolMC surface (the mask class — evidence-based, re-verified 2026-12-16)
//!
//! - `MobKind` = exactly 6 kinds (cow/pig/sheep/zombie/skeleton/creeper —
//!   `crates/sessions/src/replication/mobs.rs:43-50`); NO allay kind.
//! - `/summon` (`crates/sessions/src/commands/handlers.rs:854-877`): the
//!   special roster covers tnt/lightning_bolt/snowball/egg/ender_pearl/
//!   arrow ONLY; `allay` falls to `MobKind::from_name` → None →
//!   `commands.summon.failed`. EVERY allay summon replies
//!   `commands.summon.failed` → the shared `cmd`/`summon` helpers panic
//!   at the precondition (the documented MISSING FUNCTIONALITY setup-mask
//!   class, ENT-edge_tame2-01 family).
//! - `allay` appears ONLY in the command-argument registries and the
//!   protocol item/entity catalog — no spawn path, no interaction, no
//!   dance, no duplication in production code (grep-verified 2026-12-16).
//!   Classification: every SmolMC leg is a SETUP MASK (uniform
//!   `commands.summon.failed`); the stock witnesses carry the contract.

use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, Stack};
use crate::vanilla_likeness::harness::{Client, Event};

pub(super) use super::edge_tax_equine_support::*;

/// `Allay.DATA_DANCING` synched-data index (16 — the inventory above;
/// `Allay.java:83,139`). BOOLEAN serializer → `MetaValue::Bool`.
pub(super) const IDX_DANCING: u8 = 16;

/// `Allay.DATA_CAN_DUPLICATE` synched-data index (17 — `Allay.java:84,140`).
/// BOOLEAN serializer → `MetaValue::Bool`. Default TRUE (`:140`); set false
/// while the 6000-tick duplication cooldown runs (`:457-460`).
pub(super) const IDX_CAN_DUPLICATE: u8 = 17;

/// `EquipmentSlot.MAINHAND` wire slot id (`EquipmentSlot.java:14`).
pub(super) const EQUIP_MAINHAND: u8 = 0;

/// `Allay.DUPLICATION_COOLDOWN_TICKS` = 6000 (`Allay.java:80`): the window
/// a duplicated allay (and its partner) is locked out of duplicating again
/// (`DATA_CAN_DUPLICATE` false, `:457-460`).
pub(super) const DUPLICATION_COOLDOWN_TICKS: u64 = 6000;

/// The `ClientboundSetEquipmentPacket` stack for entity `id` slot `slot`
/// from the LAST equipment row of `ev` naming that (id, slot), or `None`
/// when that slot never synced in `ev`. An EMPTY stack is returned as the
/// decoder's empty `Stack` (count 0), so a cleared hand reads `Some(empty)`
/// (the per-tick change path `LivingEntity.java:3186` ships the emptied
/// slot), distinct from `None` (never sent).
pub(super) fn equip_slot(ev: &[Event], id: i32, slot: u8) -> Option<Stack> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::Equipment { id: i, slots } if *i == id => slots
            .iter()
            .find(|(s, _)| *s == slot)
            .map(|(_, st)| st.clone()),
        _ => None,
    })
}

/// `Client`-side convenience wrapper of [`equip_slot`] over the events the
/// client has seen (fresh read).
pub(super) fn equip_now(c: &Client, id: i32, slot: u8) -> Option<Stack> {
    let st = c.st();
    equip_slot(&st.events, id, slot)
}

/// True when the decoded stack is empty (no item / count 0 —
/// `Stack::is_empty`, `packets.rs:23-25`).
pub(super) fn stack_is_empty(st: &Stack) -> bool {
    st.is_empty()
}

/// Last `DATA_DANCING` (index 16) Bool of entity `id` in `ev`, or `None`
/// when the index never synced (default false omitted —
/// `ServerEntity.java` non-default-only pairing).
pub(super) fn last_dancing(ev: &[Event], id: i32) -> Option<bool> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == id => values.iter().find_map(|(k, v)| match v {
            MetaValue::Bool(b) if *k == IDX_DANCING => Some(*b),
            _ => None,
        }),
        _ => None,
    })
}

/// Last `DATA_CAN_DUPLICATE` (index 17) Bool of entity `id` in `ev`, or
/// `None` when the index never synced (default true omitted).
pub(super) fn last_can_duplicate(ev: &[Event], id: i32) -> Option<bool> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == id => values.iter().find_map(|(k, v)| match v {
            MetaValue::Bool(b) if *k == IDX_CAN_DUPLICATE => Some(*b),
            _ => None,
        }),
        _ => None,
    })
}

/// `Client`-side convenience wrapper of [`last_dancing`] over the events the
/// client has seen (fresh read).
pub(super) fn dancing_now(c: &Client, id: i32) -> Option<bool> {
    let st = c.st();
    last_dancing(&st.events, id)
}

/// `Client`-side convenience wrapper of [`last_can_duplicate`] over the
/// events the client has seen (fresh read).
pub(super) fn can_duplicate_now(c: &Client, id: i32) -> Option<bool> {
    let st = c.st();
    last_can_duplicate(&st.events, id)
}

/// Self-check: the wire indices and cooldown constant the scenarios assert.
#[test]
fn edge_tax_land_allay_support_self_check() {
    // Allay.defineSynchedData order after Entity(0-7)+LivingEntity(8-14)+
    // Mob(15): DANCING then CAN_DUPLICATE.
    assert_eq!((IDX_DANCING, IDX_CAN_DUPLICATE), (16, 17));
    // EquipmentSlot.MAINHAND network id.
    assert_eq!(EQUIP_MAINHAND, 0);
    // Allay.DUPLICATION_COOLDOWN_TICKS.
    assert_eq!(DUPLICATION_COOLDOWN_TICKS, 6000);
}
