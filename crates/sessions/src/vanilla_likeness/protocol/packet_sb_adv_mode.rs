//! Serverbound ADV-MODE decode-fault contracts: `set_command_block` 0x37 and
//! `set_command_minecart` 0x38 (RANK 4 from
//! `.agent-state/SCOUT_PROTOCOL_SB_GAPS.md`). **Awaiting validation** —
//! authored from `unz/` only (MC 26.3, protocol 777). EXPAND mode: test-only,
//! production untouched.
//!
//! CLASS CONTRACT: vanilla decodes these ids through `IdDispatchCodec` and a
//! body-decode throw becomes `disconnect.genericReason["Internal Exception:
//! io.netty.handler.codec.DecoderException: Failed to decode packet
//! 'serverbound/minecraft:<name>'"]` + close. SmolMC has NO arm for either id
//! in ANY of its three SB layers (pre-dispatch match in `sessions/src/lib.rs`,
//! `protocol-777/src/pvp.rs` `decode`, `protocol-777/src/play.rs` `decode` —
//! grep-verified: 0x37/0x38 appear in none), so both ids reach
//! `play.rs:243` `_ => return Err(ProtocolError::UnexpectedPacket)` and then
//! the `sessions/src/lib.rs` play-decode error arm (`let reason = match error
//! { InvalidMovement => …, IllegalChatCharacters => …, _ => None }` — the
//! `:4252-4274` class, current content at `:4282-4293`): `reason = None` →
//! NO disconnect packet → `Err(malformed(error))` → bare CLOSE. Every test
//! below therefore asserts the VANILLA decode-fault contract on both backends
//! and is expected RED on SmolMC as a defect report (MISSING class, same root
//! as PLY-01/SBI-01), GREEN on stock.
//!
//! Source map (every cite re-verified line-by-line while authoring):
//!
//! - `set_command_block` 0x37 wire:
//!   `network/protocol/game/ServerboundSetCommandBlockPacket.java:32-41`
//!   read-order: `readBlockPos()` → `readUtf()` → `readEnum(Mode)` →
//!   `readByte()` flags (bit 1 trackOutput, 2 conditional, 4 automatic,
//!   constants at `:13-15`). `FriendlyByteBuf.java:319-335`
//!   `readBlockPos`/`writeBlockPos` are a SINGLE BE long (`BlockPos.asLong`,
//!   `core/BlockPos.java:103-114`: x<<38 | y | z<<12, masks `:51-56`) — NOT
//!   three varints. `FriendlyByteBuf.java:507-509,515-517` `readUtf()`/
//!   `writeUtf` = `Utf8String` (VarInt byte length + UTF-8,
//!   `network/Utf8String.java:13-39,41-65`; default limit 32767).
//!   `FriendlyByteBuf.java:404-406` `readEnum` =
//!   `getEnumConstants()[readVarInt()]`; `CommandBlockEntity.Mode`
//!   (`world/level/block/entity/CommandBlockEntity.java:198-203`) has exactly
//!   SEQUENCE(0), AUTO(1), REDSTONE(2) — ordinal 3 indexes out of bounds →
//!   ArrayIndexOutOfBoundsException.
//! - `set_command_minecart` 0x38 wire:
//!   `network/protocol/game/ServerboundSetCommandMinecartPacket.java:26-30`:
//!   `readVarInt()` entityId → `readUtf()` command → `readBoolean()` trackOutput.
//! - Decode fault rendering: `network/codec/IdDispatchCodec.java:26-43` wraps
//!   ANY body-decode `Exception` (ReaderIndexOutOfBounds on truncation,
//!   ArrayIndexOutOfBounds on the enum ordinal) in
//!   `DecoderException("Failed to decode packet '<type>'")`;
//!   `network/Connection.java:110-122` `exceptionCaught` sends
//!   `ClientboundDisconnectPacket(disconnect.genericReason["Internal
//!   Exception: " + cause])` then closes — the exact rendering already
//!   stock-verified for 0x35/0x14 by `protocol/packet_sb_ignore_paths.rs`
//!   (SBI-01) and for 0x05 by `protocol/packet_gamemode.rs` (GMD-02).
//! - Registration/ids: `network/protocol/game/GamePacketTypes.java:182-183`
//!   `createServerbound("set_command_block"/"set_command_minecart")`, wired in
//!   `GameProtocols.java:65` between SET_CARRIED_ITEM (0x36) and
//!   SET_CREATIVE_MODE_SLOT (0x39) → ids 0x37/0x38, positionally identical to
//!   `generated/ids.rs` `play_sb` `SET_COMMAND_BLOCK`/`SET_COMMAND_MINECART`.
//!
//! GATE CONDITIONS (verified from unz, reported per the slice brief; the
//! gate-fail and silent-path ROWS themselves are NOT re-authored here — see
//! the dedup record): handler `ServerGamePacketListenerImpl.handleSetCommandBlock:630-697`
//! / `handleSetCommandMinecart:700-728` gate on
//! `!player.canUseGameMasterBlocks()` → system chat `advMode.notAllowed`
//! (`:632-634` / `:702-704`; `Player.sendSystemMessage:1331` hook →
//! `ServerPlayer.sendSystemMessage:1984-2004` → `ClientboundSystemChatPacket`
//! CB 0x7c, overlay false); `canUseGameMasterBlocks`
//! (`world/entity/player/Player.java:1838-1840`) =
//! `abilities.instabuild && permissions().hasPermission(COMMANDS_GAMEMASTER)`
//! — i.e. BOTH conjuncts: creative-only instabuild
//! (`world/level/GameType.java:67-84`, true only for CREATIVE) AND permission
//! level >= 2 (`server/permissions/Permissions.java:8` +
//! `server/permissions/PermissionLevel.java:12` GAMEMASTERS=2;
//! `server/permissions/LevelBasedPermissionSet.java:16-22`). Passing the gate
//! at a position/entity WITHOUT a command block (CommandBlockEntity /
//! MinecartCommandBlock — `ServerboundSetCommandMinecartPacket.getCommandBlock:47-55`)
//! is a SILENT no-op (connection kept, no chat) — `:635-650` / `:705-707`.
//!
//! DEDUP RECORD (suite-wide grep, read-only): the world area ALREADY authors
//! the gate-fail and silent-path rows for both ids — this slice does NOT
//! duplicate them:
//! - `world/edge_waudit_net_rules.rs::set_command_block_gates_and_feedback`
//!   (scenario `set_command_block_paths:120-192`): survival op →
//!   `advMode.notAllowed`; creative non-op → `advMode.notAllowed`; creative op
//!   without CommandBlockEntity at the pos → SILENT; success; empty command;
//!   rule-off disabled.
//! - `world/edge_waudit_res_minecart.rs::set_command_minecart_gates_feedback_and_data_sync`
//!   (scenario `set_command_minecart_paths:119-221`): survival op →
//!   `advMode.notAllowed`; creative non-op → `advMode.notAllowed`; creative op
//!   unknown entity id → SILENT; creative op plain minecart → SILENT; success
//!   + entity data 13 sync; empty; rule-off.
//! - `world/edge_wres_perm_handlers.rs::command_block_and_minecart_edits_need_level_2_and_creative`
//!   (scenario `game_master_blocks_need_level_2:254+`): level-1 creative →
//!   `advMode.notAllowed` for BOTH ids; level-2 creative → success for both;
//!   level-1 must not change the cart command (tag-query verified).
//! Together those rows pin BOTH gate conjuncts (op required, creative required,
//! level 2 required) for both ids plus both silent-path sub-branches. The
//! genuinely NEW surface here is the DECODE-FAULT contract (truncation and
//! enum-bounds) for these two ids, which no area covers (SBI-01 = 0x35/0x14,
//! GMD-02 = 0x05). The world wire helpers (`edge_waudit_net_support.rs:220-232`
//! `set_command_block`/`set_command_minecart`, `MODE_REDSTONE = 2`) already
//! encode the codecs correctly; the encoders below are independent
//! hand-computed re-derivations (self-checked at the bottom of this file).
//!
//! Uncovered branches (declared, not asserted): the handler-side gate matrix
//! and silent paths (world area above — deliberately not duplicated); the
//! success/data-sync paths (world area); the 32767-byte command-string limit
//! row (shared `Utf8String` machinery, exercised by the same
//! `IdDispatchCodec` wrap path proven here — no id-specific branch);
//! keepalive-timeout interactions (real-time mask, residual R6).
//!
//! Status: every test is NEWLY AUTHORED and AWAITING INDEPENDENT VALIDATION.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Rd, Wr};
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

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

