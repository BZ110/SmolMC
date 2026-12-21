//! `ServerboundPlayerAbilitiesPacket` raw-path parity slice (queue item
//! `SB abilities/bundle-selected`, `.agent-state/SCOUT_PROTOCOL_PACKETS.md`
//! serverbound-partial row `player_abilities`). **Awaiting validation** —
//! authored from `unz/` only (MC 26.3, protocol 777).
//!
//! SCOPING DECISION: the queue item pairs two surfaces; `bundle_item_selected`
//! is OUT OF SCOPE (owned by another author per the task brief) and is not
//! touched here. The remaining surface is `ServerboundPlayerAbilitiesPacket`
//! (SB id 0x28), the scout's "flight-ability parity slice".
//!
//! Source map (re-verified line-by-line while authoring):
//!
//! - SB wire: `network/protocol/game/ServerboundPlayerAbilitiesPacket.java`:
//!   `FLAG_FLYING = 2` (`:12`); read ctor `:19-23`: `byte bitfield =
//!   input.readByte(); this.isFlying = (bitfield & 2) != 0;` — ONLY bit 1 is
//!   read; bits 0 and 2..7 are IGNORED with no validation. Registered
//!   `GamePacketTypes.java:169` `createServerbound("player_abilities")`,
//!   wired `GameProtocols.java:63` `SERVERBOUND_TEMPLATE` chain (id 0x28 per
//!   datagen `generated/ids.rs` `play_sb::PLAYER_ABILITIES = 0x28`; manual
//!   chain count cross-checked against the integrated slices:
//!   change_game_mode 0x05, edit_book 0x18, sign_update 0x3e all match).
//! - Handler: `server/network/ServerGamePacketListenerImpl.java:2401-2405`
//!   `handlePlayerAbilities`: exactly two statements —
//!   `PacketUtils.ensureRunningOnSameThread(...)` then
//!   `this.player.getAbilities().flying = packet.isFlying() &&
//!   this.player.getAbilities().mayfly;`. NO permission check, NO reply
//!   packet, NO `resetLastActionTime` (contrast `updateSignText:2383`).
//! - `mayfly` is set ONLY by game-mode transitions:
//!   `world/level/GameType.java:66-84` `updatePlayerAbilities`: CREATIVE
//!   `mayfly = true` (`:69`, `flying` untouched), SPECTATOR `mayfly = true`
//!   + `flying = true` (`:73-76`), all other modes `mayfly = false` +
//!   `flying = false` (`:78-81`). `world/entity/player/Abilities.java:16-22`
//!   public fields, defaults false.
//! - State consumers of `abilities.flying` (why there is NO cheap wire
//!   observable — see UNCOVERED below): `Player.java:452-454` (aiStep
//!   resets fall distance while flying — but `Player.causeFallDamage:1411-1413`
//!   gates ALL player fall damage on `mayfly`, not `flying`, so the fall route
//!   cannot observe `flying`); `Player.java:1957-1960` (flying speed 0.05 —
//!   movement-physics territory, `world/movement`); `ServerExplosion.java:219`
//!   /`SimpleExplosionDamageCalculator.java:47` (explosion — heavy TNT setup,
//!   blocks area); `ServerPlayer.java:869` (shoulder removal — parrot setup,
//!   entities area); `Player.java:311-322` (bubble columns), `:1388`
//!   (canGlide/elytra), `:1647` (swimming), `:2006` (onClimbable), `:1830`
//!   (block speed factor) — all heavy or client-adjacent; `Player.java:373`
//!   pose is client-side only (no client package in `unz/`).
//! - Fly-kick (used here ONLY as a bounded liveness probe, its own contract
//!   belongs to `lifecycle_play_entry`): `ServerGamePacketListenerImpl.java`
//!   `tickPlayer:336-345` (`++aboveGroundTickCount > getMaximumFlyingTicks`
//!   → `disconnect(multiplayer.disconnect.flying)`), `:373-384`
//!   (`getMaximumFlyingTicks`: gravity 0.08 → `ceil(80 * max(0.08/0.08, 1))`
//!   = 80), `:1348` (`clientIsFloating` requires `!mayfly` — creative is
//!   exempt, so the probe is survival-only). HARNESS FINDING (stock-witnessed,
//!   run `test-r5wd5quz`): the kick count is NOT the game-time clock —
//!   `tickChildren` calls `tickConnection` UNGATED (`MinecraftServer.java`
//!   `:1234`, `:1274-1276`) while only the WORLD tick is freeze-gated
//!   (`ServerLevel.tick` `runsNormally()` `:340`), so on a frozen stock server
//!   `aboveGroundTickCount` advances in REAL time (~81 × 50 ms ≈ 4 s) and the
//!   kick lands at hover-loop t≈16-18 game-time steps. The probe therefore
//!   asserts the kick REASON, never a game-time tick index.
//! - Fault path (truncated frame): `network/codec/IdDispatchCodec.java:26-43`
//!   wraps any body-decode exception in
//!   `DecoderException("Failed to decode packet '" + entry.type + "'")`;
//!   `network/protocol/PacketType.java:7-10` `toString` =
//!   `flow.id() + "/" + id` = `serverbound/minecraft:player_abilities`;
//!   `network/Connection.java:110-153` `exceptionCaught`: first fault with
//!   `getSending() == CLIENTBOUND` → `ClientboundDisconnectPacket` with
//!   `disconnect.genericReason("Internal Exception: " + cause)` then close.
//!   The body codec is a bare `readByte` (`ServerboundPlayerAbilitiesPacket.java`
//!   `:20`), so a frame with no body byte is a decode fault BEFORE the handler
//!   (same mechanism the integrated `packet_gamemode` truncated row proves on
//!   stock for 0x05; only the packet name in the message differs).
//!
//! SmolMC classification BEFORE running (read-only source inspection):
//!
//! - DISCREPANCY (expected RED): `protocol-777/src/play.rs:152-158` decodes
//!   0x28 as `let flags = r.byte()?; if flags & !2 != 0 { return
//!   Err(UnexpectedPacket) }` — it REJECTS bitfields with any non-FLAG_FLYING
//!   bit set, while vanilla reads the byte and ignores every other bit. Every
//!   multi-bit row of test 1 is therefore expected red on SmolMC
//!   (`UnexpectedPacket` → `sessions/src/lib.rs` malformed path → bare close,
//!   no Disconnect packet).
//! - MISSING (expected RED): truncated frame → SmolMC `r.byte()` →
//!   `ProtocolError::Truncated` → `malformed()` io::Error → bare EOF close
//!   with NO Disconnect packet, while vanilla sends the `genericReason`
//!   Disconnect first (PLY-01/CFG-03 class).
//! - Note (not asserted here): `sessions/src/lib.rs:4011-4036` `Event::Flying`
//!   — arena + non-{1,3} mode sends a correction abilities packet and forces
//!   `flying = false` (vanilla is silent); the non-arena branch sets
//!   `player.flying = flying` with no mayfly gate. The survival-gate outcome
//!   is already covered by `world/movement.rs` (see DEDUP).
//!
//! DEDUP (recorded overlaps, not duplicated here):
//! - `world/movement.rs::survival_player_cannot_enable_flying_via_player_abilities_packet`
//!   — survival `mayfly` gate via single-bit 0x02 + fly-kick continuation.
//!   Test 1's survival rows add the multi-bit DECODE contract (bit 0/2..7
//!   present must not fault); the gate outcome itself is not re-asserted as
//!   novel.
//! - `world/edge_social_gamemode.rs::creative_flight_transitions` — creative
//!   0x02 silence ("handlePlayerAbilities sends no reply") and flying-state
//!   carry across game-mode changes (`GameType.updatePlayerAbilities` +
//!   `changeGameModeForPlayer:73-76`). Test 1's creative rows extend silence
//!   to multi-bit bitfields only.
//! - `protocol/join::join_abilities_are_survival_defaults`,
//!   `combat/edge_death2_respawn.rs`, `world/edge_dims_*` — CLIENTBOUND
//!   abilities packets (opposite direction).
//! - `protocol/packet_gamemode` GMD-01/GMD-02 — shared `IdDispatchCodec`
//!   body-fault and `PacketDecoder` extra-bytes branches for 0x05. The
//!   truncated row here is the packet-specific arity contract (bare readByte
//!   requires ≥1 body byte); trailing bytes on 0x28 are NOT re-asserted
//!   (same shared branch, GMD-02 owns it).
//!
//! UNCOVERED branches (declared, not asserted):
//! - The STATE effect `flying = isFlying && mayfly` beyond acceptance: no
//!   cheap wire observable exists (fall damage is `mayfly`-gated,
//!   `Player.causeFallDamage:1411-1413`; physics/explosion/shoulder/bubble/
//!   elytra routes are heavy cross-area setups; pose is client-side). The
//!   creative-silence + state-carry contract is covered by
//!   `edge_social_gamemode`; the survival gate by `world/movement`.
//! - Spectator flight-down (0x00 in spectator clears `flying = true` set by
//!   `GameType.java:76`): no cheap observable (spectator is fly-kick exempt,
//!   `:1348`).
//! - Trailing bytes on 0x28 (shared `PacketDecoder` branch — GMD-02).
//! - Idle/keepalive interaction: the handler touches neither
//!   (`playerIdleTimeout` default 0 = off, lifecycle memo).
//! - `resetLastActionTime` absence: not observable with the default idle
//!   timeout.
//!
//! Status: every test is NEWLY AUTHORED and AWAITING INDEPENDENT VALIDATION.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// Paired `smolmc` (normal suite) and `stock` (`#[ignore]`, live vanilla 26.3)
/// tests from one shared scenario body, mirroring `protocol/packet_gamemode.rs`.
macro_rules! sbab_scenario {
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

/// Play Disconnect reasons in `events` (plain text), as in `packet_gamemode`.
fn disconnects(ev: &[Event]) -> Vec<String> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Disconnect { reason } => Some(reason.plain()),
            _ => None,
        })
        .collect()
}

