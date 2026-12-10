//! Shared support for the `entities::edge_drops_*` slice: item entities and
//! experience orbs end to end (Awaiting validation).
//!
//! Every expectation lives in the scenario modules and comes from
//! `unz/net/minecraft/**`. This module only drives the client, runs setup
//! commands, waits boundedly and reads packets.
//!
//! # Command setup
//! Setup commands (`/summon` with NBT, `/setblock`, `/fill`, `/kill`, `/data`,
//! `/gamerule`, `/gamemode`, `/item`) are sent as real
//! `ServerboundChatCommandPacket`s by an operator player on both backends
//! (`server/commands/*Command.java`, gamemaster level), and [`cmd`] requires
//! the vanilla success translation key as the reply before the test goes on.
//! A different reply is a setup failure that names the vanilla key, so a
//! SmolMC gap (for example an entity type `/summon` cannot create) fails as
//! MISSING FUNCTIONALITY at the precondition, with the full vanilla assertion
//! written after it.
//!
//! # Timing
//! Stock runs frozen (`tick freeze`, `tick step 1`) unless a scenario uses the
//! exact player-tick driver below. Frozen levels do not tick entities
//! (`TickRateManager.isEntityFrozen`), so item and orb timers only advance on
//! stepped ticks, while players keep ticking in real time. Entity-side timers
//! (pickup delay, age, merge cadence, damage) are therefore exact on stock
//! with `tick step`. Player-side timers (`Player.takeXpDelay`) need the
//! exact-tick driver (adapted from `combat/pvp_support.rs`, which is private
//! to `combat`).
//!
//! The reference tick of a summoned entity is the tick its AddEntity arrived
//! (`ChunkMap.addEntity` pairs at once; the summon runs between ticks), and
//! its first entity tick is the next server tick.
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Text;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, Stack, out};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events, operator_gate_reached};
use crate::vanilla_likeness::vanilla;