/// `ServerboundSetCommandBlockPacket`: BE-long BlockPos, VarInt-prefixed UTF-8
/// command, VarInt mode ordinal, one flags byte
/// (`ServerboundSetCommandBlockPacket.java:32-41`, `FriendlyByteBuf.java:319-335`).
fn sb_command_block(pos: [i32; 3], command: &str, mode: i32, flags: u8) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::SET_COMMAND_BLOCK);
    w.block_pos(pos).string(command).varint(mode).u8(flags);
    w.0
}

/// Raw 0x37 frame with an arbitrary body (fault rows: truncated / bad ordinal).
fn sb_command_block_raw(body: &[u8]) -> Vec<u8> {
    let mut v = vec![vanilla::play_sb::SET_COMMAND_BLOCK as u8];
    v.extend_from_slice(body);
    v
}

/// `ServerboundSetCommandMinecartPacket`: VarInt entityId, VarInt-prefixed
/// UTF-8 command, one boolean trackOutput byte
/// (`ServerboundSetCommandMinecartPacket.java:26-30`).
fn sb_command_minecart(entity: i32, command: &str, track_output: bool) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::SET_COMMAND_MINECART);
    w.varint(entity).string(command).bool(track_output);
    w.0
}

/// Raw 0x38 frame with an arbitrary body.
fn sb_command_minecart_raw(body: &[u8]) -> Vec<u8> {
    let mut v = vec![vanilla::play_sb::SET_COMMAND_MINECART as u8];
    v.extend_from_slice(body);
    v
}

