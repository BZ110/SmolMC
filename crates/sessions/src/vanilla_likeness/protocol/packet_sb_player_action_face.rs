//! PAF — 0x29 `player_action` FACE-WRAP divergence (slice `prot-actionface`).
//! **Awaiting validation** — authored from `unz/` only (MC 26.3, protocol
//! 777). EXPAND mode: test-only, production untouched. Base revision
//! `ec5dacd08480fc9b260d0530e9b6ff8a7cb552ba`.
//!
//! PRE-RUN CLASSIFICATION (source-derived before execution): EXPECTED —
//! SmolMC: 18 reds, all at the liveness assertion ("must NOT close"). On the
//! arena path (`Spec::survival()` → `configure_pvp(enabled = true)` → arena
//! gate ON, `crates/sessions/src/lib.rs:2582` shape) every 0x29 frame goes
//! through `wire::pvp::decode` (`lib.rs:4231`), whose 0x29 arm REJECTS
//! `face > 5` (`protocol-777/src/pvp.rs:276-279` `Err(UnexpectedPacket)`)
//! BEFORE the action match; the error becomes `malformed(error)`
//! (`lib.rs:4231-4237`, `lib.rs:84-86` `io::ErrorKind::InvalidData`) →
//! BARE close with NO Disconnect packet (same no-reason class as
//! PLY-01/CFG-03/SBI-01/D6). Stock: 18 green witnesses — vanilla has NO
//! face validation anywhere on this path, so the connection is kept for
//! every byte 0..255; the 8 START_DESTROY rows additionally prove the
//! wrapped VALUE positively via the per-tick `ClientboundLevelEventPacket`
//! (kind 2019, data = wrapped-direction ordinal — see the Recipients
//! bullet below, gate-1 F-1 correction).
//!
//! Vanilla contract (re-verified cite-by-cite against `unz/` while authoring):
//! - Wire: `network/protocol/game/ServerboundPlayerActionPacket.java:29-34`
//!   decoder — `readEnum(Action)` (VarInt ordinal,
//!   `network/FriendlyByteBuf.java:404-405`; enum order
//!   `ServerboundPlayerActionPacket.java:70`: START_DESTROY_BLOCK=0,
//!   CHANGE_DESTROY_DIRECTION=1, ABORT_DESTROY_BLOCK=2, STOP_DESTROY_BLOCK=3,
//!   DROP_ALL_ITEMS=4, DROP_ITEM=5, RELEASE_USE_ITEM=6,
//!   SWAP_ITEM_WITH_OFFHAND=7, STAB=8), `readBlockPos()` (packed long),
//!   **`Direction.from3DDataValue(input.readUnsignedByte())` (:32)**,
//!   `readVarInt()` sequence. The face field is ONE UNSIGNED BYTE — 0..255
//!   all decode without error.
//! - Wrap: `core/Direction.java:431-432`
//!   `from3DDataValue(data) = BY_3D_DATA[Mth.abs(data % BY_3D_DATA.length)]`;
//!   `BY_3D_DATA` (:62-66) sorts VALUES by `data3d` and this build assigns
//!   DOWN=0, UP=1, NORTH=2, SOUTH=3, WEST=4, EAST=5 (enum declarations :34,
//!   constructor :75-84, `get3DDataValue` :179-181), so BY_3D_DATA is the
//!   identity order and the residue map is: 6→DOWN, 7→UP, 8→NORTH,
//!   9→SOUTH, 10→WEST, 11→EAST, 128 (128 = 6·21+2)→NORTH, 255
//!   (255 = 6·42+3)→SOUTH. `readUnsignedByte` is always ≥ 0 so `Mth.abs`
//!   is a no-op and `data % 6 ∈ 0..5` always — the wrap can NEVER throw and
//!   the packet ALWAYS proceeds to the handler.
//! - Handler: `server/network/ServerGamePacketListenerImpl.java:1458-1520`
//!   `handlePlayerAction` — `hasClientLoaded()` gate, `resetLastActionTime()`,
//!   action switch. NO validation of `packet.getDirection()` on ANY branch;
//!   the destruction cases (:1508-1515) call
//!   `player.gameMode.handleBlockBreakAction(pos, action, packet.getDirection(),
//!   maxY, sequence)` then `ackBlockChangesUpTo(sequence)`.
//!   `server/level/ServerPlayerGameMode.java:176+` stores the direction
//!   (`destroyDirection = direction` :235 START, :243 CHANGE); it is NOT
//!   echoed by `destroyBlockProgress`, but the per-tick progress event
//!   (next bullet) DOES carry `destroyDirection.ordinal()` to the actor.
//! - Recipients (gate-1 F-1 correction — TWO paths, not one):
//!   `server/level/ServerLevel.java:1097-1111` `destroyBlockProgress` sends
//!   `ClientboundBlockDestructionPacket` ONLY to `player.getId() != id`
//!   (actor EXCLUDED). The SECOND path INCLUDES the actor: while
//!   `isDestroyingBlock` and the block is not air, EVERY
//!   `ServerPlayerGameMode.tick():134-152` calls
//!   `this.level.levelEvent((Entity) null, event, this.destroyPos,
//!   this.destroyDirection.ordinal())` (:151, UNCONDITIONAL within the
//!   non-air branch — outside the `lastSentState` guard of
//!   `incrementDestroyProgress`); `ServerLevel.levelEvent:1173-1183`
//!   (source not a Player → `player = null`) →
//!   `PlayerList.broadcast:670-685` (`player != except` with `except = null`
//!   INCLUDES the actor; distance ≈1.6 ≪ range 64) →
//!   `ClientboundLevelEventPacket(type, pos, data, false)` — wire = BE i32
//!   kind + packed-long pos + BE i32 data + bool
//!   (`ClientboundLevelEventPacket.java:23-34`), decoded by the harness as
//!   `Cb::LevelEvent{kind,pos,data,global}` (`harness/packets.rs:1282-1287`,
//!   decode `:1811-1816`). Kind selection (`ServerPlayerGameMode.java:144-
//!   147`): `ticksSpentDestroying % 4 == 0 → 2020 else 2019`; ORDERING:
//!   `MinecraftServer.tickChildren:1185+` runs `level.tick` (→
//!   `ServerPlayer.tick:667` → `gameMode.tick:118-119` `++gameTicks`) BEFORE
//!   `tickConnection` (:1234-1235 → `ServerConnectionListener.tick:167+` →
//!   `Connection.tick:385-386` flushQueue → `handlePlayerAction` → START
//!   sets `destroyProgressStart = gameTicks` :213), so the FIRST event lands
//!   on the NEXT tick with `ticksSpentDestroying = 1` → **kind 2019** (2020
//!   would need `% 4 == 0` → ≥4 ticks — outside this slice's bounded
//!   window). `data` = `destroyDirection.ordinal()` = the WRAPPED residue
//!   (this build: ordinal == data3d == residue, `Direction.java:34`). The
//!   8 START_DESTROY stock rows therefore assert a
//!   `LevelEvent{kind:2019, pos:target, data:residue, global:false}` —
//!   positive single-client proof of the wrapped VALUE. The event COUNT in
//!   the window is timing-dependent (1-2, netty delivery vs step) —
//!   existence + exact fields are asserted, NOT the count. The five
//!   action-sweep branches (STOP/DROP/RELEASE/SWAP/STAB) never set
//!   `isDestroyingBlock` → genuinely NO tick path → liveness-only is the
//!   honest contract THERE (SBI-02 precedent).
//! - Spawn protection: START_DESTROY_BLOCK reaches the range gate
//!   (`ServerPlayerGameMode.java:177`) first; at :190-191
//!   `isUnderSpawnProtection` → `sendSpawnProtectionMessage(pos)` (a chat
//!   message to the actor). The stock reference profile sets
//!   `spawn-protection=0`
//!   (REFERENCE.md server.properties overrides); the liveness predicate is
//!   unaffected and the START-row LevelEvent assertion carries only
//!   kind/pos/data/global — a possible system chat message cannot flip
//!   them.
//!
//! SmolMC trace (read-only; classifies the reds BEFORE running):
//! - arena path: `lib.rs:4224-4237` — 0x29 is in the act-only list
//!   (`lib.rs:4225-4227`, `link.act(now)`, no wire), then
//!   `wire::pvp::decode(&packet).map_err(|error| malformed(error))?`.
//! - `protocol-777/src/pvp.rs:272-294` 0x29 arm: action `bounded(8)`, pos
//!   packed long, `let face = r.byte()?; if face > 5 { return
//!   Err(E::UnexpectedPacket) }` (:276-279) — REJECTS before the action
//!   match (:281-293), so ALL nine action values are equally rejected for
//!   any face byte 6..=255.
//! - Error mapping: `malformed` = `io::Error::new(InvalidData, error)`
//!   (`lib.rs:84-86`); the serve loop returns it with NO Disconnect packet
//!   sent (the Disconnect send sites `lib.rs:4288-4294` + `:4312` belong to
//!   the `play::decode` branch, which 0x29 never reaches in arena mode; the
//!   `pvp::decode` branch has no Disconnect send at all).
//! - Non-arena twin (recorded, NOT re-sliced): `protocol-777/src/play.rs:
//!   168-177` 0x29 arm also rejects `direction > 5` → same bare-close class
//!   (D6 territory).
//!
//! Dedup (read-only inventory at base revision):
//! - Valid-face 0x29 coverage is arena-existing: `blocks/util.rs:104-110`
//!   (START/STOP/ABORT with face WEST), `blocks/mining_matrix.rs`,
//!   `blocks/families_catalog.rs:144,198,205,277,279`,
//!   `blocks/placement_matrix.rs:159,168`, `blocks/mechanics_deep.rs:263`,
//!   `blocks/fluids.rs:375`, `blocks/redstone.rs:410,422` (DROP_ITEM face
//!   DOWN), `combat/pvp_spear.rs:37` (STAB face 0),
//!   `combat/pvp_riptide.rs:90` + `combat/edge_proj2_team.rs:211` +
//!   `combat/edge_targets_stands.rs:284` + `combat/pvp_scoreboard.rs:263`
//!   (RELEASE_USE_ITEM face 0), `combat/edge_melee_charge.rs:308` (SWAP face
//!   0). NONE sends an out-of-range face — the suite-wide grep for 0x29 with
//!   face > 5 found nothing.
//! - `protocol/packet_sb_nonarena_action_bare_close.rs` (D6) covers the
//!   NON-ARENA bare-close transport class for 0x12/0x1a/0x22/0x42/0x43 —
//!   0x29 is NOT among them; its header records the 0x42 Direction WRAP
//!   divergence as out-of-scope for the fault-class owner.
//! - The 0x42 `use_item_on` face/hand wrap is owned by the dir-wrap slice
//!   (`protocol/packet_sb_direction_wrap.rs`, a DIFFERENT file/copy) — this
//!   slice is 0x29 only; no overlap.
//! - Harness encoder `harness/packets.rs:2250-2254` `out::player_action`
//!   matches the vanilla codec exactly (VarInt enum ordinal, packed-long
//!   BlockPos, single BYTE face — `ServerboundPlayerActionPacket.java:36-41`
//!   writer, VarInt sequence); used directly, NO local codec needed.
//!
//! Uncovered branches (declared, not asserted):
//! - CHANGE_DESTROY_DIRECTION (1), ABORT_DESTROY_BLOCK (2), DROP_ALL_ITEMS
//!   (4): same 0x29 decode arm and same face gate on SmolMC; on vanilla they
//!   are variants of the covered destruction/drop branches (CHANGE/ABORT run
//!   `ServerPlayerGameMode.java:243/:269-286`, DROP_ALL runs the same
//!   `ServerPlayer.drop(true)` path, `ServerGamePacketListenerImpl.java:
//!   1502-1506`). Not re-sliced to keep the matrix bounded.
//! - Positive effect of the WRAPPED value: asserted on the 8 START_DESTROY
//!   rows (per-tick `LevelEvent{2019, data: ordinal}` — Recipients bullet).
//!   Genuinely NOT observable and therefore NOT asserted: the wrapped value
//!   on the five action-sweep branches (no `isDestroyingBlock` → no tick
//!   path) and the `destroyBlockProgress` broadcast (actor excluded,
//!   `ServerLevel.java:1097-1111`). The 2020 kind variant needs
//!   `ticksSpentDestroying % 4 == 0` (≥4-tick window) — uncovered by this
//!   slice's bounded 3 ticks.
//! - Face values 0..5 (valid) with their exact direction semantics:
//!   arena-existing mining coverage (dedup list above).
//! - Action VarInt out-of-range (9..): vanilla `readEnum` would index past
//!   the 9 constants and throw during body decode — a DIFFERENT fault class
//!   (decode-level, like the `packet_sb_ignore_paths.rs` beacon rows), not
//!   the face-wrap contract. Not re-sliced.
//! - Sequence bounds (`bounded(i32::MAX)`) and position packing: outside the
//!   face field under test.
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

