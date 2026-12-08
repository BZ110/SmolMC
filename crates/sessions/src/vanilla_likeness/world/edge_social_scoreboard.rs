//! `/scoreboard` and `/trigger` edge cases: objective tracking per display
//! slot, objective modification, score packets (display names, number
//! formats, auto-update), reset paths, criteria behaviour and late-joiner
//! synchronisation. `world/score_arithmetic.rs` already covers
//! `players operation`; this file does not repeat it. Awaiting independent
//! validation.
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `server/commands/ScoreboardCommand.java`: `setDisplaySlot` throws
//!   `display.alreadySet` for the same objective, `clearDisplaySlot`
//!   `display.alreadyEmpty`; `setDisplayName`, `setRenderType` and
//!   `setDisplayAutoUpdate` return silently when unchanged; `setObjectiveFormat`
//!   always applies; `players set/add/remove` use `getWritableObjective`
//!   (`arguments.objective.readonly` for read-only criteria); `add`/`remove`
//!   take `integer(0)`; `enableTrigger` (`players.enable.invalid` for a
//!   non-trigger objective, `players.enable.failed` when nothing unlocked).
//! - `server/ServerScoreboard.java`: `setDisplayObjective` 95-118 (an old
//!   objective still shown elsewhere gets `SetDisplayObjective(slot, null)`,
//!   otherwise `stopTrackingObjective`; a new untracked objective gets
//!   `startTrackingObjective`), `getStartTrackingPackets` (SetObjective 0,
//!   one SetDisplayObjective per slot showing it in `DisplaySlot` order, one
//!   SetScore per score), `getStopTrackingPackets` (SetObjective 1),
//!   `onScoreChanged` (SetScore only for tracked objectives), `onPlayerRemoved`
//!   (ResetScore(owner, null) whenever any objective is tracked),
//!   `onPlayerScoreRemoved` (ResetScore(owner, objective) only if tracked),
//!   `onObjectiveChanged` (SetObjective 2 if tracked).
//! - `world/scores/Scoreboard.java`: `getOrCreatePlayerScore` 80-175 (a new
//!   score always syncs once; `set` syncs only on a value change or, with
//!   `displayAutoUpdate`, a new holder display name; `display` syncs on a new
//!   score or a changed display; `numberFormatOverride` always syncs;
//!   `setLocked` syncs only a new score), `resetSinglePlayerScore` 218-235 (the
//!   last score of a holder removes the holder: `onPlayerRemoved`),
//!   `removeObjective` 243-266 (clears slots through the overridden
//!   `setDisplayObjective`).
//! - `world/scores/Score.java`: new scores are locked. `server/commands/
//!   TriggerCommand.java`: unlocked score required (`failed.unprimed`), a
//!   trigger objective required (`failed.invalid`), the score is locked again.
//! - `world/scores/DisplaySlot.java` ids: list 0, sidebar 1, below_name 2,
//!   sidebar.team.<colour> 3 + `TeamColor` id. `world/scores/criteria/
//!   ObjectiveCriteria.java`: health/food/air/armor/xp/level are read-only;
//!   health renders HEARTS (1), the rest INTEGER (0).
//! - `server/level/ServerPlayer.java` `doTick` 773-810: criteria scores
//!   update when the value differs from the last recorded one
//!   (health + absorption, food, air, armor, total experience, level; each
//!   `Mth.ceil`).
//! - Packets: `ClientboundSetObjectivePacket`, `ClientboundSetDisplayObjective
//!   Packet` (null objective → ""), `ClientboundSetScorePacket`,
//!   `ClientboundResetScorePacket` (nullable objective).
use super::edge_social_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Nbt;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};

#[derive(Clone, Debug, PartialEq)]
enum Sb {
    Obj(ObjectivePkt),
    Disp(i32, String),
    Score(ScorePkt),
    Reset(String, Option<String>),
}

/// Scoreboard packets (objectives, display slots, scores, resets) in order.
fn trace(ev: &[Event]) -> Vec<Sb> {
    use crate::vanilla_likeness::vanilla::play_cb as cb;
    ev.iter()
        .filter_map(|e| match &e.pkt {
            _ if e.id == cb::SET_OBJECTIVE => Some(Sb::Obj(decode_objective(&e.raw))),
            _ if e.id == cb::SET_SCORE => Some(Sb::Score(decode_score(&e.raw))),
            Cb::SetDisplayObjective { slot, name } => Some(Sb::Disp(*slot, name.clone())),
            Cb::ResetScore { owner, objective } => {
                Some(Sb::Reset(owner.clone(), objective.clone()))
            }
            _ => None,
        })
        .collect()
}

fn obj(name: &str, method: i8, display: &str, render: i32, format: Option<NumFmt>) -> Sb {
    Sb::Obj(ObjectivePkt {
        name: name.into(),
        method,
        display: Some(display.into()),
        render: Some(render),
        format,
    })
}
fn obj1(name: &str) -> Sb {
    Sb::Obj(ObjectivePkt {
        name: name.into(),
        method: 1,
        display: None,
        render: None,
        format: None,
    })
}
fn disp(slot: i32, name: &str) -> Sb {
    Sb::Disp(slot, name.into())
}
fn score_full(
    owner: &str,
    o: &str,
    value: i32,
    display: Option<&str>,
    format: Option<NumFmt>,
) -> Sb {
    Sb::Score(ScorePkt {
        owner: owner.into(),
        objective: o.into(),
        value,
        display: display.map(Into::into),
        format,
    })
}
fn score(owner: &str, o: &str, value: i32) -> Sb {
    score_full(owner, o, value, None, None)
}
fn reset(owner: &str, o: Option<&str>) -> Sb {
    Sb::Reset(owner.into(), o.map(Into::into))
}

/// `/scoreboard <a>` with feedback `key` and exactly `expect` scoreboard
/// packets.
async fn sb(b: &Backend, op: &Client, a: &str, key: &str, expect: Vec<Sb>) -> Vec<Event> {
    let ev = cmd(b, op, &format!("scoreboard {a}"), key).await;
    assert_eq!(
        trace(&ev),
        expect,
        "`/scoreboard {a}` scoreboard packets:\n{}",
        fmt_events(&ev)
    );
    ev
}