/// One SmolMC `#[tokio::test]` and one stock witness per scenario call.
macro_rules! dual {
    ($($(#[$m:meta])* $smol:ident / $stock:ident => $scenario:ident ( $($arg:expr),* );)*) => {$(
        $(#[$m])*
        #[tokio::test(start_paused = true)]
        async fn $smol() {
            let b = Backend::smolmc(Spec::survival()).await;
            $scenario(&b $(, $arg)*).await;
        }
        $(#[$m])*
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            $scenario(&b $(, $arg)*).await;
        }
    )*};
}
pub(super) use dual;

/// The harness spawn cell: `reference_server.py` runs `setworldspawn 0 64 0`
/// on `smolmc-flat` (grass at y 63), matching `Spec::survival()`.
pub(super) const SPAWN: [f64; 3] = [0.5, 64.0, 0.5];

/// `ItemEntity.DATA_ITEM` and `ExperienceOrb.DATA_VALUE`: the first accessor
/// after `Entity`'s eight (indices 0-7, `world/entity/Entity.java`).
pub(super) const DATA_8: u8 = 8;

/// LpVec3 velocity quantisation for |v| <= 1 (`LpVec3.write`: scale 1,
/// 15-bit components, error <= 1/32766).
pub(super) const LP: f64 = 1.0 / 32766.0;

/// `ClientboundMoveEntityPacket` delta resolution (`VecDeltaCodec.encode`:
/// `round(v * 4096)`); a client position rebuilt from deltas is within
/// 1/4096 of the server's.
pub(super) const DELTA: f64 = 1.0 / 4096.0;

// ---------------------------------------------------------------------------
// Players, operator, commands
// ---------------------------------------------------------------------------

/// Joins `name`, makes it an operator and places it at `pos`.
///
/// SmolMC: `Server::grant_operator` (vanilla `/op`, gated on the own
/// EntityEvent 28 then Commands). Stock: console `op`, same gate.
pub(super) async fn op_player(b: &Backend, name: &str, pos: [f64; 3]) -> Client {
    let c = b.join(name).await;
    b.quiet().await;
    match b {
        Backend::SmolMc(s) => s.grant_operator(&c).await,
        Backend::Stock(s) => {
            let entity = c.st().entity;
            let mark = c.mark();
            s.op(name).await;
            let mut ok = false;
            for _ in 0..60 {
                s.quiet().await;
                if operator_gate_reached(&c.events_since(mark), entity) {
                    ok = true;
                    break;
                }
            }
            assert!(ok, "ENV: stock operator gate for {name} not observed");
        }
    }
    place(b, &c, name, pos).await;
    c
}

/// Moves `name` to `pos` facing south (yaw 0, pitch 0): SmolMC through a
/// client move packet, stock through console `tp`. Setup only.
///
/// Stock uses `tp` only (no `tick step`), so it also works on an unfrozen
/// server (the exact-tick driver).
pub(super) async fn place(b: &Backend, c: &Client, name: &str, pos: [f64; 3]) {
    match b {
        Backend::SmolMc(_) => b.move_player(c, name, pos, Some((0.0, 0.0))).await,
        Backend::Stock(s) => {
            s.tp(name, pos, Some((0.0, 0.0))).await;
            s.quiet().await;
            // The server keeps the client's on-ground flag
            // (`handleMovePlayer`); mining speed divides by 5 in the air.
            // A second position packet before ClientTickEnd disconnects
            // (`receivedPositionThisTick`, reset only by `handleClientTickEnd`).
            c.send_all(vec![
                out::move_pos_rot(pos, 0.0, 0.0, true),
                out::client_tick_end(),
            ]);
        }
    }
    b.quiet().await;
}

fn is_noise(t: &Text) -> bool {
    match t.translate_key() {
        // `chat.type.advancement.*` toasts are not command replies: on stock
        // 26.3 a `/item replace ... with minecraft:netherite_hoe` fires the
        // husbandry challenge toast (`chat.type.advancement.challenge`,
        // observed in edge_drops_stock_rerun.log 2026-12-10), which the
        // matcher used to mistake for the command feedback.
        Some(k) => {
            k == "chat.type.admin"
                || k.starts_with("multiplayer.player.")
                || k.starts_with("chat.type.advancement.")
        }
        None => false,
    }
}

/// The first command reply addressed to the sender in `ev`.
fn reply(ev: &[Event]) -> Option<Text> {
    ev.iter().find_map(|e| match &e.pkt {
        Cb::SystemChat {
            text,
            overlay: false,
        } if !is_noise(text) => Some(text.clone()),
        _ => None,
    })
}

/// Sends `/command` from operator `c` and requires the reply's translation
/// key to be `key` (the vanilla success key of the setup command). Waits at
/// most 10 ticks on SmolMC; on stock, at most 60 quiet periods without
/// stepping the frozen world. Returns every event since the command.
pub(super) async fn cmd(b: &Backend, c: &Client, command: &str, key: &str) -> Vec<Event> {
    let mark = c.mark();
    c.send(out::chat_command(command));
    match b {
        Backend::SmolMc(s) => {
            s.settle().await;
            s.until(c, 10, &format!("reply to `/{command}`"), |st| {
                reply(&st.events[mark..]).is_some()
            })
            .await;
        }
        Backend::Stock(s) => {
            let mut ok = false;
            for _ in 0..60 {
                s.quiet().await;
                if reply(&c.events_since(mark)).is_some() {
                    ok = true;
                    break;
                }
            }
            let st = c.st();
            let tail: Vec<_> = st.events[mark..].iter().rev().take(25).cloned().collect();
            assert!(
                ok,
                "ENV: stock gave no reply to `/{command}`; closed {:?}; last events {:#?}",
                st.closed, tail
            );
        }
    }
    let ev = c.events_since(mark);
    let got = reply(&ev).unwrap();
    assert_eq!(
        got.translate_key(),
        Some(key),
        "SETUP `/{command}`: vanilla replies `{key}`, got `{}` (a MISSING FUNCTIONALITY when \
         the implementation cannot run this vanilla setup)",
        got.plain()
    );
    ev
}

/// `/summon <kind> x y z <nbt>` from operator `c`; returns the summoned
/// entity's (AddEntity tick, id, position, velocity) as seen by `c`.
pub(super) async fn summon(
    b: &Backend,
    c: &Client,
    kind: &str,
    pos: [f64; 3],
    nbt: &str,
) -> (u64, i32, [f64; 3], [f64; 3]) {
    let want = vanilla::entity_type(kind);
    let mark = c.mark();
    cmd(
        b,
        c,
        &format!(
            "summon minecraft:{kind} {} {} {} {nbt}",
            pos[0], pos[1], pos[2]
        ),
        "commands.summon.success",
    )
    .await;
    let ev = c.events_since(mark);
    added(&ev, want).into_iter().next().unwrap_or_else(|| {
        panic!(
            "summoned {kind} at {pos:?} was not paired with the operator (no AddEntity):\n{}",
            fmt_events(&ev)
        )
    })
}

/// Advances `n` ticks: SmolMC virtual ticks, stock `tick step 1` each.
pub(super) async fn step(b: &Backend, n: u64) {
    b.tick(n).await;
}

/// Advances up to `max` ticks until `pred(events since mark)` holds and
/// returns the events since `mark`.
pub(super) async fn wait(
    b: &Backend,
    c: &Client,
    mark: usize,
    max: u64,
    what: &str,
    pred: impl Fn(&[Event]) -> bool,
) -> Vec<Event> {
    b.quiet().await;
    for t in 0..=max {
        if pred(&c.events_since(mark)) {
            return c.events_since(mark);
        }
        if t < max {
            b.tick(1).await;
        }
    }
    let ev = c.events_since(mark);
    panic!(
        "`{what}` not observed within {max} ticks (stock={}):\n{}",
        b.is_stock(),
        fmt_events(&ev[ev.len().saturating_sub(40)..])
    );
}

// ---------------------------------------------------------------------------
// Packet readers
// ---------------------------------------------------------------------------

/// AddEntity events of entity type `kind`: (tick, id, position, velocity).
pub(super) fn added(ev: &[Event], kind: i32) -> Vec<(u64, i32, [f64; 3], [f64; 3])> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity {
                id,
                kind: k,
                pos,
                vel,
                ..
            } if k == kind => Some((e.tick, id, pos, vel)),
            _ => None,
        })
        .collect()
}

