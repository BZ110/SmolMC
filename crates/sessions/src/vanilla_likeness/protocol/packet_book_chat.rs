//! Book + delete-chat protocol slice: `ClientboundOpenBookPacket` (CB) and
//! `ServerboundEditBookPacket` (SB), plus the delete-chat scoping finding.
//! Scout memo `.agent-state/SCOUT_PROTOCOL_PACKETS.md` uncovered CB `open_book`
//! (ranked #6, paired w/ SB `edit_book`) and CB `delete_chat` (ranked #8).
//!
//! ## VANILLA SOURCE INVENTORY (all re-verified in `unz/` while authoring)
//!
//! ### Clientbound OpenBook (wire id 0x3b)
//! - `network/protocol/game/ClientboundOpenBookPacket.java:8-19` — record
//!   `(InteractionHand hand)`; `STREAM_CODEC = StreamCodec.composite(
//!   InteractionHand.STREAM_CODEC, …)`. Registered `GamePacketTypes.java:65`
//!   (`createClientbound("open_book")`); wire id 0x3b (clientbound chain order
//!   in `network/protocol/game/GameProtocols.java:68`; datagen
//!   `generated/ids.rs:135`).
//! - `world/InteractionHand.java:11-17` — `MAIN_HAND(0)`, `OFF_HAND(1)`;
//!   `STREAM_CODEC = ByteBufCodecs.idMapper(BY_ID, …)` which is a VarInt
//!   (`network/codec/ByteBufCodecs.java:670-684`: `VarInt.read`/`VarInt.write`).
//!   So the payload is one VarInt: 0 = MAIN_HAND, 1 = OFF_HAND.
//! - **Sole send site** `server/level/ServerPlayer.java:1582-1590`
//!   `openItemGui(itemStack, hand)`: gate `itemStack.has(DataComponents
//!   .WRITTEN_BOOK_CONTENT)`; inside the gate `WrittenBookContent.resolveForItem
//!   (…)` and, if it resolves, `containerMenu.broadcastChanges()`; then
//!   `this.connection.send(new ClientboundOpenBookPacket(hand))`.
//!   `this.connection` is the acting player only — never watchers. Grep over
//!   `unz/` for `ClientboundOpenBookPacket(` / `new ClientboundOpenBook` finds
//!   this single construction site (plus the registry/listener/protocol refs).
//! - Callers of `openItemGui`: `world/item/WrittenBookItem.java:16-21` and
//!   `world/item/WritableBookItem.java:16-21`, both `use → player
//!   .openItemGui(itemStack, hand)`. A written book carries
//!   `WRITTEN_BOOK_CONTENT` (`core/component/DataComponents.java:288`
//!   `register("written_book_content", …)`), so the gate passes and the packet
//!   is sent. A writable book carries `WRITABLE_BOOK_CONTENT`
//!   (`DataComponents.java:285`), **not** `WRITTEN_BOOK_CONTENT`, so the gate
//!   is false and **no** packet is sent for a writable book.
//!
//! ### Serverbound EditBook (wire id 0x18)
//! - `network/protocol/game/ServerboundEditBookPacket.java:12-26` — record
//!   `(int slot, List<String> pages, Optional<String> title)`; codec order:
//!   `ByteBufCodecs.VAR_INT` slot, `stringUtf8(1024).apply(list(100))` pages
//!   (VarInt count then each `stringUtf8(1024)` = VarInt-length-prefixed UTF-8;
//!   `ByteBufCodecs.java:459-490` collection, `:305` stringUtf8), then
//!   `stringUtf8(32).apply(optional)` title (`ByteBufCodecs.java:441-457`:
//!   boolean present flag, then the string iff present). Registered
//!   `GamePacketTypes.java` (`serverbound/minecraft:edit_book`); wire id 0x18
//!   (serverbound chain order `GameProtocols.java:63`; `generated/ids.rs:247`).
//! - Handler `server/network/ServerGamePacketListenerImpl.java:1108-1127`
//!   `handleEditBook`: gate `Inventory.isHotbarSlot(slot) || slot == 40`
//!   (`world/entity/player/Inventory.java:118-120`: `slot >= 0 && slot < 9`;
//!   40 = off-hand). Contents = `[title?] + pages`. If `title` present →
//!   `signBook(title, pages[1..], slot)`; else → `updateBookContents(pages,
//!   slot)`. Both run through `filterTextPacket(…).thenAcceptAsync(…, server)`.
//! - `signBook` (`ServerGamePacketListenerImpl.java:1140-1153`): gate
//!   `carried.has(DataComponents.WRITABLE_BOOK_CONTENT)`; on pass
//!   `carried.transmuteCopy(Items.WRITTEN_BOOK)`, remove
//!   `WRITABLE_BOOK_CONTENT`, set `WRITTEN_BOOK_CONTENT(title, player name,
//!   generation 0, pages, filtered=true)`, then `inventory.setItem(slot,
//!   writtenBook)`. Net effect: the slot's item id changes writable_book →
//!   written_book.
//! - `updateBookContents` (`ServerGamePacketListenerImpl.java:1129-1138`):
//!   gate `carried.has(WRITABLE_BOOK_CONTENT)`; on pass set
//!   `WRITABLE_BOOK_CONTENT(pages)` (item id unchanged).
//!
//! ### DeleteChat scoping finding (CB wire id 0x1f) — NO SERVER SENDER IN 26.3
//! - `network/protocol/game/ClientboundDeleteChatPacket.java:9-21` — record
//!   `(MessageSignature.Packed messageSignature)`; registered
//!   `GamePacketTypes.java:40` (`createClientbound("delete_chat")`); wire id
//!   0x1f (`GameProtocols.java:68` order; `generated/ids.rs:107`); client
//!   handler `ClientGamePacketListener.java:48` `handleDeleteChat`.
//! - **Exhaustive grep** over `unz/` for `ClientboundDeleteChatPacket(`,
//!   `new ClientboundDeleteChat`, and `CLIENTBOUND_DELETE_CHAT` returns ONLY
//!   the registry (`GamePacketTypes`/`GameProtocols`), the packet class itself,
//!   and the client listener interface. **No server/common code constructs or
//!   sends `ClientboundDeleteChatPacket`.** In 26.3 the dedicated server never
//!   emits DeleteChat, so there is NO server→client wire contract to assert.
//!   Per the task contingency ("if the memo item … refers to something 26.3
//!   does not have, scope to the nearest unz-backed chat-lifecycle contract and
//!   say so explicitly"): the nearest chat-lifecycle contracts that DO exist in
//!   `unz/` (unsigned chat broadcast `handleChat`→`broadcastChatMessage`,
//!   `handleChatAck`, `handleChatSessionUpdate`→INITIALIZE_CHAT /
//!   `EXPIRED_PROFILE_PUBLIC_KEY`) are already owned by the world area
//!   (`world/edge_session_chat.rs`, see DEDUP) and the valid-key chat-session
//!   branch is crypto-masked on the harness synthetic transport (no Mojang
//!   session key) and offline-ignored on the reference profile. DeleteChat
//!   itself is therefore recorded as an **absence finding**, not a wire test:
//!   asserting "no 0x1f ever arrives" would be an empty-event-list exclusion
//!   that AUTHORING.md §6 forbids as proof, and would pass vacuously on every
//!   backend. No delete-chat test is authored here.
//!
//! ## DEDUP (read-only)
//! - No existing test anywhere references `open_book`/`edit_book`/`delete_chat`
//!   (grep over the copy: zero test hits; only `generated/ids.rs` constants).
//! - Chat coverage lives in `world/edge_session_chat.rs` (length/character
//!   boundaries, unsigned wire, last-seen, visibility, spam, malformed chat
//!   session key) and `world/edge_session_msg.rs`; none touches books. The
//!   book surface added here is non-overlapping.
//!
//! ## SETUP NOTE (authoring diagnosis, read-only — SmolMC gaps)
//! - **CB OpenBook emitter: ABSENT.** SmolMC handles SB `use_item` (0x43) via
//!   `wire::pvp::decode` → `Action::Use` (`crates/protocol-777/src/pvp.rs:262`),
//!   dispatched in `crates/sessions/src/replication/combat.rs:8364` (bucket /
//!   armor / shield / bow / crossbow branches only). There is NO book branch and
//!   no `openItemGui` equivalent, so using ANY held item — including a written
//!   book — emits no CB 0x3b. (SmolMC does have an item-component system, used
//!   elsewhere e.g. `crafting/semantics.rs`; the gap is the absent use-book
//!   branch, not components.) Expected result: RED (MISSING).
//! - **SB EditBook handler: ABSENT.** SmolMC `play::decode`
//!   (`crates/protocol-777/src/play.rs:80-247`) has no 0x18 arm and
//!   `wire::pvp::decode` returns `Ok(None)` for it (`pvp.rs:295` `_ => return
//!   Ok(None)`), so 0x18 falls to the play default `_ => Err(UnexpectedPacket)`
//!   (`play.rs:243`) → `crates/sessions/src/lib.rs:3723-3743` closes the
//!   connection with NO disconnect packet. Expected result: RED (the connection
//!   closes instead of signing/ignoring).
//!
//! ## STOCK WITNESS — SKIPPED (rationale)
//! The stock capture path would need `/give @s minecraft:written_book` to carry
//! a default `written_book_content` component so `openItemGui`'s
//! `has(WRITTEN_BOOK_CONTENT)` gate passes. The item definition that grants
//! that default lives in the jar datapack, NOT in `unz/` (no
//! `unz/data/minecraft/items/written_book.json`; `find unz -type d -name items`
//! is empty), so the stock precondition cannot be pinned from `unz/` alone
//! (AUTHORING.md §1 firewall). The CB OpenBook contract itself (send site,
//! gate, recipient, codec) is fully `unz/`-cited above; stock confirmation is
//! deferred rather than authored on an unverifiable datapack default.
//!
//! ## UNCOVERED BRANCHES (declared, not tested)
//! - `openItemGui` inner `resolveForItem` → `broadcastChanges` sub-branch
//!   (`ServerPlayer.java:1585-1587`): needs a written book carrying an
//!   unresolved generator-map component; not reachable through a plain fixture.
//! - `updateBookContents` page-level effect (`ServerGamePacketListenerImpl
//!   .java:1129-1138`): the item id is unchanged and SmolMC items carry no
//!   components, so page text is not observable without item-NBT decoding. The
//!   no-title branch is exercised only as far as "connection stays healthy,
//!   slot remains writable_book" would allow on a correct server.
//! - `signBook` `FilteredText`/chat-filtering path (`isTextFilteringEnabled`,
//!   `filterTextPacket` async filter): server-default filtering off.
//! - Off-hand (`hand == 1`) CB OpenBook is covered by the field test below;
//!   off-hand stock capture is not (same datapack constraint).
//!
//! All tests are Awaiting validation. Expected SmolMC result today: every book
//! assertion is RED (MISSING emitter / ABSENT handler) and kept as a defect
//! report. Mutation/negative controls in a throwaway copy prove sensitivity.

