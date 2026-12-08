//! Scenarios whose stock server sends one clientbound packet above the
//! network crate's 256 KiB client frame limit, or more than its 8 MiB/s
//! per-connection work budget (World residual pass, fork 5). They run with
//! the opt-in `StockOptions::client_inbound_limit` (`edge_wres_misc_support::
//! wide`): `/recipe give @s *`, `advancement grant @s everything` with the
//! `show_advancement_messages` rule, and a rejoin inside the Nether. Status:
//! awaiting independent validation.
//!
//! VANILLA SOURCES (paths relative to `unz/net/minecraft/`)
//! - `server/commands/RecipeCommand.java`: `give <targets> *` passes
//!   `RecipeManager.getLearnableRecipes()` (every non-special recipe) to
//!   `ServerPlayer.awardRecipes` → `stats/ServerRecipeBook.addRecipes`, which
//!   adds every not-yet-known non-special recipe, collects one
//!   `ClientboundRecipeBookAddPacket.Entry` per display of each
//!   (`displayResolver.displaysForRecipe`), sends ONE RecipeBookAdd when the
//!   list is not empty and returns the entry count. `take * ` →
//!   `removeRecipes`: one RecipeBookRemove listing the display ids of every
//!   known recipe, returns that count. `CommandResponseTracker` replies
//!   `commands.recipe.give.success.single` / `take.success.single` [count,
//!   player display name] for one changed target, and `give.failed` /
//!   `take.failed` when nothing changed.
//! - `server/commands/AdvancementCommands.java` `Action.GRANT.perform`
//!   (skips advancements already done; `everything` = all loaded
//!   advancements, `showAdvancements` false), `server/PlayerAdvancements
//!   .java` `award` (on completion: rewards, then the announcement
//!   `chat.type.advancement.<frame>` [player, name] through
//!   `PlayerList.broadcastSystemMessage` when the display has
//!   `announce_to_chat` (default true) and `show_advancement_messages` is
//!   true). `data/minecraft/advancement/**`: 1866 advancements, 121 with a
//!   display that announces (86 `task`, 25 `challenge`, 10 `goal`); the only
//!   `minecraft:tick` criterion is `recipes/decorations/crafting_table`
//!   (no display), so a fresh player has no announcing advancement done.
//! - `server/level/ServerPlayer.java` `addAdditionalSaveData` (`Dimension`,
//!   481) and `SavedPosition` (2512): the saved level and position are what
//!   the next login spawns into (`PlayerList.placeNewPlayer`: Login with
//!   that dimension, then the position).
use super::edge_cmds_support::*;
use super::edge_waudit_cmd_support::{fargs, setup};
use super::edge_wres_misc_support::*;
use super::edge_wres_support::dual_with;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Event, fmt_events};
use crate::vanilla_likeness::vanilla::play_cb as cb;
use std::collections::BTreeMap;

