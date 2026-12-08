//! `/title` edge cases beyond the basic packet mapping in
//! `commands_matrix.rs`: time units and limits, per-target component
//! resolution, styles, multiple and missing targets, and that each
//! subcommand sends exactly one packet kind. Awaiting independent validation.
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `server/commands/TitleCommand.java`: `showTitle` resolves the component
//!   per target (`ComponentUtils.resolve` with the target as entity
//!   override) and sends only the matching packet; `sendPacketToPlayers`
//!   sends one packet per target; feedback `.single` with the player or
//!   `.multiple` with the count (`CommandResponseTracker`).
//! - `commands/arguments/TimeArgument.java` `parse` 46-62: float value times
//!   the unit (`t` and none 1, `s` 20, `d` 24000), `Math.round`; below the
//!   minimum 0 → `argument.time.tick_count_too_low[min, ticks]`; an unknown
//!   unit → `argument.time.invalid_unit`.
//! - `commands/arguments/EntityArgument.java`: `players()` with no match →
//!   `argument.entity.notfound.player`.
use super::edge_social_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Nbt;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Event, Spec, fmt_events};

#[derive(Clone, Debug, PartialEq)]
enum T {
    Title(String),
    Subtitle(String),
    Actionbar(String),
    Times(i32, i32, i32),
    Clear(bool),
    Overlay(String),
}

fn titles(ev: &[Event]) -> Vec<T> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::SetTitleText { text } => Some(T::Title(text.plain())),
            Cb::SetSubtitleText { text } => Some(T::Subtitle(text.plain())),
            Cb::SetActionBarText { text } => Some(T::Actionbar(text.plain())),
            Cb::SetTitlesAnimation {
                fade_in,
                stay,
                fade_out,
            } => Some(T::Times(*fade_in, *stay, *fade_out)),
            Cb::ClearTitles { reset_times } => Some(T::Clear(*reset_times)),
            Cb::SystemChat {
                text,
                overlay: true,
            } => Some(T::Overlay(text.plain())),
            _ => None,
        })
        .collect()
}

/// VANILLA: `TimeArgument.parse` (module doc), `TitleCommand.setTimes`.
/// EXPECT: `times 1s 2t 0` → (20, 2, 0); `times 0.5s 1d 3` → (10, 24000, 3);
///   `times 0.024s 0 0` → (0, 0, 0) (round(0.48)); `times -1 0 0` →
///   `argument.time.tick_count_too_low`; `times 1x 0 0` →
///   `argument.time.invalid_unit`; failures send nothing.
/// DETECTS: ignored units, truncation instead of rounding, negative times.
async fn times_units(b: &Backend) {
    let op = op_join(b, OP).await;
    for (a, want) in [
        ("1s 2t 0", (20, 2, 0)),
        ("0.5s 1d 3", (10, 24000, 3)),
        ("0.024s 0 0", (0, 0, 0)),
    ] {
        let ev = cmd(
            b,
            &op,
            &format!("title @s times {a}"),
            "commands.title.times.single",
        )
        .await;
        assert_eq!(
            titles(&ev),
            vec![T::Times(want.0, want.1, want.2)],
            "times {a}"
        );
    }
    for (a, key) in [
        ("-1 0 0", "argument.time.tick_count_too_low"),
        ("1x 0 0", "argument.time.invalid_unit"),
    ] {
        let ev = cmd(b, &op, &format!("title @s times {a}"), key).await;
        assert_eq!(titles(&ev), vec![], "times {a} sends nothing");
    }
    op.assert_healthy();
}

/// VANILLA: `TitleCommand.showTitle` (`ComponentUtils.resolve` with the
///   target as entity override) and the component codec.
/// EXPECT: `title @s title {"selector":"@s"}` arrives resolved to the plain
///   text "SocialOp"; `subtitle {"text":"A","color":"red","bold":true}`
///   keeps text "A", colour "red" and bold true.
/// DETECTS: unresolved selector components on the wire, dropped styles.
async fn resolution_and_style(b: &Backend) {
    let op = op_join(b, OP).await;
    let ev = cmd(
        b,
        &op,
        "title @s title {\"selector\":\"@s\"}",
        "commands.title.show.title.single",
    )
    .await;
    assert_eq!(titles(&ev), vec![T::Title(OP.into())]);
    let raw = ev
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::SetTitleText { text } => Some(text.clone()),
            _ => None,
        })
        .unwrap();
    assert!(
        raw.0.get("selector").is_none(),
        "selector resolved before sending: {raw:?}"
    );
    let ev = cmd(
        b,
        &op,
        "title @s subtitle {\"text\":\"A\",\"color\":\"red\",\"bold\":true}",
        "commands.title.show.subtitle.single",
    )
    .await;
    let sub = ev
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::SetSubtitleText { text } => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no subtitle:\n{}", fmt_events(&ev)));
    assert_eq!(sub.plain(), "A");
    assert_eq!(
        sub.0.get("color"),
        Some(&Nbt::String("red".into())),
        "{sub:?}"
    );
    assert_eq!(sub.0.get("bold"), Some(&Nbt::Byte(1)), "{sub:?}");
    op.assert_healthy();
}

