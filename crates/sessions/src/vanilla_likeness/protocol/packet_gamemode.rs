//! `ServerboundChangeGameModePacket` raw-path parity slice (queue item
//! `change_game_mode`, `.agent-state/SCOUT_PROTOCOL_PACKETS.md` top-12 item 7).
//! **Awaiting validation** — authored from `unz/` only (MC 26.3, protocol 777).
//!
//! NOTE ON THE TASK BRIEF: the brief asked to "confirm players CANNOT send a
//! game-mode packet in 26.3 (no SB handler)". That is FALSE for this build:
//! `unz/net/minecraft/network/protocol/game/ServerboundChangeGameModePacket.java`
//! exists, is registered (`GamePacketTypes.java:139`
//! `SERVERBOUND_CHANGE_GAME_MODE = createServerbound("change_game_mode")`,
//! network id 0x05 per `generated/ids.rs` play_sb), wired in
//! `GameProtocols.java:63` and handled by
//! `server/network/ServerGamePacketListenerImpl.java:2430-2437`
//! `handleChangeGameMode`. This slice therefore tests the real SB path.
//!
//! Source map (re-verified line-by-line while authoring):
//!
//! - SB wire: `ServerboundChangeGameModePacket.java:9-21` record
//!   `(GameType mode)`; `STREAM_CODEC = StreamCodec.composite(GameType.STREAM_CODEC,
//!   ...)` — a single VarInt. `world/level/GameType.java:23-27`:
//!   `STREAM_CODEC = ByteBufCodecs.idMapper(ByIdMap.continuous(getId, values(),
//!   OutOfBoundsStrategy.ZERO), getId)`; `util/ByIdMap.java:83-95` case 0:
//!   `idx >= 0 && idx < length ? sortedValues[idx] : sortedValues[0]` — every
//!   int (negative or >= 4) maps to `values()[0]` = SURVIVAL.
//!   `network/VarInt.java:28-40` `read`: accumulates 7 bits/byte, throws
//!   `RuntimeException("VarInt too big")` only past 5 bytes; the 5th byte's
//!   high nibble is NOT checked, so `(0x10 << 28)` wraps in the Java int.
//! - Handler: `ServerGamePacketListenerImpl.java:2430-2437`:
//!   `ensureRunningOnSameThread`; `GameModeCommand.PERMISSION_CHECK.check`
//!   (`GameModeCommand.java:24` = `PermissionCheck.Require(Permissions.COMMANDS_GAMEMASTER)`;
//!   `server/permissions/Permissions.java:8` = `HasCommandLevel(GAMEMASTERS)`;
//!   `PermissionLevel.java:12` GAMEMASTERS id 2) else a warn log and NOTHING
//!   else; with permission `GameModeCommand.setGameMode(this.player, packet.mode())`
//!   (`GameModeCommand.java:70-72` → `setGameMode(player.createCommandSourceStack(),
//!   player, type)` — the player's OWN source, i.e. the self-feedback branch).
//! - Command core: `GameModeCommand.java:74-80` `setGameMode(source, player, type)`:
//!   `player.setGameMode(type)` true → `logGamemodeChange` (self branch:
//!   `commands.gamemode.success.self` with arg `gameMode.<name>`,
//!   `:36-49`); false (unchanged mode) → no message, not counted (`:53-66`).
//! - CB sequence: `server/level/ServerPlayer.java:1945-1967` `setGameMode`:
//!   `wasSpectator = isSpectator()`; `gameMode.changeGameModeForPlayer(mode)`
//!   false → return false sending NOTHING (same-mode no-op); else
//!   `connection.send(ClientboundGameEventPacket(CHANGE_GAME_MODE,
//!   (float) mode.getId()))` to the ACTOR only, spectator branch
//!   (`removeEntitiesOnShoulder/stopRiding/stopUsingItem/
//!   stopLocationBasedEffects`) else `setCamera(this)` (+ `runLocationChangedEffects`
//!   when leaving spectator), then `onUpdateAbilities()` (second abilities packet)
//!   and `updateEffectVisibility()`.
//! - `server/level/ServerPlayerGameMode.java:66-86` `changeGameModeForPlayer`:
//!   same mode → false; else `setGameModeForPlayer` (which applies
//!   `GameType.updatePlayerAbilities`, `GameType.java:66-84`), then clears
//!   `flying` when `abilities.flying && mode != SPECTATOR && isInRangeOfGround()`
//!   (`:96-100`), then `player.onUpdateAbilities()` (FIRST abilities packet,
//!   `ServerPlayer.java:1933-1938` → `ClientboundPlayerAbilitiesPacket` actor-only
//!   + `updateInvisibilityStatus`), then
//!   `level.getServer().getPlayerList().broadcastAll(ClientboundPlayerInfoUpdatePacket(
//!   Action.UPDATE_GAME_MODE, player))` — `server/players/PlayerList.java:513-522`
//!   sends to EVERY listed player INCLUDING the actor — then
//!   `updateSleepingPlayerList()` and (CREATIVE only) `resetCurrentImpulseContext()`.
//!   So the actor's order is A, I, G, A and every OTHER player gets I only.
//! - `network/protocol/game/ClientboundGameEventPacket.java:16`:
//!   `CHANGE_GAME_MODE = Type(3)`; wire = byte event id + float param (`:44-47`).
//! - `ClientboundPlayerInfoUpdatePacket.java`: actions enumset (`Action` ids
//!   ADD_PLAYER 0 … UPDATE_GAME_MODE 2, UPDATE_LATENCY 4 … UPDATE_HAT 7,
//!   `:120-155`; UPDATE_GAME_MODE writer = `GameType.STREAM_CODEC` VarInt,
//!   `:132-137`); entry = UUID then every set action's writer in ordinal order
//!   (`:50-76`). Broadcast here carries ONLY `UPDATE_GAME_MODE`.
//! - `ClientboundPlayerAbilitiesPacket.java:11-63`: byte bitfield
//!   (1 invulnerable, 2 flying, 4 canFly, 8 instabuild) + float flyingSpeed +
//!   float walkingSpeed. `GameType.updatePlayerAbilities` (`GameType.java:66-84`):
//!   CREATIVE mayfly+instabuild+invulnerable (13) leaving `flying` alone;
//!   SPECTATOR mayfly+invulnerable+flying (7) clearing instabuild; SURVIVAL and
//!   ADVENTURE clear all four (0). `world/entity/player/Abilities.java:14-22`:
//!   default speeds 0.05 / 0.1, untouched by game modes.
//! - Decode faults: `network/codec/IdDispatchCodec.java:26-43` wraps any body
//!   decode exception in `DecoderException("Failed to decode packet '" + type
//!   + "'")`; `network/PacketDecoder.java:24-45` additionally rejects a frame
//!   with leftover bytes by throwing
//!   `IOException("Packet " + protocolId + "/" + packetType + " (" +
//!   simpleName + ") was larger than I expected, found " + n + " bytes extra
//!   whilst reading packet " + packetType)` — for play,
//!   `network/ConnectionProtocol.java:5` `PLAY("play")`,
//!   `network/protocol/PacketType.java:7-10` `flow.id() + "/" + id` with
//!   `Identifier.withDefaultNamespace` (`GamePacketTypes.java:207-209`).
//!   `network/Connection.java:110-153` `exceptionCaught`: first fault while
//!   `getSending() == CLIENTBOUND` (`:450-452` = receiving's opposite, i.e. true
//!   while handling a serverbound fault) sends `ClientboundDisconnectPacket(
//!   disconnect.genericReason["Internal Exception: " + cause])` then closes.
//!   netty 4.2.16 (the 26.3 library set) `ByteToMessageDecoder.callDecode`
//!   wraps non-`DecoderException` in `DecoderException(cause)` and
//!   `String.valueOf` renders `DecoderException: java.io.IOException: <msg>`
//!   (verified against `.tools/mc-26.3` netty jars + JDK 25).
//!
//! Existing coverage (dedup, read-only): `world/edge_social_tablist.rs`
//! `game_mode_change_broadcast` asserts the same A/I/G/A + watcher-I wire
//! sequence per mode but triggered through `set_mode` (console/fixture path),
//! plus the unchanged-mode no-op via console; `change_game_mode_packet_permission`
//! asserts the SB path for CREATIVE only (op trace + feedback, non-op ignored);
//! `world/edge_wres_perm_handlers.rs` covers the level-1-vs-2 SB gate;
//! `world/edge_social_gamemode.rs` covers the abilities matrix, flight kept/cleared
//! across spectator↔creative, respawn previous-mode and `/gamemode` command
//! feedback; `world/edge_cmds_world.rs::gamemode_feedback_matrix` covers the
//! player/command feedback matrix; `world/edge_session_misc.rs` establishes the
//! decode-failure kick convention for OTHER SB packets (client_command,
//! bundle_item_selected) — never for change_game_mode. This slice adds: the SB
//! raw path for ALL FOUR modes, the SB unchanged-mode no-op (with watcher
//! silence), the out-of-range/negative id → SURVIVAL mapping, the >i32 varint
//! wrap branch, both decode-fault branches (truncated body, trailing bytes), and
//! the SB-path watcher recipient rule.
//!
//! SmolMC classification before running (read-only trace): `lib.rs:3352-3384`
//! `Delivery::GameMode` sends `[abilities, info, game_mode, abilities]` to the
//! actor and `broadcast_others(info)`, with a same-mode `continue` — matching
//! the unz order/recipients. `commands/player.rs:507-525`
//! `change_game_mode_request` gates on level < 2 (silent, matching the warn-only
//! branch) and maps unknown ids to survival. Two divergences are expected RED
//! on SmolMC (kept red as defect reports): (a) `protocol-777/src/lib.rs:43-56`
//! `decode_varint` rejects a 5th-byte high nibble (`VarIntOverflow`) while
//! vanilla wraps it and applies the ByIdMap ZERO branch; (b) trailing bytes are
//! answered with the body-decode `Failed to decode packet` reason while vanilla
//! produces the `PacketDecoder` IOException reason.
//!
//! Uncovered branches (declared, not asserted): spectator side effects
//! (`ServerPlayer.java:1953-1957` shoulder/riding/using-item/location-effects —
//! no direct packet contract here), `runLocationChangedEffects` on leaving
//! spectator, `updateSleepingPlayerList`/`resetCurrentImpulseContext`
//! (internal state), spectator invisibility + effect-visibility metadata sync
//! (`LivingEntity.java:916-923,3650-3652` — generic entity-tracker mechanism),
//! the level-1/2 permission boundary (covered in world), flight kept across
//! spectator→creative (covered in world), respawn interaction (covered in
//! world), and the client-side effect contract (no client package in `unz/`).
//!
//! Status: every test is NEWLY AUTHORED and AWAITING INDEPENDENT VALIDATION.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Nbt, Rd, Text, Wr};
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::{self, play_cb as cb};

