//! Shared support for the `entities::edge_spawn_*` slice: entity creation,
//! persistence and removal, end to end (Awaiting validation).
//!
//! Every scenario is one `async fn(&Backend)`; [`dual!`] generates a SmolMC
//! `#[tokio::test]` and an ignored `stock::` witness that runs the identical
//! body against unmodified vanilla 26.3. Expected values live in the
//! scenario bodies and come only from `unz/net/minecraft/**` and
//! `unz/data/minecraft/**`; this module drives commands, waits boundedly and
//! decodes packets.
//!
//! SETUP ([`setup`], both backends): the operator client `SpawnOp` joins,
//! gets operator status (SmolMC `grant_operator`, stock console `op` plus
//! the EntityEvent 28 / Commands gate), the world time and game mode are set
//! and the player stands at [`HOME`] (0.5, 64.0, 0.5) on the grass surface
//! (grass top at y 63 + 1 on both worlds). Stock only, environment hygiene
//! that SmolMC does not need: `tick freeze` (entities, block entities and
//! natural spawning run only in `tick step`, see
//! `server/level/ServerLevel.java` `tick` / `ServerChunkCache.tickChunks`
//! `runsNormally()`), `gamerule spawn_mobs false` unless the scenario is
//! about natural spawning, and `kill @e[type=!minecraft:player]` /
//! `kill @e[type=minecraft:item]` plus 21 stepped ticks to clear the
//! plains animals that chunk generation placed
//! (`NaturalSpawner.spawnMobsForChunkGeneration`).
//!
//! TIMING: stock packets are stamped with the frozen game time; a command
//! runs between ticks, so its reply and anything it pairs immediately
//! (`ChunkMap.addEntity` → `TrackedEntity.updatePlayers`) carry the current
//! tick, and the first entity / block-entity tick after it is stamped +1.
//! SmolMC packets carry the harness virtual tick. Scenarios therefore assert
//! tick *differences* from a reference packet of the same run.
//!
//! POSITIONS: always written with a fractional part or `{:?}` formatting:
//! `Vec3Argument` centre-corrects integral x/z (`WorldCoordinates`).
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Nbt, Rd, Text};
use crate::vanilla_likeness::harness::packets::{AttributeSnapshot, Cb, MetaValue, Stack, out};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events, operator_gate_reached};
use crate::vanilla_likeness::vanilla;

/// Where the operator stands: centre of the grass block (0, 63, 0), feet at
/// the grass top.
pub(super) const HOME: [f64; 3] = [0.5, 64.0, 0.5];
pub(super) const OP: &str = "SpawnOp";
/// `world/level/levelgen` clock values used with `/time set`.
pub(super) const NIGHT: i64 = 18_000;
pub(super) const NOON: i64 = 6_000;

/// Scenario environment applied by [`setup`].
#[derive(Clone, Copy, Debug)]
pub(super) struct Env {
    /// Keep `spawn_mobs` at its default `true` on stock (natural spawning
    /// scenarios); otherwise stock runs `gamerule spawn_mobs false`.
    pub natural: bool,
    /// `/time set` value (`NIGHT` keeps undead from burning:
    /// `Mob.isSunBurnTick` needs `level.isBrightOutside()`).
    pub time: i64,
    /// Operator in creative mode (hostile mobs never target it:
    /// `Player.canBeSeenAsEnemy`).
    pub creative: bool,
}
impl Env {
    pub(super) const NIGHT_SURVIVAL: Env = Env {
        natural: false,
        time: NIGHT,
        creative: false,
    };
    pub(super) const NIGHT_CREATIVE: Env = Env {
        natural: false,
        time: NIGHT,
        creative: true,
    };
}

// ---------------------------------------------------------------------------
// Setup and waiting
// ---------------------------------------------------------------------------

/// Console command on stock that succeeds with any of `needles` in its
/// console line (e.g. `kill` prints "Killed" or "No entity was found").
async fn stock_console_any(b: &Backend, cmd: &str, needles: &[&str]) {
    let Backend::Stock(s) = b else { return };
    let m = s.mark();
    s.command(cmd);
    let needles: Vec<String> = needles.iter().map(|n| n.to_string()).collect();
    s.wait_line(
        m,
        move |l| needles.iter().any(|n| l.contains(n.as_str())),
        std::time::Duration::from_secs(30),
        cmd,
    )
    .await;
}