/// `/scoreboard <a>` answered by vanilla with no message: no feedback and
/// no scoreboard packet.
async fn sb_silent(b: &Backend, op: &Client, a: &str) {
    let ev = silent(b, op, OP, &format!("scoreboard {a}")).await;
    assert_eq!(trace(&ev), vec![], "`/scoreboard {a}` must send nothing");
}

async fn add(b: &Backend, op: &Client, name: &str, criteria: &str) {
    sb(
        b,
        op,
        &format!("objectives add {name} {criteria}"),
        "commands.scoreboard.objectives.add.success",
        vec![],
    )
    .await;
}

/// Adds `name` and shows it in `slot` (first display): SetObjective 0 and
/// the display packet.
async fn add_shown(
    b: &Backend,
    op: &Client,
    name: &str,
    criteria: &str,
    slot: (&str, i32),
    render: i32,
) {
    add(b, op, name, criteria).await;
    sb(
        b,
        op,
        &format!("objectives setdisplay {} {name}", slot.0),
        "commands.scoreboard.objectives.display.set",
        vec![obj(name, 0, name, render, None), disp(slot.1, name)],
    )
    .await;
}

const TEAM_COLORS: [&str; 16] = [
    "black",
    "dark_blue",
    "dark_green",
    "dark_aqua",
    "dark_red",
    "dark_purple",
    "gold",
    "gray",
    "dark_gray",
    "blue",
    "green",
    "aqua",
    "red",
    "light_purple",
    "yellow",
    "white",
];

/// VANILLA: `ServerScoreboard.setDisplayObjective`, `DisplaySlot` ids,
///   `ScoreboardCommand.setDisplaySlot`, `ScoreboardSlotArgument`.
/// EXPECT: adding objective `so` ("Disp") sends nothing; `setdisplay list`
///   sends SetObjective 0 ("Disp", integer, no format) then
///   SetDisplayObjective(0, so); each further slot (sidebar 1, below_name 2,
///   sidebar.team.<colour> 3..=18) sends only SetDisplayObjective(id, so);
///   `setdisplay list so` again fails `display.alreadySet` with no packet;
///   an unknown slot fails `argument.scoreboardDisplaySlot.invalid`.
/// DETECTS: wrong slot ids, re-sending SetObjective for a tracked objective,
///   packets for untracked objectives.
async fn display_slots(b: &Backend) {
    let op = op_join(b, OP).await;
    sb(
        b,
        &op,
        "objectives add so dummy \"Disp\"",
        "commands.scoreboard.objectives.add.success",
        vec![],
    )
    .await;
    sb(
        b,
        &op,
        "objectives setdisplay list so",
        "commands.scoreboard.objectives.display.set",
        vec![obj("so", 0, "Disp", 0, None), disp(0, "so")],
    )
    .await;
    let mut slots = vec![("sidebar".to_string(), 1), ("below_name".to_string(), 2)];
    for (i, c) in TEAM_COLORS.iter().enumerate() {
        slots.push((format!("sidebar.team.{c}"), 3 + i as i32));
    }
    for (slot, id) in slots {
        sb(
            b,
            &op,
            &format!("objectives setdisplay {slot} so"),
            "commands.scoreboard.objectives.display.set",
            vec![disp(id, "so")],
        )
        .await;
    }
    sb(
        b,
        &op,
        "objectives setdisplay list so",
        "commands.scoreboard.objectives.display.alreadySet",
        vec![],
    )
    .await;
    sb(
        b,
        &op,
        "objectives setdisplay sidebar.team.pink so",
        "argument.scoreboardDisplaySlot.invalid",
        vec![],
    )
    .await;
    op.assert_healthy();
}

/// VANILLA: `ScoreboardCommand.clearDisplaySlot`, `ServerScoreboard.
///   setDisplayObjective` 95-118, `onScoreChanged` (tracked only).
/// EXPECT: `sc` in list and sidebar; clearing sidebar sends
///   SetDisplayObjective(1, "") and `display.cleared`; clearing it again
///   fails `display.alreadyEmpty`; clearing list (its last slot) sends only
///   SetObjective(sc, 1); a later score change on the now untracked
///   objective sends nothing.
/// DETECTS: stop-tracking while still displayed, a display packet when the
///   objective is dropped, score packets for untracked objectives.
async fn display_clear(b: &Backend) {
    let op = op_join(b, OP).await;
    add_shown(b, &op, "sc", "dummy", ("list", 0), 0).await;
    let set = "commands.scoreboard.objectives.display.set";
    sb(
        b,
        &op,
        "objectives setdisplay sidebar sc",
        set,
        vec![disp(1, "sc")],
    )
    .await;
    let cleared = "commands.scoreboard.objectives.display.cleared";
    sb(
        b,
        &op,
        "objectives setdisplay sidebar",
        cleared,
        vec![disp(1, "")],
    )
    .await;
    sb(
        b,
        &op,
        "objectives setdisplay sidebar",
        "commands.scoreboard.objectives.display.alreadyEmpty",
        vec![],
    )
    .await;
    sb(
        b,
        &op,
        "objectives setdisplay list",
        cleared,
        vec![obj1("sc")],
    )
    .await;
    sb(
        b,
        &op,
        "players set Foo sc 3",
        "commands.scoreboard.players.set.success.single",
        vec![],
    )
    .await;
    op.assert_healthy();
}

