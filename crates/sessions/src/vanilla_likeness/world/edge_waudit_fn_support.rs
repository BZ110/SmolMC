//! Shared support for the `world::edge_waudit_fn_*` slice (data, item, loot,
//! function, schedule, debug, compute, datapack and execute-store commands).
//! Status: **Awaiting validation**.
//!
//! Every expectation lives in the scenario modules and is derived from
//! `unz/net/minecraft/**`. This module only drives commands, collects the
//! replies and installs a data pack on the stock server.
//!
//! Data-pack fixture (stock only): `DataPackCommand.createPack` writes
//! `<world>/datapacks/<id>/pack.mcmeta` (current pack format) and the empty
//! `data/` directory; the fixture then writes `.mcfunction` / tag files
//! below `data/` (`ServerFunctionLibrary.LISTER` =
//! `data/<ns>/function/<path>.mcfunction`, function tags under
//! `data/<ns>/tags/function/`), and `/reload` (`ReloadCommand.discoverNewPacks`)
//! selects the new pack because it is neither selected nor disabled. The
//! stock world directory is `<root>/target/vl-reference/smolmc-flat-<port>/world`
//! (`reference_server.py` `Reference.__init__` / `prepare`, `level-name=world`).
//! SmolMC has no data packs: the fixture panics with MISSING FUNCTIONALITY.

use super::edge_cmds_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Nbt, Text};
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event};
use std::path::PathBuf;

/// One command reply (a single SystemChat).
#[derive(Debug, Clone)]
pub(super) struct Reply {
    /// `CommandSourceStack.sendFailure` wrapper (red, one sibling).
    pub err: bool,
    pub key: String,
    /// `flat` rendering of every translation argument.
    pub args: Vec<String>,
    pub raw: Vec<Nbt>,
    pub text: Text,
}

impl Reply {
    pub fn of(t: &Text) -> Self {
        let raw = args_of(t);
        Reply {
            err: is_failure(t),
            key: key_of(t).unwrap_or_default(),
            args: raw.iter().map(flat).collect(),
            raw,
            text: t.clone(),
        }
    }
    pub fn show(&self) -> String {
        format!(
            "{}{} {:?}",
            if self.err { "ERR " } else { "" },
            self.key,
            self.args
        )
    }
}

/// Sends `/cmd`, waits for `n` SystemChat messages, idles 3 ticks (stock:
/// quiet periods) and asserts that exactly `n` arrived.
pub(super) async fn replies(b: &Backend, c: &Client, cmd: &str, n: usize) -> Vec<Reply> {
    let mark = c.mark();
    c.send(out::chat_command(cmd));
    wait_events(b, c, mark, 20, &format!("/{cmd}: {n} replies"), |ev| {
        msgs(ev).len() >= n
    })
    .await;
    idle(b, 3).await;
    let ts = msgs(&c.events_since(mark));
    assert_eq!(ts.len(), n, "/{cmd}: exactly {n} replies:\n{}", show(&ts));
    ts.iter().map(Reply::of).collect()
}

/// Exactly one reply to `/cmd`.
pub(super) async fn reply(b: &Backend, c: &Client, cmd: &str) -> Reply {
    replies(b, c, cmd, 1).await.remove(0)
}

/// Compares a reply with (err, key, args); `None` args = do not compare.
pub(super) fn check(
    bad: &mut Vec<String>,
    cmd: &str,
    r: &Reply,
    err: bool,
    key: &str,
    args: Option<&[&str]>,
) {
    let args_ok = args.is_none_or(|a| r.args.iter().map(String::as_str).eq(a.iter().copied()));
    if r.err != err || r.key != key || !args_ok {
        bad.push(format!(
            "/{cmd}: got {}, want {}{key} {:?}",
            r.show(),
            if err { "ERR " } else { "" },
            args
        ));
    }
}

/// Runs `/cmd` (one reply) and records a deviation from (err, key, args).
pub(super) async fn row(
    b: &Backend,
    c: &Client,
    bad: &mut Vec<String>,
    cmd: &str,
    err: bool,
    key: &str,
    args: Option<&[&str]>,
) -> Reply {
    let r = reply(b, c, cmd).await;
    check(bad, cmd, &r, err, key, args);
    r
}

/// Fails the scenario with all collected deviations.
pub(super) fn finish(what: &str, bad: &[String]) {
    assert!(
        bad.is_empty(),
        "{what}: {} deviation(s) from vanilla:\n  {}",
        bad.len(),
        bad.join("\n  ")
    );
}