/// Joins the operator and applies [`Env`] (see the module SETUP).
pub(super) async fn setup(b: &Backend, env: Env) -> Client {
    let c = b.join(OP).await;
    b.freeze().await;
    match b {
        Backend::Stock(s) => {
            if !env.natural {
                s.run("gamerule spawn_mobs false", "spawn_mobs").await;
            }
            stock_console_any(
                b,
                "kill @e[type=!minecraft:player]",
                &["Killed", "No entity was found"],
            )
            .await;
            stock_console_any(
                b,
                "kill @e[type=minecraft:item]",
                &["Killed", "No entity was found"],
            )
            .await;
            s.step_bulk(21).await;
            s.time_set(env.time as u64).await;
            let entity = c.entity();
            let mark = c.mark();
            s.op(OP).await;
            wait_events(
                b,
                &c,
                mark,
                10,
                "operator gate (EntityEvent 28, Commands)",
                |ev| operator_gate_reached(ev, entity),
            )
            .await;
            if env.creative {
                s.gamemode("creative", OP).await;
            }
        }
        Backend::SmolMc(s) => {
            s.grant_operator(&c).await;
            s.fixture_time(env.time, false).await;
            if env.creative {
                s.fixture_game_mode(&c, 1).await;
            }
        }
    }
    b.move_player(&c, OP, HOME, Some((0.0, 0.0))).await;
    b.quiet().await;
    c.assert_healthy();
    c
}

/// Waits until `pred(events since mark)` holds WITHOUT advancing stock time
/// (bounded quiet polls, each >= 150 ms); on SmolMC advances at most
/// `max_ticks` virtual ticks. Returns the events since `mark`.
pub(super) async fn wait_events(
    b: &Backend,
    c: &Client,
    mark: usize,
    max_ticks: u64,
    what: &str,
    pred: impl Fn(&[Event]) -> bool,
) -> Vec<Event> {
    match b {
        Backend::SmolMc(s) => {
            s.settle().await;
            s.until(c, max_ticks, what, |st| pred(&st.events[mark..]))
                .await;
        }
        Backend::Stock(s) => {
            let polls = (max_ticks * 4).max(40);
            let mut ok = false;
            for _ in 0..polls {
                s.quiet().await;
                if pred(&c.events_since(mark)) {
                    ok = true;
                    break;
                }
            }
            assert!(
                ok,
                "stock: `{what}` not observed within {polls} quiet periods\n{}",
                fmt_events(&c.events_since(mark))
            );
        }
    }
    c.events_since(mark)
}

/// Advances one tick at a time (stock `tick step 1`) until `pred(events
/// since mark)` holds, at most `max` ticks. Returns the ticks advanced.
pub(super) async fn step_until(
    b: &Backend,
    c: &Client,
    mark: usize,
    max: u64,
    what: &str,
    pred: impl Fn(&[Event]) -> bool,
) -> u64 {
    b.quiet().await;
    for t in 0..=max {
        if pred(&c.events_since(mark)) {
            return t;
        }
        if t < max {
            b.tick(1).await;
        }
    }
    panic!(
        "`{what}` not reached within {max} ticks (stock={})\n{}",
        b.is_stock(),
        fmt_events(&c.events_since(mark))
    );
}

// ---------------------------------------------------------------------------
// Commands and their replies
// ---------------------------------------------------------------------------

/// All SystemChat texts in `ev`.
pub(super) fn msgs(ev: &[Event]) -> Vec<Text> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat {
                text,
                overlay: false,
            } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// SystemChat texts with the tick they arrived at.
pub(super) fn msgs_at(ev: &[Event]) -> Vec<(u64, Text)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat {
                text,
                overlay: false,
            } => Some((e.tick, text.clone())),
            _ => None,
        })
        .collect()
}

/// Unwraps the heterogeneous-list wrapper `{"": value}` (`NbtOps`).
pub(super) fn unwrap(n: &Nbt) -> &Nbt {
    match n {
        Nbt::Compound(kv) if kv.len() == 1 && kv[0].0.is_empty() => &kv[0].1,
        _ => n,
    }
}

/// The single sibling of a `CommandSourceStack.sendFailure` wrapper.
fn inner(t: &Text) -> Option<&Nbt> {
    match t.0.get("extra") {
        Some(Nbt::List(v)) if v.len() == 1 => Some(unwrap(&v[0])),
        _ => None,
    }
}