/// VANILLA: `ServerScoreboard.setDisplayObjective` (old objective in no
///   other slot → `stopTrackingObjective`; new untracked objective →
///   `startTrackingObjective` with its existing scores).
/// EXPECT: Foo has 7 in untracked `rb`; `ra` in the sidebar; showing `rb`
///   in the sidebar sends, in order, SetObjective(ra, 1), SetObjective(rb, 0),
///   SetDisplayObjective(1, rb), SetScore(Foo, rb, 7).
/// DETECTS: leaving the replaced objective tracked, a missing score
///   backfill, wrong ordering.
async fn display_replace(b: &Backend) {
    let op = op_join(b, OP).await;
    add(b, &op, "ra", "dummy").await;
    add(b, &op, "rb", "dummy").await;
    sb(
        b,
        &op,
        "players set Foo rb 7",
        "commands.scoreboard.players.set.success.single",
        vec![],
    )
    .await;
    let set = "commands.scoreboard.objectives.display.set";
    sb(
        b,
        &op,
        "objectives setdisplay sidebar ra",
        set,
        vec![obj("ra", 0, "ra", 0, None), disp(1, "ra")],
    )
    .await;
    sb(
        b,
        &op,
        "objectives setdisplay sidebar rb",
        set,
        vec![
            obj1("ra"),
            obj("rb", 0, "rb", 0, None),
            disp(1, "rb"),
            score("Foo", "rb", 7),
        ],
    )
    .await;
    op.assert_healthy();
}

/// VANILLA: `Scoreboard.removeObjective` 243-266 → overridden
///   `setDisplayObjective(slot, null)` per slot in `DisplaySlot` order →
///   `onObjectiveRemoved`; `ObjectiveArgument` (`arguments.objective.notFound`).
/// EXPECT: `rm` in list and below_name with Foo = 2: removing it sends
///   SetDisplayObjective(0, "") then SetObjective(rm, 1) and nothing else;
///   `players get Foo rm` then fails `arguments.objective.notFound[rm]`;
///   removing an undisplayed objective sends nothing.
/// DETECTS: per-score resets on removal, a second SetObjective 1, display
///   packets for every slot.
async fn remove_displayed(b: &Backend) {
    let op = op_join(b, OP).await;
    add_shown(b, &op, "rm", "dummy", ("list", 0), 0).await;
    let set = "commands.scoreboard.objectives.display.set";
    sb(
        b,
        &op,
        "objectives setdisplay below_name rm",
        set,
        vec![disp(2, "rm")],
    )
    .await;
    sb(
        b,
        &op,
        "players set Foo rm 2",
        "commands.scoreboard.players.set.success.single",
        vec![score("Foo", "rm", 2)],
    )
    .await;
    let removed = "commands.scoreboard.objectives.remove.success";
    sb(
        b,
        &op,
        "objectives remove rm",
        removed,
        vec![disp(0, ""), obj1("rm")],
    )
    .await;
    sb(
        b,
        &op,
        "players get Foo rm",
        "arguments.objective.notFound",
        vec![],
    )
    .await;
    add(b, &op, "ru", "dummy").await;
    sb(b, &op, "objectives remove ru", removed, vec![]).await;
    op.assert_healthy();
}

/// VANILLA: `ScoreboardCommand.setDisplayName`/`setRenderType`/
///   `setDisplayAutoUpdate` (silent when unchanged), `Objective` setters →
///   `ServerScoreboard.onObjectiveChanged` (SetObjective 2 when tracked;
///   `displayAutoUpdate` is not on the wire).
/// EXPECT: displayname "New" → SetObjective(md, 2, "New", 0) and
///   `modify.displayname`; repeated → no message, no packet; rendertype
///   hearts → (.., 1) `modify.rendertype`; repeated → silent; rendertype
///   integer → (.., 0); displayautoupdate true → (.., "New", 0)
///   `modify.displayAutoUpdate.enable`; repeated → silent; false → disable.
/// DETECTS: feedback or packets for unchanged values, wrong RenderType
///   ordinal, auto-update changes not re-sending the objective.
async fn modify_objective(b: &Backend) {
    let op = op_join(b, OP).await;
    add_shown(b, &op, "md", "dummy", ("list", 0), 0).await;
    let m = "commands.scoreboard.objectives.modify";
    sb(
        b,
        &op,
        "objectives modify md displayname \"New\"",
        &format!("{m}.displayname"),
        vec![obj("md", 2, "New", 0, None)],
    )
    .await;
    sb_silent(b, &op, "objectives modify md displayname \"New\"").await;
    sb(
        b,
        &op,
        "objectives modify md rendertype hearts",
        &format!("{m}.rendertype"),
        vec![obj("md", 2, "New", 1, None)],
    )
    .await;
    sb_silent(b, &op, "objectives modify md rendertype hearts").await;
    sb(
        b,
        &op,
        "objectives modify md rendertype integer",
        &format!("{m}.rendertype"),
        vec![obj("md", 2, "New", 0, None)],
    )
    .await;
    sb(
        b,
        &op,
        "objectives modify md displayautoupdate true",
        &format!("{m}.displayAutoUpdate.enable"),
        vec![obj("md", 2, "New", 0, None)],
    )
    .await;
    sb_silent(b, &op, "objectives modify md displayautoupdate true").await;
    sb(
        b,
        &op,
        "objectives modify md displayautoupdate false",
        &format!("{m}.displayAutoUpdate.disable"),
        vec![obj("md", 2, "New", 0, None)],
    )
    .await;
    op.assert_healthy();
}

fn red_style() -> Nbt {
    Nbt::Compound(vec![("color".into(), Nbt::String("red".into()))])
}

/// VANILLA: `ScoreboardCommand.addNumberFormats`/`setObjectiveFormat`
///   (always applies), `NumberFormatTypes` (0 blank, 1 styled, 2 fixed).
/// EXPECT: numberformat blank / fixed "X" / styled {"color":"red"} each
///   send SetObjective(nf, 2) with that format and
///   `modify.objectiveFormat.set`; numberformat with no argument sends it
///   with no format and `modify.objectiveFormat.clear`, also when repeated.
/// DETECTS: wrong format type ids, dropping the style, suppressing a
///   repeated clear.
async fn objective_number_format(b: &Backend) {
    let op = op_join(b, OP).await;
    add_shown(b, &op, "nf", "dummy", ("list", 0), 0).await;
    let k = "commands.scoreboard.objectives.modify.objectiveFormat";
    for (arg, fmt) in [
        ("blank", NumFmt::Blank),
        ("fixed \"X\"", NumFmt::Fixed("X".into())),
        ("styled {\"color\":\"red\"}", NumFmt::Styled(red_style())),
    ] {
        sb(
            b,
            &op,
            &format!("objectives modify nf numberformat {arg}"),
            &format!("{k}.set"),
            vec![obj("nf", 2, "nf", 0, Some(fmt))],
        )
        .await;
    }
    for _ in 0..2 {
        sb(
            b,
            &op,
            "objectives modify nf numberformat",
            &format!("{k}.clear"),
            vec![obj("nf", 2, "nf", 0, None)],
        )
        .await;
    }
    op.assert_healthy();
}

