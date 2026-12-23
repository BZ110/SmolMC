//! `server.properties`: the vanilla dedicated-server settings file.
//!
//! VANILLA (paths relative to `unz/net/minecraft/server/`):
//! - `dedicated/Settings.java` `loadFromFile`: `java.util.Properties.load`
//!   of the file as strict UTF-8, falling back to ISO-8859-1; a missing or
//!   unreadable file is an empty set. `get`/`getMutable` parse a key,
//!   fall back to the default when it is absent or does not parse, and put
//!   the serialized result back, so the saved file holds every known key
//!   (normalised) plus every unknown key unchanged. `store` writes
//!   `Properties.store(writer, "Minecraft server properties")`.
//! - `dedicated/DedicatedServerProperties.java`: the keys and defaults.
//! - `Main.java` (117-120): `server.properties` in the working directory is
//!   loaded and immediately saved back (`DedicatedServerSettings.forceSave`).
//!
//! Java `Properties` format (JDK 25): natural lines end at `\n`, `\r` or
//! `\r\n`; leading blanks are skipped; `#` or `!` starts a comment; an odd
//! number of trailing backslashes continues the line; the key ends at the
//! first unescaped `=`, `:` or blank; escapes `\t \n \r \f \uXXXX` and
//! `\<c>` = `c`. `store` writes the comment, the date, then the entries
//! sorted by key, escaping `\ \t \n \r \f = : # !`, blanks in keys and a
//! leading blank in values.
//!
//! The loader never fails: like vanilla, unreadable files and unparsable
//! values fall back to the defaults.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering::Relaxed};

/// Every `DedicatedServerProperties` key with its vanilla 26.3 default (as
/// written to a fresh file), in the order of the class. `management-server-
/// secret` defaults to a fresh random secret in vanilla; SmolMC writes it
/// empty (it has no management server).
pub const VANILLA_KEYS: &[(&str, &str)] = &[
    ("online-mode", "true"),
    ("prevent-proxy-connections", "false"),
    ("server-ip", ""),
    ("allow-flight", "false"),
    ("motd", "A Minecraft Server"),
    ("enable-code-of-conduct", "false"),
    ("bug-report-link", ""),
    ("force-gamemode", "false"),
    ("enforce-whitelist", "false"),
    ("difficulty", "easy"),
    ("gamemode", "survival"),
    ("level-name", "world"),
    ("server-port", "25565"),
    ("management-server-enabled", "false"),
    ("management-server-host", "localhost"),
    ("management-server-port", "0"),
    ("management-server-secret", ""),
    ("management-server-tls-enabled", "true"),
    ("management-server-tls-keystore", ""),
    ("management-server-tls-keystore-password", ""),
    ("management-server-allowed-origins", ""),
    ("enable-query", "false"),
    ("query.port", "25565"),
    ("enable-rcon", "false"),
    ("rcon.port", "25575"),
    ("rcon.password", ""),
    ("hardcore", "false"),
    ("use-native-transport", "true"),
    ("spawn-protection", "16"),
    ("op-permission-level", "4"),
    ("function-permission-level", "2"),
    ("max-tick-time", "60000"),
    ("max-chained-neighbor-updates", "1000000"),
    ("rate-limit", "0"),
    ("command-spam-threshold-seconds", "10"),
    ("chat-spam-threshold-seconds", "10"),
    ("view-distance", "10"),
    ("simulation-distance", "10"),
    ("max-players", "20"),
    ("network-compression-threshold", "256"),
    ("broadcast-rcon-to-ops", "true"),
    ("broadcast-console-to-ops", "true"),
    ("max-world-size", "29999984"),
    ("sync-chunk-writes", "true"),
    ("region-file-compression", "deflate"),
    ("enable-jmx-monitoring", "false"),
    ("enable-status", "true"),
    ("hide-online-players", "false"),
    ("entity-broadcast-range-percentage", "100"),
    ("text-filtering-config", ""),
    ("text-filtering-version", "0"),
    ("player-idle-timeout", "0"),
    ("status-heartbeat-interval", "0"),
    ("white-list", "true"),
    ("enforce-secure-profile", "true"),
    ("log-ips", "true"),
    ("pause-when-empty-seconds", "60"),
    ("accepts-transfers", "false"),
    ("level-seed", ""),
    ("generate-structures", "true"),
    ("generator-settings", "{}"),
    ("level-type", "minecraft:normal"),
    ("resource-pack-id", ""),
    ("resource-pack", ""),
    ("resource-pack-sha1", ""),
    ("require-resource-pack", "false"),
    ("resource-pack-prompt", ""),
    ("initial-enabled-packs", "vanilla"),
    ("initial-disabled-packs", ""),
];