/// True for `sendFailure` output: empty literal root, red, one sibling.
pub(super) fn is_failure(t: &Text) -> bool {
    let empty = matches!(t.0.get("text"), Some(Nbt::String(s)) if s.is_empty());
    empty && t.0.get("color").and_then(Nbt::as_str) == Some("red") && inner(t).is_some()
}

/// Translation key of a reply (root, or the failure wrapper's sibling).
pub(super) fn key_of(t: &Text) -> Option<String> {
    if let Some(k) = t.translate_key() {
        return Some(k.to_string());
    }
    inner(t).and_then(|n| n.get("translate").and_then(Nbt::as_str).map(String::from))
}

/// The translatable node of a reply.
fn keyed(t: &Text) -> Nbt {
    if t.translate_key().is_some() {
        t.0.clone()
    } else {
        inner(t).cloned().unwrap_or(Nbt::End)
    }
}

/// Translation arguments (`with`) of a reply, unwrapped.
pub(super) fn args_of(t: &Text) -> Vec<Nbt> {
    match keyed(t).get("with") {
        Some(Nbt::List(v)) => v.iter().map(|a| unwrap(a).clone()).collect(),
        _ => Vec::new(),
    }
}

/// Visible text of a component node: literal text, primitives, or the
/// translation key followed by `[args]`.
pub(super) fn flat(n: &Nbt) -> String {
    fn walk(n: &Nbt, out: &mut String) {
        match unwrap(n) {
            Nbt::String(s) => out.push_str(s),
            Nbt::Byte(v) => out.push_str(&v.to_string()),
            Nbt::Short(v) => out.push_str(&v.to_string()),
            Nbt::Int(v) => out.push_str(&v.to_string()),
            Nbt::Long(v) => out.push_str(&v.to_string()),
            Nbt::Float(v) => out.push_str(&format!("{v:?}")),
            Nbt::Double(v) => out.push_str(&format!("{v:?}")),
            Nbt::List(v) => v.iter().for_each(|c| walk(c, out)),
            c @ Nbt::Compound(_) => {
                if let Some(Nbt::String(t)) = c.get("text") {
                    out.push_str(t);
                }
                if let Some(k) = c.get("translate").and_then(Nbt::as_str) {
                    out.push_str(k);
                    if let Some(Nbt::List(args)) = c.get("with") {
                        out.push('[');
                        for (i, a) in args.iter().enumerate() {
                            if i > 0 {
                                out.push(',');
                            }
                            walk(a, out);
                        }
                        out.push(']');
                    }
                }
                if let Some(Nbt::List(extra)) = c.get("extra") {
                    extra.iter().for_each(|x| walk(x, out));
                }
            }
            _ => {}
        }
    }
    let mut s = String::new();
    walk(n, &mut s);
    s
}

