//! `edge_tax_bat` support — the uniform setup mask (ENT-edge_bat-01) for
//! the bat slice, the probe-gated wire-index inventory, the row readers
//! and the pure self-check. Scenarios live in `edge_tax_bat_state.rs` /
//! `edge_tax_bat_combat.rs`, each with its own VANILLA/PATH/EXPECT/WHY/
//! DETECTS/LIMITS block. Status: AWAITING VALIDATION.
//!
//! All paths below are relative to `unz/net/minecraft/` unless marked.
//!
//! # Reachability (the uniform setup mask)
//!
//! SmolMC has no bat surface: the CURRENT `MobKind` roster
//! (`replication/mobs.rs:44-99` — cow/pig/sheep/wolf/zombie/husk/... with
//! NO `Bat`) makes `/summon bat` reply `commands.summon.failed`
//! (`commands/handlers.rs:1225`/`:1350` at integration main), and the control API refuses too.
//! Every row is therefore a stock-only witness + the uniform mask
//! [`require_bat_surface`]. Note (contrast the cube family): the bat IS
//! peaceful-allowed — the `EntityTypes.java:169` builder chain never
//! calls `.notInPeaceful()` (`EntityType.java:528` `Builder.of` defaults
//! `allowedInPeaceful = true`; `:657-660` is the opt-out) — so the
//! refusal is purely roster-based.
//!
//! # Wire-index inventory (declaration order of `SynchedEntityData.defineId`;
//! PROBE-GATED per the bat-scout Q1 ruling — evidence
//! `.agent-state/agent/runs/bat-gates/witnesses/probe-round2-*`,
//! probe-nt58l5n0 stock 4/4 green)
//!
//! - Entity 0-7 (`Entity.java:257/:265-271`), LivingEntity 8-14
//!   (`LivingEntity.java:184-190`; HEALTH 9 FLOAT default 1.0F `:331`),
//!   Mob 15 MOB_FLAGS (`Mob.java:103/:310`, NoAI = bit 0 `:104`).
//! - `AmbientCreature extends Mob` (`ambient/AmbientCreature.java:7` —
//!   the WHOLE class: ctor + `canBeLeashed() = false`; defines NO synched
//!   data). The bat does NOT pass through AgeableMob/Animal →
//!   **Bat DATA_ID_FLAGS = 16** BYTE default 0 (`Bat.java:35/:59`;
//!   FLAG_RESTING = bit 0 `:36`).
//! - DATA_ID_FLAGS is a **BYTE** accessor: every 16-value is
//!   `MetaValue::Byte`, NEVER `Bool` (the readers below enforce the
//!   discipline).
//!
//! # D-ledger (probe-red re-derivations; full history in the probe file
//! headers)
//!
//! - **B-D1 (spawn rest)**: `SummonCommand` ALWAYS loads through
//!   `EntityType.loadEntityRecursive` with a copied tag (the no-NBT
//!   overloads pass `new CompoundTag()` — `SummonCommand.java:42/:44`),
//!   so `readAdditionalSaveData` (`Bat.java:211-214`) runs for EVERY
//!   summon: `set(DATA_ID_FLAGS, getByteOr("BatFlags", 0))` OVERWRITES
//!   the ctor's `setResting(true)` (`Bat.java:45-47`). Absent/`0b`
//!   `BatFlags` = AWAKE at spawn; ONLY `BatFlags:1b` rests. (Round-1
//!   probe-red: all four witnesses paired idx-16 `Byte(0)` where the
//!   memo derived resting-1.)
//! - **B-D2 (row shape)**: the pairing snapshot carries NON-DEFAULT values
//!   only (`ServerEntity.java:97` `getNonDefaultValues`; `:331-341`
//!   `sendPairingData` does NOT clear dirty); the first `sendChanges`
//!   re-sends every still-dirty index via `packDirty` (`:410-417`) —
//!   including values EQUAL to the default. Health 6.0 pairs TWICE
//!   (pairing + dirty resend — the same law `edge_phys_support::healths`
//!   documents).
//! - **B-D3 (tick order)**: an entity added between ticks first ticks on
//!   the NEXT tick (round-2 stock trace: pairing + resend at t75, wake
//!   1025 + the 16→0 transition BOTH at t76 — `ServerLevel.tick`'s
//!   chunkMap phase precedes the entities phase, `ServerLevel.java:28-29/
//!   :406+`).
//!
//! # Exclusions (mechanism wording)
//!
//! - **B5 FLAP**: NOT wire-observable.
//!   `ClientboundGameEventPacket.write` sends the packet **Type** enum
//!   (fixed ids 0-13, `ClientboundGameEventPacket.java:13-26`), NOT the
//!   game_event registry id; `GameEvent.FLAP` (registry index 24 per
//!   `generated/ids.rs`) reaches only the `GameEventDispatcher` listeners
//!   (sculk sensor / vibration — `VibrationSystem.java:42`) + debug
//!   renderers; NO packet path exists. `Entity.processFlappingMovement`
//!   (`Entity.java:1113-1121`) therefore has no wire contract to assert.
//! - **B9 ambient cadence**: excluded — the ambient roll
//!   `nextInt(1000) < ambientSoundTime++` (`Mob.java:327-330`, interval
//!   80 `:313-315`, reset `:341-343`) is server-side RNG with no
//!   pre-state, so a bounded-window assertion carries ~0.99^N per-tick
//!   flake probability with no derivable exact tick. The resting
//!   suppression (`Bat.java:73-75` returns null while resting) is
//!   covered indirectly by the resting scenes (no ambient sound while
//!   resting).

