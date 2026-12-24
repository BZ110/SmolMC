//! Map data (`ClientboundMapItemDataPacket`) and tab-list player-info
//! (`ClientboundPlayerInfoUpdatePacket`) parity. Status: every test is
//! NEWLY AUTHORED and AWAITING INDEPENDENT VALIDATION.
//!
//! VANILLA SOURCES (paths relative to `unz/net/minecraft/`):
//!
//! MAP DATA —
//! - `network/protocol/game/ClientboundMapItemDataPacket.java:17-19`: record
//!   `(MapId mapId, byte scale, boolean locked, Optional<List<MapDecoration>>
//!   decorations, Optional<MapPatch> colorPatch)`; codec = MapId VAR_INT
//!   (`world/level/saveddata/maps/MapId.java:21`), BYTE scale, BOOL locked,
//!   optional list of `MapDecoration` (`.../MapDecoration.java:15`: holder
//!   registry VAR_INT type — raw id, `MapDecorationType.java:15` — BYTE x,
//!   BYTE y, BYTE rot, optional component name; ctor masks rot & 15 at
//!   `:21-23`), optional `MapPatch` (`MapItemSavedData.java:575-590`: BYTE
//!   width with 0 = absent, else BYTE height, BYTE startX, BYTE startY,
//!   varint-length color bytes). Registered `CLIENTBOUND_MAP_ITEM_DATA`
//!   (`GamePacketTypes.java:58`); harness id `0x34`
//!   (`generated/ids.rs` play_cb::MAP_ITEM_DATA) — untyped in the harness,
//!   decoded here from `Event.raw` (AUTHORING §4).
//! - The ONLY send sites in `unz/` (tree-wide grep):
//!   `server/level/ServerPlayer.java:829-841` `synchronizeSpecialItemUpdates`
//!   — called from `doTick`'s inventory loop (`:766-772`) for every non-empty
//!   inventory item — sends `MapItemSavedData.getUpdatePacket(mapId, this)`
//!   (`MapItemSavedData.java:350-354`) to the HOLDER'S OWN connection only;
//!   and `server/level/ServerEntity.java:111-137` (ItemFrame path, every
//!   10 ticks, per registered holder — NOT covered here: setup needs a
//!   framed map, see "Not covered").
//!   `HoldingPlayer.nextUpdatePacket` (`MapItemSavedData.java:526-546`):
//!   patch when `dirtyData`, decorations when `dirtyDecorations && tick++ % 5
//!   == 0`, else null (no packet). The `HoldingPlayer` ctor (`:500-508`)
//!   starts `dirtyData` with the FULL 0..127 range, so the first packet of a
//!   holder carries the whole 128x128 patch (`createPatch` `:510-524`).
//! - Creation: `world/item/EmptyMapItem.java:20-41` `use` (server side):
//!   `consume(1)`, `MapItem.create(serverLevel, player.getBlockX(),
//!   player.getBlockZ(), (byte) 0, true, false)`; when the held stack became
//!   empty it returns `SUCCESS.heldItemTransformedTo(map)` and
//!   `ServerPlayerGameMode.useItem:353-368` puts the new stack in the hand
//!   (`setItemInHand`). `MapItem.create` → `applyNewSavedData` →
//!   `createNewSavedData` (`MapItem.java:45-74`) assigns
//!   `ServerLevel.getFreeMapId` (`ServerLevel.java:1536-1538`) =
//!   `MapIndex.getNextMapId` (`MapIndex.java:21-34`: starts at -1, pre-
//!   increments) → the FIRST map of a fresh world is id 0.
//!   `MapItemSavedData.createFresh` (`:135-143`): size = 128 << scale;
//!   areaX = floor((originX + 64) / size); centerX = areaX * size + size/2 - 64
//!   (= areaX * 128 for scale 0); colors all zero; locked = false;
//!   trackingPosition = true.
//! - Filling: `MapItem.inventoryTick` (`:297-312`): every tick for a player's
//!   items → `tickCarriedBy` (registers the holder — `getHoldingPlayer`
//!   `:372-382` — and adds the PLAYER map decoration for each holder in the
//!   same dimension while `trackingPosition`, `:190-193`); when `!locked` and
//!   the slot is HAND, `update` (`:76-201`) paints terrain colors around the
//!   player (radius = 128/scale, halved under a ceiling, `:83-87`; columns
//!   gated by `(imgX & 15) == (step & 15)` with `step` incremented per tick,
//!   `:91,96-97`) and only changed pixels dirty (`updateColor` `:445-454` →
//!   `setColorsDirty` `:356-366` → `markColorsDirty` `:548-562`).
//!   Order inside one tick: `Player.aiStep` → `Inventory.tick`
//!   (`world/entity/player/Player.java:445-451`,
//!   `Inventory.java:237` — selected slot gets MAINHAND) runs BEFORE
//!   `ServerPlayer.doTick`'s sync loop, so the first packet already contains
//!   the first fill.
//! - Decoration geometry: `addDecoration` (`:269-294`): scaling = 1 << scale;
//!   xDelta = (float)(xPos - centerX) / scaling; `clampMapCoordinate`
//!   (`:344-348`): <= -63 → -128, >= 63 → 127, else
//!   `(byte)(int)((double)(delta * 2.0F) + 0.5D)` (Java truncation);
//!   `calculateRotation` (`:319-329`): non-nether →
//!   `(byte)(int)((yRot < 0 ? yRot - 8 : yRot + 8) * 16.0 / 360.0)`.
//!   PLAYER is the FIRST registered decoration type
//!   (`MapDecorationTypes.java:12`) → raw registry id 0.
//! - A `filled_map` WITHOUT a `map_id` component has no saved data
//!   (`MapItem.getSavedData` `:58-66` returns null) → `inventoryTick` skips
//!   everything (`:298-300`) and `synchronizeSpecialItemUpdates` skips the
//!   packet (`ServerPlayer.java:831-833`): NO MapItemData, ever.
//!
//! TAB LIST —
//! - `network/protocol/game/ClientboundPlayerInfoUpdatePacket.java`: actions
//!   ADD_PLAYER(0), INITIALIZE_CHAT(1), UPDATE_GAME_MODE(2), UPDATE_LISTED(3),
//!   UPDATE_LATENCY(4), UPDATE_DISPLAY_NAME(5), UPDATE_LIST_ORDER(6),
//!   UPDATE_HAT(7) (`:119-159`); the action set is written as a fixed bit set
//!   of ceil(8/8) = 1 raw byte (`FriendlyByteBuf.java:121-130,561-570`), and
//!   each entry writes its UUID then the selected fields in action-ordinal
//!   order (`:52-85`). `Entry(ServerPlayer)` (`:112-117`): listed true,
//!   latency `connection.latency()`, game mode, `getTabListDisplayName()`
//!   (`ServerPlayer.java:2143`: null), hat, `getTabListOrder()` (`:2147`: 0),
//!   chat session null until the client sends one.
//! - `server/players/PlayerList.java:505-511` `tick`: `++sendAllPlayerInfoIn
//!   > 600` (field default 0, `:134`) broadcasts UPDATE_LATENCY for ALL
//!   `this.players` and resets — called every server tick from
//!   `MinecraftServer.tickChildren:1236`. `broadcastAll` (`:513-522`)
//!   iterates `players` = `Lists.newArrayList()` (`:121`): INSERTION (login)
//!   order, no dimension filter. First broadcast at server tick 601, then
//!   every 601 ticks.
//! - UPDATE_LISTED / UPDATE_DISPLAY_NAME / UPDATE_LIST_ORDER have NO
//!   standalone send site in 26.3 (tree-wide grep): they only appear inside
//!   `createPlayerInitializing` (`:46-50`). INITIALIZE_CHAT standalone
//!   (`ServerGamePacketListenerImpl.java:2502`) belongs to the chat slice.
//!   UPDATE_GAME_MODE (`ServerPlayerGameMode.java:66-86`) and UPDATE_HAT
//!   (`ServerGamePacketListenerImpl.java:2408-2417`) are covered by
//!   `world/edge_social_tablist.rs` (dedup below) and are NOT re-tested here.
//! - `ClientboundTabListPacket` (header/footer) is registered
//!   (`GamePacketTypes.java:123`, id 0x7d) but has NO server send site in
//!   26.3 (tree-wide grep) — nothing to assert; recorded under "Not covered".
//!
//! DEDUP (read-only inspection): `world/edge_social_tablist.rs` covers the
//! join initializing rosters/mask/defaults, the UPDATE_GAME_MODE broadcast
//! (incl. unchanged-mode silence), the UPDATE_HAT toggle (incl. unrelated
//! skin parts), the SB change-game-mode permission rows, rejoin game mode,
//! and the 601-tick latency period (uuids SORTED before comparison, mask and
//! entry order not asserted, no late joiner). `world/edge_session_playerlist.rs`
//! covers join announcements, PlayerInfoRemove ordering on quit, and
//! initializing defaults. `protocol/join.rs` (JOIN-05) pins the join
//! initializing mask; `protocol/state_transitions.rs` pins PlayerInfoUpdate
//! before AddEntity. This slice adds: the whole MAP DATA surface (no existing
//! coverage anywhere — scout memo `SCOUT_PROTOCOL_PACKETS.md:126` "NONE"),
//! the latency broadcast's exact action mask, its LOGIN-ORDER entry sequence
//! (unsorted) and late-joiner inclusion.
//!
//! NOT COVERED (declared): ItemFrame-framed map broadcast
//! (`ServerEntity.java:111-137`) — needs a framed map with saved data;
//! `ClientboundTabListPacket` — no server sender exists in 26.3; cross-
//! dimension latency recipients (vanilla `PlayerList.players` is global while
//! SmolMC fans out per world instance, `replication/social.rs:1-7,121-126`) —
//! the dimension-travel rig lives in the world area (`edge_dims_support`),
//! out of this module's reach; UPDATE_LISTED/DISPLAY_NAME/LIST_ORDER
//! standalone sends — none exist in 26.3.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::{Component, out};
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::{self, play_cb as cb};