pub(super) fn show(texts: &[Text]) -> String {
    texts
        .iter()
        .map(|t| format!("  {}", flat(&t.0)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Sends `/cmd` and waits (bounded, no stock tick) for its first reply,
/// then lets trailing replies of the same command arrive. Returns the
/// replies and every event since the command was sent.
pub(super) async fn reply(b: &Backend, c: &Client, cmd: &str) -> (Vec<Text>, Vec<Event>) {
    let mark = c.mark();
    c.send(out::chat_command(cmd));
    wait_events(b, c, mark, 10, &format!("reply to /{cmd}"), |ev| {
        !msgs(ev).is_empty()
    })
    .await;
    b.quiet().await;
    let ev = c.events_since(mark);
    (msgs(&ev), ev)
}

/// `/cmd` must succeed with `key` (`CommandSourceStack.sendSuccess`).
pub(super) async fn ok(b: &Backend, c: &Client, cmd: &str, key: &str) -> (Text, Vec<Event>) {
    let (texts, ev) = reply(b, c, cmd).await;
    let first = texts.first().cloned().expect("reply");
    assert!(
        !is_failure(&first) && key_of(&first).as_deref() == Some(key),
        "/{cmd}: vanilla replies with success `{key}`; got:\n{}",
        show(&texts)
    );
    (first, ev)
}

/// `/cmd` must fail at execution with `key`: exactly one red
/// `sendFailure` wrapper (`CommandSourceStack.handleError`), no context line.
pub(super) async fn exec_fail(b: &Backend, c: &Client, cmd: &str, key: &str) -> Text {
    let (texts, _) = reply(b, c, cmd).await;
    assert!(
        texts.len() == 1 && is_failure(&texts[0]) && key_of(&texts[0]).as_deref() == Some(key),
        "/{cmd}: vanilla fails at execution with exactly one red `{key}` message; got:\n{}",
        show(&texts)
    );
    texts[0].clone()
}

/// `/cmd` must fail while parsing with `key` (`Commands.finishParsing`):
/// the red error, then the red-wrapped GRAY context line ending in
/// `command.context.here`. Returns the error and the context line's
/// input before the cursor (at most 10 characters, `...` prefixed when cut).
pub(super) async fn parse_fail(b: &Backend, c: &Client, cmd: &str, key: &str) -> (Text, String) {
    let mark = c.mark();
    c.send(out::chat_command(cmd));
    wait_events(b, c, mark, 10, &format!("parse error of /{cmd}"), |ev| {
        msgs(ev).len() >= 2
    })
    .await;
    b.quiet().await;
    let texts = msgs(&c.events_since(mark));
    assert!(
        texts.len() == 2 && is_failure(&texts[0]) && key_of(&texts[0]).as_deref() == Some(key),
        "/{cmd}: vanilla sends the red parse error `{key}` and one context line; got:\n{}",
        show(&texts)
    );
    let ctx = inner(&texts[1]).cloned().unwrap_or(Nbt::End);
    let parts: Vec<Nbt> = match ctx.get("extra") {
        Some(Nbt::List(v)) => v.iter().map(|x| unwrap(x).clone()).collect(),
        _ => Vec::new(),
    };
    assert_eq!(
        parts
            .last()
            .and_then(|p| p.get("translate"))
            .and_then(Nbt::as_str),
        Some("command.context.here"),
        "/{cmd}: context line ends with command.context.here: {ctx:?}"
    );
    let before: String = parts
        .iter()
        .filter(|p| p.get("color").and_then(Nbt::as_str) != Some("red"))
        .map(|p| match p {
            Nbt::String(s) => s.clone(),
            n => n
                .get("text")
                .and_then(Nbt::as_str)
                .unwrap_or("")
                .to_string(),
        })
        .collect();
    (texts[0].clone(), before)
}

// ---------------------------------------------------------------------------
// Summoning
// ---------------------------------------------------------------------------

/// `x y z` with `{:?}` (always a decimal point, so no centre correction of
/// whole numbers by `WorldCoordinates`).
pub(super) fn coords(p: [f64; 3]) -> String {
    format!("{:?} {:?} {:?}", p[0], p[1], p[2])
}

pub(super) fn summon_cmd(kind: &str, pos: [f64; 3], nbt: &str) -> String {
    if nbt.is_empty() {
        format!("summon minecraft:{kind} {}", coords(pos))
    } else {
        format!("summon minecraft:{kind} {} {nbt}", coords(pos))
    }
}

/// Result of a successful `/summon`.
#[derive(Clone, Debug)]
pub(super) struct Summoned {
    pub id: i32,
    pub uuid: [u8; 16],
    /// Tick of the AddEntity.
    pub tick: u64,
    pub feedback: Text,
    /// Events from the command up to the AddEntity being observed.
    pub events: Vec<Event>,
}

/// `/summon minecraft:<kind> <pos> [nbt]` must reply
/// `commands.summon.success` and pair the new entity (AddEntity of `kind`
/// at exactly `pos`: `SummonCommand.createEntity` → `snapTo(pos)`).
pub(super) async fn summon(
    b: &Backend,
    c: &Client,
    kind: &str,
    pos: [f64; 3],
    nbt: &str,
) -> Summoned {
    let cmd = summon_cmd(kind, pos, nbt);
    let mark = c.mark();
    let (feedback, _) = ok(b, c, &cmd, "commands.summon.success").await;
    let want = vanilla::entity_type(kind);
    let ev = wait_events(b, c, mark, 5, &format!("AddEntity of /{cmd}"), |ev| {
        ev.iter().any(
            |e| matches!(e.pkt, Cb::AddEntity { kind: k, pos: p, .. } if k == want && p == pos),
        )
    })
    .await;
    let (id, uuid, tick) = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity {
                id,
                kind: k,
                pos: p,
                uuid,
                ..
            } if k == want && p == pos => Some((id, uuid, e.tick)),
            _ => None,
        })
        .unwrap();
    Summoned {
        id,
        uuid,
        tick,
        feedback,
        events: ev,
    }
}

/// Sends every command at once (operators are exempt from the chat spam
/// throttle: `ServerGamePacketListenerImpl.detectRateSpam`), then waits for
/// one AddEntity of `kind` per command at its position (positions may
/// repeat). Returns the ids in command order (AddEntity order within one
/// position).
pub(super) async fn summon_batch(
    b: &Backend,
    c: &Client,
    kind: &str,
    positions: &[[f64; 3]],
    nbt: &str,
) -> Vec<i32> {
    let mark = c.mark();
    let cmds: Vec<Vec<u8>> = positions
        .iter()
        .map(|p| out::chat_command(&summon_cmd(kind, *p, nbt)))
        .collect();
    for chunk in cmds.chunks(16) {
        c.send_all(chunk.to_vec());
        b.quiet().await;
    }
    let want = vanilla::entity_type(kind);
    let n = positions.len();
    let need = |p: &[f64; 3]| positions.iter().filter(|q| *q == p).count();
    let ev = wait_events(b, c, mark, 20, &format!("{n} AddEntity of {kind}"), |ev| {
        msgs(ev).len() >= n
    })
    .await;
    b.quiet().await;
    let ev = {
        let _ = ev;
        c.events_since(mark)
    };
    let fails: Vec<Text> = msgs(&ev).into_iter().filter(is_failure).collect();
    let missing: Vec<[f64; 3]> = positions
        .iter()
        .filter(|p| {
            ev.iter()
                .filter(|e| matches!(e.pkt, Cb::AddEntity { kind: k, pos, .. } if k == want && pos == **p))
                .count()
                < need(p)
        })
        .copied()
        .collect();
    let all_adds = adds_of(&ev, kind).len();
    assert!(
        fails.is_empty() && missing.is_empty(),
        "every /summon of {kind} succeeds and pairs at its position in vanilla; {} replies, {} failures (first: {}), {all_adds} AddEntity of {kind}, positions without one: {} (first {:?})",
        msgs(&ev).len(),
        fails.len(),
        fails.first().map(|t| flat(&t.0)).unwrap_or_default(),
        missing.len(),
        missing.first()
    );
    let mut used: Vec<i32> = Vec::new();
    positions
        .iter()
        .map(|p| {
            let id = ev
                .iter()
                .find_map(|e| match e.pkt {
                    Cb::AddEntity {
                        id, kind: k, pos, ..
                    } if k == want && pos == *p && !used.contains(&id) => Some(id),
                    _ => None,
                })
                .unwrap();
            used.push(id);
            id
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Fixtures that are setup only
// ---------------------------------------------------------------------------

/// Gives the operator `count` of `item` in hotbar slot 0 (menu slot 36)
/// and selects it (`fixture_inventory` on SmolMC, `clear` + `give` on stock).
pub(super) async fn hold(b: &Backend, c: &Client, item: &str, count: i32) {
    b.set_hotbar0(c, OP, Some((item, count))).await;
    c.send(out::set_carried_item(0));
    b.quiet().await;
}

/// Count in menu slot 36 after an authoritative inventory resync
/// (`Backend::refresh_inventory`: stale stateId click).
pub(super) async fn slot36(b: &Backend, c: &Client) -> (String, i32) {
    b.refresh_inventory(c).await;
    let st = c.st();
    let s: Stack = st.inventory.get(36).cloned().unwrap_or_default();
    (s.name().to_string(), s.count)
}

/// Places blocks through the backend fixture (`fixture_block` / console
/// `setblock`).
pub(super) async fn blocks(b: &Backend, at: &[[i32; 3]], block: &str) {
    for p in at {
        b.set_block(*p, block, &[]).await;
    }
    b.quiet().await;
}

/// The ten glass blocks enclosing a 1x1x2 air cell whose floor block is
/// `feet - (0, 1, 0)` (floor, ceiling and the four sides at two heights).
pub(super) fn glass_cell(feet: [i32; 3]) -> Vec<[i32; 3]> {
    let [x, y, z] = feet;
    let mut v = vec![[x, y - 1, z], [x, y + 2, z]];
    for dy in 0..2 {
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            v.push([x + dx, y + dy, z + dz]);
        }
    }
    v
}

// ---------------------------------------------------------------------------
// Decoders and event views
// ---------------------------------------------------------------------------

/// AddEntity packets in `ev`: (tick, id, type, pos).
pub(super) fn adds(ev: &[Event]) -> Vec<(u64, i32, i32, [f64; 3])> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, pos, .. } => Some((e.tick, id, kind, pos)),
            _ => None,
        })
        .collect()
}