use crate::vanilla_likeness::harness::Event;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};

/// Bat DATA_ID_FLAGS (probe-gated; B-D1/B-D2): BYTE, FLAG_RESTING bit 0.
pub(super) const BAT_FLAGS: u8 = 16;
/// LivingEntity HEALTH (FLOAT, default 1.0F; the bat max is 6.0 —
/// `Bat.java:98-100`).
pub(super) const LE_HEALTH: u8 = 9;
/// Mob MOB_FLAGS (NoAI bit 0 — `Mob.java:104`).
pub(super) const MOB_FLAGS: u8 = 15;
/// `LevelEvent.java:27` `SOUND_BAT_LIFTOFF` — the wake event
/// (`Bat.java:147/:153`).
pub(super) const LIFTOFF: i32 = 1025;
/// The bat max health (`Bat.java:98-100` `MAX_HEALTH` 6.0) — the health
/// law baseline (idx-9 pairs 6.0 twice per B-D2).
pub(super) const BAT_MAX_HEALTH: f32 = 6.0;

/// The uniform setup mask (ENT-edge_bat-01).
pub(super) fn require_bat_surface(b: &Backend, what: &str) {
    if !b.is_stock() {
        panic!(
            "SETUP MASK (ENT-edge_bat-01): edge_tax_bat {what} — SmolMC has \
             no bat surface: /summon has no bat MobKind (replication/mobs.rs \
             roster; commands/handlers.rs:1225/:1350 — other kinds reply \
             commands.summon.failed), and the control API refuses too; the \
             vanilla contract asserted below is stock-witnessed only"
        );
    }
}

/// The idx-16 rows of `id` as (tick, value). BYTE discipline: values are
/// `MetaValue::Byte` (DATA_ID_FLAGS is a BYTE accessor — NEVER Bool).
pub(super) fn bat_flags_rows(ev: &[Event], id: i32) -> Vec<(u64, MetaValue)> {
    super::edge_tax_equine_support::meta_reports(ev, id, BAT_FLAGS)
}

/// The idx-9 health rows of `id` as (tick, health).
pub(super) fn bat_health_rows(ev: &[Event], id: i32) -> Vec<(u64, f32)> {
    super::edge_phys_support::meta_floats(ev, id, LE_HEALTH)
}

/// The `Cb::DamageEvent` rows of victim `id` as (tick, source_type,
/// cause, direct).
pub(super) fn bat_damage_rows(ev: &[Event], id: i32) -> Vec<(u64, i32, i32, i32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::DamageEvent {
                id: d,
                source_type,
                cause,
                direct,
                ..
            } if *d == id => Some((e.tick, *source_type, *cause, *direct)),
            _ => None,
        })
        .collect()
}

/// Pure self-check (runs on BOTH backends — no server): the index-chain
/// arithmetic, the flag bits, the health ladder and the voice-pitch band.
#[test]
fn edge_tax_bat_support_self_check() {
    // Index chain: Entity 8 + LivingEntity 7 + Mob 1 = Bat DATA_ID_FLAGS 16
    // (AmbientCreature defines none — ambient/AmbientCreature.java).
    let living_base = 8; // Entity defines 0-7 (Entity.java:257/:265-271)
    let mob_base = living_base + 7; // LivingEntity 8-14 (LivingEntity.java:184-190) → Mob is 15
    assert_eq!(mob_base, 15);
    assert_eq!(mob_base + 1, BAT_FLAGS as usize);
    assert_eq!(LE_HEALTH, 9);
    assert_eq!(MOB_FLAGS, 15);
    // Flag bits: FLAG_RESTING = bit 0 (Bat.java:36); NoAI = bit 0
    // (Mob.java:104).
    assert_eq!(1u8 << 0, 1);
    // Health ladder: bat max 6.0 (Bat.java:98-100 — createAttributes adds
    // MAX_HEALTH on the Mob attrs; NO ATTACK_DAMAGE override, so a bare
    // punch is the 1.0 base); first post-hit sync 5.0; a diamond sword
    // (7) >= 6 → one-hit kill.
    assert_eq!(BAT_MAX_HEALTH, 6.0);
    assert_eq!(BAT_MAX_HEALTH - 1.0, 5.0);
    assert!(7.0 >= BAT_MAX_HEALTH);
    // Voice-pitch band: adult getVoicePitch (0.8, 1.2) open
    // (LivingEntity.java:2457-2459) × the bat 0.95 (Bat.java:67-70) =
    // (0.76, 1.14) — an OPEN band (both ends reachable).
    let lo = 0.8f32 * 0.95;
    let hi = 1.2f32 * 0.95;
    assert!(
        (lo - 0.76).abs() < 1e-6 && (hi - 1.14).abs() < 1e-6,
        "voice band {lo}..{hi}"
    );
}