/// Keys SmolMC acts on (see `docs/SERVER_PROPERTIES.md`). Every other key
/// is parsed, kept and written back, and reported once at startup.
pub const HONOURED: &[&str] = &[
    "online-mode",
    "server-ip",
    "server-port",
    "motd",
    "max-players",
    "difficulty",
    "gamemode",
    "spawn-protection",
    "op-permission-level",
    "white-list",
    "enforce-whitelist",
    "player-idle-timeout",
    "network-compression-threshold",
    "enable-status",
    "max-world-size",
    "allow-flight",
    "view-distance",
    "simulation-distance",
    "entity-broadcast-range-percentage",
];

/// Legacy keys `DedicatedServerProperties` reads once and removes
/// (`Settings.getLegacy`).
const LEGACY: &[&str] = &["announce-player-achievements", "resource-pack-hash"];

/// The raw key/value set of a `server.properties` file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Properties {
    map: BTreeMap<String, String>,
}

impl Properties {
    /// `Properties.load(Reader)` of `text`.
    pub fn parse(text: &str) -> Self {
        let mut map = BTreeMap::new();
        for line in logical_lines(text) {
            let (key, value) = split_entry(&line);
            map.insert(unescape(key), unescape(value));
        }
        Self { map }
    }

    /// `Settings.loadFromFile`: strict UTF-8, else ISO-8859-1; a missing or
    /// unreadable file is empty. Returns whether the file existed.
    pub fn load(path: &Path) -> (Self, bool) {
        match std::fs::read(path) {
            Ok(bytes) => {
                let text = match std::str::from_utf8(&bytes) {
                    Ok(t) => t.to_owned(),
                    Err(_) => bytes.iter().map(|&b| char::from(b)).collect(),
                };
                (Self::parse(&text), true)
            }
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound {
                    eprintln!(
                        "server_properties status=unreadable path={} error={e}",
                        path.display()
                    );
                }
                (Self::default(), false)
            }
        }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.map.get(key).map(String::as_str)
    }

    pub fn set(&mut self, key: &str, value: impl Into<String>) {
        self.map.insert(key.to_owned(), value.into());
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.map.keys().map(String::as_str)
    }

    /// `Properties.store(writer, comment)`: comment, date, sorted entries.
    pub fn to_text(&self, comment: &str, date: &str) -> String {
        let mut out = String::with_capacity(64 + self.map.len() * 32);
        out.push('#');
        out.push_str(comment);
        out.push('\n');
        out.push('#');
        out.push_str(date);
        out.push('\n');
        for (k, v) in &self.map {
            escape_into(&mut out, k, true);
            out.push('=');
            escape_into(&mut out, v, false);
            out.push('\n');
        }
        out
    }

    /// `Settings.store`: writes the file (UTF-8). Failures are logged, as
    /// vanilla does, and never fatal.
    pub fn store(&self, path: &Path) {
        let text = self.to_text("Minecraft server properties", &java_date_now());
        let tmp = path.with_extension("properties.tmp");
        if let Err(e) = std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, path)) {
            eprintln!(
                "server_properties status=store_failed path={} error={e}",
                path.display()
            );
        }
    }
}

