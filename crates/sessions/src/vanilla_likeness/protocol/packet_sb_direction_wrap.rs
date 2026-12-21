//! Serverbound `use_item_on` 0x42 `face` field: vanilla WRAPS any VarInt to
//! `Direction` via `Math.floorMod`, SmolMC REJECTS every value outside
//! `0..=5`. This slice authors the validator-confirmed D6 gate-1 divergence
//! ("real: Direction.java:38 WRAP vs pvp.rs:243 bounded(..,5); recorded, not
//! asserted"). **Awaiting validation** — authored from `unz/` only (MC 26.3,
//! protocol 777). EXPAND mode: test-only, production untouched.
//!
//! Source map (re-verified line-by-line while authoring):
//!
//! - Packet id: `network/protocol/game/GameProtocols.java:62-63`
//!   SERVERBOUND_TEMPLATE registers serverbound packets in order;
//!   `SERVERBOUND_USE_ITEM_ON` is the 67th `addPacket` → id 0x42
//!   (`GamePacketTypes.java:193`), cross-checked against the same-build
//!   datagen `generated/ids.rs:289` `play_sb.USE_ITEM_ON = 0x42` (and the
//!   0x29/0x36 anchors already proven by `pvp.rs` unit tests).
//! - Wire: `network/protocol/game/ServerboundUseItemOnPacket.java:13`
//!   `STREAM_CODEC = StreamCodec.composite(InteractionHand.STREAM_CODEC,
//!   hand, BlockHitResult.STREAM_CODEC, hitResult, ByteBufCodecs.VAR_INT,
//!   sequence)`. `world/phys/BlockHitResult.java:13`: after the packed
//!   BlockPos, `Direction face = Direction.STREAM_CODEC.decode(input)`.
//! - Decode semantics: `core/Direction.java:39`
//!   `STREAM_CODEC = ByteBufCodecs.idMapper(Direction.BY_ID,
//!   Direction::get3DDataValue)`; `network/codec/ByteBufCodecs.java:670-676`
//!   `idMapper.decode = byId.apply(VarInt.read(input))` — ANY signed VarInt,
//!   no validation. `core/Direction.java:38`
//!   `BY_ID = ByIdMap.continuous(Direction::get3DDataValue, values(),
//!   ByIdMap.OutOfBoundsStrategy.WRAP)`; `util/ByIdMap.java` `continuous`
//!   case 1 (WRAP): `sortedValues[Mth.positiveModulo(idx, length)]`;
//!   `util/Mth.java:160-162` `positiveModulo(int, int) = Math.floorMod`.
//!   `core/Direction.java:34,62-66`: `BY_3D_DATA` sorted by `data3d` =
//!   `[DOWN(0), UP(1), NORTH(2), SOUTH(3), WEST(4), EAST(5)]`, length 6.
//!   ⇒ wire face `v` decodes to `BY_3D_DATA[floorMod(v, 6)]`:
//!   6→DOWN, 7→UP, 8→NORTH, 9→SOUTH, 10→WEST, 11→EAST, -1→EAST
//!   (floorMod(-1,6)=5 — NOT `from3DDataValue`'s `abs(-1%6)=1`→UP),
//!   255→SOUTH (255 = 6*42+3).
//! - Handler: `server/network/ServerGamePacketListenerImpl.java:1555-1627`
//!   `handleUseItemOn`. Gates before the observation: `hasClientLoaded()`;
//!   `itemStack.isItemEnabled` — an EMPTY hand passes
//!   (`world/item/ItemStack.java:317-318` `isEmpty() || ...`);
//!   `isWithinBlockInteractionRange(pos, 1.0)`
//!   (`world/entity/player/Player.java:1994-1998`:
//!   `AABB(pos).distanceToSqr(eye) < (blockInteractionRange + 1.0)^2`;
//!   `world/entity/ai/attributes/Attributes.java:19` survival default 4.5
//!   → 30.25 — the adjacent-spawn target below sits at dist² ≈ 2.87);
//!   cursor limit `|location - center| < 1.0000001` per axis (cursor at the
//!   face centre → 0); build-limit `minY ≤ pos.y ≤ maxY`; spawn protection
//!   only sends a message. Then UNCONDITIONALLY, for every accepted packet:
//!   `:1622-1623` `send(ClientboundBlockUpdatePacket(level, pos))` and
//!   `send(ClientboundBlockUpdatePacket(level, pos.relative(direction)))`
//!   — the SECOND update's position encodes the WRAPPED face. No disconnect:
//!   the connection stays open and the handler proceeds.
//!
//! SmolMC side (read-only trace, trigger/behaviour only):
//!
//! - `crates/protocol-777/src/pvp.rs:243` (arm 0x42):
//!   `let face = bounded(&mut r, 5)? as u8;` — `bounded` (`pvp.rs:72-79`)
//!   reads a VarInt and returns `Err(ProtocolError::InvalidLength)` for any
//!   value outside `0..=5`.
//! - `crates/sessions/src/lib.rs:4229-4241` (arena path; `arena` = gameplay
//!   enabled, `lib.rs:2582`; the harness enables it via
//!   `configure_pvp(Config { enabled: spec.pvp, .. })`,
//!   `harness/mod.rs:541-546`): `wire::pvp::decode(&packet).map_err(|error|
//!   ... malformed(error))?` — `malformed` = `io::Error` `InvalidData`
//!   (`lib.rs:83-85`) propagates out of `play`.
//! - The production entry `handle()` would send
//!   `login::disconnect_common(0x20, "Connection exceeded a protocol,
//!   resource or acknowledgement limit.")` on that `InvalidData`
//!   (`lib.rs:2389-2403`; play-cb disconnect id 0x20 per the same-build
//!   datagen `generated/ids.rs:108`). The HARNESS join path does NOT go
//!   through `handle()`: `serve_post_login` calls `service.play(...)`
//!   directly (`harness/mod.rs:1241-1249`), so the observed SmolMC
//!   behaviour under test is a BARE CLOSE (client EOF, no Disconnect
//!   packet) — observed while authoring (`closed="read: unexpected end of
//!   file"`, no decode errors, no Disconnect event). Either way the
//!   client-visible contract diverges: vanilla ACCEPTS + wraps + proceeds
//!   (connection open, two block updates); SmolMC REJECTS and ends the
//!   connection without the handler's block updates. CLASS (a): every
//!   `_smolmc` twin with an out-of-range face is expected RED as a defect
//!   report (DISCREPANCY: vanilla accepts any VarInt face; SmolMC rejects
//!   outside 0..=5).
//!
//! Adjacent findings from the same trace (recorded, NOT sliced — declared
//! uncovered, see the return contract):
//!
//! - `pvp.rs:276-279` (arm 0x29 `player_action`): SmolMC reads face as a raw
//!   `u8` and rejects `face > 5` (`Err(UnexpectedPacket)` → the same
//!   disconnect path). Vanilla `ServerboundPlayerActionPacket.java:32` reads
//!   `Direction.from3DDataValue(input.readUnsignedByte())` —
//!   `core/Direction.java:431-433` `BY_3D_DATA[Mth.abs(data % 6)]`, which
//!   for unsigned bytes 6..255 wraps to `data % 6` (abs is a no-op) and
//!   PROCEEDS. Same reject-vs-wrap divergence class, different mechanism
//!   (unsigned byte, `from3DDataValue`, not VarInt + BY_ID WRAP). Not
//!   sliced here: on the mining path the wrapped value is not observably
//!   used (the destruction packet to OTHER players,
//!   `server/level/ServerLevel.java:1097-1111`, carries no direction), so
//!   the only positive evidence needs a two-client mining fixture that
//!   collides with the spawn-protection radius (SmolMC default 16,
//!   `crates/sessions/src/properties.rs:495`) and the mining area's state
//!   machine — recorded for the parent to dispatch as its own slice.
//! - `pvp.rs:240` (arm 0x42 `hand`): SmolMC `bounded(&mut r, 1)` rejects
//!   hand > 1. Vanilla `world/InteractionHand.java:15-17` uses
//!   `OutOfBoundsStrategy.ZERO` → an out-of-range hand decodes to MAIN_HAND
//!   and the packet PROCEEDS. Same class, different field type (not
//!   Direction); recorded, not sliced.
//!
//! Existing coverage (dedup, read-only): the suite has NO out-of-range
//! direction-face row in the arena decode path — `protocol/` rows use only
//! valid faces (`packet_sb_ignore_paths.rs:318` beacon scenario: face UP=1;
//! `blocks/*` `use_on` helpers: faces 0..5; `packet_sign_editor.rs`: face
//! SOUTH=3). `protocol.md` GMD-01 covers a DIFFERENT mechanism (0x05
//! gamemode id field, `ByIdMap` ZERO strategy + VarInt 5th-byte wrap). The
//! D6 slice (`packet_sb_nonarena_action_bare_close`, mid-fix in another
//! copy) declared this direction-wrap family uncovered; this file owns it.
//! No `Connection exceeded a protocol` disconnect assertion exists anywhere
//! in the suite. No harness delta: `harness::packets::out::use_item_on`
//! takes `face: i32` (arbitrary VarInt, `harness/packets.rs:2258-2277`) and
//! the client models `Cb::BlockUpdate { pos, state }`
//! (`harness/packets.rs:1202-1205`).
//!
//! Uncovered branches (declared, not asserted): the 0x29 family above; the
//! `hand` ZERO-strategy field above; placement of a HELD block item (the
//! two updates are sent with an empty hand too — `ItemStack.java:317-318` —
//! so the fixture-free rows below isolate the decode contract from the
//! placement machinery); `inside`/`worldBorderHit` booleans (never read by
//! the handler); the cursor-limit warn branch (needs a location > 1.0000001
//! from the face centre); `awaitingPositionFromClient != null` (needs a
//! pending server teleport); the 5-byte VarInt high-nibble fault
//! (`VarIntOverflow`, gamemode-slice territory).
//!
//! Status: every test is NEWLY AUTHORED and AWAITING INDEPENDENT VALIDATION.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Event, Spec, fmt_events};

