//! Serverbound SIGNED-COMMAND contracts: `chat_command_signed` 0x08
//! (scout slice RANK 5, `.agent-state/SCOUT_PROTOCOL_SB_GAPS.md` §6).
//! **Awaiting validation** — authored from `unz/` only (MC 26.3, protocol
//! 777). EXPAND mode: test-only, production untouched.
//!
//! CLASS CONTRACT: vanilla validates the packet's `LastSeenMessages.Update`
//! BEFORE executing anything; a `ValidationException` disconnects with the
//! purpose-built reason `multiplayer.disconnect.chat_validation_failed`
//! (`ServerGamePacketListenerImpl.java:244` + `:1897-1915`). SmolMC has NO
//! arm for 0x08 in any of its three SB layers (verified by grep: 0x08 /
//! `CHAT_COMMAND_SIGNED` appear in none of `crates/sessions/src/lib.rs`,
//! `crates/protocol-777/src/play.rs`, `crates/protocol-777/src/pvp.rs`), so
//! the id reaches `play::decode`'s default arm
//! (`crates/protocol-777/src/play.rs:243` `_ => return
//! Err(ProtocolError::UnexpectedPacket)`) and the session error path maps it
//! to NO disconnect packet (only `InvalidMovement`/`IllegalChatCharacters`
//! map to `play::Disconnect`; `_ => None`) then `Err(malformed(error))` →
//! BARE CLOSE, no reason packet. Every negative test below therefore
//! asserts the VANILLA contract and is expected RED on SmolMC as a defect
//! report (MISSING class: vanilla disconnects WITH the reason, SmolMC closes
//! silently), GREEN on stock.
//!
//! Source map (every cite re-verified line-by-line while authoring):
//!
//! - Wire (`network/protocol/game/ServerboundChatCommandSignedPacket.java:
//!   12-14`): record `(String command, Instant timeStamp, long salt,
//!   ArgumentSignatures argumentSignatures, LastSeenMessages.Update
//!   lastSeenMessages)`; `STREAM_CODEC = StreamCodec.composite(STRING_UTF8,
//!   INSTANT, LONG, ArgumentSignatures.STREAM_CODEC, LastSeenMessages.Update.
//!   STREAM_CODEC, ...)`. Field-by-field:
//!   - command: `ByteBufCodecs.java:188` `STRING_UTF8 = stringUtf8(32767)`,
//!     `:305-315` = VarInt byte length + UTF-8 bytes.
//!   - timeStamp: `ByteBufCodecs.java:277` `INSTANT = LONG.map(Instant::
//!     ofEpochMilli, ...)`; `:125-133` `LONG` = 8 bytes big-endian.
//!   - salt: `LONG`, 8 bytes big-endian.
//!   - argumentSignatures: `ArgumentSignatures.java:12-17` record
//!     `(List<Entry>)`, `STREAM_CODEC` = `Entry.STREAM_CODEC.apply(list(8))`;
//!     `ByteBufCodecs.java:526-530` `list(maxSize)` → collection codec with
//!     `readCount` VarInt length prefix (`:456-467`). EMPTY list = one
//!     `0x00` byte.
//!   - lastSeenMessages: `LastSeenMessages.java:78-86` record `Update(int
//!     offset, BitSet acknowledged, byte checksum)`; `STREAM_CODEC` `:81` =
//!     `VAR_INT` offset + `fixedBitSet(20)` + `BYTE` checksum.
//!     `ByteBufCodecs.java:317-327` `fixedBitSet` → `FriendlyByteBuf.java:
//!     565-570` `readFixedBitSet` = `ceilDiv(20,8)` = 3 raw bytes →
//!     `BitSet.valueOf` (little-endian bit order per byte array).
//!   - Id registration: `GamePacketTypes.java:142`
//!     `createServerbound("chat_command_signed")`, wired in
//!     `GameProtocols.java:63` (9th addPacket → 0x08);
//!     `generated/ids.rs:231` `play_sb::CHAT_COMMAND_SIGNED = 0x08`.
//! - Handler (`server/network/ServerGamePacketListenerImpl.java`):
//!   - `:279` `lastSeenMessages = new LastSeenMessagesValidator(20)` →
//!     window 20, `LastSeenMessagesValidator.java:13-20` pre-fills 20 null
//!     tracked entries → `applyOffset` maxOffset = 20 − 20 = 0, so only
//!     offset 0 is legal on a fresh validator.
//!   - `:1782-1791` `handleSignedChatCommand`: FIRST
//!     `unpackAndApplyLastSeen(packet.lastSeenMessages())`; if the update
//!     fails validation the handler returns WITHOUT executing anything.
//!   - `:1897-1915` `unpackAndApplyLastSeen`: synchronized apply; catch
//!     `LastSeenMessagesValidator.ValidationException` → LOGGER.error +
//!     `this.disconnect(CHAT_VALIDATION_FAILED)` (`:1909`) →
//!     `Optional.empty()`.
//!   - `:244` `CHAT_VALIDATION_FAILED = Component.translatable("multiplayer.
//!     disconnect.chat_validation_failed")` — the exact reason key.
//!   - `ServerCommonPacketListenerImpl.java:186-199` `disconnect(Component)`:
//!     sends `ClientboundDisconnectPacket(reason)` (thenRun closes the
//!     connection), `setReadOnly()`, `handleDisconnection` — the reason
//!     packet IS on the wire before the close (rendering convention proven
//!     by `protocol/packet_sb_ignore_paths.rs` beacon rows).
//! - Validator branches (`network/chat/LastSeenMessagesValidator.java`):
//!   - `:34-42` `applyOffset`: `offset < 0 || offset > maxOffset(=0)` →
//!     throw `:40` ("Advanced last seen window...").
//!   - `:48-51` window size: `acknowledged().length() > lastSeenCount(20)` →
//!     throw `:51`. A 3-byte BitSet can encode bit 23 → `length() = 24 > 20`
//!     (`java.util.BitSet.valueOf` semantics: length = highest set bit + 1).
//!   - `:57-60` ack-on-unknown: acknowledged bit set while
//!     `trackedMessages[i] == null` (fresh validator: ALL 20 are null) →
//!     throw `:59`.
//!   - `:64-67` re-ack/ignore of a non-pending tracked entry → throw.
//!     UNREACHABLE here (needs `addPending`, `:22-28`, which only runs from
//!     server→client signed chat; the reference profile never sends signed
//!     chat) — declared uncovered.
//!   - `:75-77` checksum: `!update.verifyChecksum(lastSeen)` → throw `:76`.
//!     `LastSeenMessages.java:83-85` `verifyChecksum`: passes iff
//!     `checksum == 0` (`IGNORE_CHECKSUM`, `:80`) OR `checksum ==
//!     lastSeen.computeChecksum()`; `:40-52` `computeChecksum` on an EMPTY
//!     entry list = `(byte) 1` (start value 1, no iterations, zero-remap
//!     does not fire). So with an empty acknowledged BitSet the ONLY
//!     accepted non-zero checksum is 1; 2 (or any byte ∉ {0,1}) mismatches.
//! - Valid path (H3 — determinable from `unz/`, see coverage decision
//!   below): `:1783` unpacked present → `:1886-1895` `tryHandleChat`
//!     (illegal-char gate; `isCommand = true` skips the HIDDEN branch) →
//!     `:1793-1813` `performSignedChatCommand` → `parseCommand` →
//!     `:1818-1846` `collectSignedArguments`: empty `argumentSignatures` →
//!     `:1858-1869` `collectUnsignedArguments` — for a command with NO
//!     `SignedArgument`-typed parsed arguments the loop body never runs
//!     (no signature unpack at all) → `Commands.java:321` `mapSource` +
//!     `CommandSourceStack.java:169-171` `withSigningContext` (no gating) →
//!     `performCommand`. `SignableCommand.java:20-36` `of` collects only
//!     `argument.getType() instanceof SignedArgument` nodes; the only
//!     `SignedArgument` implementation in the tree is
//!     `commands/arguments/MessageArgument.java`, which `/list` does not
//!     use. The `enforceSecureProfile()` gate (`SGPLI:1773`) exists ONLY on
//!     the 0x07 `performUnsignedChatCommand` path — NOTHING on the 0x08
//!     path consults online-mode/enforce-secure-profile.
//! - Decode fault: truncated 0x08 frame (id byte, no body) fails the FIRST
//!   body read (VarInt for the command string) → wrapped by
//!   `network/codec/IdDispatchCodec.java:26-43` into
//!   `DecoderException("Failed to decode packet 'serverbound/minecraft:
//!   chat_command_signed'")` → `network/Connection.java:110-130`
//!   `exceptionCaught` sends `ClientboundDisconnectPacket(
//!   disconnect.genericReason["Internal Exception: " + cause])` then
//!   closes — the rendering pattern already proven for 0x35/0x14 by
//!   `protocol/packet_sb_ignore_paths.rs` (different id, different reason
//!   string, not a duplicate).
//!
//! Dedup (read-only, suite-wide grep for `chat_command_signed` /
//! `chat_validation` / `LastSeen` / `signed`):
//! - `world/edge_waudit_net_handlers.rs:723-760` (registered `:781` via
//!   `dual!`) `signed_command_without_session`: ALREADY covers the valid
//!   0x08 "list" execution row with checksum 0 (`IGNORE_CHECKSUM` branch)
//!   and the signature-mismatch row (`chat.disabled.invalid_command_
//!   signature`). My valid row uses checksum 1 — the `computeChecksum`
//!   EQUALITY branch of `verifyChecksum` (`LastSeenMessages.java:84`), a
//!   materially different branch at this entry — and my file adds only the
//!   negative/decode rows. Recorded overlap, no duplicate authoring.
//! - `world/edge_session_chat.rs:344-384` `last_seen_validation`: covers
//!   the SAME validator branches but through the 0x09 CHAT entry
//!   (`handleChat`, `SGPLI:1736-1760`) — different packet id, different
//!   handler, different transport-observable rows. No 0x08 row there.
//! - `protocol/lifecycle_preplay.rs`: pre-play stages only (handshake/
//!   status/login/config); case-insensitive grep for "LGO" across
//!   `vanilla_likeness/` finds ZERO hits in this base revision — the LGO
//!   family the task text references is not present here. No overlap.
//! - `protocol/packet_sb_cookie.rs` (0x15) does NOT exist in this base
//!   revision a068ee49 (task text anticipated it); no conflict either way.
//! - No 0x08 row exists anywhere in `protocol/` (grep verified).
//!
//! H3 finding (valid-path determinability): DETERMINABLE — the reference
//! profile (online-mode=false, enforce-secure-profile=false) executes the
//! command on the valid path; no signature verification is skipped-vs-
//! gated, it simply never runs for a zero-signable-argument command with
//! empty `argumentSignatures` (trace above). Coverage decision: the
//! valid-execution class stays with the existing waudit dual row
//! (checksum 0); this file adds the checksum-1 equality-branch valid row
//! and the negative rows. Execution is NOT asserted beyond what the source
//! proves.
//!
//! Uncovered branches (declared, not asserted): the `:64-67` re-ack throw
//! (unreachable without server-sent signed chat, see above); real
//! signature-material verification (`signedMessageDecoder.unpack` with a
//! bad signature body) — needs a keypair fixture and is signature-depth,
//! out of this slice; the 0x0a chat-session-reset interaction (validator
//! state reset); keepalive-timeout interactions (real-time mask).
//!
//! Status: every test is NEWLY AUTHORED and AWAITING INDEPENDENT VALIDATION.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Text, Wr};
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// The exact disconnect reason key
/// (`ServerGamePacketListenerImpl.java:244`).
const CHAT_VALIDATION: &str = "multiplayer.disconnect.chat_validation_failed";