/// Paired `smolmc` (normal suite) and `stock` (`#[ignore]`, live vanilla 26.3)
/// tests from one shared scenario body, mirroring `protocol/packet_cursor.rs`.
macro_rules! gm_scenario {
    ($name:ident, $body:path) => {
        mod $name {
            use super::*;
            #[tokio::test(start_paused = true)]
            async fn smolmc() {
                let b = Backend::smolmc(Spec::survival()).await;
                $body(&b).await;
            }
            #[tokio::test]
            #[ignore = "needs the stock 26.3 reference server"]
            async fn stock() {
                let b = Backend::stock("smolmc-flat").await;
                $body(&b).await;
            }
        }
    };
}

/// `ServerboundChangeGameModePacket`: packet id 0x05 + `GameType.STREAM_CODEC`
/// VarInt (`ServerboundChangeGameModePacket.java:11`,
/// `GameType.java:25`).
fn sb_change_game_mode(mode: i32) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::CHANGE_GAME_MODE);
    w.varint(mode);
    w.0
}

/// Raw frame bytes for the decode-fault scenarios (id already included).
fn raw_sb(bytes: &[u8]) -> Vec<u8> {
    let mut v = vec![vanilla::play_sb::CHANGE_GAME_MODE as u8];
    v.extend_from_slice(bytes);
    v
}