/// VANILLA: module docs (RecipeCommand give/take `*`, ServerRecipeBook).
/// EXPECT: after the join settles, `/recipe give @s *` replies
///   `give.success.single` [N, player] where N is the entry count of the
///   single RecipeBookAdd it sends (N > 0); a second `give *` fails with
///   `give.failed` and sends no RecipeBookAdd; `take @s *` replies
///   `take.success.single` [M, player] with M the entry count of its single
///   RecipeBookRemove, and M = N + the entries of every RecipeBookAdd the
///   player got before the give (its join recipe book plus the
///   `crafting_table` unlock). The client stays connected throughout.
/// DETECTS: a count that is not the sent entry count, several packets per
///   command, special recipes or already-known recipes re-added, take not
///   removing everything known, a server that cannot send the ~1745-entry
///   book at all.
async fn recipe_give_all(b: &Backend) {
    let c = b.join("RecAll").await;
    op(b, &c).await;
    idle(b, 20).await;
    let (known, _) = list_total(&c.events_since(0), cb::RECIPE_BOOK_ADD);
    let m = c.mark();
    let t = expect_key(
        b,
        &c,
        "recipe give @s *",
        "commands.recipe.give.success.single",
    )
    .await;
    assert!(!is_failure(&t), "give * must succeed: {:?}", t.0);
    idle(b, 5).await;
    let ev = c.events_since(m);
    let (added, packets) = list_total(&ev, cb::RECIPE_BOOK_ADD);
    assert_eq!(
        packets,
        1,
        "ServerRecipeBook.addRecipes sends exactly one RecipeBookAdd:\n{}",
        fmt_events(&ev)
    );
    assert!(added > 0, "give * added no entries");
    assert_eq!(
        fargs(&t),
        vec![added.to_string(), "RecAll".to_string()],
        "give.success.single [entry count, player]"
    );
    let m = c.mark();
    exec_error(b, &c, "recipe give @s *", "commands.recipe.give.failed").await;
    assert_eq!(
        list_total(&c.events_since(m), cb::RECIPE_BOOK_ADD).1,
        0,
        "nothing left to add: no RecipeBookAdd"
    );
    let m = c.mark();
    let t = expect_key(
        b,
        &c,
        "recipe take @s *",
        "commands.recipe.take.success.single",
    )
    .await;
    idle(b, 5).await;
    let (removed, packets) = list_total(&c.events_since(m), cb::RECIPE_BOOK_REMOVE);
    assert_eq!(packets, 1, "one RecipeBookRemove");
    assert_eq!(
        fargs(&t),
        vec![removed.to_string(), "RecAll".to_string()],
        "take.success.single [removed entries, player]"
    );
    assert_eq!(
        removed,
        added + known,
        "take * removes every known display: {added} given + {known} known before"
    );
    c.assert_healthy();
}

fn announcement_frames(ev: &[Event], player: &str) -> BTreeMap<String, usize> {
    let mut by = BTreeMap::new();
    for t in msgs(ev) {
        if let Some(k) = key_of(&t).filter(|k| k.starts_with("chat.type.advancement.")) {
            let a = args_of(&t);
            assert_eq!(
                a.first().map(flat).as_deref(),
                Some(player),
                "{k}: first argument is the player"
            );
            *by.entry(k).or_insert(0) += 1;
        }
    }
    by
}

/// VANILLA: module docs (`everything`, `award` announcement gate).
/// EXPECT: `advancement grant @s everything` replies
///   `grant.many.to.one.success` [1866, player] (`AdvancementCommands
///   .perform` passes `advancements.size()`, every loaded advancement, not
///   the number changed). With the rule true, a peer
///   receives exactly 121 announcements: 86 `chat.type.advancement.task`,
///   25 `.challenge`, 10 `.goal`, each naming the granted player; with the
///   rule false, neither player receives any. Both clients stay connected.
/// DETECTS: announcements ignoring the rule, announcing displays with
///   `announce_to_chat: false` or without display, missing frames, double
///   announcements through reward cascades.
async fn advancement_everything(b: &Backend, rule: bool) {
    let o = b.join("AdvAll").await;
    op(b, &o).await;
    let p = b.join("AdvPeer").await;
    idle(b, 20).await;
    if !rule {
        expect_key(
            b,
            &o,
            "gamerule show_advancement_messages false",
            "commands.gamerule.set",
        )
        .await;
    }
    let (mo, mp) = (o.mark(), p.mark());
    let t = expect_key(
        b,
        &o,
        "advancement grant @s everything",
        "commands.advancement.grant.many.to.one.success",
    )
    .await;
    assert_eq!(
        fargs(&t),
        vec!["1866".to_string(), "AdvAll".to_string()],
        "grant.many.to.one.success [advancements.size(), player]"
    );
    if rule {
        wait_events(b, &p, mp, 200, "121 advancement announcements", |ev| {
            announcement_frames(ev, "AdvAll").values().sum::<usize>() >= 121
        })
        .await;
    }
    idle(b, 20).await;
    let want: BTreeMap<String, usize> = if rule {
        [("task", 86), ("challenge", 25), ("goal", 10)]
            .into_iter()
            .map(|(k, v)| (format!("chat.type.advancement.{k}"), v))
            .collect()
    } else {
        BTreeMap::new()
    };
    assert_eq!(
        announcement_frames(&p.events_since(mp), "AdvAll"),
        want,
        "peer announcements (rule {rule})"
    );
    assert_eq!(
        announcement_frames(&o.events_since(mo), "AdvAll"),
        want,
        "granted player's own announcements (rule {rule})"
    );
    o.assert_healthy();
    p.assert_healthy();
}

