//! Environment commands: `/weather`, `/worldborder`, `/tick`, `/seed` and
//! `/forceload`, on the per-world state in [`crate::env`].
//!
//! VANILLA (relative to `unz/net/minecraft/server/commands/`):
//! `WeatherCommand`, `WorldBorderCommand`, `TickCommand`, `SeedCommand`,
//! `ForceLoadCommand`; `server/ServerTickRateManager.java`.
//!
//! Handlers run between world ticks, like vanilla's packet handling: they
//! first replay any environment ticks the world owes ([`WorldEnv::with`]),
//! change the state, broadcast what vanilla's listeners broadcast, and then
//! tell the world's task to reschedule its next tick (`WorldOp::EnvWake`).
use super::args::Value;
use super::ops::Target;
use super::{CommandError, Ctx, tr};
use crate::env::{self, WorldEnv, java_fixed};
use crate::replication::WorldOp;
use smolmc_protocol_777::text::{Arg, Click, Color, Component, Hover};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use tokio::time::Instant;

type R = Result<i32, CommandError>;

fn world_env(ctx: &Ctx<'_>) -> Arc<WorldEnv> {
    ctx.svc.commands.env.world(ctx.src.world.id)
}

/// Players currently in the source's world.
fn world_players(ctx: &Ctx<'_>) -> Vec<Target> {
    let world = ctx.src.world.id.0;
    ctx.svc
        .commands
        .ops
        .online()
        .into_iter()
        .filter(|t| t.cell.world.load(Relaxed) == world)
        .collect()
}

/// `PlayerList.broadcastAll(packet, dimension)` for the source's world.
fn broadcast_world(ctx: &mut Ctx<'_>, packets: &[Vec<u8>]) {
    if packets.is_empty() {
        return;
    }
    for t in world_players(ctx) {
        for p in packets {
            ctx.send_to(&t, p.clone());
        }
    }
}

/// `PlayerList.broadcastAll(packet)`.
fn broadcast_all(ctx: &mut Ctx<'_>, packet: &[u8]) {
    for t in ctx.svc.commands.ops.online() {
        ctx.send_to(&t, packet.to_vec());
    }
}

/// Lets the world's task reschedule its next environment tick.
fn wake(ctx: &Ctx<'_>, world: smolmc_world::WorldId) {
    if let Some(hub) = ctx.svc.replication.get() {
        let _ = hub.control_world(world, WorldOp::EnvWake);
    }
}

/// Wakes every world that has players (tick-rate changes).
fn wake_all(ctx: &Ctx<'_>) {
    let mut worlds: Vec<u64> = ctx
        .svc
        .commands
        .ops
        .online()
        .iter()
        .map(|t| t.cell.world.load(Relaxed))
        .collect();
    worlds.sort_unstable();
    worlds.dedup();
    for w in worlds {
        wake(ctx, smolmc_world::WorldId(w));
    }
}

fn s(v: String) -> Arg {
    v.into()
}

// ---------------------------------------------------------------------------
// WeatherCommand
// ---------------------------------------------------------------------------

/// `/weather clear|rain|thunder [duration]`.
pub fn weather(ctx: &mut Ctx<'_>) -> R {
    let duration = ctx.int("duration");
    let (key, kind) = if ctx.literal("clear") {
        ("commands.weather.set.clear", 0)
    } else if ctx.literal("rain") {
        ("commands.weather.set.rain", 1)
    } else {
        ("commands.weather.set.thunder", 2)
    };
    let env = world_env(ctx);
    let mut out = Vec::new();
    env.with(Instant::now(), &mut out, |st| {
        // `WeatherCommand.getDuration`: no duration samples the default.
        let mut pick =
            |range: (i32, i32)| duration.unwrap_or_else(|| st.rng.between(range.0, range.1));
        match kind {
            0 => {
                let d = pick(env::RAIN_DELAY);
                st.weather.set(d, 0, false, false);
            }
            1 => {
                let d = pick(env::RAIN_DURATION);
                st.weather.set(0, d, true, false);
            }
            _ => {
                let d = pick(env::THUNDER_DURATION);
                st.weather.set(0, d, true, true);
            }
        }
    });
    broadcast_world(ctx, &out);
    wake(ctx, ctx.src.world.id);
    ctx.success(tr(key, vec![]), true);
    Ok(duration.unwrap_or(-1))
}

// ---------------------------------------------------------------------------
// WorldBorderCommand
// ---------------------------------------------------------------------------

