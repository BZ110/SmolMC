//! `entities::edge_tax_decoration_armorstand_flags` — runtime armor-stand
//! flag toggles (client-flags byte) and the marker no-gravity negative.
//! Status: **Awaiting validation**. Feasibility trace, exclusions and dedup
//! in `edge_tax_decoration_armorstand_support.rs`.
//!
//! SmolMC note (UNMASK U1, 2026-12-20): the uniform `commands.summon.failed`
//! setup mask is RETIRED — `armor_stand` is rostered (mobs.rs:157/:210) and
//! `/summon` succeeds; both legs below stay RED as genuine defects (AS-01
//! selector gap / AS-02 no gravity — area doc); stock witnesses re-verified
//! exact first.

use super::edge_drops_support::{dual, track};
use super::edge_spawn_support::{Env, NOON, ok, setup, summon};
use super::edge_sync_support::{data_packets, quiet, wait};
use super::edge_tax_decoration_armorstand_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::MetaValue;

/// VANILLA: `world/entity/decoration/ArmorStand.java` `defineSynchedData`
/// (:143-152) defines `DATA_CLIENT_FLAGS` (BYTE, default 0) first among its
/// own accessors; `setSmall`(:503-505) / `setShowArms`(:511-513) /
/// `setNoBasePlate`(:519-521) / `setMarker`(:527-529) each call
/// `entityData.set(DATA_CLIENT_FLAGS, setBit(cur, bit, value))` with bits
/// SMALL=1, SHOW_ARMS=4, NO_BASEPLATE=8, MARKER=16 (:74-77) and
/// `setBit`(:535-543) = OR to set / AND-NOT to clear.
/// `/data merge entity` (`server/commands/data/DataCommands.java:445-463`)
/// merges into the save tag and `EntityDataAccessor.setData`
/// (`server/commands/data/EntityDataAccessor.java:41-49`) runs
/// `Entity.load` → `ArmorStand.readAdditionalSaveData`(:174-185) → the
/// setters; `SynchedEntityData.set`(:65-75) marks only the changed accessor
/// dirty and the tracker flushes `packDirty()` (dirty values in id order,
/// `SynchedEntityData.java:81-101`) as one SetEntityData. Re-reading the
/// unchanged save fields (health, poses — `Rotations` is a record,
/// `core/Rotations.java:9`) leaves them non-dirty. Success key
/// `commands.data.entity.modified` (`EntityDataAccessor.java:72-74`); an
/// unchanged merge throws `commands.data.merge.failed`
/// (`DataCommands.java:49,453-454`) and sends nothing.
/// PATH: op operator `/data merge entity <sel> {flag}` → modified reply →
/// SetEntityData(id, [(15, byte)]).
/// EXPECT: the cumulative byte after each merge, exactly one packet per
/// merge containing ONLY index 15: Small→1, +ShowArms→5, +NoBasePlate→13,
/// +Marker→29, Small:0→28, Marker:0→12, ShowArms:0→8, NoBasePlate:0→0;
/// repeating the last clear fails with `commands.data.merge.failed` and no
/// packet.
/// WHY: bit layout from the constants + `setBit`; cumulative because each
/// merge only flips its own bit (OR/AND-NOT on the current byte). Index 15
/// from the class-tree id derivation (support module).
/// DETECTS: wrong bit values or positions, a full metadata dump after a
/// merge (other indices present), a resend of unchanged values, a missing
/// packet, an "unchanged" merge succeeding.
/// LIMITS: frozen stock — the ChunkMap tracker runs while frozen (support
/// module header), so packets arrive without a step; the negative row waits
/// a bounded quiet window before asserting absence. Invisible toggles (shared
/// flags bit 5) are pinned at spawn time by `edge_sync_meta.rs` and not
/// repeated here.
async fn sc_flag_merge_cycle_syncs_client_flags_byte(b: &Backend) {
    let c = setup(
        b,
        Env {
            natural: false,
            time: NOON,
            creative: false,
        },
    )
    .await;
    let s = summon(b, &c, "armor_stand", STAND, "{}").await;

    // Cumulative bit cycle: each row merges one flag flip onto the previous
    // state; the expected byte is the running OR/AND-NOT of the flips.
    let rows: [(&str, i8); 8] = [
        ("{Small:1b}", FLAG_SMALL),
        ("{ShowArms:1b}", FLAG_SMALL | FLAG_SHOW_ARMS),
        (
            "{NoBasePlate:1b}",
            FLAG_SMALL | FLAG_SHOW_ARMS | FLAG_NO_BASEPLATE,
        ),
        (
            "{Marker:1b}",
            FLAG_SMALL | FLAG_SHOW_ARMS | FLAG_NO_BASEPLATE | FLAG_MARKER,
        ),
        (
            "{Small:0b}",
            FLAG_SHOW_ARMS | FLAG_NO_BASEPLATE | FLAG_MARKER,
        ),
        ("{Marker:0b}", FLAG_SHOW_ARMS | FLAG_NO_BASEPLATE),
        ("{ShowArms:0b}", FLAG_NO_BASEPLATE),
        ("{NoBasePlate:0b}", 0),
    ];
    for (nbt, want) in rows {
        let mark = c.mark();
        ok(b, &c, &format!("data merge entity {SEL} {nbt}"), MERGE_OK).await;
        let ev = wait(
            b,
            &c,
            mark,
            10,
            &format!("client-flags byte after {nbt}"),
            |ev| data_packets(ev, s.id).len() == 1,
        )
        .await;
        assert_eq!(
            data_packets(&ev, s.id),
            vec![vec![(DATA_CLIENT_FLAGS, MetaValue::Byte(want))]],
            "merge {nbt}: expected exactly one SetEntityData with only \
             index {DATA_CLIENT_FLAGS} = {want} (running byte after the flip):\n{}",
            quiet(&ev)
        );
    }

    // The state is now byte 0: repeating the last clear changes nothing.
    let mark = c.mark();
    super::edge_spawn_support::exec_fail(
        b,
        &c,
        &format!("data merge entity {SEL} {{NoBasePlate:0b}}"),
        MERGE_UNCHANGED,
    )
    .await;
    b.quiet().await;
    b.quiet().await;
    let ev = c.events_since(mark);
    assert!(
        data_packets(&ev, s.id).is_empty(),
        "an unchanged merge must send no SetEntityData:\n{}",
        quiet(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `ArmorStand.hasPhysics()` (:133-135) = `!isMarker() &&
/// !isNoGravity()`; `travel` (:448-453) runs `super.travel` ONLY when
/// `hasPhysics()`. A marker stand therefore never applies gravity
/// (`Entity.travel`/`LivingEntity.travel` gravity branch) and keeps its
/// position; a normal stand summoned in mid-air falls until its bounding box
/// rests on the ground (`Entity.move`/collision; flat profile: grass block at
/// y 63, top surface y 64 → feet at 64.0). Position-carrying packets
/// (`MoveEntity` deltas, `EntityPositionSync`, `TeleportEntity`) are sent only
/// for entities that moved (`ServerEntity` tracks `needsSync`/position).
/// PATH: summon `{Marker:1b}` at y 66 and a control `{}` at y 66 (same air
/// cell height); 40 bounded ticks; reconstruct each stand's position from
/// its position-carrying packets.
/// EXPECT: the marker stand's reconstructed position stays EXACTLY at the
/// spawn cell for the whole window (only zero-delta resync packets, if
/// any); the control stand's reconstructed position ends within 0.005 of
/// y 64.0 (landed), with at least one downward move.
/// WHY: `travel` no-op is total for markers (no gravity, no input) → zero
/// net displacement; the control proves gravity + entity ticking work in
/// this scenario (positive trigger for the negative). A zero-delta
/// `MoveEntity` is a no-op position resync (stock sends one for the static
/// stand every ~10 ticks), not movement — the track-based assertion
/// tolerates it and fails on any real delta. Delta tolerance for the
/// control: `VecDeltaCodec` quantises each component to 1/4096 (error
/// ≤ 0.5/4096 per packet, ≤ ~8 packets over the fall → ≤ 0.001; 0.005
/// absorbs the landing settle).
/// DETECTS: markers falling (missing `hasPhysics` gate), a normal stand not
/// falling (gravity off), position drift for a static marker.
/// LIMITS: fall damage is irrelevant (2 blocks < 3 safe-fall); the marker
/// dimension branch (`MARKER_DIMENSIONS` 0×0, :66,661-663) has no wire
/// observable (support module exclusions); the periodic zero-delta resync
/// cadence (~10 ticks) is an observation, not a contract — only its
/// no-op-ness is.
async fn sc_marker_stand_ignores_gravity_control_falls(b: &Backend) {
    let c = setup(
        b,
        Env {
            natural: false,
            time: NOON,
            creative: false,
        },
    )
    .await;
    let air = [8.5, 66.0, 0.5];
    let marker = summon(b, &c, "armor_stand", air, "{Marker:1b}").await;
    let ctrl_cell = [12.5, 66.0, 0.5];
    let ctrl = summon(b, &c, "armor_stand", ctrl_cell, "{}").await;
    let mark = c.mark();
    b.tick(40).await;
    let ev = c.events_since(mark);

    // The marker must not be NET-displaced: every position-carrying packet
    // must leave the reconstructed position exactly at the spawn cell. A
    // zero-delta `MoveEntity` is a no-op position resync (stock sends one
    // every ~10 ticks for the static stand), NOT movement; any real delta
    // or teleport drifts the track and fails.
    let marker_track = track(&ev, marker.id, air);
    let drifted: Vec<(u64, [f64; 3])> = marker_track
        .iter()
        .filter(|entry| entry.1 != air)
        .cloned()
        .collect();
    assert!(
        drifted.is_empty(),
        "a marker stand must not move (hasPhysics false → travel no-op); \
         reconstructed positions drifted from {air:?}: {drifted:?}\n{}",
        quiet(&ev)
    );

    let ctrl_track = track(&ev, ctrl.id, ctrl_cell);
    let last_y = ctrl_track.last().map(|(_, p)| p[1]).unwrap_or_else(|| {
        panic!(
            "control stand never moved (gravity must pull a normal stand \
                 down):\n{}",
            quiet(&ev)
        )
    });
    assert!(
        (last_y - 64.0).abs() <= 0.005,
        "control stand must land at y 64.0 (grass top), got {last_y}\n{}",
        quiet(&ev)
    );
    c.assert_healthy();
}

dual! {
    flag_merge_cycle_syncs_client_flags_byte / stock_flag_merge_cycle_syncs_client_flags_byte => sc_flag_merge_cycle_syncs_client_flags_byte();
    marker_stand_ignores_gravity_control_falls / stock_marker_stand_ignores_gravity_control_falls => sc_marker_stand_ignores_gravity_control_falls();
}
