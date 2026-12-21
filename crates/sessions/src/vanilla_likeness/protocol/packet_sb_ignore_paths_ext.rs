//! Serverbound IGNORE-PATH contracts, EXTENDED group (SBI-02, rank 2 from
//! `.agent-state/SCOUT_PROTOCOL_SB_GAPS.md`): the twelve remaining
//! registered play SB ids whose vanilla handlers silently no-op on gate
//! failure (connection kept), while SmolMC has no arm for any of them in
//! any of its three SB layers. **Awaiting validation** — authored from
//! `unz/` only (MC 26.3, protocol 777). EXPAND mode: test-only, production
//! untouched.
//!
//! CLASS CONTRACT (same as SBI-01, `packet_sb_ignore_paths.rs`): vanilla
//! gates these handlers and keeps the connection when the gate fails;
//! SmolMC reaches `lib.rs:4252-4274`: only `InvalidMovement` /
//! `IllegalChatCharacters` map to a Disconnect packet, everything else →
//! `reason = None` → `malformed(error)` → bare close with NO disconnect
//! packet. Every test below asserts the VANILLA contract on both backends
//! and is expected RED on SmolMC as a defect report (MISSING class),
//! GREEN on stock.
//!
//! SmolMC gap sites (re-verified at base c793e081 in this copy):
//! pre-dispatch match arms are ONLY `0x09, 0x06, 0x0a, 0x0e, 0x0f, 0x05,
//! 0x0c, 0x24, 0x25` plus the act-only list
//! `0x01 | 0x11 | 0x12 | 0x1a | 0x27 | 0x29 | 0x2a | 0x2e | 0x36 | 0x3e |
//! 0x3f | 0x42 | 0x43 => link.act(now)` (lib.rs:4199-4203 — `link.act`
//! records the action time but does NOT consume the packet, so 0x11/0x3f
//! fall through like every other group id); `_ => {}` otherwise.
//! `protocol-777/src/pvp.rs:295` `_ => return Ok(None)`;
//! `protocol-777/src/play.rs:243` `_ => return Err(ProtocolError::
//! UnexpectedPacket)`; `lib.rs:4252-4274` maps only the two movement/chat
//! errors to a Disconnect, the rest close bare.
//!
//! Source map (re-verified line-by-line while authoring; scout line cites
//! independently re-derived, three scout wire claims CORRECTED below):
//!
//! - `custom_click_action` 0x44 wire:
//!   `network/protocol/common/ServerboundCustomClickActionPacket.java:10-15`
//!   record `(Identifier id, Optional<Tag> payload)`; `STREAM_CODEC` =
//!   composite(`Identifier.STREAM_CODEC` (`resources/Identifier.java:21` =
//!   `ByteBufCodecs.STRING_UTF8`, `ByteBufCodecs.java:188` varint length +
//!   UTF-8, cap 32767), `UNTRUSTED_TAG_CODEC`). `UNTRUSTED_TAG_CODEC` =
//!   `optionalTagCodec(() -> NbtAccounter(32768, 16)).apply(lengthPrefixed(
//!   65536))` (`ByteBufCodecs.java:658-659` = VarInt length + slice).
//!   CORRECTION (scout said "payload flag byte"): `optionalTagCodec` has NO
//!   boolean gate — decode is `Optional.ofNullable(FriendlyByteBuf.readNbt)`
//!   (network NBT type byte; 0 = TAG_End → null → absent). Absent payload =
//!   `[varint 1][0x00]`; present = `[varint n][n NBT bytes]`. Handler:
//!   `ServerCommonPacketListenerImpl.java:102-106` →
//!   `MinecraftServer.java:2336-2338` `handleCustomClickAction` =
//!   `LOGGER.debug(...)` ONLY — unconditional log-only no-op, never
//!   disconnects, never replies.
//! - `seen_advancements` 0x33 wire:
//!   `network/protocol/game/ServerboundSeenAdvancementsPacket.java:30-42`
//!   `readEnum(Action)` (VarInt ordinal, `FriendlyByteBuf.java:404-406`:
//!   OPENED_TAB 0, CLOSED_SCREEN 1) then the tab identifier ONLY for
//!   OPENED_TAB. Handler:
//!   `ServerGamePacketListenerImpl.java:607-617` — OPENED_TAB:
//!   `server.getAdvancements().get(id)`; `null` (unknown tab) → nothing.
//!   CLOSED_SCREEN: NO branch at all → silent. Both no-ops keep the
//!   connection.
//! - `debug_subscription_request` 0x17 wire:
//!   `ServerboundDebugSubscriptionRequestPacket.java:12-13`
//!   `registry(DEBUG_SUBSCRIPTION).apply(collection(...))` = VarInt count +
//!   per-entry VarInt registry ids; empty set = `[0x00]`. Handler:
//!   `ServerGamePacketListenerImpl.java:2492-2494` →
//!   `ServerPlayer.java:2465-2467` `requestDebugSubscriptions` =
//!   `requestedDebugSubscriptions = Set.copyOf(...)` STORE-ONLY (no packet,
//!   no disconnect; the READ side `:2469-2471` gates on op permissions —
//!   covered cross-area by `world::edge_waudit_net_handlers::
//!   debug_subscriptions_only_reach_operators`).
//! - `container_button_click` 0x11 wire:
//!   `ServerboundContainerButtonClickPacket.java:11-12`
//!   `ByteBufCodecs.CONTAINER_ID` (`ByteBufCodecs.java:220-228` =
//!   `FriendlyByteBuf.readContainerId` `:585-587` plain VarInt) + VAR_INT
//!   buttonId. Handler:
//!   `ServerGamePacketListenerImpl.java:2326-2340` —
//!   `resetLastActionTime()` first (no wire effect), then gate
//!   `containerMenu.containerId == packet.containerId() && !isSpectator()`;
//!   mismatch → silent. Match → `stillValid` (a joined player's menu is
//!   `InventoryMenu`, containerId 0, `InventoryMenu.java:44-45`; its
//!   `stillValid` `:101-103` = true) → `clickMenuButton` = default
//!   `AbstractContainerMenu.java:361-363` FALSE (InventoryMenu does not
//!   override) → no `broadcastChanges` → silent.
//! - `rename_item` 0x31 wire:
//!   `ServerboundRenameItemPacket.java:23-25` `readUtf()` (VarInt length +
//!   UTF-8). Handler: `ServerGamePacketListenerImpl.java:826-838` —
//!   whole body gated on `containerMenu instanceof AnvilMenu`; a joined
//!   player's menu is `InventoryMenu` → silent no-op. (Menu-open positive
//!   rows exist cross-area: `items::durability_components` Anvil rename,
//!   `crafting::wire` menu-stability.)
//! - `select_trade` 0x34 wire:
//!   `ServerboundSelectTradePacket.java:22-24` `readVarInt`. Handler:
//!   `ServerGamePacketListenerImpl.java:1091-1105` — gated on
//!   `containerMenu instanceof MerchantMenu` → silent with any other menu.
//!   (Menu-open positive row exists cross-area:
//!   `entities::edge_npc_trader_trade`.)
//! - `resource_pack` 0x32 wire:
//!   `network/protocol/common/ServerboundResourcePackPacket.java:12-16`
//!   `readUUID()` (two longs, 16 B, `FriendlyByteBuf.java:448-450`) +
//!   `readEnum(Action)` (SUCCESSFULLY_LOADED 0, DECLINED 1, ...). Handler:
//!   `ServerCommonPacketListenerImpl.java:108-115` — disconnects ONLY when
//!   `action == DECLINED && server.isResourcePackRequired()`;
//!   `MinecraftServer.java:1475-1477` `isResourcePackRequired` =
//!   `getServerResourcePack().filter(isRequired).isPresent()` and the base
//!   `getServerResourcePack` `:1471-1473` = `Optional.empty()`; a
//!   DedicatedServer override EXISTS (`DedicatedServer.java:861-863` →
//!   `DedicatedServerProperties.serverResourcePackInfo:189`, from the
//!   `resource-pack*` props) but the reference profile sets no property →
//!   empty) → DECLINED with no required pack = silent no-op, connection
//!   kept.
//! - `spectator_action` 0x3f wire:
//!   `ServerboundSpectatorActionPacket.java:10-11` record
//!   `(OptionalInt spectateEntityId)` via `ByteBufCodecs.OPTIONAL_VAR_INT`
//!   (`ByteBufCodecs.java:120-123`: VarInt `ix`, `ix == 0` → EMPTY, else
//!   `ix - 1`). CORRECTION (scout said absent = `[0x3f]`): the VarInt 0
//!   byte IS the absent encoding — `[0x3f][0x00]`. Handler:
//!   `ServerGamePacketListenerImpl.java:2165-2181` — gate
//!   `hasClientLoaded() && isSpectator()`; non-spectator → whole body
//!   skipped (silent, connection kept; `resetLastActionTime` is INSIDE the
//!   gate so nothing runs). Spectator + absent id → gate passes,
//!   `resetLastActionTime()`, no entity → nothing else. (The spectator
//!   POSITIVE camera path is covered cross-area by
//!   `world::edge_waudit_net_handlers::spectator_action_sets_camera_only_
//!   in_range` — which also resolves scout H2: `setCamera` DOES emit CB
//!   SetCamera after a PlayerPosition.)
//! - `teleport_to_entity` 0x40 wire:
//!   `ServerboundTeleportToEntityPacket.java:15-17` `readUUID()` (16 B).
//!   Handler: `ServerGamePacketListenerImpl.java:1667-1682` — whole body
//!   gated on `isSpectator()`; non-spectator → silent no-op. (Positive
//!   spectator rows cross-area:
//!   `world::edge_waudit_net_handlers::teleport_to_entity_only_for_
//!   spectators`.)
//! - `block_entity_tag_query` 0x02 wire:
//!   `ServerboundBlockEntityTagQueryPacket.java:12-14` VarInt transactionId
//!   + `readBlockPos()` = ONE packed long (`FriendlyByteBuf.java:323-325`
//!   `BlockPos.of(readLong)` — NOT three VarInts). Handler:
//!   `ServerGamePacketListenerImpl.java:1212-1219` — gated on
//!   `Permissions.COMMANDS_GAMEMASTER`; non-op → silent no-op (the op
//!   positive row needs an op fixture = scout H4 blocker; the world area
//!   covers op rows cross-area:
//!   `edge_waudit_net_handlers::tag_queries_need_gamemaster_and_strip_
//!   metadata`, `edge_wres_perm_handlers::gamemaster_packet_gates_at_
//!   level_1_versus_2`).
//! - `entity_tag_query` 0x19 wire:
//!   `ServerboundEntityTagQueryPacket.java:12-13` two VarInts. Handler:
//!   `ServerGamePacketListenerImpl.java:1160-1188` — same COMMANDS_GAMEMASTER
//!   gate; non-op → silent no-op.
//! - `paddle_boat` 0x23 wire:
//!   `ServerboundPaddleBoatPacket.java:20-21` two booleans (left, right).
//!   Handler: `ServerGamePacketListenerImpl.java:1686-1693` —
//!   `getControlledVehicle()` is null on foot (`Entity.java:4029-4031`,
//!   cited by `entities/edge_ride2_boats.rs:31-34`) → `instanceof
//!   AbstractBoat` fails → silent no-op.
//! - Fault rendering (all liveness proofs):
//!   `network/codec/IdDispatchCodec.java:27-43` wraps any body-decode
//!   exception in `DecoderException("Failed to decode packet '<type>'")`;
//!   `network/Connection.java:110-122` `exceptionCaught` sends
//!   `disconnect.genericReason["Internal Exception: " + cause]` then
//!   closes. `PacketType.toString()` (`network/protocol/PacketType.java:8-
//!   12`) = `"serverbound/" + Identifier` — the SAME format for common
//!   packets (`CommonPacketTypes.java:24-29` uses the same
//!   `createServerbound` factory), so 0x44/0x32 render
//!   `serverbound/minecraft:custom_click_action` /
//!   `serverbound/minecraft:resource_pack` like the SBI-01 game packets.
//!
//! Dedup (read-only inventory, suite-wide grep):
//! - SBI-01 `packet_sb_ignore_paths.rs`: 0x14/0x35 only — disjoint ids;
//!   my fault rows reuse its PROVEN pattern, different reason strings.
//! - `world::edge_waudit_net_handlers` (dual!-registered; SmolMC side
//!   recorded red/defect per `areas/world-edge_waudit.md` §2): behavioral
//!   contracts for 0x40 (survival negative + spectator positives), 0x3f
//!   (survival negative + range/camera), 0x02/0x19 (op positive + non-op
//!   negative), 0x33 (6-step tab matrix incl. unknown + CLOSED_SCREEN),
//!   0x32+0x44 (`ignored_common_packets` multi-packet bundle +
//!   `custom_click_payload_depth_limit_is_16`), 0x17 (op gate). INCREMENT
//!   of this slice: per-id TRANSPORT class — gate-fail silent no-op with
//!   the connection kept, proved by a truncated-fault liveness frame on
//!   the SAME id with the exact per-id decode reason (the world bundle
//!   asserts no specific CB but never proves liveness per id), plus the
//!   rows below the world slice does not reach at all.
//! - `entities/edge_ride2_boats.rs:59-71` phase 0: unmounted boat emits no
//!   paddle metadata (behavioral, boat fixture). INCREMENT: on-foot
//!   transport class + fault liveness, no boat fixture.
//! - `items/durability_components.rs` + `crafting/wire.rs`: rename_item
//!   MENU-OPEN rows. `entities/edge_npc_trader_trade.rs`: select_trade
//!   MENU-OPEN positive. `blocks/mechanics_deep.rs:165,2327,2343`:
//!   container_button_click with an open window. INCREMENT: menu-CLOSED
//!   gate rows (same pattern SBI-01 applied to set_beacon).
//! - `world/edge_session_misc.rs:133-149`: 0x03 bundle bounds (recorded,
//!   not re-sliced; 0x03 not in this group).
//!
//! Uncovered branches (declared, not asserted): 0x02/0x19 op positive rows
//! (H4 op-fixture blocker; world area covers); 0x40 spectator teleport
//! positive (world covers); 0x3f spectator camera positive (world covers,
//! H2 resolved there); 0x33 known-root tab selection (world covers); 0x32
//! required-pack DECLINED disconnect row (needs `resource-pack` property +
//! harness patch — `edge_wres_net_pack` covers stock-side); 0x44 payload
//! depth-limit rows (world covers); 0x17 non-empty subscription sets +
//! DebugSample emission (world covers); 0x23 mounted positive paddle sync
//! (edge_ride2 covers).
//!
//! Status: every test is NEWLY AUTHORED and AWAITING INDEPENDENT VALIDATION.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Wr;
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

