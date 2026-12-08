//! Shared setup and decoders for the multiplayer social-surface edge cases
//! (`edge_social_*`: player list, teams, scoreboard, boss bars, titles,
//! experience and game modes). Status: awaiting independent validation.
//!
//! Every scenario runs on both backends (`harness::backend::Backend`): each
//! SmolMC `#[tokio::test]` has an `#[ignore]`d stock witness that runs the
//! same scenario against unmodified vanilla 26.3 (`social_cases!`).
//!
//! Nothing here computes an expected value. The helpers trigger mechanics
//! (operator chat commands, console game-mode changes) and decode the
//! packets the shared harness leaves untyped or only partly decodes, each
//! from the vanilla codec cited (paths relative to `unz/net/minecraft/`).
//!
//! COMMAND FEEDBACK (`commands/CommandSourceStack.java`): `sendSuccess`
//! sends the translatable message itself to the source player
//! (`translate_key() == key`); `sendFailure` (325-330) wraps the message in
//! a red empty parent, so the flattened text is the key followed by
//! `[args]` (`codec::Text::plain`). Parse errors reach the player the same
//! way (`commands/Commands.java` `finishParsing` 376-402: raw message, then
//! a second line with the `command.context.here` marker). A command that
//! returns without any message (for example `/gamemode` to the current mode,
//! `ScoreboardCommand.setDisplayName` with an equal name) is proven processed
//! by a later sentinel command from the same connection: the server handles
//! one connection's commands in order.
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Nbt, Rd, Text, Wr};
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla::{self, play_cb as cb};

/// The operator every command scenario uses.
pub(super) const OP: &str = "SocialOp";

/// Joins `name` and makes it a vanilla operator: stock console `op <name>`
/// (`PlayerList.op`), SmolMC `Server::grant_operator` (panics with
/// `MISSING FUNCTIONALITY` until SmolMC has an operator list). The stock
/// server is frozen first so `Backend::tick`/`until` step exact ticks.
pub(super) async fn op_join(b: &Backend, name: &str) -> Client {
    let c = b.join(name).await;
    match b {
        Backend::SmolMc(s) => s.grant_operator(&c).await,
        Backend::Stock(s) => {
            s.freeze().await;
            s.op(name).await;
            s.quiet().await;
        }
    }
    c
}

/// Joins a non-operator player.
pub(super) async fn plain_join(b: &Backend, name: &str) -> Client {
    let c = b.join(name).await;
    b.quiet().await;
    c
}

/// True if `text` is the feedback `key`: a success message whose root is the
/// translation `key`, or a failure whose flattened text is `key` or
/// `key[args]`.
pub(super) fn key_matches(text: &Text, key: &str) -> bool {
    if text.translate_key() == Some(key) {
        return true;
    }
    let plain = text.plain();
    plain == key || plain.starts_with(&format!("{key}["))
}

/// SystemChat texts (non-overlay) in `events`.
pub(super) fn chats(events: &[Event]) -> Vec<Text> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat {
                text,
                overlay: false,
            } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// Sends `/cmd` as `c` and waits (at most 10 ticks) for the SystemChat
/// feedback `key` (see [`key_matches`]). Returns every event from the send
/// to the moment traffic settled after the feedback.
pub(super) async fn cmd(b: &Backend, c: &Client, command: &str, key: &str) -> Vec<Event> {
    let m = c.mark();
    c.send(out::chat_command(command));
    b.until(c, 10, &format!("/{command} -> {key}"), |st| {
        st.events[m..]
            .iter()
            .any(|e| matches!(&e.pkt, Cb::SystemChat { text, .. } if key_matches(text, key)))
    })
    .await;
    b.quiet().await;
    c.events_since(m)
}

/// [`cmd`] for a command whose feedback is one of `keys` (vanilla picks the
/// variant at run time, e.g. `/item ... with <item>`'s `known_item` form).
pub(super) async fn cmd_any(b: &Backend, c: &Client, command: &str, keys: &[&str]) -> Vec<Event> {
    let m = c.mark();
    c.send(out::chat_command(command));
    b.until(c, 10, &format!("/{command} -> one of {keys:?}"), |st| {
        st.events[m..].iter().any(|e| {
            matches!(&e.pkt, Cb::SystemChat { text, .. } if keys.iter().any(|k| key_matches(text, k)))
        })
    })
    .await;
    b.quiet().await;
    c.events_since(m)
}

