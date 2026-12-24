//! Sign-editor paired flow: `ClientboundOpenSignEditorPacket` (CB) and
//! `ServerboundSignUpdatePacket` (SB). Scout memo
//! `.agent-state/SCOUT_PROTOCOL_PACKETS.md` item #2 (uncovered CB
//! `open_sign_editor` + SB `sign_update` pair).
//!
//! VANILLA SOURCE INVENTORY (all re-verified in `unz/` while authoring):
//! - `network/protocol/game/ClientboundOpenSignEditorPacket.java:10-12` —
//!   record `(BlockPos pos, SignTextSlot slot)`; codec
//!   `BlockPos.STREAM_CODEC` + `SignTextSlot.STREAM_CODEC`. Registered at
//!   `GamePacketTypes.java:67` (`createClientbound("open_sign_editor")`),
//!   wire id 0x3d (`generated/ids.rs:137`, datagen).
//! - `world/level/block/entity/SignTextSlot.java:11` — `BACK(0)`,
//!   `FRONT(1)`; `:17` id-mapper varint codec.
//! - Send path: `world/level/block/SignBlock.java:195-210` `setPlacedBy`
//!   (server side, placer is `ServerPlayer`, sign not waxed, FRONT text
//!   `hasEditableText`) → `SignBlock.java:178-181` `openTextEdit` sets
//!   `sign.setAllowedPlayerEditor(placer uuid)` then
//!   `player.openTextEdit(sign, slot)` → `server/level/ServerPlayer.java:1506-1509`
//!   sends `ClientboundBlockUpdatePacket(pos)` then
//!   `ClientboundOpenSignEditorPacket(pos, slot)` to `this.connection`
//!   ONLY — the interacting player, never watchers.
//!   `SignBlock.java:123-149` `useWithoutItem` (empty-hand use, dispatched
//!   via `server/level/ServerPlayerGameMode.java:383,432-433` after
//!   `SignBlock.useItemOn` returns `TRY_WITH_EMPTY_HAND`,
//!   `SignBlock.java:112`): slot = `sign.getSlotPlayerIsFacing(player)`;
//!   waxed → fail sound only; another player editing → `PASS` (no packet);
//!   `player.mayBuild() && hasEditableText` → `openTextEdit`.
//! - `world/level/block/entity/SignBlockEntity.java:69-83`
//!   `getSlotPlayerIsFacing`: `playerYRot = atan2(zd, xd)·57.2957763671875 − 90`
//!   with `xd/zd` = player minus sign hitbox centre (`SignBlock.java:153-155`
//!   offset (0.5, 0.5, 0.5)); `signYRot = RotationSegment.convertToDegrees(rotation)`
//!   (`world/level/block/state/properties/RotationSegment.java` +
//!   `util/SegmentedAnglePrecision.java` `toDegrees`: segment·22.5, ≥180 → −360);
//!   `Mth.degreesDifferenceAbs(signYRot, playerYRot) <= 90.0F` → FRONT else BACK.
//! - `network/protocol/game/ServerboundSignUpdatePacket.java:12-15` — record
//!   `(BlockPos pos, List<String> lines, SignTextSlot slot)`; codec BlockPos +
//!   `stringUtf8(384).apply(fixedSizeList(4))` (no list length prefix:
//!   `network/codec/ByteBufCodecs.java:565` fixed-size loop) + slot varint.
//!   Registered `GamePacketTypes.java:190`, wire id 0x3e (`ids.rs:285`).
//! - Handler `server/network/ServerGamePacketListenerImpl.java:2374-2399`:
//!   strip `ChatFormatting` per line → `filterTextPacket` → `updateSignText`:
//!   `hasChunkAt` → BE must be `SignBlockEntity` else return →
//!   `SignBlockEntity.java:149-159` `updateSignText`: gate
//!   `!isWaxed && player.getUUID().equals(getPlayerWhoMayEdit())` (set only by
//!   `SignBlock.openTextEdit`, `SignBlock.java:179`) → set the 4 lines
//!   (`SignBlockEntity.java:173-189`), clear the editor
//!   (`setAllowedPlayerEditor(null)`), `sendBlockUpdated(pos, state, state, 3)`
//!   (`server/level/ServerLevel.java:1196-1197` → chunk broadcast) →
//!   `BlockEntityData` via `SignBlockEntity.java:266-268` `getUpdatePacket`
//!   to tracking players. NBT layout: `SignBlockEntity.java:111-120`
//!   `saveAdditional` stores `front_text`/`back_text` through
//!   `SignText.CODEC` (`world/level/block/entity/SignText.java:31-39`:
//!   `messages` list of 4 components; `filtered_messages` omitted when equal,
//!   `SignText.java:115-117`).
//! - `ChatFormatting.java:12,26-28` — `stripFormatting` removes
//!   `(?i)§[0-9A-FK-OR]` (regex class boundary: chars outside it survive).
//!
//! DEDUP: existing sign coverage is
//! `world/edge_chunks_blocks.rs:208` `sign_placement_sends_block_entity_data_after_block_update`
//! (sign placed by console `set_block` → BlockUpdate + BlockEntityData only;
//! at base revision 22ed2bfe that test is REGISTERED AND RED — SmolMC never
//! sends the sign BlockEntityData, `left: []`, evidence
//! `.agent-state/agent/runs/test-bjrr5f1f/exact.log`; its BlockUpdate
//! precondition passes). No test anywhere references
//! `open_sign_editor`/`sign_update` (grep over the copy: zero hits). These
//! tests add the editor-packet surface, the slot-derivation matrix, and the
//! SB handler contract.
//!
//! SETUP NOTE (authoring diagnosis, read-only): SmolMC at this base rejects
//! player-placed signs — the generic placement gate
//! (`replication/combat.rs:5592-5599`) requires `Material::placeable()`
//! (`world/src/block.rs:737-740`: solid && default && opacity 15 && item>0)
//! and `STATE_SHAPE[oak_sign default 6908] = 0`; no sign branch exists in the
//! Place chain. Every test therefore uses the console `fixture_block` path
//! (proven by the world test's BlockUpdate precondition) plus an empty-hand
//! `use_item_on` to establish the vanilla editor state
//! (`SignBlock.useWithoutItem` → `openTextEdit`). The `setPlacedBy`
//! editor-opening trigger (`SignBlock.java:195-210`) is consequently
//! UNCOVERED here.
//!
//! UNCOVERED BRANCHES (declared, not tested): `setPlacedBy` editor opening
//! (see setup note); waxed-sign gate (`SignBlock.java:131-133`, needs
//! honeycomb/WAXED-component fixture), click-command branch
//! (`:129,134-135`), `hasEditableText == false` gate (`:136`; unreachable
//! through normal play because `handleSignUpdate` strips formatting before
//! storing), chat-filtering enabled path (`ServerPlayer.java:2238`
//! textFilteringEnabled from client information), `filterTextPacket` async
//! filter (`ServerGamePacketListenerImpl.java:430`). Stock witnesses skipped:
//! the frozen-stock movement acceptance for the exact `move_to` offsets below
//! is not verified, so a stock capture path is not natural here (task allows
//! skipping).
//!
//! All tests are Awaiting validation. SmolMC currently has no editor packet
//! and no `sign_update` handler (diagnosis only: `crates/sessions/src/lib.rs`
//! lists 0x3e among `resetLastActionTime` packet ids and ignores it), so the
//! expected result today is RED (MISSING) for every editor/handler assertion
//! — kept as defect reports — except
//! `sign_update_from_other_player_is_ignored`, whose negative is trivially
//! satisfied while no handler exists (its LIMITS say so; the paired positive
//! test is what proves the handler).

