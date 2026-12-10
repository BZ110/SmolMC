//! Shared setup and decoders for the entity-replication wire slice
//! (`edge_sync_*`). Status: awaiting independent validation.
//!
//! Every scenario runs on both backends (`harness::backend::Backend`): each
//! SmolMC `#[tokio::test]` has an `#[ignore]`d stock witness of the same
//! name under `stock::` (`sync_cases!`).
//!
//! INPUTS are what an operator does: chat commands (`/summon` with NBT,
//! `/data merge entity`, `/effect`, `/item replace`, `/tp`, `/ride`,
//! `/kill`) sent as `ServerboundChatCommandPacket` by an operator player, so
//! both servers take the same command path. The stock server is frozen
//! (`tick freeze`) right after the operator joins, so entities only tick when
//! a scenario steps (`Backend::tick`). `ChunkMap.tick` (the entity tracker)
//! still runs on stock while frozen (world-edge_chunks trap 5), so tracker
//! output caused by a command arrives without a step.
//!
//! Nothing here computes an expected value from SmolMC. The two numeric
//! helpers are bit-faithful ports of vanilla encoders, cited below (paths
//! relative to `unz/net/minecraft/`).
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Rd, Text};
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events, operator_gate_reached};
use crate::vanilla_likeness::vanilla::{self, play_cb as cb};

/// The operator every scenario uses; it stands at the stock spawn
/// (`reference_server.py`: `setworldspawn 0 64 0`, `respawn_radius 0`).
pub(super) const OP: &str = "SyncOp";

/// Joins `name` as an operator. Stock: `tick freeze` first, then console
/// `op` (`PlayerList.op`) and the EntityEvent 28 + Commands gate. SmolMC:
/// `Server::grant_operator` (same gate).
pub(super) async fn op_join(b: &Backend, name: &str) -> Client {
    let c = b.join(name).await;
    match b {
        Backend::SmolMc(s) => s.grant_operator(&c).await,
        Backend::Stock(s) => {
            s.freeze().await;
            let entity = c.entity();
            let mark = c.mark();
            s.op(name).await;
            wait(
                b,
                &c,
                mark,
                10,
                "operator gate (EntityEvent 28, Commands)",
                |ev| operator_gate_reached(ev, entity),
            )
            .await;
        }
    }
    c
}

/// Joins a plain (non-operator) watcher.
pub(super) async fn watcher(b: &Backend, name: &str) -> Client {
    let c = b.join(name).await;
    b.quiet().await;
    c
}

/// True if `text` is the command feedback `key`: a success message whose
/// root is the translation `key` (`CommandSourceStack.sendSuccess`), or a
/// failure whose flattened text is `key` / `key[args]` (`sendFailure` wraps
/// it in an empty red parent).
pub(super) fn key_matches(text: &Text, key: &str) -> bool {
    if text.translate_key() == Some(key) {
        return true;
    }
    let plain = text.plain();
    plain == key || plain.starts_with(&format!("{key}["))
}

/// Sends `/command` as `c` and waits (bounded) for the SystemChat feedback
/// `key`. Returns every event `c` received from the send until traffic
/// settled after the feedback.
pub(super) async fn cmd(b: &Backend, c: &Client, command: &str, key: &str) -> Vec<Event> {
    let m = c.mark();
    c.send(out::chat_command(command));
    let found = |ev: &[Event]| {
        ev.iter()
            .any(|e| matches!(&e.pkt, Cb::SystemChat { text, .. } if key_matches(text, key)))
    };
    let ok = try_wait(b, c, m, 10, found).await;
    if !ok {
        let chats: Vec<String> = c
            .events_since(m)
            .iter()
            .filter_map(|e| match &e.pkt {
                Cb::SystemChat { text, .. } => Some(text.plain()),
                _ => None,
            })
            .collect();
        panic!(
            "`/{command}`: vanilla answers with feedback {key}; received chat {chats:?} \
             within 10 ticks (precondition/command failure, not the behaviour under test)"
        );
    }
    b.quiet().await;
    c.events_since(m)
}

/// [`wait`] that reports instead of panicking.
pub(super) async fn try_wait(
    b: &Backend,
    c: &Client,
    mark: usize,
    max: u64,
    pred: impl Fn(&[Event]) -> bool,
) -> bool {
    match b {
        Backend::SmolMc(s) => {
            s.settle().await;
            for t in 0..=max {
                if pred(&c.events_since(mark)) {
                    return true;
                }
                if t < max {
                    s.tick(1).await;
                }
            }
            false
        }
        Backend::Stock(s) => {
            for _ in 0..(max * 4).max(40) {
                s.quiet().await;
                if pred(&c.events_since(mark)) {
                    return true;
                }
            }
            false
        }
    }
}