/// Waits `n` ticks and returns the scoreboard trace of `c` since `m`.
async fn settle_trace(b: &Backend, c: &Client, m: usize, n: u64) -> Vec<Sb> {
    b.tick(n).await;
    trace(&c.events_since(m))
}

/// Latest SetHealth `(health, food)` seen by `c`.
fn vitals(c: &Client) -> Option<(f32, i32)> {
    c.st().health.map(|h| (h.0, h.1))
}

/// VANILLA: `ObjectiveCriteria.HEALTH` (read-only, HEARTS), `ServerPlayer.
///   doTick` 779-782 (`Mth.ceil(health + absorption)` when it differs from
///   the last recorded float), `ObjectiveArgument.getWritableObjective`.
///   Natural regeneration is switched off so health only changes by
///   `/damage` (`DamageCommand`, generic damage does not scale with
///   difficulty; the 10-tick hurt cooldown is waited out).
/// EXPECT: SetObjective(hp, 0, render 1); no SetScore for 5 ticks (health
///   unchanged since before the objective existed); `players set` fails
///   `arguments.objective.readonly[hp]`; 3 damage → SetScore 17; 0.5 more
///   (16.5) → no SetScore (ceil stays 17); 0.5 more (16.0) → SetScore 16.
/// DETECTS: rounding down or to nearest, a score on objective creation,
///   writable health objectives, integer health tracking.
async fn health_criterion(b: &Backend) {
    let op = op_join(b, OP).await;
    cmd(
        b,
        &op,
        "gamerule natural_health_regeneration false",
        "commands.gamerule.set",
    )
    .await;
    add_shown(b, &op, "hp", "health", ("list", 0), 1).await;
    let m = op.mark();
    assert_eq!(
        settle_trace(b, &op, m, 5).await,
        vec![],
        "no health score yet"
    );
    sb(
        b,
        &op,
        "players set SocialOp hp 5",
        "arguments.objective.readonly",
        vec![],
    )
    .await;
    for (amount, health, expect) in [
        (3.0, 17.0, Some(17)),
        (0.5, 16.5, None),
        (0.5, 16.0, Some(16)),
    ] {
        let m = op.mark();
        cmd(
            b,
            &op,
            &format!("damage SocialOp {amount} minecraft:generic"),
            "commands.damage.success",
        )
        .await;
        let got = settle_trace(b, &op, m, 15).await;
        assert_eq!(
            vitals(&op).map(|v| v.0),
            Some(health),
            "PRECONDITION health"
        );
        let want = expect.map(|v| vec![score(OP, "hp", v)]).unwrap_or_default();
        assert_eq!(got, want, "health {health}: hp score packets");
    }
    op.assert_healthy();
}

/// VANILLA: `ServerPlayer.doTick` 799-808 (`totalExperience` → xp,
///   `experienceLevel` → level), `ExperienceCommand` (`set levels` leaves
///   total experience alone; 10 points at level 3 stay below the 13 needed).
/// EXPECT: lv (list) and xp (sidebar): `xp add 3 levels` → SetScore(lv, 3)
///   only; `xp add 10 points` → SetScore(xp, 10) only; `xp set 5 levels` →
///   SetScore(lv, 5) only.
/// DETECTS: mixing the two criteria, scoring progress instead of totals,
///   missing criteria updates.
async fn level_xp_criteria(b: &Backend) {
    let op = op_join(b, OP).await;
    add_shown(b, &op, "lv", "level", ("list", 0), 0).await;
    add_shown(b, &op, "xp", "xp", ("sidebar", 1), 0).await;
    for (c, key, want) in [
        (
            "xp add SocialOp 3 levels",
            "commands.experience.add.levels.success.single",
            score(OP, "lv", 3),
        ),
        (
            "xp add SocialOp 10 points",
            "commands.experience.add.points.success.single",
            score(OP, "xp", 10),
        ),
        (
            "xp set SocialOp 5 levels",
            "commands.experience.set.levels.success.single",
            score(OP, "lv", 5),
        ),
    ] {
        let m = op.mark();
        cmd(b, &op, c, key).await;
        assert_eq!(settle_trace(b, &op, m, 3).await, vec![want], "after `/{c}`");
    }
    op.assert_healthy();
}

/// VANILLA: `ServerPlayer.doTick` 794-797 (`getArmorValue`), iron
///   chestplate armor 6, diamond helmet 3 (`world/item/equipment/
///   ArmorMaterials.java`).
/// EXPECT: SetScore(ar, 6) after equipping the chestplate, SetScore(ar, 9)
///   after adding the helmet.
/// DETECTS: armor criterion not tracked or counting items instead of points.
async fn armor_criterion(b: &Backend) {
    let op = op_join(b, OP).await;
    add_shown(b, &op, "ar", "armor", ("list", 0), 0).await;
    for (slot, item, v) in [
        ("armor.chest", "iron_chestplate", 6),
        ("armor.head", "diamond_helmet", 9),
    ] {
        let m = op.mark();
        cmd_any(
            b,
            &op,
            &format!("item replace entity SocialOp {slot} with minecraft:{item}"),
            &[
                "commands.item.entity.replace.success.single",
                "commands.item.entity.replace.success.single.known_item",
            ],
        )
        .await;
        assert_eq!(
            settle_trace(b, &op, m, 3).await,
            vec![score(OP, "ar", v)],
            "{item}"
        );
    }
    op.assert_healthy();
}