/// The feedback text `key` inside `events` (panics with context if absent).
pub(super) fn feedback(events: &[Event], key: &str) -> Text {
    chats(events)
        .into_iter()
        .find(|t| key_matches(t, key))
        .unwrap_or_else(|| panic!("no feedback {key}:\n{}", fmt_events(events)))
}

/// Arguments (`with`) of a translatable feedback, flattened.
pub(super) fn args(text: &Text) -> Vec<String> {
    match text.0.get("with") {
        Some(Nbt::List(v)) => v.iter().map(|a| Text(a.clone()).plain()).collect(),
        _ => Vec::new(),
    }
}

/// Integer argument `i` of a translatable feedback (vanilla writes numeric
/// arguments as NBT ints, possibly wrapped in a `{"": int}` compound).
pub(super) fn int_arg(text: &Text, i: usize) -> i32 {
    let Some(Nbt::List(v)) = text.0.get("with") else {
        panic!("feedback has no arguments: {text:?}")
    };
    match v.get(i).map(|a| a.get("").unwrap_or(a)) {
        Some(Nbt::Int(n)) => *n,
        other => panic!("argument {i} of {text:?} is not an int: {other:?}"),
    }
}

/// Sends `/command`, which vanilla answers with no message at all, then the
/// sentinel `/xp query <who> levels` (`commands.experience.query.levels`).
/// Returns the events from the first send through the sentinel's reply and
/// asserts that the only SystemChat among them is the sentinel's.
pub(super) async fn silent(b: &Backend, c: &Client, who: &str, command: &str) -> Vec<Event> {
    let m = c.mark();
    c.send(out::chat_command(command));
    cmd(
        b,
        c,
        &format!("xp query {who} levels"),
        "commands.experience.query.levels",
    )
    .await;
    let all = c.events_since(m);
    let texts = chats(&all);
    assert_eq!(
        texts.len(),
        1,
        "`/{command}` must produce no feedback (only the sentinel reply):\n{}",
        fmt_events(&all)
    );
    all
}

/// Game-mode change through the server itself, not a player command:
/// stock console `gamemode <mode> <name>` (`GameModeCommand.setMode` with
/// the OWNER console source), SmolMC `Server::fixture_game_mode`
/// (`Service::set_game_mode`). Both reach `ServerPlayer.setGameMode`.
pub(super) async fn set_mode(b: &Backend, c: &Client, name: &str, mode: u8) {
    match b {
        Backend::SmolMc(s) => {
            // Same call as `Server::fixture_game_mode`, with the refusal
            // reported as missing functionality instead of a bare `expect`.
            let (entity, uuid) = {
                let st = c.st();
                (st.entity, st.uuid)
            };
            s.service
                .set_game_mode(entity, uuid, mode)
                .await
                .unwrap_or_else(|e| {
                    panic!(
                        "MISSING FUNCTIONALITY: cannot switch {name} to game mode {mode} \
                         (vanilla ServerPlayer.setGameMode): {e:?}"
                    )
                });
            s.settle().await;
        }
        Backend::Stock(s) => {
            let word = ["survival", "creative", "adventure", "spectator"][mode as usize];
            s.gamemode(word, name).await;
            s.quiet().await;
        }
    }
}

/// Places `c` (named `name`) at `pos`: stock console `tp` (then the client
/// acknowledges the teleport), SmolMC a client position packet plus one
/// tick. Use only where the source of the position is not under test.
pub(super) async fn place(b: &Backend, c: &Client, name: &str, pos: [f64; 3], on_ground: bool) {
    match b {
        Backend::SmolMc(s) => {
            c.st().position = Some(pos);
            c.send_all(vec![out::move_pos(pos, on_ground), out::client_tick_end()]);
            s.settle().await;
            s.tick(1).await;
        }
        Backend::Stock(s) => {
            s.tp(name, pos, None).await;
            s.quiet().await;
            c.send_all(vec![out::move_pos(pos, on_ground), out::client_tick_end()]);
            s.quiet().await;
        }
    }
}

// ---------------------------------------------------------------------------
// Decoders (packets the harness leaves untyped or decodes only partly)
// ---------------------------------------------------------------------------

