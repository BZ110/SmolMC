//! Serverbound IGNORE-PATH contracts: `set_beacon` 0x35 and
//! `container_slot_state_changed` 0x14 (residual item R1 from
//! `.agent-state/SCOUT_PROTOCOL_RESIDUAL.md`). **Awaiting validation** —
//! authored from `unz/` only (MC 26.3, protocol 777). EXPAND mode: test-only,
//! production untouched.
//!
//! CLASS CONTRACT: vanilla gates these handlers on menu/spectator state and
//! silently keeps the connection when the gate fails; SmolMC has no arm for
//! either id in ANY of its three SB layers (lib.rs pre-dispatch match
//! `lib.rs:3604-3835`; `protocol-777/src/pvp.rs:104+` `decode`;
//! `protocol-777/src/play.rs:77,243` `decode` fallback
//! `ProtocolError::UnexpectedPacket`), so both ids reach
//! `lib.rs:3876-3898`: `Err(_) => None` reason (NO disconnect packet for this
//! class) then `malformed(error)` → CONNECTION CLOSED (hypothesis (b)
//! resolved: silent close, no reason packet). Every test below therefore
//! asserts the VANILLA contract on both backends and is expected RED on
//! SmolMC as a defect report (MISSING class), GREEN on stock.
//!
//! Source map (re-verified line-by-line while authoring):
//!
//! - `set_beacon` 0x35 wire:
//!   `network/protocol/game/ServerboundSetBeaconPacket.java:12-14` record
//!   `(Optional<Holder<MobEffect>> primary, Optional<Holder<MobEffect>>
//!   secondary)`; `STREAM_CODEC = StreamCodec.composite(MobEffect.STREAM_CODEC
//!   .apply(ByteBufCodecs::optional), ...)` — per effect ONE boolean flag then,
//!   when present, a VarInt registry id: `network/codec/ByteBufCodecs.java:441-456`
//!   `optional` (`readBoolean` gate), `:693-709` `registry` codec
//!   (`VarInt.read` then `IdMap.byIdOrThrow` — an out-of-range id THROWS during
//!   body decode), `world/effect/MobEffect.java:43`
//!   `STREAM_CODEC = ByteBufCodecs.holderRegistry(Registries.MOB_EFFECT)`.
//!   Registry order: `generated/ids.rs` `MOB_EFFECTS[0] = "speed"` (datagen
//!   report of the same build), so id 0 = speed.
//! - `set_beacon` handler:
//!   `server/network/ServerGamePacketListenerImpl.java:841-858`
//!   `handleSetBeaconPacket`: `ensureRunningOnSameThread`; the WHOLE body is
//!   gated on `player.containerMenu instanceof BeaconMenu` — with any other
//!   menu (freshly joined players have `InventoryMenu`,
//!   `world/entity/player/Player.java:186` → `InventoryMenu.java:44-45`
//!   containerId 0) it is a SILENT no-op: no packet, no kick, connection kept.
//!   With a BeaconMenu open: `BeaconMenu.java:155-173` `updateEffects` —
//!   `paymentSlot.hasItem()` false (no iron/gold/emerald payment) returns
//!   false; else `BeaconBlockEntity.java:262-271` `validateEffects` (secondary
//!   needs levels >= 4; effects must be in `BEACON_EFFECTS` with required
//!   level <= pyramid levels). Any false → `handler :852-856`
//!   `disconnect(Component.translatable("multiplayer.disconnect.generic"))` —
//!   the ONE row in this class that disconnects with a purpose-built reason.
//! - `container_slot_state_changed` 0x14 wire:
//!   `network/protocol/game/ServerboundContainerSlotStateChangedPacket.java:8-20`:
//!   WIRE-ORDER TRAP — `readVarInt()` slotId FIRST, then `readContainerId()`,
//!   then `readBoolean()`; `network/FriendlyByteBuf.java:584-597`
//!   `readContainerId`/`writeContainerId` are plain `VarInt` (hypothesis (a)
//!   resolved: varInt width, same as slotId).
//! - `container_slot_state_changed` handler:
//!   `ServerGamePacketListenerImpl.java:1191-1209`
//!   `handleContainerSlotStateChanged`: gated on
//!   `!player.isSpectator() && packet.containerId() ==
//!   player.containerMenu.containerId`, then `instanceof CrafterMenu` and the
//!   container being a `CrafterBlockEntity` → `setSlotState(slotId, newState)`.
//!   Every other case (spectator, id mismatch, non-crafter menu) is a silent
//!   no-op. The old scout memo's "furnace lit-slot" hypothesis is FALSIFIED —
//!   26.3 is CRAFTER-ONLY; dropped here.
//! - Registration: `network/protocol/game/GamePacketTypes.java:153`
//!   `SERVERBOUND_CONTAINER_SLOT_STATE_CHANGED =
//!   createServerbound("container_slot_state_changed")` (0x14) and `:180`
//!   `SERVERBOUND_SET_BEACON = createServerbound("set_beacon")` (0x35), wired
//!   in `GameProtocols.java:65`.
//! - Decode faults (vanilla side): `network/codec/IdDispatchCodec.java:26-43`
//!   wraps any body-decode exception in
//!   `DecoderException("Failed to decode packet '<type>'")`;
//!   `network/Connection.java:110-122` `exceptionCaught` (first fault while
//!   sending == CLIENTBOUND) sends `ClientboundDisconnectPacket(
//!   disconnect.genericReason["Internal Exception: " + cause])` then closes —
//!   the exact rendering pattern already proven for 0x05 by
//!   `protocol/packet_gamemode.rs` (truncated + trailing rows).
//!
//! Existing coverage (dedup, read-only): suite-wide grep found NO existing
//! 0x35/0x14 rows. `world/edge_session_misc.rs:133-149` already covers the
//! SB `bundle_item_selected` 0x03 wire bounds cross-area (recorded, not
//! re-sliced); `protocol/packet_gamemode.rs` covers 0x05 decode faults — my
//! truncated/fault rows use DIFFERENT ids (different reason strings), not
//! duplicates.
//!
//! Hypothesis (d) — whether the class extends to other registered-but-unhandled
//! SB ids: NOT enumerated here. The three-layer split (lib.rs pre-match,
//! pvp::decode arena actions, play::decode) means "unhandled" requires a full
//! diff across all three plus the arena menu path; the scout itself bounded
//! this out of scope. Verified only: 0x14/0x35 appear in NONE of the three
//! layers. Declared out of scope for this slice.
//!
//! Uncovered branches (declared, not asserted): the positive BeaconMenu effect
//! paths (SmolMC has no BeaconBlockEntity/Menu — beacon is catalog-block-only
//! `families_catalog.rs:480` + recipe — so the menu-open effect-apply and
//! `validateEffects` level arithmetic are not authorable against SmolMC; the
//! stock-side menu-open row here uses the no-payment `updateEffects` false
//! branch, the only menu-open row reachable without a payment fixture);
//! `CrafterBlockEntity.setSlotState` positive path (SmolMC crafters exist,
//! `crafting/menus.rs:194,310`, but no slot-state support — the close under
//! test IS the divergence); negative/huge VarInt slotId rows (vanilla accepts
//! any int, no observable difference from the id-mismatch rows);
//! keepalive-timeout interactions (real-time mask, residual R6).
//!
//! Status: every test is NEWLY AUTHORED and AWAITING INDEPENDENT VALIDATION.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Wr;
use crate::vanilla_likeness::harness::packets::{Cb, out};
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

