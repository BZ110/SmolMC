//! D6 — NON-ARENA action-packet bare-close rows (SB ids 0x12, 0x1a, 0x22,
//! 0x42, 0x43). **Awaiting validation** — authored from `unz/` only (MC
//! 26.3, protocol 777). EXPAND mode: test-only, production untouched; the
//! ONE shared-harness addition is the authorized opt-in
//! `harness::Server::start_nonarena()` (additive; every existing start path
//! unchanged — see `harness/mod.rs` design statement).
//!
//! PRE-RUN CLASSIFICATION (source-derived before execution): EXPECTED —
//! SmolMC: 5 reds, all at the liveness assertion ("must NOT close"). On a
//! NON-ARENA server the arena gate (`crates/sessions/src/lib.rs:4224`) is
//! skipped, the five ids have no `play::decode` arm
//! (`protocol-777/src/play.rs:243` `_ => Err(UnexpectedPacket)`), and
//! `UnexpectedPacket` maps to `reason = None` → `malformed` (`lib.rs:4282-
//! 4290`, `lib.rs:83`) → BARE close with NO Disconnect packet. Stock: 5
//! green witnesses (vanilla handles all five unconditionally — no mode gate
//! exists in vanilla; the divergence is SmolMC-config-dependent).
//!
//! Vanilla contract (re-verified cite-by-cite while authoring; all five are
//! `@Override` handlers on the single per-connection
//! `ServerGamePacketListenerImpl` — `server/network/ServerGamePacketListenerImpl.java`):
//! - 0x12 `handleContainerClick:2247-2250`: `resetLastActionTime()` then
//!   `containerMenu.containerId == packet.containerId()` gate (:2250); a
//!   MISMATCH takes the ELSE branch (:2282-2284) →
//!   `containerMenu.sendAllDataToRemote()`
//!   (`world/inventory/AbstractContainerMenu.java:180-206`) →
//!   `synchronizer.sendInitialData(...)` (:202-204) — a FULL CONTAINER
//!   RESYNC is sent and the connection is kept; NOT silent. The synchronizer
//!   is NON-NULL at join: `server/players/PlayerList.java:204` →
//!   `ServerPlayer.initInventoryMenu:638-640` → `initMenu:633-636` installs
//!   the constructor-built `containerSynchronizer` (`ServerPlayer.java:312`).
//!   The default menu is
//!   `InventoryMenu` with `CONTAINER_ID = 0`
//!   (`world/inventory/InventoryMenu.java:19,45`; `world/entity/player/
//!   Player.java:186-187`); opened menus take `containerCounter` ids
//!   (`server/level/ServerPlayer.java:1517` `% 100 + 1` → 1..=100), so
//!   window 999 can never match a fresh session.
//! - 0x1a `handleInteract:2126-2133`: `hasClientLoaded()` gate;
//!   `level.getEntityOrPart(entityId)`; `resetLastActionTime()` +
//!   `setShiftKeyDown(...)`; a NULL target skips the whole interaction block
//!   → SILENT (no send site).
//! - 0x22 `handleMoveVehicle:458-468`: invalid values → disconnect
//!   `multiplayer.disconnect.invalid_vehicle_movement` (:463-464); else if
//!   `!updateAwaitingTeleport() && hasClientLoaded()` →
//!   `getRootVehicle()`; BOTH inner branches require `vehicle != this.player`
//!   (:468, :542) → a not-riding player is SILENT (no send site).
//! - 0x42 `handleUseItemOn:1555-1631`: `hasClientLoaded()`;
//!   `ackBlockChangesUpTo(sequence)`; `itemStack.isItemEnabled` — an EMPTY
//!   stack passes (`world/item/ItemStack.java:317-319` `isEmpty() || ...`);
//!   `isWithinBlockInteractionRange(pos, 1.0)`
//!   (`world/entity/player/Player.java:1994-1998`:
//!   `distanceToSqr(eyePos, blockAABB) < (BLOCK_INTERACTION_RANGE + 1.0)^2`)
//!   — the block under the player's feet is ~1.62 away ✓; cursor within
//!   1.0000001 of the block center ✓; then UNCONDITIONALLY within the
//!   build-limit branch: `send(ClientboundBlockUpdatePacket(level, pos))`
//!   AND `send(ClientboundBlockUpdatePacket(level, pos.relative(direction)))`
//!   — two CB 0x08 BlockUpdates, consecutive, sender-only (the spawn-
//!   protection / mayInteract chain only adds a chat message BEFORE them).
//! - 0x43 `handleUseItem:1634-1644`: `hasClientLoaded()`;
//!   `ackBlockChangesUpTo(sequence)`; `resetLastActionTime()` unconditional
//!   (no wire); `!itemStack.isEmpty() && isItemEnabled` → an EMPTY hand is
//!   SILENT (no send site).
//!
//! Wire layouts (each traced from the vanilla packet classes, NOT from
//! SmolMC): `ServerboundContainerClickPacket` (CONTAINER_ID VarInt —
//! `network/FriendlyByteBuf.java:584-586`, VAR_INT stateId, SHORT slotNum,
//! BYTE buttonNum, `ContainerInput` idMapper VarInt 0..6 —
//! `world/inventory/ContainerInput.java:11` (values), `:14` (idMapper),
//! map<SHORT, HashedStack> ≤128,
//! HashedStack = optional → single FALSE byte when empty —
//! `network/HashedStack.java:21-33` + `network/codec/ByteBufCodecs.java:441-
//! 452`); `ServerboundInteractPacket` (VAR_INT entityId, InteractionHand,
//! `Vec3.LP_STREAM_CODEC` — `network/LpVec3.java:27-41` zero = single 0x00,
//! BOOL); `ServerboundMoveVehiclePacket` (`core/PositionAndRotation.java:11`
//! = 3×DOUBLE + 2×FLOAT, + BOOL onGround); `ServerboundUseItemOnPacket`
//! (`world/phys/BlockHitResult.java:10-30` = packed-long BlockPos +
//! Direction VarInt (3D data value — `core/Direction.java:34,38-39`,
//! DOWN=0/UP=1) + 3×FLOAT cursor + 2×BOOL, + VAR_INT sequence);
//! `ServerboundUseItemPacket` (InteractionHand, VAR_INT sequence, 2×FLOAT).
//! Ids cross-checked through the registration chain
//! (`network/protocol/game/GameProtocols.java:65` SERVERBOUND_TEMPLATE
//! positionally) against `generated/ids.rs` play_sb: CONTAINER_CLICK 0x12,
//! INTERACT 0x1a, MOVE_VEHICLE 0x22, USE_ITEM_ON 0x42, USE_ITEM 0x43.
//!
//! SmolMC trace (read-only; classifies the reds BEFORE running):
//! - `lib.rs:2582` `arena = config.enabled || self.imported.is_some()`;
//!   `start_nonarena` sets `imported = None` + `Config { enabled: false }`
//!   → arena FALSE (shipped-default shape: `crates/server/src/main.rs:563-
//!   574,584`).
//! - Act-only list `lib.rs:4218-4221`: {0x01, 0x11, 0x12, 0x1a, 0x27, 0x29,
//!   0x2a, 0x2e, 0x36, 0x3e, 0x3f, 0x42, 0x43} → `link.act(now)` — runs in
//!   NON-arena too. **ASYMMETRY (LIMITS): 0x22 is NOT in this list** → in
//!   non-arena, 0x22 gets no act update either.
//! - Arena gate `lib.rs:4224` skipped → `play::decode` has NO arm for any of
//!   the five (arms: play.rs:77-247 enumeration; `_ => Err(UnexpectedPacket)`
//!   at play.rs:243) → `lib.rs:4282-4290`: only `InvalidMovement`/
//!   `IllegalChatCharacters` send a Disconnect packet; `UnexpectedPacket` →
//!   `reason = None` → `Err(malformed)` → BARE close, no Disconnect packet
//!   (same no-reason class as PLY-01/CFG-03/SBI-01).
//!
//! H1 reachability (scout verdict PROVEN, re-verified here from source):
//! the shipped default path (binary without `--import-world`/`--generate`)
//! reaches non-arena play; NO harness preset reached it before this slice
//! (all arena via imported base; `spec.pvp` only drives `gameplay.enabled`
//! inside an imported-terrain arena — e.g. `combat/validation.rs:244-247`
//! `Spec { pvp: false, ..survival() }` is still ARENA). Hence the authorized
//! additive `Server::start_nonarena`.
//!
//! Dedup (read-only inventory): arena-side coverage exists for all five ids
//! — 0x22: `entities/edge_ride_support.rs:676` builder + `edge_ride_*`
//! riding tests, `combat/pvp_kinetic_motion.rs:80` builder; 0x12:
//! `protocol/packet_cursor.rs` + `items/*` (open-menu doClick contracts);
//! 0x42/0x43: `combat/pvp_crossbow.rs:369`, `combat/validation.rs:244-247`,
//! `combat/edge_proj_throwables.rs:263` (scout cite said `entities/`; the
//! file is `combat/`), `items/*`, `blocks/*`; 0x1a: `entities/*` interact
//! tests. ALL of it runs arena-mode (`Spec::survival()` → imported base →
//! arena gate ON). This slice's increment = the NON-ARENA transport class:
//! bare close vs unconditional handling. Nothing re-sliced here.
//!
//! Uncovered branches (declared, not asserted):
//! - Per-handler POSITIVE effects on the TRULY-silent branches (0x1a null
//!   target, 0x22 not-riding, 0x43 empty hand) do not exist in vanilla (no
//!   send site on those paths — source-verified above); liveness (connection
//!   kept) IS the honest observation, the SBI-02 precedent. The 0x12 mismatch
//!   branch is NOT silent — it emits the full container resync (see the
//!   handler trace above); the resync's packet-level assertion is RECORDED,
//!   not asserted here (this slice's scope is the transport class; the
//!   resync content contract is `packet_cursor.rs`/items territory).
//!   Positive per-item use effects need a non-empty hand = arena-side item
//!   territory (crossbow etc.), recorded not duplicated.
//! - 0x22 invalid-values disconnect (:463-464): a DIFFERENT action (invalid
//!   body); arena-side indirect coverage recorded (`edge_ride_support.rs:
//!   676` family); not re-sliced.
//! - 0x12 window-MATCH rows (doClick item movement): `packet_cursor.rs`
//!   territory; not re-sliced.
//! - Direction VarInt out-of-range: vanilla WRAPS (`core/Direction.java:38`
//!   `OutOfBoundsStrategy.WRAP`) vs SmolMC `bounded(.., 5)` rejects
//!   (`pvp.rs:243` InvalidLength) — a divergence OUTSIDE this slice's
//!   valid-body scope; recorded for the fault-class owner.
//! - BlockUpdate `state` values: world-content dependent; no same-build
//!   blockstate-id table in `unz/` for an independent expectation — only
//!   the exact pos pair + order + consecutiveness are asserted.
//! - Multi-recipient surface: none (all five sends are `connection.send`,
//!   single connection, by construction).
//! - Non-arena join itself: a PRECONDITION proven by the harness join
//!   sequence completing (entity/position/chunks) before each action frame;
//!   a join failure would surface as a setup mask, not a transport row.
//!
//! Status: every test is NEWLY AUTHORED and AWAITING INDEPENDENT VALIDATION.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Wr;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Event, Server, fmt_events};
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

