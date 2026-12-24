//! Map data via ItemFrame holders — the SECOND `ClientboundMapItemDataPacket`
//! send site (`ServerEntity.java:111-137`). Status: NEWLY AUTHORED, every
//! test AWAITING INDEPENDENT VALIDATION. This module is purely additive
//! beside `protocol/packet_map_tablist.rs` (holder-self path + tab-list
//! latency); that file is byte-identical and its private helpers are
//! re-declared here with the same citations (AUTHORING §4 local codec).
//!
//! VANILLA SOURCES (paths relative to `unz/net/minecraft/`):
//!
//! FRAME-PATH SEND SITE —
//! - `server/level/ServerEntity.java:109-137` `sendChanges`: when the
//!   tracked entity is an `ItemFrame` and `this.tickCount % 10 == 0`
//!   (`:112`), read `frame.getItem()`; if it is a `MapItem` (`:115`), take
//!   its `DataComponents.MAP_ID` (`:116`) and resolve
//!   `MapItem.getSavedData(id, level)` (`:117`; null → skip, `:119`);
//!   otherwise iterate `this.level.players()` (`:120` — `ServerLevel.java:1565`
//!   returns the per-level `Lists.newArrayList()` player list, INSERTION
//!   order, NO tracking/visibility filter) and for EACH player:
//!   `data.tickCarriedBy(player, itemStack, frame)` (`:125`) then
//!   `data.getUpdatePacket(id, player)` (`:126`), sending non-null packets
//!   to `player.connection` (`:128-130`). `tickCount` increments once per
//!   `sendChanges` call (`:257`); `sendChanges` runs per server tick for
//!   tracked entities whose section changed / `needsSync` / are inside
//!   entity-ticking range (`server/level/ChunkMap.java:1365-1367`).
//! - `world/level/saveddata/maps/MapItemSavedData.java`:
//!   - `tickCarriedBy:171-234` (frame variant, `placedInFrame != null`):
//!     registers a fresh `HoldingPlayer` per player on first call
//!     (`:172-177`; ctor `:500-508` starts `dirtyData` over the FULL
//!     0..127 range + `dirtyDecorations`, `tick = 0`); removes the ticking
//!     player's PLAYER decoration when their inventory no longer contains
//!     the map (`:179-181` → `removeDecoration:251-259`, whose
//!     `setDecorationsDirty` call is UNCONDITIONAL `:258`); adds PLAYER
//!     decorations ONLY when `placedInFrame == null` (`:190-193` — a framed
//!     map therefore carries NO player markers); and adds the FRAME
//!     decoration (`:205-221`): `addDecoration(MapDecorationTypes.FRAME, …,
//!     "frame-<entityId>", pos.getX(), pos.getZ(),
//!     direction.get2DDataValue() * 90, null)` (`:216-217`).
//!   - `nextUpdatePacket:526-546`: patch when `dirtyData`, decorations when
//!     `dirtyDecorations && tick++ % 5 == 0`, null when both null.
//!   - `getUpdatePacket:350-354` → the per-player `HoldingPlayer`.
//!   - `addDecoration:269-294`: scaling = `1 << scale`;
//!     xDelta = `(float)(xPos - centerX) / scaling`; only dirties when the
//!     decoration CHANGED. `calculateDecorationLocationAndType:296-307`:
//!     non-PLAYER types are DROPPED (`null` → `removeDecoration`) when
//!     `!isInsideMap(xd, yd) && !unlimitedTracking` (`:305`);
//!     `isInsideMap:331-334` = `|d| <= 63` inclusive.
//!     `clampMapCoordinate:344-348`; `calculateRotation:319-329`
//!     non-nether = `(byte)(int)((yRot < 0 ? yRot - 8 : yRot + 8) * 16.0 /
//!     360.0)`; `world/level/saveddata/maps/MapDecoration.java:21-23` ctor
//!     masks `rot & 15`.
//!   - `MapDecorationTypes.java:12-13`: PLAYER is registration index 0,
//!     FRAME index 1 (raw registry ids on the wire;
//!     `MapDecorationType.STREAM_CODEC` = holder registry VAR_INT).
//! - `core/Direction.java:31` `data2d`: SOUTH=0, WEST=1, NORTH=2, EAST=3,
//!   DOWN/UP=-1 (`get2DDataValue :183-185`); the FRAME decoration rotation
//!   therefore derives from `get2DDataValue() * 90`.
//!
//! FIXTURE CHAIN (how a map gets framed) —
//! - `world/entity/decoration/ItemFrame.java:384-417` `interact`: empty
//!   frame + held item WITH saved map data (`MapItem.getSavedData != null`
//!   `:394`) + `!isTrackedCountOverLimit(256)` (`:395`) → `setItem` (`:399`,
//!   copies the stack to count 1, `:294-300`), `gameEvent(BLOCK_CHANGE)`,
//!   `itemStack.consume(1, player)` (`:401`), SUCCESS. A frame that already
//!   holds an item only rotates (`:404-409`).
//! - `server/network/ServerGamePacketListenerImpl.java:2126-2161`
//!   `handleInteract`: `getEntityOrPart(entityId)`, world-border bound,
//!   `isWithinEntityInteractionRange(targetBounds, 3.0)` (attribute + 3.0
//!   from the eye to the AABB, `world/entity/player/Player.java:1983-1988`),
//!   item enabled → `player.interactOn` (`world/entity/player/Player.java:
//!   800-812`) → `entity.interact`.
//! - `network/protocol/game/ServerboundInteractPacket.java:12` STREAM_CODEC:
//!   VAR_INT entityId, `InteractionHand.STREAM_CODEC` (idMapper VAR_INT,
//!   MAIN_HAND=0, `world/InteractionHand.java:12-19`), `Vec3.
//!   LP_STREAM_CODEC` (LpVec3), BOOL usingSecondaryAction. Harness SB id
//!   `0x1a` (`generated/ids.rs` `play_sb::INTERACT`); builder
//!   `harness::packets::out::interact`.
//! - Map creation is the `packet_map_tablist` fixture: `world/item/
//!   EmptyMapItem.java:19-41` `use` → `MapItem.create(serverLevel,
//!   player.getBlockX(), player.getBlockZ(), (byte) 0, true, false)`; the
//!   first map of a fresh world is id 0 (`MapIndex.getNextMapId`).
//! - `/summon` NBT: `ItemFrame.readAdditionalSaveData` reads `Item`
//!   (`ItemStack.CODEC`) and `Facing` (`Direction.LEGACY_ID_CODEC`, 3D data
//!   value; default DOWN, `ItemFrame.java:366-382`).
//!
//! SMOLMC CLASSIFICATION (post MAP-01): the map subsystem is IMPLEMENTED
//! (`crates/sessions/src/replication/maps.rs` + the Use/Interact arms and the
//! `map_frames` resend stream in `replication/combat.rs` + the `map_id`
//! component in `protocol-777`). Every row below is GREEN on the SmolMC
//! backend; the stock witnesses carry the vanilla-side proof. History: before
//! MAP-01 the SB 0x43/0x1a arms were resetLastActionTime no-ops, no map
//! saved-data store and no 0x34 emitter existed, and every row reds as a
//! defect report behind MAP-01 (setup masks).
//!
//! DEDUP (read-only): `protocol/packet_map_tablist.rs` covers the holder-self
//! send site (`ServerPlayer.synchronizeSpecialItemUpdates:829-841`), the
//! component-less-map negative and the fill-convergence invariant; none of
//! its rows exercise `ServerEntity.java:111-137`. `world/edge_chunks_track.rs`
//! covers entity add/remove pairing, not map data. This slice adds ONLY the
//! frame path: dimension-wide recipients, the FRAME decoration, and the
//! resend-stream structure — never the exact decoration period (module
//! HARNESS FINDING).
//!
//! NOT COVERED (declared): the `data == null` skip for a framed map WITHOUT
//! saved data (`ServerEntity.java:117-119`) — unreachable fixture: the only
//! placement paths (interact `ItemFrame.java:394`, `/summon` NBT) cannot
//! produce positive client-side evidence of the frame content without an
//! entity-metadata decoder the harness lacks; frame removal
//! (`removedFromFrame:439-443` + `ItemFrame.onKilled/dropItem`) — no map-data
//! emission follows removal, it is an ItemFrame-lifecycle surface; re-interact
//! rotation (`ItemFrame.java:404-409`) — changes no map-data field.
//!
//! HARNESS FINDING (stock, proven by throwaway diagnostics D1/D2/D3/D5 on
//! this slice's fixture): the stock harness freezes the world and steps game
//! ticks, but `ServerLevel.tick:387` calls `chunkSource.tick(haveTime, true)`
//! OUTSIDE the `runs` gate, `MinecraftServer.runServer`'s 20 Hz loop runs
//! while frozen (`tickServer` → `tickChildren` → `level.tick` ungated), and
//! `ServerChunkCache.tick` gates `chunkMap.tick()` on its `tickChunks`
//! parameter — so `ChunkMap.tick` → `ServerEntity.sendChanges` executes per
//! main-loop iteration (wall clock) while frozen: the `% 10` gate
//! (`ServerEntity.java:112`) counts wall-clock iterations, a 0x34 can arrive
//! before any tick step (D5), stamped cadence is non-deterministic
//! (historical wave-3 diag D3 observed irregular 6-9 tick intervals and a
//! ~90-100 stamped-tick stream lifetime — the diag artifact is no longer on
//! disk; historical observation, not a current claim), and killing the
//! frame stops the stream (D2). The
//! source-derived 10-tick gate × %5 phase = 50-tick decoration period holds
//! for a normally ticking world only; the rows below assert resend STRUCTURE,
//! never the period. The holder-self path is one-shot here (D1: zero packets
//! over 60 ticks while held — no repaint source on the flat profile), so A's
//! pre-interact packets are bounded by the precondition wait alone.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::{self, play_cb as cb};

