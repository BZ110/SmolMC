//! Shared helpers for the death, respawn, combat-tracker and combat-gamerule
//! edge cases (`edge_death_*`). Awaiting independent validation.
//!
//! Nothing here computes an expected value. The helpers only trigger
//! mechanics (commands, respawn requests, client movement) and decode
//! packets the harness leaves untyped, each from the vanilla codec cited.

use super::pvp_support::op_command;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;

/// Player names created by `pvp_layers::prepare`.
pub(super) const ATTACKER: &str = "PvpAttacker";
pub(super) const DEFENDER: &str = "PvpDefender";

/// Runs a gamemaster command: console on stock, operator gate plus a real
/// chat command on SmolMC (`MISSING FUNCTIONALITY` there until an operator
/// grant exists).
pub(super) async fn admin(b: &Backend, op: &Client, cmd: &str, stock_feedback: &str, key: &str) {
    op_command(b, op, cmd, stock_feedback, key).await;
}

/// `/gamerule <rule> <value>` (`GameRuleCommand`, feedback
/// `commands.gamerule.set`). Stock console prints "Game rule <rule> is now set
/// to <value>".
pub(super) async fn gamerule(b: &Backend, op: &Client, rule: &str, value: &str) {
    admin(
        b,
        op,
        &format!("gamerule {rule} {value}"),
        &format!("is now set to {value}"),
        &format!("commands.gamerule.set[{rule},{value}]"),
    )
    .await;
}

/// `/damage <target> <amount> minecraft:<ty> [by <by>]`
/// (`server/commands/DamageCommand.java`: plain → `new DamageSource(type)`,
/// `by e` → `new DamageSource(type, e)` = causing and direct entity `e`).
/// Feedback `commands.damage.success` ("Applied %s damage to %s").
pub(super) async fn damage(
    b: &Backend,
    op: &Client,
    target: &str,
    amount: f32,
    ty: &str,
    by: Option<&str>,
) {
    let by = by.map(|e| format!(" by {e}")).unwrap_or_default();
    admin(
        b,
        op,
        &format!("damage {target} {amount} minecraft:{ty}{by}"),
        "Applied ",
        "commands.damage.success[",
    )
    .await;
}

/// Brings `c` (named `name`) to `hp` health with no combat-tracker entry and
/// no kill credit left over.
///
/// SmolMC: `fixture_vitals` (health set directly, food 17, saturation 0, so
/// `FoodData.tick` neither regenerates nor starves).
/// Stock: `/damage <name> <20-hp> minecraft:generic` (no entity: no kill
/// credit, no combat), then 120 ticks so that the next `recordDamage`
/// clears the generic entry (`CombatTracker.recheckStatus`: not in combat,
/// `tickCount - lastDamageTime > 100`). `pvp_layers::prepare` turned
/// `natural_health_regeneration` off on stock.
pub(super) async fn weaken(b: &Backend, op: &Client, c: &Client, name: &str, hp: f32) {
    match b {
        Backend::SmolMc(s) => {
            s.fixture_vitals(c, hp, 17, 0.0, 0.0).await;
            // SmolMC does not send SetHealth for a fixture-only change, so the
            // precondition is read back from the fixture state itself.
            let got = s.with_game(c, |g| g.health).await;
            assert_eq!(got, hp, "PRECONDITION weakened player (fixture state)");
        }
        Backend::Stock(_) => {
            damage(b, op, name, 20.0 - hp, "generic", None).await;
            b.tick_bulk(120).await;
            assert_health(c, hp, "PRECONDITION weakened player");
        }
    }
}