/// Natural lines joined into logical lines, comments and blank lines
/// removed (`Properties.LineReader`).
fn logical_lines(text: &str) -> Vec<String> {
    let mut naturals = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let end = rest.find(['\n', '\r']).unwrap_or(rest.len());
        naturals.push(&rest[..end]);
        rest = &rest[end..];
        if rest.starts_with("\r\n") {
            rest = &rest[2..];
        } else if !rest.is_empty() {
            rest = &rest[1..];
        }
    }
    let blank = |c: char| c == ' ' || c == '\t' || c == '\x0c';
    let mut out = Vec::new();
    let mut lines = naturals.into_iter();
    while let Some(first) = lines.next() {
        let line = first.trim_start_matches(blank);
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        let mut logical = String::new();
        let mut part = line;
        loop {
            let slashes = part.chars().rev().take_while(|&c| c == '\\').count();
            if slashes % 2 == 1 {
                logical.push_str(&part[..part.len() - 1]);
                match lines.next() {
                    Some(next) => part = next.trim_start_matches(blank),
                    None => break,
                }
            } else {
                logical.push_str(part);
                break;
            }
        }
        out.push(logical);
    }
    out
}

/// Splits a logical line at the first unescaped `=`, `:` or blank, then
/// skips blanks and one `=`/`:` (`Properties.load0`).
fn split_entry(line: &str) -> (&str, &str) {
    let blank = |c: char| c == ' ' || c == '\t' || c == '\x0c';
    let bytes = line.as_bytes();
    let mut key_end = line.len();
    let mut value_start = line.len();
    let mut has_sep = false;
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if c == '\\' {
            escaped = true;
        } else if c == '=' || c == ':' {
            key_end = i;
            value_start = i + 1;
            has_sep = true;
            break;
        } else if blank(c) {
            key_end = i;
            value_start = i + 1;
            break;
        }
    }
    let mut rest = &line[value_start.min(bytes.len())..];
    rest = rest.trim_start_matches(blank);
    if !has_sep && (rest.starts_with('=') || rest.starts_with(':')) {
        rest = rest[1..].trim_start_matches(blank);
    }
    (&line[..key_end], rest)
}