/// Game-mode change through the server itself (setup gate, mirrors
/// `world/edge_social_support::set_mode`): stock console `gamemode <mode> <name>`
/// (`GameModeCommand` with the OWNER console source), SmolMC
/// `Server::fixture_game_mode` (`Service::set_game_mode`). Both reach
/// `ServerPlayer.setGameMode` → `GameType.updatePlayerAbilities`.
async fn set_mode(b: &Backend, c: &Client, name: &str, mode: u8) {
    match b {
        Backend::SmolMc(s) => {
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

/// One matrix row: join, set mode, freeze, send the raw SB frame
/// `[0x28, bitfield]`, then verify the acceptance contract.
///
/// Survival rows (mode 0) continue with the bounded hover fly-kick probe
/// (`world/movement.rs` pattern, ≤85 loop steps; the kick REASON is asserted,
/// never a game-time tick index — see the module doc's HARNESS FINDING): the
/// kick is positive evidence that the connection survived the frame and the
/// server still processes and enforces movement — the frame itself is
/// wire-silent in vanilla.
/// Creative rows (mode 1) assert the silence window: no Disconnect, no
/// `PlayerAbilities` echo, healthy connection (the contract shape accepted in
/// `edge_social_gamemode::creative_flight_transitions`).
async fn run_row(b: &Backend, label: &str, mode: u8, bitfield: u8) {
    let name = format!("SbAb{label}");
    let c = b.join(&name).await;
    if mode != 0 {
        // Survival is the join default on both backends (`GameType.DEFAULT_MODE`
        // / `Spec::survival()`), and a no-change `gamemode survival` prints no
        // console success line (`GameModeCommand.setGameMode` logs only on a
        // real change), so only non-survival rows set the mode — BEFORE the
        // freeze: console-driven state changes were observed NOT to complete
        // while the scenario is frozen, so the mode must already be set when
        // the scenario starts (no assertion depends on the console mechanism).
        set_mode(b, &c, &name, mode).await;
    }
    b.freeze().await;
    let m = c.mark();
    c.send(vec![vanilla::play_sb::PLAYER_ABILITIES as u8, bitfield]);

    if mode == 0 {
        // Gate: vanilla accepts ANY bitfield byte (only bit 1 is read), so the
        // frame must neither fault nor close the connection. A SmolMC decode
        // rejection closes bare (no Disconnect packet) — caught here with the
        // exact expectation instead of surfacing later as a "premature kick".
        b.tick(1).await;
        let pre = c.events_since(m);
        let reasons = disconnects(&pre);
        let closed = c.st().closed.is_some();
        assert!(
            reasons.is_empty() && !closed,
            "vanilla reads only FLAG_FLYING (bit 1) and ignores every other \
             bit: frame [0x28, 0x{bitfield:02x}] in survival must neither \
             fault nor close the connection; got disconnects {reasons:?}, \
             closed={closed}:\n{}",
            fmt_events(&pre)
        );
        // Liveness: hover 3 blocks above ground; the fly-kick must still fire
        // as `multiplayer.disconnect.flying`, proving the server kept
        // processing this connection (the frame itself is wire-silent).
        let base_y = c.position()[1];
        c.send_all(vec![
            out::move_pos([0.5, base_y + 3.0, 0.5], false),
            out::client_tick_end(),
        ]);
        b.tick(1).await;
        for t in 1..=85u64 {
            let closed = c.st().closed.is_some();
            if closed {
                let ev = c.events_since(m);
                let reasons = disconnects(&ev);
                // The close must be the single liveness fly-kick — not a
                // decode fault or any other disconnect. The kick count is NOT
                // the game-time loop index: `tickConnection` runs UNGATED from
                // `tickChildren` (`MinecraftServer.java:1234`, `:1274-1276`)
                // while only the WORLD tick is freeze-gated (`ServerLevel.tick`
                // `runsNormally()` `:340`), so on a frozen stock server
                // `aboveGroundTickCount` advances in REAL time (~81 × 50 ms
                // ≈ 4 s; observed kicks at loop t≈16-18). Hence: assert the
                // kick REASON, never a game-time tick index.
                assert!(
                    reasons.len() == 1 && reasons[0].contains("multiplayer.disconnect.flying"),
                    "row {label}: connection closed at loop t={t} by something \
                     other than the single liveness fly-kick; disconnects \
                     {reasons:?}:\n{}",
                    fmt_events(&ev)
                );
                break;
            }
            c.send_all(vec![
                out::move_pos([0.5, base_y + 3.0, 0.5], false),
                out::client_tick_end(),
            ]);
            b.tick(1).await;
        }
        let ev = c.events_since(m);
        let reasons = disconnects(&ev);
        assert_eq!(
            reasons.len(),
            1,
            "row {label}: exactly one Disconnect (the fly-kick) expected, \
             got {reasons:?}:\n{}",
            fmt_events(&ev)
        );
        assert!(
            reasons[0].contains("multiplayer.disconnect.flying"),
            "row {label}: liveness kick must be multiplayer.disconnect.flying, \
             got {}:\n{}",
            reasons[0],
            fmt_events(&ev)
        );
    } else {
        b.quiet().await;
        b.tick(1).await;
        let ev = c.events_since(m);
        let reasons = disconnects(&ev);
        let closed = c.st().closed.is_some();
        assert!(
            reasons.is_empty() && !closed,
            "row {label}: frame [0x28, 0x{bitfield:02x}] in creative must NOT \
             fault or close the connection (vanilla ignores non-FLAG bits); \
             got disconnects {reasons:?}, closed={closed}:\n{}",
            fmt_events(&ev)
        );
        let echoes: Vec<_> = ev
            .iter()
            .filter(|e| matches!(e.pkt, Cb::PlayerAbilities { .. }))
            .collect();
        assert!(
            echoes.is_empty(),
            "row {label}: handlePlayerAbilities sends no reply (two-statement \
             handler body):\n{}",
            fmt_events(&ev)
        );
        c.assert_healthy();
    }
}

/// VANILLA: `ServerboundPlayerAbilitiesPacket.java:19-23` reads ONE byte and
///   takes `isFlying = (bitfield & 2) != 0` (`FLAG_FLYING = 2`, `:12`); bits
///   0 and 2..7 are ignored without validation. Handler
///   `ServerGamePacketListenerImpl.java:2402-2405`:
///   `flying = isFlying && mayfly` — no permission check, no reply packet.
///   `mayfly` is true only for CREATIVE/SPECTATOR (`GameType.java:69,73`).
/// PATH: raw SB frame [0x28, bitfield] → IdDispatchCodec → handler (silent).
/// EXPECT: every row is accepted without fault. Survival rows: no Disconnect
///   from the frame, then the hover fly-kick (`multiplayer.disconnect.flying`,
///   >80 ticks) still fires (liveness). Creative rows: no Disconnect, no
///   `PlayerAbilities` echo, healthy connection.
/// WHY: the read ctor masks with 2 only — a client may send any byte pattern
///   (a real 26.3 client packs invulnerable/canFly/instabuild bits too); the
///   server must not fault on them. The fly-kick threshold is 80 at default
///   0.08 gravity (`getMaximumFlyingTicks:374-384`).
/// DETECTS: rejecting multi-bit bitfields (SmolMC `play.rs:152-158`
///   `flags & !2` — expected RED on all multi-bit rows), misreading bit 0/2
///   as flying, replying to the packet, faulting on valid frames.
/// LIMITS: the `flying` STATE itself has no wire observable here (fall damage
///   is mayfly-gated, `Player.causeFallDamage:1411-1413`; see module doc
///   UNCOVERED) — the creative rows assert the accepted silence contract, not
///   the state; creative is fly-kick-exempt (`:1348` requires `!mayfly`), so
///   the liveness probe is survival-only; the survival gate outcome is
///   additionally covered by `world/movement.rs` (dedup recorded).
async fn scenario_bitfield_rows(b: &Backend) {
    // survival rows: acceptance + kick liveness (mayfly=false keeps flying
    // false in every row; the rows differ in the DECODE contract).
    run_row(b, "S00", 0, 0x00).await; // all bits clear: accepted no-op
    run_row(b, "S01", 0, 0x01).await; // bit 0 set, no bit 1: accepted
    run_row(b, "S03", 0, 0x03).await; // bits 0+1: accepted, gate keeps false
    run_row(b, "SFF", 0, 0xff).await; // all bits: accepted
    // creative rows: acceptance + silence (mayfly=true; flying true iff bit 1,
    // state itself unobservable — LIMITS).
    run_row(b, "C00", 1, 0x00).await; // flying=false
    run_row(b, "C01", 1, 0x01).await; // bit 0 alone must NOT enable flight
    run_row(b, "C02", 1, 0x02).await; // control: FLAG_FLYING alone
    run_row(b, "C03", 1, 0x03).await; // multi-bit with bit 1
    run_row(b, "C04", 1, 0x04).await; // canFly bit alone must NOT enable flight
    run_row(b, "CFF", 1, 0xff).await; // all bits with bit 1
}

sbab_scenario!(
    sb_abilities_bitfield_other_bits_are_ignored,
    scenario_bitfield_rows
);

/// VANILLA: `IdDispatchCodec.java:26-43` wraps the body-decode exception
///   (bare `readByte` on an empty buffer,
///   `ServerboundPlayerAbilitiesPacket.java:20`) in
///   `DecoderException("Failed to decode packet 'serverbound/minecraft:player_abilities'")`;
///   `Connection.java:110-153` first fault with sending == CLIENTBOUND sends
///   `ClientboundDisconnectPacket(disconnect.genericReason)` with
///   "Internal Exception: " + cause, then closes.
/// PATH: SB frame [0x28] (no body byte) → decode fault → Disconnect + close.
/// EXPECT: exactly one Disconnect
///   `disconnect.genericReason[Internal Exception: io.netty.handler.codec.DecoderException: \
///   Failed to decode packet 'serverbound/minecraft:player_abilities']` and a
///   closed connection.
/// WHY: the codec is a bare readByte; a missing body byte is a decode failure
///   before `handlePlayerAbilities` runs (no state change, no other kick
///   reason). Same mechanism/message shape the integrated `packet_gamemode`
///   truncated row proves on stock for 0x05 — only the packet name differs.
/// DETECTS: accepting the truncated packet, a different disconnect reason, or
///   a bare close without the Disconnect packet (SmolMC `malformed()` io::Error
///   path — expected RED, PLY-01/CFG-03 class).
/// LIMITS: the fault precedes the handler, so game mode and permissions are
///   irrelevant; the netty wrapping step is library behaviour cited from the
///   26.3 library set (as in `packet_gamemode`).
async fn scenario_truncated_frame(b: &Backend) {
    let c = b.join("SbAbTrunc").await;
    b.freeze().await;
    let m = c.mark();
    c.send(vec![vanilla::play_sb::PLAYER_ABILITIES as u8]);
    b.until(
        &c,
        10,
        "disconnect after truncated player_abilities",
        |st| st.closed.is_some(),
    )
    .await;
    let ev = c.events_since(m);
    assert_eq!(
        disconnects(&ev),
        [format!(
            "disconnect.genericReason[Internal Exception: io.netty.handler.codec.DecoderException: \
             Failed to decode packet 'serverbound/minecraft:player_abilities']"
        )],
        "truncated player_abilities disconnect reasons:\n{}",
        fmt_events(&ev)
    );
    assert!(c.st().closed.is_some(), "connection must close");
}

sbab_scenario!(
    sb_abilities_truncated_disconnects_with_decode_failure,
    scenario_truncated_frame
);