/// `ServerboundSetBeaconPacket` with both effects ABSENT: one `false` flag per
/// effect (`ByteBufCodecs.java:441-456` `optional` = boolean gate, no id bytes
/// when absent).
fn sb_beacon_absent() -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::SET_BEACON);
    w.bool(false).bool(false);
    w.0
}

/// `ServerboundSetBeaconPacket` with both effects PRESENT at registry id `id`:
/// `true` + VarInt id per effect (`ByteBufCodecs.java:443-446,693-709`;
/// `MobEffect.java:43` holder registry).
fn sb_beacon_effects(id: i32) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::SET_BEACON);
    w.bool(true).varint(id).bool(true).varint(id);
    w.0
}

/// `ServerboundSetBeaconPacket` with a raw body (for fault rows: truncated
/// frames and out-of-range effect ids).
fn sb_beacon_raw(body: &[u8]) -> Vec<u8> {
    let mut v = vec![vanilla::play_sb::SET_BEACON as u8];
    v.extend_from_slice(body);
    v
}

/// `ServerboundContainerSlotStateChangedPacket` wire order: slotId VarInt,
/// containerId VarInt, newState boolean — slotId FIRST
/// (`ServerboundContainerSlotStateChangedPacket.java:12-14`,
/// `FriendlyByteBuf.java:584-597` readContainerId = VarInt).
fn sb_slot_state(slot: i32, container: i32, state: bool) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::CONTAINER_SLOT_STATE_CHANGED);
    w.varint(slot).varint(container).bool(state);
    w.0
}