/// AddEntity packets of a type: (tick, id, pos).
pub(super) fn adds_of(ev: &[Event], kind: &str) -> Vec<(u64, i32, [f64; 3])> {
    let want = vanilla::entity_type(kind);
    adds(ev)
        .into_iter()
        .filter(|a| a.2 == want)
        .map(|(t, id, _, p)| (t, id, p))
        .collect()
}

/// RemoveEntities packets: (tick, ids).
pub(super) fn removals(ev: &[Event]) -> Vec<(u64, Vec<i32>)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::RemoveEntities { ids } => Some((e.tick, ids.clone())),
            _ => None,
        })
        .collect()
}

/// Ticks of RemoveEntities packets listing `id`.
pub(super) fn removed_ticks(ev: &[Event], id: i32) -> Vec<u64> {
    removals(ev)
        .into_iter()
        .filter(|(_, ids)| ids.contains(&id))
        .map(|(t, _)| t)
        .collect()
}

/// The first SetEntityData for `id` in `ev` (the pairing snapshot
/// `ServerEntity.sendPairingData` bundles with AddEntity).
pub(super) fn pairing_data(ev: &[Event], id: i32) -> Vec<(u8, MetaValue)> {
    ev.iter()
        .find_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == id => Some(values.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

/// Value of data `index` in the pairing snapshot of `id`.
pub(super) fn pairing_value(ev: &[Event], id: i32, index: u8) -> Option<MetaValue> {
    pairing_data(ev, id)
        .into_iter()
        .find(|(k, _)| *k == index)
        .map(|(_, v)| v)
}

/// Every value of data `index` sent for `id`: (tick, value).
pub(super) fn data_values(ev: &[Event], id: i32, index: u8) -> Vec<(u64, MetaValue)> {
    ev.iter()
        .flat_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == id => values
                .iter()
                .filter(|(k, _)| *k == index)
                .map(|(_, v)| (e.tick, v.clone()))
                .collect(),
            _ => Vec::new(),
        })
        .collect()
}