/// VANILLA decode-fault contract on BOTH backends: a faulted frame of the id
/// must disconnect with the EXACT `Failed to decode packet` reason and close.
/// SmolMC closes bare (no arm → `UnexpectedPacket` → `reason = None`) → the
/// first assertion is the defect report.
async fn assert_decode_fault_reason(b: &Backend, c: &Client, fault: Vec<u8>, packet_name: &str) {
    let m = c.mark();
    c.send(fault);
    b.until(c, 10, "disconnect after adv-mode fault", |st| {
        st.closed.is_some()
    })
    .await;
    let ev = c.events_since(m);
    assert_eq!(
        disconnects(&ev),
        [format!(
            "disconnect.genericReason[Internal Exception: io.netty.handler.codec.\
             DecoderException: Failed to decode packet 'serverbound/minecraft:{packet_name}']"
        )],
        "adv-mode fault disconnect reasons:\n{}",
        fmt_events(&ev)
    );
    assert!(c.st().closed.is_some(), "connection must close");
}

// ---- set_command_block 0x37 rows ---------------------------------------------

/// VANILLA: `ServerboundSetCommandBlockPacket.java:33` — the FIRST body read is
///   `input.readBlockPos()` (`FriendlyByteBuf.java:319-325` → `readLong`),
///   which on an empty buffer throws ReaderIndexOutOfBoundsException;
///   `IdDispatchCodec.java:33-40` wraps it in `DecoderException("Failed to
///   decode packet 'serverbound/minecraft:set_command_block'")`;
///   `Connection.java:110-122` sends `disconnect.genericReason` with the exact
///   rendering and closes.
/// PATH: SB frame `[0x37]` (id byte only) → IdDispatchCodec body decode throws
///   before any field → Disconnect + close; the SGPLI:630 handler and its
///   permission gate never run.
/// EXPECT: exactly one Disconnect
///   `disconnect.genericReason[Internal Exception: io.netty.handler.codec.\
///   DecoderException: Failed to decode packet 'serverbound/minecraft:\
///   set_command_block']`, connection closed.
/// WHY: an empty body cannot satisfy the first read; the reason text is the
///   rendering already stock-verified for 0x35/0x14 (SBI-01) — the cause class
///   is not part of the message.
/// DETECTS: accepting a truncated 0x37 frame; SmolMC closing WITHOUT the
///   reason packet (no arm → bare close — the defect under report); a wrong
///   packet name in the reason.
/// LIMITS: join fixture only; the gate-fail/silent/success handler rows live
///   in the world area (module-header dedup record) and are not re-authored.
async fn scenario_set_command_block_truncated_body(b: &Backend) {
    let c = b.join("SbAdvCbTrunc").await;
    b.freeze().await;
    assert_decode_fault_reason(b, &c, sb_command_block_raw(&[]), "set_command_block").await;
}