/// Bounded wait on `c`'s events since `mark`. SmolMC advances at most `max`
/// virtual ticks; stock (frozen) polls quiet periods without stepping.
pub(super) async fn wait(
    b: &Backend,
    c: &Client,
    mark: usize,
    max: u64,
    what: &str,
    pred: impl Fn(&[Event]) -> bool,
) -> Vec<Event> {
    match b {
        Backend::SmolMc(s) => {
            s.settle().await;
            s.until(c, max, what, |st| pred(&st.events[mark..])).await;
        }
        Backend::Stock(s) => {
            let polls = (max * 4).max(40);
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
                quiet(&c.events_since(mark))
            );
        }
    }
    c.events_since(mark)
}

/// `{:?}` keeps the decimal point, so stock never centres a coordinate
/// (`WorldCoordinates` centres whole-number x/z).
pub(super) fn coord(v: f64) -> String {
    format!("{v:?}")
}

/// `/summon minecraft:<kind> x y z <nbt>` as the operator (an NBT argument
/// always, so `SummonCommand` passes `finalize = false`: no `finalizeSpawn`
/// randomness). Returns the id of the first AddEntity of `kind` `obs` gets.
pub(super) async fn summon(
    b: &Backend,
    op: &Client,
    obs: &Client,
    kind: &str,
    pos: [f64; 3],
    nbt: &str,
) -> i32 {
    let want = vanilla::entity_type(kind);
    let mark = obs.mark();
    cmd(
        b,
        op,
        &format!(
            "summon minecraft:{kind} {} {} {} {nbt}",
            coord(pos[0]),
            coord(pos[1]),
            coord(pos[2])
        ),
        "commands.summon.success",
    )
    .await;
    let ev = wait(b, obs, mark, 10, &format!("AddEntity {kind}"), |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind: k, .. } if k == want))
    })
    .await;
    ev.iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind: k, .. } if k == want => Some(id),
            _ => None,
        })
        .unwrap()
}

/// Entity id addressed by an entity-scoped packet, if any (typed packets
/// plus the untyped SetPassengers vehicle / SetEntityLink source).
pub(super) fn target(e: &Event) -> Option<i32> {
    match &e.pkt {
        Cb::AddEntity { id, .. }
        | Cb::EntityData { id, .. }
        | Cb::UpdateAttributes { id, .. }
        | Cb::Equipment { id, .. }
        | Cb::EntityEvent { id, .. }
        | Cb::MoveEntity { id, .. }
        | Cb::RotateHead { id, .. }
        | Cb::EntityMotion { id, .. }
        | Cb::EntityPositionSync { id, .. }
        | Cb::TeleportEntity { id, .. }
        | Cb::DamageEvent { id, .. } => Some(*id),
        _ if e.id == cb::SET_PASSENGERS => passengers_of(e).map(|(v, _)| v),
        _ if e.id == cb::SET_ENTITY_LINK => link_of(e).map(|(s, _)| s),
        _ => None,
    }
}

/// The pairing group of `id` in `ev`: its first AddEntity and the packets
/// that follow it inside `ServerEntity.addPairing`'s bundle. Vanilla sends
/// the group as one `ClientboundBundlePacket` (delimiter, packets,
/// delimiter), so the group ends at the closing delimiter. A server that
/// does not bundle (SmolMC) is framed by the same rule's observable
/// equivalent: the run of consecutive packets addressed to `id` that arrive
/// in the AddEntity's tick. LIMITS: bundling itself is asserted by
/// `world::edge_chunks_track` (pairing bundle), not here.
pub(super) fn pairing(ev: &[Event], id: i32) -> Vec<Event> {
    let Some(start) = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::AddEntity { id: i, .. } if i == id))
    else {
        return Vec::new();
    };
    let tick = ev[start].tick;
    let mut out = vec![ev[start].clone()];
    for e in &ev[start + 1..] {
        if e.id == cb::BUNDLE_DELIMITER || e.tick != tick || target(e) != Some(id) {
            break;
        }
        out.push(e.clone());
    }
    out
}