/// Shared scenario: an out-of-range face byte on a bounded action set must
/// keep the connection on BOTH backends (vanilla wraps via
/// `Direction.from3DDataValue`, `core/Direction.java:431-432`; the handler
/// has no face validation, `ServerGamePacketListenerImpl.java:1458-1520`).
/// The START_DESTROY rows (`level_event` = `Some`) ALSO prove the wrapped
/// value positively: the per-tick destroy-progress event
/// (`ServerPlayerGameMode.tick():134-152` → `levelEvent:151`, data =
/// `destroyDirection.ordinal()`) reaches the actor via
/// `ServerLevel.levelEvent:1173-1183` (source=null) →
/// `PlayerList.broadcast:670-685` (`except = null` INCLUDES the actor) as
/// `ClientboundLevelEventPacket(2019, pos, data, false)` — kind 2019 because
/// the START packet is processed by `tickConnection` AFTER that tick's
/// `level.tick` (`MinecraftServer.tickChildren:1185+`), so the first event
/// has `ticksSpentDestroying = 1` (`% 4 != 0`, `:144-147`). The
/// action-sweep rows pass `None` — those branches never set
/// `isDestroyingBlock`, so there is genuinely NO tick path and liveness is
/// the honest contract THERE (SBI-02 precedent). The failure message carries
/// the observed close + events, so a SmolMC red reports the bare-close
/// defect (pvp.rs:276-279) precisely.
///
/// VANILLA: see the file header (packet codec :29-34, wrap Direction.java:
/// 431-432, handler SGPLI:1458-1520, recipients: ServerLevel:1097-1111
/// EXCLUDES the actor for BlockDestruction, but tick():151 →
/// levelEvent:1173-1183 → broadcast:670-685 INCLUDES it).
/// PATH: join → freeze → SB `[0x29][varint action][packed-long pos of the
///   block under the feet][BYTE face][varint 0]` → wrap → handler branch →
///   connection kept (+ START rows: LevelEvent 2019 with data = residue).
/// EXPECT: connection KEPT (no close, no Disconnect packet) across a bounded
///   3-tick window, no decode errors, client healthy at the end; START rows
///   additionally: at least one `Cb::LevelEvent{kind:2019, pos:target,
///   data:residue, global:false}` in the window (the COUNT is timing-
///   dependent 1-2 — netty delivery vs step — so existence + exact fields
///   are asserted, NOT the count).
/// WHY: every unsigned byte 0..255 satisfies `data % 6 ∈ 0..5`
///   (`Direction.java:432`, BY_3D_DATA length 6) so the codec cannot fail
///   and no handler branch validates the direction; the target pos is the
///   block under the player's feet (in interaction range, so the
///   `handleBlockBreakAction` range gate — `ServerPlayerGameMode.java:177`
///   — passes on the destruction rows); grass under the feet in survival
///   with an empty hand is NOT insta-mined (progress < 1 → `:225` false →
///   `:232-241` sets `isDestroyingBlock`) and stays non-air in the window.
/// DETECTS: SmolMC's face > 5 reject → bare close (the defect under report,
///   `pvp.rs:276-279` → `lib.rs:4231` `malformed`), a Disconnect packet for
///   an out-of-range face, any handler that validates the face field, or (on
///   stock) a missing/wrong wrapped-direction ordinal in the progress event.
/// LIMITS: the smolmc twin fails at the liveness predicate ABOVE before any
///   LevelEvent assertion runs (bare close precedes any event), so its red
///   stays liveness-only; a possible spawn-protection chat message (START
///   rows; radius 0 in the stock reference profile, REFERENCE.md) cannot
///   flip these exact kind/pos/data/global assertions; the 0x42 face/hand
///   wrap is the dir-wrap slice's territory, not this file's.
async fn scenario_face_wrap_keeps_connection(
    b: &Backend,
    client: &str,
    action: i32,
    action_name: &str,
    face: u8,
    residue: i32,
    direction_name: &str,
    level_event: Option<(i32, i32)>,
) {
    let c = b.join(client).await;
    b.freeze().await;
    // Block under the feet: deterministic, in interaction range of the eye
    // pose (same derivation as the D6 0x42 scenario), so the vanilla
    // destruction rows reach the deep branches instead of "too far".
    let target = {
        let st = c.st();
        let pos = st.position.expect("position after join");
        [
            pos[0].floor() as i32,
            pos[1].floor() as i32 - 1,
            pos[2].floor() as i32,
        ]
    };
    let m = c.mark();
    c.send(out::player_action(action, target, face, 0));
    b.tick(3).await;
    b.quiet().await;
    let (closed, errors) = {
        let st = c.st();
        (st.closed.clone(), st.decode_errors.clone())
    };
    let ev = c.events_since(m);
    assert!(
        closed.is_none(),
        "VANILLA: face byte {face} WRAPS via Direction.from3DDataValue \
         (unz core/Direction.java:431-432: BY_3D_DATA[abs({face} % 6)] → \
         residue {residue} = {direction_name}); \
         ServerboundPlayerActionPacket.java:32 validates nothing and \
         ServerGamePacketListenerImpl.handlePlayerAction:1458-1520 has no \
         face gate on the {action_name} branch, so the handler runs and the \
         connection is KEPT. SmolMC rejects face > 5 BEFORE the action \
         match (crates/protocol-777/src/pvp.rs:276-279 \
         UnexpectedPacket → lib.rs:4231-4237 malformed → bare close, NO \
         Disconnect packet):\n\
         closed={closed:?} disconnects={:?}\n{}",
        disconnects(&ev),
        fmt_events(&ev)
    );
    assert!(
        errors.is_empty(),
        "{action_name} with face {face} must decode cleanly: {errors:#?}"
    );
    // Positive proof of the WRAPPED VALUE (START rows only — header
    // "Recipients" bullet). The smolmc twin never reaches this assertion
    // (it bare-closes at the liveness predicate above), so its red stays
    // liveness-only; on stock the event must carry the residue ordinal.
    if let Some((kind, data)) = level_event {
        let hit = ev.iter().any(|e| {
            matches!(
                &e.pkt,
                Cb::LevelEvent {
                    kind: k,
                    pos,
                    data: d,
                    global,
                } if *k == kind && *pos == target && *d == data && !*global
            )
        });
        assert!(
            hit,
            "VANILLA: the wrapped face {face} (residue {residue} = \
             {direction_name}) is proven to the actor by the per-tick \
             destroy-progress event: \
             ServerPlayerGameMode.tick():134-152 sends \
             levelEvent(null, 2019, destroyPos, \
             destroyDirection.ordinal()) every tick while destroying \
             (first event at ticksSpentDestroying = 1 → kind 2019, \
             :144-147; the START packet is processed by tickConnection \
             AFTER that tick's level.tick — \
             MinecraftServer.tickChildren:1185+), \
             ServerLevel.levelEvent:1173-1183 (source=null) → \
             PlayerList.broadcast:670-685 (except=null INCLUDES the \
             actor) → ClientboundLevelEventPacket(2019, {target:?}, \
             {data} = wrapped-direction ordinal, global=false); expected \
             at least one such LevelEvent in the window (count \
             timing-dependent 1-2):\n{}",
            fmt_events(&ev)
        );
    }
    c.assert_healthy();
}