/// Sends PERFORM_RESPAWN (`ServerboundClientCommandPacket` action 0), waits
/// (bounded) for the Respawn packet, then sends ServerboundPlayerLoaded (the
/// harness only sends it once per connection) so the new player is
/// vulnerable (`ServerPlayer.isInvulnerableTo`: `!hasClientLoaded()`).
/// Returns every event received since the request.
pub(super) async fn respawn(b: &Backend, c: &Client) -> Vec<Event> {
    let m = c.mark();
    c.send(out::client_command(0));
    b.quiet().await;
    b.until(c, 20, "Respawn after PERFORM_RESPAWN", |st| {
        st.events[m..]
            .iter()
            .any(|e| e.id == vanilla::play_cb::RESPAWN)
    })
    .await;
    c.send(out::player_loaded());
    b.quiet().await;
    b.tick_bulk(2).await;
    c.events_since(m)
}

/// One client tick of movement (`ServerboundMovePlayerPacket.Pos`, then
/// `ServerboundClientTickEndPacket`, as `handleMovePlayer` accepts one
/// position per client tick), then one server tick.
pub(super) async fn step(b: &Backend, c: &Client, pos: [f64; 3], on_ground: bool) {
    c.st().position = Some(pos);
    c.send_all(vec![out::move_pos(pos, on_ground), out::client_tick_end()]);
    b.quiet().await;
    b.tick(1).await;
}

/// Client-reported fall: leave the ground at the current x/z without
/// jumping, rise to `peak` (≤ 4 blocks per packet; upward packets reset the
/// fall distance, `handlePlayerPositionChange` `movedUpwards`), optionally
/// pass through `via` at the peak (to touch a climbable block), move to
/// `land` x/z at the peak, then descend 1 block per packet and land on the
/// ground. Returns the number of server ticks the whole movement took and
/// the events since it started. The landing packet is the last one sent
/// and is handled before the tick that follows it.
pub(super) async fn fall(
    b: &Backend,
    c: &Client,
    peak: f64,
    via: Option<[f64; 3]>,
    land: [f64; 3],
) -> (u64, Vec<Event>) {
    let m = c.mark();
    let p = c.position();
    let mut ticks = 0;
    step(b, c, p, false).await;
    ticks += 1;
    let mut y = p[1];
    while y < peak {
        y = (y + 4.0).min(peak);
        step(b, c, [p[0], y, p[2]], false).await;
        ticks += 1;
    }
    if let Some(v) = via {
        step(b, c, [v[0], y, v[2]], false).await;
        ticks += 1;
    }
    if (land[0], land[2]) != (p[0], p[2]) || via.is_some() {
        step(b, c, [land[0], y, land[2]], false).await;
        ticks += 1;
    }
    while y - 1.0 > land[1] {
        y -= 1.0;
        step(b, c, [land[0], y, land[2]], false).await;
        ticks += 1;
    }
    c.st().position = Some(land);
    c.send_all(vec![out::move_pos(land, true), out::client_tick_end()]);
    b.quiet().await;
    b.tick_bulk(3).await;
    (ticks, c.events_since(m))
}

/// Number of ticks `fall` spends before the landing packet, for a fall from
/// ground `y0` to `peak` and back (no `via`, same x/z), so that a caller
/// can schedule the landing at an exact tick.
pub(super) fn fall_ticks_before_landing(y0: f64, peak: f64) -> u64 {
    let mut t = 1;
    let mut y = y0;
    while y < peak {
        y = (y + 4.0).min(peak);
        t += 1;
    }
    while y - 1.0 > y0 {
        y -= 1.0;
        t += 1;
    }
    t
}

/// Death message seen by the victim (`ClientboundPlayerCombatKillPacket`)
/// as (translation key, plain text).
pub(super) fn kill_messages(ev: &[Event]) -> Vec<(Option<String>, String)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::PlayerCombatKill { message, .. } => {
                Some((message.translate_key().map(str::to_owned), message.plain()))
            }
            _ => None,
        })
        .collect()
}

/// Death messages in system chat (overlay false) whose key starts with
/// `death.`.
pub(super) fn death_chat(ev: &[Event]) -> Vec<String> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat {
                text,
                overlay: false,
            } if text
                .translate_key()
                .is_some_and(|k| k.starts_with("death.")) =>
            {
                Some(text.plain())
            }
            _ => None,
        })
        .collect()
}