/// SBI-01 liveness proof, re-used verbatim in shape: after the ignored
/// frame and a bounded window, a truncated body frame on the SAME id must
/// fail decode with the exact `Failed to decode packet` reason
/// (`IdDispatchCodec.java:27-43` + `Connection.java:110-122`), proving the
/// server was alive and still decoding that id. SmolMC closes on the
/// ignored packet itself → the first assertion is the defect report.
async fn assert_ignored_then_fault_reason(
    b: &Backend,
    c: &Client,
    fault: Vec<u8>,
    packet_name: &str,
) {
    b.tick(3).await;
    let (closed, errors, window) = {
        let st = c.st();
        (st.closed.clone(), st.decode_errors.clone(), st.window)
    };
    assert!(
        closed.is_none(),
        "ignored {packet_name} must NOT close the connection \
         (vanilla gate no-op keeps it; SmolMC has no arm → malformed close):\n\
         closed={closed:?} errors={errors:#?}"
    );
    assert!(
        errors.is_empty(),
        "ignored {packet_name} must decode cleanly: {errors:#?}"
    );
    assert!(window.is_none(), "no menu may open: {window:?}");
    let m = c.mark();
    c.send(fault);
    b.until(c, 10, "disconnect after truncated fault", |st| {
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
        "truncated-fault disconnect reasons:\n{}",
        fmt_events(&ev)
    );
    assert!(c.st().closed.is_some(), "connection must close");
}

// ---- wire builders (each cite re-verified; see module doc) ------------------

/// `[0x44]` id + Identifier (STRING_UTF8) + absent payload = length-prefixed
/// TAG_End (`ServerboundCustomClickActionPacket.java:10-15`;
/// `optionalTagCodec` decode = `readNbt`, 0x00 → null).
fn sb_custom_click_absent() -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::CUSTOM_CLICK_ACTION);
    w.string("minecraft:vl_click").varint(1).u8(0x00);
    w.0
}