// Paired `smolmc` (normal suite — ARENA path via `Spec::survival()`:
// `wire::pvp::decode` IS the arena action path, `lib.rs:4231`; NO harness
// delta, NO `start_nonarena` needed) and `stock` (`#[ignore]`, live vanilla
// 26.3 — vanilla has no arena concept and no face validation, so every stock
// join is the wrap-and-proceed path). The class contract diverges (SmolMC
// bare-closes for any face 6..=255), so the smolmc twins are expected RED
// defect reports (PAF-01, liveness predicate only — they never reach the
// LevelEvent assertion) and the stock twins are the vanilla-side witnesses:
// liveness for all 18, PLUS positive proof of the wrapped value (LevelEvent
// 2019, data = residue ordinal) on the 8 START_DESTROY rows.
macro_rules! paf_pair {
    ($smolmc:ident, $stock:ident, $client:literal, $action:expr,
     $action_name:literal, $face:expr, $residue:expr, $direction:literal,
     $level_event:expr) => {
        #[tokio::test(start_paused = true)]
        async fn $smolmc() {
            let b = Backend::smolmc(Spec::survival()).await;
            scenario_face_wrap_keeps_connection(
                &b,
                $client,
                $action,
                $action_name,
                $face,
                $residue,
                $direction,
                $level_event,
            )
            .await;
        }
        #[tokio::test]
        #[ignore = "needs the stock 26.3 reference server"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            scenario_face_wrap_keeps_connection(
                &b,
                $client,
                $action,
                $action_name,
                $face,
                $residue,
                $direction,
                $level_event,
            )
            .await;
        }
    };
}