use crate::vanilla_likeness::harness::codec::{Nbt, Rd, Text, Wr};
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// Sign fixture position used by every test (flat world: grass at y = 63, so
/// y = 64 is air above ground and within the settled view of the spawn).
const SIGN_POS: [i32; 3] = [2, 64, 1];
/// A non-sign fixture position for the no-op gating test.
const NOT_SIGN_POS: [i32; 3] = [5, 64, 1];

/// Local `ServerboundSignUpdatePacket` encoder (AUTHORING.md §4: the harness
/// has no SB sign encoder). Codec per
/// `ServerboundSignUpdatePacket.java:15`: `BlockPos.STREAM_CODEC` (packed
/// long), then `stringUtf8(384).apply(fixedSizeList(4))` — exactly four
/// varint-length-prefixed UTF-8 strings, no list length
/// (`ByteBufCodecs.java:565` fixed-size loop), then the `SignTextSlot`
/// varint (`SignTextSlot.java:17`, 0 = BACK, 1 = FRONT).
fn sb_sign_update(pos: [i32; 3], lines: [&str; 4], slot: i32) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::SIGN_UPDATE);
    w.block_pos(pos);
    for line in lines {
        w.string(line);
    }
    w.varint(slot);
    w.finish()
}

/// Local decoder for the `ClientboundOpenSignEditorPacket` payload
/// (harness keeps unlisted ids as `Cb::Other` with `Event.raw`):
/// `BlockPos.STREAM_CODEC` then `SignTextSlot` varint
/// (`ClientboundOpenSignEditorPacket.java:12`).
fn decode_open_sign_editor(raw: &[u8]) -> ([i32; 3], i32) {
    let mut r = Rd::new(raw);
    let pos = r.block_pos().expect("editor pos");
    let slot = r.varint().expect("editor slot");
    r.finish().expect("editor payload fully consumed");
    (pos, slot)
}

fn editor_events(ev: &[Event]) -> Vec<([i32; 3], i32)> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::OPEN_SIGN_EDITOR)
        .map(|e| decode_open_sign_editor(&e.raw))
        .collect()
}

/// `ClientboundBlockEntityDataPacket` rows at `pos`: (type id, NBT).
fn bed_at(ev: &[Event], pos: [i32; 3]) -> Vec<(i32, Nbt)> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::BLOCK_ENTITY_DATA)
        .filter_map(|e| {
            let mut r = Rd::new(&e.raw);
            let p = r.block_pos().ok()?;
            let kind = r.varint().ok()?;
            let nbt = r.nbt().ok()?;
            (p == pos).then_some((kind, nbt))
        })
        .collect()
}

/// Network id of `minecraft:sign` in `minecraft:block_entity_type`
/// (`generated/ids.rs:5771` table, index == id).
fn sign_bed_kind() -> i32 {
    vanilla::BLOCK_ENTITY_TYPES
        .iter()
        .position(|e| *e == "sign")
        .expect("sign block entity type") as i32
}

/// `front_text` → `messages` → each component's plain text
/// (`SignBlockEntity.java:117` + `SignText.java:32`; component form handled
/// by `harness::codec::Text::plain`).
fn front_messages(nbt: &Nbt) -> Vec<String> {
    let front = nbt.get("front_text").expect("front_text in sign NBT");
    let Nbt::List(messages) = front.get("messages").expect("front_text.messages") else {
        panic!("front_text.messages is not a list: {front:?}")
    };
    messages.iter().map(|m| Text(m.clone()).plain()).collect()
}