/// VANILLA: `ServerboundSetCommandBlockPacket.java:35` —
///   `input.readEnum(CommandBlockEntity.Mode.class)`;
///   `FriendlyByteBuf.java:404-406` =
///   `getEnumConstants()[readVarInt()]`; `CommandBlockEntity.java:198-203`
///   Mode has exactly three constants (SEQUENCE 0, AUTO 1, REDSTONE 2), so
///   ordinal 3 throws ArrayIndexOutOfBoundsException → the same
///   `IdDispatchCodec` wrap → `Connection.java:110-122` disconnect + close.
/// PATH: SB 0x37 body `[BlockPos(6,64,6) as BE long, utf "say hi", varint 3,
///   flags 1]` → pos + string decode fine → enum index 3 out of range →
///   throw → Disconnect + close with the exact reason.
/// EXPECT: exactly one Disconnect with the SAME reason string as the
///   truncated row (the cause class is not rendered), connection closed.
/// WHY: 3 is the first ordinal above the enum max (2 = REDSTONE); the varint
///   itself is valid, so this isolates the enum-bounds branch from the
///   truncation branch (valid bytes, out-of-range index).
/// DETECTS: clamping or ignoring an out-of-range mode ordinal, a decoder that
///   skips the enum bounds check, SmolMC bare close.
/// LIMITS: wire-level expectation equals the truncated row by design (the
///   distinguishing factor is the input branch, not the rendered text); the
///   in-range mode semantics (SEQUENCE→chain, AUTO→repeating, REDSTONE→command
///   block state, `ServerGamePacketListenerImpl.java:656-665`) are world-area
///   mechanics, not re-tested here.
async fn scenario_set_command_block_mode_ordinal_above_range(b: &Backend) {
    let c = b.join("SbAdvCbMode").await;
    b.freeze().await;
    let mut body = sb_command_block([6, 64, 6], "say hi", 3, 1);
    body.remove(0); // strip the id byte; keep the exact body
    assert_decode_fault_reason(b, &c, sb_command_block_raw(&body), "set_command_block").await;
}

// ---- set_command_minecart 0x38 rows ------------------------------------------

/// VANILLA: `ServerboundSetCommandMinecartPacket.java:27` — the FIRST body read
///   is `input.readVarInt()` (entityId); on an empty buffer it throws
///   ReaderIndexOutOfBoundsException → `IdDispatchCodec.java:33-40` wraps it →
///   `Connection.java:110-122` disconnect + close (reason names
///   `set_command_minecart`).
/// PATH: SB frame `[0x38]` (id byte only) → body decode throws → Disconnect +
///   close; the SGPLI:700 handler and its gate never run.
/// EXPECT: exactly one Disconnect
///   `disconnect.genericReason[Internal Exception: io.netty.handler.codec.\
///   DecoderException: Failed to decode packet 'serverbound/minecraft:\
///   set_command_minecart']`, connection closed.
/// WHY: same rendering as 0x37 (SBI-01-proven); the packet name in the reason
///   is the only difference — a distinct registered id, a distinct reason
///   string (not a duplicate of the 0x37 row).
/// DETECTS: accepting a truncated 0x38 frame; SmolMC bare close; a wrong
///   packet name in the reason.
/// LIMITS: join fixture only; gate/silent/success rows in the world area.
async fn scenario_set_command_minecart_truncated_body(b: &Backend) {
    let c = b.join("SbAdvCartTrunc").await;
    b.freeze().await;
    assert_decode_fault_reason(b, &c, sb_command_minecart_raw(&[]), "set_command_minecart").await;
}