/// One decoded `ClientboundMapItemDataPacket` decoration entry. Local copy
/// of the `packet_map_tablist` decoder struct (AUTHORING §4): server-added
/// PLAYER/FRAME markers always carry `name = null`
/// (`MapItemSavedData.addDecoration:269-294` passes `null`).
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

/// One decoded `ClientboundMapItemDataPacket` plus bytes consumed.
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
/// (`ClientboundMapItemDataPacket.java:17-19`) + `MapDecoration.java:15` +
/// `MapItemSavedData.MapPatch` (`:575-590`). Local re-derivation of the
/// `packet_map_tablist` decoder (that module's copy is private; the file is
/// kept byte-identical).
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
                    "decoration name present: vanilla server markers carry name = null (MapItemSavedData.addDecoration :269-294)"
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

fn map_data_events(c: &Client, mark: usize) -> Vec<Event> {
    c.events_since(mark)
        .into_iter()
        .filter(|e| e.id == cb::MAP_ITEM_DATA)
        .collect()
}

/// `clampMapCoordinate` (`MapItemSavedData.java:344-348`): `<= -63` → -128,
/// `>= 63` → 127, else `(byte)(int)((double)(delta * 2.0F) + 0.5D)` (Java
/// truncates toward zero).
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

/// The FRAME decoration `tickCarriedBy:205-221` adds for a framed map:
/// `addDecoration(FRAME, …, framePos, dir2d * 90)` → geometry via
/// `clampMapCoordinate` (`:344-348`) and `calculateRotation` (`:319-329`).
/// `MapDecorationTypes.FRAME` is registration index 1
/// (`MapDecorationTypes.java:13`).
fn expected_frame_decoration(frame_pos: [f64; 3], map_origin: [i64; 2], dir2d: i64) -> Decoration {
    let center_x = map_center_for(map_origin[0]);
    let center_z = map_center_for(map_origin[1]);
    let delta_x = ((frame_pos[0] - center_x as f64) as f32) / 1.0f32;
    let delta_z = ((frame_pos[2] - center_z as f64) as f32) / 1.0f32;
    Decoration {
        kind: 1,
        x: clamp_map_coordinate(delta_x),
        y: clamp_map_coordinate(delta_z),
        rot: decoration_rot(dir2d as f64 * 90.0),
    }
}