/// Waits (bounded) until `client` sees the oak_sign block update at `pos`
/// (a `BlockUpdate` or a `SectionBlocks` row for it), proving the fixture /
/// placement broadcast actually reached this client. BlockEntityData is NOT
/// used as a precondition: at base revision 22ed2bfe SmolMC never syncs the
/// sign BE to clients (the established
/// `world::edge_chunks_blocks::sign_placement_sends_block_entity_data_after_block_update`
/// fails with `left: []` on the same revision — evidence
/// `.agent-state/agent/runs/test-bjrr5f1f/exact.log`), so a BED precondition
/// would mask the editor/handler behaviour under test.
async fn await_sign_block_update(server: &Server, client: &Client, pos: [i32; 3]) {
    server
        .until(
            client,
            60,
            &format!("oak_sign block update at {pos:?}"),
            |s| {
                s.events.iter().any(|e| match &e.pkt {
                    Cb::BlockUpdate { pos: p, state } => {
                        *p == pos && vanilla::describe_state(*state).starts_with("oak_sign")
                    }
                    Cb::SectionBlocks { updates } => updates.iter().any(|(p, st)| {
                        *p == pos && vanilla::describe_state(*st).starts_with("oak_sign")
                    }),
                    _ => false,
                })
            },
        )
        .await;
}

/// Same bounded precondition wait as `await_sign_block_update`, for the
/// wall-sign row: matches the `oak_wall_sign` state prefix (the standing-sign
/// helper's `oak_sign` prefix does NOT match `oak_wall_sign[...]`).
async fn await_wall_sign_block_update(server: &Server, client: &Client, pos: [i32; 3]) {
    server
        .until(
            client,
            60,
            &format!("oak_wall_sign block update at {pos:?}"),
            |s| {
                s.events.iter().any(|e| match &e.pkt {
                    Cb::BlockUpdate { pos: p, state } => {
                        *p == pos && vanilla::describe_state(*state).starts_with("oak_wall_sign")
                    }
                    Cb::SectionBlocks { updates } => updates.iter().any(|(p, st)| {
                        *p == pos && vanilla::describe_state(*st).starts_with("oak_wall_sign")
                    }),
                    _ => false,
                })
            },
        )
        .await;
}