fn number(ctx: &Ctx<'_>, name: &str) -> Option<f64> {
    match ctx.arg(name)? {
        Value::Double(v) => Some(*v),
        Value::Float(v) => Some(f64::from(*v)),
        Value::Int(v) | Value::Time(v) => Some(f64::from(*v)),
        _ => None,
    }
}

/// `WorldBorderCommand.formatTicksToSeconds`.
fn seconds(ticks: i64) -> String {
    java_fixed(ticks as f64 / 20.0, 2)
}

/// What a border change sends and replies.
enum Change {
    Packets(Vec<Vec<u8>>, Component, i32),
    Fail(CommandError),
}

pub fn worldborder(ctx: &mut Ctx<'_>) -> R {
    let env = world_env(ctx);
    let mut out = Vec::new();
    let now = Instant::now();
    if ctx.literal("get") {
        let size = env.with(now, &mut out, |st| st.border.size());
        broadcast_world(ctx, &out);
        ctx.success(
            tr("commands.worldborder.get", vec![s(java_fixed(size, 0))]),
            false,
        );
        return Ok((size + 0.5).floor() as i32);
    }
    let change = if ctx.literal("set") || ctx.literal("add") {
        let add = ctx.literal("add");
        let distance = number(ctx, "distance").unwrap_or(0.0);
        let time = ctx.int("time").map(i64::from);
        env.with(now, &mut out, |st| {
            let b = &mut st.border;
            let current = b.size();
            let (distance, ticks) = if add {
                (current + distance, time.map_or(0, |t| b.lerp_time() + t))
            } else {
                (distance, time.unwrap_or(0))
            };
            // `WorldBorderCommand.setSize`.
            if current == distance {
                return Change::Fail(CommandError::new(
                    "commands.worldborder.set.failed.nochange",
                ));
            }
            if distance < 1.0 {
                return Change::Fail(CommandError::new("commands.worldborder.set.failed.small"));
            }
            if distance > env::MAX_SIZE {
                return Change::Fail(CommandError::with_args(
                    "commands.worldborder.set.failed.big",
                    vec![Arg::Double(env::MAX_SIZE)],
                ));
            }
            let formatted = java_fixed(distance, 1);
            let result = (distance - current) as i32;
            if ticks > 0 {
                b.lerp(current, distance, ticks);
                let key = if distance > current {
                    "commands.worldborder.set.grow"
                } else {
                    "commands.worldborder.set.shrink"
                };
                Change::Packets(
                    vec![b.lerp_packet()],
                    tr(key, vec![s(formatted), s(seconds(ticks))]),
                    result,
                )
            } else {
                b.set_size(distance);
                Change::Packets(
                    vec![b.size_packet()],
                    tr("commands.worldborder.set.immediate", vec![s(formatted)]),
                    result,
                )
            }
        })
    } else if ctx.literal("center") {
        // `Vec2Argument.getVec2`: float coordinates.
        let pos = ctx.position("pos").unwrap_or([0.0; 3]);
        let (x, z) = (pos[0] as f32, pos[2] as f32);
        env.with(now, &mut out, |st| {
            let b = &mut st.border;
            if b.center_x == f64::from(x) && b.center_z == f64::from(z) {
                Change::Fail(CommandError::new("commands.worldborder.center.failed"))
            } else if f64::from(x.abs()) <= env::MAX_CENTER && f64::from(z.abs()) <= env::MAX_CENTER
            {
                b.center_x = f64::from(x);
                b.center_z = f64::from(z);
                Change::Packets(
                    vec![b.center_packet()],
                    tr(
                        "commands.worldborder.center.success",
                        vec![
                            s(java_fixed(f64::from(x), 2)),
                            s(java_fixed(f64::from(z), 2)),
                        ],
                    ),
                    0,
                )
            } else {
                Change::Fail(CommandError::with_args(
                    "commands.worldborder.set.failed.far",
                    vec![Arg::Double(env::MAX_CENTER)],
                ))
            }
        })
    } else if ctx.literal("damage") {
        let amount = ctx.literal("amount");
        let name = if amount { "damagePerBlock" } else { "distance" };
        let v = match ctx.arg(name) {
            Some(Value::Float(v)) => *v,
            _ => 0.0,
        };
        env.with(now, &mut out, |st| {
            let b = &mut st.border;
            let stored = if amount {
                &mut b.damage_per_block
            } else {
                &mut b.safe_zone
            };
            if *stored == f64::from(v) {
                Change::Fail(CommandError::new(if amount {
                    "commands.worldborder.damage.amount.failed"
                } else {
                    "commands.worldborder.damage.buffer.failed"
                }))
            } else {
                *stored = f64::from(v);
                let key = if amount {
                    "commands.worldborder.damage.amount.success"
                } else {
                    "commands.worldborder.damage.buffer.success"
                };
                // No packet: the `PlayerList` listener ignores both.
                Change::Packets(
                    Vec::new(),
                    tr(key, vec![s(java_fixed(f64::from(v), 2))]),
                    v as i32,
                )
            }
        })
    } else if ctx.literal("warning") {
        let distance = ctx.literal("distance");
        let v = if distance {
            ctx.int("distance").unwrap_or(0)
        } else {
            ctx.int("time").unwrap_or(0)
        };
        env.with(now, &mut out, |st| {
            let b = &mut st.border;
            if distance {
                if b.warning_blocks == v {
                    return Change::Fail(CommandError::new(
                        "commands.worldborder.warning.distance.failed",
                    ));
                }
                b.warning_blocks = v;
                Change::Packets(
                    vec![b.warning_distance_packet()],
                    tr(
                        "commands.worldborder.warning.distance.success",
                        vec![v.into()],
                    ),
                    v,
                )
            } else {
                if b.warning_time == v {
                    return Change::Fail(CommandError::new(
                        "commands.worldborder.warning.time.failed",
                    ));
                }
                b.warning_time = v;
                Change::Packets(
                    vec![b.warning_delay_packet()],
                    tr(
                        "commands.worldborder.warning.time.success",
                        vec![s(seconds(i64::from(v)))],
                    ),
                    v,
                )
            }
        })
    } else {
        return super::handlers::unsupported(ctx);
    };
    broadcast_world(ctx, &out);
    match change {
        Change::Fail(e) => Err(e),
        Change::Packets(packets, message, result) => {
            broadcast_world(ctx, &packets);
            wake(ctx, ctx.src.world.id);
            ctx.success(message, true);
            Ok(result)
        }
    }
}