/// `ClientboundMapItemDataPacket` decoration entry (name always absent for
/// server-added PLAYER markers: `MapItemSavedData.addDecoration` passes
/// `name = null`, `:269-294`).
#[derive(Debug)]
struct Decoration {
    kind: i32,
    x: i8,
    y: i8,
    rot: i8,
}

/// `MapItemSavedData.MapPatch` (`MapItemSavedData.java:573-605`).
#[derive(Debug)]
struct Patch {
    start_x: u8,
    start_y: u8,
    width: u8,
    height: u8,
    colors: Vec<u8>,
}

/// One decoded `ClientboundMapItemDataPacket` plus the bytes consumed (the
/// vanilla decoder rejects trailing bytes, so tests assert
/// `consumed == raw.len()`).
#[derive(Debug)]
struct MapData {
    map_id: i32,
    scale: u8,
    locked: bool,
    decorations: Option<Vec<Decoration>>,
    patch: Option<Patch>,
    consumed: usize,
}

/// Decode from `ClientboundMapItemDataPacket.STREAM_CODEC`
/// (`ClientboundMapItemDataPacket.java:19`) + `MapDecoration.java:15` +
/// `MapItemSavedData.MapPatch` (`:575-590`).
fn decode_map_data(raw: &[u8]) -> MapData {
    let mut r = Rd::new(raw);
    let map_id = r.varint().expect("map id: MapId VAR_INT (MapId.java:21)");
    let scale = r
        .u8()
        .expect("scale: BYTE (ClientboundMapItemDataPacket.java:19)");
    let locked = r.bool().expect("locked: BOOL (:19)");
    let decorations = if r.bool().expect("decorations: Optional presence (:19)") {
        let n = r
            .varint()
            .expect("decoration list size (ByteBufCodecs.list)");
        let mut v = Vec::new();
        for _ in 0..n {
            let kind = r
                .varint()
                .expect("decoration type: holder registry VAR_INT (MapDecorationType.java:15)");
            let x = r.u8().expect("decoration x byte");
            let y = r.u8().expect("decoration y byte");
            let rot = r.u8().expect("decoration rot byte");
            if r.bool()
                .expect("decoration name optional (MapDecoration.java:15)")
            {
                panic!(
                    "decoration name present: vanilla PLAYER markers carry name = null (MapItemSavedData.addDecoration :269-294)"
                );
            }
            v.push(Decoration {
                kind,
                x: x as i8,
                y: y as i8,
                rot: rot as i8,
            });
        }
        Some(v)
    } else {
        None
    };
    let width = r
        .u8()
        .expect("patch width byte (0 = absent, MapItemSavedData.java:577-590)");
    let patch = if width != 0 {
        let height = r.u8().expect("patch height");
        let start_x = r.u8().expect("patch startX");
        let start_y = r.u8().expect("patch startY");
        let len = r
            .varint()
            .expect("patch color length (writeByteArray varint)");
        let colors = r.take(len.max(0) as usize).expect("patch colors").to_vec();
        Some(Patch {
            start_x,
            start_y,
            width,
            height,
            colors,
        })
    } else {
        None
    };
    MapData {
        map_id,
        scale,
        locked,
        decorations,
        patch,
        consumed: raw.len() - r.remaining(),
    }
}