/// Raw 0x14 frame bytes for the truncated-body fault row.
fn sb_slot_state_raw(body: &[u8]) -> Vec<u8> {
    let mut v = vec![vanilla::play_sb::CONTAINER_SLOT_STATE_CHANGED as u8];
    v.extend_from_slice(body);
    v
}

/// Vanilla ignore-path contract on BOTH backends: the packet is a silent
/// no-op (menu/spectator gate fails), the connection stays healthy across the
/// stepped window, then a truncated-body fault on the SAME id proves the
/// server was still alive and decoding that id — exact `Failed to decode
/// packet` reason (`IdDispatchCodec.java:33-40`, `Connection.java:110-122`).
/// SmolMC closes on the ignored packet itself → the first assertion is the
/// defect report (MISSING: no arm → `play::decode` `UnexpectedPacket` →
/// `lib.rs:3876-3898` silent close, no reason packet).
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
    // Liveness + id-still-decoded proof: the truncated frame below must fail
    // with THIS packet's decoder reason, proving the earlier ignored frame
    // did not close or desynchronize the connection.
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

// ---- set_beacon 0x35 rows ---------------------------------------------------

/// VANILLA: `ServerGamePacketListenerImpl.handleSetBeaconPacket:841-858` —
///   whole handler gated on `containerMenu instanceof BeaconMenu`; a joined
///   player's menu is `InventoryMenu` (`Player.java:186`,
///   `InventoryMenu.java:44-45` id 0) → silent no-op, connection kept.
/// PATH: SB 0x35 body `[false, false]` (both effects absent,
///   `ByteBufCodecs.java:441-456`) → menu gate fails → nothing sent.
/// EXPECT: healthy after a stepped window, no menu opened, and a truncated
///   0x35 frame afterwards still decodes with the exact
///   `Failed to decode packet 'serverbound/minecraft:set_beacon'` reason
///   (proves the ignore was not a close).
/// WHY: the menu gate precedes every side effect; the fault reason text comes
///   from `IdDispatchCodec.java:33-40` + `Connection.java:122` rendering.
/// DETECTS: SmolMC closing (no arm — the defect under report), a disconnect
///   packet for an ignored frame, or a truncated 0x35 frame being accepted.
/// LIMITS: join fixture only; the stock positive menu-open slice lives in
///   `set_beacon_menu_open_without_payment_disconnects_generic_stock`.
async fn scenario_set_beacon_menu_closed_absent_effects(b: &Backend) {
    let c = b.join("SbIgnoreBeaconA").await;
    b.freeze().await;
    c.send(sb_beacon_absent());
    b.quiet().await;
    assert_ignored_then_fault_reason(b, &c, sb_beacon_raw(&[]), "set_beacon").await;
}

