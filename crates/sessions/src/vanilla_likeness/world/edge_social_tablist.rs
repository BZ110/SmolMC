//! Player list (tab list) edge cases: every `ClientboundPlayerInfoUpdatePacket`
//! action set the server sends, per-field values, and the packets a game-mode
//! change, a skin-part change and a rejoin produce. Awaiting independent
//! validation.
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `server/players/PlayerList.java` `placeNewPlayer` 194-198: the joining
//!   player first gets `createPlayerInitializing(this.players)` (every player
//!   already online, itself not yet added), then it is added and
//!   `createPlayerInitializing(List.of(player))` is broadcast to everyone,
//!   itself included. `tick` 505-510: `++sendAllPlayerInfoIn > 600` broadcasts
//!   `UPDATE_LATENCY` for every player and resets the counter, so one
//!   broadcast every 601 ticks.
//! - `network/protocol/game/ClientboundPlayerInfoUpdatePacket.java`:
//!   `createPlayerInitializing` uses all eight actions (set byte 0xFF);
//!   `Entry(ServerPlayer)`: listed `true`, latency
//!   `connection.latency()`, `gameMode()`, `getTabListDisplayName()`
//!   (`ServerPlayer` 2143: null), hat = `isModelPartShown(HAT)`,
//!   `getTabListOrder()` (2147: 0), chat session `null` until the client
//!   sends `ServerboundChatSessionUpdatePacket`.
//! - `server/level/ServerPlayerGameMode.java` `changeGameModeForPlayer`
//!   65-85: an unchanged mode returns false and sends nothing; otherwise it
//!   broadcasts `new ClientboundPlayerInfoUpdatePacket(UPDATE_GAME_MODE,
//!   player)` (set byte 0x04) to every player.
//! - `server/network/ServerGamePacketListenerImpl.java`
//!   `handleClientInformation` 2408-2417: broadcasts `UPDATE_HAT` (0x80) only
//!   when the hat part's visibility changed. `handleChangeGameMode`
//!   2430-2437: without `GameModeCommand.PERMISSION_CHECK` (gamemaster) the
//!   request is only logged.
//! - `world/entity/player/PlayerModelPart.java`: HAT bit 6 (mask 0x40). The
//!   harness sends skin parts 0x7F during configuration, so `showHat` is
//!   true at join.
//! - Offline-mode login (`server/network/ServerLoginPacketListenerImpl`,
//!   `UUIDUtil.createOfflineProfile`) gives a profile without properties.
use super::edge_social_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::play_cb as cb;

/// PlayerInfoUpdate packets since `m`, without the periodic latency-only
/// refresh (`PlayerList.tick`), which can interleave with any scenario.
fn infos_since(c: &Client, m: usize) -> Vec<InfoUpdate> {
    infos(&c.events_since(m))
        .into_iter()
        .filter(|u| u.actions != UPDATE_LATENCY)
        .collect()
}

/// The entry `createPlayerInitializing` builds for a freshly joined
/// survival player named `name` (latency checked separately: it is
/// wall-clock based, `ServerCommonPacketListenerImpl.handleKeepAlive`).
fn assert_initial_entry(e: &InfoEntry, uuid: [u8; 16], name: &str, what: &str) {
    assert_eq!(e.uuid, uuid, "{what}: profile id");
    assert_eq!(e.name.as_deref(), Some(name), "{what}: profile name");
    assert_eq!(
        e.properties.as_deref(),
        Some(&[][..]),
        "{what}: offline profile carries no properties"
    );
    assert_eq!(e.chat, Some(false), "{what}: no chat session yet");
    assert_eq!(e.game_mode, Some(0), "{what}: SURVIVAL");
    assert_eq!(e.listed, Some(true), "{what}: listed");
    assert!(
        e.latency.is_some_and(|l| l >= 0),
        "{what}: latency present and non-negative: {:?}",
        e.latency
    );
    assert_eq!(e.display, Some(None), "{what}: no tab-list display name");
    assert_eq!(e.order, Some(0), "{what}: tab-list order 0");
    assert_eq!(e.hat, Some(true), "{what}: hat shown (skin parts 0x7F)");
}