/// Same with a PRESENT minimal payload: a 4-byte network NBT compound with
/// an empty name (`[type 0x0A][u16 name len 0][TAG_End]`), length-prefixed
/// by VarInt (`ByteBufCodecs.lengthPrefixed`, `FriendlyByteBuf.readNbt`).
fn sb_custom_click_present() -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::CUSTOM_CLICK_ACTION);
    w.string("minecraft:vl_click")
        .varint(4)
        .raw(&[0x0A, 0x00, 0x00, 0x00]);
    w.0
}

/// Bare `[0x44]` fault frame: the first body read (Identifier STRING_UTF8
/// VarInt) fails on an empty buffer.
fn sb_custom_click_fault() -> Vec<u8> {
    vec![vanilla::play_sb::CUSTOM_CLICK_ACTION as u8]
}

/// `[0x33][varint 1]` CLOSED_SCREEN (`ServerboundSeenAdvancementsPacket.java
/// :30-42` readEnum ordinal; no tab field for CLOSED_SCREEN).
fn sb_seen_closed_screen() -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::SEEN_ADVANCEMENTS);
    w.varint(1);
    w.0
}

/// `[0x33][varint 0][string tab]` OPENED_TAB with a well-formed unknown tab.
fn sb_seen_opened_tab(tab: &str) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::SEEN_ADVANCEMENTS);
    w.varint(0).string(tab);
    w.0
}

/// `[0x17][varint 0]` empty subscription set
/// (`ServerboundDebugSubscriptionRequestPacket.java:12-13` collection codec).
fn sb_debug_subscriptions_empty() -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::DEBUG_SUBSCRIPTION_REQUEST);
    w.varint(0);
    w.0
}

