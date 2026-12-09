//! Administrative player-list commands: `/kick`, `/ban`, `/ban-ip`,
//! `/pardon`, `/pardon-ip`, `/banlist`, `/whitelist`, `/save-all`,
//! `/save-on`, `/save-off` and `/setidletimeout`, with the state they
//! keep.
//!
//! VANILLA (paths relative to `unz/net/minecraft/server/`):
//! - `commands/KickCommand.java`: disconnect, then `commands.kick.success`
//!   [display name, reason] (default `multiplayer.disconnect.kicked`).
//! - `commands/BanPlayerCommands.java`, `PardonCommand.java`,
//!   `BanIpCommands.java`, `PardonIpCommand.java`, `BanListCommands.java`;
//!   `players/BanListEntry.java` `getReasonMessage` (literal reason or
//!   `multiplayer.disconnect.banned.reason.default`), `UserBanListEntry` /
//!   `IpBanListEntry` `getDisplayName` (literal name / address).
//! - `commands/WhitelistCommand.java`: `on`/`off`/`add`/`remove`/`list`/
//!   `reload`; `kickUnlistedPlayers` only acts with `enforce-whitelist`
//!   (default false).
//! - `commands/SaveAllCommand.java`, `SaveOnCommand.java`,
//!   `SaveOffCommand.java` (`MinecraftServer.setAutoSave` reports a change).
//! - `commands/SetPlayerIdleTimeoutCommand.java`.
//! - `players/PlayerList.java` `canPlayerLogin`: banned, IP-banned and
//!   (with the whitelist on) unlisted non-operators are refused.
//!
//! Locking: one mutex guards the lists. Only these commands and the login
//! check take it. Connections read the idle timeout and the autosave flag
//! from atomics.
use super::args::Value;
use super::chat::join_names;
use super::handlers::profiles;
use super::ops::Target;
use super::{CommandError, Ctx, tr};
use crate::social;
use smolmc_protocol_777::text::{Arg, Component};
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

type R = Result<i32, CommandError>;

struct Ban {
    uuid: [u8; 16],
    name: String,
    source: String,
    reason: Option<String>,
}

struct IpBan {
    ip: IpAddr,
    source: String,
    reason: Option<String>,
}

#[derive(Default)]
struct Lists {
    bans: Vec<Ban>,
    ip_bans: Vec<IpBan>,
    whitelist: Vec<([u8; 16], String)>,
    whitelist_on: bool,
    /// Profiles seen at login, newest last (`usercache.json` analogue,
    /// at most `USER_CACHE` entries), for offline `GameProfileArgument`
    /// names.
    known: std::collections::VecDeque<([u8; 16], String)>,
}

/// `CachedUserNameToIdResolver`'s default `MAX_ENTRIES`.
const USER_CACHE: usize = 1000;

/// Server-wide player-list administration state.
pub struct Admin {
    lists: Mutex<Lists>,
    /// `player-idle-timeout` in minutes (0 disables the kick).
    idle_minutes: AtomicI32,
    /// `enforce-whitelist`: `/whitelist on|reload|remove` disconnect online
    /// players missing from the whitelist (`kickUnlistedPlayers`).
    enforce_whitelist: AtomicBool,
    autosave: AtomicBool,
    save_requests: Arc<tokio::sync::Notify>,
}

impl Default for Admin {
    fn default() -> Self {
        Self {
            lists: Mutex::default(),
            idle_minutes: AtomicI32::new(0),
            enforce_whitelist: AtomicBool::new(false),
            autosave: AtomicBool::new(true),
            save_requests: Arc::new(tokio::sync::Notify::new()),
        }
    }
}

impl Admin {
    pub fn idle_minutes(&self) -> i32 {
        self.idle_minutes.load(Relaxed)
    }