/// VANILLA: module docs (`Dimension` + `Pos` saved at logout and used by
///   the next login).
/// EXPECT: a player standing at (0.5, 64, 0.5) on an obsidian platform in
///   the Nether logs out and in again: its Login carries
///   `minecraft:the_nether`, its first PlayerPosition is exactly (0.5, 64,
///   0.5), it receives the Nether chunk (0, 0) with the platform, and the
///   connection survives the full Nether view arriving at once.
/// DETECTS: players saved in another dimension rejoining in the overworld
///   or at the spawn.
/// LIMITS: SmolMC: the harness gives a second connection a different
///   profile (`edge_dims_support` module docs), so the SmolMC test stops at
///   the operator gate before that matters.
async fn rejoin_in_nether(b: &Backend) {
    let c = b.join("NetherBack").await;
    op(b, &c).await;
    expect_key(
        b,
        &c,
        "execute in minecraft:the_nether run forceload add 0 0",
        "commands.forceload.added.single",
    )
    .await;
    expect_key(
        b,
        &c,
        "execute in minecraft:the_nether run fill -2 63 -2 2 63 2 minecraft:obsidian",
        "commands.fill.success",
    )
    .await;
    // Clearing the room may change nothing (then `fill.failed`): setup only.
    setup(
        b,
        &c,
        "execute in minecraft:the_nether run fill -2 64 -2 2 67 2 minecraft:air",
    )
    .await;
    idle(b, 5).await;
    let m = c.mark();
    c.send(
        crate::vanilla_likeness::harness::packets::out::chat_command(
            "execute in minecraft:the_nether run tp @s 0.5 64 0.5",
        ),
    );
    wait_events(b, &c, m, 100, "Respawn into the Nether", |ev| {
        ev.iter().any(|e| matches!(&e.pkt, Cb::Respawn { dimension, .. } if dimension == "minecraft:the_nether"))
    })
    .await;
    idle(b, 40).await;
    let s = match b {
        Backend::Stock(s) => s,
        Backend::SmolMc(_) => unreachable!("SmolMC stops at the operator gate"),
    };
    let lm = s.mark();
    c.disconnect().await;
    s.wait_line(
        lm,
        |l| l.contains("NetherBack left the game"),
        std::time::Duration::from_secs(20),
        "logout",
    )
    .await;
    let c = b.join("NetherBack").await;
    for _ in 0..200 {
        if block_at(&c, [0, 63, 0]).is_some() {
            break;
        }
        idle(b, 3).await;
    }
    idle(b, 20).await;
    let ev = c.events_since(0);
    let login = ev.iter().find_map(|e| match &e.pkt {
        Cb::Login { dimension, .. } => Some(dimension.clone()),
        _ => None,
    });
    assert_eq!(
        login.as_deref(),
        Some("minecraft:the_nether"),
        "Login dimension"
    );
    let pos = ev.iter().find_map(|e| match e.pkt {
        Cb::PlayerPosition { pos, .. } => Some(pos),
        _ => None,
    });
    assert_eq!(
        pos,
        Some([0.5, 64.0, 0.5]),
        "first PlayerPosition after the rejoin"
    );
    assert_eq!(
        block_at(&c, [0, 63, 0]),
        Some(crate::vanilla_likeness::vanilla::default_state("obsidian")),
        "Nether platform"
    );
    c.assert_healthy();
}

dual_with! {
    recipe_give_all_counts_the_single_book_add => recipe_give_all() [wide()];
    advancement_everything_announces_121_with_rule_true => advancement_everything(true) [wide()];
    advancement_everything_announces_nothing_with_rule_false => advancement_everything(false) [wide()];
    rejoin_inside_the_nether_restores_dimension_and_position => rejoin_in_nether() [wide()];
}