/// VANILLA: `PlayerList.placeNewPlayer` 194-198 (see module doc).
/// EXPECT: the first joiner gets exactly two PlayerInfoUpdate packets with
///   action set 0xFF: the first with zero entries (nobody else online), the
///   second with its own entry. A second joiner B gets [A's entry] then
///   [B's entry]; A gets exactly one more, [B's entry]. Every entry carries
///   the initial field values in `assert_initial_entry`.
/// DETECTS: omitting the empty "existing players" packet, sending the
///   joiner's own entry in the first packet, missing actions, wrong field
///   order (ORDER is written before HAT) or initial values.
async fn join_initializing_packets(b: &Backend) {
    let a = plain_join(b, "TabAlpha").await;
    let ia = infos_since(&a, 0);
    assert_eq!(
        ia.len(),
        2,
        "first joiner's PlayerInfoUpdate packets: {ia:#?}"
    );
    assert_eq!(ia[0].actions, 0xFF, "existing-players packet action set");
    assert!(
        ia[0].entries.is_empty(),
        "nobody else is online: empty entry list"
    );
    assert_eq!(ia[1].actions, 0xFF, "self broadcast action set");
    assert_eq!(ia[1].entries.len(), 1, "self broadcast entry count");
    assert_initial_entry(&ia[1].entries[0], a.uuid(), "TabAlpha", "A's own entry");

    let ma = a.mark();
    let bb = plain_join(b, "TabBravo").await;
    b.quiet().await;
    let ib = infos_since(&bb, 0);
    assert_eq!(
        ib.len(),
        2,
        "second joiner's PlayerInfoUpdate packets: {ib:#?}"
    );
    assert_eq!(
        (ib[0].actions, ib[0].entries.len()),
        (0xFF, 1),
        "existing players first"
    );
    assert_initial_entry(&ib[0].entries[0], a.uuid(), "TabAlpha", "B's view of A");
    assert_eq!(
        (ib[1].actions, ib[1].entries.len()),
        (0xFF, 1),
        "then itself"
    );
    assert_initial_entry(&ib[1].entries[0], bb.uuid(), "TabBravo", "B's own entry");
    let ia2 = infos_since(&a, ma);
    assert_eq!(ia2.len(), 1, "A sees exactly one broadcast for B: {ia2:#?}");
    assert_eq!(ia2[0].actions, 0xFF);
    assert_eq!(ia2[0].entries.len(), 1);
    assert_initial_entry(&ia2[0].entries[0], bb.uuid(), "TabBravo", "A's view of B");
    a.assert_healthy();
    bb.assert_healthy();
}