/// `[0x3f][varint 0]` absent spectate target
/// (`ByteBufCodecs.OPTIONAL_VAR_INT`, `ByteBufCodecs.java:120-123`).
fn sb_spectator_action_absent() -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::SPECTATOR_ACTION);
    w.varint(0);
    w.0
}

/// `[0x40][16-byte UUID]` (`ServerboundTeleportToEntityPacket.java:15-17`
/// readUUID = two longs). Fixed pattern; the non-spectator gate precedes
/// any lookup.
fn sb_teleport_to_entity(uuid: [u8; 16]) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::TELEPORT_TO_ENTITY);
    w.raw(&uuid);
    w.0
}

/// `[0x11][varint containerId][varint buttonId]`
/// (`ServerboundContainerButtonClickPacket.java:11-12`; CONTAINER_ID =
/// plain VarInt, `FriendlyByteBuf.java:585-587`).
fn sb_container_button_click(container: i32, button: i32) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::CONTAINER_BUTTON_CLICK);
    w.varint(container).varint(button);
    w.0
}

/// `[0x31][varint len][utf8 name]` (`ServerboundRenameItemPacket.java:23-25`
/// readUtf).
fn sb_rename_item(name: &str) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::RENAME_ITEM);
    w.string(name);
    w.0
}

/// `[0x34][varint item]` (`ServerboundSelectTradePacket.java:22-24`).
fn sb_select_trade(item: i32) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::SELECT_TRADE);
    w.varint(item);
    w.0
}

/// `[0x32][16-byte UUID][varint action]`
/// (`ServerboundResourcePackPacket.java:12-16` readUUID + readEnum;
/// DECLINED ordinal 1).
fn sb_resource_pack_declined(uuid: [u8; 16]) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::RESOURCE_PACK);
    w.raw(&uuid).varint(1);
    w.0
}

/// `[0x02][varint txn][packed-long pos]`
/// (`ServerboundBlockEntityTagQueryPacket.java:12-14`; pos = ONE
/// `BlockPos.of(readLong)` — `[0, 0, 0]` packs to 0 under any layout).
fn sb_block_tag_query(tx: i32, pos: [i32; 3]) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::BLOCK_ENTITY_TAG_QUERY);
    w.varint(tx).block_pos(pos);
    w.0
}

/// `[0x19][varint txn][varint entity]`
/// (`ServerboundEntityTagQueryPacket.java:12-13`).
fn sb_entity_tag_query(tx: i32, entity: i32) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::ENTITY_TAG_QUERY);
    w.varint(tx).varint(entity);
    w.0
}

/// `[0x23][bool left][bool right]`
/// (`ServerboundPaddleBoatPacket.java:20-21`).
fn sb_paddle_boat(left: bool, right: bool) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::PADDLE_BOAT);
    w.bool(left).bool(right);
    w.0
}

/// Bare `[id]` fault frame factory (first body read fails on empty buffer).
fn fault(id: i32) -> Vec<u8> {
    vec![id as u8]
}

// ---- custom_click_action 0x44 rows -------------------------------------------

/// VANILLA: `ServerCommonPacketListenerImpl.java:102-106` →
///   `MinecraftServer.java:2336-2338`: `handleCustomClickAction` is a
///   LOGGER.debug call ONLY — unconditional no-op, no packet, no kick.
/// PATH: SB 0x44 `[id][varint 1][0x00]` (absent payload = length-prefixed
///   TAG_End, `optionalTagCodec` via `readNbt`) → log → nothing sent.
/// EXPECT: healthy after a bounded window, no menu, and a truncated 0x44
///   frame afterwards still decodes with the exact
///   `Failed to decode packet 'serverbound/minecraft:custom_click_action'`
///   reason (liveness proof, not a close).
/// WHY: the handler has no branch that can disconnect; the fault reason
///   text comes from `IdDispatchCodec.java:33-40` + `Connection.java:110-122`.
/// DETECTS: SmolMC closing (no arm — the defect under report), a disconnect
///   packet for an ignored frame, or a truncated 0x44 frame being accepted.
/// LIMITS: join fixture only; payload depth limits are covered cross-area
///   (`world::edge_waudit_net_handlers::custom_click_payload_depth_limit_
///   is_16`).
async fn scenario_custom_click_absent(b: &Backend) {
    let c = b.join("SbiExtClickA").await;
    b.freeze().await;
    c.send(sb_custom_click_absent());
    b.quiet().await;
    assert_ignored_then_fault_reason(b, &c, sb_custom_click_fault(), "custom_click_action").await;
}

/// VANILLA: same handler (`MinecraftServer.java:2336-2338` logs
///   `payload.orElse(null)`) — a PRESENT payload takes the same log-only
///   path; the Optional branch cannot change the observable.
/// PATH: SB 0x44 with a 4-byte NBT compound payload (`[0x0A][u16 0][0x00]`)
///   → decode ok → log → nothing sent.
/// EXPECT: healthy + truncated-0x44 fault reason (as the absent row).
/// WHY: the NBT is within `NbtAccounter(32768, 16)` (depth 1, 4 bytes) so
///   decode succeeds; the gate-free handler drops it either way.
/// DETECTS: a payload-dependent handler difference, a SmolMC arm that
///   accepts absent but closes on present payloads, or an NBT depth/size
///   misread.
/// LIMITS: minimal compound stands in for any payload; the 16/17 depth
///   boundary is the world area's.
async fn scenario_custom_click_present(b: &Backend) {
    let c = b.join("SbiExtClickP").await;
    b.freeze().await;
    c.send(sb_custom_click_present());
    b.quiet().await;
    assert_ignored_then_fault_reason(b, &c, sb_custom_click_fault(), "custom_click_action").await;
}