/// Play Disconnect reasons in `events` (plain text), in order.
fn disconnects(events: &[Event]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::Disconnect { reason } => Some(reason.plain()),
            _ => None,
        })
        .collect()
}

/// Block-update positions in `events`, in arrival order.
fn update_positions(events: &[Event]) -> Vec<[i32; 3]> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::BlockUpdate { pos, .. } => Some(*pos),
            _ => None,
        })
        .collect()
}

/// `pos.relative(face)` for the vanilla 3D data values
/// (`core/Direction.java:34` step vectors; `BlockHitResult` direction use at
/// `ServerGamePacketListenerImpl.java:1626`).
fn relative(pos: [i32; 3], face: i32) -> [i32; 3] {
    let d = match face {
        0 => [0, -1, 0],
        1 => [0, 1, 0],
        2 => [0, 0, -1],
        3 => [0, 0, 1],
        4 => [-1, 0, 0],
        _ => [1, 0, 0],
    };
    [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]]
}

/// One 0x42 row: join → freeze → ack the spawn position (vanilla gate
/// `awaitingPositionFromClient == null`,
/// `ServerGamePacketListenerImpl.java:1588`) → SB `use_item_on` with wire
/// hand `h` and face `v` at the grass block adjacent to spawn → bounded
/// wait for the wrapped-face block update OR a close → assert the vanilla
/// contract: exactly one `BlockUpdate` at the clicked block AND at
/// `pos.relative(floorMod(v, 6))`, no Disconnect, connection open.
///
/// VANILLA: `ServerGamePacketListenerImpl.java:1622-1623` sends
///   `ClientboundBlockUpdatePacket(pos)` + `(pos.relative(direction))` for
///   every accepted packet; `direction = BY_3D_DATA[floorMod(v, 6)]`
///   (`Direction.java:38-39` + `ByIdMap.java` WRAP + `Mth.java:160-162`).
///   The `hand` field decodes through `InteractionHand.STREAM_CODEC`
///   (`ServerboundUseItemOnPacket.java:13`), whose BY_ID uses
///   `OutOfBoundsStrategy.ZERO` (`world/InteractionHand.java:15-17` +
///   `util/ByIdMap.java:89-94`: out-of-range → `sortedValues[0]` =
///   MAIN_HAND) — an out-of-range hand PROCEEDS as MAIN_HAND.
/// EXPECT: both updates arrive, no Disconnect, client healthy. SmolMC
///   rejects v outside 0..=5 (`pvp.rs:243`) and h outside 0..=1
///   (`pvp.rs:240`), each → play Err; the harness `serve_post_login` path
///   ends the connection with a bare close (the production `handle()`
///   disconnect packet is bypassed) → RED twins.
/// WHY: `floorMod(v, 6)` — Java floor remainder, negative-safe; the target
///   geometry (adjacent spawn block, cursor at face centre) sits at
///   dist² ≈ 2.87 < 30.25 = (4.5 + 1.0)² (`Player.java:1994-1998`,
///   `Attributes.java:19`), inside the cursor limit (0), inside the build
///   limit, and spawn-protection-independent (both backends report the
///   clicked + relative blocks even when protected: vanilla sends the
///   updates unconditionally, SmolMC's refusal path emits the same two
///   corrections, `replication/environment.rs:168-182`).
/// DETECTS: a reject/`Err` on any VarInt face or hand (the defect under
///   report), a CLAMP or ZERO strategy instead of WRAP for the face,
///   `abs(data % 6)` instead of `floorMod` (the -1 row), a missing/extra
///   block update, a disconnect.
/// LIMITS: empty hand (`ItemStack.java:317-318` passes the enabled gate);
///   join fixture only; bounded 10-tick wait, no sleeps.
async fn scenario_use_item_on_face(b: &Backend, name: &str, hand: i32, v: i32, dir: i32) {
    let c = b.join(name).await;
    b.freeze().await;
    // Ack the spawn position: vanilla's `awaitingPositionFromClient` gate
    // (`ServerGamePacketListenerImpl.java:1588`) must be clear, and the
    // server-side player stands where the client reports.
    let spawn = c.position();
    let fx = spawn[0].floor() as i32;
    let fy = spawn[1].floor() as i32;
    let fz = spawn[2].floor() as i32;
    c.move_to([spawn[0], spawn[1], spawn[2]], true);
    c.send(out::client_tick_end());
    b.quiet().await;
    b.tick(1).await;
    // Target: the grass block beside the player's feet (spawn y-1), one
    // block away — inside every gate above on both backends.
    let pos = [fx + 1, fy - 1, fz];
    let rel = relative(pos, dir);
    let m = c.mark();
    c.send(out::use_item_on(hand, pos, v, [0.5, 0.5, 0.5], false, 50));
    b.until(
        &c,
        10,
        "block update at the wrapped-face position or close",
        |st| {
            st.closed.is_some()
                || st
                    .events
                    .iter()
                    .any(|e| matches!(&e.pkt, Cb::BlockUpdate { pos: p, .. } if *p == rel))
        },
    )
    .await;
    let (closed, decode_errors) = {
        let st = c.st();
        (st.closed.clone(), st.decode_errors.clone())
    };
    let ev = c.events_since(m);
    let updates = update_positions(&ev);
    let n_at = |p: [i32; 3]| updates.iter().filter(|q| **q == p).count();
    assert!(
        disconnects(&ev).is_empty(),
        "vanilla keeps the connection open for use_item_on hand={hand} \
         face={v} (wraps to direction {dir}); got Disconnect(s) {:?}, \
         closed={closed:?}, decode errors={decode_errors:?}:\n{}",
        disconnects(&ev),
        fmt_events(&ev)
    );
    assert_eq!(
        n_at(pos),
        1,
        "vanilla sends exactly one BlockUpdate at the clicked block {pos:?} \
         (ServerGamePacketListenerImpl.java:1622) for hand={hand} face={v}; \
         got block updates at {updates:?}, closed={closed:?} (SmolMC \
         rejects out-of-range wire fields at pvp.rs:240 (hand, ZERO strategy \
         in vanilla) / pvp.rs:243 (face, WRAP strategy in vanilla) and the \
         harness play path ends the connection without the handler's \
         updates):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        n_at(rel),
        1,
        "vanilla sends exactly one BlockUpdate at pos.relative(wrapped \
         direction) = {rel:?} for face={v} → direction {dir} \
         (ServerGamePacketListenerImpl.java:1626, Direction.java:38-39 \
         floorMod WRAP); got block updates at {updates:?}:\n{}",
        fmt_events(&ev)
    );
    assert!(c.st().closed.is_none(), "connection must stay open");
    c.assert_healthy();
}