/// Latest item per equipment slot (`EquipmentSlot` ordinal: MAINHAND 0,
/// OFFHAND 1, FEET 2, LEGS 3, CHEST 4, HEAD 5, BODY 6, SADDLE 7) from
/// `ClientboundSetEquipmentPacket`s for `id`, empty stacks dropped.
pub(super) fn equipment(ev: &[Event], id: i32) -> Vec<(u8, String)> {
    let mut slots: std::collections::BTreeMap<u8, String> = Default::default();
    for e in ev {
        if let Cb::Equipment { id: i, slots: s } = &e.pkt
            && *i == id
        {
            for (slot, stack) in s {
                if stack.is_empty() {
                    slots.remove(slot);
                } else {
                    slots.insert(*slot, stack.name().to_string());
                }
            }
        }
    }
    slots.into_iter().collect()
}

/// The first UpdateAttributes for `id` (pairing).
pub(super) fn pairing_attributes(ev: &[Event], id: i32) -> Vec<AttributeSnapshot> {
    ev.iter()
        .find_map(|e| match &e.pkt {
            Cb::UpdateAttributes { id: i, values } if *i == id => Some(values.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

pub(super) fn attribute<'a>(
    snaps: &'a [AttributeSnapshot],
    name: &str,
) -> Option<&'a AttributeSnapshot> {
    let want = vanilla::attribute(name);
    snaps.iter().find(|s| s.attribute == want)
}

/// EntityEvent packets for `id`: (tick, event).
pub(super) fn entity_events(ev: &[Event], id: i32) -> Vec<(u64, i8)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::EntityEvent { id: i, event } if i == id => Some((e.tick, event)),
            _ => None,
        })
        .collect()
}