/// `GameType.updatePlayerAbilities` flags for a player on the ground that has
/// never flown (`flying` false entering the change, so the ground reset at
/// `ServerPlayerGameMode.java:73-75` never fires): SURVIVAL/ADVENTURE 0,
/// CREATIVE 13 (invulnerable|canFly|instabuild), SPECTATOR 7
/// (invulnerable|flying|canFly, instabuild cleared).
fn mode_flags(mode: u8) -> u8 {
    match mode {
        1 => 0x0D,
        3 => 0x07,
        _ => 0,
    }
}

/// All `PlayerAbilities` in `ev` as `(flags, fly, walk)`.
fn abilities(ev: &[Event]) -> Vec<(u8, f32, f32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::PlayerAbilities {
                flags,
                fly_speed,
                walk_speed,
            } => Some((flags, fly_speed, walk_speed)),
            _ => None,
        })
        .collect()
}

/// `ClientboundGameEventPacket` CHANGE_GAME_MODE (event 3) params in `ev`.
fn game_event_modes(ev: &[Event]) -> Vec<f32> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::GameEvent { event: 3, param } => Some(param),
            _ => None,
        })
        .collect()
}

/// `ClientboundPlayerInfoUpdatePacket` with a single `UPDATE_GAME_MODE` action
/// (bit 2 = 0x04) or `UPDATE_LATENCY` (bit 4 = 0x10): enumset byte, VarInt
/// entry count, then per entry UUID + the set action's writer
/// (`ClientboundPlayerInfoUpdatePacket.java:50-76,120-155`).
fn info_update(raw: &[u8]) -> (u8, [u8; 16], Option<i32>) {
    let mut r = Rd::new(raw);
    let actions = r.u8().expect("info actions byte");
    assert!(
        actions == 0x04 || actions == 0x10,
        "expected a single UPDATE_GAME_MODE (0x04) or UPDATE_LATENCY (0x10) \
         player-info update, got actions {actions:#04x}"
    );
    let n = r.varint().expect("info entry count");
    assert_eq!(n, 1, "one entry per game-mode update");
    let uuid = r.uuid().expect("entry uuid");
    let mode = if actions & 0x04 != 0 {
        Some(r.varint().expect("game mode"))
    } else {
        None
    };
    (actions, uuid, mode)
}