/// Join A and B, freeze, quiet; give A one empty `map` in hotbar slot 0.
/// Local copy of the `packet_map_tablist` fixture helper (private there).
async fn map_holder_watcher(b: &Backend) -> (Client, Client) {
    let a = b.join("FrameHolder").await;
    let watcher = b.join("FrameWatcher").await;
    b.freeze().await;
    b.quiet().await;
    b.set_hotbar0(&a, "FrameHolder", Some(("map", 1))).await;
    b.quiet().await;
    (a, watcher)
}

/// Summon a SOUTH-facing (`Facing:3b`, `Direction.LEGACY_ID_CODEC` 3D value,
/// `ItemFrame.java:378`) `item_frame` near the observer and return its
/// entity id (stock: parsed from the `AddEntity` the observer receives).
async fn summon_south_frame(b: &Backend, observer: &Client, pos: [f64; 3]) -> i32 {
    match b {
        Backend::SmolMc(s) => {
            // `/summon` NBT parity: `handlers.rs` `spawn_flags_from_snbt` →
            // `hang_flags` parses `Facing` (3D legacy data value) into the
            // frame's hang flags (`ItemFrame.java:378`).
            let id = s
                .fixture_mob_configured("item_frame", pos, "{NoAI:1b,Facing:3b}")
                .await;
            s.tick(1).await;
            id
        }
        Backend::Stock(s) => {
            let mark = observer.mark();
            s.summon("minecraft:item_frame", pos, Some("{NoAI:1b,Facing:3b}"))
                .await;
            s.step(1).await;
            observer
                .events_since(mark)
                .iter()
                .find_map(|e| match e.pkt {
                    Cb::AddEntity { id, kind: k, .. }
                        if k == vanilla::entity_type("item_frame") =>
                    {
                        Some(id)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| {
                    panic!("MISSING FUNCTIONALITY: stock summon item_frame emitted no AddEntity (chunk not loaded?)")
                })
        }
    }
}

/// Shared precondition chain: A + watcher join; A holds one empty map; A
/// uses it — the saved data (id 0) is created and A's holder-self packet is
/// OBSERVED (bounded ≤ 2 ticks) as positive trigger evidence that the map
/// subsystem works on this backend before the frame path is exercised; then
/// a SOUTH-facing frame is summoned 2 blocks from A. Returns
/// (holder, watcher, frame_pos, map_origin_block, frame_id).
async fn framed_map_preconditions(b: &Backend) -> (Client, Client, [f64; 3], [i64; 2], i32) {
    let (a, watcher) = map_holder_watcher(b).await;
    let before = a.st().inventory[36].clone();
    assert_eq!(
        (before.name(), before.count),
        ("map", 1),
        "precondition: the empty map sits in the selected main-hand slot: {}",
        before.show()
    );
    let am = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    b.quiet().await;
    let t = b
        .until(&a, 10, "holder-self MapItemData after the use", |st| {
            st.events[am..].iter().any(|e| e.id == cb::MAP_ITEM_DATA)
        })
        .await;
    assert!(
        t <= 2,
        "the first holder-self map-data packet must arrive within 2 ticks of the use, took {t}"
    );
    let pos = a.position();
    let map_origin = [pos[0].floor() as i64, pos[2].floor() as i64];
    let frame_pos = [pos[0].floor() + 2.0, pos[1].floor(), pos[2].floor()];
    let frame_id = summon_south_frame(b, &a, frame_pos).await;
    (a, watcher, frame_pos, map_origin, frame_id)
}

/// VANILLA: the frame-path broadcast contract — `ServerEntity.java:109-137`
/// (every 10 `ServerEntity` ticks, per registered ItemFrame holding a map):
/// for EVERY player of the level (`level.players()`, insertion order, no
/// tracking filter) `tickCarriedBy(player, stack, frame)` (`:125`) +
/// `getUpdatePacket` (`:126`) → `connection.send` (`:129`). The framed map
/// was placed by `ItemFrame.interact:394-402` via SB 0x1a
/// (`ServerboundInteractPacket.java:12` → `handleInteract:2126-2161` →
/// `Player.interactOn:800-812`).
/// PATH: use (saved data id 0) → summon SOUTH frame → SB interact (map
/// consumed into the frame) → next `% 10` gate tick → 0x34 to A AND the
/// watcher.
/// EXPECT: within 11 ticks of the interact the watcher (never held the map)
/// receives exactly ONE 0x34: mapId 0, scale 0, locked false, decorations =
/// exactly [FRAME (type 1) at the clamped frame position with the
/// `get2DDataValue()*90` rotation, no name], patch = the full 128x128 first
/// patch (fresh `HoldingPlayer` ctor `:500-508`), whole-frame decode; the
/// former holder A also receives a 0x34 within a bounded window of its own
/// (`level.players()` iteration — no tracking filter) — only the map-level
/// fields (mapId 0, scale 0, locked false) and whole-frame decode are
/// asserted for A: its patch/decoration composition depends on the
/// wall-clock-driven fire phase under the frozen harness (module HARNESS
/// FINDING) and is not a stable vanilla claim; A's hand slot is empty
/// afterwards (`consume(1)`, `ItemFrame.java:401`).
/// WHY: the watcher's `HoldingPlayer` is fresh at the first frame-path call
/// (ctor dirties the full 0..127 range + decorations, `tick = 0` → `0 % 5 ==
/// 0`); the watcher can only receive a packet because `ServerEntity:120`
/// iterates ALL level players; geometry per `clampMapCoordinate:344-348` /
/// `calculateRotation:319-329` (SOUTH `data2d = 0` → `(0+8)*16/360 = 0`,
/// `Direction.java:31`).
/// DETECTS: holder-only delivery (the watcher gap), a PLAYER marker left on
/// a framed map, a missing/extra/wrong-position/wrong-rotation FRAME
/// decoration, a partial first patch, per-tick resends, trailing bytes.
/// LIMITS: the watcher's exact-packet count relies on there being no repaint
/// source once the map is framed (static frame, no hand copy). A's first
/// frame-path packet is PHASE-GATED, not simultaneous with the watcher's:
/// the frame path fires every %10 `ServerEntity` iterations (ServerEntity.
/// java:112; wall clock under the frozen harness — module HARNESS FINDING),
/// and A's emission needs `dirtyDecorations && tick++ % 5 == 0`
/// (MapItemSavedData.java:538) with an arbitrary HoldingPlayer phase once the
/// map left A's hand — `tickCarriedBy:179-181` re-dirties A's decorations
/// EVERY fire (the inventory check fails → `removeDecoration:251-259`, whose
/// `setDecorationsDirty` is unconditional `:258`), so A's phase advances
/// exactly one step per fire. Source-derived bound (validator re-audit):
/// A's `HoldingPlayer` SURVIVES framing with an arbitrary `tick` residue
/// (the `placedInFrame` branch skips the removal path; `synchronizeSpecial-
/// ItemUpdates` advanced the counter every tick while A held the map) →
/// first fire ≤ 10 ticks after the interact (`ServerEntity.java:112` phase)
/// + up to 4 more fires ⇒ ≤ ~50 server ticks. The bounded 60-tick window
/// covers that bound (and the frozen harness's faster wall-clock fires —
/// historical wave-3 diag D3 observed 5-fire intervals ≤ ~9 stamped ticks,
/// artifact no longer on disk) while ≪ the stream lifetime — a holder-only-
/// delivery mutation still fails this row (`until` panics at 60). A's
/// first-packet patch/decoration composition is deliberately NOT asserted —
/// it is wall-clock-driven on stock under the frozen harness, not a stable
/// vanilla claim.
async fn scenario_framed_map_broadcast(b: &Backend) {
    let (a, watcher, frame_pos, map_origin, frame_id) = framed_map_preconditions(b).await;
    let wm = watcher.mark();
    let am = a.mark();
    a.send(out::interact(
        frame_id,
        0,
        [frame_pos[0] + 0.5, frame_pos[1] + 0.5, frame_pos[2] + 0.5],
        false,
    ));
    let t = b
        .until(
            &watcher,
            12,
            "the watcher's first frame-path MapItemData",
            |st| st.events[wm..].iter().any(|e| e.id == cb::MAP_ITEM_DATA),
        )
        .await;
    assert!(
        t <= 11,
        "the frame-path broadcast must arrive within 11 ticks of the interact \
         (10-tick ServerEntity gate :112 + 1 tick processing margin), took {t}"
    );
    let got = map_data_events(&watcher, wm);
    assert_eq!(
        got.len(),
        1,
        "the watcher receives exactly one frame-path packet: {}",
        fmt_events(&got)
    );
    let d = decode_map_data(&got[0].raw);
    assert_eq!(
        d.consumed,
        got[0].raw.len(),
        "the codec must consume the whole frame"
    );
    assert_eq!(
        d.map_id, 0,
        "mapId 0 (first map of a fresh world, MapIndex.java:22,30)"
    );
    assert_eq!(d.scale, 0, "scale byte (EmptyMapItem.java:27 passes 0)");
    assert!(
        !d.locked,
        "locked (createFresh passes false, MapItemSavedData.java:142)"
    );
    let want = expected_frame_decoration(frame_pos, map_origin, 0 /* SOUTH data2d */);
    let decs = d.decorations.as_deref().unwrap_or_else(|| {
        panic!("decorations must be present on the watcher's first frame-path packet (ctor dirtyDecorations + tick 0 % 5 == 0, MapItemSavedData.java:500-508,538)")
    });
    assert_eq!(
        decs.len(),
        1,
        "exactly the FRAME decoration — A's PLAYER decoration was removed when \
         the map left A's inventory (tickCarriedBy:179-181 → removeDecoration:251-259): \
         {decs:?}"
    );
    assert_eq!(
        (decs[0].kind, decs[0].x, decs[0].y, decs[0].rot),
        (want.kind, want.x, want.y, want.rot),
        "FRAME decoration at the frame position (type 1 = MapDecorationTypes.FRAME, \
         MapDecorationTypes.java:13; SOUTH data2d 0, Direction.java:31): expected \
         {want:?}, got {:?}",
        decs[0]
    );
    let patch = d.patch.as_ref().unwrap_or_else(|| {
        panic!("colorPatch must be present on the first frame-path packet (fresh HoldingPlayer ctor dirties 0..127, MapItemSavedData.java:500-508,529-531)")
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
    // Bounded A window, NOT simultaneity (scenario LIMITS derivation):
    // A's first frame-path packet is phase-gated on stock — arbitrary
    // HoldingPlayer tick residue + the %5 emission phase
    // (`MapItemSavedData.java:538`) put the bound at ≤ ~50 server ticks
    // (first fire ≤ 10 + 4 more fires); 60 covers it (and the faster
    // wall-clock fires of the frozen harness) while a holder-only
    // delivery mutation still fails here (`until` panics at 60).
    b.until(
        &a,
        60,
        "the former holder's first frame-path MapItemData",
        |st| st.events[am..].iter().any(|e| e.id == cb::MAP_ITEM_DATA),
    )
    .await;
    let a_got = map_data_events(&a, am);
    assert!(
        !a_got.is_empty(),
        "the former holder must also receive the frame-path broadcast: \
         ServerEntity.java:120-130 iterates level.players(), not trackers"
    );
    let ad = decode_map_data(&a_got[0].raw);
    assert_eq!(
        ad.consumed,
        a_got[0].raw.len(),
        "the codec must consume the whole frame"
    );
    assert_eq!(ad.map_id, 0, "mapId (MapIndex.java:22,30)");
    assert_eq!(ad.scale, 0, "scale byte");
    assert!(!ad.locked, "locked (createFresh passes false)");
    b.refresh_inventory(&a).await;
    let held = a.st().inventory[36].clone();
    assert!(
        held.is_empty(),
        "the map was consumed into the frame (ItemFrame.java:401 consume(1)): {}",
        held.show()
    );
    a.assert_healthy();
    watcher.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn framed_map_broadcast_reaches_every_player_in_the_level() {
    scenario_framed_map_broadcast(&Backend::smolmc(Spec::survival()).await).await;
}

#[tokio::test]
#[ignore = "needs the stock 26.3 reference server"]
async fn framed_map_broadcast_reaches_every_player_in_the_level_stock() {
    scenario_framed_map_broadcast(&Backend::stock("smolmc-flat").await).await;
}

/// VANILLA: the `isInsideMap` drop branch — `tickCarriedBy:205-221` adds the
/// FRAME decoration via `addDecoration:269-294` →
/// `calculateDecorationLocationAndType:296-307`: for non-PLAYER types a
/// location OUTSIDE the map (`!isInsideMap`, the inclusive `|delta| <= 63`
/// bound `:331-334`) with `unlimitedTracking == false` (the `EmptyMapItem.
/// use` map passes `false`, `EmptyMapItem.java:27`) resolves to `null` →
/// `removeDecoration` → NO decoration is stored (`:275-277`).
/// PATH: use at spawn (center = `map_center_for(origin)`) → teleport A 200
/// blocks away → summon SOUTH frame at A → interact → first frame-path
/// packet to the watcher.
/// EXPECT: the watcher's first 0x34 carries decorations = SOME EMPTY LIST
/// (the Optional is present — the fresh ctor's `dirtyDecorations` plus the
/// unconditional `removeDecoration:258` — but `decorations.values()` holds
/// no FRAME entry and no PLAYER marker) and the full 128x128 first patch;
/// mapId 0, scale 0, locked false.
/// WHY: the frame delta from the map center is ~200 > 63 → the FRAME
/// decoration is dropped before storage; A's PLAYER decoration was removed
/// at interact (`tickCarriedBy:179-181`); nothing else can add a decoration
/// (the framed map carries no `MAP_DECORATIONS` component).
/// DETECTS: a FRAME decoration emitted for an out-of-map frame (missing
/// `isInsideMap` gate), a missing decorations Optional (wrong presence
/// logic), a PLAYER marker surviving on a framed map.
/// LIMITS: the 200-block teleport is fixture plumbing (both backends, via
/// `backend.rs` `move_player`'s server command — a raw move packet of that
/// magnitude is rejected by the movement check as in vanilla), the expectation
/// is backend-independent. The teleport destination chunk must exist
/// server-side before `/summon` (bounded settle steps). The former holder's
/// first 0x34 is waited for with the SAME bounded 60-tick window as the
/// broadcast row, NOT simultaneity: A's emission is phase-gated
/// (`dirtyDecorations && tick++ % 5 == 0`, MapItemSavedData.java:538;
/// decorations re-dirtied every fire by tickCarriedBy:179-181 →
/// removeDecoration:258) over an arbitrary surviving-HoldingPlayer tick
/// residue ⇒ ≤ ~50 server ticks source-derived bound; 60 covers it, and a
/// holder-only-delivery mutation still fails this row (`until` panics at 60).
async fn scenario_framed_map_outside_area(b: &Backend) {
    let (a, watcher) = map_holder_watcher(b).await;
    let before = a.st().inventory[36].clone();
    assert_eq!(
        (before.name(), before.count),
        ("map", 1),
        "precondition: the empty map sits in the selected main-hand slot: {}",
        before.show()
    );
    let am = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    b.quiet().await;
    let t = b
        .until(&a, 10, "holder-self MapItemData after the use", |st| {
            st.events[am..].iter().any(|e| e.id == cb::MAP_ITEM_DATA)
        })
        .await;
    assert!(
        t <= 2,
        "the first holder-self map-data packet must arrive within 2 ticks of the use, took {t}"
    );
    let pos = a.position();
    let map_origin = [pos[0].floor() as i64, pos[2].floor() as i64];
    // Teleport A far from the map center (fixture: the frame must be
    // interactable, and out-of-map requires |delta| > 63). The authoritative
    // reposition goes through the server command: a raw move packet of this
    // magnitude crosses the moved-wrongly limit and is rejected by the
    // movement check — as in vanilla (`backend.rs` `move_player`: "the
    // authoritative reposition goes through the command").
    let far: [f64; 3] = [200.0, 64.0, 200.0];
    b.move_player(&a, "FrameHolder", far, None).await;
    // Bounded settle: the destination chunk must exist server-side before
    // /summon accepts the position (chunk streaming after a teleport).
    b.tick(5).await;
    let frame_id = summon_south_frame(b, &a, far).await;
    // Re-mark AFTER the use so the former-holder window below holds only
    // frame-path packets (the holder-self packet was consumed above).
    let am = a.mark();
    let wm = watcher.mark();
    a.send(out::interact(
        frame_id,
        0,
        [far[0] + 0.5, far[1] + 0.5, far[2] + 0.5],
        false,
    ));
    let t = b
        .until(
            &watcher,
            12,
            "the watcher's first frame-path MapItemData",
            |st| st.events[wm..].iter().any(|e| e.id == cb::MAP_ITEM_DATA),
        )
        .await;
    assert!(
        t <= 11,
        "the frame-path broadcast must arrive within 11 ticks of the interact \
         (10-tick ServerEntity gate :112 + 1 tick processing margin), took {t}"
    );
    let got = map_data_events(&watcher, wm);
    assert_eq!(
        got.len(),
        1,
        "the watcher receives exactly one frame-path packet: {}",
        fmt_events(&got)
    );
    let d = decode_map_data(&got[0].raw);
    assert_eq!(
        d.consumed,
        got[0].raw.len(),
        "the codec must consume the whole frame"
    );
    assert_eq!(
        d.map_id, 0,
        "mapId 0 (first map of a fresh world, MapIndex.java:22,30)"
    );
    assert_eq!(d.scale, 0, "scale byte (EmptyMapItem.java:27 passes 0)");
    assert!(
        !d.locked,
        "locked (createFresh passes false, MapItemSavedData.java:142)"
    );
    let decs = d.decorations.as_deref().unwrap_or_else(|| {
        panic!("decorations Optional must be present (fresh HoldingPlayer ctor dirtyDecorations, MapItemSavedData.java:500-508,538)")
    });
    assert!(
        decs.is_empty(),
        "an out-of-map frame drops its FRAME decoration (isInsideMap gate, \
         MapItemSavedData.java:305) and no PLAYER marker survives on a framed \
         map (tickCarriedBy:179-181,190-193): got {decs:?}"
    );
    let patch = d.patch.as_ref().unwrap_or_else(|| {
        panic!("colorPatch must be present on the first frame-path packet (fresh HoldingPlayer ctor dirties 0..127, MapItemSavedData.java:500-508)")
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
    // Positive trigger evidence: the map really entered the frame AND the
    // level-wide broadcast reached the former holder. Bounded window, NOT
    // simultaneity (same derivation as the broadcast row's LIMITS):
    // A's first frame-path packet is phase-gated on stock — arbitrary
    // HoldingPlayer tick residue + the %5 emission phase
    // (`MapItemSavedData.java:538`; decorations re-dirtied every fire by
    // `tickCarriedBy:179-181` → `removeDecoration:258`) put the bound at
    // ≤ ~50 server ticks (first fire ≤ 10 + 4 more fires); 60 covers it
    // (and the faster wall-clock fires of the frozen harness) while a
    // holder-only delivery mutation still fails here (`until` panics at 60).
    b.until(
        &a,
        60,
        "the former holder's first frame-path MapItemData",
        |st| st.events[am..].iter().any(|e| e.id == cb::MAP_ITEM_DATA),
    )
    .await;
    let a_got = map_data_events(&a, am);
    assert!(
        !a_got.is_empty(),
        "the former holder must also receive the frame-path broadcast: \
         ServerEntity.java:120-130 iterates level.players(), not trackers"
    );
    let ad = decode_map_data(&a_got[0].raw);
    assert_eq!(
        ad.consumed,
        a_got[0].raw.len(),
        "the codec must consume the whole frame"
    );
    assert_eq!(ad.map_id, 0, "mapId (MapIndex.java:22,30)");
    assert_eq!(ad.scale, 0, "scale byte");
    assert!(!ad.locked, "locked (createFresh passes false)");
    b.refresh_inventory(&a).await;
    let held = a.st().inventory[36].clone();
    assert!(
        held.is_empty(),
        "the map was consumed into the frame (ItemFrame.java:401 consume(1)): {}",
        held.show()
    );
    let _ = map_origin; // geometry not asserted here (no decoration expected)
    a.assert_healthy();
    watcher.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn framed_map_outside_map_area_sends_no_decoration() {
    scenario_framed_map_outside_area(&Backend::smolmc(Spec::survival()).await).await;
}

#[tokio::test]
#[ignore = "needs the stock 26.3 reference server"]
async fn framed_map_outside_map_area_sends_no_decoration_stock() {
    scenario_framed_map_outside_area(&Backend::stock("smolmc-flat").await).await;
}

/// VANILLA: the frame-path resend structure — every frame-path fire
/// re-dirties EVERY level player's decorations (the ticking player no longer
/// holds the framed map → `removeDecoration:251-259` runs unconditionally at
/// each fire, `tickCarriedBy:179-181`; `addDecoration:269-294` dirties only
/// on change, so the FRAME decoration itself is stable), and colors never
/// re-dirty once framed (`MapItem.update:192` repaints HAND-slot copies via
/// `updateColor` — `MapItem.inventoryTick:307-308`; the `setColor` callers
/// are `renderBiomePreviewMap:287` (loot-only, `ExplorationMapFunction:95`)
/// and `MapPatch.applyToMap:610` (client-side) — a framed map is in no
/// inventory, so neither runs). Every
/// resend therefore carries the decorations list and never a patch
/// (`nextUpdatePacket:526-546`).
/// PATH: use → summon SOUTH frame → interact → first (full) packet → 120
/// bounded observation ticks.
/// EXPECT: at least one further 0x34 for the watcher inside the window (the
/// stream is not one-shot); on SmolMC at least TWO further packets spaced
/// exactly 50 ticks apart; EVERY further packet: whole-frame decode, mapId
/// 0, scale 0, locked false, NO patch, and exactly [FRAME (type 1) at the
/// clamped frame position, SOUTH rotation].
/// WHY: the watcher's first packet consumed the `tick 0 % 5 == 0` phase;
/// `dirtyDecorations` is re-set every fire, so later fires carry the
/// (unchanged) decorations list; the patch stays absent because `update`
/// never runs for a framed map.
/// DETECTS: a resend carrying a patch (phantom repaint source), a missing or
/// changed FRAME decoration, a missing decorations Optional, trailing bytes,
/// a one-shot stream (no resends), a wrong SmolMC resend period
/// (50 → 10/60/1000).
/// LIMITS: the STOCK stamped cadence is NOT asserted — module HARNESS
/// FINDING: under the frozen stock harness `sendChanges` runs per main-loop
/// iteration (wall clock), so stamped cadence is non-deterministic (a
/// historical wave-3 diag D3 observed irregular 6-9 tick intervals and a
/// ~90-100 stamped-tick stream lifetime; the artifact is no longer on disk —
/// historical observation only). The source-derived 10-tick gate × %5 phase = 50-tick
/// decoration period (`ServerEntity.java:112` × `MapItemSavedData.java:538`)
/// IS asserted on SmolMC, whose item pass is deterministic. Only the
/// watcher's stream is asserted; the former holder's parallel stream derives
/// from the same two counters but its composition is wall-clock dependent and
/// NOT asserted.
async fn scenario_framed_map_cadence(b: &Backend) {
    let (a, watcher, frame_pos, map_origin, frame_id) = framed_map_preconditions(b).await;
    let wm = watcher.mark();
    a.send(out::interact(
        frame_id,
        0,
        [frame_pos[0] + 0.5, frame_pos[1] + 0.5, frame_pos[2] + 0.5],
        false,
    ));
    b.until(
        &watcher,
        12,
        "the watcher's first frame-path MapItemData",
        |st| st.events[wm..].iter().any(|e| e.id == cb::MAP_ITEM_DATA),
    )
    .await;
    let first = map_data_events(&watcher, wm);
    assert!(
        !first.is_empty(),
        "the watcher must receive the first frame-path packet before the \
         resend window (positive trigger)"
    );
    let tick1 = first[0].tick;
    b.tick(120).await;
    let later = map_data_events(&watcher, wm)
        .into_iter()
        .filter(|e| e.tick > tick1)
        .collect::<Vec<_>>();
    assert!(
        !later.is_empty(),
        "at least one decoration resend must follow the first packet within \
         the 120-tick window (the frame-path stream is not one-shot): first \
         packet at tick {tick1}, window closed"
    );
    if matches!(b, Backend::SmolMc(_)) {
        // Committed sensitivity for the period derived in the doc header:
        // SmolMC's item pass is deterministic, so the 50-tick period (%10
        // fire gate × %5 decoration phase) is asserted here. Stock stamped
        // cadence is wall-clock driven (HARNESS FINDING) and stays
        // structure-only.
        let ticks: Vec<_> = later.iter().map(|e| e.tick).collect();
        assert!(
            ticks.len() >= 2,
            "a 120-tick window must span at least two 50-tick resends \
             (got {}): ticks {ticks:?}",
            ticks.len()
        );
        for pair in ticks.windows(2) {
            assert_eq!(
                pair[1] - pair[0],
                50,
                "SmolMC resend period must be exactly 50 ticks \
                 (`ServerEntity.java:112` %10 fire gate × \
                 `MapItemSavedData.java:538` %5 decoration phase): \
                 ticks {ticks:?}"
            );
        }
    }
    let want = expected_frame_decoration(frame_pos, map_origin, 0 /* SOUTH data2d */);
    for e in &later {
        let d = decode_map_data(&e.raw);
        assert_eq!(
            d.consumed,
            e.raw.len(),
            "the codec must consume the whole frame (tick {})",
            e.tick
        );
        assert_eq!(d.map_id, 0, "mapId (MapIndex.java:22,30)");
        assert_eq!(d.scale, 0, "scale byte");
        assert!(!d.locked, "locked (createFresh passes false)");
        assert!(
            d.patch.is_none(),
            "a resend must carry NO patch: colors never re-dirty once the map \
             is framed (MapItem.update:192 repaints HAND-slot copies via \
             updateColor; setColor callers are loot-only renderBiomePreviewMap \
             and client-side MapPatch) — tick {}",
            e.tick
        );
        let decs = d.decorations.as_deref().unwrap_or_else(|| {
            panic!(
                "every resend must carry the decoration list (removeDecoration:258 \
                 re-dirties every frame-path fire) — tick {}",
                e.tick
            )
        });
        assert_eq!(
            decs.len(),
            1,
            "exactly the FRAME decoration at tick {}: {decs:?}",
            e.tick
        );
        assert_eq!(
            (decs[0].kind, decs[0].x, decs[0].y, decs[0].rot),
            (want.kind, want.x, want.y, want.rot),
            "FRAME decoration unchanged since the first packet (addDecoration:269-294 \
             only dirties on change) at tick {}: expected {want:?}, got {:?}",
            e.tick,
            decs[0]
        );
    }
    a.assert_healthy();
    watcher.assert_healthy();
}

/// VANILLA: `ItemFrame.interact:389-390` — a FIXED frame returns
/// `InteractionResult.PASS` as its FIRST statement, before the empty-frame
/// map branch (`:394-402`): no `setItem`, no `consume(1)`, no
/// `gameEvent(BLOCK_CHANGE)` — and therefore no map-data packet.
/// PATH: use (saved data id 0 created — positive trigger) → summon a
/// `{Fixed:1b}` SOUTH frame → SB interact while holding the filled map.
/// EXPECT: the held stack stays `filled_map` (nothing consumed) and the
/// watcher receives NO 0x34 within 12 ticks (covers the `% 10` fire gate: a
/// broken gate would broadcast on the interact tick itself or by the next
/// fire).
/// WHY: the `fixed` check precedes every branch of `interact`; `Fixed` is
/// parsed from `/summon` NBT on both backends (SmolMC `handlers.rs`
/// `hang_flags`; vanilla entity NBT).
/// DETECTS: a missing fixed gate (map inserted + consumed + broadcast), a
/// fixed frame silently eating the item.
/// LIMITS: SmolMC-side gate only (no stock witness registered — the
/// vanilla-side proof is the source cite above); fixed-frame ROTATION
/// parity is out of scope (map branch only).
async fn scenario_fixed_frame_rejects_map_insertion(b: &Backend) {
    let (a, watcher) = map_holder_watcher(b).await;
    let am = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    b.quiet().await;
    b.until(&a, 10, "holder-self MapItemData after the use", |st| {
        st.events[am..].iter().any(|e| e.id == cb::MAP_ITEM_DATA)
    })
    .await;
    let pos = a.position();
    let frame_pos = [pos[0].floor() + 2.0, pos[1].floor(), pos[2].floor()];
    let frame_id = match b {
        Backend::SmolMc(s) => {
            let id = s
                .fixture_mob_configured("item_frame", frame_pos, "{NoAI:1b,Facing:3b,Fixed:1b}")
                .await;
            s.tick(1).await;
            id
        }
        Backend::Stock(s) => {
            let mark = watcher.mark();
            s.summon(
                "minecraft:item_frame",
                frame_pos,
                Some("{NoAI:1b,Facing:3b,Fixed:1b}"),
            )
            .await;
            s.step(1).await;
            watcher
                .events_since(mark)
                .iter()
                .find_map(|e| match e.pkt {
                    Cb::AddEntity { id, kind: k, .. }
                        if k == vanilla::entity_type("item_frame") =>
                    {
                        Some(id)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| {
                    panic!("MISSING FUNCTIONALITY: stock summon item_frame emitted no AddEntity (chunk not loaded?)")
                })
        }
    };
    // The use must have produced the filled map before the frame is tried.
    b.refresh_inventory(&a).await;
    let held_before = a.st().inventory[36].clone();
    assert_eq!(
        (held_before.name(), held_before.count),
        ("filled_map", 1),
        "precondition: the use transformed the stack: {}",
        held_before.show()
    );
    let wm = watcher.mark();
    a.send(out::interact(
        frame_id,
        0,
        [frame_pos[0] + 0.5, frame_pos[1] + 0.5, frame_pos[2] + 0.5],
        false,
    ));
    b.tick(12).await;
    let got = map_data_events(&watcher, wm);
    assert!(
        got.is_empty(),
        "a FIXED frame returns PASS before the map branch \
         (ItemFrame.java:389-390): no insertion, no 0x34 — got {}: {}",
        got.len(),
        fmt_events(&got)
    );
    b.refresh_inventory(&a).await;
    let held = a.st().inventory[36].clone();
    assert_eq!(
        (held.name(), held.count),
        ("filled_map", 1),
        "the fixed frame must not consume the map (ItemFrame.java:389-390 \
         PASS): {}",
        held.show()
    );
    a.assert_healthy();
    watcher.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn fixed_frame_rejects_map_insertion() {
    scenario_fixed_frame_rejects_map_insertion(&Backend::smolmc(Spec::survival()).await).await;
}

#[tokio::test(start_paused = true)]
async fn framed_map_decoration_stream_resend_invariants() {
    scenario_framed_map_cadence(&Backend::smolmc(Spec::survival()).await).await;
}

#[tokio::test]
#[ignore = "needs the stock 26.3 reference server"]
async fn framed_map_decoration_stream_resend_invariants_stock() {
    scenario_framed_map_cadence(&Backend::stock("smolmc-flat").await).await;
}
