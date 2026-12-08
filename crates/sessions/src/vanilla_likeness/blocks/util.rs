//! Shared helpers for the `blocks` area: fixtures layout, serverbound
//! action shorthands and local decoders for packets the harness keeps as
//! `Cb::Other` (decoded from `Event.raw` with `harness::codec::Rd`).
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec};
use crate::vanilla_likeness::vanilla;

/// Where tests stand: on the generated flat terrain's grass (y 63), so the
/// feet are at y 64.0 (harness default spawn).
pub const STAND: [f64; 3] = [0.5, 64.0, 0.5];
/// Default target block, adjacent to the player, inside reach.
pub const P: [i32; 3] = [2, 64, 0];

/// `Direction` ordinals (`core/Direction.java`: DOWN, UP, NORTH, SOUTH, WEST, EAST).
pub const DOWN: u8 = 0;
pub const UP: u8 = 1;
pub const NORTH: u8 = 2;
pub const SOUTH: u8 = 3;
pub const WEST: u8 = 4;
pub const EAST: u8 = 5;

/// `SoundSource.BLOCKS` ordinal (`sounds/SoundSource.java`).
pub const SOURCE_BLOCKS: i32 = 4;

/// Joins a second player that only listens, then steps it to `at` in one
/// move (keep `at` within 3 blocks of spawn and 16 blocks of the sound).
///
/// VANILLA: interaction sounds played as `level.playSound(player, ...)` go
/// through `PlayerList.broadcast(except = player, ...)`
/// (`server/players/PlayerList.java:670-683`), which skips the acting player;
/// that player's client plays the sound itself. Examples:
/// `LeverBlock.playSound`, `ButtonBlock.playSound` when pressed,
/// `ComparatorBlock.useWithoutItem`, `DoorBlock` / `TrapDoorBlock.playSound`,
/// `FlintAndSteelItem.useOn`, `core/component/BlockTransformer.java:100`.
/// Tests assert such a sound on an observer in range and its absence on the
/// actor.
pub async fn join_observer(s: &Server, name: &str, at: [f64; 3]) -> Client {
    let o = s.join(name).await;
    {
        o.st().position = Some(at);
    }
    o.send_all(vec![out::move_pos(at, true), out::client_tick_end()]);
    s.tick(1).await;
    o
}

/// Every (tick, state) change for `pos` carried by BlockUpdate or
/// SectionBlocks packets in `ev`, in arrival order.
pub fn state_ticks(ev: &[Event], pos: [i32; 3]) -> Vec<(u64, i32)> {
    let mut out = Vec::new();
    for e in ev {
        match &e.pkt {
            Cb::BlockUpdate { pos: p, state } if *p == pos => out.push((e.tick, *state)),
            Cb::SectionBlocks { updates } => {
                out.extend(
                    updates
                        .iter()
                        .filter(|(p, _)| *p == pos)
                        .map(|(_, s)| (e.tick, *s)),
                );
            }
            _ => {}
        }
    }
    out
}

/// Sounds named `name` (full id, e.g. `minecraft:block.lever.click`) in `ev`.
pub fn sounds_named(ev: &[Event], name: &str) -> Vec<(u64, String, i32, [i32; 3], f32, f32)> {
    sounds(ev).into_iter().filter(|s| s.1 == name).collect()
}

/// Starts a survival server, joins one player, gives `tool` in hotbar slot 0
/// (menu slot 36, selected) unless "hand", and reports the standing position
/// on ground so `Player.onGround()` is true (`ServerGamePacketListenerImpl
/// .handleMovePlayer` takes onGround from the client).
pub async fn setup(tool: &str) -> (Server, Client) {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Miner").await;
    if tool != "hand" {
        s.fixture_inventory(&a, &[(36, tool, 1)]).await;
    }
    a.move_to(STAND, true);
    s.tick(1).await;
    (s, a)
}
/// Same as `setup` plus a second player ("Watcher") standing near the
/// target, used to observe packets vanilla sends to other players only.
pub async fn setup_with_watcher(tool: &str) -> (Server, Client, Client) {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Miner").await;
    let w = s.join("Watcher").await;
    if tool != "hand" {
        s.fixture_inventory(&a, &[(36, tool, 1)]).await;
    }
    a.move_to(STAND, true);
    w.move_to([0.5, 64.0, 3.5], true);
    s.tick(1).await;
    (s, a, w)
}

