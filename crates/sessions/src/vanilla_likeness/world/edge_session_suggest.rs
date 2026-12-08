//! Command suggestion requests (`edge_session`). Status: awaiting
//! independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `network/protocol/game/GameProtocols.java` (63-64): the serverbound
//!   suggestion packet uses `ServerboundCommandSuggestionPacket.STREAM_CODEC`
//!   (`stringUtf8(32500)`) only when `canUseCommandBlocks()`
//!   (`Player.canUseGameMasterBlocks`: `abilities.instabuild` AND
//!   `COMMANDS_GAMEMASTER`), otherwise `CHAT_ONLY_STREAM_CODEC`
//!   (`stringUtf8(256)`), which turns a decode failure into
//!   `SkipPacketDecoderException`: `PacketDecoder.decode` skips the rest of
//!   the frame and `Connection.exceptionCaught` only logs `SkipPacketException`.
//!   An over-long request from a survival player is therefore dropped
//!   silently and the connection stays open.
//! - `server/network/ServerGamePacketListenerImpl.java`
//!   `handleCustomCommandSuggestions` (621-627) answers
//!   `ClientboundCommandSuggestionsPacket(packet.id(), suggestions)`.
//! - `server/network/ServerCommandSuggestionsProvider.java`: `request` keeps
//!   only the latest request (`lastRequest.getAndSet`); a replaced request's
//!   future never completes, so it is never answered; processing is limited
//!   to one per tick (`hasBudget`, set in `tick`); a leading `/` is skipped
//!   before parsing (ranges stay in the full string's coordinates); results
//!   are cut to the first 1000 (`limitSuggestionCount`).
//! - `commands/arguments/EntityArgument.java` `listSuggestions`: online
//!   player names; `@` selectors only with `COMMANDS_ENTITY_SELECTORS`
//!   (GAMEMASTERS).
use super::edge_session_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::{Client, fmt_events};
use crate::vanilla_likeness::vanilla::play_cb as cb;