/// VANILLA: same menu gate (`:841-858`) — the effect PAYLOAD does not change
///   it: `[true, 0, true, 0]` (speed = registry id 0, `generated/ids.rs`
///   `MOB_EFFECTS[0]`, `MobEffect.java:43`) decodes fine and is dropped
///   because no BeaconMenu is open.
/// PATH: SB 0x35 valid-effect body → menu gate fails → nothing sent.
/// EXPECT: healthy + truncated-0x35 fault reason (as the absent row).
/// WHY: `optional` decode reads the flag then the VarInt id
///   (`ByteBufCodecs.java:443-446`); id 0 is in range so no throw — the gate,
///   not the codec, is the branch under test.
/// DETECTS: a payload-dependent handler difference, an out-of-range speed id,
///   or a SmolMC partial arm that accepts valid effects but closes otherwise.
/// LIMITS: speed stands in for any beacon-eligible effect; level arithmetic
///   (`BeaconBlockEntity.java:262-271`) needs a menu + payment and is out of
///   SmolMC scope (no BeaconMenu).
async fn scenario_set_beacon_menu_closed_valid_effects(b: &Backend) {
    let c = b.join("SbIgnoreBeaconV").await;
    b.freeze().await;
    let speed = vanilla::mob_effect("speed");
    assert_eq!(speed, 0, "MOB_EFFECTS datagen order: speed must be id 0");
    c.send(sb_beacon_effects(speed));
    b.quiet().await;
    assert_ignored_then_fault_reason(b, &c, sb_beacon_raw(&[]), "set_beacon").await;
}

/// VANILLA: an out-of-range MobEffect registry id throws INSIDE body decode:
///   `ByteBufCodecs.java:693-709` `registry` → `IdMap.byIdOrThrow(id)` →
///   `IllegalArgumentException`, wrapped by `IdDispatchCodec.java:33-40` into
///   `DecoderException("Failed to decode packet 'serverbound/minecraft:
///   set_beacon'")`, rendered by `Connection.java:110-122` as
///   `disconnect.genericReason["Internal Exception: ..."]` + close. This is
///   the decode-level "invalid beacon effect" row (distinct from the
///   handler-level disconnect row, which needs an open BeaconMenu).
/// PATH: SB 0x35 body `[true, VarInt 9999]` → decode throw → Disconnect +
///   close with the exact reason.
/// EXPECT: exactly one Disconnect with the exact reason above, connection
///   closed.
/// WHY: 9999 >= MOB_EFFECTS length (40 entries, `generated/ids.rs`) —
///   `byIdOrThrow` cannot resolve it; the handler never runs.
/// DETECTS: clamping/ignoring invalid effect ids, a SmolMC arm that closes
///   WITHOUT the reason packet (the class defect), or a missing decoder throw.
/// LIMITS: the handler-level `multiplayer.disconnect.generic` row needs an
///   open BeaconMenu — stock-only row below; SmolMC has no BeaconMenu.
async fn scenario_set_beacon_invalid_effect_id_fails_decode(b: &Backend) {
    let c = b.join("SbIgnoreBeaconI").await;
    b.freeze().await;
    let m = c.mark();
    c.send(sb_beacon_raw(&[0x01, 0x8F, 0x4E])); // true, VarInt 9999
    b.until(&c, 10, "disconnect after invalid effect id", |st| {
        st.closed.is_some()
    })
    .await;
    let ev = c.events_since(m);
    assert_eq!(
        disconnects(&ev),
        [format!(
            "disconnect.genericReason[Internal Exception: io.netty.handler.codec.\
             DecoderException: Failed to decode packet 'serverbound/minecraft:set_beacon']"
        )],
        "invalid-effect disconnect reasons:\n{}",
        fmt_events(&ev)
    );
    assert!(c.st().closed.is_some(), "connection must close");
}