/// Vanilla: an empty-hand use of a sign opens the FRONT editor for the
/// acting player only.
///
/// VANILLA: `world/level/block/SignBlock.java:123-149` `useWithoutItem`
/// (empty hand dispatches here: `SignBlock.java:112` TRY_WITH_EMPTY_HAND →
/// `server/level/ServerPlayerGameMode.java:383,432-433`); a fresh sign passes
/// `mayBuild && hasEditableText` (`SignText.java:139-143`) →
/// `SignBlock.java:178-181` `openTextEdit` → `server/level/ServerPlayer.java:1506-1509`
/// sends BlockUpdate(pos) then `ClientboundOpenSignEditorPacket(pos, slot)`
/// to `this.connection` — the interacting player only. A player due south of
/// a rotation-0 sign faces FRONT (1) (`SignBlockEntity.java:69-83`; full
/// derivation in the slot-matrix tests).
/// PATH: console fixture sign → A moves south → A use_item_on (empty hand)
///   → useWithoutItem → openTextEdit → connection.send ×2.
/// EXPECT: A receives exactly one OPEN_SIGN_EDITOR (id 0x3d) decoding to
///   (SIGN_POS, 1); watcher B receives none.
/// WHY: recipient rule is `this.connection` (the acting player); watchers
///   only get the chunk-broadcast BlockUpdate/BlockEntityData.
/// DETECTS: editor sent to watchers, wrong slot (BACK), wrong pos, missing
///   editor packet entirely (SmolMC today), editor sent twice per use.
/// LIMITS: the `setPlacedBy` trigger (`SignBlock.java:195-210`, editor opens
///   with the FRONT literal at placement) is NOT covered at this base
///   revision: SmolMC rejects player-placed signs
///   (`replication/combat.rs:5592-5599` requires `Material::placeable()`;
///   `STATE_SHAPE[oak_sign default 6908] = 0`), so the fixture uses the
///   console path the world-area tests use. Interleaving with batched
///   broadcasts is not asserted; B only proves it gets no editor packet.
#[tokio::test(start_paused = true)]
async fn sign_use_sends_open_sign_editor_to_actor_only() {
    let (server, a) = sign_and_moved_client([2.5, 64.0, 3.0]).await;
    let b = server.join("B").await;
    server.tick(2).await;
    await_sign_block_update(&server, &a, SIGN_POS).await;
    let m_a = a.mark();
    let m_b = b.mark();
    a.send(out::use_item_on(0, SIGN_POS, 3, [0.5, 0.5, 1.0], false, 1));
    server.tick(6).await;
    let ev_a = a.events_since(m_a);
    let ev_b = b.events_since(m_b);
    let editors = editor_events(&ev_a);
    assert_eq!(
        editors,
        vec![(SIGN_POS, 1)],
        "actor must receive exactly one OpenSignEditor(SIGN_POS, FRONT=1); got {editors:?}\n{}",
        fmt_events(&ev_a)
    );
    let b_editors = editor_events(&ev_b);
    assert!(
        b_editors.is_empty(),
        "watcher B must receive no OpenSignEditor; got {b_editors:?}\n{}",
        fmt_events(&ev_b)
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// Shared setup for the slot-derivation tests: a rotation-0 sign at
/// SIGN_POS and a client moved to `at` (all offsets keep the player within
/// block interaction range of the sign).
async fn sign_and_moved_client(at: [f64; 3]) -> (Server, Client) {
    let server = Server::start(Spec::survival()).await;
    let a = server.join("A").await;
    server
        .fixture_block(SIGN_POS, "oak_sign", &[("rotation", "0")])
        .await;
    server.tick(2).await;
    a.move_to(at, true);
    server.tick(2).await;
    (server, a)
}

/// Vanilla: empty-hand use of a sign opens the editor for the slot the
/// player faces; a player due south of a rotation-0 sign sees FRONT.
///
/// VANILLA: `SignBlock.java:123-149` `useWithoutItem` (empty hand dispatches
/// here: `SignBlock.java:112` TRY_WITH_EMPTY_HAND →
/// `ServerPlayerGameMode.java:432-433`) → `SignBlockEntity.java:69-83`
/// `getSlotPlayerIsFacing`: rotation 0 → `signYRot = 0.0`
/// (`RotationSegment.convertToDegrees` → `SegmentedAnglePrecision.toDegrees(0)`);
/// player at [2.5, 64, 3] → xd = 0, zd = +1.5 → `atan2(1.5, 0) = +90°` →
/// `playerYRot = 90 − 90 = 0` → `degreesDifferenceAbs(0, 0) = 0 ≤ 90` →
/// FRONT (1). Gate `mayBuild && hasEditableText` passes (fresh survival
/// player, empty sign).
/// PATH: use_item_on(empty hand, SIGN_POS, face SOUTH=3) → useWithoutItem →
///   openTextEdit → OpenSignEditor(pos, FRONT).
/// EXPECT: A receives one OPEN_SIGN_EDITOR decoding to (SIGN_POS, 1).
/// WHY: exact float trace above; `Mth.atan2(zd, xd)·57.2957763671875 − 90`
///   (`SignBlockEntity.java:77`).
/// DETECTS: missing editor, BACK slot instead of FRONT, wrong pos.
/// LIMITS: sign placed by fixture (rotation pinned to 0); SmolMC today has no
///   editor packet → expected RED.
#[tokio::test(start_paused = true)]
async fn sign_use_from_south_opens_editor_front_slot() {
    let (server, a) = sign_and_moved_client([2.5, 64.0, 3.0]).await;
    await_sign_block_update(&server, &a, SIGN_POS).await;
    let m = a.mark();
    a.send(out::use_item_on(0, SIGN_POS, 3, [0.5, 0.5, 1.0], false, 1));
    server.tick(6).await;
    let ev = a.events_since(m);
    let editors = editor_events(&ev);
    assert_eq!(
        editors,
        vec![(SIGN_POS, 1)],
        "south player of a rotation-0 sign must get OpenSignEditor(FRONT=1); got {editors:?}\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// Vanilla: a player due north of a rotation-0 sign sees BACK.
///
/// VANILLA: as above, player at [2.5, 64, -1] → xd = 0, zd = −2.5 →
///   `atan2(−2.5, 0) = −90°` → `playerYRot = −180` →
///   `degreesDifferenceAbs(0, −180) = 180 > 90` → BACK (0)
///   (`SignBlockEntity.java:79`, `Mth.java:258`).
/// EXPECT: A receives one OPEN_SIGN_EDITOR decoding to (SIGN_POS, 0).
/// DETECTS: FRONT/BACK inversion, threshold misapplied.
/// LIMITS: same as the south test.
#[tokio::test(start_paused = true)]
async fn sign_use_from_north_opens_editor_back_slot() {
    let (server, a) = sign_and_moved_client([2.5, 64.0, -1.0]).await;
    await_sign_block_update(&server, &a, SIGN_POS).await;
    let m = a.mark();
    a.send(out::use_item_on(0, SIGN_POS, 2, [0.5, 0.5, 0.0], false, 1));
    server.tick(6).await;
    let ev = a.events_since(m);
    let editors = editor_events(&ev);
    assert_eq!(
        editors,
        vec![(SIGN_POS, 0)],
        "north player of a rotation-0 sign must get OpenSignEditor(BACK=0); got {editors:?}\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// Vanilla: the FRONT/BACK gate is inclusive at exactly 90°; a player due
/// east of a rotation-0 sign still gets FRONT.
///
/// VANILLA: player at [4.5, 64, 1.5] → xd = +2, zd = 0 → `atan2(0, 2) = 0`
///   → `playerYRot = −90` → `degreesDifferenceAbs(0, −90) = 90 ≤ 90.0F` →
///   FRONT (`SignBlockEntity.java:79` uses `<= 90.0F`).
/// EXPECT: A receives one OPEN_SIGN_EDITOR decoding to (SIGN_POS, 1).
/// WHY: exact-threshold row of the slot matrix (boundary is inclusive).
/// DETECTS: `< 90` instead of `<= 90`, BACK at the boundary.
/// LIMITS: same fixture assumptions as the south test.
#[tokio::test(start_paused = true)]
async fn sign_use_from_east_opens_editor_front_at_ninety_degree_threshold() {
    let (server, a) = sign_and_moved_client([4.5, 64.0, 1.5]).await;
    await_sign_block_update(&server, &a, SIGN_POS).await;
    let m = a.mark();
    a.send(out::use_item_on(0, SIGN_POS, 5, [1.0, 0.5, 0.5], false, 1));
    server.tick(6).await;
    let ev = a.events_since(m);
    let editors = editor_events(&ev);
    assert_eq!(
        editors,
        vec![(SIGN_POS, 1)],
        "east player (exactly 90° off) must get OpenSignEditor(FRONT=1); got {editors:?}\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// Vanilla: due west is also exactly 90° off and still FRONT.
///
/// VANILLA: player at [0.5, 64, 1.5] → xd = −2, zd = 0 → `atan2(0, −2) = 180°`
///   → `playerYRot = 90` → `degreesDifferenceAbs(0, 90) = 90 ≤ 90` → FRONT.
/// EXPECT: A receives one OPEN_SIGN_EDITOR decoding to (SIGN_POS, 1).
/// DETECTS: asymmetric threshold handling.
/// LIMITS: same fixture assumptions as the south test.
#[tokio::test(start_paused = true)]
async fn sign_use_from_west_opens_editor_front_at_ninety_degree_threshold() {
    let (server, a) = sign_and_moved_client([0.5, 64.0, 1.5]).await;
    await_sign_block_update(&server, &a, SIGN_POS).await;
    let m = a.mark();
    a.send(out::use_item_on(0, SIGN_POS, 4, [0.0, 0.5, 0.5], false, 1));
    server.tick(6).await;
    let ev = a.events_since(m);
    let editors = editor_events(&ev);
    assert_eq!(
        editors,
        vec![(SIGN_POS, 1)],
        "west player (exactly 90° off) must get OpenSignEditor(FRONT=1); got {editors:?}\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// Vanilla: an empty-hand use of a NORTH-facing WALL sign by a player due
/// north of it opens the FRONT slot — the wall sign's Y rotation comes from
/// its `facing` property (NORTH → 180°), not from a `rotation` property
/// (wall signs have none), and its hitbox centre is the wall-shape bounds
/// centre, not (0.5, 0.5, 0.5).
///
/// VANILLA: `WallSignBlock extends SignBlock` (`WallSignBlock.java:25`), so
///   empty-hand use dispatches to `SignBlock.java:123-149` `useWithoutItem`
///   (via `SignBlock.java:112` TRY_WITH_EMPTY_HAND) →
///   `SignBlockEntity.java:69-83` `getSlotPlayerIsFacing`:
///   `signYRot = WallSignBlock.java:77-79 getYRotationDegrees = FACING.toYRot()`;
///   `Direction.java:463-464 toYRot = (data2d & 3) * 90` with NORTH data2d = 2
///   (`Direction.java:34 NORTH(2, 3, 2, …)`, ctor arg 3 = data2d,
///   `Direction.java:75-84`) → 180°. Hitbox centre = wall-shape bounds centre
///   (`WallSignBlock.java:82-84 getSignHitboxCenterPosition`; base
///   `Block.boxZ(16, 4.5, 12.5, 14, 16)` = box (0, 4.5, 12.5)–(16, 14, 16)
///   (`Block.java:206-210`), NORTH = identity rotation (`Shapes.java:335-344`)
///   → centre (0.5, 0.578125, 0.890625)), NOT the standing-sign default
///   (0.5, 0.5, 0.5) (`SignBlock.java:153-155`). Player at [2.5, 64, −1]
///   (due north, same x centre-line, smaller z): xd = 0, zd = −1 −
///   1.890625 = −2.890625 → `atan2(−2.890625, 0) = −90°` →
///   `playerYRot = −90 − 90 = −180` → `Mth.degreesDifferenceAbs(180, −180) =
///   |wrapDegrees(−360)| = 0 ≤ 90` → FRONT (1) (`SignBlockEntity.java:79`,
///   `Mth.java:255-261`, `SignTextSlot.java:11`). Gate
///   `mayBuild && hasEditableText` passes (fresh survival player, fresh sign).
/// PATH: console fixture oak_wall_sign[facing=north] → A moves due north →
///   A use_item_on (empty hand, face NORTH=2) → useWithoutItem →
///   openTextEdit (`SignBlock.java:178-181`) → OpenSignEditor(pos, FRONT).
/// EXPECT: A receives exactly one OPEN_SIGN_EDITOR (id 0x3d) decoding to
///   (SIGN_POS, 1).
/// WHY: exact float trace above; this is the counterexample to deriving the
///   slot from a `rotation` property (wall signs define only FACING +
///   WATERLOGGED, `WallSignBlock.java:98`; absent → a `rotation`-based
///   derivation defaults to 0° → difference 180° → BACK) or from the
///   standing-sign hitbox centre.
/// DETECTS: slot computed as BACK (0) from the absent rotation property,
///   hardcoded (0.5, 0.5, 0.5) centre applied to wall signs, missing editor
///   packet for wall signs entirely.
/// LIMITS: fixture places the sign by the console path (SmolMC rejects
///   player-placed signs — see `sign_use_sends_open_sign_editor_to_actor_only`
///   LIMITS); only the facing=north row of the wall-orientation matrix is
///   covered here; no wall block behind the sign (SmolMC `fixture_block`
///   places without placement validation — same assumption as every sibling
///   row); stock witness skipped per the module doc.
#[tokio::test(start_paused = true)]
async fn wall_sign_facing_north_used_from_north_opens_editor_front_slot() {
    let server = Server::start(Spec::survival()).await;
    let a = server.join("A").await;
    server.tick(2).await;
    server
        .fixture_block(SIGN_POS, "oak_wall_sign", &[("facing", "north")])
        .await;
    server.tick(2).await;
    a.move_to([2.5, 64.0, -1.0], true);
    server.tick(2).await;
    await_wall_sign_block_update(&server, &a, SIGN_POS).await;
    let m = a.mark();
    a.send(out::use_item_on(0, SIGN_POS, 2, [0.5, 0.5, 0.0], false, 1));
    server.tick(6).await;
    let ev = a.events_since(m);
    let editors = editor_events(&ev);
    assert_eq!(
        editors,
        vec![(SIGN_POS, 1)],
        "wall sign facing north must open the editor on the FRONT slot; got {editors:?}\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// Vanilla: re-using a sign by the same player re-sends the editor packet
/// (no already-open suppression for the editor's own player).
///
/// VANILLA: `SignBlock.java:136` gate is `!otherPlayerIsEditingSign(...)`,
///   and `:183-187` only excludes a DIFFERENT uuid; `openTextEdit`
///   (`:178-181`) re-sends unconditionally. So a second empty-hand use by
///   the same player produces a second OPEN_SIGN_EDITOR.
/// EXPECT: two uses → exactly two OPEN_SIGN_EDITOR(SIGN_POS, 1) for A.
/// DETECTS: editor deduped per sign, editor suppressed after first open,
///   slot drift between uses.
/// LIMITS: fixture sign; SmolMC today sends none → expected RED on the first
///   count.
#[tokio::test(start_paused = true)]
async fn sign_use_reopened_by_same_player_sends_editor_again() {
    let (server, a) = sign_and_moved_client([2.5, 64.0, 3.0]).await;
    await_sign_block_update(&server, &a, SIGN_POS).await;
    let m = a.mark();
    a.send(out::use_item_on(0, SIGN_POS, 3, [0.5, 0.5, 1.0], false, 1));
    server.tick(6).await;
    let first = editor_events(&a.events_since(m));
    assert_eq!(
        first,
        vec![(SIGN_POS, 1)],
        "first use must open the editor; got {first:?}"
    );
    a.send(out::use_item_on(0, SIGN_POS, 3, [0.5, 0.5, 1.0], false, 2));
    server.tick(6).await;
    let all = editor_events(&a.events_since(m));
    assert_eq!(
        all,
        vec![(SIGN_POS, 1), (SIGN_POS, 1)],
        "same-player re-use must re-send the editor packet; got {all:?}\n{}",
        fmt_events(&a.events_since(m))
    );
    a.assert_healthy();
}

/// Vanilla: the placer's `sign_update` rewrites the FRONT text and syncs a
/// new BlockEntityData to every tracking player.
///
/// VANILLA: placement opened the FRONT editor and set
/// `allowedPlayerEditor = placer` (`SignBlock.java:179,204`);
/// `ServerGamePacketListenerImpl.java:2374-2399` strips formatting, passes
/// lines through, requires the BE at pos to be a `SignBlockEntity`, then
/// `SignBlockEntity.java:149-159` passes the uuid gate, stores the 4 lines
/// (`:173-189`, filtering disabled → raw literal), clears the editor and
/// calls `sendBlockUpdated(pos, state, state, 3)`
/// (`ServerLevel.java:1196-1197`) → chunk broadcast →
/// `BlockEntityData` via `SignBlockEntity.java:266-268`. NBT `front_text`
/// holds the messages (`SignBlockEntity.java:117`, `SignText.java:32`).
/// PATH: console fixture sign → A moves south → A empty-hand use (editor
///   uuid = A) → A sends sign_update(SIGN_POS, lines, FRONT) → handler →
///   updateSignText → sendBlockUpdated → BlockEntityData to A and B.
/// EXPECT: after A's sign_update, BOTH A and B receive a fresh
///   BlockEntityData(sign) at SIGN_POS whose front_text messages are
///   exactly ["hello world", "", "", ""].
/// WHY: gate passes because A's use ran `openTextEdit`
///   (`SignBlock.java:179` via `:137`), setting the editor uuid to A;
///   `filtered_messages` is omitted when equal (`SignText.java:115-117`), so
///   only `messages` is asserted.
/// DETECTS: missing handler (no BlockEntityData), text stored in the wrong
///   slot, unstripped input echoed, sync sent to nobody.
/// LIMITS: text filtering disabled (server default path); watcher B must be
///   chunk-tracking (proven by the fixture oak_sign BlockUpdate B waits
///   for); sign placed by console fixture because SmolMC rejects
///   player-placed signs (see test `sign_use_sends_open_sign_editor_to_actor_only`
///   LIMITS), which keeps the setPlacedBy editor-opening trigger uncovered.
#[tokio::test(start_paused = true)]
async fn sign_update_by_placer_updates_front_text_and_syncs_block_entity_data() {
    let server = Server::start(Spec::survival()).await;
    let a = server.join("A").await;
    let b = server.join("B").await;
    server.tick(2).await;
    server
        .fixture_block(SIGN_POS, "oak_sign", &[("rotation", "0")])
        .await;
    server.tick(2).await;
    a.move_to([2.5, 64.0, 3.0], true);
    server.tick(2).await;
    a.send(out::use_item_on(0, SIGN_POS, 3, [0.5, 0.5, 1.0], false, 1));
    server.tick(6).await;
    await_sign_block_update(&server, &a, SIGN_POS).await;
    await_sign_block_update(&server, &b, SIGN_POS).await;
    let m_a = a.mark();
    let m_b = b.mark();
    a.send(sb_sign_update(SIGN_POS, ["hello world", "", "", ""], 1));
    server.tick(6).await;
    let ev_a = a.events_since(m_a);
    let ev_b = b.events_since(m_b);
    let rows_a = bed_at(&ev_a, SIGN_POS);
    assert!(
        rows_a.iter().any(|(k, _)| *k == sign_bed_kind()),
        "placer must receive a fresh sign BlockEntityData after sign_update\n{}",
        fmt_events(&ev_a)
    );
    let (_, nbt) = rows_a
        .iter()
        .find(|(k, _)| *k == sign_bed_kind())
        .expect("sign BlockEntityData");
    assert_eq!(
        front_messages(nbt),
        vec!["hello world", "", "", ""],
        "front_text must hold the submitted lines"
    );
    let rows_b = bed_at(&ev_b, SIGN_POS);
    assert!(
        rows_b.iter().any(|(k, _)| *k == sign_bed_kind()),
        "watcher B must receive the sign update sync\n{}",
        fmt_events(&ev_b)
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// Vanilla: a `sign_update` from a player who is not the allowed editor is
/// ignored — no text change, no sync.
///
/// VANILLA: `SignBlockEntity.java:150` gate
/// `player.getUUID().equals(this.getPlayerWhoMayEdit())`; the uuid was set
/// to A by A's empty-hand use running `SignBlock.openTextEdit`
/// (`SignBlock.java:179` via `:137`; the placement-path variant `:204` is
/// uncovered — see the actor-only test LIMITS). B's packet fails the gate →
/// `:156-157` warns and returns; no `sendBlockUpdated`.
/// PATH: console fixture sign → A moves south → A empty-hand use (editor =
///   A) → B sends sign_update with different text → gate fails → nothing.
/// EXPECT: B receives no BlockEntityData at SIGN_POS after its own
///   sign_update.
/// WHY: B's tracking is proven by the fixture oak_sign BlockUpdate B waits
///   for before the mark, so the absence is a real negative, not a stale
///   view.
/// DETECTS: handler ignoring the editor-uuid gate (text hijack), sync to
///   non-editors.
/// LIMITS: on a server without any handler this row is also trivially
///   satisfied; the paired positive (test above) is what proves the handler
///   exists. B's connection must stay healthy (vanilla accepts the packet —
///   `ServerboundSignUpdatePacket.handle` → `handleSignUpdate`, no rejection
///   path); observed at base 22ed2bfe: SmolMC CLOSES the connection on a
///   valid sign_update (`play::decode` has no 0x3e arm →
///   `ProtocolError::UnexpectedPacket` → `malformed` disconnect,
///   `crates/protocol-777/src/play.rs:235` + `crates/sessions/src/lib.rs:3696-3716`;
///   the resetLastActionTime arm `lib.rs:3651-3654` does not consume the
///   packet), which this test's `assert_healthy` turns into a defect red.
///   A's use is a precondition (establishes the editor uuid in vanilla),
///   never the behaviour under test.
#[tokio::test(start_paused = true)]
async fn sign_update_from_other_player_is_ignored() {
    let server = Server::start(Spec::survival()).await;
    let a = server.join("A").await;
    let b = server.join("B").await;
    server.tick(2).await;
    server
        .fixture_block(SIGN_POS, "oak_sign", &[("rotation", "0")])
        .await;
    server.tick(2).await;
    a.move_to([2.5, 64.0, 3.0], true);
    server.tick(2).await;
    a.send(out::use_item_on(0, SIGN_POS, 3, [0.5, 0.5, 1.0], false, 1));
    server.tick(6).await;
    await_sign_block_update(&server, &b, SIGN_POS).await;
    let m_b = b.mark();
    b.send(sb_sign_update(SIGN_POS, ["sneaky", "", "", ""], 1));
    server.tick(6).await;
    let ev_b = b.events_since(m_b);
    let rows = bed_at(&ev_b, SIGN_POS);
    assert!(
        rows.is_empty(),
        "non-editor B's sign_update must not sync the sign; got {} row(s)\n{}",
        rows.len(),
        fmt_events(&ev_b)
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// Vanilla: a `sign_update` aimed at a position without a sign BE is a
/// no-op, while the same handler updates a real sign in the same scenario.
///
/// VANILLA: `ServerGamePacketListenerImpl.java:2387-2392` — `hasChunkAt`
///   then `getBlockEntity(pos)`; `!(blockEntity instanceof SignBlockEntity)`
///   → return (no text write, no sync).
/// PATH: console fixture sign at SIGN_POS + stone at NOT_SIGN_POS (no BE) →
///   A moves south → A empty-hand use (editor uuid = A) → A sends
///   sign_update at the stone → nothing; positive control: A sends
///   sign_update at the real sign → BlockEntityData with the new text.
/// EXPECT: no BlockEntityData at NOT_SIGN_POS ever; the control update at
///   SIGN_POS syncs front_text ["ok", "", "", ""].
/// WHY: the control makes the negative non-vacuous — the handler path is
///   proven alive in this very scenario.
/// DETECTS: handler syncing any position, crashing on BE-less positions, or
///   silently dropping all sign_updates.
/// LIMITS: stone has no BlockEntityData of its own (precondition: the fixture
///   placed successfully — asserted via the control's sign update); sign
///   placed by console fixture because SmolMC rejects player-placed signs
///   (see `sign_use_sends_open_sign_editor_to_actor_only` LIMITS).
#[tokio::test(start_paused = true)]
async fn sign_update_at_non_sign_position_is_noop() {
    let server = Server::start(Spec::survival()).await;
    let a = server.join("A").await;
    server.tick(2).await;
    server
        .fixture_block(SIGN_POS, "oak_sign", &[("rotation", "0")])
        .await;
    server.fixture_block(NOT_SIGN_POS, "stone", &[]).await;
    server.tick(2).await;
    a.move_to([2.5, 64.0, 3.0], true);
    server.tick(2).await;
    a.send(out::use_item_on(0, SIGN_POS, 3, [0.5, 0.5, 1.0], false, 1));
    server.tick(6).await;
    await_sign_block_update(&server, &a, SIGN_POS).await;
    let m = a.mark();
    a.send(sb_sign_update(NOT_SIGN_POS, ["x", "", "", ""], 1));
    server.tick(6).await;
    let ev = a.events_since(m);
    let noop = bed_at(&ev, NOT_SIGN_POS);
    assert!(
        noop.is_empty(),
        "sign_update at a BE-less stone must not sync anything; got {noop:?}\n{}",
        fmt_events(&ev)
    );
    // Positive control: the same handler updates the real sign.
    a.send(sb_sign_update(SIGN_POS, ["ok", "", "", ""], 1));
    server.tick(6).await;
    let ev2 = a.events_since(m);
    let rows = bed_at(&ev2, SIGN_POS);
    assert!(
        rows.iter().any(|(k, _)| *k == sign_bed_kind()),
        "control: real sign must sync after its sign_update\n{}",
        fmt_events(&ev2)
    );
    let (_, nbt) = rows
        .iter()
        .find(|(k, _)| *k == sign_bed_kind())
        .expect("sign BlockEntityData");
    assert_eq!(front_messages(nbt), vec!["ok", "", "", ""]);
    a.assert_healthy();
}

/// Vanilla: while player A has the editor open, player B's use of the same
/// sign opens nothing for B.
///
/// VANILLA: A's use ran `openTextEdit` → `setAllowedPlayerEditor(A uuid)`
///   (`SignBlock.java:179`) and A got the editor packet (`:137-138`).
///   B's empty-hand use hits `SignBlock.java:136`
///   `!this.otherPlayerIsEditingSign(player, sign)`; `:183-187` sees a
///   non-null uuid different from B → gate false → `:140` `PASS`, no
///   `openTextEdit`, no packet for B.
/// PATH: A (south) uses sign → editor for A; B (north) uses same sign →
///   nothing for B.
/// EXPECT: A receives exactly one OPEN_SIGN_EDITOR(SIGN_POS, 1); B receives
///   zero editor packets.
/// WHY: single-editor rule keyed on the stored uuid, not on client state.
/// DETECTS: editor broadcast to all trackers, missing single-editor gate,
///   missing editor for A.
/// LIMITS: on SmolMC today A's positive assertion fails first (no editor
///   packet at all), so B's row is only meaningful once the handler exists.
#[tokio::test(start_paused = true)]
async fn second_use_while_first_player_editing_opens_no_editor_for_second() {
    let (server, a) = sign_and_moved_client([2.5, 64.0, 3.0]).await;
    let b = server.join("B").await;
    server.tick(2).await;
    b.move_to([2.5, 64.0, -1.0], true);
    server.tick(2).await;
    await_sign_block_update(&server, &a, SIGN_POS).await;
    let m_a = a.mark();
    a.send(out::use_item_on(0, SIGN_POS, 3, [0.5, 0.5, 1.0], false, 1));
    server.tick(6).await;
    let ev_a = a.events_since(m_a);
    let editors_a = editor_events(&ev_a);
    assert_eq!(
        editors_a,
        vec![(SIGN_POS, 1)],
        "first editor (A, south) must receive OpenSignEditor(FRONT); got {editors_a:?}\n{}",
        fmt_events(&ev_a)
    );
    let m_b = b.mark();
    b.send(out::use_item_on(0, SIGN_POS, 2, [0.5, 0.5, 0.0], false, 1));
    server.tick(6).await;
    let ev_b = b.events_since(m_b);
    let editors_b = editor_events(&ev_b);
    assert!(
        editors_b.is_empty(),
        "B must get no editor while A edits; got {editors_b:?}\n{}",
        fmt_events(&ev_b)
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// Vanilla: stored sign lines have chat formatting codes stripped.
///
/// VANILLA: `ServerGamePacketListenerImpl.java:2375` maps every line through
///   `ChatFormatting::stripFormatting`; `ChatFormatting.java:12,26-28`
///   removes `(?i)§[0-9A-FK-OR]`. '§a' and '§l' are in the class; '§z' is
///   not and survives.
/// PATH: console fixture sign → A moves south → A empty-hand use (editor
///   uuid = A) → A sends sign_update with formatted lines → handler strips
///   → stored text is the stripped form.
/// EXPECT: BlockEntityData front_text messages exactly
///   ["hello", "bold", "§zkeep", "plain"].
/// WHY: regex class boundary — 'z' ∉ [0-9A-FK-OR] (case-insensitive), so
///   "§zkeep" is untouched while "§ahello"/"§lbold" lose their codes.
/// DETECTS: raw echoed lines, over-stripping (any '§x'), wrong slot.
/// LIMITS: filtering disabled; only FRONT asserted; sign placed by console
///   fixture because SmolMC rejects player-placed signs (see
///   `sign_use_sends_open_sign_editor_to_actor_only` LIMITS).
#[tokio::test(start_paused = true)]
async fn sign_update_strips_formatting_codes_before_storing() {
    let server = Server::start(Spec::survival()).await;
    let a = server.join("A").await;
    server.tick(2).await;
    server
        .fixture_block(SIGN_POS, "oak_sign", &[("rotation", "0")])
        .await;
    server.tick(2).await;
    a.move_to([2.5, 64.0, 3.0], true);
    server.tick(2).await;
    a.send(out::use_item_on(0, SIGN_POS, 3, [0.5, 0.5, 1.0], false, 1));
    server.tick(6).await;
    await_sign_block_update(&server, &a, SIGN_POS).await;
    let m = a.mark();
    a.send(sb_sign_update(
        SIGN_POS,
        ["§ahello", "§lbold", "§zkeep", "plain"],
        1,
    ));
    server.tick(6).await;
    let ev = a.events_since(m);
    let rows = bed_at(&ev, SIGN_POS);
    assert!(
        rows.iter().any(|(k, _)| *k == sign_bed_kind()),
        "formatting-strip test needs the sign update sync\n{}",
        fmt_events(&ev)
    );
    let (_, nbt) = rows
        .iter()
        .find(|(k, _)| *k == sign_bed_kind())
        .expect("sign BlockEntityData");
    assert_eq!(
        front_messages(nbt),
        vec!["hello", "bold", "§zkeep", "plain"],
        "stored lines must be formatting-stripped"
    );
    a.assert_healthy();
}