/// VANILLA: `TitleCommand.sendPacketToPlayers`/`showTitle`,
///   `CommandResponseTracker` (`.multiple` with the count),
///   `EntityArgument.players()` (`argument.entity.notfound.player`).
/// EXPECT: with TitleViewer online, `title @a subtitle "S"` sends
///   SetSubtitleText("S") to both players and replies
///   `commands.title.show.subtitle.multiple` with 2; `title @a actionbar
///   "B"` likewise; `title @a[name=Nobody] title "x"` fails
///   `argument.entity.notfound.player` and sends nothing.
/// DETECTS: sending only to the source, wrong counts, a packet without
///   targets.
async fn multiple_targets(b: &Backend) {
    let op = op_join(b, OP).await;
    let v = plain_join(b, "TitleViewer").await;
    for (a, key, want) in [
        (
            "subtitle \"S\"",
            "commands.title.show.subtitle.multiple",
            T::Subtitle("S".into()),
        ),
        (
            "actionbar \"B\"",
            "commands.title.show.actionbar.multiple",
            T::Actionbar("B".into()),
        ),
    ] {
        let mv = v.mark();
        let ev = cmd(b, &op, &format!("title @a {a}"), key).await;
        assert_eq!(int_arg(&feedback(&ev, key), 0), 2, "target count");
        assert_eq!(titles(&ev), vec![want.clone()], "operator receives it");
        assert_eq!(
            titles(&v.events_since(mv)),
            vec![want],
            "viewer receives it"
        );
    }
    let mv = v.mark();
    let ev = cmd(
        b,
        &op,
        "title @a[name=Nobody] title \"x\"",
        "argument.entity.notfound.player",
    )
    .await;
    assert_eq!(titles(&ev), vec![]);
    assert_eq!(titles(&v.events_since(mv)), vec![]);
    op.assert_healthy();
    v.assert_healthy();
}

/// VANILLA: `TitleCommand` (each subcommand builds one packet type).
/// EXPECT: `title` → only SetTitleText; `subtitle` → only SetSubtitleText;
///   `actionbar` → only SetActionBarText (no overlay SystemChat); `times` →
///   only SetTitlesAnimation; `clear` → only ClearTitles(false); `reset` →
///   only ClearTitles(true).
/// DETECTS: implicit animation/clear packets, actionbar sent twice.
async fn one_packet_each(b: &Backend) {
    let op = op_join(b, OP).await;
    for (a, key, want) in [
        (
            "title \"T\"",
            "commands.title.show.title.single",
            T::Title("T".into()),
        ),
        (
            "subtitle \"U\"",
            "commands.title.show.subtitle.single",
            T::Subtitle("U".into()),
        ),
        (
            "actionbar \"A\"",
            "commands.title.show.actionbar.single",
            T::Actionbar("A".into()),
        ),
        (
            "times 1 2 3",
            "commands.title.times.single",
            T::Times(1, 2, 3),
        ),
        ("clear", "commands.title.cleared.single", T::Clear(false)),
        ("reset", "commands.title.reset.single", T::Clear(true)),
    ] {
        let m = op.mark();
        cmd(b, &op, &format!("title @s {a}"), key).await;
        b.tick(1).await;
        let ev = op.events_since(m);
        assert_eq!(titles(&ev), vec![want], "`/title @s {a}` title packets");
    }
    op.assert_healthy();
}

social_cases! {
    title_times_units_rounding_and_errors: times_units();
    title_component_resolved_per_target_and_styled: resolution_and_style();
    title_multiple_and_missing_targets: multiple_targets();
    title_each_subcommand_sends_one_packet_kind: one_packet_each();
}