// ---- residue sweep on START_DESTROY_BLOCK (the branch that STORES the
// direction, ServerPlayerGameMode.java:235, and the ONLY one of the six
// covered branches that sets isDestroyingBlock → the per-tick LevelEvent
// progress path): every residue 0..5 via faces 6..11, plus 128 (residue 2,
// high bit set — proves the residue is value % 6, not the raw byte) and 255
// (residue 3, max unsigned byte). Stock side asserts the positive wrapped
// value: LevelEvent{2019, target, data = residue ordinal}.
paf_pair!(
    player_action_face_6_start_destroy_smolmc,
    player_action_face_6_start_destroy_stock,
    "PafSD06",
    0,
    "START_DESTROY_BLOCK",
    6,
    0,
    "DOWN",
    Some((2019, 0))
);
paf_pair!(
    player_action_face_7_start_destroy_smolmc,
    player_action_face_7_start_destroy_stock,
    "PafSD07",
    0,
    "START_DESTROY_BLOCK",
    7,
    1,
    "UP",
    Some((2019, 1))
);
paf_pair!(
    player_action_face_8_start_destroy_smolmc,
    player_action_face_8_start_destroy_stock,
    "PafSD08",
    0,
    "START_DESTROY_BLOCK",
    8,
    2,
    "NORTH",
    Some((2019, 2))
);
paf_pair!(
    player_action_face_9_start_destroy_smolmc,
    player_action_face_9_start_destroy_stock,
    "PafSD09",
    0,
    "START_DESTROY_BLOCK",
    9,
    3,
    "SOUTH",
    Some((2019, 3))
);
paf_pair!(
    player_action_face_10_start_destroy_smolmc,
    player_action_face_10_start_destroy_stock,
    "PafSD10",
    0,
    "START_DESTROY_BLOCK",
    10,
    4,
    "WEST",
    Some((2019, 4))
);
paf_pair!(
    player_action_face_11_start_destroy_smolmc,
    player_action_face_11_start_destroy_stock,
    "PafSD11",
    0,
    "START_DESTROY_BLOCK",
    11,
    5,
    "EAST",
    Some((2019, 5))
);
paf_pair!(
    player_action_face_128_start_destroy_smolmc,
    player_action_face_128_start_destroy_stock,
    "PafSD128",
    0,
    "START_DESTROY_BLOCK",
    128,
    2,
    "NORTH",
    Some((2019, 2))
);
paf_pair!(
    player_action_face_255_start_destroy_smolmc,
    player_action_face_255_start_destroy_stock,
    "PafSD255",
    0,
    "START_DESTROY_BLOCK",
    255,
    3,
    "SOUTH",
    Some((2019, 3))
);