use crate::vanilla_likeness::harness::codec::{Rd, Wr};
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// Local `ServerboundEditBookPacket` encoder (AUTHORING.md §4: the harness has
/// no SB book encoder). Codec per `ServerboundEditBookPacket.java:15`:
/// `VAR_INT` slot, `stringUtf8(1024).list(100)` pages (VarInt count + each
/// VarInt-length-prefixed UTF-8), `stringUtf8(32).optional` title (boolean
/// present flag, then the string iff present). Wire id 0x18.
fn sb_edit_book(slot: i32, pages: &[&str], title: Option<&str>) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::EDIT_BOOK);
    w.varint(slot);
    w.varint(pages.len() as i32);
    for page in pages {
        w.string(page);
    }
    w.bool(title.is_some());
    if let Some(t) = title {
        w.string(t);
    }
    w.finish()
}

/// Local decoder for the `ClientboundOpenBookPacket` payload (harness keeps
/// unlisted ids as `Cb::Other` with `Event.raw`): one `InteractionHand` VarInt
/// (`ClientboundOpenBookPacket.java:12` + `InteractionHand.java:16` +
/// `ByteBufCodecs.java:670-684`). Returns 0 = MAIN_HAND, 1 = OFF_HAND.
fn decode_open_book(raw: &[u8]) -> i32 {
    let mut r = Rd::new(raw);
    let hand = r.varint().expect("open_book hand varint");
    r.finish().expect("open_book payload fully consumed");
    hand
}