/// Two consecutive accepted 0x42 packets (face 6 → DOWN, then 7 → UP) must
/// each produce their own pair of block updates at their own wrapped
/// positions, with the connection open throughout: the wrap is a per-packet
/// decode property, not stateful.
///
/// VANILLA: each packet decodes independently
/// (`BlockHitResult.java:13` + `Direction.java:38-39`) and
/// `handleUseItemOn` sends its own two updates
/// (`ServerGamePacketListenerImpl.java:1622-1623`).
/// EXPECT: after packet 1 (seq 50): updates at `pos` and `pos+(0,-1,0)`;
///   after packet 2 (seq 51): updates at `pos` and `pos+(0,1,0)`; no
///   Disconnect; client healthy.
/// WHY: sequence numbers stay fresh for SmolMC's block-sequence gate
///   (`replication/combat.rs:5244`); vanilla has no sequence gate here.
/// DETECTS: a one-shot/wrapped-state misimplementation, a stale-sequence
///   drop, a disconnect between packets.
/// LIMITS: empty hand; join fixture; bounded waits, no sleeps.
async fn scenario_use_item_on_face_sequential(b: &Backend) {
    let c = b.join("DirWrapSeq").await;
    b.freeze().await;
    let spawn = c.position();
    let fx = spawn[0].floor() as i32;
    let fy = spawn[1].floor() as i32;
    let fz = spawn[2].floor() as i32;
    c.move_to([spawn[0], spawn[1], spawn[2]], true);
    c.send(out::client_tick_end());
    b.quiet().await;
    b.tick(1).await;
    let pos = [fx + 1, fy - 1, fz];
    let down = relative(pos, 0);
    let up = relative(pos, 1);
    let m = c.mark();
    c.send(out::use_item_on(0, pos, 6, [0.5, 0.5, 0.5], false, 50));
    b.until(
        &c,
        10,
        "first wrapped-face update (face 6 → DOWN) or close",
        |st| {
            st.closed.is_some()
                || st
                    .events
                    .iter()
                    .any(|e| matches!(&e.pkt, Cb::BlockUpdate { pos: p, .. } if *p == down))
        },
    )
    .await;
    c.send(out::use_item_on(0, pos, 7, [0.5, 0.5, 0.5], false, 51));
    b.until(
        &c,
        10,
        "second wrapped-face update (face 7 → UP) or close",
        |st| {
            st.closed.is_some()
                || st
                    .events
                    .iter()
                    .any(|e| matches!(&e.pkt, Cb::BlockUpdate { pos: p, .. } if *p == up))
        },
    )
    .await;
    let ev = c.events_since(m);
    let updates = update_positions(&ev);
    assert!(
        disconnects(&ev).is_empty(),
        "sequential out-of-range faces must keep the connection open; got \
         {:?}:\n{}",
        disconnects(&ev),
        fmt_events(&ev)
    );
    assert!(
        updates.contains(&down),
        "face 6 must update pos.relative(DOWN) = {down:?}; got {updates:?}"
    );
    assert!(
        updates.contains(&up),
        "face 7 must update pos.relative(UP) = {up:?}; got {updates:?}"
    );
    assert!(c.st().closed.is_none(), "connection must stay open");
    c.assert_healthy();
}