// ---------------------------------------------------------------------------
// TickCommand
// ---------------------------------------------------------------------------

/// `TickCommand.nanosToMilisString`.
fn millis(nanos: u64) -> String {
    java_fixed(f64::from(nanos as f32 / 1_000_000.0), 1)
}

pub fn tick(ctx: &mut Ctx<'_>) -> R {
    let manager = Arc::clone(&ctx.svc.commands.env.tick);
    let now = Instant::now();
    if ctx.literal("query") {
        let busy = millis(manager.average());
        let rate = java_fixed(f64::from(manager.rate()), 1);
        if manager.sprint().is_some() {
            ctx.success(tr("commands.tick.status.sprinting", vec![]), false);
            ctx.success(
                tr(
                    "commands.tick.query.rate.sprinting",
                    vec![s(rate.clone()), s(busy)],
                ),
                false,
            );
        } else {
            let key = if manager.frozen() {
                "commands.tick.status.frozen"
            } else if manager.nanos_per_tick() < manager.average() {
                "commands.tick.status.lagging"
            } else {
                "commands.tick.status.running"
            };
            ctx.success(tr(key, vec![]), false);
            ctx.success(
                tr(
                    "commands.tick.query.rate.running",
                    vec![
                        s(rate.clone()),
                        s(busy),
                        s(millis(manager.nanos_per_tick())),
                    ],
                ),
                false,
            );
        }
        let mut samples = manager.samples();
        samples.sort_unstable();
        let n = samples.len();
        let at = |q: f64| millis(samples[((n as f64) * q) as usize]);
        let (p50, p95, p99) = (millis(samples[n / 2]), at(0.95), at(0.99));
        ctx.success(
            tr(
                "commands.tick.query.percentiles",
                vec![s(p50), s(p95), s(p99), (n as i32).into()],
            ),
            false,
        );
        return Ok(manager.rate() as i32);
    }
    if ctx.literal("rate") {
        let rate = ctx.float("rate").unwrap_or(20.0);
        manager.set_rate(rate);
        broadcast_all(ctx, &manager.state_packet());
        ctx.success(
            tr(
                "commands.tick.rate.success",
                vec![s(java_fixed(f64::from(rate), 1))],
            ),
            true,
        );
        return Ok(rate as i32);
    }
    if ctx.literal("step") {
        if ctx.literal("stop") {
            if !manager.stop_stepping(now) {
                return Err(CommandError::new("commands.tick.step.stop.fail"));
            }
            broadcast_all(ctx, &env::TickManager::step_packet_for(0));
            wake_all(ctx);
            ctx.success(tr("commands.tick.step.stop.success", vec![]), true);
            return Ok(1);
        }
        let ticks = ctx.int("time").unwrap_or(1);
        if !manager.step(now, ticks) {
            return Err(CommandError::new("commands.tick.step.fail"));
        }
        broadcast_all(ctx, &env::TickManager::step_packet_for(ticks));
        wake_all(ctx);
        ctx.success(tr("commands.tick.step.success", vec![ticks.into()]), true);
        return Ok(1);
    }
    if ctx.literal("sprint") {
        if ctx.literal("stop") {
            if !finish_sprint(ctx, &manager, now) {
                return Err(CommandError::new("commands.tick.sprint.stop.fail"));
            }
            ctx.success(tr("commands.tick.sprint.stop.success", vec![]), true);
            return Ok(1);
        }
        let ticks = ctx.int("time").unwrap_or(1);
        // `requestGameToSprint`: an interrupted sprint ends silently here
        // (vanilla only resets its counters), then `setFrozen(false)`.
        let interrupted = manager.start_sprint(now, ticks.max(0) as u64).is_some();
        broadcast_all(ctx, &manager.state_packet());
        wake_all(ctx);
        if interrupted {
            ctx.success(tr("commands.tick.sprint.stop.success", vec![]), true);
        }
        ctx.success(tr("commands.tick.status.sprinting", vec![]), true);
        return Ok(1);
    }
    let freeze = ctx.literal("freeze");
    if !freeze && !ctx.literal("unfreeze") {
        return super::handlers::unsupported(ctx);
    }
    if freeze {
        if manager.sprint().is_some() {
            finish_sprint(ctx, &manager, now);
        }
        if manager.stop_stepping(now) {
            broadcast_all(ctx, &env::TickManager::step_packet_for(0));
        }
    }
    manager.set_frozen(freeze);
    broadcast_all(ctx, &manager.state_packet());
    wake_all(ctx);
    let key = if freeze {
        "commands.tick.status.frozen"
    } else {
        "commands.tick.status.running"
    };
    ctx.success(tr(key, vec![]), true);
    Ok(i32::from(freeze))
}