/// STOCK-ONLY (no SmolMC positive slice exists: beacon is catalog-block-only
/// `families_catalog.rs:480` + recipe, no BeaconBlockEntity/Menu, so the
/// menu-open branch is unreachable on SmolMC and the negative rows above
/// already cover its transport behavior as a defect report).
///
/// VANILLA: with a BeaconMenu open and an EMPTY payment slot,
///   `BeaconMenu.updateEffects:155-173` returns false at
///   `paymentSlot.hasItem()` BEFORE any effect validation →
///   `ServerGamePacketListenerImpl.java:852-856`
///   `disconnect(Component.translatable("multiplayer.disconnect.generic"))` —
///   the one row in this class that disconnects with a purpose-built reason.
/// PATH: join → tp (0.5, 64, 0.5) → setblock beacon (1, 64, 0) →
///   `ServerboundUseItemOnPacket` (0x42, face UP, seq 1) →
///   `BeaconBlock.useWithoutItem:41-54` → `player.openMenu(beacon)` →
///   window open (positive precondition: `st.window` set) → SB 0x35
///   `[false, false]` → updateEffects false → Disconnect + close.
/// EXPECT: exactly one Disconnect `multiplayer.disconnect.generic` and a
///   closed connection.
/// WHY: `handleUseItemOn:1555+` range checks pass (1 block away, spawn
///   protection 0 in the reference profile); the no-payment branch of
///   `updateEffects` is deterministic without a payment fixture.
/// DETECTS: a vanilla handler that stops disconnecting, a different reason,
///   or a beacon menu that opens without a BeaconBlockEntity.
/// LIMITS: stock reference profile (`smolmc-flat`, spawn-protection 0); the
///   valid-effect disconnect rows (validateEffects level arithmetic) need a
///   payment fixture and a pyramid — declared uncovered.
async fn scenario_set_beacon_menu_open_without_payment_stock_only() {
    let b = Backend::stock("smolmc-flat").await;
    let c = b.join("SbBeaconMenu").await;
    let Backend::Stock(s) = &b else {
        unreachable!("stock backend")
    };
    s.freeze().await;
    // Precondition: known player position (console tp + client ack).
    s.tp("SbBeaconMenu", [0.5, 64.0, 0.5], None).await;
    s.quiet().await;
    c.send_all(vec![
        out::move_pos([0.5, 64.0, 0.5], true),
        out::client_tick_end(),
    ]);
    s.quiet().await;
    s.setblock([1, 64, 0], "minecraft:beacon").await;
    s.quiet().await;
    // Positive precondition: the beacon menu actually opens.
    c.send(out::use_item_on(
        0,
        [1, 64, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    b.until(&c, 10, "beacon menu opens", |st| st.window.is_some())
        .await;
    let window = {
        let st = c.st();
        st.window
    };
    assert!(
        window.is_some(),
        "beacon menu must be open before set_beacon: {window:?}"
    );
    // Action under test: set_beacon with an empty payment slot.
    let m = c.mark();
    c.send(sb_beacon_absent());
    b.until(
        &c,
        10,
        "generic disconnect after set_beacon on open beacon menu",
        |st| st.closed.is_some(),
    )
    .await;
    let ev = c.events_since(m);
    assert_eq!(
        disconnects(&ev),
        ["multiplayer.disconnect.generic".to_string()],
        "open-menu set_beacon must disconnect generically:\n{}",
        fmt_events(&ev)
    );
    assert!(c.st().closed.is_some(), "connection must close");
}

// ---- container_slot_state_changed 0x14 rows ---------------------------------

/// VANILLA: `ServerGamePacketListenerImpl.handleContainerSlotStateChanged:
///   1191-1209` — `packet.containerId() == player.containerMenu.containerId`
///   fails for a never-opened id (999): silent no-op, connection kept.
/// PATH: SB 0x14 body `[varint 0 (slotId), varint 999 (containerId), true]`
///   (slotId FIRST, `ServerboundContainerSlotStateChangedPacket.java:12-14`).
/// EXPECT: healthy + truncated-0x14 fault proves liveness with the exact
///   `Failed to decode packet
///   'serverbound/minecraft:container_slot_state_changed'` reason.
/// WHY: the id-equality gate precedes the CrafterMenu instanceof.
/// DETECTS: SmolMC closing (no arm — the defect under report), a
///   close/desync for unknown ids on stock, or a wire-order swap (a swapped
///   order would still mismatch here; the truncated-fault liveness proof
///   carries the id-decode contract).
/// LIMITS: join fixture only.
async fn scenario_slot_state_wrong_container_id(b: &Backend) {
    let c = b.join("SbIgnoreSlotW").await;
    b.freeze().await;
    c.send(sb_slot_state(0, 999, true));
    b.quiet().await;
    assert_ignored_then_fault_reason(
        b,
        &c,
        sb_slot_state_raw(&[]),
        "container_slot_state_changed",
    )
    .await;
}

/// VANILLA: `containerId == 0` MATCHES the player's own `InventoryMenu`
///   (`InventoryMenu.java:19` `CONTAINER_ID = 0`; created at
///   `Player.java:186`, `AbstractContainerMenu.java:73-82` stores it) so the
///   id gate PASSES, then `instanceof CrafterMenu` fails → silent no-op. This
///   row isolates the second gate from the first.
/// PATH: SB 0x14 body `[0, 0, true]` → id gate passes → crafter gate fails.
/// EXPECT: healthy + truncated-0x14 fault reason.
/// WHY: 26.3 is CRAFTER-ONLY (`:1200-1207`); the falsified "furnace lit-slot"
///   hypothesis would have expected a furnace side effect here — none exists.
/// DETECTS: a furnace/other-menu slot-state handler, a SmolMC arm, or a stock
///   close when the id matches the inventory menu.
/// LIMITS: the positive CrafterMenu path needs an open crafter window with a
///   CrafterBlockEntity — SmolMC has crafters but no slot-state support (the
///   close under test IS the divergence); the stock positive crafter row is
///   declared uncovered.
async fn scenario_slot_state_inventory_menu_id(b: &Backend) {
    let c = b.join("SbIgnoreSlotI").await;
    b.freeze().await;
    c.send(sb_slot_state(0, 0, true));
    b.quiet().await;
    assert_ignored_then_fault_reason(
        b,
        &c,
        sb_slot_state_raw(&[]),
        "container_slot_state_changed",
    )
    .await;
}

/// VANILLA: `handleContainerSlotStateChanged:1194` — `!this.player.isSpectator()`
///   is the FIRST gate: a spectator is dropped before the containerId compare.
/// PATH: game-mode fixture → spectator; SB 0x14 body `[0, 0, true]` (id
///   matches the inventory menu) → spectator gate fails → no-op.
/// EXPECT: healthy + truncated-0x14 fault reason.
/// WHY: gate order spectator → containerId → CrafterMenu
///   (`ServerGamePacketListenerImpl.java:1194-1207`).
/// DETECTS: a slot-state handler that ignores game mode, or a SmolMC partial
///   support that closes only for non-spectators.
/// LIMITS: the game-mode switch is a precondition fixture; on stock the
///   console `gamemode spectator` message precedes the mark.
async fn scenario_slot_state_spectator(b: &Backend) {
    let c = b.join("SbIgnoreSlotS").await;
    match b {
        Backend::SmolMc(s) => s.fixture_game_mode(&c, 3).await,
        Backend::Stock(s) => {
            s.gamemode("spectator", "SbIgnoreSlotS").await;
            s.quiet().await;
        }
    }
    b.freeze().await;
    c.send(sb_slot_state(0, 0, true));
    b.quiet().await;
    assert_ignored_then_fault_reason(
        b,
        &c,
        sb_slot_state_raw(&[]),
        "container_slot_state_changed",
    )
    .await;
}

/// VANILLA: a truncated 0x14 frame (id byte only) fails the FIRST body read
///   (`readVarInt` on an empty buffer,
///   `ServerboundContainerSlotStateChangedPacket.java:13`) → wrapped by
///   `IdDispatchCodec.java:33-40` → `Connection.java:110-122`
///   `disconnect.genericReason["Internal Exception: ...DecoderException:
///   Failed to decode packet 'serverbound/minecraft:
///   container_slot_state_changed'"]` + close.
/// PATH: SB frame `[0x14]` (no body) → decode fault → Disconnect + close with
///   the exact reason.
/// EXPECT: exactly one Disconnect with the exact reason; connection closed.
/// WHY: the fault precedes the handler; permission/game-mode irrelevant.
/// DETECTS: accepting a truncated 0x14 frame, a SmolMC close WITHOUT the
///   reason packet (the class defect), or a wrong packet name in the reason.
/// LIMITS: mirrors the 0x05 truncated row in `packet_gamemode.rs` for a
///   DIFFERENT id — not a duplicate (distinct reason string).
async fn scenario_slot_state_truncated_body(b: &Backend) {
    let c = b.join("SbIgnoreSlotT").await;
    b.freeze().await;
    let m = c.mark();
    c.send(sb_slot_state_raw(&[]));
    b.until(&c, 10, "disconnect after truncated slot_state", |st| {
        st.closed.is_some()
    })
    .await;
    let ev = c.events_since(m);
    assert_eq!(
        disconnects(&ev),
        [format!(
            "disconnect.genericReason[Internal Exception: io.netty.handler.codec.\
             DecoderException: Failed to decode packet 'serverbound/minecraft:\
             container_slot_state_changed']"
        )],
        "truncated slot_state disconnect reasons:\n{}",
        fmt_events(&ev)
    );
    assert!(c.st().closed.is_some(), "connection must close");
}

// ---- registration ------------------------------------------------------------
//
// Paired `smolmc` (normal suite) and `stock` (`#[ignore]`, live vanilla 26.3)
// tests from one shared scenario body, mirroring `protocol/packet_gamemode.rs
// ::gm_scenario`. The class contract diverges (SmolMC silent-closes, vanilla
// ignores), so the smolmc twins are expected RED defect reports.

macro_rules! sb_ignore_pair {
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

sb_ignore_pair!(
    set_beacon_menu_closed_absent_effects_smolmc,
    set_beacon_menu_closed_absent_effects_stock,
    scenario_set_beacon_menu_closed_absent_effects
);
sb_ignore_pair!(
    set_beacon_menu_closed_valid_effects_smolmc,
    set_beacon_menu_closed_valid_effects_stock,
    scenario_set_beacon_menu_closed_valid_effects
);
sb_ignore_pair!(
    set_beacon_invalid_effect_id_fails_decode_smolmc,
    set_beacon_invalid_effect_id_fails_decode_stock,
    scenario_set_beacon_invalid_effect_id_fails_decode
);
sb_ignore_pair!(
    slot_state_wrong_container_id_smolmc,
    slot_state_wrong_container_id_stock,
    scenario_slot_state_wrong_container_id
);
sb_ignore_pair!(
    slot_state_inventory_menu_id_smolmc,
    slot_state_inventory_menu_id_stock,
    scenario_slot_state_inventory_menu_id
);
sb_ignore_pair!(
    slot_state_spectator_smolmc,
    slot_state_spectator_stock,
    scenario_slot_state_spectator
);
sb_ignore_pair!(
    slot_state_truncated_body_smolmc,
    slot_state_truncated_body_stock,
    scenario_slot_state_truncated_body
);

#[tokio::test]
#[ignore = "needs the stock 26.3 reference server; SmolMC has no BeaconMenu (catalog-block-only)"]
async fn set_beacon_menu_open_without_payment_disconnects_generic_stock() {
    scenario_set_beacon_menu_open_without_payment_stock_only().await;
}