/// VANILLA: a bare `[0x44]` frame fails the FIRST body read (Identifier
///   STRING_UTF8 VarInt on an empty buffer) → wrapped by
///   `IdDispatchCodec.java:33-40` → `Connection.java:110-122`
///   `disconnect.genericReason["Internal Exception: ...DecoderException:
///   Failed to decode packet 'serverbound/minecraft:custom_click_action'"]`
///   + close. This is the fault-side report of the class defect: SmolMC
///   sends NO reason packet for its own closes.
/// PATH: SB frame `[0x44]` (no body) → decode fault → Disconnect + close.
/// EXPECT: exactly one Disconnect with the exact reason; connection closed.
/// WHY: the fault precedes the handler; permission/game-mode irrelevant.
/// DETECTS: accepting a truncated 0x44 frame, a SmolMC close WITHOUT the
///   reason packet (the class defect, cf. SBI-01 truncated rows), or a
///   wrong packet name in the reason.
/// LIMITS: mirrors the SBI-01 0x14/0x35 fault rows for a DIFFERENT id
///   (distinct reason string), plus the world area's depth-17 row uses a
///   different fault mechanism (NbtAccounter, not truncation).
async fn scenario_custom_click_truncated(b: &Backend) {
    let c = b.join("SbiExtClickT").await;
    b.freeze().await;
    let m = c.mark();
    c.send(sb_custom_click_fault());
    b.until(&c, 10, "disconnect after truncated custom_click", |st| {
        st.closed.is_some()
    })
    .await;
    let ev = c.events_since(m);
    assert_eq!(
        disconnects(&ev),
        [format!(
            "disconnect.genericReason[Internal Exception: io.netty.handler.codec.\
             DecoderException: Failed to decode packet 'serverbound/minecraft:\
             custom_click_action']"
        )],
        "truncated custom_click disconnect reasons:\n{}",
        fmt_events(&ev)
    );
    assert!(c.st().closed.is_some(), "connection must close");
}

// ---- seen_advancements 0x33 rows ----------------------------------------------

/// VANILLA: `ServerGamePacketListenerImpl.java:607-617` — the handler has
///   NO branch for CLOSED_SCREEN (only `if action == OPENED_TAB`), so
///   `[0x33][0x01]` is a pure silent no-op; connection kept.
/// PATH: SB 0x33 CLOSED_SCREEN → no branch → nothing sent.
/// EXPECT: healthy + truncated-0x33 fault reason proving liveness.
/// WHY: `readEnum` ordinal 1 (`FriendlyByteBuf.java:404-406`) decodes
///   cleanly; the absence of an else-branch is the contract.
/// DETECTS: SmolMC closing (no arm), a phantom packet for CLOSED_SCREEN,
///   or a truncated 0x33 frame being accepted.
/// LIMITS: join fixture only; the known-root tab SELECTION positive (CB
///   SelectAdvancementsTab) is the world area's.
async fn scenario_seen_closed_screen(b: &Backend) {
    let c = b.join("SbiExtSeenC").await;
    b.freeze().await;
    c.send(sb_seen_closed_screen());
    b.quiet().await;
    assert_ignored_then_fault_reason(
        b,
        &c,
        fault(vanilla::play_sb::SEEN_ADVANCEMENTS),
        "seen_advancements",
    )
    .await;
}

/// VANILLA: `ServerGamePacketListenerImpl.java:609-615` — OPENED_TAB looks
///   up `server.getAdvancements().get(id)`; an UNKNOWN tab resolves to
///   `null` → `if (advancement != null)` fails → silent no-op, connection
///   kept.
/// PATH: SB 0x33 `[0x00][string "minecraft:no_such_tab"]` → lookup null →
///   nothing sent.
/// EXPECT: healthy + truncated-0x33 fault reason.
/// WHY: the identifier is well-formed (`Identifier.parse` succeeds), so
///   the decode passes and the NULL-lookup branch is the one under test.
/// DETECTS: SmolMC closing, a selected-tab CB for an unknown id, or a
///   decode-level identifier rejection where vanilla accepts.
/// LIMITS: the tab must not exist in the advancement tree; `minecraft:
///   no_such_tab` is not registered in `unz/data` (no advancements dir
///   match for it).
async fn scenario_seen_opened_tab_unknown(b: &Backend) {
    let c = b.join("SbiExtSeenU").await;
    b.freeze().await;
    c.send(sb_seen_opened_tab("minecraft:no_such_tab"));
    b.quiet().await;
    assert_ignored_then_fault_reason(
        b,
        &c,
        fault(vanilla::play_sb::SEEN_ADVANCEMENTS),
        "seen_advancements",
    )
    .await;
}

// ---- debug_subscription_request 0x17 row --------------------------------------

/// VANILLA: `ServerGamePacketListenerImpl.java:2492-2494` →
///   `ServerPlayer.java:2465-2467` `requestDebugSubscriptions` STORES
///   `Set.copyOf(subscriptions)` — no packet, no permission check on the
///   WRITE side; the empty set is the minimal valid wire frame
///   (collection codec count 0, `ServerboundDebugSubscriptionRequestPacket
///   .java:12-13`).
/// PATH: SB 0x17 `[0x00]` → store empty set → nothing sent.
/// EXPECT: healthy + truncated-0x17 fault reason proving liveness.
/// WHY: an empty collection decodes without touching the DEBUG_SUBSCRIPTION
///   registry; storage is unconditional.
/// DETECTS: SmolMC closing, a DebugSample or any CB for the request, or a
///   permission-side disconnect on the write path (vanilla gates only the
///   READ, `ServerPlayer.java:2469-2471`).
/// LIMITS: non-empty subscription sets + DebugSample emission are the
///   world area's (`debug_subscriptions_only_reach_operators`).
async fn scenario_debug_sub_empty(b: &Backend) {
    let c = b.join("SbiExtDbg").await;
    b.freeze().await;
    c.send(sb_debug_subscriptions_empty());
    b.quiet().await;
    assert_ignored_then_fault_reason(
        b,
        &c,
        fault(vanilla::play_sb::DEBUG_SUBSCRIPTION_REQUEST),
        "debug_subscription_request",
    )
    .await;
}

// ---- spectator_action 0x3f rows ------------------------------------------------