    /// Startup values from `server.properties`: `white-list`,
    /// `enforce-whitelist` and `player-idle-timeout`.
    pub fn configure(&self, white_list: bool, enforce: bool, idle_minutes: i32) {
        self.lists.lock().unwrap().whitelist_on = white_list;
        self.enforce_whitelist.store(enforce, Relaxed);
        self.idle_minutes.store(idle_minutes, Relaxed);
    }

    /// Remembers a joining profile for later name lookups.
    pub fn remember(&self, uuid: [u8; 16], name: &str) {
        let mut l = self.lists.lock().unwrap();
        l.known.retain(|(u, _)| *u != uuid);
        if l.known.len() == USER_CACHE {
            l.known.pop_front();
        }
        l.known.push_back((uuid, name.to_owned()));
    }

    /// `PlayerList.canPlayerLogin`: the refusal reason, if any.
    pub fn login_refusal(
        &self,
        uuid: [u8; 16],
        ip: Option<IpAddr>,
        op: bool,
    ) -> Option<&'static str> {
        let l = self.lists.lock().unwrap();
        if l.bans.iter().any(|b| b.uuid == uuid) {
            return Some("multiplayer.disconnect.banned");
        }
        if !op && l.whitelist_on && !l.whitelist.iter().any(|(u, _)| *u == uuid) {
            return Some("multiplayer.disconnect.not_whitelisted");
        }
        if ip.is_some_and(|ip| l.ip_bans.iter().any(|b| b.ip == ip)) {
            return Some("multiplayer.disconnect.banned_ip.reason");
        }
        None
    }
}

impl crate::Service {
    /// False after `/save-off`: periodic checkpoints should pause.
    pub fn autosave_enabled(&self) -> bool {
        self.commands.admin.autosave.load(Relaxed)
    }
    /// Notified by `/save-all`; a checkpoint owner saves when it fires.
    pub fn save_requests(&self) -> Arc<tokio::sync::Notify> {
        Arc::clone(&self.commands.admin.save_requests)
    }
}

/// `BanListEntry.getReasonMessage`.
fn reason_message(reason: &Option<String>) -> Component {
    match reason {
        Some(r) => Component::literal(r.clone()),
        None => tr("multiplayer.disconnect.banned.reason.default", Vec::new()),
    }
}

/// The optional `reason` message argument as plain text
/// (`reason.getString()`).
fn reason_text(ctx: &Ctx<'_>) -> Option<String> {
    match ctx.arg("reason") {
        Some(Value::Message(m)) => Some(m.text.clone()),
        _ => None,
    }
}

fn disconnect(ctx: &mut Ctx<'_>, t: &Target, reason: &Component) {
    ctx.send_to(t, social::disconnect(reason));
}

/// `MinecraftServer.kickUnlistedPlayers`: with `enforce-whitelist` and the
/// whitelist on, every online player missing from the whitelist (operators
/// included) is disconnected.
fn kick_unlisted(ctx: &mut Ctx<'_>) {
    let admin = &ctx.svc.commands.admin;
    if !admin.enforce_whitelist.load(Relaxed) {
        return;
    }
    let online = ctx.svc.commands.ops.online();
    let unlisted: Vec<Target> = {
        let l = admin.lists.lock().unwrap();
        if !l.whitelist_on {
            return;
        }
        online
            .into_iter()
            .filter(|t| !l.whitelist.iter().any(|(u, _)| *u == t.uuid))
            .collect()
    };
    let reason = tr("multiplayer.disconnect.not_whitelisted", Vec::new());
    for t in &unlisted {
        disconnect(ctx, t, &reason);
    }
}

/// `KickCommand.kickPlayers`.
pub fn kick(ctx: &mut Ctx<'_>) -> R {
    let targets = ctx.players("targets")?;
    let reason = match ctx.arg("reason") {
        Some(Value::Message(m)) => Component::literal(m.text.clone()),
        _ => tr("multiplayer.disconnect.kicked", Vec::new()),
    };
    for t in &targets {
        disconnect(ctx, t, &reason);
        ctx.success(
            tr(
                "commands.kick.success",
                vec![t.display_name().into(), reason.clone().into()],
            ),
            true,
        );
    }
    Ok(targets.len() as i32)
}