/// SetEntityData values of the pairing group (`None` when the group has
/// none: `getNonDefaultValues` returned null).
pub(super) fn pairing_data(ev: &[Event], id: i32) -> Option<Vec<(u8, MetaValue)>> {
    let p = pairing(ev, id);
    let data: Vec<_> = p
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { values, .. } => Some(values.clone()),
            _ => None,
        })
        .collect();
    assert!(
        data.len() <= 1,
        "pairing group of #{id} has {} SetEntityData packets (ServerEntity.sendPairingData sends at most one):\n{}",
        data.len(),
        fmt_events(&p)
    );
    data.into_iter().next()
}

/// Every SetEntityData for `id` in `ev`, in arrival order.
pub(super) fn data_packets(ev: &[Event], id: i32) -> Vec<Vec<(u8, MetaValue)>> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == id => Some(values.clone()),
            _ => None,
        })
        .collect()
}

/// Every SetEquipment for `id`: (slot ordinal, item name, count) per packet.
pub(super) fn equipment_packets(ev: &[Event], id: i32) -> Vec<Vec<(u8, String, i32)>> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Equipment { id: i, slots } if *i == id => Some(
                slots
                    .iter()
                    .map(|(s, st)| (*s, st.name().to_string(), st.count.max(0)))
                    .collect(),
            ),
            _ => None,
        })
        .collect()
}

/// `ClientboundSetPassengersPacket`: VarInt vehicle, VarInt array passengers
/// (`FriendlyByteBuf.writeVarIntArray`: VarInt length then VarInts).
pub(super) fn passengers_of(e: &Event) -> Option<(i32, Vec<i32>)> {
    if e.id != cb::SET_PASSENGERS {
        return None;
    }
    let mut r = Rd::new(&e.raw);
    let v = r.varint().ok()?;
    let n = r.varint().ok()?;
    let p = (0..n).map(|_| r.varint().unwrap()).collect();
    r.finish().ok()?;
    Some((v, p))
}
pub(super) fn passengers(ev: &[Event]) -> Vec<(i32, Vec<i32>)> {
    ev.iter().filter_map(passengers_of).collect()
}

/// `ClientboundSetEntityLinkPacket`: int sourceId, int destId (0 = none).
pub(super) fn link_of(e: &Event) -> Option<(i32, i32)> {
    if e.id != cb::SET_ENTITY_LINK {
        return None;
    }
    let mut r = Rd::new(&e.raw);
    let v = (r.i32().ok()?, r.i32().ok()?);
    r.finish().ok()?;
    Some(v)
}
pub(super) fn links(ev: &[Event]) -> Vec<(i32, i32)> {
    ev.iter().filter_map(link_of).collect()
}

/// EntityEvent ids for `id` in arrival order.
pub(super) fn entity_events(ev: &[Event], id: i32) -> Vec<i8> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::EntityEvent { id: i, event } if i == id => Some(event),
            _ => None,
        })
        .collect()
}

/// `util/Mth.java` `packDegrees`: `(byte) floor(angle * 256.0F / 360.0F)`
/// (float arithmetic, then an int-to-byte narrowing).
pub(super) fn pack_degrees(angle: f32) -> i8 {
    (angle * 256.0_f32 / 360.0_f32).floor() as i32 as i8
}

/// `network/LpVec3.java` `write` followed by `read`: the velocity a vanilla
/// client decodes for `v`. `sanitize` (NaN -> 0, clamp +-1.7179869183E10),
/// zero below `ABS_MIN_VALUE`, scale `Mth.ceilLong(absMax)`, 15-bit
/// `pack = Math.round((x / scale * 0.5 + 0.5) * 32766)` (the argument is
/// never negative, so `f64::round` = `Math.round`), `unpack =
/// min(v & 32767, 32766) * 2 / 32766 - 1`, times the scale.
pub(super) fn lp_roundtrip(v: [f64; 3]) -> [f64; 3] {
    let s = |x: f64| {
        if x.is_nan() {
            0.0
        } else {
            x.clamp(-1.7179869183E10, 1.7179869183E10)
        }
    };
    let v = v.map(s);
    let max = v[0].abs().max(v[1].abs()).max(v[2].abs());
    if max < 3.051944088384301E-5 {
        return [0.0; 3];
    }
    let scale = max.ceil() as i64;
    let pack = |x: f64| ((x / scale as f64 * 0.5 + 0.5) * 32766.0).round() as i64;
    let unpack = |p: i64| ((p & 32767) as f64).min(32766.0) * 2.0 / 32766.0 - 1.0;
    v.map(|x| unpack(pack(x)) * scale as f64)
}