/// One decoded `ClientboundPlayerInfoUpdatePacket` entry. Only the fields
/// this module asserts are kept (uuid always; latency/order for the tab-list
/// rows); other action fields are consumed to keep the byte accounting exact.
#[derive(Debug, Default)]
struct InfoEntry {
    uuid: [u8; 16],
    latency: Option<i32>,
    order: Option<i32>,
}

/// One decoded `ClientboundPlayerInfoUpdatePacket`.
#[derive(Debug)]
struct InfoUpdate {
    actions: u8,
    entries: Vec<InfoEntry>,
    consumed: usize,
}

/// Decode from `ClientboundPlayerInfoUpdatePacket` `write`/`entryCodec`
/// (`:52-85`): 1-byte fixed action bit set (`FriendlyByteBuf.java:561-570`,
/// 8 actions = 1 byte; bit i = action ordinal i, `:119-159`), varint entry
/// count, then per entry UUID + selected fields in ordinal order.
fn decode_info(raw: &[u8]) -> InfoUpdate {
    let mut r = Rd::new(raw);
    let actions = r
        .u8()
        .expect("player info action bit set (FriendlyByteBuf.writeFixedBitSet :561-570)");
    let n = r.varint().expect("player info entry count");
    let mut entries = Vec::new();
    for _ in 0..n {
        let mut e = InfoEntry {
            uuid: r.uuid().expect("entry profile id"),
            ..Default::default()
        };
        if actions & 0x01 != 0 {
            // ADD_PLAYER: name + properties (ByteBufCodecs.PLAYER_NAME /
            // GAME_PROFILE_PROPERTIES, ClientboundPlayerInfoUpdatePacket.java:121-130).
            let _name = r.string().expect("profile name");
            let count = r.varint().expect("property count");
            for _ in 0..count {
                let _k = r.string().expect("property name");
                let _v = r.string().expect("property value");
                if r.bool().expect("property signature optional") {
                    let _s = r.string().expect("property signature");
                }
            }
        }
        if actions & 0x02 != 0 {
            // INITIALIZE_CHAT: nullable RemoteChatSession.Data (:131-134).
            if r.bool().expect("chat session presence") {
                let _id = r.uuid().expect("session id");
                let _expiry = r.i64().expect("key expiry");
                let k = r.varint().expect("key length");
                let _key = r.take(k.max(0) as usize).expect("key bytes");
                let s = r.varint().expect("signature length");
                let _sig = r.take(s.max(0) as usize).expect("signature bytes");
            }
        }
        if actions & 0x04 != 0 {
            let _mode = r.varint().expect("game mode (GameType id)");
        }
        if actions & 0x08 != 0 {
            let _listed = r.bool().expect("listed");
        }
        if actions & 0x10 != 0 {
            e.latency = Some(r.varint().expect("latency VAR_INT (:143-146)"));
        }
        if actions & 0x20 != 0 {
            // UPDATE_DISPLAY_NAME: nullable component (:147-150). Server
            // values are null (ServerPlayer.getTabListDisplayName, ServerPlayer.java:2143).
            if r.bool().expect("display name presence") {
                panic!(
                    "non-null tab-list display name: vanilla ServerPlayer.getTabListDisplayName is null (ServerPlayer.java:2143)"
                );
            }
        }
        if actions & 0x40 != 0 {
            e.order = Some(r.varint().expect("list order VAR_INT (:151-154)"));
        }
        if actions & 0x80 != 0 {
            let _hat = r.bool().expect("show hat");
        }
        entries.push(e);
    }
    InfoUpdate {
        actions,
        entries,
        consumed: raw.len() - r.remaining(),
    }
}