/// Play Disconnect reasons in `events` (plain text), in order
/// (same convention as `protocol/packet_sb_ignore_paths.rs`).
fn disconnects(events: &[Event]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::Disconnect { reason } => Some(reason.plain()),
            _ => None,
        })
        .collect()
}

/// Non-overlay SystemChat texts in `events` (same convention as
/// `world/edge_social_support.rs::chats`).
fn system_chats(events: &[Event]) -> Vec<Text> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat {
                text,
                overlay: false,
            } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// `/list` success output (`commands.list.players`) detection.
fn is_list_output(text: &Text) -> bool {
    text.translate_key() == Some("commands.list.players")
        || text.plain() == "commands.list.players"
        || text.plain().starts_with("commands.list.players[")
}

/// `ServerboundChatCommandSignedPacket` with EMPTY `argumentSignatures`
/// (VarInt count 0) and a parameterized `LastSeenMessages.Update`:
/// command STRING_UTF8, timeStamp INSTANT (long millis, 0), salt LONG (0),
/// then `VAR_INT` offset + `fixedBitSet(20)` (3 bytes) + `BYTE` checksum
/// (all codecs cited in the module doc).
fn sb_signed_command(command: &str, offset: i32, ack: &[u8; 3], checksum: u8) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::CHAT_COMMAND_SIGNED);
    w.string(command).i64(0).i64(0).varint(0);
    w.varint(offset).raw(ack).u8(checksum);
    w.0
}