/// VANILLA: `MobEffects.HUNGER` (`HungerMobEffect.applyEffectTick`: 0.005 ×
///   (amplifier + 1) exhaustion per tick), `FoodData.tick` (saturation first,
///   then food, 1 per 4 exhaustion), `ServerPlayer.doTick` 773-788 (SetHealth
///   before the FOOD criterion in the same tick).
/// EXPECT: with hunger 255 for 60 ticks, the fd scores form the sequence
///   19, 18, 17, ... (one per food point, at least 3), and each equals the
///   food of the latest SetHealth before it.
/// DETECTS: food criterion not tracked, scores lagging or skipping food.
/// LIMITS: tick timing of each drop is not asserted (exhaustion order).
async fn food_criterion(b: &Backend) {
    let op = op_join(b, OP).await;
    add_shown(b, &op, "fd", "food", ("list", 0), 0).await;
    let m = op.mark();
    cmd(
        b,
        &op,
        "effect give SocialOp minecraft:hunger 30 255 true",
        "commands.effect.give.success.single",
    )
    .await;
    b.tick(60).await;
    let ev = op.events_since(m);
    let mut last_food: Option<i32> = None;
    let mut seq = Vec::new();
    for e in &ev {
        match &e.pkt {
            Cb::Health { food, .. } => last_food = Some(*food),
            _ if e.id == crate::vanilla_likeness::vanilla::play_cb::SET_SCORE => {
                let s = decode_score(&e.raw);
                if s.objective == "fd" {
                    assert_eq!(
                        Some(s.value),
                        last_food,
                        "fd score equals latest food:\n{}",
                        fmt_events(&ev)
                    );
                    seq.push(s.value);
                }
            }
            _ => {}
        }
    }
    assert!(seq.len() >= 3, "at least three food scores: {seq:?}");
    let want: Vec<i32> = (0..seq.len() as i32).map(|i| 19 - i).collect();
    assert_eq!(seq, want, "food scores drop one point at a time from 19");
    op.assert_healthy();
}

/// VANILLA: `LivingEntity.baseTick` (eyes in water, no respiration: air −1
///   per tick, `decreaseAirSupply`), `ServerPlayer.doTick` 789-792.
/// EXPECT: after water is placed at the feet and head of SocialOp, the air
///   scores are 299, 298, 297, ... (consecutive, at least 5 within 20
///   ticks).
/// DETECTS: air criterion not tracked, air dropping by more than one.
async fn air_criterion(b: &Backend) {
    let op = op_join(b, OP).await;
    place(b, &op, OP, [0.5, 64.0, 0.5], true).await;
    add_shown(b, &op, "air", "air", ("list", 0), 0).await;
    let m = op.mark();
    for y in [64, 65] {
        cmd(
            b,
            &op,
            &format!("setblock 0 {y} 0 minecraft:water"),
            "commands.setblock.success",
        )
        .await;
    }
    b.tick(20).await;
    let seq: Vec<i32> = scores(&op.events_since(m))
        .into_iter()
        .filter(|s| s.objective == "air" && s.owner == OP)
        .map(|s| s.value)
        .collect();
    assert!(seq.len() >= 5, "at least five air scores: {seq:?}");
    let want: Vec<i32> = (0..seq.len() as i32).map(|i| 299 - i).collect();
    assert_eq!(seq, want, "air scores fall by one per tick from 299");
    op.assert_healthy();
}

/// VANILLA: `ScoreboardCommand.enableTrigger`, `TriggerCommand`
///   (permission level 0), `Score` locked by default, `ScoreAccess.setLocked`
///   (syncs only a new score).
/// EXPECT (B = non-operator "Trigger", objective `tr` shown in list):
///   B `trigger tr` → `commands.trigger.failed.unprimed`; `enable` →
///   SetScore(Trigger, tr, 0) and `players.enable.success.single`; `enable`
///   again → `players.enable.failed`; B `trigger tr` → SetScore 1 and
///   `trigger.simple.success`; again → unprimed; `enable` → no packet; B
///   `trigger tr add 5` → 6; `enable`; `trigger tr set 2` → 2; `enable`;
///   `trigger tr set 2` → no packet, `trigger.set.success`. On a dummy
///   objective: `enable` → `players.enable.invalid`, `trigger` →
///   `trigger.failed.invalid`.
/// DETECTS: triggers usable without enabling, scores left unlocked, packets
///   on lock changes, operator-only `/trigger`.
async fn trigger_lifecycle(b: &Backend) {
    let op = op_join(b, OP).await;
    add_shown(b, &op, "tr", "trigger", ("list", 0), 0).await;
    let t = plain_join(b, "Trigger").await;
    // `/trigger` from the non-operator; packets observed on its own client.
    let trig = |c: &'static str, key: &'static str, want: Vec<Sb>| {
        let t = &t;
        async move {
            let ev = cmd(b, t, c, key).await;
            assert_eq!(trace(&ev), want, "`/{c}` by Trigger:\n{}", fmt_events(&ev));
        }
    };
    let en = "commands.scoreboard.players.enable.success.single";
    let enable = "players enable Trigger tr";
    trig("trigger tr", "commands.trigger.failed.unprimed", vec![]).await;
    sb(b, &op, enable, en, vec![score("Trigger", "tr", 0)]).await;
    sb(
        b,
        &op,
        enable,
        "commands.scoreboard.players.enable.failed",
        vec![],
    )
    .await;
    trig(
        "trigger tr",
        "commands.trigger.simple.success",
        vec![score("Trigger", "tr", 1)],
    )
    .await;
    trig("trigger tr", "commands.trigger.failed.unprimed", vec![]).await;
    sb(b, &op, enable, en, vec![]).await;
    trig(
        "trigger tr add 5",
        "commands.trigger.add.success",
        vec![score("Trigger", "tr", 6)],
    )
    .await;
    sb(b, &op, enable, en, vec![]).await;
    trig(
        "trigger tr set 2",
        "commands.trigger.set.success",
        vec![score("Trigger", "tr", 2)],
    )
    .await;
    sb(b, &op, enable, en, vec![]).await;
    trig("trigger tr set 2", "commands.trigger.set.success", vec![]).await;
    add(b, &op, "dm", "dummy").await;
    sb(
        b,
        &op,
        "players enable Trigger dm",
        "commands.scoreboard.players.enable.invalid",
        vec![],
    )
    .await;
    trig("trigger dm", "commands.trigger.failed.invalid", vec![]).await;
    op.assert_healthy();
    t.assert_healthy();
}