/// The game-mode packets `c` received in `ev`, in order, reduced to
/// (kind, value): `A` abilities flags, `I` info-update game mode, `G`
/// CHANGE_GAME_MODE param.
fn mode_trace(ev: &[Event], subject: [u8; 16]) -> Vec<(char, i32)> {
    let mut out = Vec::new();
    for e in ev {
        match &e.pkt {
            Cb::PlayerAbilities { flags, .. } => out.push(('A', *flags as i32)),
            Cb::GameEvent { event: 3, param } => out.push(('G', *param as i32)),
            _ if e.id == cb::PLAYER_INFO_UPDATE => {
                let u = decode_info(&e.raw);
                if u.actions == UPDATE_LATENCY {
                    continue; // periodic PlayerList.tick refresh
                }
                for en in u.entries {
                    if en.uuid == subject {
                        assert_eq!(
                            u.actions, UPDATE_GAME_MODE,
                            "a game-mode change carries only UPDATE_GAME_MODE"
                        );
                        out.push(('I', en.game_mode.unwrap()));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// VANILLA: `ServerPlayer.setGameMode` 1945-1967 →
///   `ServerPlayerGameMode.changeGameModeForPlayer` (sends abilities via
///   `onUpdateAbilities`, then broadcasts UPDATE_GAME_MODE), then
///   `ClientboundGameEventPacket(CHANGE_GAME_MODE = 3, id)` to the player
///   only, then `onUpdateAbilities` again. `GameType.updatePlayerAbilities`:
///   creative mayfly|instabuild|invulnerable (flags 13, flying untouched,
///   here false), spectator mayfly|invulnerable|flying (7), survival and
///   adventure 0. `changeGameModeForPlayer` clears `flying` near the ground
///   (`isInRangeOfGround`) when leaving spectator for creative.
/// EXPECT: for B going 0→1→2→3→1→0 on the ground, B sees exactly
///   [A(flags), I(mode), G(mode), A(flags)] per change and the watcher A
///   sees exactly [I(mode)]: flags 13, 0, 7, 13, 0. Re-applying the current
///   mode sends nothing to either player.
/// DETECTS: missing tab-list game-mode broadcast, a full 0xFF re-add,
///   leaking the GameEvent to other players, a single abilities packet,
///   wrong per-mode flags, flight kept when spectator lands as creative, or
///   packets for an unchanged mode.
async fn game_mode_change_broadcast(b: &Backend) {
    let a = plain_join(b, "TabWatch").await;
    let bb = plain_join(b, "TabMode").await;
    b.freeze().await;
    for (mode, flags) in [(1u8, 13), (2, 0), (3, 7), (1, 13), (0, 0)] {
        let (ma, mb) = (a.mark(), bb.mark());
        set_mode(b, &bb, "TabMode", mode).await;
        b.tick(1).await;
        let m = mode as i32;
        assert_eq!(
            mode_trace(&bb.events_since(mb), bb.uuid()),
            vec![('A', flags), ('I', m), ('G', m), ('A', flags)],
            "subject's packets for mode {mode}:\n{}",
            fmt_events(&bb.events_since(mb))
        );
        assert_eq!(
            mode_trace(&a.events_since(ma), bb.uuid()),
            vec![('I', m)],
            "watcher's packets for mode {mode}:\n{}",
            fmt_events(&a.events_since(ma))
        );
    }
    // Unchanged mode: `changeGameModeForPlayer` returns false at once.
    let (ma, mb) = (a.mark(), bb.mark());
    match b {
        Backend::SmolMc(s) => s.fixture_game_mode(&bb, 0).await,
        Backend::Stock(s) => {
            // GameModeCommand.setMode prints nothing for an unchanged mode;
            // `list` (ListPlayersCommand) is the console sentinel.
            s.command("gamemode survival TabMode");
            s.run("list", "players online").await;
            s.quiet().await;
        }
    }
    b.tick(2).await;
    for (who, ev) in [
        ("subject", bb.events_since(mb)),
        ("watcher", a.events_since(ma)),
    ] {
        assert!(
            mode_trace(&ev, bb.uuid()).is_empty(),
            "{who}: an unchanged game mode must send nothing:\n{}",
            fmt_events(&ev)
        );
    }
    a.assert_healthy();
    bb.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleClientInformation`
///   2408-2417 (see module doc); `Avatar.isModelPartShown`: mask 0x40.
/// EXPECT: B switching skin parts 0x7F→0x3F broadcasts one
///   PlayerInfoUpdate(0x80) [B hat=false] to A and B; 0x3F again and
///   0x3F→0x3E (another part only) send no PlayerInfoUpdate; 0x3E→0x7E
///   broadcasts [B hat=true].
/// DETECTS: missing hat broadcast, broadcasting on every client-information
///   packet or on unrelated skin-part changes, wrong action bit.
async fn hat_toggle_broadcast(b: &Backend) {
    let a = plain_join(b, "HatWatch").await;
    let bb = plain_join(b, "HatWearer").await;
    b.freeze().await;
    for (parts, expect) in [
        (0x3F, Some(false)),
        (0x3F, None),
        (0x3E, None),
        (0x7E, Some(true)),
    ] {
        let (ma, mb) = (a.mark(), bb.mark());
        bb.send(client_information(parts));
        b.quiet().await;
        b.tick(1).await;
        for (who, c, m) in [("watcher", &a, ma), ("wearer", &bb, mb)] {
            let got = infos_since(c, m);
            match expect {
                Some(hat) => {
                    assert_eq!(
                        got.len(),
                        1,
                        "{who}: one hat update for parts {parts:#x}: {got:#?}"
                    );
                    assert_eq!(got[0].actions, UPDATE_HAT, "{who}: UPDATE_HAT only");
                    assert_eq!(got[0].entries.len(), 1);
                    assert_eq!(got[0].entries[0].uuid, bb.uuid());
                    assert_eq!(got[0].entries[0].hat, Some(hat), "{who}: hat value");
                }
                None => assert!(
                    got.is_empty(),
                    "{who}: parts {parts:#x} leave the hat unchanged, no update: {got:#?}"
                ),
            }
        }
    }
    a.assert_healthy();
    bb.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleChangeGameMode` 2430-2437
///   (the F3+F4 switcher): a player without gamemaster permission is only
///   logged. With it, `GameModeCommand.setGameMode(player, mode)` runs with
///   the player's own source, so `logGamemodeChange` sends
///   `commands.gamemode.success.self` with `gameMode.creative`.
/// EXPECT: non-operator: no abilities, GameEvent, info update or chat within
///   3 ticks. Operator: the full change (flags 13, GameEvent 3 = 1.0, info
///   update) and the self feedback.
/// DETECTS: honouring the request without permission, or ignoring it for
///   an operator.
async fn change_game_mode_packet_permission(b: &Backend, operator: bool) {
    let c = if operator {
        op_join(b, OP).await
    } else {
        let c = plain_join(b, "F3F4User").await;
        b.freeze().await;
        c
    };
    let m = c.mark();
    c.send(change_game_mode(1));
    b.quiet().await;
    b.tick(3).await;
    let ev = c.events_since(m);
    let trace = mode_trace(&ev, c.uuid());
    if operator {
        assert_eq!(
            trace,
            vec![('A', 13), ('I', 1), ('G', 1), ('A', 13)],
            "operator switcher request:\n{}",
            fmt_events(&ev)
        );
        let fb = feedback(&ev, "commands.gamemode.success.self");
        assert_eq!(args(&fb), vec!["gameMode.creative".to_string()]);
    } else {
        assert!(
            trace.is_empty() && chats(&ev).is_empty(),
            "non-operator switcher request must be ignored:\n{}",
            fmt_events(&ev)
        );
    }
    c.assert_healthy();
}

/// VANILLA: `ServerPlayer.storeGameTypes`/`readAdditionalSaveData` 461
///   (`playerGameType`, `previousPlayerGameType`), `createCommonSpawnInfo`
///   2356 (`Optional.ofNullable(previousGameModeForPlayer)`),
///   `PlayerList.remove` saves the player; `ServerPlayerGameMode.
///   setGameModeForPlayer` records the old mode as previous.
/// EXPECT: after survival→creative and a reconnect, Login carries
///   game_mode 1 and previous 0, the join abilities are creative (13), and
///   the self PlayerInfoUpdate entry reports mode 1.
/// DETECTS: game mode not persisted, previous mode dropped (decoded -1), or
///   a tab list that shows the default mode after rejoin.
async fn rejoin_keeps_game_mode(b: &Backend) {
    let c = plain_join(b, "Rejoiner").await;
    b.freeze().await;
    set_mode(b, &c, "Rejoiner", 1).await;
    b.tick(2).await;
    c.disconnect().await;
    b.quiet().await;
    b.tick(5).await;
    let c = plain_join(b, "Rejoiner").await;
    let ev = c.events_since(0);
    let login = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::Login {
                game_mode,
                prev_game_mode,
                ..
            } => Some((game_mode, prev_game_mode)),
            _ => None,
        })
        .expect("Login");
    assert_eq!(login, (1, 0), "Login (game mode, previous) after rejoin");
    let flags = ev.iter().find_map(|e| match e.pkt {
        Cb::PlayerAbilities { flags, .. } => Some(flags),
        _ => None,
    });
    assert_eq!(flags, Some(13), "join abilities for creative");
    let own = infos(&ev)
        .into_iter()
        .flat_map(|u| u.entries)
        .find(|e| e.uuid == c.uuid())
        .expect("own tab-list entry");
    assert_eq!(own.game_mode, Some(1), "own tab-list entry game mode");
    c.assert_healthy();
}

social_cases! {
    join_sends_empty_then_self_initializing_entries: join_initializing_packets();
    game_mode_change_broadcasts_update_game_mode_only: game_mode_change_broadcast();
    hat_toggle_broadcasts_update_hat_only_on_change: hat_toggle_broadcast();
    non_operator_change_game_mode_packet_ignored: change_game_mode_packet_permission(false);
    operator_change_game_mode_packet_switches_mode: change_game_mode_packet_permission(true);
    rejoin_login_keeps_game_mode_and_previous: rejoin_keeps_game_mode();
}

/// VANILLA: `PlayerList.tick` 505-510 (see module doc).
/// EXPECT: UPDATE_LATENCY-only (0x10) broadcasts carrying one entry per
///   online player (latency >= 0) arrive exactly 601 ticks apart: after the
///   first one, none in the next 600 ticks and one on tick 601.
/// DETECTS: no periodic latency refresh, a 600- or 20-tick period, full
///   re-adds instead of latency-only updates.
/// LIMITS: SmolMC only. On stock, `MinecraftServer.tickChildren` 1236 runs
///   `playerList.tick()` on every real server tick even while `tick freeze`
///   is active, so the stepped stock clock cannot measure this period.
#[tokio::test(start_paused = true)]
async fn latency_broadcast_every_601_ticks() {
    let b = Backend::smolmc(Spec::survival()).await;
    let a = plain_join(&b, "LatencyA").await;
    let bb = plain_join(&b, "LatencyB").await;
    let latency = |c: &Client, m: usize| -> Vec<InfoUpdate> {
        infos(&c.events_since(m))
            .into_iter()
            .filter(|u| u.actions == UPDATE_LATENCY)
            .collect()
    };
    let (m0, mb0) = (a.mark(), bb.mark());
    b.until(&a, 601, "first UPDATE_LATENCY broadcast", |st| {
        st.events[m0..]
            .iter()
            .any(|e| e.id == cb::PLAYER_INFO_UPDATE && e.raw.first() == Some(&UPDATE_LATENCY))
    })
    .await;
    let first = latency(&a, m0);
    assert_eq!(first.len(), 1);
    let mut uuids: Vec<_> = first[0].entries.iter().map(|e| e.uuid).collect();
    uuids.sort();
    let mut want = vec![a.uuid(), bb.uuid()];
    want.sort();
    assert_eq!(uuids, want, "one entry per online player");
    assert!(
        first[0]
            .entries
            .iter()
            .all(|e| e.latency.is_some_and(|l| l >= 0))
    );
    let m1 = a.mark();
    b.tick(600).await;
    assert!(
        latency(&a, m1).is_empty(),
        "no latency broadcast within 600 ticks"
    );
    b.tick(1).await;
    assert_eq!(latency(&a, m1).len(), 1, "next broadcast on tick 601");
    assert_eq!(
        latency(&bb, mb0).len(),
        2,
        "every player receives the broadcast"
    );
    a.assert_healthy();
    bb.assert_healthy();
}