/// Index of `entry` in a synchronised registry: the network id of a
/// `Holder` written by `ByteBufCodecs.holderRegistry` (variant serializers).
pub(super) fn holder(c: &Client, registry: &str, entry: &str) -> i32 {
    c.st()
        .registry_index(
            &format!("minecraft:{registry}"),
            &format!("minecraft:{entry}"),
        )
        .unwrap_or_else(|| panic!("registry minecraft:{registry} lacks minecraft:{entry}"))
}
/// Entry at synchronised index `i` of `registry` (without namespace).
pub(super) fn registry_entry(c: &Client, registry: &str, i: usize) -> String {
    let st = c.st();
    let list = st
        .registries
        .get(&format!("minecraft:{registry}"))
        .unwrap_or_else(|| panic!("registry minecraft:{registry} not synchronised"));
    list[i].trim_start_matches("minecraft:").to_string()
}

/// `UUIDUtil.CODEC` int-array SNBT (`[I;a,b,c,d]`, big-endian quarters).
pub(super) fn uuid_snbt(u: [u8; 16]) -> String {
    let q: Vec<String> = u
        .chunks(4)
        .map(|c| i32::from_be_bytes([c[0], c[1], c[2], c[3]]).to_string())
        .collect();
    format!("[I;{}]", q.join(","))
}

/// Plain text of an `OPTIONAL_COMPONENT` value.
pub(super) fn opt_text(v: &MetaValue) -> Option<Option<String>> {
    match v {
        MetaValue::OptText(t) => Some(t.as_ref().map(Text::plain)),
        _ => None,
    }
}

/// Formats events for failure messages without chunk/light/keep-alive noise.
pub(super) fn quiet(ev: &[Event]) -> String {
    let kept: Vec<Event> = ev
        .iter()
        .filter(|e| {
            !matches!(
                e.pkt,
                Cb::Chunk { .. }
                    | Cb::ChunkBatchStart
                    | Cb::ChunkBatchFinished { .. }
                    | Cb::KeepAlive { .. }
                    | Cb::ForgetChunk { .. }
                    | Cb::ChunkCacheCenter { .. }
            ) && e.id != cb::LIGHT_UPDATE
                && e.id != cb::PLAYER_INFO_UPDATE
        })
        .cloned()
        .collect();
    fmt_events(&kept)
}

/// Generates one SmolMC test and one ignored stock witness per scenario.
macro_rules! sync_cases {
    ($($name:ident: $scenario:ident($($arg:expr),* $(,)?);)*) => {
        $(
            #[tokio::test(start_paused = true)]
            async fn $name() {
                let b = Backend::smolmc(Spec::survival()).await;
                $scenario(&b, $($arg),*).await;
            }
        )*
        mod stock {
            use super::*;
            $(
                #[tokio::test]
                #[ignore = "requires stock vanilla 26.3"]
                async fn $name() {
                    let b = Backend::stock("smolmc-flat").await;
                    $scenario(&b, $($arg),*).await;
                }
            )*
        }
    };
}
pub(super) use sync_cases;

#[cfg(test)]
mod tests {
    use super::*;

    /// Anchors for the two ports (hand-derived from the vanilla formulas).
    #[test]
    fn edge_sync_support_anchor_values() {
        // floor(-10 * 256 / 360) = floor(-7.11) = -8 (not truncation's -7).
        assert_eq!(pack_degrees(-10.0), -8);
        assert_eq!(pack_degrees(90.0), 64);
        assert_eq!(pack_degrees(180.0), -128);
        assert_eq!(pack_degrees(270.0), -64);
        assert_eq!(pack_degrees(370.0), 7);
        // Below ABS_MIN_VALUE the whole vector is written as one zero byte.
        assert_eq!(lp_roundtrip([3.0e-5, 0.0, 0.0]), [0.0; 3]);
        // Zero components survive exactly (pack(0) = 16383 -> 0.0).
        assert_eq!(lp_roundtrip([0.5, 0.0, 0.0])[1], 0.0);
        // 18021 * 2 / 32766 - 1 for 0.1 at scale 1.
        assert_eq!(
            lp_roundtrip([0.1, 0.0, 0.0])[0],
            18021.0 * 2.0 / 32766.0 - 1.0
        );
    }
}