/// Joins `name`, grants operator status (permission level 4 on stock:
/// default `op-permission-level`) and moves it to (0.5, 64, 0.5).
pub(super) async fn op_player(b: &Backend, name: &str) -> Client {
    let c = b.join(name).await;
    op(b, &c).await;
    tp_self(b, &c, 0.5, 64.0, 0.5).await;
    c
}

/// Plain text of every SystemChat since `mark`.
pub(super) fn plain_since(c: &Client, mark: usize) -> Vec<String> {
    msgs(&c.events_since(mark))
        .iter()
        .map(|t| flat(&t.0))
        .collect()
}

/// Lets ~`n` ticks pass (stock: quiet periods) and returns the plain text of
/// every SystemChat since `mark`.
pub(super) async fn plain_after(b: &Backend, c: &Client, mark: usize, n: u64) -> Vec<String> {
    idle(b, n).await;
    plain_since(c, mark)
}

/// Waits until a SystemChat whose plain text equals `text` arrives.
pub(super) async fn await_text(b: &Backend, c: &Client, mark: usize, max: u64, text: &str) {
    wait_events(b, c, mark, max, &format!("SystemChat `{text}`"), |ev| {
        msgs(ev).iter().any(|t| flat(&t.0) == text)
    })
    .await;
}

/// Index of the first event matching `pred` at or after `from`.
pub(super) fn position(ev: &[Event], pred: impl Fn(&Cb) -> bool) -> Option<usize> {
    ev.iter().position(|e| pred(&e.pkt))
}

// ---------------------------------------------------------------------------
// Data-pack fixture
// ---------------------------------------------------------------------------

/// Pack id used by every scenario of the slice (`FolderRepositorySource`
/// registers it as `file/<id>`).
pub(super) const PACK: &str = "waudit";

/// `<world>/datapacks/<PACK>` of the running stock server. SmolMC has no
/// data-pack directory: MISSING FUNCTIONALITY.
fn stock_pack_dir(b: &Backend) -> PathBuf {
    match b {
        Backend::SmolMc(_) => {
            panic!("MISSING FUNCTIONALITY: data packs (no world datapacks directory)")
        }
        Backend::Stock(s) => {
            let root = std::env::var_os("VL_REFERENCE_ROOT").map_or_else(
                || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
                PathBuf::from,
            );
            root.join("target")
                .join("vl-reference")
                .join(format!("smolmc-flat-{}", s.address.port()))
                .join("world")
                .join("datapacks")
                .join(PACK)
        }
    }
}

/// Writes `files` (paths relative to the pack's `data/` directory) into the
/// already created pack (fixture; stock only).
pub(super) fn write_pack_files(b: &Backend, files: &[(&str, &str)]) {
    let dir = stock_pack_dir(b).join("data");
    assert!(
        dir.is_dir(),
        "PRECONDITION: `datapack create {PACK}` made {}",
        dir.display()
    );
    for (rel, body) in files {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap())
            .unwrap_or_else(|e| panic!("ENV: mkdir {}: {e}", p.display()));
        std::fs::write(&p, body).unwrap_or_else(|e| panic!("ENV: write {}: {e}", p.display()));
    }
}

/// Fixture: `datapack create waudit "WAudit"`, writes `files`, `/reload`
/// (which selects the new pack, `ReloadCommand.discoverNewPacks`).
/// Preconditions only; the scenarios assert the behaviour.
pub(super) async fn install_pack(b: &Backend, c: &Client, files: &[(&str, &str)]) {
    expect_key(
        b,
        c,
        &format!("datapack create {PACK} \"WAudit\""),
        "commands.datapack.create.success",
    )
    .await;
    write_pack_files(b, files);
    expect_key(b, c, "reload", "commands.reload.success").await;
}

#[test]
fn edge_waudit_fn_support_self_check() {
    let r = Reply {
        err: true,
        key: "k".into(),
        args: vec!["1".into()],
        raw: vec![],
        text: Text(Nbt::End),
    };
    let mut bad = Vec::new();
    check(&mut bad, "x", &r, true, "k", Some(&["1"]));
    check(&mut bad, "x", &r, true, "k", None);
    assert!(bad.is_empty());
    check(&mut bad, "x", &r, false, "k", None);
    check(&mut bad, "x", &r, true, "k", Some(&["2"]));
    assert_eq!(bad.len(), 2);
}
