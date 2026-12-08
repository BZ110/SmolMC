//! Shared helpers for the `world::edge_waudit_cmd_*` command-key audit
//! slice (Awaiting validation).
//!
//! Expectations live in the scenario modules and come from
//! `unz/net/minecraft/**`; this module only drives commands (through
//! `edge_cmds_support`), compares translation arguments and decodes the few
//! clientbound packets the harness leaves as `Cb::Other`.

use super::edge_cmds_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Rd, Text};
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event};

/// Flattened translation arguments (`edge_cmds_support::flat`).
pub(super) fn fargs(t: &Text) -> Vec<String> {
    args_of(t).iter().map(flat).collect()
}

/// Sends `/cmd`, waits for the first SystemChat with `key`, asserts it is a
/// success message (`sendSuccess`/`sendSystemMessage`: not the red
/// `sendFailure` wrapper) whose flattened arguments equal `args`.
pub(super) async fn ok(b: &Backend, c: &Client, cmd: &str, key: &str, args: &[&str]) -> Text {
    let t = expect_key(b, c, cmd, key).await;
    assert!(
        !is_failure(&t),
        "/{cmd}: `{key}` must be a success message, got a failure wrapper: {:?}",
        t.0
    );
    assert_eq!(
        fargs(&t),
        args,
        "/{cmd}: `{key}` arguments; message {:?}",
        t.0
    );
    t
}

/// Like [`ok`] but leaves the arguments to the caller.
pub(super) async fn ok_key(b: &Backend, c: &Client, cmd: &str, key: &str) -> Text {
    let t = expect_key(b, c, cmd, key).await;
    assert!(
        !is_failure(&t),
        "/{cmd}: `{key}` must be a success message: {:?}",
        t.0
    );
    t
}

/// Sends `/cmd` expecting exactly one execution failure (`sendFailure`
/// wrapper) with `key` and flattened arguments `args`.
pub(super) async fn err(b: &Backend, c: &Client, cmd: &str, key: &str, args: &[&str]) -> Text {
    let t = exec_error(b, c, cmd, key).await;
    assert_eq!(
        fargs(&t),
        args,
        "/{cmd}: `{key}` arguments; message {:?}",
        t.0
    );
    t
}

/// Sends `/cmd` and waits (bounded) until `key` arrives; returns all events
/// since the command (for packet assertions).
pub(super) async fn ok_events(
    b: &Backend,
    c: &Client,
    cmd: &str,
    key: &str,
    args: &[&str],
) -> Vec<Event> {
    let m = c.mark();
    ok(b, c, cmd, key, args).await;
    idle(b, 3).await;
    c.events_since(m)
}

/// Sends a setup command without asserting its reply.
pub(super) async fn setup(b: &Backend, c: &Client, cmd: &str) {
    c.send(out::chat_command(cmd));
    idle(b, 4).await;
}

/// Raw payloads of every untyped (`Cb::Other`) packet with play id `id`.
pub(super) fn raws(ev: &[Event], id: i32) -> Vec<Vec<u8>> {
    ev.iter()
        .filter(|e| e.id == id && matches!(e.pkt, Cb::Other { .. }))
        .map(|e| e.raw.clone())
        .collect()
}

/// `ClientboundSetCameraPacket`: VarInt camera entity id.
pub(super) fn camera(raw: &[u8]) -> i32 {
    let mut r = Rd::new(raw);
    let v = r.varint().expect("SetCamera varint");
    r.finish().expect("SetCamera trailing bytes");
    v
}

/// `ClientboundStopSoundPacket.write`: byte flags (1 = source, 2 = name),
/// then the source enum (VarInt ordinal) if flagged, then the identifier if
/// flagged.
pub(super) fn stop_sound(raw: &[u8]) -> (u8, Option<i32>, Option<String>) {
    let mut r = Rd::new(raw);
    let flags = r.u8().expect("flags");
    let src = if flags & 1 != 0 {
        Some(r.varint().expect("source"))
    } else {
        None
    };
    let name = if flags & 2 != 0 {
        Some(r.identifier().expect("name"))
    } else {
        None
    };
    r.finish().expect("StopSound trailing bytes");
    (flags, src, name)
}

/// `ClientboundTransferPacket.write`: UTF host, VarInt port.
pub(super) fn transfer(raw: &[u8]) -> (String, i32) {
    let mut r = Rd::new(raw);
    let h = r.string().expect("host");
    let p = r.varint().expect("port");
    r.finish().expect("Transfer trailing bytes");
    (h, p)
}

/// `ClientboundPostEffectsPacket`: `Identifier.STREAM_CODEC` list.
pub(super) fn post_effects(raw: &[u8]) -> Vec<String> {
    let mut r = Rd::new(raw);
    let n = r.varint().expect("count");
    let v = (0..n).map(|_| r.identifier().expect("id")).collect();
    r.finish().expect("PostEffects trailing bytes");
    v
}

/// Entity id of a client's own player (from its Login packet).
pub(super) fn eid(c: &Client) -> i32 {
    c.st().entity
}

/// Name of a client's own player.
pub(super) fn name(c: &Client) -> String {
    c.st().name.clone()
}

/// Waits for a Disconnect on `c` and returns its reason.
pub(super) async fn disconnect_reason(b: &Backend, c: &Client, mark: usize, what: &str) -> Text {
    let ev = wait_events(b, c, mark, 20, what, |ev| {
        ev.iter().any(|e| matches!(e.pkt, Cb::Disconnect { .. }))
    })
    .await;
    ev.iter()
        .find_map(|e| match &e.pkt {
            Cb::Disconnect { reason } => Some(reason.clone()),
            _ => None,
        })
        .unwrap()
}

#[test]
fn edge_waudit_cmd_support_self_check() {
    assert_eq!(camera(&[0x80, 0x01]), 128);
    assert_eq!(stop_sound(&[0]), (0, None, None));
    assert_eq!(
        stop_sound(&[3, 5, 3, b'a', b':', b'b']),
        (3, Some(5), Some("a:b".to_string()))
    );
    assert_eq!(
        transfer(&[1, b'h', 0xdd, 0xc7, 0x01]),
        ("h".to_string(), 25565)
    );
    assert_eq!(
        post_effects(&[1, 3, b'a', b':', b'b']),
        vec!["a:b".to_string()]
    );
}