/// DamageEvent ticks for `id`.
pub(super) fn damage_ticks(ev: &[Event], id: i32) -> Vec<u64> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::DamageEvent { id: i, .. } if i == id => Some(e.tick),
            _ => None,
        })
        .collect()
}

/// Number of Sound / SoundEntity packets naming `name`.
pub(super) fn sound_count(ev: &[Event], name: &str) -> usize {
    let id = vanilla::sound(name);
    let inline = format!("minecraft:{name}");
    ev.iter()
        .filter(|e| match &e.pkt {
            Cb::Sound {
                sound, inline: i, ..
            }
            | Cb::SoundEntity {
                sound, inline: i, ..
            } => i.as_deref().map_or(*sound == id, |n| n == inline),
            _ => false,
        })
        .count()
}

/// LevelEvent packets of `kind`: (tick, pos, data).
pub(super) fn level_events(ev: &[Event], kind: i32) -> Vec<(u64, [i32; 3], i32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::LevelEvent {
                kind: k, pos, data, ..
            } if k == kind => Some((e.tick, pos, data)),
            _ => None,
        })
        .collect()
}

/// BlockEvent packets at `pos`: (tick, b0, b1, block id).
pub(super) fn block_events(ev: &[Event], pos: [i32; 3]) -> Vec<(u64, u8, u8, i32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::BlockEvent {
                pos: p,
                b0,
                b1,
                block,
            } if p == pos => Some((e.tick, b0, b1, block)),
            _ => None,
        })
        .collect()
}

/// TakeItemEntity packets: (tick, item id, collector id, amount).
pub(super) fn take_items(ev: &[Event]) -> Vec<(u64, i32, i32, i32)> {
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

/// `ClientboundBlockEntityDataPacket`: BlockPos, VarInt type, network NBT.
pub(super) fn block_entity_data(ev: &[Event], pos: [i32; 3]) -> Vec<(u64, Nbt)> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::BLOCK_ENTITY_DATA)
        .filter_map(|e| {
            let mut r = Rd::new(&e.raw);
            let p = r.block_pos().ok()?;
            let _type = r.varint().ok()?;
            let nbt = r.nbt().ok()?;
            (p == pos).then_some((e.tick, nbt))
        })
        .collect()
}

/// `ItemEntity.DATA_ITEM` (index 8) of item entities added in `ev`:
/// (id, pos, stack), one entry per entity alive at the end of the window.
/// A position-correction teleport re-syncs the view (`RemoveEntities` +
/// `AddEntity`, same id and uuid): that re-added entity is the same drop,
/// counted once with its latest stack, never twice.
pub(super) fn dropped_items(ev: &[Event]) -> Vec<(i32, [f64; 3], Stack)> {
    let want = vanilla::entity_type("item");
    let mut order: Vec<i32> = Vec::new();
    let mut live: std::collections::HashMap<i32, (i32, [f64; 3], Stack)> =
        std::collections::HashMap::new();
    for e in ev {
        match &e.pkt {
            Cb::AddEntity { id, kind, pos, .. } if *kind == want => {
                if let Some(MetaValue::Stack(s)) = pairing_value(ev, *id, 8) {
                    if !order.contains(id) {
                        order.push(*id);
                    }
                    live.insert(*id, (*id, *pos, s));
                }
            }
            Cb::RemoveEntities { ids } => {
                for id in ids {
                    live.remove(id);
                }
            }
            _ => {}
        }
    }
    order
        .iter()
        .filter_map(|id| live.get(id).cloned())
        .collect()
}

/// `java.util.UUID.toString`.
pub(super) fn uuid_string(u: [u8; 16]) -> String {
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

/// `UUIDUtil.uuidToIntArray` (four big-endian ints).
pub(super) fn uuid_ints(u: [u8; 16]) -> Vec<i32> {
    (0..4)
        .map(|i| i32::from_be_bytes([u[4 * i], u[4 * i + 1], u[4 * i + 2], u[4 * i + 3]]))
        .collect()
}

/// 3D squared distance (`Entity.distanceToSqr`).
pub(super) fn dist_sq(a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2]
}