/// `GameProfileArgument.getGameProfiles`, also knowing banned names.
fn profiles_or_banned(ctx: &Ctx<'_>) -> Result<Vec<([u8; 16], String)>, CommandError> {
    if let Some(Value::Profile(Err(raw))) = ctx.arg("targets") {
        let l = ctx.svc.commands.admin.lists.lock().unwrap();
        let known = l
            .bans
            .iter()
            .map(|b| (b.uuid, &b.name))
            .chain(l.whitelist.iter().map(|(u, n)| (*u, n)))
            .chain(l.known.iter().rev().map(|(u, n)| (*u, n)))
            .find(|(_, n)| n.eq_ignore_ascii_case(raw))
            .map(|(u, n)| (u, n.clone()));
        if let Some(p) = known {
            return Ok(vec![p]);
        }
    }
    profiles(ctx, "targets")
}

/// `BanPlayerCommands.banPlayers`.
pub fn ban(ctx: &mut Ctx<'_>) -> R {
    let targets = profiles_or_banned(ctx)?;
    let reason = reason_text(ctx);
    let mut count = 0;
    for (uuid, name) in targets {
        let added = {
            let mut l = ctx.svc.commands.admin.lists.lock().unwrap();
            if l.bans.iter().any(|b| b.uuid == uuid) {
                false
            } else {
                l.bans.push(Ban {
                    uuid,
                    name: name.clone(),
                    source: ctx.src.text_name().to_owned(),
                    reason: reason.clone(),
                });
                true
            }
        };
        if !added {
            continue;
        }
        count += 1;
        ctx.success(
            tr(
                "commands.ban.success",
                vec![
                    Component::literal(name.clone()).into(),
                    reason_message(&reason).into(),
                ],
            ),
            true,
        );
        if let Some(t) = ctx
            .svc
            .commands
            .ops
            .online()
            .into_iter()
            .find(|t| t.uuid == uuid)
        {
            disconnect(ctx, &t, &tr("multiplayer.disconnect.banned", Vec::new()));
        }
    }
    if count == 0 {
        return Err(CommandError::new("commands.ban.failed"));
    }
    Ok(count)
}

/// `PardonCommand.pardonPlayers`.
pub fn pardon(ctx: &mut Ctx<'_>) -> R {
    let targets = profiles_or_banned(ctx)?;
    let mut count = 0;
    for (uuid, name) in targets {
        let removed = {
            let mut l = ctx.svc.commands.admin.lists.lock().unwrap();
            let before = l.bans.len();
            l.bans.retain(|b| b.uuid != uuid);
            l.bans.len() != before
        };
        if removed {
            count += 1;
            ctx.success(
                tr(
                    "commands.pardon.success",
                    vec![Component::literal(name).into()],
                ),
                true,
            );
        }
    }
    if count == 0 {
        return Err(CommandError::new("commands.pardon.failed"));
    }
    Ok(count)
}

fn address(t: &Target) -> Option<IpAddr> {
    t.cell.address.get().copied()
}