/// Tick of the first RemoveEntities naming `id`.
pub(super) fn removed_at(ev: &[Event], id: i32) -> Option<u64> {
    ev.iter().find_map(|e| match &e.pkt {
        Cb::RemoveEntities { ids } if ids.contains(&id) => Some(e.tick),
        _ => None,
    })
}

/// TakeItemEntity packets: (tick, item id, collector id, amount).
pub(super) fn takes(ev: &[Event]) -> Vec<(u64, i32, i32, i32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::TakeItem {
                item,
                collector,
                amount,
            } => Some((e.tick, item, collector, amount)),
            _ => None,
        })
        .collect()
}

/// TakeItemEntity packets for entity `id`.
pub(super) fn takes_of(ev: &[Event], id: i32) -> Vec<(u64, i32, i32, i32)> {
    takes(ev).into_iter().filter(|t| t.1 == id).collect()
}

/// Last `DATA_ITEM` stack of item entity `id` in `ev`: (item name, count).
pub(super) fn item_data(ev: &[Event], id: i32) -> Option<(String, i32)> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == id => values.iter().find_map(|(k, v)| match v {
            MetaValue::Stack(s) if *k == DATA_8 => Some((s.name().to_string(), s.count)),
            _ => None,
        }),
        _ => None,
    })
}

/// `DATA_VALUE` of orb `id` (first value sent in `ev`).
pub(super) fn orb_value(ev: &[Event], id: i32) -> Option<i32> {
    ev.iter().find_map(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == id => values.iter().find_map(|(k, v)| match v {
            MetaValue::Int(x) if *k == DATA_8 => Some(*x),
            _ => None,
        }),
        _ => None,
    })
}

/// Last SetExperience in `ev`: (progress, level, total).
pub(super) fn last_xp(ev: &[Event]) -> Option<(f32, i32, i32)> {
    ev.iter().rev().find_map(|e| match e.pkt {
        Cb::Experience {
            progress,
            level,
            total,
        } => Some((progress, level, total)),
        _ => None,
    })
}

/// The client's current view of entity `id`'s position.
pub(super) fn view_pos(c: &Client, id: i32) -> Option<[f64; 3]> {
    c.st().entities.get(&id).map(|e| e.pos)
}

