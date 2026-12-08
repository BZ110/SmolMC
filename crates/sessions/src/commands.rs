//! Built-in server slash commands (/time, /gamemode, /give, /tp, /kill, /clear, /effect, /summon, /world, /title, /scoreboard, /bossbar).
use crate::{effects, replication::mobs::MobKind};
use smolmc_protocol_777::pvp::Item;

pub const BUILTIN_COMMANDS: &[&str] = &[
    "bossbar",
    "clear",
    "effect",
    "gamemode",
    "give",
    "kill",
    "scoreboard",
    "summon",
    "time",
    "title",
    "tp",
    "world",
];

#[derive(Debug)]
pub enum BuiltinAction {
    SetTime {
        ticks: Option<i64>,
        add: Option<i64>,
        paused: Option<bool>,
    },
    GameMode(u8),
    Give {
        item: Item,
        potion_kind: u8,
    },
    TeleportPos([f64; 3]),
    TeleportPlayer(String),
    Kill,
    ClearInventory,
    EffectGive {
        kind: effects::EffectKind,
        seconds: i32,
        amplifier: u8,
    },
    EffectClear,
    Summon {
        kind: MobKind,
        pos: Option<[f64; 3]>,
    },
    WorldInfo,
    WorldList,
    WorldReset,
    Title {
        title: String,
        subtitle: String,
    },
    ActionBar(String),
    TitleClear,
    ScoreboardSet {
        title: String,
        lines: Vec<(String, i32)>,
    },
    ScoreboardClear,
    BossBarSet {
        key: String,
        progress: f32,
        title: String,
    },
    BossBarRemove {
        key: String,
    },
}

pub enum ParseResult {
    NotBuiltin,
    Action(BuiltinAction, String),
    Error(String),
}

pub fn parse_builtin(raw: &str, origin: [f64; 3]) -> ParseResult {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return ParseResult::NotBuiltin;
    }
    let mut parts = trimmed.split_whitespace();
    let Some(cmd) = parts.next() else {
        return ParseResult::NotBuiltin;
    };
    let rest: Vec<&str> = parts.collect();
    match cmd {
        "time" => parse_time(&rest),
        "gamemode" => parse_gamemode(&rest),
        "give" => parse_give(&rest),
        "tp" => parse_tp(&rest, origin),
        "kill" => ParseResult::Action(BuiltinAction::Kill, "[System] Killed.".into()),
        "clear" => ParseResult::Action(
            BuiltinAction::ClearInventory,
            "[System] Cleared inventory.".into(),
        ),
        "effect" => parse_effect(&rest),
        "summon" => parse_summon(&rest, origin),
        "world" => parse_world(&rest),
        "title" => parse_title(trimmed),
        "scoreboard" => parse_scoreboard(trimmed),
        "bossbar" => parse_bossbar(trimmed),
        _ => ParseResult::NotBuiltin,
    }
}

fn parse_time(args: &[&str]) -> ParseResult {
    match args {
        ["set", val] | [val]
            if matches!(*val, "day" | "noon" | "night" | "midnight") || args.len() == 2 =>
        {
            let ticks = match *val {
                "day" => Some(1000),
                "noon" => Some(6000),
                "night" => Some(13000),
                "midnight" => Some(18000),
                other => other.parse::<i64>().ok().filter(|&n| n >= 0),
            };
            match ticks {
                Some(t) => ParseResult::Action(
                    BuiltinAction::SetTime {
                        ticks: Some(t),
                        add: None,
                        paused: None,
                    },
                    format!("[System] Set time to {t}"),
                ),
                None => ParseResult::Error(
                    "[System] Usage: /time set <day|noon|night|midnight|ticks>".into(),
                ),
            }
        }
        ["add", val] => match val
            .parse::<i64>()
            .ok()
            .filter(|&n| (-240000..=240000).contains(&n))
        {
            Some(delta) => ParseResult::Action(
                BuiltinAction::SetTime {
                    ticks: None,
                    add: Some(delta),
                    paused: None,
                },
                format!("[System] Added {delta} ticks to time."),
            ),
            None => ParseResult::Error("[System] Usage: /time add <ticks>".into()),
        },
        ["pause"] => ParseResult::Action(
            BuiltinAction::SetTime {
                ticks: None,
                add: None,
                paused: Some(true),
            },
            "[System] Paused daylight cycle.".into(),
        ),
        ["resume"] => ParseResult::Action(
            BuiltinAction::SetTime {
                ticks: None,
                add: None,
                paused: Some(false),
            },
            "[System] Resumed daylight cycle.".into(),
        ),
        _ => ParseResult::Error("[System] Usage: /time <set|add|pause|resume>".into()),
    }
}