/// Raw 0x08 frame with no body (decode-fault row).
fn sb_signed_command_truncated() -> Vec<u8> {
    vec![vanilla::play_sb::CHAT_COMMAND_SIGNED as u8]
}

// ---- negative rows: validator failure → chat_validation_failed ----------

/// VANILLA: `LastSeenMessagesValidator.applyUpdate:75-77` — empty
/// acknowledged BitSet → `LastSeenMessages.EMPTY.computeChecksum()` = 1
/// (`LastSeenMessages.java:40-52`); `verifyChecksum:83-85` accepts only 0
/// or the computed value, so checksum 2 throws `ValidationException`
/// ("Checksum mismatch...") → `SGPLI.unpackAndApplyLastSeen:1909`
/// `disconnect(CHAT_VALIDATION_FAILED)` → `ClientboundDisconnectPacket` +
/// close (`ServerCommonPacketListenerImpl.java:186-199`). The command must
/// NOT execute (`handleSignedChatCommand:1782-1791` returns on empty
/// Optional).
/// PATH: SB 0x08 command "list", empty signatures, offset 0, empty BitSet,
///   checksum 2 → validation throw → Disconnect(reason) + close.
/// EXPECT: exactly one Disconnect `multiplayer.disconnect.chat_validation_
///   failed`, no `/list` output, connection closed.
/// WHY: checksum byte 2 ∉ {0, 1} for the empty-list checksum; the throw
///   precedes `tryHandleChat`/`performSignedChatCommand`.
/// DETECTS: SmolMC bare close without the reason packet (the class defect:
///   no 0x08 arm → `play::decode:243` `UnexpectedPacket` → `malformed`),
///   a wrong/missing reason, or a command that executes despite invalid
///   last-seen state.
/// LIMITS: join fixture only; fresh validator (20 null tracked entries,
///   `SGPLI:279`), so the offset-0/empty-BitSet update is the minimal
///   valid-shaped update differing only in the checksum byte.
async fn scenario_signed_command_bad_checksum_disconnects(b: &Backend) {
    let c = b.join("SbSignedCk").await;
    b.freeze().await;
    let m = c.mark();
    c.send(sb_signed_command("list", 0, &[0, 0, 0], 2));
    b.until(
        &c,
        10,
        "disconnect after bad-checksum signed command",
        |st| st.closed.is_some(),
    )
    .await;
    let ev = c.events_since(m);
    assert_eq!(
        disconnects(&ev),
        [CHAT_VALIDATION.to_string()],
        "bad-checksum signed command must disconnect with the chat-validation reason:\n\
         {}",
        fmt_events(&ev)
    );
    assert!(
        system_chats(&ev).is_empty(),
        "no /list output may precede the disconnect (command must not execute):\n\
         {}",
        fmt_events(&ev)
    );
    assert!(c.st().closed.is_some(), "connection must close");
}