/// VANILLA: `ScoreboardCommand.setScore`/`addScore`/`removeScore`,
///   `Scoreboard.getOrCreatePlayerScore` `set` (sync on value change or a
///   new score), `CommandResponseTracker` (set: NON_ZERO, so a single 0
///   reports `.multiple`; add/remove: ANY), `integer(0)` for add/remove.
/// EXPECT (`sv` shown): `set Foo 0` → SetScore 0 (new score) and
///   `set.success.multiple`; again → no packet; `add Foo 0` → no packet,
///   `add.success.single`; `remove Foo 0` → no packet; `add Foo -1` →
///   `argument.integer.low`; `set Foo 5` → SetScore 5; `add Bar 0` (new
///   holder) → SetScore(Bar, 0); `get Foo` → 5.
/// DETECTS: packets for unchanged scores, a missing first sync of a zero
///   score, negative add amounts.
async fn value_semantics(b: &Backend) {
    let op = op_join(b, OP).await;
    add_shown(b, &op, "sv", "dummy", ("list", 0), 0).await;
    let p = "commands.scoreboard.players";
    sb(
        b,
        &op,
        "players set Foo sv 0",
        &format!("{p}.set.success.multiple"),
        vec![score("Foo", "sv", 0)],
    )
    .await;
    sb(
        b,
        &op,
        "players set Foo sv 0",
        &format!("{p}.set.success.multiple"),
        vec![],
    )
    .await;
    sb(
        b,
        &op,
        "players add Foo sv 0",
        &format!("{p}.add.success.single"),
        vec![],
    )
    .await;
    sb(
        b,
        &op,
        "players remove Foo sv 0",
        &format!("{p}.remove.success.single"),
        vec![],
    )
    .await;
    sb(
        b,
        &op,
        "players add Foo sv -1",
        "argument.integer.low",
        vec![],
    )
    .await;
    sb(
        b,
        &op,
        "players set Foo sv 5",
        &format!("{p}.set.success.single"),
        vec![score("Foo", "sv", 5)],
    )
    .await;
    sb(
        b,
        &op,
        "players add Bar sv 0",
        &format!("{p}.add.success.single"),
        vec![score("Bar", "sv", 0)],
    )
    .await;
    let ev = sb(
        b,
        &op,
        "players get Foo sv",
        &format!("{p}.get.success"),
        vec![],
    )
    .await;
    assert_eq!(int_arg(&feedback(&ev, &format!("{p}.get.success")), 1), 5);
    op.assert_healthy();
}

/// VANILLA: `Scoreboard.resetSinglePlayerScore` 218-235,
///   `resetAllPlayerScores`, `ServerScoreboard.onPlayerRemoved` (ResetScore
///   with null objective whenever any objective is tracked) and
///   `onPlayerScoreRemoved` (only for tracked objectives),
///   `ScoreboardCommand.getScore` (`players.get.null`).
/// EXPECT: ra2 (list) and rb2 (sidebar) tracked, rc2 untracked.
///   Foo{ra2,rb2}: reset ra2 → ResetScore(Foo, ra2); reset rb2 (last score)
///   → ResetScore(Foo, null). Bar{ra2}: `reset Bar` → ResetScore(Bar, null).
///   `reset Baz` (no scores) → nothing, `reset.all.single`. `reset Qux ra2`
///   → nothing. Und{rc2}: reset rc2 → ResetScore(Und, null) although rc2
///   is not displayed. Mix{rc2,ra2}: reset rc2 → nothing. `get Nobody ra2`
///   → `players.get.null`.
/// DETECTS: always naming the objective, missing holder-removal resets,
///   resets for untracked objectives, failures on absent scores.
async fn reset_paths(b: &Backend) {
    let op = op_join(b, OP).await;
    add_shown(b, &op, "ra2", "dummy", ("list", 0), 0).await;
    add_shown(b, &op, "rb2", "dummy", ("sidebar", 1), 0).await;
    add(b, &op, "rc2", "dummy").await;
    let p = "commands.scoreboard.players";
    let set = format!("{p}.set.success.single");
    let one = format!("{p}.reset.specific.single");
    let all = format!("{p}.reset.all.single");
    sb(
        b,
        &op,
        "players set Foo ra2 1",
        &set,
        vec![score("Foo", "ra2", 1)],
    )
    .await;
    sb(
        b,
        &op,
        "players set Foo rb2 2",
        &set,
        vec![score("Foo", "rb2", 2)],
    )
    .await;
    sb(
        b,
        &op,
        "players reset Foo ra2",
        &one,
        vec![reset("Foo", Some("ra2"))],
    )
    .await;
    sb(
        b,
        &op,
        "players reset Foo rb2",
        &one,
        vec![reset("Foo", None)],
    )
    .await;
    sb(
        b,
        &op,
        "players set Bar ra2 3",
        &set,
        vec![score("Bar", "ra2", 3)],
    )
    .await;
    sb(b, &op, "players reset Bar", &all, vec![reset("Bar", None)]).await;
    sb(b, &op, "players reset Baz", &all, vec![]).await;
    sb(b, &op, "players reset Qux ra2", &one, vec![]).await;
    sb(b, &op, "players set Und rc2 4", &set, vec![]).await;
    sb(
        b,
        &op,
        "players reset Und rc2",
        &one,
        vec![reset("Und", None)],
    )
    .await;
    sb(b, &op, "players set Mix rc2 1", &set, vec![]).await;
    sb(
        b,
        &op,
        "players set Mix ra2 1",
        &set,
        vec![score("Mix", "ra2", 1)],
    )
    .await;
    sb(b, &op, "players reset Mix rc2", &one, vec![]).await;
    sb(
        b,
        &op,
        "players get Nobody ra2",
        &format!("{p}.get.null"),
        vec![],
    )
    .await;
    op.assert_healthy();
}