fn parse_gamemode(args: &[&str]) -> ParseResult {
    let Some(&arg) = args.first() else {
        return ParseResult::Error(
            "[System] Usage: /gamemode <survival|creative|adventure|0|1|2>".into(),
        );
    };
    let mode = match arg {
        "survival" | "s" | "0" => Some((0u8, "survival")),
        "creative" | "c" | "1" => Some((1u8, "creative")),
        "adventure" | "a" | "2" => Some((2u8, "adventure")),
        _ => None,
    };
    match mode {
        Some((m, label)) => ParseResult::Action(
            BuiltinAction::GameMode(m),
            format!("[System] Set game mode to {label}."),
        ),
        None => ParseResult::Error(
            "[System] Usage: /gamemode <survival|creative|adventure|0|1|2>".into(),
        ),
    }
}

fn parse_give(args: &[&str]) -> ParseResult {
    let Some(&raw_item) = args.first() else {
        return ParseResult::Error("[System] Usage: /give <item> [count]".into());
    };
    let count: u8 = if let Some(c) = args.get(1) {
        match c.parse::<u16>().ok().filter(|&v| (1..=64).contains(&v)) {
            Some(v) => v as u8,
            None => return ParseResult::Error("[System] Count must be 1..=64.".into()),
        }
    } else {
        1
    };
    let (item_name, potion_kind) = if let Some((base, kind_name)) = raw_item.split_once(':')
        && matches!(base, "potion" | "splash_potion")
    {
        let pk = match effects::potion_kind_from_name(kind_name) {
            Some(k) => k,
            None => return ParseResult::Error("[System] Unknown potion kind.".into()),
        };
        (format!("minecraft:{base}"), pk)
    } else if raw_item.contains(':') {
        (raw_item.to_owned(), 0)
    } else {
        (format!("minecraft:{raw_item}"), 0)
    };
    match Item::named(&item_name, count) {
        Some(item) => ParseResult::Action(
            BuiltinAction::Give { item, potion_kind },
            format!("[System] Gave {count} {item_name}."),
        ),
        None => ParseResult::Error(format!("[System] Unknown item: {item_name}")),
    }
}

fn coordinates(args: [&str; 3], origin: [f64; 3]) -> Option<[f64; 3]> {
    let mut result = [0.0; 3];
    for ((out, arg), base) in result.iter_mut().zip(args).zip(origin) {
        *out = match arg.strip_prefix('~') {
            Some("") => base,
            Some(offset) => base + offset.parse::<f64>().ok()?,
            None => arg.parse::<f64>().ok()?,
        };
    }
    let [x, y, z] = result;
    (x.abs() <= 99_950.0 && (-64.0..=512.0).contains(&y) && z.abs() <= 99_950.0).then_some(result)
}

fn parse_tp(args: &[&str], origin: [f64; 3]) -> ParseResult {
    match args {
        [x, y, z] => {
            if let Some([x, y, z]) = coordinates([x, y, z], origin) {
                ParseResult::Action(
                    BuiltinAction::TeleportPos([x, y, z]),
                    format!("[System] Teleported to {x:.1} {y:.1} {z:.1}."),
                )
            } else {
                ParseResult::Error("[System] Invalid /tp coordinates.".into())
            }
        }
        [target] => ParseResult::Action(
            BuiltinAction::TeleportPlayer((*target).to_owned()),
            format!("[System] Teleported to {target}."),
        ),
        _ => ParseResult::Error("[System] Usage: /tp <x y z | player>".into()),
    }
}

fn parse_effect(args: &[&str]) -> ParseResult {
    match args {
        ["clear"] => ParseResult::Action(
            BuiltinAction::EffectClear,
            "[System] Cleared effects.".into(),
        ),
        ["give", name, rest @ ..] => {
            let Some(kind) = effects::EffectKind::from_name(name) else {
                return ParseResult::Error(format!("[System] Unknown effect: {name}"));
            };
            let seconds = rest
                .first()
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(30)
                .clamp(1, 3600);
            let amplifier = rest
                .get(1)
                .and_then(|s| s.parse::<u8>().ok())
                .unwrap_or(0)
                .min(10);
            ParseResult::Action(
                BuiltinAction::EffectGive {
                    kind,
                    seconds,
                    amplifier,
                },
                format!(
                    "[System] Applied {} {} for {seconds}s.",
                    kind.wire_name(),
                    amplifier + 1
                ),
            )
        }
        _ => ParseResult::Error(
            "[System] Usage: /effect <give <name> [seconds] [amp] | clear>".into(),
        ),
    }
}