/// The game-mode packets `subject` received in `ev`, in order, reduced to
/// `(kind, value)`: `A` abilities flags, `I` info-update game mode, `G`
/// CHANGE_GAME_MODE param. Periodic `UPDATE_LATENCY` refreshes are skipped
/// (they carry no game-mode entry).
fn mode_trace(ev: &[Event], subject: [u8; 16]) -> Vec<(char, i32)> {
    let mut out = Vec::new();
    for e in ev {
        match &e.pkt {
            Cb::PlayerAbilities { flags, .. } => out.push(('A', *flags as i32)),
            Cb::GameEvent { event: 3, param } => out.push(('G', *param as i32)),
            _ if e.id == cb::PLAYER_INFO_UPDATE => {
                let (actions, uuid, mode) = info_update(&e.raw);
                if actions == 0x10 {
                    continue; // periodic PlayerList latency refresh
                }
                if uuid == subject {
                    out.push(('I', mode.expect("UPDATE_GAME_MODE value")));
                }
            }
            _ => {}
        }
    }
    out
}

/// SystemChat texts (non-overlay) in `events`.
fn chats(events: &[Event]) -> Vec<Text> {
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

/// True if `text` is the feedback `key` (root translation or plain form).
fn key_matches(text: &Text, key: &str) -> bool {
    if text.translate_key() == Some(key) {
        return true;
    }
    let plain = text.plain();
    plain == key || plain.starts_with(&format!("{key}["))
}

/// The feedback text `key` inside `events` (panics with context if absent).
fn feedback(events: &[Event], key: &str) -> Text {
    chats(events)
        .into_iter()
        .find(|t| key_matches(t, key))
        .unwrap_or_else(|| panic!("no feedback {key}:\n{}", fmt_events(events)))
}

/// Gamemode feedback texts — any SystemChat whose key is one of the three
/// keys `GameModeCommand.logGamemodeChange` (`GameModeCommand.java:36-49`)
/// can emit. Stock stepping broadcasts `chat.type.admin` /
/// `commands.tick.step.success` on every `tick step`; that is harness
/// stepping noise, not gamemode feedback, so no-op windows filter to these
/// keys instead of demanding an empty chat list.
fn gamemode_chats(events: &[Event]) -> Vec<Text> {
    chats(events)
        .into_iter()
        .filter(|t| {
            key_matches(t, "commands.gamemode.success.self")
                || key_matches(t, "commands.gamemode.success.other")
                || key_matches(t, "gameMode.changed")
        })
        .collect()
}

/// Arguments (`with`) of a translatable feedback, flattened.
fn args(text: &Text) -> Vec<String> {
    match text.0.get("with") {
        Some(Nbt::List(v)) => v.iter().map(|a| Text(a.clone()).plain()).collect(),
        _ => Vec::new(),
    }
}

/// Play Disconnect reasons in `events` (plain text).
fn disconnects(events: &[Event]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::Disconnect { reason } => Some(reason.plain()),
            _ => None,
        })
        .collect()
}

