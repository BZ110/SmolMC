use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Server, Spec, fmt_events};

/// VANILLA: `server/level/ServerLevel.java` `advanceWeatherCycle` only emits
/// `ClientboundGameEventPacket` `START_RAINING` (1), `STOP_RAINING` (2),
/// `RAIN_LEVEL_CHANGE` (7), or `THUNDER_LEVEL_CHANGE` (8) when weather state
/// or rain/thunder levels change. A fresh clear world has rainLevel 0.0.
/// EXPECT: no rain-start or nonzero rain-level packets over the initial 40 ticks.
/// DETECTS: spurious weather events on clear world startup.
#[tokio::test(start_paused = true)]
async fn join_in_clear_weather_sends_no_rain_start_event() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Watcher").await;
    s.tick(40).await;
    let ev = a.events_since(0);
    let weather: Vec<_> = ev
        .iter()
        .filter(|e| {
            matches!(
                e.pkt,
                Cb::GameEvent {
                    event: 1 | 2 | 7 | 8,
                    ..
                }
            )
        })
        .collect();
    assert!(
        weather.is_empty(),
        "unexpected weather packets in clear baseline: {weather:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `server/commands/WeatherCommand.java` requires
/// `Commands.hasPermission(Commands.LEVEL_GAMEMASTERS)` (level 2).
/// PATH: `ServerGamePacketListenerImpl.handleChatCommand` → `Commands.performCommand` →
///   `Commands.finishParsing` → `command.unknown.command`.
/// EXPECT: `/weather rain` from a non-operator survival player is rejected
///   without triggering `START_RAINING` (event 1) or `RAIN_LEVEL_CHANGE` (event 7).
/// DETECTS: unprivileged `/weather` access or missing permission gate.
#[tokio::test(start_paused = true)]
async fn non_operator_weather_command_is_rejected() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("User").await;
    let mark = a.mark();
    a.send(out::chat_command("weather rain"));
    s.tick(10).await;
    let ev = a.events_since(mark);
    assert!(
        !ev.iter()
            .any(|e| matches!(e.pkt, Cb::GameEvent { event: 1 | 7, .. })),
        "non-op /weather rain triggered weather packets:\n{}",
        fmt_events(&ev)
    );
    let keys: Vec<String> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat { text, .. } => Some(text.plain()),
            _ => None,
        })
        .collect();
    assert!(
        keys.iter().any(|t| t.contains("command.unknown.command")),
        "vanilla non-op /weather expects command.unknown.command, got {keys:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `ServerLevel.advanceWeatherCycle` ramps `rainLevel` by `+0.01F`
/// per tick toward `1.0F` while raining, broadcasting
/// `ClientboundGameEventPacket(START_RAINING=1, 0)` on transition and
/// `RAIN_LEVEL_CHANGE=7` each tick `rainLevel != oRainLevel`, and
/// `FireBlock.tick` / `Entity.isInWaterOrRain` interact with exposed rain.
/// EXPECT: operator `/weather rain` replies `commands.weather.set.rain`, then
///   rain starts via GameEvent 1 (START_RAINING) and GameEvent 7
///   (RAIN_LEVEL_CHANGE) within 5 ticks (`ServerLevel.java:805-820`).
/// DETECTS: absent weather subsystem (`WeatherCommand` / weather tick cycle).
/// LIMITS: needs the operator gate (`Server::grant_operator`); `/weather` is
///   gamemaster level (`WeatherCommand.java:20`).
#[tokio::test(start_paused = true)]
async fn weather_cycle_and_command_exist_in_server_protocol() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("WeatherCheck").await;
    s.grant_operator(&a).await;
    let mark = a.mark();
    s.command_feedback(&a, "weather rain", "commands.weather.set.rain", 5)
        .await;
    s.tick(5).await;
    let ev = a.events_since(mark);
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::GameEvent { event: 1, .. }))
            && ev
                .iter()
                .any(|e| matches!(e.pkt, Cb::GameEvent { event: 7, .. })),
        "vanilla /weather rain starts rain (GameEvent START_RAINING=1 and RAIN_LEVEL_CHANGE=7):\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}