/// Positions of `id` as rebuilt by the client after every position-carrying
/// packet in `ev`, starting from `start` (its AddEntity position): (tick, pos).
pub(super) fn track(ev: &[Event], id: i32, start: [f64; 3]) -> Vec<(u64, [f64; 3])> {
    let mut p = start;
    let mut out = Vec::new();
    for e in ev {
        match &e.pkt {
            Cb::MoveEntity {
                id: i,
                delta: Some(d),
                ..
            } if *i == id => {
                for k in 0..3 {
                    p[k] += f64::from(d[k]) / 4096.0;
                }
                out.push((e.tick, p));
            }
            Cb::EntityPositionSync { id: i, pos, .. } | Cb::TeleportEntity { id: i, pos, .. }
                if *i == id =>
            {
                p = *pos;
                out.push((e.tick, p));
            }
            _ => {}
        }
    }
    out
}

/// `/item replace entity <name> container.<n> with <spec> <count>` for
/// every `(inventory index 0-35, item argument, count)`, after `/clear`.
/// Inventory indices: 0-8 hotbar, 9-35 main (`Inventory`, `SlotRanges`).
pub(super) async fn inventory(b: &Backend, c: &Client, name: &str, slots: &[(usize, &str, i32)]) {
    match b {
        Backend::SmolMc(s) if slots.iter().all(|(_, spec, _)| !spec.contains('[')) => {
            // Plain items: the inventory fixture (menu slots: hotbar 36-44).
            let menu: Vec<(usize, &str, i32)> = slots
                .iter()
                .map(|&(i, spec, n)| (if i < 9 { 36 + i } else { i }, spec, n))
                .collect();
            s.fixture_inventory(c, &menu).await;
        }
        _ => {
            clear(b, c, name).await;
            for &(i, spec, n) in slots {
                // `EntityItemAccessor.java:73,85-86` (`unz/net/minecraft/server/commands/item/`):
                // a `/item replace ... with <known item>` replies
                // `commands.item.entity.replace.success.single.known_item`
                // (args: display name, item display name), not a `set` key.
                // The edge_spawn and edge_sync slices confirmed the same key
                // on stock; this helper previously expected a key vanilla never
                // sends, which blocked all ten of its stock witnesses.
                cmd(
                    b,
                    c,
                    &format!("item replace entity {name} container.{i} with minecraft:{spec} {n}"),
                    "commands.item.entity.replace.success.single.known_item",
                )
                .await;
            }
        }
    }
    b.refresh_inventory(c).await;
}

/// `/clear <name>`: `commands.clear.success.single`, or
/// `clear.failed.single` when there was nothing to remove (`ClearInventoryCommands`).
pub(super) async fn clear(b: &Backend, c: &Client, name: &str) {
    let mark = c.mark();
    c.send(out::chat_command(&format!("clear {name}")));
    let ok = |ev: &[Event]| {
        // A failure reply is wrapped in a red style component
        // (`CommandSourceStack.sendFailure`), so match the plain text.
        reply(ev).is_some_and(|t| {
            let p = t.plain();
            p.starts_with("commands.clear.success.single[") || p.starts_with("clear.failed.single[")
        })
    };
    match b {
        Backend::SmolMc(s) => {
            s.settle().await;
            s.until(c, 10, "reply to `/clear`", |st| {
                reply(&st.events[mark..]).is_some()
            })
            .await;
        }
        Backend::Stock(s) => {
            for _ in 0..60 {
                s.quiet().await;
                if reply(&c.events_since(mark)).is_some() {
                    break;
                }
            }
        }
    }
    let ev = c.events_since(mark);
    assert!(
        ok(&ev),
        "SETUP `/clear {name}`: vanilla replies commands.clear.success.single or clear.failed.single, got {:?}",
        reply(&ev).map(|t| t.plain())
    );
}

/// Inventory menu slot `slot` as the client last saw it.
pub(super) fn slot(c: &Client, slot: usize) -> Stack {
    c.st().inventory.get(slot).cloned().unwrap_or_default()
}

// ---------------------------------------------------------------------------
// UUID helpers
// ---------------------------------------------------------------------------

/// `UUIDUtil.CODEC` int-array form `[I;a,b,c,d]` (big-endian ints).
pub(super) fn uuid_nbt(u: [u8; 16]) -> String {
    let w = |i: usize| i32::from_be_bytes([u[i], u[i + 1], u[i + 2], u[i + 3]]);
    format!("[I;{},{},{},{}]", w(0), w(4), w(8), w(12))
}

