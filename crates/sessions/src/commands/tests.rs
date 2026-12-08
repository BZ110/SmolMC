//! Byte-for-byte checks of command feedback against stock 26.3 captures
//! (`data/commands/golden-chat.txt`, written by `capture.rs`).
use super::dispatch::Parser;
use super::ops::display_name;
use super::source::{FeedbackRules, Output, Source};
use super::*;
use smolmc_protocol_777::text::{Component, system_chat};

const GOLDEN: &str = include_str!("../../data/commands/golden-chat.txt");

fn golden(who: &str, cmd: &str) -> Vec<Vec<u8>> {
    GOLDEN
        .lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            let (w, c, h) = (f.next()?, f.next()?, f.next()?);
            (w == who && c == cmd).then(|| {
                let mut p = vec![0x7c];
                p.extend(
                    (0..h.len())
                        .step_by(2)
                        .map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap()),
                );
                p
            })
        })
        .collect()
}

fn world() -> smolmc_world::WorldHandle {
    smolmc_world::WorldHandle {
        id: smolmc_world::WorldId(1),
        generation: 1,
    }
}

/// Offline UUID of "CapL4" as captured (int array in the hover event).
const CAP_L4: [u8; 16] = {
    let ints: [i32; 4] = [427181850, -348375262, -1374459708, 1590337614];
    let mut u = [0u8; 16];
    let mut i = 0;
    while i < 4 {
        let b = ints[i].to_be_bytes();
        u[i * 4] = b[0];
        u[i * 4 + 1] = b[1];
        u[i * 4 + 2] = b[2];
        u[i * 4 + 3] = b[3];
        i += 1;
    }
    u
};

fn player(level: u8) -> Source {
    Source::player(
        1,
        CAP_L4,
        "CapL4".into(),
        level,
        [0.0; 3],
        [0.0; 2],
        world(),
    )
}

fn parse_failure(level: u8, cmd: &str) -> Vec<Vec<u8>> {
    let p = Parser { level }.parse(cmd);
    let e = p.finish(cmd).expect_err(cmd);
    let mut out = Output::default();
    report(&mut out, &player(level), &e, cmd);
    out.to_source
}

#[test]
fn parse_errors_match_stock_bytes() {
    for cmd in [
        "xyzzy",
        "gamemode",
        "time set",
        "time set 1 extra",
        "gamemode creative @a[limit=0]",
        "time query daytime",
    ] {
        assert_eq!(parse_failure(4, cmd), golden("CapL4", cmd), "/{cmd}");
    }
    for cmd in [
        "gamemode creative",
        "seed",
        "msg @a hi",
        "random reset *",
        "aaaaaaaaaaaaaaaaaa",
    ] {
        let g = golden("CapL0", cmd);
        // CapL0 also saw the owner's earlier `/gamemode creative` broadcast.
        assert_eq!(parse_failure(0, cmd), g[g.len() - 2..], "/{cmd}");
    }
}

#[test]
fn feedback_components_match_stock_bytes() {
    let ops = Operators::default();
    let src = player(4);
    let mut out = Output::default();
    out.success(
        &ops,
        FeedbackRules::default(),
        &src,
        tr("commands.op.success", vec!["CapL0".into()]),
        false,
    );
    assert_eq!(out.to_source, golden("CapL4", "op CapL0"));
    let admin = Component::translatable(
        "chat.type.admin",
        vec![
            display_name("CapL4", CAP_L4).into(),
            tr("commands.op.success", vec!["CapL0".into()]).into(),
        ],
    )
    .color(smolmc_protocol_777::text::Color::Gray)
    .italic();
    assert_eq!(
        vec![system_chat(&admin, false).unwrap()],
        golden("CapL1", "op CapL0")
    );
    let mode = tr(
        "commands.gamemode.success.self",
        vec![Component::key("gameMode.creative").into()],
    );
    assert_eq!(
        vec![system_chat(&mode, false).unwrap()],
        golden("CapL4", "gamemode creative")
    );
    let failed = Component::empty()
        .append(Component::key("commands.deop.failed"))
        .color(smolmc_protocol_777::text::Color::Red);
    assert_eq!(
        system_chat(&failed, false).unwrap(),
        golden("CapL4", "deop CapL0")[1]
    );
    let time = tr(
        "commands.time.set.absolute",
        vec!["minecraft:overworld".into(), 1000i32.into()],
    );
    assert_eq!(
        vec![system_chat(&time, false).unwrap()],
        golden("CapL4", "time set 1000")
    );
}