// ---- registration ------------------------------------------------------------
//
// Paired `smolmc` (normal suite) and `stock` (`#[ignore]`, live vanilla 26.3)
// tests from one shared scenario body, mirroring `packet_sb_cookie.rs`. The
// contract diverges (vanilla wraps + proceeds; SmolMC rejects outside 0..=5
// at pvp.rs:243 and the harness play path bare-closes the connection), so
// every `_smolmc` twin with an out-of-range face is expected RED as a defect
// report. The in-range control (face 0) and the sequential row are expected
// GREEN on both.

macro_rules! dirwrap_pair {
    ($smolmc:ident, $stock:ident, $scenario:path, ($($arg:expr),* $(,)?)) => {
        #[tokio::test(start_paused = true)]
        async fn $smolmc() {
            let b = Backend::smolmc(Spec::survival()).await;
            $scenario(&b, $($arg),*).await;
        }
        #[tokio::test]
        #[ignore = "needs the stock 26.3 reference server"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            $scenario(&b, $($arg),*).await;
        }
    };
}

// Control: face 0 is in range — bounded accepts it on SmolMC, and vanilla's
// wrap of 0 is the identity. Pins the setup (two updates, open connection).
dirwrap_pair!(
    use_item_on_face_0_control_accepted_smolmc,
    use_item_on_face_0_control_accepted_stock,
    scenario_use_item_on_face,
    ("DirWrapCtrl", 0, 0, 0)
);
// In-range MAX boundary: face 5 (EAST) is the last value bounded(5) accepts
// and floorMod keeps — pins the exact threshold from the in-range side
// (the mutation control for bounded(5) → bounded(4)).
dirwrap_pair!(
    use_item_on_face_5_in_range_max_accepted_smolmc,
    use_item_on_face_5_in_range_max_accepted_stock,
    scenario_use_item_on_face,
    ("DirWrap5", 0, 5, 5)
);
// 6 → floorMod(6, 6) = 0 → DOWN: identical to the control (wrap equivalence).
dirwrap_pair!(
    use_item_on_face_6_wraps_to_down_smolmc,
    use_item_on_face_6_wraps_to_down_stock,
    scenario_use_item_on_face,
    ("DirWrap6", 0, 6, 0)
);
// 7 → 1 → UP.
dirwrap_pair!(
    use_item_on_face_7_wraps_to_up_smolmc,
    use_item_on_face_7_wraps_to_up_stock,
    scenario_use_item_on_face,
    ("DirWrap7", 0, 7, 1)
);
// 8 → 2 → NORTH.
dirwrap_pair!(
    use_item_on_face_8_wraps_to_north_smolmc,
    use_item_on_face_8_wraps_to_north_stock,
    scenario_use_item_on_face,
    ("DirWrap8", 0, 8, 2)
);
// 9 → 3 → SOUTH.
dirwrap_pair!(
    use_item_on_face_9_wraps_to_south_smolmc,
    use_item_on_face_9_wraps_to_south_stock,
    scenario_use_item_on_face,
    ("DirWrap9", 0, 9, 3)
);
// 10 → 4 → WEST.
dirwrap_pair!(
    use_item_on_face_10_wraps_to_west_smolmc,
    use_item_on_face_10_wraps_to_west_stock,
    scenario_use_item_on_face,
    ("DirWrap10", 0, 10, 4)
);
// 11 → 5 → EAST.
dirwrap_pair!(
    use_item_on_face_11_wraps_to_east_smolmc,
    use_item_on_face_11_wraps_to_east_stock,
    scenario_use_item_on_face,
    ("DirWrap11", 0, 11, 5)
);
// -1 (5-byte VarInt FF FF FF FF 0F) → floorMod(-1, 6) = 5 → EAST. Discriminates
// floorMod from `from3DDataValue`'s `abs(data % 6)` (= 1 → UP).
dirwrap_pair!(
    use_item_on_face_minus_1_wraps_to_east_smolmc,
    use_item_on_face_minus_1_wraps_to_east_stock,
    scenario_use_item_on_face,
    ("DirWrapNeg1", 0, -1, 5)
);
// 255 → floorMod(255, 6) = 3 → SOUTH (largest single-byte face).
dirwrap_pair!(
    use_item_on_face_255_wraps_to_south_smolmc,
    use_item_on_face_255_wraps_to_south_stock,
    scenario_use_item_on_face,
    ("DirWrap255", 0, 255, 3)
);
// Out-of-range HAND on the same in-range geometry (face 3 → SOUTH, hand 2):
// vanilla's InteractionHand BY_ID uses OutOfBoundsStrategy.ZERO
// (world/InteractionHand.java:15-17 + util/ByIdMap.java:89-94) → hand 2
// decodes to sortedValues[0] = MAIN_HAND and the handler PROCEEDS: the two
// block updates arrive and the connection stays open (the wrapped-face
// position is the non-vacuous single-client positive observable). SmolMC's
// bounded(1) at pvp.rs:240 rejects it → bare close. Same MISSING/DISCREPANCY
// family as the face rows but a DIFFERENT field and arm-line.
dirwrap_pair!(
    use_item_on_hand_2_out_of_range_accepted_smolmc,
    use_item_on_hand_2_out_of_range_accepted_stock,
    scenario_use_item_on_face,
    ("DirWrapHand2", 2, 3, 3)
);
// Out-of-range hand, negative VarInt: same ZERO strategy; pins the sign side
// of the ZERO path (SmolMC bounded(1) rejects negatives too).
dirwrap_pair!(
    use_item_on_hand_minus_1_out_of_range_accepted_smolmc,
    use_item_on_hand_minus_1_out_of_range_accepted_stock,
    scenario_use_item_on_face,
    ("DirWrapHandNeg1", -1, 3, 3)
);
// Interaction: two consecutive out-of-range faces, each wrapped per packet.
dirwrap_pair!(
    use_item_on_face_sequential_rows_wrap_per_packet_smolmc,
    use_item_on_face_sequential_rows_wrap_per_packet_stock,
    scenario_use_item_on_face_sequential,
    ()
);