/// Clientbound `BlockUpdate` (CB 0x08) positions in arrival order.
fn block_update_positions(events: &[Event]) -> Vec<[i32; 3]> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::BlockUpdate { pos, .. } => Some(*pos),
            _ => None,
        })
        .collect()
}

/// Raw SB `move_vehicle` frame: `[VarInt 0x22][3 DOUBLE pos][FLOAT yRot]
/// [FLOAT xRot][BOOL onGround]` — LOCAL codec per AUTHORING §4 (no `out::`
/// encoder exists; the `entities/edge_ride_support.rs:676` builder is
/// `pub(super)`). Codec: `ServerboundMoveVehiclePacket.java:13-14`
/// `PositionAndRotation.STREAM_CODEC` (`core/PositionAndRotation.java:11` =
/// `Vec3.STREAM_CODEC` 3×readDouble + FLOAT yRot + FLOAT xRot —
/// `world/phys/Vec3.java:27-36`) + `ByteBufCodecs.BOOL`.
fn sb_move_vehicle(pos: [f64; 3], yaw: f32, pitch: f32, on_ground: bool) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::MOVE_VEHICLE);
    w.f64(pos[0])
        .f64(pos[1])
        .f64(pos[2])
        .f32(yaw)
        .f32(pitch)
        .bool(on_ground);
    w.finish()
}