/// `ClientboundPlayerInfoUpdatePacket.Action` ordinals as `writeEnumSet` bits
/// (`network/protocol/game/ClientboundPlayerInfoUpdatePacket.java` 125-178,
/// `network/FriendlyByteBuf.java` `writeEnumSet`/`writeFixedBitSet`: a
/// `BitSet` of 8 bits, bit i = ordinal i, one byte).
pub(super) const ADD_PLAYER: u8 = 1 << 0;
pub(super) const INITIALIZE_CHAT: u8 = 1 << 1;
pub(super) const UPDATE_GAME_MODE: u8 = 1 << 2;
pub(super) const UPDATE_LISTED: u8 = 1 << 3;
pub(super) const UPDATE_LATENCY: u8 = 1 << 4;
pub(super) const UPDATE_DISPLAY_NAME: u8 = 1 << 5;
pub(super) const UPDATE_LIST_ORDER: u8 = 1 << 6;
pub(super) const UPDATE_HAT: u8 = 1 << 7;

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct InfoEntry {
    pub uuid: [u8; 16],
    pub name: Option<String>,
    /// (name, value, signature present) per profile property.
    pub properties: Option<Vec<(String, String, bool)>>,
    /// `INITIALIZE_CHAT`: Some(true) when a `RemoteChatSession.Data` follows.
    pub chat: Option<bool>,
    pub game_mode: Option<i32>,
    pub listed: Option<bool>,
    pub latency: Option<i32>,
    /// `UPDATE_DISPLAY_NAME`: Some(None) when the nullable name is absent.
    pub display: Option<Option<Text>>,
    pub order: Option<i32>,
    pub hat: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct InfoUpdate {
    pub actions: u8,
    pub entries: Vec<InfoEntry>,
}

/// Decodes `ClientboundPlayerInfoUpdatePacket` (`write`: enum set, then a
/// list of entries; each entry is the profile UUID followed by every action
/// writer in ordinal order: ADD_PLAYER `PLAYER_NAME` (string 16) +
/// `GAME_PROFILE_PROPERTIES` (`network/codec/ByteBufCodecs.java` 229-262:
/// count, then name, value, nullable signature), INITIALIZE_CHAT nullable
/// `RemoteChatSession.Data` (UUID, `ProfilePublicKey.Data`: INSTANT long,
/// key byte array, signature byte array), UPDATE_GAME_MODE `GameType`
/// VarInt id, UPDATE_LISTED bool, UPDATE_LATENCY VarInt,
/// UPDATE_DISPLAY_NAME nullable component, UPDATE_LIST_ORDER VarInt,
/// UPDATE_HAT bool).
pub(super) fn decode_info(raw: &[u8]) -> InfoUpdate {
    let mut r = Rd::new(raw);
    let actions = r.u8().expect("player info action set");
    let n = r.varint().expect("player info entry count");
    let mut entries = Vec::new();
    for _ in 0..n {
        let mut e = InfoEntry {
            uuid: r.uuid().expect("entry uuid"),
            ..Default::default()
        };
        if actions & ADD_PLAYER != 0 {
            e.name = Some(r.string().expect("profile name"));
            let count = r.varint().expect("property count");
            let mut props = Vec::new();
            for _ in 0..count {
                let name = r.string().expect("property name");
                let value = r.string().expect("property value");
                let sig = r.optional(|r| r.string()).expect("property signature");
                props.push((name, value, sig.is_some()));
            }
            e.properties = Some(props);
        }
        if actions & INITIALIZE_CHAT != 0 {
            let present = r.bool().expect("chat session presence");
            if present {
                r.uuid().expect("session id");
                r.i64().expect("key expiry");
                let k = r.varint().expect("key length");
                r.take(k as usize).expect("key bytes");
                let s = r.varint().expect("signature length");
                r.take(s as usize).expect("signature bytes");
            }
            e.chat = Some(present);
        }
        if actions & UPDATE_GAME_MODE != 0 {
            e.game_mode = Some(r.varint().expect("game mode"));
        }
        if actions & UPDATE_LISTED != 0 {
            e.listed = Some(r.bool().expect("listed"));
        }
        if actions & UPDATE_LATENCY != 0 {
            e.latency = Some(r.varint().expect("latency"));
        }
        if actions & UPDATE_DISPLAY_NAME != 0 {
            e.display = Some(r.optional(|r| r.text()).expect("display name"));
        }
        if actions & UPDATE_LIST_ORDER != 0 {
            e.order = Some(r.varint().expect("list order"));
        }
        if actions & UPDATE_HAT != 0 {
            e.hat = Some(r.bool().expect("hat"));
        }
        entries.push(e);
    }
    r.finish().expect("player info trailing bytes");
    InfoUpdate { actions, entries }
}

/// All `PlayerInfoUpdate` packets in `events`, decoded, in arrival order.
pub(super) fn infos(events: &[Event]) -> Vec<InfoUpdate> {
    events
        .iter()
        .filter(|e| e.id == cb::PLAYER_INFO_UPDATE)
        .map(|e| decode_info(&e.raw))
        .collect()
}

/// `ClientboundPlayerInfoRemovePacket`: list of UUIDs.
pub(super) fn info_removes(events: &[Event]) -> Vec<Vec<[u8; 16]>> {
    events
        .iter()
        .filter(|e| e.id == cb::PLAYER_INFO_REMOVE)
        .map(|e| {
            let mut r = Rd::new(&e.raw);
            let n = r.varint().unwrap();
            let v = (0..n).map(|_| r.uuid().unwrap()).collect();
            r.finish().unwrap();
            v
        })
        .collect()
}

/// `ClientboundSetPlayerTeamPacket.Parameters`
/// (`network/protocol/game/ClientboundSetPlayerTeamPacket.java` 150-158):
/// display name, prefix, suffix (trusted components), name-tag visibility
/// (`Team.Visibility` id), collision rule (`Team.CollisionRule` id),
/// optional `TeamColor` id, option byte (`PlayerTeam.packOptions`: 1 friendly
/// fire, 2 see friendly invisibles).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct TeamParams {
    pub display: String,
    pub prefix: String,
    pub suffix: String,
    pub nametag: i32,
    pub collision: i32,
    pub color: Option<i32>,
    pub options: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct TeamPkt {
    pub name: String,
    pub method: i8,
    pub params: Option<TeamParams>,
    pub players: Vec<String>,
}

/// Decodes `ClientboundSetPlayerTeamPacket` (`write` 73-84: name, method
/// byte; parameters for methods 0 and 2; player list for 0, 3 and 4).
pub(super) fn decode_team(raw: &[u8]) -> TeamPkt {
    let mut r = Rd::new(raw);
    let name = r.string().expect("team name");
    let method = r.i8().expect("team method");
    let params = if method == 0 || method == 2 {
        Some(TeamParams {
            display: r.text().expect("display").plain(),
            prefix: r.text().expect("prefix").plain(),
            suffix: r.text().expect("suffix").plain(),
            nametag: r.varint().expect("nametag visibility"),
            collision: r.varint().expect("collision rule"),
            color: r.optional(|r| r.varint()).expect("color"),
            options: r.u8().expect("options"),
        })
    } else {
        None
    };
    let players = if method == 0 || method == 3 || method == 4 {
        let n = r.varint().expect("player count");
        (0..n).map(|_| r.string().expect("player")).collect()
    } else {
        Vec::new()
    };
    r.finish().expect("team packet trailing bytes");
    TeamPkt {
        name,
        method,
        params,
        players,
    }
}

/// All SetPlayerTeam packets in `events`, decoded, in arrival order.
pub(super) fn teams(events: &[Event]) -> Vec<TeamPkt> {
    events
        .iter()
        .filter(|e| e.id == cb::SET_PLAYER_TEAM)
        .map(|e| decode_team(&e.raw))
        .collect()
}

/// `NumberFormatTypes.OPTIONAL_STREAM_CODEC`
/// (`network/chat/numbers/NumberFormatTypes.java`): bool, then VarInt type
/// (0 blank, 1 styled with a `Style` NBT, 2 fixed with a component).
#[derive(Clone, Debug, PartialEq)]
pub(super) enum NumFmt {
    Blank,
    Styled(Nbt),
    Fixed(String),
}

fn read_numfmt(r: &mut Rd<'_>) -> Option<NumFmt> {
    if !r.bool().expect("number format presence") {
        return None;
    }
    Some(match r.varint().expect("number format type") {
        0 => NumFmt::Blank,
        1 => NumFmt::Styled(r.nbt().expect("styled format")),
        2 => NumFmt::Fixed(r.text().expect("fixed format").plain()),
        t => panic!("unknown number format type {t}"),
    })
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ObjectivePkt {
    pub name: String,
    pub method: i8,
    pub display: Option<String>,
    pub render: Option<i32>,
    pub format: Option<NumFmt>,
}

/// Decodes `ClientboundSetObjectivePacket` (`write` 37-48: name, method
/// byte; for methods 0 and 2 the display component, the `RenderType` enum
/// (0 integer, 1 hearts) and the optional number format).
pub(super) fn decode_objective(raw: &[u8]) -> ObjectivePkt {
    let mut r = Rd::new(raw);
    let name = r.string().expect("objective name");
    let method = r.i8().expect("objective method");
    let (display, render, format) = if method == 0 || method == 2 {
        let d = r.text().expect("objective display").plain();
        let rt = r.varint().expect("render type");
        (Some(d), Some(rt), read_numfmt(&mut r))
    } else {
        (None, None, None)
    };
    r.finish().expect("objective trailing bytes");
    ObjectivePkt {
        name,
        method,
        display,
        render,
        format,
    }
}

pub(super) fn objectives(events: &[Event]) -> Vec<ObjectivePkt> {
    events
        .iter()
        .filter(|e| e.id == cb::SET_OBJECTIVE)
        .map(|e| decode_objective(&e.raw))
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ScorePkt {
    pub owner: String,
    pub objective: String,
    pub value: i32,
    pub display: Option<String>,
    pub format: Option<NumFmt>,
}

/// Decodes `ClientboundSetScorePacket` (record codec: owner, objective,
/// VarInt score, `TRUSTED_OPTIONAL_STREAM_CODEC` display, optional number
/// format).
pub(super) fn decode_score(raw: &[u8]) -> ScorePkt {
    let mut r = Rd::new(raw);
    let owner = r.string().expect("score owner");
    let objective = r.string().expect("score objective");
    let value = r.varint().expect("score value");
    let display = r
        .optional(|r| r.text())
        .expect("score display")
        .map(|t| t.plain());
    let format = read_numfmt(&mut r);
    r.finish().expect("score trailing bytes");
    ScorePkt {
        owner,
        objective,
        value,
        display,
        format,
    }
}

pub(super) fn scores(events: &[Event]) -> Vec<ScorePkt> {
    events
        .iter()
        .filter(|e| e.id == cb::SET_SCORE)
        .map(|e| decode_score(&e.raw))
        .collect()
}

/// `(slot, objective name)` of every SetDisplayObjective in `events`
/// (`ClientboundSetDisplayObjectivePacket`: `DisplaySlot` id, name; a
/// cleared slot carries "").
pub(super) fn displays(events: &[Event]) -> Vec<(i32, String)> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::SetDisplayObjective { slot, name } => Some((*slot, name.clone())),
            _ => None,
        })
        .collect()
}