fn map_data_events(c: &Client, mark: usize) -> Vec<Event> {
    c.events_since(mark)
        .into_iter()
        .filter(|e| e.id == cb::MAP_ITEM_DATA)
        .collect()
}

fn info_updates(c: &Client, mark: usize) -> Vec<InfoUpdate> {
    c.events_since(mark)
        .iter()
        .filter(|e| e.id == cb::PLAYER_INFO_UPDATE)
        .map(|e| decode_info(&e.raw))
        .collect()
}

/// Latency-only broadcasts (`PlayerList.tick` rows): action set exactly
/// UPDATE_LATENCY (0x10).
fn latency_only(c: &Client, mark: usize) -> Vec<InfoUpdate> {
    info_updates(c, mark)
        .into_iter()
        .filter(|u| u.actions == 0x10)
        .collect()
}

/// `clampMapCoordinate` (`MapItemSavedData.java:344-348`): `<= -63` → -128,
/// `>= 63` → 127, else `(byte)(int)((double)(delta * 2.0F) + 0.5D)` — Java
/// truncates toward zero; the `& 15`-style byte wrap cannot trigger inside
/// `(-126, 126)`.
fn clamp_map_coordinate(delta: f32) -> i8 {
    if delta <= -63.0 {
        -128
    } else if delta >= 63.0 {
        127
    } else {
        let v = (delta * 2.0f32) as f64 + 0.5;
        v.trunc() as i32 as i8
    }
}

/// `calculateRotation` non-nether branch (`MapItemSavedData.java:319-329`)
/// plus the `MapDecoration` ctor's `rot & 15` (`MapDecoration.java:21-23`).
fn decoration_rot(yaw: f64) -> i8 {
    let adjusted = if yaw < 0.0 { yaw - 8.0 } else { yaw + 8.0 };
    let v = (adjusted * 16.0 / 360.0).trunc() as i32;
    (v as i8) & 15
}

/// `MapItemSavedData.createFresh` center for scale 0
/// (`MapItemSavedData.java:135-143`): size = 128; area = floor((origin + 64)
/// / size); center = area * size + size/2 - 64 = area * 128.
fn map_center_for(origin: i64) -> i64 {
    let area = ((origin + 64) as f64 / 128.0).floor();
    (area as i64) * 128
}

/// The PLAYER decoration a fresh `trackingPosition` map shows for its holder
/// at observed position/rotation: `MapItemSavedData.tickCarriedBy:190-193` →
/// `addDecoration:269-294` (scaling = 1 << 0 = 1) → `clampMapCoordinate` /
/// `calculateRotation` above. `MapDecorationTypes.PLAYER` is registration
/// index 0 (`MapDecorationTypes.java:12`).
fn expected_player_decoration(pos: [f64; 3], yaw: f64) -> Decoration {
    let center_x = map_center_for(pos[0].floor() as i64);
    let center_z = map_center_for(pos[2].floor() as i64);
    let delta_x = ((pos[0] - center_x as f64) as f32) / 1.0f32;
    let delta_z = ((pos[2] - center_z as f64) as f32) / 1.0f32;
    Decoration {
        kind: 0,
        x: clamp_map_coordinate(delta_x),
        y: clamp_map_coordinate(delta_z),
        rot: decoration_rot(yaw),
    }
}

/// Join A and B, freeze the stock server, and give A one item in hotbar 0.
async fn holder_watcher(b: &Backend, item: &str) -> (Client, Client) {
    let a = b.join("MapHolder").await;
    let watcher = b.join("MapWatcher").await;
    b.freeze().await;
    b.quiet().await;
    b.set_hotbar0(&a, "MapHolder", Some((item, 1))).await;
    b.quiet().await;
    (a, watcher)
}