/// `BanIpCommands.banIpOrName` / `banIp`.
pub fn ban_ip(ctx: &mut Ctx<'_>) -> R {
    let target = ctx.str("target").unwrap_or_default().to_owned();
    let ip = match target.parse::<IpAddr>() {
        Ok(ip) => ip,
        Err(_) => ctx
            .svc
            .commands
            .ops
            .online_by_name(&target)
            .and_then(|t| address(&t))
            .ok_or_else(|| CommandError::new("commands.banip.invalid"))?,
    };
    let reason = reason_text(ctx);
    {
        let mut l = ctx.svc.commands.admin.lists.lock().unwrap();
        if l.ip_bans.iter().any(|b| b.ip == ip) {
            return Err(CommandError::new("commands.banip.failed"));
        }
        l.ip_bans.push(IpBan {
            ip,
            source: ctx.src.text_name().to_owned(),
            reason: reason.clone(),
        });
    }
    let players: Vec<Target> = ctx
        .svc
        .commands
        .ops
        .online()
        .into_iter()
        .filter(|t| address(t) == Some(ip))
        .collect();
    ctx.success(
        tr(
            "commands.banip.success",
            vec![
                Arg::Str(ip.to_string().into()),
                reason_message(&reason).into(),
            ],
        ),
        true,
    );
    if !players.is_empty() {
        ctx.success(
            tr(
                "commands.banip.info",
                vec![(players.len() as i32).into(), join_names(&players).into()],
            ),
            true,
        );
    }
    let reason = tr("multiplayer.disconnect.ip_banned", Vec::new());
    for t in &players {
        disconnect(ctx, t, &reason);
    }
    Ok(players.len() as i32)
}

/// `PardonIpCommand.unban`.
pub fn pardon_ip(ctx: &mut Ctx<'_>) -> R {
    let target = ctx.str("target").unwrap_or_default().to_owned();
    let ip: IpAddr = target
        .parse()
        .map_err(|_| CommandError::new("commands.pardonip.invalid"))?;
    let removed = {
        let mut l = ctx.svc.commands.admin.lists.lock().unwrap();
        let before = l.ip_bans.len();
        l.ip_bans.retain(|b| b.ip != ip);
        l.ip_bans.len() != before
    };
    if !removed {
        return Err(CommandError::new("commands.pardonip.failed"));
    }
    ctx.success(
        tr("commands.pardonip.success", vec![Arg::Str(target.into())]),
        true,
    );
    Ok(1)
}

/// `BanListCommands.showList`.
pub fn banlist(ctx: &mut Ctx<'_>) -> R {
    let (players, ips) = (!ctx.literal("ips"), !ctx.literal("players"));
    let rows: Vec<(String, String, Component)> = {
        let l = ctx.svc.commands.admin.lists.lock().unwrap();
        let mut rows = Vec::new();
        if players {
            rows.extend(
                l.bans
                    .iter()
                    .map(|b| (b.name.clone(), b.source.clone(), reason_message(&b.reason))),
            );
        }
        if ips {
            rows.extend(l.ip_bans.iter().map(|b| {
                (
                    b.ip.to_string(),
                    b.source.clone(),
                    reason_message(&b.reason),
                )
            }));
        }
        rows
    };
    if rows.is_empty() {
        ctx.success(tr("commands.banlist.none", Vec::new()), false);
    } else {
        ctx.success(
            tr("commands.banlist.list", vec![(rows.len() as i32).into()]),
            false,
        );
        for (name, source, reason) in &rows {
            ctx.success(
                tr(
                    "commands.banlist.entry",
                    vec![
                        Component::literal(name.clone()).into(),
                        Arg::Str(source.clone().into()),
                        reason.clone().into(),
                    ],
                ),
                false,
            );
        }
    }
    Ok(rows.len() as i32)
}