/// `UUID.toString()` form, for `/data get entity <uuid>`.
pub(super) fn uuid_str(u: [u8; 16]) -> String {
    let h: String = u.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

/// A fixed UUID for a summoned entity, from four ints.
pub(super) fn fixed_uuid(a: i32, b: i32, c: i32, d: i32) -> [u8; 16] {
    let mut u = [0u8; 16];
    u[0..4].copy_from_slice(&a.to_be_bytes());
    u[4..8].copy_from_slice(&b.to_be_bytes());
    u[8..12].copy_from_slice(&c.to_be_bytes());
    u[12..16].copy_from_slice(&d.to_be_bytes());
    u
}

/// `/data get entity <uuid> <path>` and the printed value (the second
/// argument of `commands.data.entity.query`, `NbtUtils.toPrettyComponent`,
/// e.g. `-32768s`).
pub(super) async fn data_get(b: &Backend, c: &Client, uuid: [u8; 16], path: &str) -> String {
    let ev = cmd(
        b,
        c,
        &format!("data get entity {} {path}", uuid_str(uuid)),
        "commands.data.entity.query",
    )
    .await;
    let t = reply(&ev).unwrap();
    let plain = t.plain();
    // "commands.data.entity.query[<name>,<value>]"
    let inner = plain
        .strip_prefix("commands.data.entity.query[")
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or_else(|| panic!("unparsable /data reply `{plain}`"));
    inner
        .rsplit(',')
        .next()
        .unwrap_or_else(|| panic!("unparsable /data reply `{plain}`"))
        .to_string()
}

// ---------------------------------------------------------------------------
// Vanilla ports (bit-faithful)
// ---------------------------------------------------------------------------

/// `ExperienceOrb.getExperienceValue`.
pub(super) fn experience_value(max: i32) -> i32 {
    for b in [2477, 1237, 617, 307, 149, 73, 37, 17, 7, 3] {
        if max >= b {
            return b;
        }
    }
    1
}

/// `ExperienceOrb.awardWithDirection`: the orb values in spawn order
/// (before the random merge into an existing orb).
pub(super) fn split(mut amount: i32) -> Vec<i32> {
    let mut v = Vec::new();
    while amount > 0 {
        let n = experience_value(amount);
        amount -= n;
        v.push(n);
    }
    v
}

/// `Player.getXpNeededForNextLevel`.
pub(super) fn need(level: i32) -> i32 {
    if level >= 30 {
        112 + (level - 30) * 9
    } else if level >= 15 {
        37 + (level - 15) * 5
    } else {
        7 + level * 2
    }
}

/// Player experience state: (progress, level, total).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Xp {
    pub progress: f32,
    pub level: i32,
    pub total: i32,
}

/// `Player.giveExperiencePoints` (f32 progress, int level/total), for
/// non-negative amounts below overflow.
pub(super) fn give_points(x: &mut Xp, i: i32) {
    x.progress += i as f32 / need(x.level) as f32;
    x.total = x.total.saturating_add(i).max(0);
    while x.progress < 0.0 {
        let remaining = x.progress * need(x.level) as f32;
        if x.level > 0 {
            x.level -= 1;
            x.progress = 1.0 + remaining / need(x.level) as f32;
        } else {
            x.level = 0;
            x.progress = 0.0;
            x.total = 0;
        }
    }
    while x.progress >= 1.0 {
        x.progress = (x.progress - 1.0) * need(x.level) as f32;
        x.level += 1;
        x.progress /= need(x.level) as f32;
    }
}

/// `(double) 0.98F`: `Entity.getAirDrag`.
pub(super) const AIR_DRAG: f64 = 0.98f32 as f64;

// ---------------------------------------------------------------------------
// Exact player-tick driver for stock (adapted from combat/pvp_support.rs;
// see the explanation there). Players keep ticking under `tick freeze`, so
// player-side timers need an unfrozen server at a low tick rate where every
// console round trip completes exactly one more tick.
// ---------------------------------------------------------------------------

pub(super) const DRIVER_TPS: u32 = 4;
const HALF_PERIOD: std::time::Duration = std::time::Duration::from_millis(500 / DRIVER_TPS as u64);