fn parse_summon(args: &[&str], origin: [f64; 3]) -> ParseResult {
    let Some(&raw_mob) = args.first() else {
        return ParseResult::Error(
            "[System] Usage: /summon <cow|pig|sheep|zombie|skeleton|creeper> [x y z]".into(),
        );
    };
    let Some(kind) = MobKind::from_name(raw_mob) else {
        return ParseResult::Error(format!("[System] Unknown mob: {raw_mob}"));
    };
    let pos = match args.get(1..) {
        Some([x, y, z]) => {
            let Some(position) = coordinates([x, y, z], origin) else {
                return ParseResult::Error("[System] Invalid summon coordinates.".into());
            };
            Some(position)
        }
        Some([]) | None => None,
        _ => return ParseResult::Error("[System] Usage: /summon <mob> [x y z]".into()),
    };
    ParseResult::Action(
        BuiltinAction::Summon { kind, pos },
        format!("[System] Summoned {raw_mob}."),
    )
}

fn parse_world(args: &[&str]) -> ParseResult {
    match args {
        ["info"] => ParseResult::Action(BuiltinAction::WorldInfo, String::new()),
        ["list"] => ParseResult::Action(BuiltinAction::WorldList, String::new()),
        ["reset"] => ParseResult::Action(
            BuiltinAction::WorldReset,
            "[System] Requested world reset.".into(),
        ),
        _ => ParseResult::Error("[System] Usage: /world <info|list|reset>".into()),
    }
}

fn parse_title(trimmed: &str) -> ParseResult {
    let rest = trimmed.strip_prefix("title").unwrap_or("").trim();
    if rest == "clear" {
        return ParseResult::Action(BuiltinAction::TitleClear, "[System] Cleared title.".into());
    }
    if let Some(bar) = rest.strip_prefix("actionbar ") {
        let text = bar.trim();
        if text.is_empty() || text.len() > 256 {
            return ParseResult::Error("[System] Usage: /title actionbar <text>".into());
        }
        return ParseResult::Action(
            BuiltinAction::ActionBar(text.to_owned()),
            "[System] Sent actionbar.".into(),
        );
    }
    if rest.is_empty() || rest.len() > 256 {
        return ParseResult::Error(
            "[System] Usage: /title <text> [| <subtitle>] | actionbar <text> | clear".into(),
        );
    }
    let (title, subtitle) = match rest.split_once('|') {
        Some((t, s)) => (t.trim().to_owned(), s.trim().to_owned()),
        None => (rest.to_owned(), String::new()),
    };
    ParseResult::Action(
        BuiltinAction::Title { title, subtitle },
        "[System] Sent title.".into(),
    )
}

fn parse_scoreboard(trimmed: &str) -> ParseResult {
    let rest = trimmed.strip_prefix("scoreboard").unwrap_or("").trim();
    if rest == "clear" {
        return ParseResult::Action(
            BuiltinAction::ScoreboardClear,
            "[System] Cleared scoreboard.".into(),
        );
    }
    if let Some(body) = rest.strip_prefix("set ") {
        let mut segments = body.split('|').map(str::trim);
        let title = segments.next().unwrap_or("").to_owned();
        if title.is_empty() || title.len() > 64 {
            return ParseResult::Error(
                "[System] Usage: /scoreboard set <title> [| label=score ...]".into(),
            );
        }
        let mut lines = Vec::new();
        for seg in segments {
            if let Some((label, score)) = seg.rsplit_once('=')
                && let Ok(val) = score.trim().parse::<i32>()
            {
                lines.push((label.trim().to_owned(), val));
            }
        }
        return ParseResult::Action(
            BuiltinAction::ScoreboardSet { title, lines },
            "[System] Updated scoreboard.".into(),
        );
    }
    ParseResult::Error("[System] Usage: /scoreboard <set <title> [| label=score] | clear>".into())
}

fn parse_bossbar(trimmed: &str) -> ParseResult {
    let rest = trimmed.strip_prefix("bossbar").unwrap_or("").trim();
    let mut parts = rest.splitn(4, char::is_whitespace);
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some("remove"), Some(key), None, None) if !key.is_empty() && key.len() <= 32 => {
            ParseResult::Action(
                BuiltinAction::BossBarRemove {
                    key: key.to_owned(),
                },
                format!("[System] Removed bossbar {key}."),
            )
        }
        (Some("set"), Some(key), Some(prog), Some(title)) if !key.is_empty() && key.len() <= 32 => {
            let Ok(progress) = prog.parse::<f32>() else {
                return ParseResult::Error("[System] Progress must be 0.0..=1.0.".into());
            };
            if !progress.is_finite() {
                return ParseResult::Error("[System] Progress must be finite.".into());
            }
            ParseResult::Action(
                BuiltinAction::BossBarSet {
                    key: key.to_owned(),
                    progress: progress.clamp(0.0, 1.0),
                    title: title.trim().to_owned(),
                },
                format!("[System] Updated bossbar {key}."),
            )
        }
        _ => ParseResult::Error(
            "[System] Usage: /bossbar <set <key> <0..1> <title> | remove <key>>".into(),
        ),
    }
}