/// Shared liveness assertion for the four kept-connection rows: after the
/// action frame and a bounded window the connection must be KEPT (vanilla
/// handler runs; 0x1a/0x22/0x43 no-op silently, while the 0x12 mismatch
/// additionally sends a full container resync — SGPLI:2282-2284 →
/// AbstractContainerMenu:180-206 → synchronizer.sendInitialData — which is
/// RECORDED, not asserted here), with no decode errors. The failure
/// message carries the observed close + any Disconnect reasons, so a SmolMC
/// red reports the bare-close defect precisely.
async fn assert_kept_after_action(
    b: &Backend,
    c: &crate::vanilla_likeness::harness::Client,
    mark: usize,
    what: &str,
) {
    b.tick(3).await;
    b.quiet().await;
    let (closed, errors) = {
        let st = c.st();
        (st.closed.clone(), st.decode_errors.clone())
    };
    let ev = c.events_since(mark);
    assert!(
        closed.is_none(),
        "VANILLA {what} runs unconditionally (no mode gate) and the \
         connection is KEPT after the frame (0x12: the id-mismatch ELSE \
         branch sends a full container resync, SGPLI:2282-2284; 0x1a/0x22/ \
         0x43 are silent no-ops). SmolMC non-arena skips the arena gate \
         (lib.rs:4224), hits the play::decode default (play.rs:243 \
         UnexpectedPacket → reason=None, lib.rs:4282-4290) and bare-closes \
         with NO Disconnect packet:\n\
         closed={closed:?} disconnects={:?}\n{}",
        disconnects(&ev),
        fmt_events(&ev)
    );
    assert!(errors.is_empty(), "{what} must decode cleanly: {errors:#?}");
    c.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleContainerClick:2247-2250` —
///   `resetLastActionTime()` then `containerMenu.containerId ==
///   packet.containerId()` gate (:2250); a MISMATCH takes the ELSE branch
///   (:2282-2284) → `containerMenu.sendAllDataToRemote()`
///   (`AbstractContainerMenu.java:180-206`) → `synchronizer.sendInitialData`
///   (:202-204) — a FULL CONTAINER RESYNC is sent and the connection is
///   KEPT; the branch is NOT silent. The synchronizer is non-null at join
///   (`PlayerList.java:204` → `ServerPlayer.initInventoryMenu:638-640` →
///   `initMenu:633-636`; `containerSynchronizer` built `ServerPlayer.java:
///   312`).
/// PATH: non-arena server → SB raw `[0x12][varint 999][varint 0][short 0]
///   [byte 0][varint 0 PICKUP][varint 0 no changed slots][false empty
///   carried]` → dispatch → handleContainerClick → id gate fails →
///   else-branch container resync.
/// EXPECT: connection kept, no decode errors, no menu window opened;
///   bounded 3-tick window. (The resync emission itself is RECORDED, not
///   asserted — asserting it would expand this slice beyond the
///   transport-class focus; its content contract is `packet_cursor.rs`
///   territory.)
/// WHY: window 999 can never equal the fresh-session menu id — the default
///   containerMenu is InventoryMenu CONTAINER_ID 0 (InventoryMenu.java:19,45;
///   Player.java:186-187) and opened menus take containerCounter ids 1..=100
///   (ServerPlayer.java:1517).
/// DETECTS: SmolMC's non-arena bare close (no 0x12 arm outside the arena
///   gate); a menu opening from a mismatched click; any Disconnect packet.
/// LIMITS: the window-MATCH (doClick) positive is `packet_cursor.rs`
///   territory — not re-sliced; `resetLastActionTime` has no wire observable;
///   the resync packet-level contract is recorded, not asserted (scope).
async fn scenario_container_click_mismatch_resync_and_keeps_connection(b: &Backend) {
    let c = b.join("NonarenaClick").await;
    b.freeze().await;
    let m = c.mark();
    c.send(out::container_click(999, 0, 0, 0, out::PICKUP, &[], None));
    assert_kept_after_action(b, &c, m, "handleContainerClick (SGPLI:2247)").await;
    let window = {
        let st = c.st();
        st.window
    };
    assert!(
        window.is_none(),
        "a mismatched click must not open a menu: {window:?}"
    );
    c.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleInteract:2126-2133` —
///   `getEntityOrPart(entityId)` → NULL target skips the whole interaction
///   block after `resetLastActionTime()`/`setShiftKeyDown()`; silent no-op,
///   connection kept.
/// PATH: non-arena server → SB `[0x1a][varint 999 entity][varint 0 hand]
///   [0x00 LP-zero location][false usingSecondary]` → handler → null target
///   → silent.
/// EXPECT: connection kept, no decode errors; bounded 3-tick window.
/// WHY: entity 999 does not exist (`level.getEntityOrPart` returns null);
///   the interaction block (:2134+) is unreachable, so NO effect packet can
///   legitimately arrive — liveness is the whole contract.
/// DETECTS: SmolMC's non-arena bare close (no 0x1a arm outside the arena
///   gate); any invented effect for an absent entity.
/// LIMITS: a REAL-target interact positive would need a summoned entity and
///   lands in entities-area interaction territory — not re-sliced.
async fn scenario_interact_absent_entity_keeps_connection(b: &Backend) {
    let c = b.join("NonarenaInteract").await;
    b.freeze().await;
    let m = c.mark();
    c.send(out::interact(999, 0, [0.0, 0.0, 0.0], false));
    assert_kept_after_action(b, &c, m, "handleInteract (SGPLI:2126)").await;
    c.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleMoveVehicle:458-468` —
///   valid values + loaded client + NOT riding (`getRootVehicle() ==
///   player`) fails BOTH inner branch predicates (:468, :542 require
///   `vehicle != this.player`) → silent no-op, connection kept.
/// PATH: non-arena server → SB `[0x22][3 DOUBLE client pos][FLOAT yaw]
///   [FLOAT pitch][true onGround]` → handler → not-riding → silent.
/// EXPECT: connection kept, no decode errors; bounded 3-tick window.
/// WHY: the pose is the client's OWN post-teleport position (finite →
///   `containsInvalidValues` false, :463) and a fresh player rides nothing
///   (`getRootVehicle()` returns the player itself).
/// DETECTS: SmolMC's non-arena bare close (no 0x22 arm outside the arena
///   gate; note 0x22 is also ABSENT from the act-only list lib.rs:4218-4221,
///   so non-arena 0x22 gets no act update either — recorded asymmetry).
/// LIMITS: the invalid-values disconnect branch (:463-464) is a DIFFERENT
///   action (invalid body); arena-side indirect coverage recorded, not
///   re-sliced. A riding positive needs a vehicle fixture = entities-area
///   ride territory.
async fn scenario_move_vehicle_not_riding_keeps_connection(b: &Backend) {
    let c = b.join("NonarenaVehicle").await;
    b.freeze().await;
    let (pos, rot) = {
        let st = c.st();
        (st.position.expect("position after join"), st.rotation)
    };
    let m = c.mark();
    c.send(sb_move_vehicle(pos, rot.0, rot.1, true));
    assert_kept_after_action(b, &c, m, "handleMoveVehicle (SGPLI:458)").await;
    c.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleUseItemOn:1555-1631` — an
///   EMPTY hand passes `isItemEnabled` (ItemStack.java:317-319
///   `isEmpty() || ...`), the block under the feet is within
///   `isWithinBlockInteractionRange` (Player.java:1994-1998, ~1.62 < 4.5+1.0)
///   and the cursor is the block center → the handler UNCONDITIONALLY sends
///   TWO `ClientboundBlockUpdatePacket`s: `pos` then `pos.relative(face)`,
///   consecutive, sender-only (CB 0x08).
/// PATH: non-arena server → SB `[0x42][varint 0 hand][packed-long pos of the
///   block under the feet][varint 1 face=UP][3 FLOAT 0.5 cursor][false
///   inside][false worldBorder][varint 0 sequence]` → handler → BlockUpdate
///   pair.
/// EXPECT: connection kept AND the CB 0x08 stream contains the CONSECUTIVE
///   pair [pos, pos+UP] in that order; no decode errors.
/// WHY: `Direction` UP = 3D data value 1 (Direction.java:34); the pair is
///   sent inside the build-limit branch after the spawn-protection/mayInteract
///   chain (which only PRECEDES the sends), so the pair arrives regardless
///   of those gates; cursor (0.5,0.5,0.5) = block center → distance 0 <
///   1.0000001 on every axis.
/// DETECTS: SmolMC's non-arena bare close (no 0x42 arm outside the arena
///   gate); a missing/reordered/offset BlockUpdate pair; an invented effect.
/// LIMITS: BlockUpdate `state` values are world-content dependent with no
///   same-build blockstate-id table in `unz/` — only the exact pos pair +
///   order + consecutiveness are asserted (unrelated world-tick block
///   updates, if any, may arrive OUTSIDE the consecutive pair);
///   `ackBlockChangesUpTo(0)` and spawn-protection chat are unobservable
///   here by design.
async fn scenario_use_item_on_empty_hand_sends_block_update_pair(b: &Backend) {
    let c = b.join("NonarenaUseOn").await;
    b.freeze().await;
    let pos_player = {
        let st = c.st();
        st.position.expect("position after join")
    };
    // Block under the feet: (x.floor, y.floor - 1, z.floor) — the player
    // stands ON it, so it is within interaction range of the eye pose.
    let target = [
        pos_player[0].floor() as i32,
        pos_player[1].floor() as i32 - 1,
        pos_player[2].floor() as i32,
    ];
    let up = [target[0], target[1] + 1, target[2]];
    let m = c.mark();
    c.send(out::use_item_on(0, target, 1, [0.5, 0.5, 0.5], false, 0));
    b.tick(3).await;
    b.quiet().await;
    let (closed, errors) = {
        let st = c.st();
        (st.closed.clone(), st.decode_errors.clone())
    };
    let ev = c.events_since(m);
    assert!(
        closed.is_none(),
        "VANILLA handleUseItemOn (SGPLI:1555) runs unconditionally and an \
         in-range empty-hand use sends the BlockUpdate pair; SmolMC \
         non-arena skips the arena gate (lib.rs:4224), hits the \
         play::decode default (play.rs:243 UnexpectedPacket → reason=None, \
         lib.rs:4282-4290) and bare-closes with NO Disconnect packet:\n\
         closed={closed:?} disconnects={:?}\n{}",
        disconnects(&ev),
        fmt_events(&ev)
    );
    assert!(
        errors.is_empty(),
        "use_item_on must decode cleanly: {errors:#?}"
    );
    let updates = block_update_positions(&ev);
    let pair = updates.windows(2).any(|w| w[0] == target && w[1] == up);
    assert!(
        pair,
        "vanilla sends ClientboundBlockUpdatePacket(pos) then \
         ClientboundBlockUpdatePacket(pos.relative(UP)) consecutively for an \
         in-range empty-hand 0x42 (SGPLI:1622-1623, CB 0x08): expected the \
         consecutive pair {target:?} then {up:?}\ngot {updates:?}\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleUseItem:1634-1644` — an
///   EMPTY hand fails `!itemStack.isEmpty()` after the unconditional
///   `resetLastActionTime()` (no wire observable) → silent no-op, connection
///   kept.
/// PATH: non-arena server → SB `[0x43][varint 0 hand][varint 0 sequence]
///   [FLOAT yRot][FLOAT xRot]` (rotations = client's own; only read when
///   the stack is non-empty) → handler → empty-hand gate → silent.
/// EXPECT: connection kept, no decode errors; bounded 3-tick window.
/// WHY: a fresh player's hand is empty (no starter kit outside arena kits);
///   `isEmpty()` short-circuits the whole use block (:1643+), so no effect
///   packet can legitimately arrive — liveness is the whole contract.
/// DETECTS: SmolMC's non-arena bare close (no 0x43 arm outside the arena
///   gate); any invented swing/use effect for an empty hand.
/// LIMITS: positive use effects (swing/item use) need a NON-empty hand =
///   arena-side item territory (`pvp_crossbow.rs:369` family) — recorded,
///   not re-sliced; `resetLastActionTime`/`ackBlockChangesUpTo` have no
///   wire observable.
async fn scenario_use_item_empty_hand_keeps_connection(b: &Backend) {
    let c = b.join("NonarenaUse").await;
    b.freeze().await;
    let (_, rot) = {
        let st = c.st();
        (st.position, st.rotation)
    };
    let m = c.mark();
    c.send(out::use_item(0, 0, rot.0, rot.1));
    assert_kept_after_action(b, &c, m, "handleUseItem (SGPLI:1634)").await;
    c.assert_healthy();
}

// Paired `smolmc` (normal suite — NON-ARENA server via the authorized
// additive `Server::start_nonarena`) and `stock` (`#[ignore]`, live vanilla
// 26.3 — vanilla has no arena concept, every stock join is the unconditional
// handling path). The class contract diverges (SmolMC bare-closes on all
// five ids in non-arena), so the smolmc twins are expected RED defect
// reports and the stock twins are the vanilla-side witnesses.
macro_rules! nonarena_action_pair {
    ($smolmc:ident, $stock:ident, $body:path) => {
        #[tokio::test(start_paused = true)]
        async fn $smolmc() {
            let b = Backend::SmolMc(Server::start_nonarena().await);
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

nonarena_action_pair!(
    container_click_window_mismatch_resync_and_keeps_connection_smolmc,
    container_click_window_mismatch_resync_and_keeps_connection_stock,
    scenario_container_click_mismatch_resync_and_keeps_connection
);
nonarena_action_pair!(
    interact_absent_entity_silent_and_keeps_connection_smolmc,
    interact_absent_entity_silent_and_keeps_connection_stock,
    scenario_interact_absent_entity_keeps_connection
);
nonarena_action_pair!(
    move_vehicle_not_riding_silent_and_keeps_connection_smolmc,
    move_vehicle_not_riding_silent_and_keeps_connection_stock,
    scenario_move_vehicle_not_riding_keeps_connection
);
nonarena_action_pair!(
    use_item_on_empty_hand_sends_block_update_pair_smolmc,
    use_item_on_empty_hand_sends_block_update_pair_stock,
    scenario_use_item_on_empty_hand_sends_block_update_pair
);
nonarena_action_pair!(
    use_item_empty_hand_silent_and_keeps_connection_smolmc,
    use_item_empty_hand_silent_and_keeps_connection_stock,
    scenario_use_item_empty_hand_keeps_connection
);