pub fn start(a: &Client, pos: [i32; 3], seq: i32) {
    a.send(out::player_action(out::START_DESTROY_BLOCK, pos, WEST, seq));
}
pub fn stop(a: &Client, pos: [i32; 3], seq: i32) {
    a.send(out::player_action(out::STOP_DESTROY_BLOCK, pos, WEST, seq));
}
pub fn abort(a: &Client, pos: [i32; 3], seq: i32) {
    a.send(out::player_action(out::ABORT_DESTROY_BLOCK, pos, WEST, seq));
}
/// Right-click a block face with the main hand (`ServerboundUseItemOnPacket`).
/// `cursor` is relative to the block (BlockHitResult location - pos).
pub fn use_on(a: &Client, pos: [i32; 3], face: u8, cursor: [f32; 3], seq: i32) {
    a.send(out::use_item_on(
        0,
        pos,
        i32::from(face),
        cursor,
        false,
        seq,
    ));
}
/// Cursor at the centre of `face` (what a client sends when aiming at it).
pub fn face_center(face: u8) -> [f32; 3] {
    match face {
        DOWN => [0.5, 0.0, 0.5],
        UP => [0.5, 1.0, 0.5],
        NORTH => [0.5, 0.5, 0.0],
        SOUTH => [0.5, 0.5, 1.0],
        WEST => [0.0, 0.5, 0.5],
        _ => [1.0, 0.5, 0.5],
    }
}
/// `pos.relative(face)`.
pub fn rel(pos: [i32; 3], face: u8) -> [i32; 3] {
    let d = match face {
        DOWN => [0, -1, 0],
        UP => [0, 1, 0],
        NORTH => [0, 0, -1],
        SOUTH => [0, 0, 1],
        WEST => [-1, 0, 0],
        _ => [1, 0, 0],
    };
    [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]]
}

/// Block state the client currently models at `pos` (panics if unloaded).
pub fn block_at(a: &Client, pos: [i32; 3]) -> i32 {
    a.st()
        .block(pos)
        .unwrap_or_else(|| panic!("chunk for {pos:?} not loaded on client"))
}
pub fn describe(state: i32) -> String {
    vanilla::describe_state(state)
}
/// Event log without chunk/keep-alive noise, for failure messages.
pub fn show(ev: &[Event]) -> String {
    let v: Vec<String> = ev
        .iter()
        .filter(|e| {
            !matches!(
                e.pkt,
                Cb::Chunk { .. }
                    | Cb::ChunkBatchStart
                    | Cb::ChunkBatchFinished { .. }
                    | Cb::KeepAlive { .. }
                    | Cb::ChunkCacheCenter { .. }
                    | Cb::ForgetChunk { .. }
            )
        })
        .map(|e| format!("t{} {:?}", e.tick, e.pkt))
        .collect();
    let n = v.len();
    if n > 60 {
        format!("...{} earlier...\n{}", n - 60, v[n - 60..].join("\n"))
    } else {
        v.join("\n")
    }
}

/// Item entities spawned in `ev`: (entity id, pos, velocity, stack from
/// SetEntityData index 8 = `ItemEntity.DATA_ITEM`, the first data
/// accessor after Entity's 0..=7).
pub fn item_drops(ev: &[Event]) -> Vec<(i32, [f64; 3], [f64; 3], Option<(String, i32)>)> {
    let item = vanilla::entity_type("item");
    let mut out = Vec::new();
    for e in ev {
        if let Cb::AddEntity {
            id, kind, pos, vel, ..
        } = &e.pkt
            && *kind == item
        {
            let stack = ev.iter().find_map(|d| match &d.pkt {
                Cb::EntityData { id: i, values } if i == id => {
                    values.iter().find_map(|(k, v)| match (k, v) {
                        (8, MetaValue::Stack(s)) => Some((s.name().to_string(), s.count)),
                        _ => None,
                    })
                }
                _ => None,
            });
            out.push((*id, *pos, *vel, stack));
        }
    }
    out
}