// ---- remaining five handler branches (faces 7 = residue 1, 255 = residue
// 3 — the two faces the task named) — each branch is a distinct vanilla
// code path (ServerGamePacketListenerImpl.java:1468-1512). None sets
// `isDestroyingBlock`, so NO tick-level progress event exists on these
// branches → liveness-only is the honest contract (level_event = None).
paf_pair!(
    player_action_face_7_stop_destroy_smolmc,
    player_action_face_7_stop_destroy_stock,
    "PafSt07",
    3,
    "STOP_DESTROY_BLOCK",
    7,
    1,
    "UP",
    None
);
paf_pair!(
    player_action_face_255_stop_destroy_smolmc,
    player_action_face_255_stop_destroy_stock,
    "PafSt255",
    3,
    "STOP_DESTROY_BLOCK",
    255,
    3,
    "SOUTH",
    None
);
paf_pair!(
    player_action_face_7_drop_item_smolmc,
    player_action_face_7_drop_item_stock,
    "PafDr07",
    5,
    "DROP_ITEM",
    7,
    1,
    "UP",
    None
);
paf_pair!(
    player_action_face_255_drop_item_smolmc,
    player_action_face_255_drop_item_stock,
    "PafDr255",
    5,
    "DROP_ITEM",
    255,
    3,
    "SOUTH",
    None
);
paf_pair!(
    player_action_face_7_release_use_smolmc,
    player_action_face_7_release_use_stock,
    "PafRl07",
    6,
    "RELEASE_USE_ITEM",
    7,
    1,
    "UP",
    None
);
paf_pair!(
    player_action_face_255_release_use_smolmc,
    player_action_face_255_release_use_stock,
    "PafRl255",
    6,
    "RELEASE_USE_ITEM",
    255,
    3,
    "SOUTH",
    None
);
paf_pair!(
    player_action_face_7_swap_offhand_smolmc,
    player_action_face_7_swap_offhand_stock,
    "PafSw07",
    7,
    "SWAP_ITEM_WITH_OFFHAND",
    7,
    1,
    "UP",
    None
);
paf_pair!(
    player_action_face_255_swap_offhand_smolmc,
    player_action_face_255_swap_offhand_stock,
    "PafSw255",
    7,
    "SWAP_ITEM_WITH_OFFHAND",
    255,
    3,
    "SOUTH",
    None
);
paf_pair!(
    player_action_face_7_stab_smolmc,
    player_action_face_7_stab_stock,
    "PafSb07",
    8,
    "STAB",
    7,
    1,
    "UP",
    None
);
paf_pair!(
    player_action_face_255_stab_smolmc,
    player_action_face_255_stab_stock,
    "PafSb255",
    8,
    "STAB",
    255,
    3,
    "SOUTH",
    None
);
