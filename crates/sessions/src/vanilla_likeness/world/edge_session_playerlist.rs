//! Player list lifecycle: join/leave announcements, PlayerInfo
//! initialisation, server data, `/list`, hat updates (`edge_session`).
//! Status: awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/players/PlayerList.java` `placeNewPlayer` (152-219), in order:
//!   Login (`getMaxPlayers()`), ..., `broadcastSystemMessage(
//!   translatable("multiplayer.player.joined", displayName).withStyle(YELLOW),
//!   false)` to the players already listed (`multiplayer.player.joined.renamed`
//!   only when the cached profile name for the UUID differs ignoring case),
//!   `teleport` (first PlayerPosition), `sendServerStatus` (ServerData, unless
//!   transferred), `createPlayerInitializing(this.players)` to the joiner
//!   (the players listed *before* it: an empty list for the first player),
//!   `players.add`, `broadcastAll(createPlayerInitializing(List.of(player)))`
//!   (reaches everyone including the joiner), `sendLevelInfo`,
//!   `level.addNewPlayer` (entity pairing).
//! - `ClientboundPlayerInfoUpdatePacket.Entry(ServerPlayer)`: listed true,
//!   latency `connection.latency()` (0 at join), `gameMode()` (survival 0),
//!   `getTabListDisplayName()` null, `isModelPartShown(HAT)`,
//!   `getTabListOrder()` 0, chat session null (no
//!   `ServerboundChatSessionUpdatePacket`).
//! - `ServerGamePacketListenerImpl.removePlayerFromWorld` (1703-1710):
//!   `multiplayer.player.left` (YELLOW) broadcast, then `PlayerList.remove`:
//!   `level.removePlayerImmediately` (the tracker sends RemoveEntities) and
//!   finally `broadcastAll(ClientboundPlayerInfoRemovePacket)`.
//! - `server/level/ServerPlayer.java` `sendServerStatus`:
//!   `ClientboundServerDataPacket(status.description(), favicon bytes)`;
//!   `MinecraftServer.buildServerStatus`: description
//!   `Component.nullToEmpty(getMotd())` (default motd "A Minecraft Server",
//!   `DedicatedServerProperties`), no icon without `server-icon.png`.
//!   Codec: TRUSTED_CONTEXT_FREE component + `Optional<byte[]>`.
//! - `server/commands/ListPlayersCommand.java`: `commands.list.players`
//!   (count, `getMaxPlayers()`, `ComponentUtils.formatList(players,
//!   formatter)`): display names joined by a gray ", "; `list uuids` uses
//!   `commands.list.nameAndId` (`getName()`, UUID string).
//! - `ServerGamePacketListenerImpl.handleClientInformation` (2408-2416):
//!   broadcasts `ClientboundPlayerInfoUpdatePacket(UPDATE_HAT, player)` to
//!   everyone only when `isModelPartShown(HAT)` (mask 0x40,
//!   `world/entity/player/PlayerModelPart.java`) changes.
use super::edge_session_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, fmt_events};
use crate::vanilla_likeness::vanilla::play_cb as cb;