/// Block updates seen in `ev` for `pos` (BlockUpdate and SectionBlocks).
pub fn updates_at(ev: &[Event], pos: [i32; 3]) -> Vec<(u64, i32)> {
    let mut v = Vec::new();
    for e in ev {
        match &e.pkt {
            Cb::BlockUpdate { pos: p, state } if *p == pos => v.push((e.tick, *state)),
            Cb::SectionBlocks { updates } => {
                for (p, s) in updates {
                    if *p == pos {
                        v.push((e.tick, *s));
                    }
                }
            }
            _ => {}
        }
    }
    v
}
pub fn acks(ev: &[Event]) -> Vec<(u64, i32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::BlockChangedAck { sequence } => Some((e.tick, sequence)),
            _ => None,
        })
        .collect()
}
pub fn destruction(ev: &[Event], pos: [i32; 3]) -> Vec<(u64, i32, i8)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::BlockDestruction {
                id,
                pos: p,
                progress,
            } if p == pos => Some((e.tick, id, progress)),
            _ => None,
        })
        .collect()
}
pub fn level_events(ev: &[Event], kind: i32) -> Vec<(u64, [i32; 3], i32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::LevelEvent {
                kind: k, pos, data, ..
            } if k == kind => Some((e.tick, pos, data)),
            _ => None,
        })
        .collect()
}
/// `ClientboundSoundPacket` events: (tick, sound name, source, fixed-point pos, volume, pitch).
pub fn sounds(ev: &[Event]) -> Vec<(u64, String, i32, [i32; 3], f32, f32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Sound {
                sound,
                inline,
                source,
                pos,
                volume,
                pitch,
                ..
            } => Some((
                e.tick,
                inline
                    .clone()
                    .unwrap_or_else(|| vanilla::sound_name(*sound).to_string()),
                *source,
                *pos,
                *volume,
                *pitch,
            )),
            _ => None,
        })
        .collect()
}
/// `ClientboundSoundPacket` position encoding: `(int)(coord * 8.0D)` of the
/// block centre (`Level.playSound(except, BlockPos, ...)` adds 0.5).
pub fn sound_pos(pos: [i32; 3]) -> [i32; 3] {
    [
        ((pos[0] as f64 + 0.5) * 8.0) as i32,
        ((pos[1] as f64 + 0.5) * 8.0) as i32,
        ((pos[2] as f64 + 0.5) * 8.0) as i32,
    ]
}
/// System chat (overlay) messages with their translation keys.
pub fn chat_keys(ev: &[Event]) -> Vec<(String, bool)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat { text, overlay } => Some((
                text.translate_key()
                    .map(str::to_owned)
                    .unwrap_or_else(|| text.plain()),
                *overlay,
            )),
            _ => None,
        })
        .collect()
}

/// `ClientboundOpenScreenPacket` menus opened in `ev`.
pub fn opened_menus(ev: &[Event]) -> Vec<i32> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::OpenScreen { menu, .. } => Some(menu),
            _ => None,
        })
        .collect()
}

/// Decodes the `Cb::Other` raw payload of `ClientboundBlockEntityDataPacket`
/// is not needed; kept for symmetry with other areas. `Rd` is re-exported so
/// test modules can decode `Event.raw` directly.
pub fn rd(raw: &[u8]) -> Rd<'_> {
    Rd::new(raw)
}

/// The selected hotbar stack (menu slot 36) as the client models it.
pub fn held(a: &Client) -> crate::vanilla_likeness::harness::packets::Stack {
    a.st().inventory.get(36).cloned().unwrap_or_default()
}