/// `(owner, objective)` of every ResetScore in `events`.
pub(super) fn resets(events: &[Event]) -> Vec<(String, Option<String>)> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::ResetScore { owner, objective } => Some((owner.clone(), objective.clone())),
            _ => None,
        })
        .collect()
}

/// Every scoreboard/team packet kind in `events` (for "nothing was sent"
/// assertions).
pub(super) fn scoreboard_traffic(events: &[Event]) -> Vec<&Event> {
    events
        .iter()
        .filter(|e| {
            [
                cb::SET_OBJECTIVE,
                cb::SET_DISPLAY_OBJECTIVE,
                cb::SET_SCORE,
                cb::RESET_SCORE,
                cb::SET_PLAYER_TEAM,
            ]
            .contains(&e.id)
        })
        .collect()
}

/// A Play-state `ServerboundClientInformationPacket`
/// (`server/level/ClientInformation.java` codec: language string, view
/// distance byte, chat visibility VarInt, chat colours bool, model
/// customisation unsigned byte, main hand VarInt, text filtering bool,
/// allows listing bool, particle status VarInt), with the same values the
/// harness sends during configuration except `skin_parts`.
pub(super) fn client_information(skin_parts: u8) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::CLIENT_INFORMATION);
    w.string("en_us")
        .u8(8)
        .varint(0)
        .bool(true)
        .u8(skin_parts)
        .varint(1)
        .bool(false)
        .bool(true)
        .varint(0);
    w.0
}

/// `ServerboundChangeGameModePacket` (`GameType.STREAM_CODEC`: VarInt id).
pub(super) fn change_game_mode(mode: i32) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::CHANGE_GAME_MODE);
    w.varint(mode);
    w.0
}

/// Generates, for every `name: scenario(args);` row, a SmolMC test and an
/// `#[ignore]`d stock witness `stock::<name>` running the same scenario.
macro_rules! social_cases {
    ($($name:ident: $scenario:ident($($arg:expr),* $(,)?);)*) => {
        $(
            #[tokio::test(start_paused = true)]
            async fn $name() {
                let b = Backend::smolmc(Spec::survival()).await;
                $scenario(&b, $($arg),*).await;
            }
        )*
        mod stock {
            use super::*;
            $(
                #[tokio::test]
                #[ignore = "requires stock vanilla 26.3"]
                async fn $name() {
                    let b = Backend::stock("smolmc-flat").await;
                    $scenario(&b, $($arg),*).await;
                }
            )*
        }
    };
}
pub(super) use social_cases;