/// Entity types of `MobCategory.MONSTER` (`world/entity/EntityTypes.java`,
/// every `EntityType.Builder.of(..., MobCategory.MONSTER)`).
pub(super) const MONSTERS: &[&str] = &[
    "blaze",
    "bogged",
    "breeze",
    "camel_husk",
    "cave_spider",
    "creaking",
    "creeper",
    "drowned",
    "elder_guardian",
    "ender_dragon",
    "enderman",
    "endermite",
    "evoker",
    "ghast",
    "giant",
    "guardian",
    "hoglin",
    "husk",
    "illusioner",
    "magma_cube",
    "parched",
    "phantom",
    "piglin",
    "piglin_brute",
    "pillager",
    "ravager",
    "shulker",
    "silverfish",
    "skeleton",
    "slime",
    "spider",
    "stray",
    "sulfur_cube",
    "vex",
    "vindicator",
    "warden",
    "witch",
    "wither",
    "wither_skeleton",
    "zoglin",
    "zombie",
    "zombie_horse",
    "zombie_nautilus",
    "zombie_villager",
    "zombified_piglin",
];

/// Every `notInPeaceful()` type of `world/entity/EntityTypes.java`.
pub(super) const NOT_IN_PEACEFUL: &[&str] = &[
    "blaze",
    "bogged",
    "breeze",
    "cave_spider",
    "creaking",
    "creeper",
    "drowned",
    "elder_guardian",
    "enderman",
    "endermite",
    "evoker",
    "ghast",
    "giant",
    "guardian",
    "hoglin",
    "husk",
    "illusioner",
    "magma_cube",
    "parched",
    "phantom",
    "piglin_brute",
    "pillager",
    "ravager",
    "silverfish",
    "skeleton",
    "slime",
    "spider",
    "stray",
    "vex",
    "vindicator",
    "warden",
    "witch",
    "wither",
    "wither_skeleton",
    "zoglin",
    "zombie",
    "zombie_villager",
    "zombified_piglin",
];

pub(super) fn is_not_in_peaceful_type(kind: i32) -> bool {
    NOT_IN_PEACEFUL
        .iter()
        .any(|m| vanilla::entity_type(m) == kind)
}

pub(super) fn is_monster_type(kind: i32) -> bool {
    MONSTERS.iter().any(|m| vanilla::entity_type(m) == kind)
}

/// Dual-backend pairs: `$name` on SmolMC, `stock::$name` (ignored) against
/// unmodified vanilla 26.3 with the identical scenario. One invocation per
/// file (it declares `mod stock`).
macro_rules! dual {
    ($($(#[$m:meta])* $name:ident => $scenario:ident ( $($arg:expr),* );)*) => {
        $(
            $(#[$m])*
            #[tokio::test(start_paused = true)]
            async fn $name() {
                let b = crate::vanilla_likeness::harness::backend::Backend::smolmc(
                    crate::vanilla_likeness::harness::Spec::survival(),
                )
                .await;
                $scenario(&b $(, $arg)*).await;
            }
        )*
        mod stock {
            #[allow(unused_imports)]
            use super::*;
            $(
                #[tokio::test]
                #[ignore = "requires stock vanilla 26.3"]
                async fn $name() {
                    let b = crate::vanilla_likeness::harness::backend::Backend::stock("smolmc-flat").await;
                    super::$scenario(&b $(, $arg)*).await;
                }
            )*
        }
    };
}
pub(super) use dual;

#[test]
fn edge_spawn_support_self_check() {
    assert_eq!(
        uuid_string([
            0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf0, 0, 1, 2, 3, 4, 5, 6, 7
        ]),
        "12345678-9abc-def0-0001-020304050607"
    );
    assert_eq!(
        uuid_ints([0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0xff, 0xff, 0xff, 0xff]),
        vec![1, 2, 3, -1]
    );
    assert_eq!(coords([2.0, 64.0, -0.5]), "2.0 64.0 -0.5");
    assert_eq!(glass_cell([0, 104, 0]).len(), 10);
    // Every MONSTERS name resolves in the generated entity_type table.
    assert_eq!(NOT_IN_PEACEFUL.len(), 38);
    for m in MONSTERS.iter().chain(NOT_IN_PEACEFUL) {
        let _ = vanilla::entity_type(m);
    }
    assert_eq!(dist_sq(HOME, [0.5, 192.0, 0.5]), 16384.0);
    assert_eq!(dist_sq(HOME, [2.5, 192.0, 0.5]), 16388.0);
}