/// VANILLA: `ServerGamePacketListenerImpl.java:2165-2181` — the WHOLE body
///   is gated on `hasClientLoaded() && isSpectator()`; a survival player's
///   frame is dropped before anything (even `resetLastActionTime`) runs →
///   silent no-op, connection kept.
/// PATH: SB 0x3f `[0x00]` (absent target, OPTIONAL_VAR_INT ix==0) →
///   spectator gate fails → nothing.
/// EXPECT: healthy + truncated-0x3f fault reason.
/// WHY: gate order is client-loaded → spectator → entity presence; the
///   absent target never becomes reachable for a non-spectator.
/// DETECTS: SmolMC closing (no arm), a camera/position CB for a
///   non-spectator, or an idle-kick triggered by the frame.
/// LIMITS: the spectator positive rows (range, camera) are the world
///   area's; `resetLastActionTime` has no wire-observable.
async fn scenario_spectator_action_absent_non_spectator(b: &Backend) {
    let c = b.join("SbiExtSpecN").await;
    b.freeze().await;
    c.send(sb_spectator_action_absent());
    b.quiet().await;
    assert_ignored_then_fault_reason(
        b,
        &c,
        fault(vanilla::play_sb::SPECTATOR_ACTION),
        "spectator_action",
    )
    .await;
}

/// VANILLA: `ServerGamePacketListenerImpl.java:2166-2170` — with a
///   SPECTATOR the gate PASSES: `resetLastActionTime()` runs (no wire
///   effect), then `spectateEntityId()` is absent → the `if isPresent`
///   branch is skipped → still nothing sent, connection kept. This row
///   isolates the gate-PASS + absent-target branch from the gate-FAIL row.
/// PATH: game-mode fixture → spectator; SB 0x3f `[0x00]` → gate passes →
///   reset only → nothing.
/// EXPECT: healthy + truncated-0x3f fault reason.
/// WHY: `OPTIONAL_VAR_INT` ix 0 → `OptionalInt.empty`
///   (`ByteBufCodecs.java:120-123`); no entity lookup happens.
/// DETECTS: a camera packet for an absent target, a SmolMC partial arm
///   that closes only for spectators, or the fixture itself failing.
/// LIMITS: the game-mode switch is a precondition fixture (SBI-01 idiom);
///   target-present rows are the world area's.
async fn scenario_spectator_action_absent_spectator(b: &Backend) {
    let c = b.join("SbiExtSpecS").await;
    match b {
        Backend::SmolMc(s) => s.fixture_game_mode(&c, 3).await,
        Backend::Stock(s) => {
            s.gamemode("spectator", "SbiExtSpecS").await;
            s.quiet().await;
        }
    }
    b.freeze().await;
    c.send(sb_spectator_action_absent());
    b.quiet().await;
    assert_ignored_then_fault_reason(
        b,
        &c,
        fault(vanilla::play_sb::SPECTATOR_ACTION),
        "spectator_action",
    )
    .await;
}

// ---- teleport_to_entity 0x40 row ------------------------------------------------

/// VANILLA: `ServerGamePacketListenerImpl.java:1667-1682` — the WHOLE body
///   is gated on `isSpectator()`; a survival player's UUID frame is dropped
///   before any level iteration → silent no-op, connection kept.
/// PATH: SB 0x40 `[16-byte UUID]` → spectator gate fails → nothing.
/// EXPECT: healthy + truncated-0x40 fault reason.
/// WHY: the gate precedes `packet.getEntity(level)`; the UUID value is
///   never consulted for a non-spectator (fixed pattern bytes suffice).
/// DETECTS: SmolMC closing, a position-sync CB for a non-spectator, or an
///   entity-UUID validation failure where vanilla has none.
/// LIMITS: spectator teleport positives are the world area's
///   (`teleport_to_entity_only_for_spectators`).
async fn scenario_teleport_to_entity_non_spectator(b: &Backend) {
    let c = b.join("SbiExtTp").await;
    b.freeze().await;
    c.send(sb_teleport_to_entity([0x5a; 16]));
    b.quiet().await;
    assert_ignored_then_fault_reason(
        b,
        &c,
        fault(vanilla::play_sb::TELEPORT_TO_ENTITY),
        "teleport_to_entity",
    )
    .await;
}

// ---- container_button_click 0x11 rows -------------------------------------------

/// VANILLA: `ServerGamePacketListenerImpl.java:2326-2340` — after
///   `resetLastActionTime()` (no wire effect), the gate
///   `containerMenu.containerId == packet.containerId() && !isSpectator()`
///   fails for an unknown id (a joined player's menu is InventoryMenu,
///   containerId 0, `InventoryMenu.java:44-45`) → silent no-op.
/// PATH: SB 0x11 `[varint 999][varint 0]` → id gate fails → nothing.
/// EXPECT: healthy + truncated-0x11 fault reason.
/// WHY: CONTAINER_ID is a plain VarInt (`FriendlyByteBuf.java:585-587`),
///   so 999 decodes cleanly and only the equality gate rejects it.
/// DETECTS: SmolMC closing, a broadcastChanges for a mismatched id, or a
///   wire-order swap (the truncated-fault liveness proof carries the
///   id-decode contract).
/// LIMITS: join fixture only; open-window button rows are
///   `blocks::mechanics_deep` (102/104 on a creative window).
async fn scenario_container_button_wrong_id(b: &Backend) {
    let c = b.join("SbiExtBtnW").await;
    b.freeze().await;
    c.send(sb_container_button_click(999, 0));
    b.quiet().await;
    assert_ignored_then_fault_reason(
        b,
        &c,
        fault(vanilla::play_sb::CONTAINER_BUTTON_CLICK),
        "container_button_click",
    )
    .await;
}

/// VANILLA: `containerId == 0` MATCHES the player's own InventoryMenu so
///   the id gate PASSES and `!isSpectator()` passes; `stillValid` is true
///   (`InventoryMenu.java:101-103`), then `clickMenuButton` hits the
///   DEFAULT `AbstractContainerMenu.java:361-363` (`return false` —
///   InventoryMenu does not override) → `clickAccepted` false → no
///   `broadcastChanges` → silent no-op. This row isolates the SECOND gate
///   from the first.
/// PATH: SB 0x11 `[varint 0][varint 0]` → id gate passes → button rejected
///   → nothing sent.
/// EXPECT: healthy + truncated-0x11 fault reason.
/// WHY: `resetLastActionTime` runs but has no wire effect; the default
///   clickMenuButton is the branch under test.
/// DETECTS: a menu that accepts button 0 with a side effect, a SmolMC arm,
///   or a stock close when the id matches the inventory menu.
/// LIMITS: join fixture only; open-menu rows are `blocks::mechanics_deep`.
async fn scenario_container_button_inventory_menu_id(b: &Backend) {
    let c = b.join("SbiExtBtnI").await;
    b.freeze().await;
    c.send(sb_container_button_click(0, 0));
    b.quiet().await;
    assert_ignored_then_fault_reason(
        b,
        &c,
        fault(vanilla::play_sb::CONTAINER_BUTTON_CLICK),
        "container_button_click",
    )
    .await;
}