async fn ask(b: &Backend, c: &Client, packets: Vec<Vec<u8>>, want: usize) -> Vec<Suggestions> {
    let m = c.mark();
    c.send_all(packets);
    if want > 0 {
        wait_for(b, c, 10, "suggestion responses", |st| {
            st.events[m..]
                .iter()
                .filter(|e| e.id == cb::COMMAND_SUGGESTIONS)
                .count()
                >= want
        })
        .await;
    }
    settle(b).await;
    pass(b, 3).await;
    suggestions(&c.events_since(m))
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

/// VANILLA: id echo, `/` handling and player-name suggestions (module doc).
/// EXPECT: non-operator requests `"/msg Sug"` (id 7) and `"msg Sug"` (id 8,
/// sent a tick later) are answered with ids 7 and 8, ranges (5,3) and (4,3),
/// and exactly the online names with that prefix {SugA, SugB} (not Other,
/// no `@` selectors).
/// DETECTS: id not echoed, ranges relative to the slash-less string,
/// offering selectors or non-matching names to a non-operator.
async fn name_suggestions(b: &Backend) {
    let a = b.join("SugA").await;
    let _b2 = b.join("SugB").await;
    let _o = b.join("Other").await;
    let one = ask(b, &a, vec![suggestion(7, "/msg Sug")], 1).await;
    let two = ask(b, &a, vec![suggestion(8, "msg Sug")], 1).await;
    let got: Vec<_> = one
        .into_iter()
        .chain(two)
        .map(|s| (s.id, s.start, s.length, sorted(s.texts)))
        .collect();
    let names = vec!["SugA".to_owned(), "SugB".to_owned()];
    assert_eq!(got, [(7, 5, 3, names.clone()), (8, 4, 3, names)]);
    a.assert_healthy();
}

/// VANILLA: `CHAT_ONLY_STREAM_CODEC` (module doc).
/// EXPECT (survival non-operator): a 256-char request is answered (id 1); a
/// 257-char request is skipped (no response, no disconnect); a following
/// normal request (id 3) is answered.
/// DETECTS: disconnecting on long suggestion requests, answering them, or
/// a different cap.
async fn length_cap(b: &Backend) {
    let c = b.join("SugLen").await;
    let m = c.mark();
    let req = |n: usize| format!("msg {}", "x".repeat(n - 4));
    let r1 = ask(b, &c, vec![suggestion(1, &req(256))], 1).await;
    let r2 = ask(b, &c, vec![suggestion(2, &req(257))], 0).await;
    let r3 = ask(b, &c, vec![suggestion(3, "msg Sug")], 1).await;
    let ids: Vec<_> = r1.iter().chain(&r2).chain(&r3).map(|s| s.id).collect();
    assert_eq!(
        ids,
        [1, 3],
        "answered ids:\n{}",
        fmt_events(&c.events_since(m))
    );
    assert_connected(&c, m);
}

/// VANILLA: `ServerCommandSuggestionsProvider.request` keeps only the
/// newest pending request; replaced ones are never answered.
/// EXPECT: three requests (ids 11, 12, 13) in one burst: id 13 is answered
/// exactly once and id 12 never.
/// DETECTS: answering every request (no coalescing) or answering a stale
/// request instead of the newest.
/// LIMITS: on stock the network thread races the server thread for id 11
/// (it may be processed before 12 arrives); 12 is replaced either way.
async fn coalescing(b: &Backend) {
    let c = b.join("SugBurst").await;
    let got = ask(
        b,
        &c,
        vec![
            suggestion(11, "msg Sug"),
            suggestion(12, "msg Sug"),
            suggestion(13, "msg Sug"),
        ],
        1,
    )
    .await;
    let ids: Vec<_> = got.iter().map(|s| s.id).collect();
    assert_eq!(ids.iter().filter(|&&i| i == 13).count(), 1, "ids {ids:?}");
    assert!(!ids.contains(&12), "replaced request answered: {ids:?}");
    c.assert_healthy();
}

/// VANILLA: `limitSuggestionCount` (1000) and the operator selector
/// suggestions; the full 32500-char codec needs creative + GAMEMASTERS.
/// EXPECT (operator): `/give @s ` yields exactly 1000 suggestions (the
/// item registry has more); `/msg ` includes `@a`; a 257-char request is
/// skipped in survival but answered after `/gamemode creative`.
/// DETECTS: no cap, a different cap, selectors hidden from operators, or
/// the long codec granted by operator status alone.
async fn operator_limits(b: &Backend) {
    let c = b.join("SugOp").await;
    op(b, &c, "SugOp").await;
    let give = ask(b, &c, vec![suggestion(21, "/give @s ")], 1).await;
    assert_eq!(give.len(), 1);
    assert_eq!(give[0].texts.len(), 1000, "suggestion cap");
    let msg = ask(b, &c, vec![suggestion(22, "/msg ")], 1).await;
    assert!(msg[0].texts.iter().any(|t| t == "@a"), "{:?}", msg[0].texts);
    let long = format!("msg {}", "x".repeat(253));
    let survival = ask(b, &c, vec![suggestion(23, &long)], 0).await;
    assert!(
        survival.is_empty(),
        "survival operator answered: {survival:?}"
    );
    let m = c.mark();
    c.send(crate::vanilla_likeness::harness::packets::out::chat_command("gamemode creative"));
    wait_for(b, &c, 10, "creative game mode", |st| {
        st.events[m..].iter().any(|e| {
            matches!(e.pkt, crate::vanilla_likeness::harness::packets::Cb::GameEvent { event: 3, param } if param == 1.0)
        })
    })
    .await;
    let creative = ask(b, &c, vec![suggestion(24, &long)], 1).await;
    assert_eq!(creative.iter().map(|s| s.id).collect::<Vec<_>>(), [24]);
    c.assert_healthy();
}

dual! {
    suggestions_echo_id_skip_slash_and_offer_matching_names
        / stock_suggestions_echo_id_skip_slash_and_offer_matching_names => name_suggestions();
    suggestion_request_over_256_chars_is_skipped_for_survival_player
        / stock_suggestion_request_over_256_chars_is_skipped_for_survival_player => length_cap();
    suggestion_burst_answers_only_newest_request
        / stock_suggestion_burst_answers_only_newest_request => coalescing();
    operator_suggestions_capped_at_1000_and_long_codec_needs_creative
        / stock_operator_suggestions_capped_at_1000_and_long_codec_needs_creative => operator_limits();
}