/// `ServerTickRateManager.finishTickSprint`: the server's own source
/// reports to every operator (`chat.type.admin` from "Server"), then the
/// previous frozen state is restored and broadcast.
fn finish_sprint(ctx: &mut Ctx<'_>, manager: &env::TickManager, now: Instant) -> bool {
    let Some((tps, mspt)) = manager.stop_sprint(now) else {
        return false;
    };
    let report = tr("commands.tick.sprint.report", vec![tps.into(), s(mspt)]);
    eprintln!("{}", report.plain());
    if ctx.rules().broadcast_console_to_ops && ctx.rules().send_command_feedback {
        let admin = Component::translatable(
            "chat.type.admin",
            vec![Component::literal("Server").into(), report.into()],
        )
        .color(Color::Gray)
        .italic();
        if let Ok(p) = smolmc_protocol_777::text::system_chat(&admin, false) {
            // The source operator gets it in order with its own reply.
            if ctx.src.uuid().is_some() && ctx.src.level > 0 {
                ctx.out.to_source.push(p.clone());
            }
            ctx.svc
                .commands
                .ops
                .send_to_ops(ctx.src.uuid(), &Arc::from(p));
        }
    }
    broadcast_all(ctx, &manager.state_packet());
    wake_all(ctx);
    true
}

// ---------------------------------------------------------------------------
// SeedCommand
// ---------------------------------------------------------------------------

/// The level seed. SmolMC's built-in generators (flat, void, islands) and
/// imported templates take no seed, so it is 0.
pub const SEED: i64 = 0;

/// `ComponentUtils.copyOnClickText`.
fn copy_on_click(text: &str) -> Component {
    tr(
        "chat.square_brackets",
        vec![
            Component::literal(text.to_owned())
                .color(Color::Green)
                .click(Click::CopyToClipboard(text.to_owned().into()))
                .hover(Hover::ShowText(Box::new(tr("chat.copy.click", vec![]))))
                .insertion(text.to_owned())
                .into(),
        ],
    )
}

pub fn seed(ctx: &mut Ctx<'_>) -> R {
    let text = SEED.to_string();
    ctx.success(
        tr("commands.seed.success", vec![copy_on_click(&text).into()]),
        false,
    );
    Ok(SEED as i32)
}

// ---------------------------------------------------------------------------
// ForceLoadCommand
// ---------------------------------------------------------------------------

fn chunk_text(x: i32, z: i32) -> Arg {
    Component::literal(format!("[{x}, {z}]")).into()
}
/// `ForceLoadCommand`'s feedback carries the command level's dimension
/// identifier (`params.dimension().identifier()`), not a constant.
fn dim(ctx: &Ctx<'_>) -> Arg {
    Component::literal(super::exec::DIMENSIONS[usize::from(ctx.src.dimension)]).into()
}