/// Combat-status packets in arrival order: ('E' enter, tick), ('K' kill,
/// tick), ('X' end with its duration, tick).
/// `ClientboundPlayerCombatEnterPacket` is a unit codec;
/// `ClientboundPlayerCombatEndPacket.write`: `writeVarInt(duration)`.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Combat {
    Enter,
    Kill,
    End(i32),
}
pub(super) fn combat_status(ev: &[Event]) -> Vec<(Combat, u64)> {
    ev.iter()
        .filter_map(|e| match e.id {
            id if id == vanilla::play_cb::PLAYER_COMBAT_ENTER => Some((Combat::Enter, e.tick)),
            id if id == vanilla::play_cb::PLAYER_COMBAT_KILL => Some((Combat::Kill, e.tick)),
            id if id == vanilla::play_cb::PLAYER_COMBAT_END => {
                let mut r = Rd::new(&e.raw);
                let d = r.varint().expect("PlayerCombatEnd duration VarInt");
                Some((Combat::End(d), e.tick))
            }
            _ => None,
        })
        .collect()
}

/// `ClientboundSetDefaultSpawnPositionPacket(LevelData.RespawnData)`:
/// `GlobalPos.STREAM_CODEC` (dimension identifier, BlockPos long), yaw
/// float, pitch float.
pub(super) fn default_spawn(raw: &[u8]) -> (String, [i32; 3], f32, f32) {
    let mut r = Rd::new(raw);
    let dim = r.identifier().unwrap();
    let pos = r.block_pos().unwrap();
    let yaw = r.f32().unwrap();
    let pitch = r.f32().unwrap();
    (dim, pos, yaw, pitch)
}
pub(super) fn last_default_spawn(ev: &[Event]) -> Option<(String, [i32; 3], f32, f32)> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::DefaultSpawn { raw } => Some(default_spawn(raw)),
        _ => None,
    })
}

/// Full `CommonPlayerSpawnInfo` (`STREAM_CODEC`): dimension type holder
/// VarInt, dimension identifier, hashed seed long, game type VarInt,
/// previous game type `OPTIONAL_VAR_INT` (0 = none, else id + 1), isDebug,
/// isFlat, optional last death location (identifier + BlockPos), portal
/// cooldown VarInt, sea level VarInt.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct SpawnInfo {
    pub dim_type: i32,
    pub dimension: String,
    pub seed: i64,
    pub game_type: i32,
    pub previous: Option<i32>,
    pub debug: bool,
    pub flat: bool,
    pub death: Option<(String, [i32; 3])>,
    pub portal_cooldown: i32,
    pub sea_level: i32,
}
pub(super) fn read_spawn_info(r: &mut Rd<'_>) -> SpawnInfo {
    SpawnInfo {
        dim_type: r.varint().unwrap(),
        dimension: r.identifier().unwrap(),
        seed: r.i64().unwrap(),
        game_type: r.varint().unwrap(),
        previous: match r.varint().unwrap() {
            0 => None,
            n => Some(n - 1),
        },
        debug: r.bool().unwrap(),
        flat: r.bool().unwrap(),
        death: if r.bool().unwrap() {
            Some((r.identifier().unwrap(), r.block_pos().unwrap()))
        } else {
            None
        },
        portal_cooldown: r.varint().unwrap(),
        sea_level: r.varint().unwrap(),
    }
}
/// `ClientboundRespawnPacket`: `CommonPlayerSpawnInfo`, then `dataToKeep`
/// byte.
pub(super) fn respawn_packet(raw: &[u8]) -> (SpawnInfo, i8) {
    let mut r = Rd::new(raw);
    let info = read_spawn_info(&mut r);
    let keep = r.i8().unwrap();
    (info, keep)
}
/// `ClientboundLoginPacket`: entity id int, hardcore bool, levels
/// (VarInt count + identifiers), max players, chunk radius, simulation
/// distance (VarInts), reduced debug, show death screen, do limited
/// crafting (bools), then `CommonPlayerSpawnInfo`.
pub(super) fn login_spawn_info(raw: &[u8]) -> SpawnInfo {
    let mut r = Rd::new(raw);
    r.i32().unwrap();
    r.bool().unwrap();
    let n = r.varint().unwrap();
    for _ in 0..n {
        r.identifier().unwrap();
    }
    r.varint().unwrap();
    r.varint().unwrap();
    r.varint().unwrap();
    r.bool().unwrap();
    r.bool().unwrap();
    r.bool().unwrap();
    read_spawn_info(&mut r)
}