/// `Properties.loadConvert`. A malformed `\uXXXX` keeps its characters.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('f') => out.push('\x0c'),
            Some('u') => {
                let hex: String = chars.clone().take(4).collect();
                match (hex.len() == 4)
                    .then(|| u32::from_str_radix(&hex, 16).ok())
                    .flatten()
                {
                    Some(code) => {
                        for _ in 0..4 {
                            chars.next();
                        }
                        out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                    }
                    None => out.push('u'),
                }
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// `Properties.saveConvert` with `escUnicode = false` (a `Writer`).
fn escape_into(out: &mut String, s: &str, key: bool) {
    for (i, c) in s.chars().enumerate() {
        match c {
            ' ' if key || i == 0 => out.push_str("\\ "),
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\x0c' => out.push_str("\\f"),
            '=' | ':' | '#' | '!' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
}

/// `new Date().toString()` (`EEE MMM dd HH:mm:ss zzz yyyy`), in UTC.
pub fn java_date_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    java_date(secs)
}

fn java_date(secs: i64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    // Howard Hinnant's civil-from-days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{} {} {:02} {:02}:{:02}:{:02} UTC {}",
        DAYS[days.rem_euclid(7) as usize],
        MONTHS[(month - 1) as usize],
        day,
        tod / 3600,
        tod % 3600 / 60,
        tod % 60,
        year
    )
}

/// `Integer.parseInt`: optional sign, ASCII digits, no blanks.
fn java_int(s: &str) -> Option<i32> {
    let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

/// `Long.parseLong`.
fn java_long(s: &str) -> Option<i64> {
    let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

pub const DIFFICULTIES: [&str; 4] = ["peaceful", "easy", "normal", "hard"];
pub const GAME_MODES: [&str; 4] = ["survival", "creative", "adventure", "spectator"];

/// `dispatchNumberOrString(Difficulty::byId, Difficulty::byName)`: ids wrap.
fn difficulty(s: &str) -> Option<u8> {
    match java_int(s) {
        Some(id) => Some(id.rem_euclid(4) as u8),
        None => DIFFICULTIES.iter().position(|n| *n == s).map(|i| i as u8),
    }
}

/// `dispatchNumberOrString(GameType::byId, GameType::byName)`: an unknown id
/// is survival (`OutOfBoundsStrategy.ZERO`), an unknown name too.
fn game_mode(s: &str) -> u8 {
    match java_int(s) {
        Some(id) => u8::try_from(id).ok().filter(|&m| m < 4).unwrap_or(0),
        None => GAME_MODES
            .iter()
            .position(|n| *n == s)
            .map_or(0, |i| i as u8),
    }
}

/// `deserializePermission`: `PermissionLevel.byId` clamps to 0-4.
fn permission(s: &str) -> Option<u8> {
    java_int(s).map(|v| v.clamp(0, 4) as u8)
}

/// The typed settings of a `server.properties` file, with the normalised
/// raw set to save back.
#[derive(Clone, Debug)]
pub struct ServerProperties {
    pub raw: Properties,
    pub online_mode: bool,
    /// `DedicatedServerProperties.java:175` default true; feeds the status
    /// `enforcesSecureChat` conjunction (`DedicatedServer.java:685-689`).
    /// LIMIT: vanilla's third conjunct (`canValidateProfileKeys`) has no
    /// SmolMC counterpart — profile keys are never verified.
    pub enforce_secure_profile: bool,
    pub server_ip: String,
    pub server_port: i32,
    pub motd: String,
    pub max_players: i32,
    pub difficulty: u8,
    /// `gamemode`; `None` when the file has no `gamemode` key, which
    /// `Service::configure_properties` applies and writes as vanilla's
    /// `survival`.
    pub gamemode: Option<u8>,
    /// `difficulty` was present in the file.
    pub difficulty_present: bool,
    pub force_gamemode: bool,
    pub hardcore: bool,
    pub spawn_protection: i32,
    pub op_permission_level: u8,
    pub function_permission_level: u8,
    pub view_distance: i32,
    pub simulation_distance: i32,
    pub network_compression_threshold: i32,
    pub max_world_size: i32,
    pub enable_status: bool,
    pub hide_online_players: bool,
    pub entity_broadcast_range_percentage: i32,
    pub player_idle_timeout: i32,
    /// `white-list`; `None` when absent (SmolMC default false, see docs).
    pub white_list: Option<bool>,
    pub enforce_whitelist: bool,
    pub accepts_transfers: bool,
    pub max_tick_time: i64,
    /// `allow-flight` (`DedicatedServer.allowFlight`).
    pub allow_flight: bool,
}

impl ServerProperties {
    /// `new DedicatedServerProperties(properties)`: every known key is read
    /// with its default and written back normalised; legacy keys are
    /// removed; unknown keys stay.
    pub fn from_raw(mut raw: Properties) -> Self {
        for key in LEGACY {
            raw.map.remove(*key);
        }
        let had_gamemode = raw.get("gamemode").is_some();
        let had_difficulty = raw.get("difficulty").is_some();
        let had_white_list = raw.get("white-list").is_some();
        let mut p = Self {
            online_mode: true,
            enforce_secure_profile: true,
            server_ip: String::new(),
            server_port: 25565,
            motd: "A Minecraft Server".into(),
            max_players: 20,
            difficulty: 1,
            gamemode: None,
            difficulty_present: had_difficulty,
            force_gamemode: false,
            hardcore: false,
            spawn_protection: 16,
            op_permission_level: 4,
            function_permission_level: 2,
            view_distance: 10,
            simulation_distance: 10,
            network_compression_threshold: 256,
            max_world_size: 29_999_984,
            enable_status: true,
            hide_online_players: false,
            entity_broadcast_range_percentage: 100,
            player_idle_timeout: 0,
            white_list: None,
            enforce_whitelist: false,
            accepts_transfers: false,
            max_tick_time: 60_000,
            allow_flight: false,
            raw: Properties::default(),
        };
        let int = |raw: &Properties, key: &str, default: i32| {
            raw.get(key).and_then(java_int).unwrap_or(default)
        };
        // `Boolean.valueOf`: anything but "true" (any case) is false.
        let boolean = |raw: &Properties, key: &str, default: bool| {
            raw.get(key)
                .map_or(default, |v| v.eq_ignore_ascii_case("true"))
        };
        p.online_mode = boolean(&raw, "online-mode", true);
        p.enforce_secure_profile = boolean(&raw, "enforce-secure-profile", true);
        p.server_ip = raw.get("server-ip").unwrap_or("").to_owned();
        p.server_port = int(&raw, "server-port", 25565);
        p.motd = raw.get("motd").unwrap_or("A Minecraft Server").to_owned();
        p.max_players = int(&raw, "max-players", 20);
        p.difficulty = raw.get("difficulty").and_then(difficulty).unwrap_or(1);
        p.gamemode = had_gamemode.then(|| game_mode(raw.get("gamemode").unwrap_or("")));
        p.force_gamemode = boolean(&raw, "force-gamemode", false);
        p.hardcore = boolean(&raw, "hardcore", false);
        p.spawn_protection = int(&raw, "spawn-protection", 16);
        p.op_permission_level = raw
            .get("op-permission-level")
            .and_then(permission)
            .unwrap_or(4);
        p.function_permission_level = raw
            .get("function-permission-level")
            .and_then(permission)
            .unwrap_or(2);
        p.view_distance = int(&raw, "view-distance", 10);
        p.simulation_distance = int(&raw, "simulation-distance", 10);
        p.network_compression_threshold = int(&raw, "network-compression-threshold", 256);
        p.max_world_size = raw
            .get("max-world-size")
            .and_then(java_int)
            .map_or(29_999_984, |v| v.clamp(1, 29_999_984));
        p.enable_status = boolean(&raw, "enable-status", true);
        p.hide_online_players = boolean(&raw, "hide-online-players", false);
        // Vanilla throws on a non-number here; SmolMC keeps the default.
        p.entity_broadcast_range_percentage = raw
            .get("entity-broadcast-range-percentage")
            .and_then(java_int)
            .map_or(100, |v| v.clamp(10, 1000));
        p.player_idle_timeout = int(&raw, "player-idle-timeout", 0);
        p.white_list = had_white_list.then(|| boolean(&raw, "white-list", true));
        p.enforce_whitelist = boolean(&raw, "enforce-whitelist", false);
        p.accepts_transfers = boolean(&raw, "accepts-transfers", false);
        p.allow_flight = boolean(&raw, "allow-flight", false);
        p.max_tick_time = raw
            .get("max-tick-time")
            .and_then(java_long)
            .unwrap_or(60_000);
        // Normalise: every typed key holds its serialized value; untyped
        // vanilla keys get their default when absent; unknown keys stay.
        for (key, default) in VANILLA_KEYS {
            // `gamemode` stays absent here; `Service::configure_properties`
            // writes vanilla's `survival` for it.
            if *key != "gamemode" && raw.get(key).is_none() {
                raw.set(key, *default);
            }
        }
        let typed: [(&str, String); 22] = [
            ("online-mode", p.online_mode.to_string()),
            (
                "enforce-secure-profile",
                p.enforce_secure_profile.to_string(),
            ),
            ("server-port", p.server_port.to_string()),
            ("max-players", p.max_players.to_string()),
            ("difficulty", DIFFICULTIES[usize::from(p.difficulty)].into()),
            ("force-gamemode", p.force_gamemode.to_string()),
            ("hardcore", p.hardcore.to_string()),
            ("spawn-protection", p.spawn_protection.to_string()),
            ("op-permission-level", p.op_permission_level.to_string()),
            (
                "function-permission-level",
                p.function_permission_level.to_string(),
            ),
            ("view-distance", p.view_distance.to_string()),
            ("simulation-distance", p.simulation_distance.to_string()),
            (
                "network-compression-threshold",
                p.network_compression_threshold.to_string(),
            ),
            ("max-world-size", p.max_world_size.to_string()),
            ("enable-status", p.enable_status.to_string()),
            ("hide-online-players", p.hide_online_players.to_string()),
            (
                "entity-broadcast-range-percentage",
                p.entity_broadcast_range_percentage.to_string(),
            ),
            ("player-idle-timeout", p.player_idle_timeout.to_string()),
            ("enforce-whitelist", p.enforce_whitelist.to_string()),
            ("accepts-transfers", p.accepts_transfers.to_string()),
            ("max-tick-time", p.max_tick_time.to_string()),
            ("white-list", p.white_list.unwrap_or(false).to_string()),
        ];
        for (key, value) in typed {
            raw.set(key, value);
        }
        if let Some(mode) = p.gamemode {
            raw.set("gamemode", GAME_MODES[usize::from(mode)]);
        }
        // Remaining `Boolean.valueOf` keys normalise to true/false.
        for key in [
            "prevent-proxy-connections",
            "allow-flight",
            "enable-code-of-conduct",
            "management-server-enabled",
            "management-server-tls-enabled",
            "enable-query",
            "enable-rcon",
            "use-native-transport",
            "broadcast-rcon-to-ops",
            "broadcast-console-to-ops",
            "sync-chunk-writes",
            "enable-jmx-monitoring",
            "enforce-secure-profile",
            "log-ips",
            "generate-structures",
            "require-resource-pack",
        ] {
            let v = raw.get(key).is_some_and(|v| v.eq_ignore_ascii_case("true"));
            raw.set(key, v.to_string());
        }
        // Remaining integer keys normalise to their default when invalid.
        for key in [
            "management-server-port",
            "query.port",
            "rcon.port",
            "max-chained-neighbor-updates",
            "rate-limit",
            "command-spam-threshold-seconds",
            "chat-spam-threshold-seconds",
            "text-filtering-version",
            "status-heartbeat-interval",
            "pause-when-empty-seconds",
        ] {
            if raw.get(key).and_then(java_int).is_none() {
                let default = VANILLA_KEYS
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map_or("0", |(_, d)| d);
                raw.set(key, default);
            }
        }
        if let Some(t) = raw.get("level-type").map(str::to_lowercase) {
            raw.set("level-type", t);
        }
        p.raw = raw;
        p
    }

    /// Reads `path` (see [`Properties::load`]). Returns whether it existed.
    pub fn load(path: &Path) -> (Self, bool) {
        let (raw, existed) = Properties::load(path);
        (Self::from_raw(raw), existed)
    }

    /// Present keys SmolMC does not act on yet, sorted.
    pub fn not_honoured(&self) -> Vec<&str> {
        self.raw.keys().filter(|k| !HONOURED.contains(k)).collect()
    }
}

/// The loaded file and its path, for vanilla's write-backs
/// (`DedicatedServerSettings.update`: `/difficulty`, `/defaultgamemode`,
/// `/whitelist on|off`, `/setidletimeout`).
pub struct PropertiesFile {
    path: PathBuf,
    raw: std::sync::Mutex<Properties>,
}

impl PropertiesFile {
    pub fn new(path: PathBuf, raw: Properties) -> Self {
        Self {
            path,
            raw: std::sync::Mutex::new(raw),
        }
    }

    /// Writes the current set to disk.
    pub fn save(&self) {
        let raw = self.raw.lock().unwrap();
        raw.store(&self.path);
    }

    /// `MutableValue.update` + `store`: sets one key and saves the file
    /// when the value changed. Runs only on command paths.
    pub fn update(&self, key: &str, value: impl Into<String>) {
        let value = value.into();
        let mut raw = self.raw.lock().unwrap();
        if raw.get(key) == Some(value.as_str()) {
            return;
        }
        raw.set(key, value);
        raw.store(&self.path);
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.raw.lock().unwrap().get(key).map(str::to_owned)
    }
}

/// The `server.properties` values a running [`crate::Service`] reads.
/// Defaults are vanilla's, except where SmolMC's library default keeps the
/// behaviour every caller had before properties existed (see the fields).
#[derive(Clone, Debug)]
pub struct Settings {
    /// `max-players` (`PlayerList.getMaxPlayers`): reported in Login, the
    /// status ping and `/list`, enforced at login. The connection capacity
    /// [`crate::PLAYER_CAPACITY`] stays a separate hard ceiling.
    pub max_players: i32,
    /// `motd`: the status description and `ClientboundServerDataPacket`.
    pub motd: String,
    /// `enable-status` (`repliesToStatus`).
    pub enable_status: bool,
    /// `network-compression-threshold`; negative disables compression.
    pub compression_threshold: i32,
    /// `allow-flight`: exempts every player from the floating kick
    /// (`clientIsFloating` requires `!server.allowFlight()`).
    pub allow_flight: bool,
    /// `view-distance` (`PlayerList.setViewDistance`): advertised raw in
    /// Login; chunk tracking clamps it to 2..=32 and to each client's
    /// requested distance.
    pub view_distance: i32,
    /// `simulation-distance`: advertised in Login.
    pub simulation_distance: i32,
    /// `hardcore` (`MinecraftServer.isHardcore`): respawns switch to
    /// spectator (`ServerGamePacketListenerImpl.handleClientCommand`).
    pub hardcore: bool,
    /// `online-mode` (`DedicatedServerProperties.onlineMode`): feeds the
    /// status `enforcesSecureChat` conjunction.
    pub online_mode: bool,
    /// `enforce-secure-profile` (`DedicatedServerProperties.java:175`):
    /// feeds the status `enforcesSecureChat` conjunction. LIMIT: vanilla's
    /// third conjunct (`canValidateProfileKeys`) has no SmolMC counterpart.
    pub enforce_secure_profile: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            max_players: 20,
            motd: "A Minecraft Server".into(),
            enable_status: true,
            compression_threshold: 256,
            allow_flight: false,
            view_distance: LIBRARY_VIEW_DISTANCE,
            simulation_distance: LIBRARY_VIEW_DISTANCE,
            hardcore: false,
            online_mode: true,
            enforce_secure_profile: true,
        }
    }
}

/// The library (embedded and test harness) default view and simulation
/// distance. Only the server binary reads `server.properties`, whose
/// default is vanilla's 10; the library keeps SmolMC's accepted M1-M4B
/// arena radius.
pub const LIBRARY_VIEW_DISTANCE: i32 = 2;

/// `DedicatedServer.isUnderSpawnProtection` state, shared by the command
/// core (operators, `/setworldspawn`) and the world tasks. The common case
/// (radius 0 or no operators) costs two relaxed loads and takes no lock.
pub struct SpawnProtection {
    /// `spawn-protection`; 0 (the library default) disables protection.
    radius: AtomicI32,
    /// The overworld respawn x and z (`LevelData.getRespawnData`).
    spawn: AtomicU64,
    ops: Arc<crate::commands::ops::Operators>,
}

impl SpawnProtection {
    pub fn new(ops: Arc<crate::commands::ops::Operators>) -> Self {
        Self {
            radius: AtomicI32::new(0),
            spawn: AtomicU64::new(0),
            ops,
        }
    }

    pub fn set_radius(&self, radius: i32) {
        self.radius.store(radius, Relaxed);
    }

    pub fn radius(&self) -> i32 {
        self.radius.load(Relaxed)
    }

    pub fn set_spawn(&self, x: i32, z: i32) {
        self.spawn
            .store((u64::from(x as u32) << 32) | u64::from(z as u32), Relaxed);
    }

    /// `isUnderSpawnProtection(level, pos, player)`: an empty operator list,
    /// an operator (any level), a radius <= 0 or a Chebyshev x/z distance
    /// above the radius from the respawn position is unprotected. SmolMC
    /// worlds are all overworld-type respawn dimensions.
    pub fn protects(&self, uuid: [u8; 16], pos: [i32; 3]) -> bool {
        let radius = self.radius.load(Relaxed);
        if radius <= 0 || self.ops.count() == 0 {
            return false;
        }
        let spawn = self.spawn.load(Relaxed);
        let (sx, sz) = ((spawn >> 32) as u32 as i32, spawn as u32 as i32);
        let dist = (i64::from(pos[0]) - i64::from(sx))
            .abs()
            .max((i64::from(pos[2]) - i64::from(sz)).abs());
        dist <= i64::from(radius) && !self.ops.is_op(uuid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_properties_syntax() {
        let p = Properties::parse(
            "# comment\n! bang\n  motd = Hello\\u0020World \\\n   again\r\nkey\\ with\\ spaces:v\\:1\nbare\nport 25566\n\ttabbed=x\\ty\n",
        );
        assert_eq!(p.get("motd"), Some("Hello World again"));
        assert_eq!(p.get("key with spaces"), Some("v:1"));
        assert_eq!(p.get("bare"), Some(""));
        assert_eq!(p.get("port"), Some("25566"));
        assert_eq!(p.get("tabbed"), Some("x\ty"));
        assert_eq!(p.keys().count(), 5);
    }

    #[test]
    fn store_escapes_and_sorts() {
        let mut p = Properties::default();
        p.set("b", " lead=x:y#z!w\\");
        p.set("a key", "v");
        let text = p.to_text(
            "Minecraft server properties",
            "Thu Jan 01 00:00:00 UTC 1970",
        );
        assert_eq!(
            text,
            "#Minecraft server properties\n#Thu Jan 01 00:00:00 UTC 1970\na\\ key=v\nb=\\ lead\\=x\\:y\\#z\\!w\\\\\n"
        );
        assert_eq!(Properties::parse(&text), p);
    }

    #[test]
    fn date_format() {
        assert_eq!(java_date(0), "Thu Jan 01 00:00:00 UTC 1970");
        assert_eq!(java_date(1_796_779_984), "Wed Dec 09 01:33:04 UTC 2026");
    }

    #[test]
    fn defaults_and_vanilla_parsing() {
        let p = ServerProperties::from_raw(Properties::default());
        assert_eq!(p.max_players, 20);
        assert_eq!(p.motd, "A Minecraft Server");
        assert_eq!(p.spawn_protection, 16);
        assert_eq!(p.raw.get("max-players"), Some("20"));
        assert_eq!(p.raw.get("white-list"), Some("false"));
        assert_eq!(p.raw.get("gamemode"), None);
        assert!(p.not_honoured().contains(&"level-seed"));
        let p = ServerProperties::from_raw(Properties::parse(
            "max-players=abc\ndifficulty=6\ngamemode=9\nop-permission-level=7\nmax-world-size=0\nwhite-list=YES\nhardcore=TRUE\ncustom-key=kept\nannounce-player-achievements=true\n",
        ));
        assert_eq!(p.max_players, 20);
        assert_eq!(p.raw.get("max-players"), Some("20"));
        assert_eq!(p.difficulty, 2);
        assert_eq!(p.raw.get("difficulty"), Some("normal"));
        assert_eq!(p.gamemode, Some(0));
        assert_eq!(p.op_permission_level, 4);
        assert_eq!(p.max_world_size, 1);
        assert_eq!(p.white_list, Some(false));
        assert!(p.hardcore);
        assert_eq!(p.raw.get("custom-key"), Some("kept"));
        assert_eq!(p.raw.get("announce-player-achievements"), None);
        assert!(p.not_honoured().contains(&"custom-key"));
        assert!(!p.not_honoured().contains(&"max-players"));
    }
}
