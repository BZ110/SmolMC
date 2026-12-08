//! Capture of the vanilla 26.3 command data embedded by [`super::tree`].
//!
//! Run (needs the stock reference server, see
//! `docs/vanilla-likeness/README.md`):
//!
//! ```sh
//! scripts/capture_command_trees.sh
//! ```
//!
//! which runs this ignored test:
//! `cargo test -p smolmc-sessions --features vanilla-likeness
//!  commands::capture -- --ignored --nocapture`.
//!
//! It starts stock vanilla 26.3 (`smolmc-flat` profile) with `ops.json`
//! levels 1..=4 (`StockOptions::op`), joins one client per level (level 0
//! is a plain, non-operator join) and writes the payload (after the packet
//! ID) of the last `ClientboundCommandsPacket` each client received to
//! `crates/sessions/data/commands/level<N>.bin`. `Commands.sendCommands`
//! builds that tree with `fillUsableCommands(dispatcher.getRoot(), ...,
//! player.createCommandSourceStack())`, so file N is exactly the tree a
//! level-N player gets on join (`PlayerList.sendPlayerPermissionLevel`).
//!
//! It also records, as hex, the `ClientboundSystemChatPacket` payloads a
//! few commands produce (`golden-chat.txt`); the unit tests in
//! [`super::tests`] compare SmolMC's component encoder byte for byte with
//! them.
use crate::vanilla_likeness::harness::Client;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::stock::{Stock, StockOptions};
use crate::vanilla_likeness::vanilla::play_cb;
use std::fmt::Write as _;
use std::path::PathBuf;

fn data_dir() -> PathBuf {
    std::env::var_os("SMOLMC_COMMAND_DATA").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/commands"),
        PathBuf::from,
    )
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

async fn chat_after(stock: &Stock, clients: &[(&str, &Client)], who: &Client, cmd: &str) -> String {
    let marks: Vec<usize> = clients.iter().map(|(_, c)| c.mark()).collect();
    who.send(out::chat_command(cmd));
    for _ in 0..6 {
        stock.quiet().await;
    }
    let mut out = String::new();
    for ((name, c), mark) in clients.iter().zip(marks) {
        for e in c.events_since(mark) {
            if e.id == play_cb::SYSTEM_CHAT {
                let _ = writeln!(out, "{name}\t{cmd}\t{}", hex(&e.raw));
            }
        }
    }
    out
}

#[tokio::test]
#[ignore = "requires stock vanilla 26.3; writes crates/sessions/data/commands"]
async fn capture_vanilla_command_data() {
    let opts = StockOptions::default()
        .op("CapL1", 1)
        .op("CapL2", 2)
        .op("CapL3", 3)
        .op("CapL4", 4);
    let stock = Stock::start_with("smolmc-flat", opts).await;
    let names = ["CapL0", "CapL1", "CapL2", "CapL3", "CapL4"];
    let mut clients = Vec::new();
    for n in names {
        clients.push(stock.join(n).await);
    }
    for _ in 0..6 {
        stock.quiet().await;
    }
    let dir = data_dir();
    std::fs::create_dir_all(&dir).unwrap();
    for (level, c) in clients.iter().enumerate() {
        let ev = c.events_since(0);
        let tree = ev
            .iter()
            .rev()
            .find(|e| e.id == play_cb::COMMANDS)
            .expect("Commands packet");
        let entity = c.entity();
        let perm = ev
            .iter()
            .find(|e| e.id == play_cb::ENTITY_EVENT && e.raw.len() == 5)
            .map(|e| (i32::from_be_bytes(e.raw[..4].try_into().unwrap()), e.raw[4]));
        assert_eq!(perm, Some((entity, 24 + level as u8)), "{}", names[level]);
        std::fs::write(dir.join(format!("level{level}.bin")), &tree.raw).unwrap();
        println!("level {level}: {} bytes", tree.raw.len());
    }
    let all: Vec<(&str, &Client)> = names.iter().copied().zip(clients.iter()).collect();
    let owner = &clients[4];
    let plain = &clients[0];
    let mut golden = String::new();
    for cmd in [
        "xyzzy",
        "gamemode",
        "time set",
        "time set 1 extra",
        "gamemode creative @a[limit=0]",
        "op CapL0",
        "gamemode creative",
        "gamemode survival CapL0",
        "deop CapL0",
        "deop CapL0",
        "op CapL4",
        "time set 1000",
        "time add 20",
        "kill @s",
        "effect give @s speed 10 1",
        "effect clear @s",
        "give @s diamond 3",
        "clear @s",
        "tp @s 0 100 0",
        "summon cow 0 100 0",
        "title @s title \"Hi\"",
        "title @s actionbar \"Bar\"",
        "title @s clear",
        "bossbar add vl:b \"Boss\"",
        "bossbar set vl:b value 50",
        "bossbar remove vl:b",
        "time query daytime",
        "difficulty",
    ] {
        golden.push_str(&chat_after(&stock, &all, owner, cmd).await);
    }
    for cmd in [
        "gamemode creative",
        "seed",
        "msg @a hi",
        "random reset *",
        "aaaaaaaaaaaaaaaaaa",
        "list",
        "help me",
    ] {
        golden.push_str(&chat_after(&stock, &all, plain, cmd).await);
    }
    std::fs::write(dir.join("golden-chat.txt"), golden).unwrap();
}