/// Attacker A at `A_POS` facing +x and defender D at `B_POS` facing -x, both
/// at full health with exactly `a_items` / `d_items`.
///
/// Stock: `pvp_layers::prepare` (frozen, natural regeneration off).
/// SmolMC: the `fight_with` sequence of `combat/mod.rs` (two identical
/// position packets, `fixture_inventory`, `fixture_vitals(20, 17, 0, 0)`,
/// `CHARGE` ticks). `pvp_layers::prepare` is not used on SmolMC because
/// after its `refresh_inventory` round trip a later `fixture_vitals` is
/// never synced (no SetHealth; recorded as an open fixture question in
/// docs/vanilla-likeness/areas/combat.md), which would make every weakened
/// precondition fail before the behaviour under test.
pub(super) async fn duelists(
    b: &Backend,
    a_items: &[(usize, &str, i32)],
    d_items: &[(usize, &str, i32)],
) -> (Client, Client) {
    match b {
        Backend::Stock(_) => super::pvp_layers::prepare(b, YAW_NEG_X, a_items, d_items).await,
        Backend::SmolMc(s) => {
            let a = s.join(ATTACKER).await;
            let d = s.join(DEFENDER).await;
            s.tick(2).await;
            for _ in 0..2 {
                place(&a, A_POS, YAW_POS_X, true);
                place(&d, B_POS, YAW_NEG_X, true);
                s.tick(1).await;
            }
            s.fixture_inventory(&a, a_items).await;
            s.fixture_inventory(&d, d_items).await;
            s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
            s.fixture_vitals(&d, 20.0, 17, 0.0, 0.0).await;
            s.tick(CHARGE).await;
            let did = d.entity();
            s.until(&a, 10, "PRECONDITION: defender tracked", |st| {
                st.entities.contains_key(&did)
            })
            .await;
            assert_health(&a, 20.0, "PRECONDITION: healthy attacker");
            assert_health(&d, 20.0, "PRECONDITION: healthy defender");
            (a, d)
        }
    }
}

/// `fall` driven by the exact player-tick driver (`pvp_support`): the same
/// packets, one per player tick, landing handled before the next tick, then
/// `settle` more ticks. Must run between `begin_exact` and `end_exact`.
/// Returns the number of ticks before the landing packet.
pub(super) async fn fall_exact(b: &Backend, c: &Client, peak: f64, settle: u64) -> u64 {
    use super::pvp_support::{send_exact, ticks_exact};
    let p = c.position();
    let mut ys = vec![p[1]];
    let mut y = p[1];
    while y < peak {
        y = (y + 4.0).min(peak);
        ys.push(y);
    }
    while y - 1.0 > p[1] {
        y -= 1.0;
        ys.push(y);
    }
    for &yy in &ys {
        let q = [p[0], yy, p[2]];
        c.st().position = Some(q);
        send_exact(b, c, vec![out::move_pos(q, false), out::client_tick_end()]).await;
        ticks_exact(b, 1).await;
    }
    c.st().position = Some(p);
    send_exact(b, c, vec![out::move_pos(p, true), out::client_tick_end()]).await;
    ticks_exact(b, settle).await;
    ys.len() as u64
}