/// VANILLA: `ScoreboardCommand.setScoreDisplay` (feedback every time),
///   `ScoreAccess.display` (sync on a new score or a changed display),
///   `ClientboundSetScorePacket.display`.
/// EXPECT (`dn` shown): display name "Fancy" for new Foo → SetScore(Foo, 0,
///   "Fancy") and `display.name.set.success.single`; again → no packet;
///   clear → SetScore(Foo, 0, none) and `display.name.clear.success.single`;
///   again → no packet; set 4 → SetScore(4, none); "Fancy" again then set 5
///   → SetScore(5, "Fancy").
/// DETECTS: display names lost on value changes or not sent, redundant
///   packets.
async fn score_display_name(b: &Backend) {
    let op = op_join(b, OP).await;
    add_shown(b, &op, "dn", "dummy", ("list", 0), 0).await;
    let p = "commands.scoreboard.players";
    let set = format!("{p}.display.name.set.success.single");
    let clear = format!("{p}.display.name.clear.success.single");
    let fancy = "players display name Foo dn \"Fancy\"";
    sb(
        b,
        &op,
        fancy,
        &set,
        vec![score_full("Foo", "dn", 0, Some("Fancy"), None)],
    )
    .await;
    sb(b, &op, fancy, &set, vec![]).await;
    sb(
        b,
        &op,
        "players display name Foo dn",
        &clear,
        vec![score("Foo", "dn", 0)],
    )
    .await;
    sb(b, &op, "players display name Foo dn", &clear, vec![]).await;
    let s = format!("{p}.set.success.single");
    sb(
        b,
        &op,
        "players set Foo dn 4",
        &s,
        vec![score("Foo", "dn", 4)],
    )
    .await;
    sb(
        b,
        &op,
        fancy,
        &set,
        vec![score_full("Foo", "dn", 4, Some("Fancy"), None)],
    )
    .await;
    sb(
        b,
        &op,
        "players set Foo dn 5",
        &s,
        vec![score_full("Foo", "dn", 5, Some("Fancy"), None)],
    )
    .await;
    op.assert_healthy();
}

/// VANILLA: `ScoreboardCommand.setScoreNumberFormat`, `ScoreAccess.
///   numberFormatOverride` (always syncs).
/// EXPECT (`nfs` shown, Foo new): fixed "N" → SetScore(Foo, 0, format
///   Fixed N) and `display.numberFormat.set.success.single`, repeated → the
///   same packet again; blank → Blank; styled {"color":"red"} → Styled;
///   no argument → no format and `display.numberFormat.clear.success.single`.
/// DETECTS: dropped or deduplicated format overrides, wrong format types.
async fn score_number_format(b: &Backend) {
    let op = op_join(b, OP).await;
    add_shown(b, &op, "nfs", "dummy", ("list", 0), 0).await;
    let p = "commands.scoreboard.players.display.numberFormat";
    for (arg, fmt) in [
        ("fixed \"N\"", NumFmt::Fixed("N".into())),
        ("fixed \"N\"", NumFmt::Fixed("N".into())),
        ("blank", NumFmt::Blank),
        ("styled {\"color\":\"red\"}", NumFmt::Styled(red_style())),
    ] {
        sb(
            b,
            &op,
            &format!("players display numberformat Foo nfs {arg}"),
            &format!("{p}.set.success.single"),
            vec![score_full("Foo", "nfs", 0, None, Some(fmt))],
        )
        .await;
    }
    sb(
        b,
        &op,
        "players display numberformat Foo nfs",
        &format!("{p}.clear.success.single"),
        vec![score("Foo", "nfs", 0)],
    )
    .await;
    op.assert_healthy();
}

/// VANILLA: `Scoreboard.getOrCreatePlayerScore` `set` 99-121 (with
///   `displayAutoUpdate`, the holder's `getDisplayName()` becomes the score
///   display), `ScoreHolderArgument` (an online player's name resolves to
///   the player entity; `#fake` stays name-only with a null display name).
/// EXPECT: au1 (default) → SetScore(SocialOp, au1, 1) without display; au2
///   (displayautoupdate true) → SetScore(SocialOp, au2, 1, "SocialOp");
///   `#fake` on au2 → no display; setting SocialOp's au2 to 1 again → no
///   packet.
/// DETECTS: auto-update ignored, applied to name-only holders, or forcing
///   a resend when nothing changed.
async fn display_auto_update(b: &Backend) {
    let op = op_join(b, OP).await;
    add_shown(b, &op, "au1", "dummy", ("list", 0), 0).await;
    add_shown(b, &op, "au2", "dummy", ("sidebar", 1), 0).await;
    sb(
        b,
        &op,
        "objectives modify au2 displayautoupdate true",
        "commands.scoreboard.objectives.modify.displayAutoUpdate.enable",
        vec![obj("au2", 2, "au2", 0, None)],
    )
    .await;
    let set = "commands.scoreboard.players.set.success.single";
    sb(
        b,
        &op,
        "players set SocialOp au1 1",
        set,
        vec![score(OP, "au1", 1)],
    )
    .await;
    sb(
        b,
        &op,
        "players set SocialOp au2 1",
        set,
        vec![score_full(OP, "au2", 1, Some(OP), None)],
    )
    .await;
    sb(
        b,
        &op,
        "players set #fake au2 1",
        set,
        vec![score("#fake", "au2", 1)],
    )
    .await;
    sb(b, &op, "players set SocialOp au2 1", set, vec![]).await;
    op.assert_healthy();
}