// ---- rename_item 0x31 row --------------------------------------------------------

/// VANILLA: `ServerGamePacketListenerImpl.java:826-838` — the whole body
///   is gated on `containerMenu instanceof AnvilMenu`; a joined player's
///   menu is InventoryMenu → silent no-op, connection kept. (The menu-open
///   positive rows live in `items::durability_components` /
///   `crafting::wire` — different branch.)
/// PATH: SB 0x31 `[varint 4]["Test"]` (readUtf) → Anvil gate fails →
///   nothing.
/// EXPECT: healthy + truncated-0x31 fault reason.
/// WHY: the name payload is irrelevant once the menu gate fails; readUtf
///   (VarInt length + UTF-8) decodes cleanly.
/// DETECTS: SmolMC closing, an item-rename CB, or a name-length limit
///   where vanilla has none (readUtf caps at 32767 chars, not hit).
/// LIMITS: join fixture only.
async fn scenario_rename_item_menu_closed(b: &Backend) {
    let c = b.join("SbiExtRename").await;
    b.freeze().await;
    c.send(sb_rename_item("Test"));
    b.quiet().await;
    assert_ignored_then_fault_reason(b, &c, fault(vanilla::play_sb::RENAME_ITEM), "rename_item")
        .await;
}

// ---- select_trade 0x34 row ---------------------------------------------------------

/// VANILLA: `ServerGamePacketListenerImpl.java:1091-1105` — the body is
///   gated on `containerMenu instanceof MerchantMenu`; a joined player's
///   menu is InventoryMenu → silent no-op, connection kept. (The menu-open
///   positive lives in `entities::edge_npc_trader_trade`.)
/// PATH: SB 0x34 `[varint 0]` → merchant gate fails → nothing.
/// EXPECT: healthy + truncated-0x34 fault reason.
/// WHY: the selection value is irrelevant once the menu gate fails.
/// DETECTS: SmolMC closing, a trade-selection CB, or an out-of-range
///   selection validation where vanilla has none (the handler only forwards
///   the int to `setSelectionHint` inside the gate).
/// LIMITS: join fixture only.
async fn scenario_select_trade_menu_closed(b: &Backend) {
    let c = b.join("SbiExtTrade").await;
    b.freeze().await;
    c.send(sb_select_trade(0));
    b.quiet().await;
    assert_ignored_then_fault_reason(b, &c, fault(vanilla::play_sb::SELECT_TRADE), "select_trade")
        .await;
}

// ---- resource_pack 0x32 row --------------------------------------------------------

/// VANILLA: `ServerCommonPacketListenerImpl.java:108-115` — disconnects
///   ONLY when `action == DECLINED && server.isResourcePackRequired()`;
///   `MinecraftServer.java:1475-1477` resolves the required-pack flag from
///   `getServerResourcePack()` (`:1471-1473` base = `Optional.empty()`;
///   DedicatedServer override EXISTS — `DedicatedServer.java:861-863` →
///   `serverResourcePackInfo:189` from `resource-pack*` props — but the
///   reference profile sets no property) → with no required pack, DECLINED
///   is a silent no-op and the connection is kept.
/// PATH: SB 0x32 `[16-byte UUID][varint 1]` (DECLINED ordinal 1,
///   `ServerboundResourcePackPacket.java:12-16`) → required-pack gate
///   false → nothing.
/// EXPECT: healthy + truncated-0x32 fault reason.
/// WHY: the reference profile sets no `resource-pack` property, so the
///   disconnect branch is unreachable on BOTH backends; the UUID is never
///   compared.
/// DETECTS: SmolMC closing, a `multiplayer.requiredTexturePrompt.disconnect`
///   for a non-required pack, or a resource-pack push/pop CB.
/// LIMITS: the required-pack DECLINED disconnect row needs a
///   `resource-pack` server property + harness support (cross-area
///   `world::edge_wres_net_pack`, needs the world-edge_wres harness patch).
async fn scenario_resource_pack_declined(b: &Backend) {
    let c = b.join("SbiExtPack").await;
    b.freeze().await;
    c.send(sb_resource_pack_declined([0x11; 16]));
    b.quiet().await;
    assert_ignored_then_fault_reason(
        b,
        &c,
        fault(vanilla::play_sb::RESOURCE_PACK),
        "resource_pack",
    )
    .await;
}

// ---- block_entity_tag_query 0x02 negative row ---------------------------------------

/// VANILLA: `ServerGamePacketListenerImpl.java:1212-1219` — gated on
///   `Permissions.COMMANDS_GAMEMASTER`; a non-op player's query is dropped
///   before the block-entity lookup → silent no-op, connection kept.
/// PATH: SB 0x02 `[varint 1][packed-long pos (0,0,0)]` → permission gate
///   fails → nothing.
/// EXPECT: healthy + truncated-0x02 fault reason.
/// WHY: the pos is ONE packed long (`FriendlyByteBuf.java:323-325`
///   `BlockPos.of(readLong)`); (0,0,0) packs to 0 under any layout, so the
///   decode cannot fail and only the gate rejects.
/// DETECTS: SmolMC closing, a TagQuery CB for a non-op, or an op
///   mis-detection (the harness join is non-op by default).
/// LIMITS: negative row only; the op positive rows are the world area's
///   (scout H4 op-fixture blocker respected).
async fn scenario_block_tag_query_non_op(b: &Backend) {
    let c = b.join("SbiExtBEQ").await;
    b.freeze().await;
    c.send(sb_block_tag_query(1, [0, 0, 0]));
    b.quiet().await;
    assert_ignored_then_fault_reason(
        b,
        &c,
        fault(vanilla::play_sb::BLOCK_ENTITY_TAG_QUERY),
        "block_entity_tag_query",
    )
    .await;
}

// ---- entity_tag_query 0x19 negative row ------------------------------------------------