/// VANILLA: `EmptyMapItem.use:20-41` (server side: consume the held map,
/// create a filled map at the player's block position, `heldItemTransformedTo`)
/// + `ServerPlayerGameMode.useItem:342-372` (`setItemInHand` with the
/// transformed stack) + `MapItem.applyNewSavedData:52-56` /
/// `MapIndex.getNextMapId:21-34` (first map of a fresh world is id 0) +
/// `DataComponents.MAP_ID` carried on the item (`MapItem.java:55`).
/// PATH: SB use_item (MAIN hand) → `handleUseItem` → `useItem` →
/// `EmptyMapItem.use` → `MapItem.create` → `setItemInHand` → container sync
/// to the holder.
/// EXPECT: the holder's menu slot 36 changes from `map` x1 to `filled_map`
/// x1 carrying the `map_id` component with value 0 within 2 ticks of the
/// use; the watcher never receives such a change (its inventory is untouched).
/// WHY: the empty map is consumed (count 1 → stack empty) so the transformed
/// branch (`EmptyMapItem.java:29-31`) applies; the map index starts at -1 and
/// pre-increments (`MapIndex.java:22,30`), so the first created map is id 0.
/// DETECTS: map creation not implemented (held item stays `map`), the item
/// transformed to something else, a missing/non-zero `map_id`, the transform
/// not synced to the holder.
/// LIMITS: hotbar 0 is the selected MAIN hand slot (join sends held slot 0);
/// fresh world per backend run (stock work dir is fresh per start,
/// `harness/stock.rs:29-30`); `map_id` decodes as the harness VarInt component
/// (`harness/packets.rs:396-399`).
async fn scenario_empty_map_use_transform(b: &Backend) {
    let (a, watcher) = holder_watcher(b, "map").await;
    let before = a.st().inventory[36].clone();
    assert_eq!(
        (before.name(), before.count),
        ("map", 1),
        "precondition: the empty map sits in the selected main-hand slot: {}",
        before.show()
    );
    let wm = watcher.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    b.quiet().await;
    b.tick(2).await;
    b.refresh_inventory(&a).await;
    let after = a.st().inventory[36].clone();
    assert_eq!(
        (after.name(), after.count),
        ("filled_map", 1),
        "the used empty map must transform in hand (EmptyMapItem.use:24-31 + \
         ServerPlayerGameMode.useItem:366-368): {}",
        after.show()
    );
    let map_id = vanilla::component_id("map_id");
    let id = after
        .components
        .iter()
        .find(|(c, _)| *c == map_id)
        .map(|(_, v)| match v {
            Component::VarInt(v) => *v,
            other => panic!("map_id must be a VarInt component, got {other:?}"),
        })
        .unwrap_or_else(|| {
            panic!(
                "the transformed filled_map must carry map_id (MapItem.java:55): {}",
                after.show()
            )
        });
    assert_eq!(
        id, 0,
        "first map of a fresh world is id 0 (MapIndex.java:22,30)"
    );
    assert!(
        map_data_events(&watcher, wm).is_empty(),
        "no map data goes to a non-holder"
    );
    a.assert_healthy();
    watcher.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn empty_map_use_transforms_held_stack_to_filled_map_with_map_id() {
    scenario_empty_map_use_transform(&Backend::smolmc(Spec::survival()).await).await;
}

#[tokio::test]
#[ignore = "needs the stock 26.3 reference server"]
async fn empty_map_use_transforms_held_stack_to_filled_map_with_map_id_stock() {
    scenario_empty_map_use_transform(&Backend::stock("smolmc-flat").await).await;
}

/// VANILLA: the full map-data chain — `EmptyMapItem.use` creates the saved
/// data (above), then within the SAME tick `Player.aiStep` →
/// `Inventory.tick:237` → `MapItem.inventoryTick:297-312` →
/// `tickCarriedBy:171-234` registers the holder (first registration creates a
/// `HoldingPlayer` with `dirtyData` over the full 0..127 range and
/// `dirtyDecorations`, `MapItemSavedData.java:500-508`) and adds the PLAYER
/// decoration (`:190-193`); `ServerPlayer.doTick`'s inventory loop
/// (`ServerPlayer.java:766-772`) → `synchronizeSpecialItemUpdates:829-841` →
/// `getUpdatePacket:350-354` → `nextUpdatePacket:526-546` sends the packet to
/// the HOLDER ONLY (the sole non-frame send site; `ServerEntity.java:111-137`
/// is the frame path and needs a framed map).
/// PATH: SB use_item → map created → next server tick aiStep(fill) then
/// doTick sync → CB 0x34 to the holder; zero copies to others.
/// EXPECT: within 2 ticks of the use the holder receives exactly one
/// `ClientboundMapItemDataPacket` with mapId 0, scale 0, locked false,
/// decorations = [PLAYER (type 0) at the clamped holder position with the
/// formula rotation and no name], colorPatch = the full 128x128 patch
/// (startX/startY 0, 16384 bytes — first `HoldingPlayer` dirties the whole
/// range); the packet consumes the whole frame; the watcher receives none.
/// WHY: `createPatch` (`:510-524`) copies `colors[startX + x + (startY + y)
/// * 128]` over the dirty bbox, which starts at the full 0..127; decoration
/// geometry per `clampMapCoordinate:344-348` / `calculateRotation:319-329`
/// computed from the OBSERVED position (the fixture only sets the
/// precondition).
/// DETECTS: no map-data packet (the expected SmolMC gap), wrong mapId/scale/
/// locked, missing/extra decorations, wrong decoration type/position/rotation,
/// a name on the marker, a partial or mis-sized first patch, a broadcast to
/// non-holders, trailing bytes.
/// LIMITS: fresh world → mapId 0; the burst may continue on following ticks
/// while `update` paints new columns (`step & 15` gate) — settled-silence is
/// asserted by the dedicated stability test; the watcher check uses the
/// holder's positive receipt as trigger evidence.
async fn scenario_map_data_packet_holder_only(b: &Backend) {
    let (a, watcher) = holder_watcher(b, "map").await;
    let am = a.mark();
    let wm = watcher.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    let t = b
        .until(&a, 10, "MapItemData for the holder after the use", |st| {
            st.events[am..].iter().any(|e| e.id == cb::MAP_ITEM_DATA)
        })
        .await;
    assert!(
        t <= 2,
        "the first map-data packet must arrive within 2 ticks of the use, took {t}"
    );
    let got = map_data_events(&a, am);
    assert_eq!(
        got.len(),
        1,
        "exactly one map-data packet so far: {}",
        fmt_events(&got)
    );
    let d = decode_map_data(&got[0].raw);
    assert_eq!(
        d.consumed,
        got[0].raw.len(),
        "the codec must consume the whole frame"
    );
    assert_eq!(d.map_id, 0, "mapId (MapIndex.java:22,30)");
    assert_eq!(d.scale, 0, "scale byte (EmptyMapItem.java:27 passes 0)");
    assert!(
        !d.locked,
        "locked (createFresh passes false, MapItemSavedData.java:142)"
    );
    let pos = a.position();
    let yaw = f64::from(a.st().rotation.0);
    let want = expected_player_decoration(pos, yaw);
    let decs = d.decorations.as_deref().unwrap_or_else(|| {
        panic!("decorations Optional must be present for a fresh holder (tick%5==0, :538)")
    });
    assert_eq!(
        decs.len(),
        1,
        "exactly the holder's PLAYER decoration: {decs:?}"
    );
    assert_eq!(
        (decs[0].kind, decs[0].x, decs[0].y, decs[0].rot),
        (want.kind, want.x, want.y, want.rot),
        "PLAYER decoration at the holder position (type 0 = MapDecorationTypes.PLAYER, \
         MapDecorationTypes.java:12): expected {want:?}, got {:?}",
        decs[0]
    );
    let patch = d.patch.as_ref().unwrap_or_else(|| {
        panic!("colorPatch must be present on the first packet (dirtyData from ctor, :503,529-531)")
    });
    assert_eq!(
        (
            patch.start_x,
            patch.start_y,
            patch.width,
            patch.height,
            patch.colors.len()
        ),
        (0, 0, 128, 128, 16384),
        "first patch covers the full map (HoldingPlayer ctor :500-508 + createPatch :510-524)"
    );
    assert!(
        map_data_events(&watcher, wm).is_empty(),
        "the watcher must not receive map data"
    );
    a.assert_healthy();
    watcher.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn map_data_packet_after_empty_map_use_goes_to_holder_only() {
    scenario_map_data_packet_holder_only(&Backend::smolmc(Spec::survival()).await).await;
}

#[tokio::test]
#[ignore = "needs the stock 26.3 reference server"]
async fn map_data_packet_after_empty_map_use_goes_to_holder_only_stock() {
    scenario_map_data_packet_holder_only(&Backend::stock("smolmc-flat").await).await;
}

/// VANILLA: a `filled_map` WITHOUT a `map_id` component resolves to no saved
/// data — `MapItem.getSavedData:58-66` returns null (`DataComponents.MAP_ID`
/// absent → `id == null`), so `inventoryTick:298-300` skips `tickCarriedBy`
/// and `update`, and `ServerPlayer.synchronizeSpecialItemUpdates:830-833`
/// skips `getUpdatePacket`: no packet is ever sent for it.
/// PATH: `/give filled_map` (no components) → held → 10 server ticks.
/// EXPECT: zero `ClientboundMapItemDataPacket` for the holder in 10 ticks,
/// while the item is verifiably in the selected hand slot the whole time.
/// WHY: the null-saved-data branch is the ONLY gate before both call sites;
/// nothing else can produce a packet for a component-less map.
/// DETECTS: a map-data packet emitted for a component-less map (wrong gate),
/// a crash/disconnect from the null path.
/// LIMITS: the negative assertion's trigger evidence is the held item itself
/// (mirror slot 36 = filled_map, no map_id component) plus 10 advanced ticks;
/// with MAP-01 implemented the negative holds on SmolMC (the null-saved-data
/// gate is the only 0x34 source for that stack) — the stock witness proves
/// the vanilla side of this branch.
async fn scenario_filled_map_without_map_id_sends_nothing(b: &Backend) {
    let (a, _watcher) = holder_watcher(b, "filled_map").await;
    let held = a.st().inventory[36].clone();
    assert_eq!(held.name(), "filled_map", "precondition: {}", held.show());
    let map_id = vanilla::component_id("map_id");
    assert!(
        !held.components.iter().any(|(c, _)| *c == map_id),
        "precondition: no map_id component: {}",
        held.show()
    );
    let m = a.mark();
    b.tick(10).await;
    let still = a.st().inventory[36].clone();
    assert_eq!(
        still.name(),
        "filled_map",
        "the item stayed in hand: {}",
        still.show()
    );
    let got = map_data_events(&a, m);
    assert!(
        got.is_empty(),
        "a component-less filled_map has no saved data and must send no map data \
         (MapItem.java:58-66,298-300; ServerPlayer.java:830-833): {}",
        fmt_events(&got)
    );
    a.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn filled_map_without_map_id_sends_no_map_data() {
    scenario_filled_map_without_map_id_sends_nothing(&Backend::smolmc(Spec::survival()).await)
        .await;
}

#[tokio::test]
#[ignore = "needs the stock 26.3 reference server"]
async fn filled_map_without_map_id_sends_no_map_data_stock() {
    scenario_filled_map_without_map_id_sends_nothing(&Backend::stock("smolmc-flat").await).await;
}

/// VANILLA: while the map stays in the HAND slot and the player does not
/// move, `MapItem.inventoryTick:297-312` → `update:76-201` repaints at most
/// 16 of the 255 columns per tick (`(imgX & 15) == (holdingPlayer.step & 15)`,
/// `:91,96-97`; `foundConsecutiveChanges` `:93,192` cascades into the next
/// column after any change). Fresh colors are all zero (`new byte[16384]`,
/// `MapItemSavedData.java:94`), so every pixel's FIRST paint is a change →
/// `updateColor:445-454` → `setColor` → dirty → a patch packet per painted
/// tick (`nextUpdatePacket:526-546`). Chunk fetches generate on demand and
/// can stall ticks (`ServerChunkCache.getChunk:121-157`, `managedBlock`), so
/// the burst tail is timing-dependent — stock observed exactly one late small
/// patch (~30 ticks after the first packet) before going quiet. Once every
/// reachable pixel holds its final color the stream MUST stop: the world is
/// static and the player stationary, so the averaged color per pixel is a
/// deterministic function of unchanged blocks → `updateColor` returns false
/// forever; `tickCarriedBy:171-203` re-adds the identical PLAYER decoration
/// and `addDecoration:269-294` only dirties when it CHANGED.
/// PATH: use → first packet (holder-only test) → bounded convergence wait
/// (30-tick packet-free rounds, ≤ 12 rounds) → 30-tick stability window.
/// EXPECT: the first packet arrives ≤ 2 ticks after the use; within the
/// bounded wait a full 30-tick round produces zero `ClientboundMapItemDataPacket`;
/// the following 30 ticks stay silent; every packet observed in the scenario
/// decodes with `consumed == len` and carries a patch or decorations
/// (`nextUpdatePacket:544` returns null when both are null).
/// WHY: dirty flags are the only packet trigger (`:527-545`); with a static
/// world, a stationary holder and unchanged decorations no flag can be set
/// again once the fill region is fully painted.
/// DETECTS: a per-tick resend (dirty flag never cleared), endless decoration
/// churn while stationary, malformed/trailing-byte frames in real traffic,
/// a packet carrying neither patch nor decorations.
/// LIMITS: the burst's exact length and the tail packets' patch shapes are
/// timing-dependent (chunk generation) and NOT asserted — only convergence
/// is. With MAP-01 implemented the row converges on SmolMC (first packet
/// only — a static world has no repaint source); the stock witness carries
/// the vanilla proof. The first-packet check makes this test non-vacuous on
/// SmolMC by design (never weakened).
async fn scenario_map_fill_converges(b: &Backend) {
    let (a, _watcher) = holder_watcher(b, "map").await;
    let m0 = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    let t = b
        .until(&a, 10, "the first MapItemData (filling active)", |st| {
            st.events[m0..].iter().any(|e| e.id == cb::MAP_ITEM_DATA)
        })
        .await;
    assert!(
        t <= 2,
        "the first map-data packet must arrive within 2 ticks of the use, took {t}"
    );
    // Bounded convergence wait: the fill paints ≤ 16 column phases per tick
    // and chunk generation can extend the burst, so wait until one full
    // 30-tick round is packet-free (bounded by 12 rounds = 360 ticks).
    let mut round = 0;
    loop {
        let m = a.mark();
        b.tick(30).await;
        if map_data_events(&a, m).is_empty() {
            break;
        }
        round += 1;
        assert!(
            round < 12,
            "the map-data stream must converge to silence for a stationary \
             holder (MapItemSavedData.java:445-454,526-546); still emitting \
             packets after {round} rounds of 30 ticks"
        );
    }
    // Stability window after convergence.
    let m = a.mark();
    b.tick(30).await;
    let quiet = map_data_events(&a, m);
    let held = a.st().inventory[36].clone();
    assert_eq!(
        held.name(),
        "filled_map",
        "the map stayed in hand: {}",
        held.show()
    );
    assert!(
        quiet.is_empty(),
        "a converged stationary holder receives no further map data: {}",
        fmt_events(&quiet)
    );
    // Frame integrity against the real traffic: every packet this scenario
    // saw must decode completely and carry a trigger (patch or decorations).
    for e in a
        .events_since(m0)
        .iter()
        .filter(|e| e.id == cb::MAP_ITEM_DATA)
    {
        let d = decode_map_data(&e.raw);
        assert_eq!(
            d.consumed,
            e.raw.len(),
            "the map-data codec must consume the whole frame"
        );
        assert!(
            d.patch.is_some() || d.decorations.is_some(),
            "nextUpdatePacket returns null when neither patch nor decorations \
             are set (MapItemSavedData.java:544), so every packet carries one"
        );
    }
    a.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn map_fill_stream_converges_to_silence_when_stationary() {
    scenario_map_fill_converges(&Backend::smolmc(Spec::survival()).await).await;
}

#[tokio::test]
#[ignore = "needs the stock 26.3 reference server"]
async fn map_fill_stream_converges_to_silence_when_stationary_stock() {
    scenario_map_fill_converges(&Backend::stock("smolmc-flat").await).await;
}

/// VANILLA: `PlayerList.tick:505-511` (`++sendAllPlayerInfoIn > 600`, field
/// default 0 at `:134`, called every server tick from
/// `MinecraftServer.tickChildren:1236`) broadcasts
/// `ClientboundPlayerInfoUpdatePacket(UPDATE_LATENCY, all this.players)` —
/// `broadcastAll:513-522` iterates the `Lists.newArrayList()` players list
/// (`:121`), i.e. INSERTION (login) ORDER, with no dimension filter and no
/// removal of late joiners. The action set is the single UPDATE_LATENCY bit
/// (0x10, `ClientboundPlayerInfoUpdatePacket.java:143-146`); entries carry
/// `connection.latency()` (`:115`).
/// PATH: A, B join → 590 ticks → C joins → the 601-tick grid point fires.
/// EXPECT: no UPDATE_LATENCY-only packet in the first 590 ticks; then
/// exactly one, received by all three, with action set exactly 0x10, three
/// entries in the exact login order [A, B, C] (NOT sorted), every entry
/// carrying a latency value.
/// WHY: the counter starts at 0 and broadcasts when it exceeds 600, so the
/// first broadcast lands on server tick 601 measured from server start (the
/// grid, not from first join); ArrayList iteration preserves login order.
/// DETECTS: a missing periodic refresh, a 600/20-tick period, a full 0xFF
/// re-add instead of the latency-only mask, entries in sorted/random order,
/// a late joiner dropped from the broadcast.
/// LIMITS: SmolMC only. The existing period witness
/// (`world/edge_social_tablist.rs::latency_broadcast_every_601_ticks`)
/// documents why frozen stock cannot measure this period (its LIMITS block);
/// this test adds mask exactness, unsorted login order and late-joiner
/// inclusion. The latency VALUE is wall-clock/virtual-timing dependent
/// (`connection.latency()` smoothing) and is only checked present.
async fn scenario_latency_order(b: &Backend) {
    let a = b.join("OrdA").await;
    let bb = b.join("OrdB").await;
    b.quiet().await;
    let m = a.mark();
    b.tick(590).await;
    assert!(
        latency_only(&a, m).is_empty(),
        "no latency broadcast before the 601-tick grid point (PlayerList.java:506-508)"
    );
    let c = b.join("OrdC").await;
    b.quiet().await;
    b.until(&a, 30, "the latency broadcast after OrdC joined", |st| {
        st.events[m..]
            .iter()
            .any(|e| e.id == cb::PLAYER_INFO_UPDATE && e.raw.first() == Some(&0x10))
    })
    .await;
    let got = latency_only(&a, m);
    assert_eq!(
        got.len(),
        1,
        "exactly one latency broadcast in the window: {got:#?}"
    );
    assert_eq!(
        got[0].actions, 0x10,
        "action set is UPDATE_LATENCY only (:507)"
    );
    for e in a
        .events_since(m)
        .iter()
        .filter(|e| e.id == cb::PLAYER_INFO_UPDATE)
    {
        let u = decode_info(&e.raw);
        assert_eq!(
            u.consumed,
            e.raw.len(),
            "the player-info codec must consume the whole frame"
        );
    }
    let order: Vec<[u8; 16]> = got[0].entries.iter().map(|e| e.uuid).collect();
    assert_eq!(
        order,
        vec![a.uuid(), bb.uuid(), c.uuid()],
        "entries follow PlayerList insertion (login) order, unsorted (:121,513-522)"
    );
    assert!(
        got[0].entries.iter().all(|e| e.latency.is_some()),
        "every entry carries the UPDATE_LATENCY field"
    );
    for (who, name) in [(&bb, "OrdB"), (&c, "OrdC")] {
        let n = latency_only(who, 0).len();
        assert!(n >= 1, "{name} must receive the broadcast too");
    }
    a.assert_healthy();
    bb.assert_healthy();
    c.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn latency_broadcast_entries_in_login_order_with_exact_mask() {
    scenario_latency_order(&Backend::smolmc(Spec::survival()).await).await;
}