/// VANILLA: `LastSeenMessagesValidator.applyOffset:34-42` — a fresh
/// validator has 20 tracked entries and `lastSeenCount = 20`
/// (`:13-20`, `SGPLI:279`) → `maxOffset = 0`; offset 1 > 0 throws at `:40`
/// → same `unpackAndApplyLastSeen:1909` disconnect path as the checksum
/// row (different validator branch, same reason).
/// PATH: SB 0x08 command "list", empty signatures, offset 1, empty BitSet,
///   checksum 0 → applyOffset throw → Disconnect(reason) + close.
/// EXPECT: exactly one Disconnect `multiplayer.disconnect.chat_validation_
///   failed`, no `/list` output, connection closed.
/// WHY: `applyUpdate:45` calls `applyOffset` FIRST, before any ack/checksum
///   work; the offset branch is `:37` `offset >= 0 && offset <= maxOffset`.
/// DETECTS: a handler that clamps the offset, defers it past command
///   execution, or skips offset validation; SmolMC bare close (class
///   defect).
/// LIMITS: join fixture only.
async fn scenario_signed_command_offset_overflow_disconnects(b: &Backend) {
    let c = b.join("SbSignedOff").await;
    b.freeze().await;
    let m = c.mark();
    c.send(sb_signed_command("list", 1, &[0, 0, 0], 0));
    b.until(
        &c,
        10,
        "disconnect after offset-overflow signed command",
        |st| st.closed.is_some(),
    )
    .await;
    let ev = c.events_since(m);
    assert_eq!(
        disconnects(&ev),
        [CHAT_VALIDATION.to_string()],
        "offset-overflow signed command must disconnect with the chat-validation reason:\n\
         {}",
        fmt_events(&ev)
    );
    assert!(
        system_chats(&ev).is_empty(),
        "no /list output may precede the disconnect (command must not execute):\n\
         {}",
        fmt_events(&ev)
    );
    assert!(c.st().closed.is_some(), "connection must close");
}