/// `WhitelistCommand`.
pub fn whitelist(ctx: &mut Ctx<'_>) -> R {
    let admin = &ctx.svc.commands.admin;
    if ctx.literal("on") || ctx.literal("off") {
        let on = ctx.literal("on");
        let changed = {
            let mut l = admin.lists.lock().unwrap();
            std::mem::replace(&mut l.whitelist_on, on) != on
        };
        if !changed {
            return Err(CommandError::new(if on {
                "commands.whitelist.alreadyOn"
            } else {
                "commands.whitelist.alreadyOff"
            }));
        }
        // `DedicatedServer.setUsingWhitelist` saves `white-list`.
        ctx.svc.update_property("white-list", on.to_string());
        let key = if on {
            "commands.whitelist.enabled"
        } else {
            "commands.whitelist.disabled"
        };
        ctx.success(tr(key, Vec::new()), true);
        if on {
            kick_unlisted(ctx);
        }
        return Ok(1);
    }
    if ctx.literal("list") {
        let names: Vec<String> = admin
            .lists
            .lock()
            .unwrap()
            .whitelist
            .iter()
            .map(|(_, n)| n.clone())
            .collect();
        if names.is_empty() {
            ctx.success(tr("commands.whitelist.none", Vec::new()), false);
        } else {
            ctx.success(
                tr(
                    "commands.whitelist.list",
                    vec![(names.len() as i32).into(), names.join(", ").into()],
                ),
                false,
            );
        }
        return Ok(names.len() as i32);
    }
    if ctx.literal("reload") {
        // The whitelist lives in memory; reloading keeps it.
        ctx.success(tr("commands.whitelist.reloaded", Vec::new()), true);
        kick_unlisted(ctx);
        return Ok(1);
    }
    let add = ctx.literal("add");
    let targets = profiles_or_banned(ctx)?;
    let mut count = 0;
    for (uuid, name) in targets {
        let changed = {
            let mut l = ctx.svc.commands.admin.lists.lock().unwrap();
            let present = l.whitelist.iter().any(|(u, _)| *u == uuid);
            if add && !present {
                l.whitelist.push((uuid, name.clone()));
            } else if !add && present {
                l.whitelist.retain(|(u, _)| *u != uuid);
            }
            add != present
        };
        if changed {
            count += 1;
            let key = if add {
                "commands.whitelist.add.success"
            } else {
                "commands.whitelist.remove.success"
            };
            ctx.success(tr(key, vec![Component::literal(name).into()]), true);
        }
    }
    if count == 0 {
        return Err(CommandError::new(if add {
            "commands.whitelist.add.failed"
        } else {
            "commands.whitelist.remove.failed"
        }));
    }
    if !add {
        kick_unlisted(ctx);
    }
    Ok(count)
}

/// `SaveAllCommand.saveAll`: SmolMC queues a checkpoint for the world-save
/// owner (`--world-save`), which writes it asynchronously.
pub fn save_all(ctx: &mut Ctx<'_>) -> R {
    ctx.success(tr("commands.save.saving", Vec::new()), false);
    ctx.svc.commands.admin.save_requests.notify_one();
    ctx.success(tr("commands.save.success", Vec::new()), true);
    Ok(1)
}

/// `SaveOnCommand` / `SaveOffCommand`.
pub fn save_toggle(ctx: &mut Ctx<'_>, on: bool) -> R {
    if ctx.svc.commands.admin.autosave.swap(on, Relaxed) == on {
        return Err(CommandError::new(if on {
            "commands.save.alreadyOn"
        } else {
            "commands.save.alreadyOff"
        }));
    }
    let key = if on {
        "commands.save.enabled"
    } else {
        "commands.save.disabled"
    };
    ctx.success(tr(key, Vec::new()), true);
    Ok(1)
}

pub fn save_on(ctx: &mut Ctx<'_>) -> R {
    save_toggle(ctx, true)
}

pub fn save_off(ctx: &mut Ctx<'_>) -> R {
    save_toggle(ctx, false)
}

/// `SetPlayerIdleTimeoutCommand.setIdleTimeout`.
pub fn setidletimeout(ctx: &mut Ctx<'_>) -> R {
    let minutes = ctx.int("minutes").unwrap_or(0);
    ctx.svc.commands.admin.idle_minutes.store(minutes, Relaxed);
    // `DedicatedServer.setPlayerIdleTimeout` saves `player-idle-timeout`.
    ctx.svc
        .update_property("player-idle-timeout", minutes.to_string());
    if minutes > 0 {
        ctx.success(
            tr("commands.setidletimeout.success", vec![minutes.into()]),
            true,
        );
    } else {
        ctx.success(
            tr("commands.setidletimeout.success.disabled", Vec::new()),
            true,
        );
    }
    Ok(minutes)
}