// ---- registration -------------------------------------------------------------
//
// Paired `smolmc` (normal suite) and `stock` (`#[ignore]`, live vanilla 26.3)
// tests from one shared scenario body, mirroring
// `protocol/packet_sb_ignore_paths.rs::sb_ignore_pair`. The class contract
// diverges (SmolMC bare-closes without a reason packet, vanilla disconnects
// with the exact reason), so the smolmc twins are expected RED defect reports.

macro_rules! sb_adv_mode_pair {
    ($smolmc:ident, $stock:ident, $body:path) => {
        #[tokio::test(start_paused = true)]
        async fn $smolmc() {
            let b = Backend::smolmc(Spec::survival()).await;
            $body(&b).await;
        }
        #[tokio::test]
        #[ignore = "needs the stock 26.3 reference server"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            $body(&b).await;
        }
    };
}

sb_adv_mode_pair!(
    set_command_block_truncated_body_fails_decode_smolmc,
    set_command_block_truncated_body_fails_decode_stock,
    scenario_set_command_block_truncated_body
);
sb_adv_mode_pair!(
    set_command_minecart_truncated_body_fails_decode_smolmc,
    set_command_minecart_truncated_body_fails_decode_stock,
    scenario_set_command_minecart_truncated_body
);
sb_adv_mode_pair!(
    set_command_block_mode_ordinal_above_range_fails_decode_smolmc,
    set_command_block_mode_ordinal_above_range_fails_decode_stock,
    scenario_set_command_block_mode_ordinal_above_range
);

// ---- encoder self-check (independent hand computation) ------------------------
//
// Guards the area-local encoders, not the implementation. All bytes below are
// hand-derived from the vanilla codecs cited in the module header.

#[test]
fn sb_adv_mode_encoders_match_hand_computed_vanilla_layouts() {
    // ids: SET_COMMAND_BLOCK 0x37, SET_COMMAND_MINECART 0x38 (GameProtocols
    // order == generated/ids.rs play_sb).
    assert_eq!(vanilla::play_sb::SET_COMMAND_BLOCK, 0x37);
    assert_eq!(vanilla::play_sb::SET_COMMAND_MINECART, 0x38);

    // sb_command_block([6,64,6], "say hi", 2, 1):
    //   BlockPos.asLong(6,64,6) = 6<<38 | 64 | 6<<12 = 0x18000006040
    //   → BE i64: 00 00 01 80 00 00 60 40
    //   utf "say hi": VarInt 6 + bytes
    //   mode ordinal REDSTONE 2 → varint 02; flags 1 → u8 01.
    assert_eq!(
        sb_command_block([6, 64, 6], "say hi", 2, 1),
        [
            0x37, 0x00, 0x00, 0x01, 0x80, 0x00, 0x00, 0x60, 0x40, 0x06, b's', b'a', b'y', b' ',
            b'h', b'i', 0x02, 0x01
        ]
    );

    // The mode-3 fault body differs ONLY in the ordinal byte (03 vs 02).
    let three = sb_command_block([6, 64, 6], "say hi", 3, 1);
    assert_eq!(
        three[three.len() - 2],
        0x03,
        "mode byte is the ordinal varint"
    );
    assert_eq!(three.len(), 18);

    // sb_command_minecart(999_999, "say hi", true):
    //   VarInt 999999 = BF 84 3D (63 | 0x80, 4<<7 | 0x80, 61<<14);
    //   utf "say hi" = 06 + bytes; trackOutput true → 01.
    assert_eq!(
        sb_command_minecart(999_999, "say hi", true),
        [
            0x38, 0xBF, 0x84, 0x3D, 0x06, b's', b'a', b'y', b' ', b'h', b'i', 0x01
        ]
    );

    // Round-trip the 0x37 layout through the harness reader (pos + string +
    // ordinal + flags), proving the encoders consume exactly what a vanilla
    // reader would.
    let frame = sb_command_block([6, 64, 6], "say hi", 2, 1);
    let mut r = Rd::new(&frame[1..]);
    assert_eq!(r.block_pos().unwrap(), [6, 64, 6]);
    assert_eq!(r.string().unwrap(), "say hi");
    assert_eq!(r.varint().unwrap(), 2);
    assert_eq!(r.u8().unwrap(), 1);
    r.finish().unwrap();
}