/// VANILLA: `ServerGamePacketListenerImpl.java:1160-1188` — same
///   COMMANDS_GAMEMASTER gate; a non-op player's query is dropped before
///   the entity lookup → silent no-op, connection kept.
/// PATH: SB 0x19 `[varint 1][varint 1]` → permission gate fails → nothing.
/// EXPECT: healthy + truncated-0x19 fault reason.
/// WHY: both fields are VarInts; any values decode, only the gate rejects.
/// DETECTS: SmolMC closing, a TagQuery CB for a non-op, or a reply for the
///   unknown entity id 1 (vanilla also gates that, `:1164`).
/// LIMITS: negative row only; op positives are the world area's.
async fn scenario_entity_tag_query_non_op(b: &Backend) {
    let c = b.join("SbiExtENTQ").await;
    b.freeze().await;
    c.send(sb_entity_tag_query(1, 1));
    b.quiet().await;
    assert_ignored_then_fault_reason(
        b,
        &c,
        fault(vanilla::play_sb::ENTITY_TAG_QUERY),
        "entity_tag_query",
    )
    .await;
}

// ---- paddle_boat 0x23 row ----------------------------------------------------------------

/// VANILLA: `ServerGamePacketListenerImpl.java:1686-1693` —
///   `getControlledVehicle()` is null on foot (`Entity.java:4029-4031`) →
///   `instanceof AbstractBoat` fails → silent no-op, connection kept.
/// PATH: SB 0x23 `[bool true][bool false]` → vehicle gate fails → nothing.
/// EXPECT: healthy + truncated-0x23 fault reason.
/// WHY: no boat fixture is needed — the gate is the player's own vehicle
///   state, which is null immediately after join.
/// DETECTS: SmolMC closing, a paddle-state SetEntityData, or a vehicle
///   requirement the vanilla handler does not have.
/// LIMITS: the mounted positive paddle sync + the unmounted-boat metadata
///   phase are `entities::edge_ride2_boats::boat_paddle_state_sync`
///   (behavioral, boat fixture); this row is the transport class only.
async fn scenario_paddle_boat_on_foot(b: &Backend) {
    let c = b.join("SbiExtPaddle").await;
    b.freeze().await;
    c.send(sb_paddle_boat(true, false));
    b.quiet().await;
    assert_ignored_then_fault_reason(b, &c, fault(vanilla::play_sb::PADDLE_BOAT), "paddle_boat")
        .await;
}

// ---- registration ------------------------------------------------------------
//
// Paired `smolmc` (normal suite) and `stock` (`#[ignore]`, live vanilla
// 26.3) tests from one shared scenario body, mirroring SBI-01
// `packet_sb_ignore_paths.rs::sb_ignore_pair`. The class contract diverges
// (SmolMC silent-closes, vanilla ignores), so the smolmc twins are expected
// RED defect reports.

macro_rules! sb_ignore_ext_pair {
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

sb_ignore_ext_pair!(
    custom_click_action_no_payload_ignored_smolmc,
    custom_click_action_no_payload_ignored_stock,
    scenario_custom_click_absent
);
sb_ignore_ext_pair!(
    custom_click_action_with_payload_ignored_smolmc,
    custom_click_action_with_payload_ignored_stock,
    scenario_custom_click_present
);
sb_ignore_ext_pair!(
    custom_click_action_truncated_body_smolmc,
    custom_click_action_truncated_body_stock,
    scenario_custom_click_truncated
);
sb_ignore_ext_pair!(
    seen_advancements_closed_screen_ignored_smolmc,
    seen_advancements_closed_screen_ignored_stock,
    scenario_seen_closed_screen
);
sb_ignore_ext_pair!(
    seen_advancements_opened_tab_unknown_ignored_smolmc,
    seen_advancements_opened_tab_unknown_ignored_stock,
    scenario_seen_opened_tab_unknown
);
sb_ignore_ext_pair!(
    debug_subscription_empty_set_ignored_smolmc,
    debug_subscription_empty_set_ignored_stock,
    scenario_debug_sub_empty
);
sb_ignore_ext_pair!(
    spectator_action_absent_non_spectator_ignored_smolmc,
    spectator_action_absent_non_spectator_ignored_stock,
    scenario_spectator_action_absent_non_spectator
);
sb_ignore_ext_pair!(
    spectator_action_absent_spectator_ignored_smolmc,
    spectator_action_absent_spectator_ignored_stock,
    scenario_spectator_action_absent_spectator
);
sb_ignore_ext_pair!(
    teleport_to_entity_non_spectator_ignored_smolmc,
    teleport_to_entity_non_spectator_ignored_stock,
    scenario_teleport_to_entity_non_spectator
);
sb_ignore_ext_pair!(
    container_button_click_wrong_container_id_ignored_smolmc,
    container_button_click_wrong_container_id_ignored_stock,
    scenario_container_button_wrong_id
);
sb_ignore_ext_pair!(
    container_button_click_inventory_menu_id_ignored_smolmc,
    container_button_click_inventory_menu_id_ignored_stock,
    scenario_container_button_inventory_menu_id
);
sb_ignore_ext_pair!(
    rename_item_anvil_gate_closed_ignored_smolmc,
    rename_item_anvil_gate_closed_ignored_stock,
    scenario_rename_item_menu_closed
);
sb_ignore_ext_pair!(
    select_trade_merchant_gate_closed_ignored_smolmc,
    select_trade_merchant_gate_closed_ignored_stock,
    scenario_select_trade_menu_closed
);
sb_ignore_ext_pair!(
    resource_pack_declined_not_required_ignored_smolmc,
    resource_pack_declined_not_required_ignored_stock,
    scenario_resource_pack_declined
);
sb_ignore_ext_pair!(
    block_entity_tag_query_non_op_ignored_smolmc,
    block_entity_tag_query_non_op_ignored_stock,
    scenario_block_tag_query_non_op
);
sb_ignore_ext_pair!(
    entity_tag_query_non_op_ignored_smolmc,
    entity_tag_query_non_op_ignored_stock,
    scenario_entity_tag_query_non_op
);
sb_ignore_ext_pair!(
    paddle_boat_not_in_boat_ignored_smolmc,
    paddle_boat_not_in_boat_ignored_stock,
    scenario_paddle_boat_on_foot
);