/// VANILLA: `LastSeenMessagesValidator.applyUpdate:57-60` — acknowledged
/// bit 0 set while `trackedMessages[0] == null` (fresh validator: all 20
/// entries null, `:13-20`) throws "acknowledged unknown or previously
/// ignored message at index 0" → same disconnect path. The per-index loop
/// runs BEFORE `verifyChecksum:75`, so checksum 0 isolates this branch.
/// PATH: SB 0x08 command "list", empty signatures, offset 0, BitSet
///   `[0x01, 0, 0]` (bit 0), checksum 0 → ack-on-null throw →
///   Disconnect(reason) + close.
/// EXPECT: exactly one Disconnect `multiplayer.disconnect.chat_validation_
///   failed`, no `/list` output, connection closed.
/// WHY: `java.util.BitSet.valueOf([1,0,0]).get(0) == true`; the server has
///   never sent a signed message to this client, so no tracked entry can be
///   acknowledged.
/// DETECTS: a handler that fabricates tracked entries or accepts acks of
///   unknown messages; SmolMC bare close (class defect).
/// LIMITS: join fixture only.
async fn scenario_signed_command_ack_unknown_disconnects(b: &Backend) {
    let c = b.join("SbSignedAck").await;
    b.freeze().await;
    let m = c.mark();
    c.send(sb_signed_command("list", 0, &[1, 0, 0], 0));
    b.until(
        &c,
        10,
        "disconnect after ack-unknown signed command",
        |st| st.closed.is_some(),
    )
    .await;
    let ev = c.events_since(m);
    assert_eq!(
        disconnects(&ev),
        [CHAT_VALIDATION.to_string()],
        "ack-unknown signed command must disconnect with the chat-validation reason:\n\
         {}",
        fmt_events(&ev)
    );
    assert!(
        system_chats(&ev).is_empty(),
        "no /list output may precede the disconnect (command must not execute):\n\
         {}",
        fmt_events(&ev)
    );
    assert!(c.st().closed.is_some(), "connection must close");
}