/// VANILLA: `ScoreboardCommand.listTrackedPlayers`/`listTrackedPlayerScores`
///   /`listObjectives`, `ObjectiveCriteriaArgument` (`argument.criteria.invalid`).
/// EXPECT: `players list` → `players.list.empty`; after Foo gets a score in
///   pl → `players.list.success` with 1; `players list Foo` →
///   `players.list.entity.success[Foo,1]` plus one `players.list.entity.entry`;
///   `players list Nobody` → `players.list.entity.empty`; `objectives list`
///   with pl and ol2 → `objectives.list.success` with 2; an unknown criterion
///   fails `argument.criteria.invalid`.
/// DETECTS: wrong list branches or counts, accepting unknown criteria.
async fn lists(b: &Backend) {
    let op = op_join(b, OP).await;
    let p = "commands.scoreboard.players.list";
    sb(
        b,
        &op,
        "objectives list",
        "commands.scoreboard.objectives.list.empty",
        vec![],
    )
    .await;
    sb(b, &op, "players list", &format!("{p}.empty"), vec![]).await;
    add(b, &op, "pl", "dummy").await;
    sb(
        b,
        &op,
        "players set Foo pl 1",
        "commands.scoreboard.players.set.success.single",
        vec![],
    )
    .await;
    let ev = sb(b, &op, "players list", &format!("{p}.success"), vec![]).await;
    assert_eq!(int_arg(&feedback(&ev, &format!("{p}.success")), 0), 1);
    let ev = sb(
        b,
        &op,
        "players list Foo",
        &format!("{p}.entity.success"),
        vec![],
    )
    .await;
    assert_eq!(
        int_arg(&feedback(&ev, &format!("{p}.entity.success")), 1),
        1
    );
    let entries = chats(&ev)
        .iter()
        .filter(|t| key_matches(t, &format!("{p}.entity.entry")))
        .count();
    assert_eq!(entries, 1, "one entry line:\n{}", fmt_events(&ev));
    sb(
        b,
        &op,
        "players list Nobody",
        &format!("{p}.entity.empty"),
        vec![],
    )
    .await;
    add(b, &op, "ol2", "dummy").await;
    let k = "commands.scoreboard.objectives.list.success";
    let ev = sb(b, &op, "objectives list", k, vec![]).await;
    assert_eq!(int_arg(&feedback(&ev, k), 0), 2);
    sb(
        b,
        &op,
        "objectives add ol3 nonsense",
        "argument.criteria.invalid",
        vec![],
    )
    .await;
    op.assert_healthy();
}

/// VANILLA: `PlayerList.updateEntireScoreboard` 207-238 (teams, then per
///   display slot in `DisplaySlot` order the start-tracking packets of each
///   objective once), `ServerScoreboard.getStartTrackingPackets`.
/// EXPECT: objective js ("JS", fixed format "F") in list and sidebar, Foo =
///   3 with display "Fancy": a late joiner receives exactly SetObjective(js,
///   0, "JS", 0, Fixed F), SetDisplayObjective(0, js), SetDisplayObjective(1,
///   js), SetScore(Foo, js, 3, "Fancy").
/// DETECTS: missing joiner sync, duplicated objective packets per slot,
///   dropped display names or formats.
async fn joiner_sync(b: &Backend) {
    let op = op_join(b, OP).await;
    sb(
        b,
        &op,
        "objectives add js dummy \"JS\"",
        "commands.scoreboard.objectives.add.success",
        vec![],
    )
    .await;
    sb(
        b,
        &op,
        "objectives modify js numberformat fixed \"F\"",
        "commands.scoreboard.objectives.modify.objectiveFormat.set",
        vec![],
    )
    .await;
    for slot in ["list", "sidebar"] {
        cmd(
            b,
            &op,
            &format!("scoreboard objectives setdisplay {slot} js"),
            "commands.scoreboard.objectives.display.set",
        )
        .await;
    }
    cmd(
        b,
        &op,
        "scoreboard players set Foo js 3",
        "commands.scoreboard.players.set.success.single",
    )
    .await;
    cmd(
        b,
        &op,
        "scoreboard players display name Foo js \"Fancy\"",
        "commands.scoreboard.players.display.name.set.success.single",
    )
    .await;
    let late = plain_join(b, "LateScore").await;
    assert_eq!(
        trace(&late.events_since(0)),
        vec![
            obj("js", 0, "JS", 0, Some(NumFmt::Fixed("F".into()))),
            disp(0, "js"),
            disp(1, "js"),
            score_full("Foo", "js", 3, Some("Fancy"), None),
        ],
        "late joiner's scoreboard packets"
    );
    op.assert_healthy();
    late.assert_healthy();
}

social_cases! {
    scoreboard_every_display_slot_id_and_already_set: display_slots();
    scoreboard_clear_slot_keeps_or_stops_tracking: display_clear();
    scoreboard_replace_slot_stops_old_and_backfills_new: display_replace();
    scoreboard_remove_displayed_objective_packets: remove_displayed();
    scoreboard_modify_displayname_rendertype_autoupdate: modify_objective();
    scoreboard_modify_objective_number_formats: objective_number_format();
    scoreboard_health_criterion_hearts_ceil_and_readonly: health_criterion();
    scoreboard_level_and_xp_criteria: level_xp_criteria();
    scoreboard_armor_criterion: armor_criterion();
    scoreboard_food_criterion_tracks_food: food_criterion();
    scoreboard_air_criterion_counts_down: air_criterion();
    scoreboard_trigger_enable_and_lock_cycle: trigger_lifecycle();
    scoreboard_set_add_remove_zero_and_unchanged: value_semantics();
    scoreboard_reset_specific_all_and_holder_removal: reset_paths();
    scoreboard_score_display_name_set_clear: score_display_name();
    scoreboard_score_number_format_override: score_number_format();
    scoreboard_display_auto_update_uses_holder_name: display_auto_update();
    scoreboard_players_and_objectives_lists: lists();
    scoreboard_state_synced_to_late_joiner: joiner_sync();
}