/// VANILLA: join announcement in `placeNewPlayer` (module doc).
/// EXPECT: the existing player gets one SystemChat (overlay false)
/// `translate: multiplayer.player.joined`, `color: yellow`, whose only
/// argument is the joiner's decorated display name (click suggest
/// `/tell <name> `, hover show_entity with its UUID, insertion); it arrives
/// before the joiner's PlayerInfoUpdate.
/// DETECTS: unstyled or literal join messages, undecorated names, the
/// renamed variant without a rename, or announcing after the tab-list add.
async fn join_announcement(b: &Backend) {
    let a = b.join("AnnA").await;
    let mark = a.mark();
    let j = b.join("AnnJoiner").await;
    wait_for(b, &a, 10, "join announcement and PlayerInfo", |st| {
        st.events[mark..]
            .iter()
            .any(|e| e.id == cb::PLAYER_INFO_UPDATE)
    })
    .await;
    let ev = a.events_since(mark);
    let msgs: Vec<_> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat { text, overlay } => Some((e.seq, text.clone(), *overlay)),
            _ => None,
        })
        .collect();
    assert_eq!(msgs.len(), 1, "system messages:\n{}", fmt_events(&ev));
    let (seq, text, overlay) = &msgs[0];
    assert!(!overlay);
    assert_eq!(text.translate_key(), Some("multiplayer.player.joined"));
    assert_eq!(color(&text.0), Some("yellow"));
    let arg = first_arg(&text.0).expect("display name argument");
    let issues = display_name_issues(arg, "AnnJoiner", j.uuid());
    assert!(
        issues.is_empty(),
        "joiner display name: {issues:?} in {arg:?}"
    );
    let info = info_updates(&ev);
    assert!(
        info.iter()
            .any(|(s, _, u)| *s > *seq && u.entries.iter().any(|e| e.uuid == j.uuid())),
        "PlayerInfoUpdate for the joiner must follow the announcement:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `removePlayerFromWorld` order (module doc).
/// EXPECT: the remaining player gets `multiplayer.player.left` (yellow,
/// decorated display name argument), then RemoveEntities for the leaver's
/// entity, then PlayerInfoRemove for its UUID, in that order.
/// DETECTS: an unstyled leave message, removing the tab entry before the
/// entity (the vanilla client keeps the entity), or a missing removal.
async fn leave_announcement(b: &Backend) {
    let a = b.join("LeaveA").await;
    let l = b.join("Leaver2").await;
    let (id, uuid) = (l.entity(), l.uuid());
    wait_for(b, &a, 20, "leaver paired", |st| {
        st.entities.contains_key(&id)
    })
    .await;
    let mark = a.mark();
    l.disconnect().await;
    wait_for(b, &a, 20, "PlayerInfoRemove", |st| {
        st.events[mark..]
            .iter()
            .any(|e| e.id == cb::PLAYER_INFO_REMOVE)
    })
    .await;
    let ev = a.events_since(mark);
    let left: Vec<_> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat {
                text,
                overlay: false,
            } if text.translate_key() == Some("multiplayer.player.left") => {
                Some((e.seq, text.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(left.len(), 1, "{}", fmt_events(&ev));
    assert_eq!(color(&left[0].1.0), Some("yellow"));
    let issues = display_name_issues(first_arg(&left[0].1.0).expect("name"), "Leaver2", uuid);
    assert!(issues.is_empty(), "leaver display name: {issues:?}");
    let removed = ev
        .iter()
        .find(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&id)))
        .map(|e| e.seq)
        .unwrap_or_else(|| panic!("no RemoveEntities:\n{}", fmt_events(&ev)));
    let infos = info_removes(&ev);
    assert_eq!(infos.len(), 1);
    assert_eq!(infos[0].1, [uuid]);
    assert!(
        left[0].0 < removed && removed < infos[0].0,
        "order left({}) < RemoveEntities({removed}) < PlayerInfoRemove({}):\n{}",
        left[0].0,
        infos[0].0,
        fmt_events(&ev)
    );
    a.assert_healthy();
}

fn initializing(c: &Client) -> Vec<Vec<[u8; 16]>> {
    info_updates(&c.events_since(0))
        .into_iter()
        .filter(|(_, _, u)| u.actions == 0xff)
        .map(|(_, _, u)| u.entries.iter().map(|e| e.uuid).collect())
        .collect()
}

/// VANILLA: the two `createPlayerInitializing` packets of `placeNewPlayer`
/// and the `Entry(ServerPlayer)` field values (module doc).
/// EXPECT: first player A receives `[]` then `[A]`; second player B receives
/// `[A]` then `[B]`; A receives `[B]` once. Each entry: name, no chat
/// session, game mode 0, listed, latency 0, no display name, list order 0,
/// hat shown (harness skin parts 0x7f). For the joiner the first
/// PlayerPosition precedes ServerData, which precedes the first
/// PlayerInfoUpdate.
/// DETECTS: omitting the (possibly empty) roster packet, including the
/// joiner in its roster, wrong defaults, or ServerData after the tab list.
async fn initializing_rosters(b: &Backend) {
    let a = b.join("PiA").await;
    let bb = b.join("PiB").await;
    wait_for(b, &a, 10, "A sees B's PlayerInfo", |st| {
        st.events
            .iter()
            .filter(|e| e.id == cb::PLAYER_INFO_UPDATE)
            .count()
            >= 3
    })
    .await;
    let (ua, ub) = (a.uuid(), bb.uuid());
    assert_eq!(
        initializing(&a),
        vec![vec![], vec![ua], vec![ub]],
        "A's initializing packets"
    );
    assert_eq!(
        initializing(&bb),
        vec![vec![ua], vec![ub]],
        "B's initializing packets"
    );
    for (who, uuid, name) in [(&a, ub, "PiB"), (&bb, ua, "PiA"), (&bb, ub, "PiB")] {
        let e = info_updates(&who.events_since(0))
            .into_iter()
            .flat_map(|(_, _, u)| u.entries)
            .find(|e| e.uuid == uuid)
            .unwrap();
        assert_eq!(
            (
                e.name.as_deref(),
                e.chat_session,
                e.game_mode,
                e.listed,
                e.latency,
                e.display_name.as_ref().map(Option::is_some),
                e.list_order,
                e.hat
            ),
            (
                Some(name),
                Some(false),
                Some(0),
                Some(true),
                Some(0),
                Some(false),
                Some(0),
                Some(true)
            ),
            "entry for {name} as seen by {}",
            who.st().name
        );
    }
    let ev = bb.events_since(0);
    let first = |id| ev.iter().position(|e| e.id == id);
    let (pos, data, info) = (
        first(cb::PLAYER_POSITION),
        first(cb::SERVER_DATA),
        first(cb::PLAYER_INFO_UPDATE),
    );
    assert!(
        pos.is_some() && data.is_some() && info.is_some() && pos < data && data < info,
        "PlayerPosition {pos:?} < ServerData {data:?} < PlayerInfoUpdate {info:?}"
    );
    a.assert_healthy();
    bb.assert_healthy();
}

/// VANILLA: `sendServerStatus` and Login `maxPlayers` with default
/// `server.properties` (module doc).
/// EXPECT: exactly one ServerData during join with MOTD text
/// "A Minecraft Server" and no icon (Optional absent = single 0x00 byte);
/// Login max players 20.
/// DETECTS: missing/duplicated ServerData, a non-default MOTD, an icon
/// without `server-icon.png`, or a non-default player cap.
/// LIMITS: these are default-configuration values; a deliberate SmolMC
/// default differs as POLICY.
async fn server_data_defaults(b: &Backend) {
    let c = b.join("Motd").await;
    let ev = c.events_since(0);
    let data: Vec<_> = ev.iter().filter(|e| e.id == cb::SERVER_DATA).collect();
    assert_eq!(data.len(), 1, "ServerData packets");
    let mut r = Rd::new(&data[0].raw);
    let motd = r.text().expect("motd").plain();
    let rest = r.rest().to_vec();
    assert_eq!(
        (motd.as_str(), rest.as_slice()),
        ("A Minecraft Server", &[0u8][..])
    );
    let max = ev.iter().find_map(|e| match e.pkt {
        Cb::Login { max_players, .. } => Some(max_players),
        _ => None,
    });
    assert_eq!(max, Some(20), "Login max players");
    c.assert_healthy();
}

async fn list(b: &Backend, c: &Client, cmd: &str) -> Vec<String> {
    let m = c.mark();
    c.send(out::chat_command(cmd));
    wait_for(b, c, 10, cmd, |st| {
        st.events[m..]
            .iter()
            .any(|e| matches!(&e.pkt, Cb::SystemChat { text, .. } if plain(text).starts_with("commands.list.")))
    })
    .await;
    system_texts(&c.events_since(m), false)
}

/// VANILLA: `ListPlayersCommand` (module doc).
/// EXPECT: alone: `commands.list.players[1,20,LsA]`; with LsB:
/// `commands.list.players[2,20,LsA, LsB]` (join order, ", " separator in
/// gray); `/list uuids`:
/// `commands.list.players[2,20,commands.list.nameAndId[LsA,<uuid>], commands.list.nameAndId[LsB,<uuid>]]`.
/// DETECTS: wrong count/max, ordering, separator, or a missing `uuids`
/// variant.
async fn list_variants(b: &Backend) {
    let a = b.join("LsA").await;
    assert_eq!(
        list(b, &a, "list").await,
        ["commands.list.players[1,20,LsA]"]
    );
    let bb = b.join("LsB").await;
    let got = list(b, &bb, "list").await;
    assert_eq!(got, ["commands.list.players[2,20,LsA, LsB]"]);
    let got = list(b, &bb, "list uuids").await;
    assert_eq!(
        got,
        [format!(
            "commands.list.players[2,20,commands.list.nameAndId[LsA,{}], commands.list.nameAndId[LsB,{}]]",
            uuid_string(a.uuid()),
            uuid_string(bb.uuid())
        )]
    );
    // The separator is `ComponentUtils.DEFAULT_SEPARATOR` (gray).
    let m = bb.mark();
    bb.send(out::chat_command("list"));
    settle(b).await;
    pass(b, 2).await;
    let ev = bb.events_since(m);
    let sep = ev.iter().find_map(|e| match &e.pkt {
        Cb::SystemChat { text, .. } => {
            let names = match text.0.get("with") {
                Some(crate::vanilla_likeness::harness::codec::Nbt::List(v)) => v.get(2).cloned(),
                _ => None,
            }?;
            match names.get("extra") {
                Some(crate::vanilla_likeness::harness::codec::Nbt::List(parts)) => parts
                    .iter()
                    .find(|p| {
                        crate::vanilla_likeness::harness::codec::Text((*p).clone()).plain() == ", "
                    })
                    .map(|p| color(p).map(str::to_owned)),
                _ => None,
            }
        }
        _ => None,
    });
    assert_eq!(
        sep,
        Some(Some("gray".to_owned())),
        "list separator style:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
    bb.assert_healthy();
}

/// VANILLA: `handleClientInformation` UPDATE_HAT broadcast (module doc).
/// EXPECT: skin parts 0x3f (hat off) -> both players receive one
/// PlayerInfoUpdate with actions 0x80 (UPDATE_HAT only) and one entry
/// (the sender, hat false); 0x3e (cape also off, hat still off) -> no
/// PlayerInfoUpdate; 0x7f -> UPDATE_HAT with hat true.
/// DETECTS: no hat sync, re-sending on unrelated skin-part changes, or a
/// full re-add.
async fn hat_toggle(b: &Backend) {
    let a = b.join("HatA").await;
    let h = b.join("HatB").await;
    let uh = h.uuid();
    let step = |skin: u8| {
        client_info(Info {
            skin,
            ..Info::default()
        })
    };
    for (skin, want) in [(0x3f, Some(false)), (0x3e, None), (0x7f, Some(true))] {
        let (am, hm) = (a.mark(), h.mark());
        h.send(step(skin));
        settle(b).await;
        pass(b, 3).await;
        for (who, m) in [(&a, am), (&h, hm)] {
            let got: Vec<_> = info_updates(&who.events_since(m))
                .into_iter()
                .map(|(_, _, u)| {
                    (
                        u.actions,
                        u.entries
                            .iter()
                            .map(|e| (e.uuid == uh, e.hat))
                            .collect::<Vec<_>>(),
                    )
                })
                .collect();
            let expect: Vec<(u8, Vec<(bool, Option<bool>)>)> = match want {
                Some(hat) => vec![(0x80, vec![(true, Some(hat))])],
                None => vec![],
            };
            assert_eq!(got, expect, "skin {skin:#04x} as seen by {}", who.st().name);
        }
    }
    a.assert_healthy();
    h.assert_healthy();
}

dual! {
    join_announcement_is_yellow_translatable_with_decorated_name_before_tab_add
        / stock_join_announcement_is_yellow_translatable_with_decorated_name_before_tab_add => join_announcement();
    leave_announcement_then_entity_removal_then_tab_removal
        / stock_leave_announcement_then_entity_removal_then_tab_removal => leave_announcement();
    player_info_initializing_rosters_exclude_joiner_and_default_fields
        / stock_player_info_initializing_rosters_exclude_joiner_and_default_fields => initializing_rosters();
    server_data_default_motd_without_icon_and_max_players_twenty
        / stock_server_data_default_motd_without_icon_and_max_players_twenty => server_data_defaults();
    list_and_list_uuids_exact_format
        / stock_list_and_list_uuids_exact_format => list_variants();
    hat_visibility_change_broadcasts_update_hat_only_on_change
        / stock_hat_visibility_change_broadcasts_update_hat_only_on_change => hat_toggle();
}