/// VANILLA: `LastSeenMessagesValidator.applyUpdate:48-51` —
/// `acknowledged().length() > lastSeenCount(20)` throws "contained N
/// messages, but maximum window size is 20". A 3-byte fixed BitSet CAN
/// encode bit 23 (`FriendlyByteBuf.java:565-570` raw 3 bytes →
/// `BitSet.valueOf`), giving `length() = 24 > 20`. Window check runs after
/// `applyOffset:45` but before the per-index loop, so offset 0 + checksum 0
/// isolates it. Same disconnect path (`:1909`).
/// PATH: SB 0x08 command "list", empty signatures, offset 0, BitSet
///   `[0, 0, 0x80]` (bit 23), checksum 0 → window-size throw →
///   Disconnect(reason) + close.
/// EXPECT: exactly one Disconnect `multiplayer.disconnect.chat_validation_
///   failed`, no `/list` output, connection closed.
/// WHY: `BitSet.valueOf([0,0,0x80]).length()` = 23 + 1 = 24 (highest set
///   bit + 1); 24 > 20 (`SGPLI:279` window).
/// DETECTS: a handler that masks the BitSet to 20 bits before the window
///   check, or accepts over-window updates; SmolMC bare close (class
///   defect).
/// LIMITS: join fixture only.
async fn scenario_signed_command_window_overflow_disconnects(b: &Backend) {
    let c = b.join("SbSignedWin").await;
    b.freeze().await;
    let m = c.mark();
    c.send(sb_signed_command("list", 0, &[0, 0, 0x80], 0));
    b.until(
        &c,
        10,
        "disconnect after window-overflow signed command",
        |st| st.closed.is_some(),
    )
    .await;
    let ev = c.events_since(m);
    assert_eq!(
        disconnects(&ev),
        [CHAT_VALIDATION.to_string()],
        "window-overflow signed command must disconnect with the chat-validation reason:\n\
         {}",
        fmt_events(&ev)
    );
    assert!(
        system_chats(&ev).is_empty(),
        "no /list output may precede the disconnect (command must not execute):\n\
         {}",
        fmt_events(&ev)
    );
    assert!(c.st().closed.is_some(), "connection must close");
}

// ---- positive row: valid checksum-1 update → command executes ------------

/// VANILLA: with an empty acknowledged BitSet the server-side
/// `LastSeenMessages` is empty and `computeChecksum()` = 1
/// (`LastSeenMessages.java:40-52`); `verifyChecksum:83-85` accepts
/// `checksum == 1` via the EQUALITY branch (the `== 0` `IGNORE_CHECKSUM`
/// branch is already covered by `world/edge_waudit_net_handlers.rs:723-760`
/// with checksum 0 — not a duplicate). Validation passes →
/// `handleSignedChatCommand:1782-1791` → `tryHandleChat:1886-1895` →
/// `performSignedChatCommand:1793-1813` → `collectUnsignedArguments:
/// 1858-1869` loops over ZERO parsed signable arguments (`/list` has no
/// `SignedArgument`-typed node, `SignableCommand.java:26-31`) →
/// `performCommand` → `/list` success output `commands.list.players`
/// (`ClientboundSystemChatPacket`, overlay false) to the sender. NO
/// online-mode/enforce-secure-profile gate exists on this path (the only
/// such gate, `SGPLI:1773`, is the 0x07 handler) — H3 determinable.
/// PATH: SB 0x08 command "list", empty signatures, offset 0, empty BitSet,
///   checksum 1 → valid → command executes → SystemChat(commands.list.
///   players) to the sender; connection stays healthy.
/// EXPECT: a `commands.list.players` SystemChat for the sender within the
///   bounded window, no Disconnect, connection healthy at the end.
/// WHY: checksum 1 = `computeChecksum` of the empty list (start 1, zero
///   entries, zero-remap no-op); the equality branch of `verifyChecksum`
///   is the branch under test (distinct from the waudit checksum-0 row).
/// DETECTS: a server that rejects the exact computed checksum, executes on
///   invalid updates only, or (SmolMC) has no 0x08 arm at all — bare close
///   is the class defect this row reports.
/// LIMITS: `/list` is argument-free so no signature material is needed;
///   signed-argument verification depth is out of scope (module doc);
///   stock runs unfrozen so `server.execute(chatHandler)` (`SGPLI:1893`)
///   runs in real time within the bounded wait.
async fn scenario_signed_command_valid_checksum_runs_command(b: &Backend) {
    let c = b.join("SbSignedOk").await;
    let m = c.mark();
    c.send(sb_signed_command("list", 0, &[0, 0, 0], 1));
    b.until(
        &c,
        10,
        "commands.list.players after valid signed command",
        |st| st.closed.is_some() || system_chats(&st.events).iter().any(|t| is_list_output(t)),
    )
    .await;
    let ev = c.events_since(m);
    assert!(
        system_chats(&ev).iter().any(|t| is_list_output(t)),
        "valid-checksum signed command must execute /list (commands.list.players output):\n\
         {}",
        fmt_events(&ev)
    );
    assert!(
        disconnects(&ev).is_empty(),
        "valid update must NOT disconnect:\n{}",
        fmt_events(&ev)
    );
    assert!(
        c.st().closed.is_none(),
        "connection must stay healthy after a valid signed command"
    );
    c.assert_healthy();
}