/// Joins `name` and makes it a vanilla operator (stock console `op <name>` →
/// `PlayerList.op`; SmolMC `Server::grant_operator`), mirroring
/// `world/edge_social_support.rs::op_join`.
async fn op_join(b: &Backend, name: &str) -> Client {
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

/// The `ClientboundGameEventPacket` + `PlayerInfoUpdate` + two
/// `PlayerAbilities` bundle one real mode change must send to its actor, with
/// `commands.gamemode.success.self [gameMode.<name>]` feedback
/// (`GameModeCommand.java:36-41,70-80`), and asserts the abilities speeds stay
/// at the `Abilities` defaults (`Abilities.java:14-22`).
async fn assert_change(b: &Backend, c: &Client, mode: u8, name: &str) {
    let uuid = {
        let st = c.st();
        st.uuid
    };
    let m = c.mark();
    c.send(sb_change_game_mode(mode as i32));
    b.quiet().await;
    b.tick(3).await;
    let ev = c.events_since(m);
    let want_trace = vec![
        ('A', mode_flags(mode) as i32),
        ('I', mode as i32),
        ('G', mode as i32),
        ('A', mode_flags(mode) as i32),
    ];
    assert_eq!(
        mode_trace(&ev, uuid),
        want_trace,
        "SB change to {name} ({mode}):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        game_event_modes(&ev),
        vec![mode as f32],
        "exactly one CHANGE_GAME_MODE(3, {mode}) for {name}:\n{}",
        fmt_events(&ev)
    );
    let ab = abilities(&ev);
    assert_eq!(
        ab.len(),
        2,
        "two abilities packets for {name}:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(ab[0], ab[1], "both abilities packets identical ({name})");
    assert_eq!(
        (ab[0].1, ab[0].2),
        (0.05, 0.1),
        "Abilities default speeds untouched ({name})"
    );
    assert_eq!(
        args(&feedback(&ev, "commands.gamemode.success.self")),
        vec![format!("gameMode.{name}")],
        "self feedback for {name}:\n{}",
        fmt_events(&ev)
    );
}

// ---- scenarios -------------------------------------------------------------

/// VANILLA: `ServerGamePacketListenerImpl.handleChangeGameMode:2430-2437` →
///   `GameModeCommand.setGameMode(player, mode)` (own source) →
///   `ServerPlayer.setGameMode:1945-1967` → `changeGameModeForPlayer:66-86`
///   (abilities #1, UPDATE_GAME_MODE broadcast incl. actor, then GameEvent(3,
///   id) + abilities #2 to the actor) + `logGamemodeChange` self feedback.
/// PATH: client SB 0x05 → permission check (op) → setGameMode → CB A/I/G/A.
/// EXPECT: chained 0→1→2→3→0 via raw SB packets: each row sends exactly
///   [A(flags), I(mode), G(mode), A(flags)] with flags 13/0/7/0, one
///   GameEvent(3, mode), identical abilities at speeds 0.05/0.1, and
///   `commands.gamemode.success.self [gameMode.<name>]`.
/// WHY: `GameType.updatePlayerAbilities` flag arithmetic (CREATIVE 13,
///   SPECTATOR 7, others 0) with `flying` false on the ground;
///   `(float) mode.getId()` is exact for 0..=3.
/// DETECTS: missing/extra packets per change, wrong order, wrong flags, a
///   GameEvent leaking to others, feedback missing or wrong per mode.
/// LIMITS: join default mode must be SURVIVAL (`calculateGameModeForNewPlayer`
///   → `getDefaultGameType`, no forced gamemode in either profile); the first
///   row's full trace proves it — a creative default would fail row 1 as a
///   no-op, never pass silently. Stays on the ground, so the flight-reset
///   branch (`ServerPlayerGameMode.java:73-75`) never fires.
async fn scenario_sb_gamemode_packet_switches_all_four_modes(b: &Backend) {
    let c = op_join(b, "GmAll").await;
    b.freeze().await;
    for (mode, name) in [
        (1u8, "creative"),
        (2, "adventure"),
        (3, "spectator"),
        (0, "survival"),
    ] {
        assert_change(b, &c, mode, name).await;
    }
    c.assert_healthy();
}

/// VANILLA: `changeGameModeForPlayer:67-69` returns false for the current
///   mode → `ServerPlayer.setGameMode:1947-1949` returns false →
///   `GameModeCommand.setGameMode:74-80` sends no `logGamemodeChange`.
/// PATH: SB 0x05 with the already-active mode → zero packets, zero chat.
/// EXPECT: after a proven creative switch, re-sending mode 1 sends NOTHING to
///   the actor (no A/I/G, no gamemode feedback) and NOTHING to a watcher.
/// WHY: the same-mode branch precedes every send in the chain.
/// DETECTS: a packet or feedback for an unchanged mode, a watcher broadcast
///   without the change.
/// LIMITS: the positive trigger (first switch) is asserted in-scenario; the
///   watcher is plain (no permission needed to observe the broadcast). The
///   no-op chat window filters to the three `logGamemodeChange` keys because
///   stock stepping broadcasts `chat.type.admin` tick-step noise.
async fn scenario_sb_gamemode_packet_unchanged_mode_sends_nothing(b: &Backend) {
    let a = op_join(b, "GmNoop").await;
    let w = b.join("NoopWatch").await;
    b.freeze().await;
    // Positive evidence: the actor really becomes creative first.
    let au = {
        let st = a.st();
        st.uuid
    };
    let wm = w.mark();
    let m = a.mark();
    a.send(sb_change_game_mode(1));
    b.quiet().await;
    b.tick(3).await;
    assert_eq!(
        mode_trace(&a.events_since(m), au),
        vec![('A', 13), ('I', 1), ('G', 1), ('A', 13)],
        "precondition switch to creative:\n{}",
        fmt_events(&a.events_since(m))
    );
    // Positive evidence the watcher really tracks the actor: the broadcast
    // carries I to it for the precondition switch.
    assert_eq!(
        mode_trace(&w.events_since(wm), au),
        vec![('I', 1)],
        "precondition broadcast to watcher:\n{}",
        fmt_events(&w.events_since(wm))
    );
    // Re-send the unchanged mode: nothing may go out.
    let (m2, wm2) = (a.mark(), w.mark());
    a.send(sb_change_game_mode(1));
    b.quiet().await;
    b.tick(3).await;
    let ev_a = a.events_since(m2);
    let ev_w = w.events_since(wm2);
    assert!(
        mode_trace(&ev_a, au).is_empty(),
        "unchanged mode must send the actor nothing:\n{}",
        fmt_events(&ev_a)
    );
    assert!(
        gamemode_chats(&ev_a).is_empty(),
        "unchanged mode must send no gamemode feedback:\n{}",
        fmt_events(&ev_a)
    );
    assert!(
        mode_trace(&ev_w, au).is_empty(),
        "unchanged mode must not broadcast to watchers:\n{}",
        fmt_events(&ev_w)
    );
    a.assert_healthy();
    w.assert_healthy();
}

/// VANILLA: `GameType.STREAM_CODEC` → `ByIdMap.continuous(..., ZERO)`
///   (`ByIdMap.java:92-94`): `idx >= 0 && idx < 4 ? values[idx] : SURVIVAL` —
///   4 (first id above the enum), 255 and -1 all decode to SURVIVAL.
/// PATH: SB 0x05 with an out-of-range id → handleChangeGameMode →
///   setGameMode(SURVIVAL) → A/I/G/A + self feedback.
/// EXPECT: from a proven creative state, id 4 switches to survival (full
///   trace + `gameMode.survival` feedback); id 255 while already survival is
///   a no-op; id -1 (5-byte VarInt FF FF FF FF 0F) from creative switches to
///   survival again.
/// WHY: boundary 3 (SPECTATOR, valid) vs 4 (first invalid); negative ids are
///   legal VarInts and take the ZERO branch (`idx >= 0` fails).
/// DETECTS: clamping to the nearest mode, rejecting out-of-range ids,
///   treating -1 as invalid, feedback for the no-op row.
/// LIMITS: 255 is sent as the two-byte VarInt [FF 01] (value 255), not one
///   byte. The id-255 no-op window filters chat to the three
///   `logGamemodeChange` keys (stock tick-step noise exclusion).
async fn scenario_sb_gamemode_packet_out_of_range_ids_map_to_survival(b: &Backend) {
    let c = op_join(b, "GmRange").await;
    b.freeze().await;
    // Precondition + positive evidence: creative.
    let m = c.mark();
    c.send(sb_change_game_mode(1));
    b.quiet().await;
    b.tick(3).await;
    let uuid = {
        let st = c.st();
        st.uuid
    };
    let ev = c.events_since(m);
    assert_eq!(
        mode_trace(&ev, uuid),
        vec![('A', 13), ('I', 1), ('G', 1), ('A', 13)],
        "precondition creative:\n{}",
        fmt_events(&ev)
    );
    // id 4: first out-of-range id → SURVIVAL.
    let m = c.mark();
    c.send(sb_change_game_mode(4));
    b.quiet().await;
    b.tick(3).await;
    let ev = c.events_since(m);
    assert_eq!(
        mode_trace(&ev, uuid),
        vec![('A', 0), ('I', 0), ('G', 0), ('A', 0)],
        "id 4 must switch creative → survival:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        args(&feedback(&ev, "commands.gamemode.success.self")),
        vec!["gameMode.survival".to_string()],
        "id 4 feedback:\n{}",
        fmt_events(&ev)
    );
    // id 255 while already survival: decodes to SURVIVAL → no-op.
    let m = c.mark();
    c.send(sb_change_game_mode(255));
    b.quiet().await;
    b.tick(3).await;
    let ev = c.events_since(m);
    assert!(
        mode_trace(&ev, uuid).is_empty() && gamemode_chats(&ev).is_empty(),
        "id 255 (survival) must be a no-op:\n{}",
        fmt_events(&ev)
    );
    // id -1: negative VarInt → SURVIVAL (from a proven creative state).
    let m = c.mark();
    c.send(sb_change_game_mode(1));
    b.quiet().await;
    b.tick(3).await;
    let ev = c.events_since(m);
    assert_eq!(
        mode_trace(&ev, uuid),
        vec![('A', 13), ('I', 1), ('G', 1), ('A', 13)],
        "re-precondition creative:\n{}",
        fmt_events(&ev)
    );
    let m = c.mark();
    c.send(sb_change_game_mode(-1));
    b.quiet().await;
    b.tick(3).await;
    let ev = c.events_since(m);
    assert_eq!(
        mode_trace(&ev, uuid),
        vec![('A', 0), ('I', 0), ('G', 0), ('A', 0)],
        "id -1 must switch creative → survival:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        args(&feedback(&ev, "commands.gamemode.success.self")),
        vec!["gameMode.survival".to_string()],
        "id -1 feedback:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `network/VarInt.java:28-40` reads exactly 5 bytes max and does
///   NOT check the 5th byte's high nibble, so [FF FF FF FF 10] accumulates
///   `0x10 << 28`, which wraps to 0 in the Java int → value 0x0FFFFFFF =
///   268435455 → `ByIdMap` ZERO branch → SURVIVAL (`ByIdMap.java:92-94`).
/// PATH: SB 0x05 + [FF FF FF FF 10] → handleChangeGameMode → survival change.
/// EXPECT: from a proven creative state the packet switches to survival
///   (full A/I/G/A + `gameMode.survival` feedback) and the connection stays
///   healthy.
/// WHY: Java int shift semantics (2^32 ≡ 0); 268435455 >= 4 → values()[0].
/// DETECTS: rejecting an above-i32 VarInt (SmolMC `decode_varint` returns
///   `VarIntOverflow` for a 5th-byte high nibble — expected RED defect), or
///   mapping it to anything but SURVIVAL.
/// LIMITS: obscure wire edge; a real client only sends 0..=3, but the
///   protocol contract accepts any 5-byte VarInt.
async fn scenario_sb_gamemode_packet_varint_above_i32_wraps_to_survival(b: &Backend) {
    let c = op_join(b, "GmWrap").await;
    b.freeze().await;
    let m = c.mark();
    c.send(sb_change_game_mode(1));
    b.quiet().await;
    b.tick(3).await;
    let uuid = {
        let st = c.st();
        st.uuid
    };
    let ev = c.events_since(m);
    assert_eq!(
        mode_trace(&ev, uuid),
        vec![('A', 13), ('I', 1), ('G', 1), ('A', 13)],
        "precondition creative:\n{}",
        fmt_events(&ev)
    );
    let m = c.mark();
    c.send(raw_sb(&[0xFF, 0xFF, 0xFF, 0xFF, 0x10]));
    b.quiet().await;
    b.tick(3).await;
    let ev = c.events_since(m);
    assert_eq!(
        mode_trace(&ev, uuid),
        vec![('A', 0), ('I', 0), ('G', 0), ('A', 0)],
        "above-i32 VarInt must wrap to 268435455 → SURVIVAL:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        args(&feedback(&ev, "commands.gamemode.success.self")),
        vec!["gameMode.survival".to_string()],
        "wrap feedback:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `IdDispatchCodec.java:33-40` wraps the body-decode failure
///   (`VarInt.read` → netty `readByte` on an empty buffer) in
///   `DecoderException("Failed to decode packet 'serverbound/minecraft:change_game_mode'")`;
///   `Connection.java:122-141` sends it as `disconnect.genericReason`
///   ("Internal Exception: " + cause) and closes (first fault, sending ==
///   CLIENTBOUND, `:450-452`).
/// PATH: SB frame [0x05] (no body byte) → decode fault → Disconnect + close.
/// EXPECT: exactly one Disconnect
///   `disconnect.genericReason[Internal Exception: io.netty.handler.codec.DecoderException:
///   Failed to decode packet 'serverbound/minecraft:change_game_mode']` and a
///   closed connection.
/// WHY: the codec is a bare VarInt; a missing body byte is a decode failure
///   before `handleChangeGameMode` runs (no permission message, no kick
///   reason of its own).
/// DETECTS: accepting the truncated packet, a different disconnect reason, or
///   no disconnect.
/// LIMITS: permission level is irrelevant (the fault precedes the handler).
async fn scenario_sb_gamemode_packet_truncated_disconnects_with_decode_failure(b: &Backend) {
    let c = b.join("GmTrunc").await;
    b.freeze().await;
    let m = c.mark();
    c.send(raw_sb(&[]));
    b.until(
        &c,
        10,
        "disconnect after truncated change_game_mode",
        |st| st.closed.is_some(),
    )
    .await;
    let ev = c.events_since(m);
    assert_eq!(
        disconnects(&ev),
        [format!(
            "disconnect.genericReason[Internal Exception: io.netty.handler.codec.DecoderException: \
             Failed to decode packet 'serverbound/minecraft:change_game_mode']"
        )],
        "truncated packet disconnect reasons:\n{}",
        fmt_events(&ev)
    );
    assert!(c.st().closed.is_some(), "connection must close");
}

/// VANILLA: `PacketDecoder.java:37-41` rejects a frame with leftover bytes:
///   `IOException("Packet play/serverbound/minecraft:change_game_mode
///   (ServerboundChangeGameModePacket) was larger than I expected, found 1
///   bytes extra whilst reading packet serverbound/minecraft:change_game_mode")`
///   (play protocol id `ConnectionProtocol.java:5`, packet type
///   `PacketType.java:7-10` + `GamePacketTypes.java:207-209`); netty
///   `ByteToMessageDecoder.callDecode` (4.2.16, verified against the 26.3
///   library set) wraps it in `DecoderException(cause)` and
///   `Connection.exceptionCaught:122` renders
///   "Internal Exception: " + `String.valueOf(cause)` =
///   "io.netty.handler.codec.DecoderException: java.io.IOException: <msg>".
/// PATH: SB frame [0x05, 0x01, 0xFF] → body decodes (mode 1) → 1 trailing
///   byte → IOException → Disconnect + close.
/// EXPECT: exactly one Disconnect with the packet-decoder reason above (NOT
///   the body-decode `Failed to decode packet` text) and a closed connection.
/// WHY: the trailing-byte fault is raised by `PacketDecoder`, outside
///   `IdDispatchCodec`, so it keeps the IOException message.
/// DETECTS: answering trailing bytes with the body-decode reason (SmolMC's
///   `social::decode_failure` — expected RED defect report), ignoring the
///   extra byte, or not disconnecting.
/// LIMITS: the netty wrapping step is library behaviour (cited from the 26.3
///   netty jars + JDK 25 check), the unz message is cited from PacketDecoder.
async fn scenario_sb_gamemode_packet_trailing_bytes_disconnect_with_packet_decoder_reason(
    b: &Backend,
) {
    let c = b.join("GmTrail").await;
    b.freeze().await;
    let m = c.mark();
    c.send(raw_sb(&[0x01, 0xFF]));
    b.until(&c, 10, "disconnect after trailing bytes", |st| {
        st.closed.is_some()
    })
    .await;
    let ev = c.events_since(m);
    assert_eq!(
        disconnects(&ev),
        [format!(
            "disconnect.genericReason[Internal Exception: io.netty.handler.codec.DecoderException: \
             java.io.IOException: Packet play/serverbound/minecraft:change_game_mode \
             (ServerboundChangeGameModePacket) was larger than I expected, found 1 bytes extra \
             whilst reading packet serverbound/minecraft:change_game_mode]"
        )],
        "trailing-bytes disconnect reasons:\n{}",
        fmt_events(&ev)
    );
    assert!(c.st().closed.is_some(), "connection must close");
}

/// VANILLA: `changeGameModeForPlayer:78` broadcasts
///   `ClientboundPlayerInfoUpdatePacket(UPDATE_GAME_MODE, player)` via
///   `PlayerList.broadcastAll:513-522` to EVERY listed player including the
///   actor; the GameEvent (`ServerPlayer.java:1951`) and both abilities
///   packets (`:1936`, `:1962`) go to the actor's connection only.
/// PATH: op A sends SB 0x05 (mode 1); watcher B is a plain joiner.
/// EXPECT: A sees [A(13), I(1), G(1), A(13)] + self feedback; B sees exactly
///   [I(1)] — no abilities, no GameEvent.
/// WHY: recipients differ per packet by construction site (connection.send
///   vs broadcastAll).
/// DETECTS: leaking the GameEvent/abilities to other players, skipping the
///   actor in the broadcast, or a full re-add (0xFF) instead of
///   UPDATE_GAME_MODE.
/// LIMITS: B must already be in the player list when the change runs (both
///   joined and frozen first).
async fn scenario_sb_gamemode_packet_watcher_receives_info_update_only(b: &Backend) {
    let a = op_join(b, "GmWatch").await;
    let w = b.join("WatchB").await;
    b.freeze().await;
    let au = {
        let st = a.st();
        st.uuid
    };
    let wm = w.mark();
    let m = a.mark();
    a.send(sb_change_game_mode(1));
    b.quiet().await;
    b.tick(3).await;
    let ev_a = a.events_since(m);
    let ev_w = w.events_since(wm);
    assert_eq!(
        mode_trace(&ev_a, au),
        vec![('A', 13), ('I', 1), ('G', 1), ('A', 13)],
        "actor's packets:\n{}",
        fmt_events(&ev_a)
    );
    assert_eq!(
        args(&feedback(&ev_a, "commands.gamemode.success.self")),
        vec!["gameMode.creative".to_string()],
        "actor feedback:\n{}",
        fmt_events(&ev_a)
    );
    assert_eq!(
        mode_trace(&ev_w, au),
        vec![('I', 1)],
        "watcher sees only the info update:\n{}",
        fmt_events(&ev_w)
    );
    assert!(
        !ev_w.iter().any(|e| matches!(e.pkt, Cb::GameEvent { .. })),
        "watcher must not receive the GameEvent:\n{}",
        fmt_events(&ev_w)
    );
    a.assert_healthy();
    w.assert_healthy();
}

gm_scenario!(
    sb_gamemode_packet_switches_all_four_modes,
    scenario_sb_gamemode_packet_switches_all_four_modes
);
gm_scenario!(
    sb_gamemode_packet_unchanged_mode_sends_nothing,
    scenario_sb_gamemode_packet_unchanged_mode_sends_nothing
);
gm_scenario!(
    sb_gamemode_packet_out_of_range_ids_map_to_survival,
    scenario_sb_gamemode_packet_out_of_range_ids_map_to_survival
);
gm_scenario!(
    sb_gamemode_packet_varint_above_i32_wraps_to_survival,
    scenario_sb_gamemode_packet_varint_above_i32_wraps_to_survival
);
gm_scenario!(
    sb_gamemode_packet_truncated_disconnects_with_decode_failure,
    scenario_sb_gamemode_packet_truncated_disconnects_with_decode_failure
);
gm_scenario!(
    sb_gamemode_packet_trailing_bytes_disconnect_with_packet_decoder_reason,
    scenario_sb_gamemode_packet_trailing_bytes_disconnect_with_packet_decoder_reason
);
gm_scenario!(
    sb_gamemode_packet_watcher_receives_info_update_only,
    scenario_sb_gamemode_packet_watcher_receives_info_update_only
);