thread_local! {
    static LAST_BOUNDARY: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

fn mark_boundary() {
    let now = std::time::Instant::now();
    if let Some(previous) = LAST_BOUNDARY.with(|c| c.replace(Some(now))) {
        let gap = now - previous;
        assert!(
            gap >= HALF_PERIOD,
            "INFRA: stock tick boundaries {gap:?} apart (catch-up tick); the exact-tick window is unreliable"
        );
    }
}

async fn boundary(s: &crate::vanilla_likeness::harness::stock::Stock) {
    s.run("time query gametime", "The game time is ").await;
    mark_boundary();
}

/// Lowers the stock tick rate and aligns to a tick boundary. The stock
/// server must not be frozen.
pub(super) async fn begin_exact(b: &Backend) {
    match b {
        Backend::Stock(s) => {
            LAST_BOUNDARY.with(|c| c.set(None));
            s.run(
                &format!("tick rate {DRIVER_TPS}"),
                "Set the target tick rate to ",
            )
            .await;
            boundary(s).await;
        }
        Backend::SmolMc(s) => s.settle().await,
    }
}

pub(super) async fn end_exact(b: &Backend) {
    if let Backend::Stock(s) = b {
        LAST_BOUNDARY.with(|c| c.set(None));
        s.run("tick rate 20", "Set the target tick rate to ").await;
        s.quiet().await;
    }
}

/// Runs a setup command so that it takes effect at the end of the current
/// tick, before the next player tick: stock console (`DedicatedServer
/// .handleConsoleInputs` runs after the player ticks of a tick and its reply
/// marks the boundary), SmolMC operator chat command (handled between ticks).
pub(super) async fn exact_cmd(
    b: &Backend,
    c: &Client,
    command: &str,
    stock_expect: &str,
    key: &str,
) {
    match b {
        Backend::Stock(s) => {
            s.run(command, stock_expect).await;
            mark_boundary();
        }
        Backend::SmolMc(_) => {
            cmd(b, c, command, key).await;
        }
    }
}

/// Lets exactly `n` more ticks pass.
pub(super) async fn ticks_exact(b: &Backend, n: u64) {
    match b {
        Backend::Stock(s) => {
            for _ in 0..n {
                boundary(s).await;
            }
        }
        Backend::SmolMc(s) => s.tick(n).await,
    }
}

/// Waits until the packets of the last driven tick have arrived (stock:
/// 100 ms, inside the 250 ms period; flushing resumes at the end of a tick).
pub(super) async fn settle_exact(b: &Backend) {
    match b {
        Backend::Stock(_) => tokio::time::sleep(std::time::Duration::from_millis(100)).await,
        Backend::SmolMc(s) => s.settle().await,
    }
}

#[test]
fn edge_drops_support_self_check() {
    // ExperienceOrb.getExperienceValue thresholds.
    assert_eq!(
        [
            1, 2, 3, 6, 7, 16, 17, 36, 37, 72, 73, 148, 149, 306, 307, 616, 617, 1236, 1237, 2476,
            2477, 9999
        ]
        .map(experience_value),
        [
            1, 1, 3, 3, 7, 7, 17, 17, 37, 37, 73, 73, 149, 149, 307, 307, 617, 617, 1237, 1237,
            2477, 2477
        ]
    );
    assert_eq!(
        split(4925),
        vec![2477, 1237, 617, 307, 149, 73, 37, 17, 7, 3, 1]
    );
    assert_eq!(split(6), vec![3, 3]);
    // Level totals: 7 -> level 1, 315 -> level 15, 1395 -> level 30.
    for (pts, lvl) in [(7, 1), (315, 15), (1395, 30)] {
        let mut x = Xp {
            progress: 0.0,
            level: 0,
            total: 0,
        };
        give_points(&mut x, pts);
        assert_eq!(x.level, lvl, "{pts} points");
        assert_eq!(x.total, pts);
    }
    assert_eq!(
        uuid_str(fixed_uuid(1, 2, 3, 4)),
        "00000001-0000-0002-0000-000300000004"
    );
    assert_eq!(uuid_nbt(fixed_uuid(1, -2, 3, 4)), "[I;1,-2,3,4]");
}