// ---- decode-fault row: truncated body -------------------------------------

/// VANILLA: a 0x08 frame with NO body fails the FIRST codec read (VarInt
/// length of the command STRING_UTF8, `ServerboundChatCommandSignedPacket.
/// java:14` composite order) → `IdDispatchCodec.java:26-43` wraps it into
/// `DecoderException("Failed to decode packet 'serverbound/minecraft:
/// chat_command_signed'")` → `Connection.java:110-130`
/// `exceptionCaught` sends `ClientboundDisconnectPacket(disconnect.
/// genericReason["Internal Exception: ..."])` then closes. This proves the
/// id is REGISTERED at 0x08 and decoded (distinct from the validation
/// rows, whose reason is `chat_validation_failed`).
/// PATH: SB frame `[0x08]` (id only) → decode fault → Disconnect(generic
///   reason) + close.
/// EXPECT: exactly one Disconnect with the exact `Failed to decode packet
///   'serverbound/minecraft:chat_command_signed'` reason; connection
///   closed.
/// WHY: `IdDispatchCodec` decorates ANY body-decode exception with the
///   packet type name; the handler never runs.
/// DETECTS: an unregistered/renamed 0x08 id, a decoder that tolerates
///   truncated bodies, or a SmolMC close WITHOUT the reason packet (the
///   class defect — `play::decode:243` has no arm).
/// LIMITS: mirrors the 0x35/0x14 truncated rows in `packet_sb_ignore_paths.
///   rs` for a DIFFERENT id — distinct reason string, not a duplicate.
async fn scenario_signed_command_truncated_body_fails_decode(b: &Backend) {
    let c = b.join("SbSignedTr").await;
    b.freeze().await;
    let m = c.mark();
    c.send(sb_signed_command_truncated());
    b.until(&c, 10, "disconnect after truncated signed command", |st| {
        st.closed.is_some()
    })
    .await;
    let ev = c.events_since(m);
    assert_eq!(
        disconnects(&ev),
        [format!(
            "disconnect.genericReason[Internal Exception: io.netty.handler.codec.\
             DecoderException: Failed to decode packet 'serverbound/minecraft:\
             chat_command_signed']"
        )],
        "truncated signed-command disconnect reasons:\n{}",
        fmt_events(&ev)
    );
    assert!(c.st().closed.is_some(), "connection must close");
}

// ---- registration ------------------------------------------------------------
//
// Paired `smolmc` (normal suite) and `stock` (`#[ignore]`, live vanilla 26.3)
// tests from one shared scenario body, mirroring `protocol/
// packet_sb_ignore_paths.rs::sb_ignore_pair` and `protocol/
// packet_gamemode.rs::gm_scenario`. The class contract diverges (SmolMC
// bare-closes, vanilla disconnects with a reason / executes the command), so
// the smolmc twins are expected RED defect reports.

macro_rules! sb_signed_pair {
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

sb_signed_pair!(
    signed_command_bad_checksum_disconnects_smolmc,
    signed_command_bad_checksum_disconnects_stock,
    scenario_signed_command_bad_checksum_disconnects
);
sb_signed_pair!(
    signed_command_offset_overflow_disconnects_smolmc,
    signed_command_offset_overflow_disconnects_stock,
    scenario_signed_command_offset_overflow_disconnects
);
sb_signed_pair!(
    signed_command_ack_unknown_disconnects_smolmc,
    signed_command_ack_unknown_disconnects_stock,
    scenario_signed_command_ack_unknown_disconnects
);
sb_signed_pair!(
    signed_command_window_overflow_disconnects_smolmc,
    signed_command_window_overflow_disconnects_stock,
    scenario_signed_command_window_overflow_disconnects
);
sb_signed_pair!(
    signed_command_valid_checksum_runs_command_smolmc,
    signed_command_valid_checksum_runs_command_stock,
    scenario_signed_command_valid_checksum_runs_command
);
sb_signed_pair!(
    signed_command_truncated_body_fails_decode_smolmc,
    signed_command_truncated_body_fails_decode_stock,
    scenario_signed_command_truncated_body_fails_decode
);