/// `ColumnPosArgument.getColumnPos` (block x, z).
fn column(ctx: &Ctx<'_>, name: &str) -> Option<(i32, i32)> {
    let p = ctx.position(name)?;
    Some((p[0].floor() as i32, p[2].floor() as i32))
}

pub fn forceload(ctx: &mut Ctx<'_>) -> R {
    let env = world_env(ctx);
    let now = Instant::now();
    let mut ignored = Vec::new();
    if ctx.literal("query") {
        if let Some((x, z)) = column(ctx, "pos") {
            let (cx, cz) = (x >> 4, z >> 4);
            let forced = env.with(now, &mut ignored, |st| {
                st.forced.contains(&env::pack_chunk(cx, cz))
            });
            if !forced {
                return Err(CommandError::with_args(
                    "commands.forceload.query.failure",
                    vec![chunk_text(cx, cz), dim(ctx)],
                ));
            }
            ctx.success(
                tr(
                    "commands.forceload.query.success",
                    vec![chunk_text(cx, cz), dim(ctx)],
                ),
                false,
            );
            return Ok(1);
        }
        let list: Vec<i64> = env.with(now, &mut ignored, |st| st.forced.iter().copied().collect());
        let n = list.len() as i32;
        if n == 0 {
            ctx.failure(tr("commands.forceload.added.none", vec![dim(ctx)]));
            return Ok(0);
        }
        let joined = list
            .iter()
            .map(|&v| {
                let (x, z) = env::unpack_chunk(v);
                format!("[{x}, {z}]")
            })
            .collect::<Vec<_>>()
            .join(", ");
        let msg = if n == 1 {
            tr("commands.forceload.list.single", vec![dim(ctx), s(joined)])
        } else {
            tr(
                "commands.forceload.list.multiple",
                vec![n.into(), dim(ctx), s(joined)],
            )
        };
        ctx.success(msg, false);
        return Ok(n);
    }
    if ctx.literal("all") {
        env.with(now, &mut ignored, |st| st.forced.clear());
        ctx.success(tr("commands.forceload.removed.all", vec![dim(ctx)]), true);
        return Ok(0);
    }
    let add = ctx.literal("add");
    let from = column(ctx, "from").unwrap_or((0, 0));
    let to = column(ctx, "to").unwrap_or(from);
    let (min_x, max_x) = (from.0.min(to.0), from.0.max(to.0));
    let (min_z, max_z) = (from.1.min(to.1), from.1.max(to.1));
    if min_x < -30_000_000 || min_z < -30_000_000 || max_x >= 30_000_000 || max_z >= 30_000_000 {
        return Err(CommandError::new("argument.pos.outofworld"));
    }
    let (cx0, cz0, cx1, cz1) = (min_x >> 4, min_z >> 4, max_x >> 4, max_z >> 4);
    let count = (i64::from(cx1 - cx0) + 1) * (i64::from(cz1 - cz0) + 1);
    if count > 256 {
        return Err(CommandError::with_args(
            "commands.forceload.toobig",
            vec![256.into(), count.into()],
        ));
    }
    // `CommandResponseTracker` with NON_ZERO counting.
    let (changed, only) = env.with(now, &mut ignored, |st| {
        let mut changed = 0i32;
        let mut only = None;
        for x in cx0..=cx1 {
            for z in cz0..=cz1 {
                let key = env::pack_chunk(x, z);
                let did = if add {
                    st.forced.insert(key)
                } else {
                    st.forced.remove(&key)
                };
                if did {
                    changed += 1;
                    only = Some((x, z));
                }
            }
        }
        (changed, only)
    });
    let (fail, single, multiple) = if add {
        (
            "commands.forceload.added.failure",
            "commands.forceload.added.single",
            "commands.forceload.added.multiple",
        )
    } else {
        (
            "commands.forceload.removed.failure",
            "commands.forceload.removed.single",
            "commands.forceload.removed.multiple",
        )
    };
    let msg = match (changed, only) {
        (0, _) => return Err(CommandError::new(fail)),
        (1, Some((x, z))) => tr(single, vec![chunk_text(x, z), dim(ctx)]),
        _ => tr(
            multiple,
            vec![
                changed.into(),
                dim(ctx),
                chunk_text(cx0, cz0),
                chunk_text(cx1, cz1),
            ],
        ),
    };
    ctx.success(msg, true);
    Ok(changed)
}