/// CB OpenBook rows (id 0x3b) in arrival order, each decoded to its hand id.
fn open_book_hands(ev: &[Event]) -> Vec<i32> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::OPEN_BOOK)
        .map(|e| decode_open_book(&e.raw))
        .collect()
}

/// Item name currently mirrored in `client` inventory menu `slot`.
fn inv_item(client: &Client, slot: usize) -> String {
    client.st().inventory[slot].name().to_owned()
}

/// Vanilla: using a written book opens the book GUI for the acting player only,
/// echoing the interaction hand.
///
/// VANILLA: `world/item/WrittenBookItem.java:16-21` `use` →
/// `server/level/ServerPlayer.java:1582-1590` `openItemGui`: the held written
/// book `has(WRITTEN_BOOK_CONTENT)` (`DataComponents.java:288`) →
/// `this.connection.send(new ClientboundOpenBookPacket(hand))`
/// (`ClientboundOpenBookPacket.java:12`, hand VarInt 0 = MAIN_HAND,
/// `InteractionHand.java:11-16`). Sole send site; recipient is the acting
/// player's own connection.
/// PATH: fixture written_book in hotbar 0 (menu slot 36) → select slot 0 →
///   SB use_item(hand=0) → WrittenBookItem.use → openItemGui → connection.send.
/// EXPECT: A receives exactly one CB 0x3b decoding to hand 0 (MAIN_HAND); peer
///   B receives none.
/// WHY: recipient rule is `this.connection` (actor only); watchers get nothing.
///   hand 0 because `use_item` hand=0 maps to MAIN_HAND.
/// DETECTS: missing emitter (SmolMC today), editor broadcast to watchers, wrong
///   hand id, packet sent twice per use, packet sent for a non-book.
/// LIMITS: SmolMC has no book branch in `Action::Use`
///   (`replication/combat.rs:8364` — bucket/armor/shield/bow/crossbow only) and
///   no `openItemGui` equivalent, so using a written book emits nothing; the
///   fixture represents the written book by item id (SmolMC cannot express the
///   `WRITTEN_BOOK_CONTENT` component through `fixture_inventory`, moot while
///   the emitter is absent); expected RED (MISSING). Stock witness skipped
///   (datapack default not pinnable from `unz/`; module doc).
#[tokio::test(start_paused = true)]
async fn open_book_written_book_use_sends_open_book_to_actor() {
    let server = Server::start(Spec::survival()).await;
    let a = server.join("A").await;
    let b = server.join("B").await;
    server.tick(2).await;
    server
        .fixture_inventory(&a, &[(36, "written_book", 1)])
        .await;
    server.tick(1).await;
    let m_a = a.mark();
    let m_b = b.mark();
    a.send(out::set_carried_item(0));
    a.send(out::use_item(0, 1, 0.0, 0.0));
    server.tick(6).await;
    let ev_a = a.events_since(m_a);
    let ev_b = b.events_since(m_b);
    let hands = open_book_hands(&ev_a);
    assert_eq!(
        hands,
        vec![0],
        "actor using a written book (main hand) must receive exactly one \
         OpenBook(hand=MAIN_HAND=0); got {hands:?}\n{}",
        fmt_events(&ev_a)
    );
    let b_hands = open_book_hands(&ev_b);
    assert!(
        b_hands.is_empty(),
        "peer B must receive no OpenBook (actor-only recipient); got {b_hands:?}\n{}",
        fmt_events(&ev_b)
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// Vanilla: the OpenBook hand field echoes OFF_HAND when the book is used from
/// the off hand.
///
/// VANILLA: `ServerPlayer.java:1582-1590` sends `ClientboundOpenBookPacket
/// (hand)` with the hand the use came from; `use_item` hand=1 is OFF_HAND
/// (`world/InteractionHand.java:13` OFF_HAND id 1; `ByteBufCodecs.java:670-684`
/// VarInt). SmolMC `Action::Use` maps hand=1 to inventory slot 45
/// (`replication/combat.rs:8369-8373`).
/// PATH: fixture written_book in off-hand (menu slot 45) → SB use_item(hand=1)
///   → openItemGui(off-hand) → OpenBook(hand=1).
/// EXPECT: A receives exactly one CB 0x3b decoding to hand 1 (OFF_HAND).
/// WHY: the codec echoes the InteractionHand; off-hand use carries id 1.
/// DETECTS: hardcoded MAIN_HAND, swapped hand ids, missing emitter.
/// LIMITS: SmolMC-only (no backend-agnostic off-hand give; stock datapack
///   constraint as above). Expected RED (MISSING emitter).
#[tokio::test(start_paused = true)]
async fn open_book_off_hand_use_echoes_off_hand() {
    let server = Server::start(Spec::survival()).await;
    let a = server.join("A").await;
    server.tick(2).await;
    server
        .fixture_inventory(&a, &[(45, "written_book", 1)])
        .await;
    server.tick(1).await;
    let m = a.mark();
    a.send(out::use_item(1, 1, 0.0, 0.0));
    server.tick(6).await;
    let ev = a.events_since(m);
    let hands = open_book_hands(&ev);
    assert_eq!(
        hands,
        vec![1],
        "off-hand written-book use must send OpenBook(hand=OFF_HAND=1); got \
         {hands:?}\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// Vanilla: a writable book use sends NO OpenBook, while a written book use in
/// the same scenario does (the control makes the negative non-vacuous).
///
/// VANILLA: `ServerPlayer.openItemGui` gate is `has(WRITTEN_BOOK_CONTENT)`
/// (`ServerPlayer.java:1584`). A writable book carries `WRITABLE_BOOK_CONTENT`
/// (`DataComponents.java:285`), not `WRITTEN_BOOK_CONTENT`, so `WritableBookItem
/// .use` → `openItemGui` sends nothing; a written book passes the gate and
/// sends 0x3b.
/// PATH: fixture writable_book hotbar 0 → use → no 0x3b; then fixture
///   written_book hotbar 0 → use → one 0x3b (control).
/// EXPECT: after the writable-book use, A has zero CB 0x3b; after the written
///   -book control use, A has exactly one CB 0x3b (hand 0).
/// WHY: the gate distinguishes the two book items; the control proves the use
///   path and observer are alive in this very scenario.
/// DETECTS: emitter firing for writable books (gate inverted), emitter dead for
///   written books too (control would also fail), observer not seeing packets.
/// LIMITS: on SmolMC the writable-book negative is trivially satisfied (no
///   emitter at all) — the written-book CONTROL is what proves the surface;
///   expected RED on the control (MISSING emitter).
#[tokio::test(start_paused = true)]
async fn open_book_is_not_sent_for_writable_book() {
    let server = Server::start(Spec::survival()).await;
    let a = server.join("A").await;
    server.tick(2).await;
    // Negative: writable book must NOT open the book GUI.
    server
        .fixture_inventory(&a, &[(36, "writable_book", 1)])
        .await;
    server.tick(1).await;
    let m = a.mark();
    a.send(out::set_carried_item(0));
    a.send(out::use_item(0, 1, 0.0, 0.0));
    server.tick(6).await;
    let writable_hands = open_book_hands(&a.events_since(m));
    assert!(
        writable_hands.is_empty(),
        "a writable book use must send no OpenBook; got {writable_hands:?}\n{}",
        fmt_events(&a.events_since(m))
    );
    // Positive control: a written book MUST open it.
    server
        .fixture_inventory(&a, &[(36, "written_book", 1)])
        .await;
    server.tick(1).await;
    a.send(out::use_item(0, 2, 0.0, 0.0));
    server.tick(6).await;
    let written_hands = open_book_hands(&a.events_since(m));
    assert_eq!(
        written_hands,
        vec![0],
        "control: written-book use must send OpenBook(hand=0); got {written_hands:?}\n{}",
        fmt_events(&a.events_since(m))
    );
    a.assert_healthy();
}

/// Vanilla: an `edit_book` with a title signs the writable book into a written
/// book in the same slot.
///
/// VANILLA: `ServerGamePacketListenerImpl.java:1108-1127` `handleEditBook`:
/// slot 0 is a hotbar slot (`Inventory.java:118-120`), title present →
/// `signBook` (`:1140-1153`): the carried writable book `has(WRITABLE_BOOK
/// _CONTENT)` → `transmuteCopy(Items.WRITTEN_BOOK)`, remove
/// `WRITABLE_BOOK_CONTENT`, set `WRITTEN_BOOK_CONTENT(title, name, 0, pages,
/// true)`, `inventory.setItem(slot, writtenBook)`. Net observable: menu slot 0
/// (hotbar) item id becomes `written_book`.
/// PATH: fixture writable_book hotbar 0 (menu slot 36) → SB edit_book(slot=0,
///   pages=["page one"], title=Some("Title")) → signBook → setItem(36).
/// EXPECT: after an authoritative inventory resync, menu slot 36 is
///   `written_book` (not `writable_book`, not air).
/// WHY: signBook transmutes the stack in place; the slot keeps count 1 and the
///   written_book item id.
/// DETECTS: missing handler (SmolMC closes the connection on 0x18), signing
///   into the wrong slot, leaving the writable book unchanged, converting to
///   the wrong item.
/// LIMITS: SmolMC has no 0x18 handler — `play::decode` default
///   `UnexpectedPacket` (`play.rs:243`) closes the connection
///   (`lib.rs:3723-3743`), so the mirror never updates; expected RED. The
///   inventory resync uses the established stale-stateId `refresh` path.
#[tokio::test(start_paused = true)]
async fn edit_book_with_title_signs_writable_book() {
    let server = Server::start(Spec::survival()).await;
    let a = server.join("A").await;
    server.tick(2).await;
    server
        .fixture_inventory(&a, &[(36, "writable_book", 1)])
        .await;
    server.tick(1).await;
    assert_eq!(
        inv_item(&a, 36),
        "writable_book",
        "fixture precondition: hotbar 0 must hold a writable book"
    );
    a.send(sb_edit_book(0, &["page one"], Some("Title")));
    server.tick(6).await;
    // Force an authoritative whole-inventory resync, then read the slot.
    let stale = a.st().inventory_state.wrapping_add(1);
    a.send(out::container_click(
        0,
        stale,
        -1,
        0,
        out::PICKUP,
        &[],
        None,
    ));
    server.tick(2).await;
    let item = inv_item(&a, 36);
    let closed = a.st().closed.clone();
    assert_eq!(
        item, "written_book",
        "signing a titled edit_book must turn the writable book into a written \
         book in slot 0; got {item:?} (connection closed={closed:?})"
    );
    a.assert_healthy();
}

/// Vanilla: an `edit_book` aimed at a non-hotbar, non-off-hand slot is silently
/// ignored — the connection stays up and the inventory is untouched.
///
/// VANILLA: `ServerGamePacketListenerImpl.java:1110-1112` — the whole handler
/// body is gated on `Inventory.isHotbarSlot(slot) || slot == 40`
/// (`Inventory.java:118-120`: 0..=8). Slot 9 satisfies neither, so nothing runs:
/// no sign, no content update, no disconnect, no sync.
/// PATH: fixture writable_book hotbar 0 (menu slot 36) → SB edit_book(slot=9,
///   pages=["x"], title=None) → gate false → no-op.
/// EXPECT: A stays connected (healthy) and menu slot 36 remains `writable_book`.
/// WHY: the slot gate is the only validation; an out-of-gate slot is a silent
///   no-op, not a protocol fault.
/// DETECTS: handler rejecting/disconnecting on an out-of-gate slot (SmolMC
///   closes on ANY 0x18), handler acting on an invalid slot, inventory drift.
/// LIMITS: SmolMC has no 0x18 handler and closes the connection on the packet
///   regardless of slot (`play.rs:243` → `lib.rs:3723-3743`); the `assert_healthy`
///   is the discriminating row (vanilla accepts silently), expected RED.
#[tokio::test(start_paused = true)]
async fn edit_book_at_non_hotbar_slot_is_silently_ignored() {
    let server = Server::start(Spec::survival()).await;
    let a = server.join("A").await;
    server.tick(2).await;
    server
        .fixture_inventory(&a, &[(36, "writable_book", 1)])
        .await;
    server.tick(1).await;
    let m = a.mark();
    a.send(sb_edit_book(9, &["x"], None));
    server.tick(6).await;
    let item = inv_item(&a, 36);
    assert_eq!(
        item, "writable_book",
        "an out-of-gate edit_book slot must not change the inventory; got {item:?}"
    );
    let _ = m;
    a.assert_healthy();
}
