//! Server-wide scoreboard: objectives, scores, display slots, teams and
//! entity tags, with vanilla packet emission.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! `world/scores/Scoreboard.java` (storage, `getOrCreatePlayerScore`
//! sync rules, `resetSinglePlayerScore`, `removeObjective`, teams),
//! `server/ServerScoreboard.java` (tracked objectives, broadcast of
//! `ClientboundSetObjectivePacket`/`SetDisplayObjective`/`SetScore`/
//! `ResetScore`/`SetPlayerTeam`, start/stop tracking packets),
//! `server/players/PlayerList.java` `updateEntireScoreboard` (join sync),
//! `world/scores/criteria/ObjectiveCriteria.java`, `world/scores/Score.java`,
//! `world/scores/PlayerTeam.java`, `world/scores/Team.java`,
//! `world/scores/DisplaySlot.java`, `world/scores/TeamColor.java`,
//! `world/entity/Entity.java` (`addTag`/`removeTag`, 1024 tags).
//!
//! Storage: one `Mutex` per server, taken only by commands, joins, deaths
//! and criteria changes, never per tick or per packet. Objective and
//! holder names are interned into dense `u32` ids; scores live in one
//! open-addressed map keyed by `(objective, holder)` (16 bytes per score,
//! display/format overrides boxed out of line). Packets are produced only
//! when vanilla would send them and are queued in an outbox that the
//! caller flushes under the same lock, so every client sees changes in
//! commit order. Per-tick hooks (`vitals`) and the PvP team gate read
//! atomics only (`vitals_mask`, `PlayerCell::team`).
use super::ops::{Operators, Session};
use super::snbt::Tag;
use smolmc_protocol_777::login::Encoder;
use smolmc_protocol_777::text::{Arg, Click, Color, Component, Hover};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

// `network/protocol/game/GameProtocols.java` clientbound ids (protocol 777,
// `vanilla_likeness/generated/ids.rs`).
const SET_OBJECTIVE: i32 = 0x6c;
const SET_DISPLAY_OBJECTIVE: i32 = 0x64;
const SET_SCORE: i32 = 0x70;
const RESET_SCORE: i32 = 0x50;
const SET_PLAYER_TEAM: i32 = 0x6f;

/// `DisplaySlot` serialized names in id order.
pub const SLOTS: [&str; 19] = [
    "list",
    "sidebar",
    "below_name",
    "sidebar.team.black",
    "sidebar.team.dark_blue",
    "sidebar.team.dark_green",
    "sidebar.team.dark_aqua",
    "sidebar.team.dark_red",
    "sidebar.team.dark_purple",
    "sidebar.team.gold",
    "sidebar.team.gray",
    "sidebar.team.dark_gray",
    "sidebar.team.blue",
    "sidebar.team.green",
    "sidebar.team.aqua",
    "sidebar.team.red",
    "sidebar.team.light_purple",
    "sidebar.team.yellow",
    "sidebar.team.white",
];

/// `TeamColor` serialized names in id order.
pub const COLORS: [&str; 16] = [
    "black",
    "dark_blue",
    "dark_green",
    "dark_aqua",
    "dark_red",
    "dark_purple",
    "gold",
    "gray",
    "dark_gray",
    "blue",
    "green",
    "aqua",
    "red",
    "light_purple",
    "yellow",
    "white",
];

/// `TeamColor.textColor()` for id `i`.
pub fn team_text_color(i: u8) -> Color {
    [
        Color::Black,
        Color::DarkBlue,
        Color::DarkGreen,
        Color::DarkAqua,
        Color::DarkRed,
        Color::DarkPurple,
        Color::Gold,
        Color::Gray,
        Color::DarkGray,
        Color::Blue,
        Color::Green,
        Color::Aqua,
        Color::Red,
        Color::LightPurple,
        Color::Yellow,
        Color::White,
    ][usize::from(i & 15)]
}

/// `TeamColor` id of a legacy colour (the `team_color` argument).
pub fn team_color_id(c: Color) -> Option<u8> {
    Some(match c {
        Color::Black => 0,
        Color::DarkBlue => 1,
        Color::DarkGreen => 2,
        Color::DarkAqua => 3,
        Color::DarkRed => 4,
        Color::DarkPurple => 5,
        Color::Gold => 6,
        Color::Gray => 7,
        Color::DarkGray => 8,
        Color::Blue => 9,
        Color::Green => 10,
        Color::Aqua => 11,
        Color::Red => 12,
        Color::LightPurple => 13,
        Color::Yellow => 14,
        Color::White => 15,
        Color::Rgb(_) => return None,
    })
}

/// `Entity.MAX_ENTITY_TAG_COUNT`.
pub const MAX_TAGS: usize = 1024;

// ---------------------------------------------------------------------------
// Criteria (`ObjectiveCriteria`)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Criteria {
    Dummy,
    Trigger,
    DeathCount,
    PlayerKillCount,
    TotalKillCount,
    Health,
    Food,
    Air,
    Armor,
    Xp,
    Level,
    TeamKill(u8),
    KilledByTeam(u8),
    /// A `<stat type>:<stat>` criterion (no SmolMC statistics feed it).
    Stat,
}

/// Bits of [`Board::vitals_mask`]: criteria `ServerPlayer.doTick` updates.
pub const VITAL_HEALTH: u32 = 1;
pub const VITAL_FOOD: u32 = 2;
pub const VITAL_AIR: u32 = 4;
pub const VITAL_ARMOR: u32 = 8;
pub const VITAL_XP: u32 = 16;
pub const VITAL_LEVEL: u32 = 32;

impl Criteria {
    /// `ObjectiveCriteria.byName`: the registered custom criteria, the
    /// per-colour team criteria, then `<stat type>:<value>` with both parts
    /// read by `Identifier.bySeparator(.., '.')` and checked against the
    /// stat type's registry (`stats/Stats.java`).
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "dummy" => Self::Dummy,
            "trigger" => Self::Trigger,
            "deathCount" => Self::DeathCount,
            "playerKillCount" => Self::PlayerKillCount,
            "totalKillCount" => Self::TotalKillCount,
            "health" => Self::Health,
            "food" => Self::Food,
            "air" => Self::Air,
            "armor" => Self::Armor,
            "xp" => Self::Xp,
            "level" => Self::Level,
            _ => {
                if let Some(c) = name.strip_prefix("teamkill.") {
                    return COLORS
                        .iter()
                        .position(|n| *n == c)
                        .map(|i| Self::TeamKill(i as u8));
                }
                if let Some(c) = name.strip_prefix("killedByTeam.") {
                    return COLORS
                        .iter()
                        .position(|n| *n == c)
                        .map(|i| Self::KilledByTeam(i as u8));
                }
                let (ty, value) = name.split_once(':')?;
                let ty = dotted_id(ty)?;
                let value = dotted_id(value)?;
                let path = value.strip_prefix("minecraft:")?;
                use super::registries::{BLOCKS, ENTITY_TYPES, ITEMS};
                let known = match ty.as_str() {
                    "minecraft:mined" => BLOCKS.contains(&path),
                    "minecraft:crafted"
                    | "minecraft:used"
                    | "minecraft:broken"
                    | "minecraft:picked_up"
                    | "minecraft:dropped" => ITEMS.contains(&path),
                    "minecraft:killed" | "minecraft:killed_by" => ENTITY_TYPES.contains(&path),
                    "minecraft:custom" => CUSTOM_STATS.contains(&path),
                    _ => false,
                };
                if !known {
                    return None;
                }
                Self::Stat
            }
        })
    }
    /// `ObjectiveCriteria.isReadOnly`.
    pub fn read_only(self) -> bool {
        matches!(
            self,
            Self::Health | Self::Food | Self::Air | Self::Armor | Self::Xp | Self::Level
        )
    }
    /// `getDefaultRenderType`: HEARTS (1) for health only.
    pub fn default_render(self) -> u8 {
        u8::from(self == Self::Health)
    }
    fn vital_bit(self) -> u32 {
        match self {
            Self::Health => VITAL_HEALTH,
            Self::Food => VITAL_FOOD,
            Self::Air => VITAL_AIR,
            Self::Armor => VITAL_ARMOR,
            Self::Xp => VITAL_XP,
            Self::Level => VITAL_LEVEL,
            _ => 0,
        }
    }
}

/// `Identifier.bySeparator(s, '.')` normalised to `namespace:path`.
fn dotted_id(s: &str) -> Option<String> {
    let (ns, path) = match s.split_once('.') {
        Some((ns, path)) => (if ns.is_empty() { "minecraft" } else { ns }, path),
        None => ("minecraft", s),
    };
    let ok_ns = ns
        .bytes()
        .all(|c| c.is_ascii_digit() || c.is_ascii_lowercase() || matches!(c, b'_' | b'.' | b'-'));
    let ok_path = path.bytes().all(|c| {
        c.is_ascii_digit() || c.is_ascii_lowercase() || matches!(c, b'_' | b'.' | b'-' | b'/')
    });
    (ok_ns && ok_path).then(|| format!("{ns}:{path}"))
}

/// `stats/Stats.java` `makeCustomStat` ids.
static CUSTOM_STATS: &[&str] = &[
    "leave_game",
    "play_time",
    "total_world_time",
    "time_since_death",
    "time_since_rest",
    "sneak_time",
    "walk_one_cm",
    "crouch_one_cm",
    "sprint_one_cm",
    "walk_on_water_one_cm",
    "fall_one_cm",
    "climb_one_cm",
    "fly_one_cm",
    "walk_under_water_one_cm",
    "minecart_one_cm",
    "boat_one_cm",
    "pig_one_cm",
    "happy_ghast_one_cm",
    "horse_one_cm",
    "aviate_one_cm",
    "swim_one_cm",
    "strider_one_cm",
    "nautilus_one_cm",
    "jump",
    "drop",
    "damage_dealt",
    "damage_dealt_absorbed",
    "damage_dealt_resisted",
    "damage_taken",
    "damage_blocked_by_shield",
    "damage_absorbed",
    "damage_resisted",
    "deaths",
    "mob_kills",
    "animals_bred",
    "player_kills",
    "fish_caught",
    "talked_to_villager",
    "traded_with_villager",
    "eat_cake_slice",
    "fill_cauldron",
    "use_cauldron",
    "clean_armor",
    "clean_banner",
    "clean_shulker_box",
    "interact_with_brewingstand",
    "interact_with_beacon",
    "inspect_dropper",
    "inspect_hopper",
    "inspect_dispenser",
    "play_noteblock",
    "tune_noteblock",
    "pot_flower",
    "trigger_trapped_chest",
    "open_enderchest",
    "enchant_item",
    "play_record",
    "interact_with_furnace",
    "interact_with_crafting_table",
    "open_chest",
    "sleep_in_bed",
    "sleep_in_straw_bed",
    "open_shulker_box",
    "open_barrel",
    "interact_with_blast_furnace",
    "interact_with_smoker",
    "interact_with_lectern",
    "interact_with_campfire",
    "interact_with_cartography_table",
    "interact_with_loom",
    "interact_with_stonecutter",
    "bell_ring",
    "raid_trigger",
    "raid_win",
    "interact_with_anvil",
    "interact_with_grindstone",
    "target_hit",
    "interact_with_smithing_table",
];

/// Persistent per-player statistics served on `REQUEST_STATS` and surviving
/// reconnects. Vanilla keeps these in the `ServerStatsCounter` stored with
/// the player's save data (`stats/Stats.java`, `Player.doLoad`/`doSave`),
/// so they outlive a connection. SmolMC stores the player-kill and death
/// counters here (keyed by player name, server-wide) because the
/// per-connection `gameplay::State` is rebuilt on every join and the
/// connection uuid is not stable across a reconnect. Only the two counters
/// the `die` path awards are tracked; damage-mitigation counters need the
/// damage pipeline and are not recorded.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerStats {
    pub deaths: i32,
    pub player_kills: i32,
}

/// `ServerPlayer.lastRecorded*`: the values the criteria last saw, kept
/// per player and compared every tick (no lock, no allocation); only a
/// change for a criterion that has objectives reaches the scoreboard.
#[derive(Clone, Copy, Debug)]
pub struct VitalRecord {
    health: f32,
    food: i32,
    air: i32,
    armor: i32,
}

impl Default for VitalRecord {
    fn default() -> Self {
        Self {
            health: f32::MIN,
            food: i32::MIN,
            air: i32::MIN,
            armor: i32::MIN,
        }
    }
}

impl VitalRecord {
    /// `ServerPlayer.doTick` 781-798: records the current health plus
    /// absorption, food, air and armor value and returns the criteria
    /// updates (`Mth.ceil`) that `mask` asks for, in vanilla order.
    pub fn record(
        &mut self,
        health_and_absorption: f32,
        food: i32,
        air: i32,
        armor: i32,
        mask: u32,
    ) -> ([(Criteria, i32); 4], usize) {
        let mut out = [(Criteria::Dummy, 0); 4];
        let mut n = 0;
        let mut push = |bit: u32, c: Criteria, v: i32| {
            if mask & bit != 0 {
                out[n] = (c, v);
                n += 1;
            }
        };
        if health_and_absorption != self.health {
            self.health = health_and_absorption;
            push(
                VITAL_HEALTH,
                Criteria::Health,
                health_and_absorption.ceil() as i32,
            );
        }
        if food != self.food {
            self.food = food;
            push(VITAL_FOOD, Criteria::Food, food);
        }
        if air != self.air {
            self.air = air;
            push(VITAL_AIR, Criteria::Air, air);
        }
        if armor != self.armor {
            self.armor = armor;
            push(VITAL_ARMOR, Criteria::Armor, armor);
        }
        (out, n)
    }
}

// ---------------------------------------------------------------------------
// Values
// ---------------------------------------------------------------------------

/// `NumberFormat` with its network payload (`NumberFormatTypes`: registry
/// ids blank 0, styled 1, fixed 2).
#[derive(Clone, Debug, PartialEq)]
pub enum NumFormat {
    Blank,
    /// `Style.Serializer.TRUSTED_STREAM_CODEC` NBT.
    Styled(Box<[u8]>),
    /// `ComponentSerialization.TRUSTED_STREAM_CODEC` NBT.
    Fixed(Box<[u8]>),
}

fn write_format(e: &mut Encoder, f: Option<&NumFormat>) {
    match f {
        None => e.boolean(false),
        Some(f) => {
            e.boolean(true);
            match f {
                NumFormat::Blank => e.varint(0),
                NumFormat::Styled(b) => {
                    e.varint(1);
                    e.raw(b);
                }
                NumFormat::Fixed(b) => {
                    e.varint(2);
                    e.raw(b);
                }
            }
        }
    }
}

pub struct Objective {
    pub name: Box<str>,
    pub criteria: Criteria,
    /// Network NBT of `displayName`.
    pub display: Box<[u8]>,
    /// `RenderType` ordinal: 0 integer, 1 hearts.
    pub render: u8,
    pub auto_update: bool,
    pub format: Option<NumFormat>,
    tracked: bool,
}

#[derive(Default)]
struct ScoreExtra {
    display: Option<Box<[u8]>>,
    format: Option<NumFormat>,
}

/// `Score`: 16 bytes, overrides out of line.
struct Score {
    value: i32,
    locked: bool,
    extra: Option<Box<ScoreExtra>>,
}

impl Score {
    fn display(&self) -> Option<&[u8]> {
        self.extra.as_ref().and_then(|e| e.display.as_deref())
    }
    fn format(&self) -> Option<&NumFormat> {
        self.extra.as_ref().and_then(|e| e.format.as_ref())
    }
    fn extra(&mut self) -> &mut ScoreExtra {
        self.extra.get_or_insert_with(Box::default)
    }
}

struct Holder {
    name: Box<str>,
    /// Present in vanilla's `playerScores` (tracked holder).
    live: bool,
    /// Scores this holder has.
    count: u32,
}

pub struct Team {
    pub name: Box<str>,
    /// Never reused; published in [`PlayerCell::team`].
    uid: u32,
    pub display: Box<[u8]>,
    pub prefix: Box<[u8]>,
    pub suffix: Box<[u8]>,
    pub friendly_fire: bool,
    pub see_invisibles: bool,
    /// `Team.Visibility` id.
    pub nametag: u8,
    pub death_message: u8,
    /// `Team.CollisionRule` id.
    pub collision: u8,
    pub color: Option<u8>,
    /// Members in insertion order (`PlayerTeam.players`).
    pub members: Vec<Box<str>>,
}

impl Team {
    /// `PlayerTeam.packOptions`.
    pub fn options(&self) -> u8 {
        u8::from(self.friendly_fire) | (u8::from(self.see_invisibles) << 1)
    }
    fn word(&self) -> u64 {
        (u64::from(self.uid) << 32)
            | u64::from(self.options())
            | (u64::from(self.collision) << 8)
            | (u64::from(self.nametag) << 12)
    }
    /// `PlayerTeam.getFormattedDisplayName`: the display name with the
    /// name as insertion and hover, in square brackets, in the team colour.
    pub fn formatted(&self) -> Component {
        let inner = restyle(&self.display, &self.name, true);
        let c = Component::translatable("chat.square_brackets", vec![Arg::Text(inner)]);
        match self.color {
            Some(i) => c.color(team_text_color(i)),
            None => c,
        }
    }
}

/// `PlayerCell::team` word helpers: team uid in the high half, option
/// bits (1 friendly fire, 2 see invisibles) and rules in the low half.
pub mod word {
    /// `Player.canHarmPlayer`: no own team, another team, or friendly fire.
    pub fn can_harm(attacker: u64, victim: u64) -> bool {
        let team = attacker >> 32;
        team == 0 || team != victim >> 32 || attacker & 1 != 0
    }
    /// `Entity.isAlliedTo` for two players.
    pub fn allied(a: u64, b: u64) -> bool {
        a >> 32 != 0 && a >> 32 == b >> 32
    }
}

// ---------------------------------------------------------------------------
// NBT helpers (network form)
// ---------------------------------------------------------------------------

/// Literal text in network NBT (`Component.literal`, a string tag).
pub fn literal_nbt(text: &str) -> Box<[u8]> {
    Tag::String(text.to_owned()).encode().into()
}

/// Normalises a component argument the way `ComponentSerialization`
/// re-encodes it: a compound holding only `text` is the plain string.
pub fn normalize_component(raw: &[u8]) -> Box<[u8]> {
    match decode(raw) {
        Some(Tag::Compound(kv)) if kv.len() == 1 && kv[0].0 == "text" => match &kv[0].1 {
            Tag::String(s) => literal_nbt(s),
            _ => raw.into(),
        },
        _ => raw.into(),
    }
}

/// `component.copy().withStyle(hover = show_text(name)[, insertion = name])`.
fn restyle(raw: &[u8], name: &str, insertion: bool) -> Component {
    let mut extra: Vec<(String, Tag)> = vec![(
        "hover_event".into(),
        Tag::Compound(vec![
            ("action".into(), Tag::String("show_text".into())),
            ("value".into(), Tag::String(name.to_owned())),
        ]),
    )];
    if insertion {
        extra.push(("insertion".into(), Tag::String(name.to_owned())));
    }
    let root = match decode(raw) {
        Some(Tag::String(s)) => {
            let mut kv = vec![("text".to_owned(), Tag::String(s))];
            kv.extend(extra);
            Tag::Compound(kv)
        }
        Some(Tag::Compound(mut kv)) => {
            for (k, v) in extra {
                match kv.iter_mut().find(|(key, _)| *key == k) {
                    Some(slot) => slot.1 = v,
                    None => kv.push((k, v)),
                }
            }
            Tag::Compound(kv)
        }
        Some(Tag::List(mut items)) if !items.is_empty() => {
            let first = items.remove(0);
            let mut kv = match first {
                Tag::Compound(kv) => kv,
                Tag::String(s) => vec![("text".to_owned(), Tag::String(s))],
                other => vec![("text".to_owned(), other)],
            };
            if !items.is_empty() {
                match kv.iter_mut().find(|(key, _)| key == "extra") {
                    Some((_, Tag::List(old))) => old.extend(items),
                    _ => kv.push(("extra".into(), Tag::List(items))),
                }
            }
            for (k, v) in extra {
                match kv.iter_mut().find(|(key, _)| *key == k) {
                    Some(slot) => slot.1 = v,
                    None => kv.push((k, v)),
                }
            }
            Tag::Compound(kv)
        }
        _ => return Component::raw(raw.into()),
    };
    Component::raw(root.encode().into())
}

/// Decodes one anonymous network NBT tag.
fn decode(raw: &[u8]) -> Option<Tag> {
    let (&id, rest) = raw.split_first()?;
    let mut r = rest;
    let tag = payload(id, &mut r, 0)?;
    r.is_empty().then_some(tag)
}

fn take<'a>(r: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    if r.len() < n {
        return None;
    }
    let (a, b) = r.split_at(n);
    *r = b;
    Some(a)
}

fn mutf8(r: &mut &[u8]) -> Option<String> {
    let n = u16::from_be_bytes(take(r, 2)?.try_into().ok()?) as usize;
    let bytes = take(r, n)?;
    // Component text from commands is plain UTF-8 except for NUL and
    // supplementary characters, which SmolMC's encoder writes the same way.
    String::from_utf8(bytes.to_vec()).ok()
}

fn payload(id: u8, r: &mut &[u8], depth: u32) -> Option<Tag> {
    if depth > 512 {
        return None;
    }
    let be4 = |r: &mut &[u8]| -> Option<[u8; 4]> { take(r, 4)?.try_into().ok() };
    let be8 = |r: &mut &[u8]| -> Option<[u8; 8]> { take(r, 8)?.try_into().ok() };
    Some(match id {
        1 => Tag::Byte(take(r, 1)?[0] as i8),
        2 => Tag::Short(i16::from_be_bytes(take(r, 2)?.try_into().ok()?)),
        3 => Tag::Int(i32::from_be_bytes(be4(r)?)),
        4 => Tag::Long(i64::from_be_bytes(be8(r)?)),
        5 => Tag::Float(f32::from_be_bytes(be4(r)?)),
        6 => Tag::Double(f64::from_be_bytes(be8(r)?)),
        7 => {
            let n = i32::from_be_bytes(be4(r)?).max(0) as usize;
            Tag::ByteArray(take(r, n)?.iter().map(|b| *b as i8).collect())
        }
        8 => Tag::String(mutf8(r)?),
        9 => {
            let ty = take(r, 1)?[0];
            let n = i32::from_be_bytes(be4(r)?).max(0) as usize;
            let mut items = Vec::with_capacity(n.min(64));
            for _ in 0..n {
                let mut item = payload(ty, r, depth + 1)?;
                // Unwrap `{"": value}` entries of heterogeneous lists.
                if let Tag::Compound(kv) = &mut item
                    && kv.len() == 1
                    && kv[0].0.is_empty()
                {
                    item = kv.pop().map(|(_, v)| v)?;
                }
                items.push(item);
            }
            Tag::List(items)
        }
        10 => {
            let mut kv = Vec::new();
            loop {
                let ty = take(r, 1)?[0];
                if ty == 0 {
                    break;
                }
                let key = mutf8(r)?;
                kv.push((key, payload(ty, r, depth + 1)?));
            }
            Tag::Compound(kv)
        }
        11 => {
            let n = i32::from_be_bytes(be4(r)?).max(0) as usize;
            let mut v = Vec::with_capacity(n.min(1024));
            for _ in 0..n {
                v.push(i32::from_be_bytes(be4(r)?));
            }
            Tag::IntArray(v)
        }
        12 => {
            let n = i32::from_be_bytes(be4(r)?).max(0) as usize;
            let mut v = Vec::with_capacity(n.min(1024));
            for _ in 0..n {
                v.push(i64::from_be_bytes(be8(r)?));
            }
            Tag::LongArray(v)
        }
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// Score map key hashing
// ---------------------------------------------------------------------------

/// SplitMix-style mixer for the packed `(objective, holder)` key.
#[derive(Default)]
struct KeyHasher(u64);

impl Hasher for KeyHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(self.0 ^ u64::from(b));
        }
    }
    fn write_u64(&mut self, v: u64) {
        let mut x = v ^ (v >> 31);
        x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x ^= x >> 27;
        x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
        self.0 = x ^ (x >> 31);
    }
}

type ScoreMap = HashMap<u64, Score, BuildHasherDefault<KeyHasher>>;

fn key(objective: u32, holder: u32) -> u64 {
    (u64::from(objective) << 32) | u64::from(holder)
}

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

/// A handle on one score, `Scoreboard.getOrCreatePlayerScore`'s
/// `ScoreAccess` (with its `requiresSync` flag).
#[derive(Clone, Copy, Debug)]
pub struct Access {
    pub objective: u32,
    pub holder: u32,
    fresh: bool,
    writable: bool,
}

/// A holder resolved by a command: a name, and the online player it names
/// (for display names).
#[derive(Clone, Debug)]
pub struct HolderRef {
    pub name: Arc<str>,
    pub player: Option<[u8; 16]>,
}

impl HolderRef {
    pub fn name_only(name: &str) -> Self {
        Self {
            name: Arc::from(name),
            player: None,
        }
    }
}

#[derive(Default)]
pub struct State {
    objectives: Vec<Option<Objective>>,
    objective_ids: HashMap<Box<str>, u32>,
    objective_free: Vec<u32>,
    /// Objective ids in creation order (`getObjectives`).
    objective_order: Vec<u32>,
    holders: Vec<Holder>,
    holder_ids: HashMap<Box<str>, u32>,
    holder_free: Vec<u32>,
    /// Live holder ids in creation order (`getTrackedPlayers`).
    holder_order: Vec<u32>,
    scores: ScoreMap,
    slots: [Option<u32>; 19],
    teams: Vec<Option<Team>>,
    team_ids: HashMap<Box<str>, u32>,
    team_free: Vec<u32>,
    team_order: Vec<u32>,
    team_of: HashMap<Box<str>, u32>,
    next_team_uid: u32,
    tags: HashMap<[u8; 16], Vec<Box<str>>>,
    /// Persistent per-player statistics (`PlayerStats`) keyed by player name,
    /// surviving reconnects and served on `REQUEST_STATS`. Keyed by name (like
    /// the interned score holders) because the connection uuid is not stable
    /// across a reconnect.
    stats: HashMap<Box<str>, PlayerStats>,
    /// Packets for every online player, flushed under the lock.
    outbox: Vec<Vec<u8>>,
    /// Player names whose [`PlayerCell::team`] word must be republished.
    cells: Vec<Box<str>>,
    /// Set on every change `ServerScoreboard.setDirty` would mark.
    dirty: bool,
}

impl State {
    // ---- objectives ---------------------------------------------------

    pub fn objective_id(&self, name: &str) -> Option<u32> {
        self.objective_ids.get(name).copied()
    }
    pub fn objective(&self, id: u32) -> &Objective {
        self.objectives[id as usize]
            .as_ref()
            .expect("live objective")
    }
    fn objective_mut(&mut self, id: u32) -> &mut Objective {
        self.objectives[id as usize]
            .as_mut()
            .expect("live objective")
    }
    pub fn objective_count(&self) -> usize {
        self.objective_order.len()
    }
    pub fn objective_ids(&self) -> &[u32] {
        &self.objective_order
    }

    /// `Scoreboard.addObjective` (+ `onObjectiveAdded`).
    pub fn add_objective(
        &mut self,
        name: &str,
        criteria: Criteria,
        display: Box<[u8]>,
        render: u8,
    ) -> u32 {
        let o = Objective {
            name: name.into(),
            criteria,
            display,
            render,
            auto_update: false,
            format: None,
            tracked: false,
        };
        let id = match self.objective_free.pop() {
            Some(id) => {
                self.objectives[id as usize] = Some(o);
                id
            }
            None => {
                self.objectives.push(Some(o));
                (self.objectives.len() - 1) as u32
            }
        };
        self.objective_ids.insert(name.into(), id);
        self.objective_order.push(id);
        self.dirty = true;
        id
    }

    /// `Objective.getFormattedDisplayName`.
    pub fn objective_formatted(&self, id: u32) -> Component {
        let o = self.objective(id);
        Component::translatable(
            "chat.square_brackets",
            vec![Arg::Text(restyle(&o.display, &o.name, false))],
        )
    }
    /// `Objective.getDisplayName`.
    pub fn objective_display(&self, id: u32) -> Component {
        Component::raw(self.objective(id).display.clone())
    }

    fn objective_packet(&self, id: u32, method: u8) -> Vec<u8> {
        let o = self.objective(id);
        let mut e = Encoder::with_capacity(SET_OBJECTIVE, 32 + o.name.len() + o.display.len());
        e.string(&o.name);
        e.byte(method);
        if method == 0 || method == 2 {
            e.raw(&o.display);
            e.varint(i32::from(o.render));
            write_format(&mut e, o.format.as_ref());
        }
        e.finish()
    }

    fn display_packet(slot: usize, name: &str) -> Vec<u8> {
        let mut e = Encoder::with_capacity(SET_DISPLAY_OBJECTIVE, 8 + name.len());
        e.varint(slot as i32);
        e.string(name);
        e.finish()
    }

    /// `ServerScoreboard.onObjectiveChanged`.
    fn objective_changed(&mut self, id: u32) {
        if self.objective(id).tracked {
            let p = self.objective_packet(id, 2);
            self.outbox.push(p);
        }
        self.dirty = true;
    }
    pub fn set_objective_display(&mut self, id: u32, display: Box<[u8]>) {
        self.objective_mut(id).display = display;
        self.objective_changed(id);
    }
    pub fn set_render(&mut self, id: u32, render: u8) {
        self.objective_mut(id).render = render;
        self.objective_changed(id);
    }
    pub fn set_auto_update(&mut self, id: u32, value: bool) {
        self.objective_mut(id).auto_update = value;
        self.objective_changed(id);
    }
    pub fn set_objective_format(&mut self, id: u32, format: Option<NumFormat>) {
        self.objective_mut(id).format = format;
        self.objective_changed(id);
    }

    /// `ServerScoreboard.getStartTrackingPackets`.
    fn start_tracking_packets(&self, id: u32, out: &mut Vec<Vec<u8>>) {
        out.push(self.objective_packet(id, 0));
        let name = &*self.objective(id).name;
        for (slot, shown) in self.slots.iter().enumerate() {
            if *shown == Some(id) {
                out.push(Self::display_packet(slot, name));
            }
        }
        for &h in &self.holder_order {
            if let Some(s) = self.scores.get(&key(id, h)) {
                out.push(self.score_packet(id, h, s));
            }
        }
    }

    fn start_tracking(&mut self, id: u32) {
        let mut out = std::mem::take(&mut self.outbox);
        self.start_tracking_packets(id, &mut out);
        self.outbox = out;
        self.objective_mut(id).tracked = true;
    }

    /// `ServerScoreboard.stopTrackingObjective`.
    fn stop_tracking(&mut self, id: u32) {
        let p = self.objective_packet(id, 1);
        self.outbox.push(p);
        let name = self.objective(id).name.clone();
        for slot in 0..SLOTS.len() {
            if self.slots[slot] == Some(id) {
                self.outbox.push(Self::display_packet(slot, &name));
            }
        }
        self.objective_mut(id).tracked = false;
    }

    fn slot_count(&self, id: u32) -> usize {
        self.slots.iter().filter(|s| **s == Some(id)).count()
    }

    pub fn display_slot(&self, slot: usize) -> Option<u32> {
        self.slots[slot]
    }

    /// `ServerScoreboard.setDisplayObjective`.
    pub fn set_display(&mut self, slot: usize, objective: Option<u32>) {
        let old = self.slots[slot];
        self.slots[slot] = objective;
        if let Some(old) = old
            && old_differs(old, objective)
        {
            if self.slot_count(old) > 0 {
                let name = objective.map_or("", |o| &*self.objective(o).name);
                let p = Self::display_packet(slot, name);
                self.outbox.push(p);
            } else {
                self.stop_tracking(old);
            }
        }
        if let Some(o) = objective {
            if self.objective(o).tracked {
                let p = Self::display_packet(slot, &self.objective(o).name);
                self.outbox.push(p);
            } else {
                self.start_tracking(o);
            }
        }
        self.dirty = true;
    }

    /// `Scoreboard.removeObjective` (+ `ServerScoreboard.onObjectiveRemoved`).
    pub fn remove_objective(&mut self, id: u32) {
        let name = self.objective(id).name.clone();
        self.objective_ids.remove(&name);
        for slot in 0..SLOTS.len() {
            if self.slots[slot] == Some(id) {
                self.set_display(slot, None);
            }
        }
        // `playerScore.remove(objective)`: no events, holders stay tracked.
        for i in 0..self.holder_order.len() {
            let h = self.holder_order[i];
            if self.scores.remove(&key(id, h)).is_some() {
                self.holders[h as usize].count -= 1;
            }
        }
        if self.objective(id).tracked {
            self.stop_tracking(id);
        }
        self.objective_order.retain(|&o| o != id);
        self.objectives[id as usize] = None;
        self.objective_free.push(id);
        self.dirty = true;
    }

    /// Vital criteria present (`Board::vitals_mask`).
    fn vital_mask(&self) -> u32 {
        self.objective_order
            .iter()
            .map(|&o| self.objective(o).criteria.vital_bit())
            .fold(0, |a, b| a | b)
    }

    // ---- holders and scores -------------------------------------------

    pub fn holder_id(&self, name: &str) -> Option<u32> {
        self.holder_ids.get(name).copied()
    }
    pub fn holder_name(&self, id: u32) -> &str {
        &self.holders[id as usize].name
    }
    /// `getTrackedPlayers` names.
    pub fn tracked_holders(&self) -> Vec<Arc<str>> {
        self.holder_order
            .iter()
            .map(|&h| Arc::from(&*self.holders[h as usize].name))
            .collect()
    }

    fn intern(&mut self, name: &str) -> u32 {
        if let Some(&id) = self.holder_ids.get(name) {
            let h = &mut self.holders[id as usize];
            if !h.live {
                h.live = true;
                self.holder_order.push(id);
            }
            return id;
        }
        let holder = Holder {
            name: name.into(),
            live: true,
            count: 0,
        };
        let id = match self.holder_free.pop() {
            Some(id) => {
                self.holders[id as usize] = holder;
                id
            }
            None => {
                self.holders.push(holder);
                (self.holders.len() - 1) as u32
            }
        };
        self.holder_ids.insert(name.into(), id);
        self.holder_order.push(id);
        id
    }

    /// Drops holder `id` from `playerScores` (its scores must be gone).
    fn drop_holder(&mut self, id: u32) {
        let h = &mut self.holders[id as usize];
        h.live = false;
        h.count = 0;
        let name = std::mem::take(&mut h.name);
        self.holder_ids.remove(&name);
        self.holder_order.retain(|&x| x != id);
        self.holder_free.push(id);
    }

    /// `getPlayerScoreInfo`: (value, locked).
    pub fn score(&self, holder: &str, objective: u32) -> Option<(i32, bool)> {
        let h = self.holder_id(holder)?;
        self.scores
            .get(&key(objective, h))
            .map(|s| (s.value, s.locked))
    }

    /// `getOrCreatePlayerScore(holder, objective, forceWritable)`.
    pub fn access(&mut self, holder: &str, objective: u32, force_writable: bool) -> Access {
        let h = self.intern(holder);
        let k = key(objective, h);
        let fresh = !self.scores.contains_key(&k);
        if fresh {
            self.scores.insert(
                k,
                Score {
                    value: 0,
                    locked: true,
                    extra: None,
                },
            );
            self.holders[h as usize].count += 1;
        }
        Access {
            objective,
            holder: h,
            fresh,
            writable: force_writable || !self.objective(objective).criteria.read_only(),
        }
    }

    pub fn get(&self, a: &Access) -> i32 {
        self.scores[&key(a.objective, a.holder)].value
    }
    pub fn locked(&self, a: &Access) -> bool {
        self.scores[&key(a.objective, a.holder)].locked
    }
    pub fn writable(&self, a: &Access) -> bool {
        a.writable
    }

    fn score_packet(&self, o: u32, h: u32, s: &Score) -> Vec<u8> {
        let owner = &*self.holders[h as usize].name;
        let objective = &*self.objective(o).name;
        let mut e = Encoder::with_capacity(SET_SCORE, 24 + owner.len() + objective.len());
        e.string(owner);
        e.string(objective);
        e.varint(s.value);
        match s.display() {
            Some(d) => {
                e.boolean(true);
                e.raw(d);
            }
            None => e.boolean(false),
        }
        write_format(&mut e, s.format());
        e.finish()
    }

    /// `sendScoreToPlayers`: `onScoreChanged` (+ clears `requiresSync`).
    fn sync(&mut self, a: &mut Access) {
        if self.objective(a.objective).tracked {
            let s = &self.scores[&key(a.objective, a.holder)];
            let p = self.score_packet(a.objective, a.holder, s);
            self.outbox.push(p);
        }
        self.dirty = true;
        a.fresh = false;
    }

    /// `ScoreAccess.set`. `holder_display` is the holder's
    /// `getDisplayName()` (players only), used with `displayAutoUpdate`.
    /// Returns false for a read-only score (`IllegalStateException`).
    pub fn set(&mut self, a: &mut Access, value: i32, holder_display: Option<&[u8]>) -> bool {
        if !a.writable {
            return false;
        }
        let auto = self.objective(a.objective).auto_update;
        let s = self.scores.get_mut(&key(a.objective, a.holder)).unwrap();
        let mut changed = a.fresh;
        if auto
            && let Some(d) = holder_display
            && s.display() != Some(d)
        {
            s.extra().display = Some(d.into());
            changed = true;
        }
        if value != s.value {
            s.value = value;
            changed = true;
        }
        if changed {
            self.sync(a);
        }
        true
    }

    /// `ScoreAccess.display`.
    pub fn set_score_display(&mut self, a: &mut Access, display: Option<Box<[u8]>>) {
        let s = self.scores.get_mut(&key(a.objective, a.holder)).unwrap();
        if a.fresh || s.display() != display.as_deref() {
            s.extra().display = display;
            self.sync(a);
        }
    }

    /// `ScoreAccess.numberFormatOverride` (always syncs).
    pub fn set_score_format(&mut self, a: &mut Access, format: Option<NumFormat>) {
        let s = self.scores.get_mut(&key(a.objective, a.holder)).unwrap();
        s.extra().format = format;
        self.sync(a);
    }

    /// `ScoreAccess.lock`/`unlock` (`setLocked`).
    pub fn set_locked(&mut self, a: &mut Access, locked: bool) {
        self.scores
            .get_mut(&key(a.objective, a.holder))
            .unwrap()
            .locked = locked;
        if a.fresh {
            self.sync(a);
        }
        self.dirty = true;
    }

    /// `ServerScoreboard.onPlayerRemoved`.
    fn player_removed(&mut self, name: &str) {
        if self
            .objective_order
            .iter()
            .any(|&o| self.objective(o).tracked)
        {
            self.outbox.push(reset_packet(name, None));
        }
        self.dirty = true;
    }

    /// `Scoreboard.resetAllPlayerScores`.
    pub fn reset_all(&mut self, holder: &str) {
        let Some(h) = self.holder_id(holder) else {
            return;
        };
        if !self.holders[h as usize].live {
            return;
        }
        for i in 0..self.objective_order.len() {
            let o = self.objective_order[i];
            self.scores.remove(&key(o, h));
        }
        self.drop_holder(h);
        self.player_removed(holder);
    }

    /// `Scoreboard.resetSinglePlayerScore`.
    pub fn reset_one(&mut self, holder: &str, objective: u32) {
        let Some(h) = self.holder_id(holder) else {
            return;
        };
        let removed = self.scores.remove(&key(objective, h)).is_some();
        if removed {
            self.holders[h as usize].count -= 1;
        }
        if self.holders[h as usize].count == 0 {
            self.drop_holder(h);
            self.player_removed(holder);
        } else if removed {
            if self.objective(objective).tracked {
                let p = reset_packet(holder, Some(&self.objective(objective).name));
                self.outbox.push(p);
            }
            self.dirty = true;
        }
    }

    /// `listPlayerScores(holder)`: (objective, value) in objective order.
    pub fn holder_scores(&self, holder: &str) -> Vec<(u32, i32)> {
        let Some(h) = self.holder_id(holder) else {
            return Vec::new();
        };
        self.objective_order
            .iter()
            .filter_map(|&o| self.scores.get(&key(o, h)).map(|s| (o, s.value)))
            .collect()
    }

    /// `forAllObjectives(criteria, holder, op)` (force-writable access).
    pub fn for_criteria(
        &mut self,
        criteria: Criteria,
        holder: &str,
        display: Option<&[u8]>,
        op: impl Fn(i32) -> i32,
    ) {
        for i in 0..self.objective_order.len() {
            let o = self.objective_order[i];
            if self.objective(o).criteria == criteria {
                let mut a = self.access(holder, o, true);
                let v = op(self.get(&a));
                self.set(&mut a, v, display);
            }
        }
    }

    // ---- teams --------------------------------------------------------

    pub fn team_id(&self, name: &str) -> Option<u32> {
        self.team_ids.get(name).copied()
    }
    pub fn team(&self, id: u32) -> &Team {
        self.teams[id as usize].as_ref().expect("live team")
    }
    pub fn team_mut(&mut self, id: u32) -> &mut Team {
        self.teams[id as usize].as_mut().expect("live team")
    }
    pub fn team_ids(&self) -> &[u32] {
        &self.team_order
    }
    pub fn team_count(&self) -> usize {
        self.team_order.len()
    }
    /// `getPlayersTeam`.
    pub fn team_of(&self, member: &str) -> Option<u32> {
        self.team_of.get(member).copied()
    }

    fn team_packet(&self, id: u32, method: u8, players: &[&str]) -> Vec<u8> {
        let t = self.team(id);
        let mut e = Encoder::with_capacity(SET_PLAYER_TEAM, 64 + t.name.len());
        e.string(&t.name);
        e.byte(method);
        if method == 0 || method == 2 {
            e.raw(&t.display);
            e.raw(&t.prefix);
            e.raw(&t.suffix);
            e.varint(i32::from(t.nametag));
            e.varint(i32::from(t.collision));
            match t.color {
                Some(c) => {
                    e.boolean(true);
                    e.varint(i32::from(c));
                }
                None => e.boolean(false),
            }
            e.byte(t.options());
        }
        if matches!(method, 0 | 3 | 4) {
            e.varint(players.len() as i32);
            for p in players {
                e.string(p);
            }
        }
        e.finish()
    }

    fn team_add_packet(&self, id: u32) -> Vec<u8> {
        let members: Vec<&str> = self.team(id).members.iter().map(|m| &**m).collect();
        self.team_packet(id, 0, &members)
    }

    /// `Scoreboard.addPlayerTeam` (+ `onTeamAdded`).
    pub fn add_team(&mut self, name: &str) -> u32 {
        self.next_team_uid += 1;
        let t = Team {
            name: name.into(),
            uid: self.next_team_uid,
            display: literal_nbt(name),
            prefix: literal_nbt(""),
            suffix: literal_nbt(""),
            friendly_fire: true,
            see_invisibles: true,
            nametag: 0,
            death_message: 0,
            collision: 0,
            color: None,
            members: Vec::new(),
        };
        let id = match self.team_free.pop() {
            Some(id) => {
                self.teams[id as usize] = Some(t);
                id
            }
            None => {
                self.teams.push(Some(t));
                (self.teams.len() - 1) as u32
            }
        };
        self.team_ids.insert(name.into(), id);
        self.team_order.push(id);
        let p = self.team_add_packet(id);
        self.outbox.push(p);
        self.dirty = true;
        id
    }

    /// `ServerScoreboard.onTeamChanged` after a `PlayerTeam` setter.
    pub fn team_changed(&mut self, id: u32) {
        let p = self.team_packet(id, 2, &[]);
        self.outbox.push(p);
        let members = self.team(id).members.clone();
        self.cells.extend(members);
        self.dirty = true;
    }

    /// `Scoreboard.removePlayerTeam` (+ `onTeamRemoved`).
    pub fn remove_team(&mut self, id: u32) {
        let t = self.teams[id as usize].take().expect("live team");
        self.team_ids.remove(&t.name);
        for m in &t.members {
            self.team_of.remove(m);
        }
        self.team_order.retain(|&x| x != id);
        self.team_free.push(id);
        let mut e = Encoder::with_capacity(SET_PLAYER_TEAM, 8 + t.name.len());
        e.string(&t.name);
        e.byte(1);
        self.outbox.push(e.finish());
        self.cells.extend(t.members);
        self.dirty = true;
    }

    /// `Scoreboard.addPlayerToTeam` (+ the server broadcast). Always true:
    /// a member is removed from its current team first, even the same one.
    pub fn join_team(&mut self, member: &str, id: u32) -> bool {
        if self.team_of(member).is_some() {
            self.leave_team(member);
        }
        self.team_of.insert(member.into(), id);
        self.team_mut(id).members.push(member.into());
        let p = self.team_packet(id, 3, &[member]);
        self.outbox.push(p);
        self.cells.push(member.into());
        self.dirty = true;
        true
    }

    /// `Scoreboard.removePlayerFromTeam(String)`.
    pub fn leave_team(&mut self, member: &str) -> bool {
        let Some(id) = self.team_of.remove(member) else {
            return false;
        };
        self.team_mut(id).members.retain(|m| &**m != member);
        let p = self.team_packet(id, 4, &[member]);
        self.outbox.push(p);
        self.cells.push(member.into());
        self.dirty = true;
        true
    }

    /// The `PlayerCell::team` word for `member`.
    fn team_word(&self, member: &str) -> u64 {
        self.team_of(member).map_or(0, |t| self.team(t).word())
    }

    // ---- names --------------------------------------------------------

    /// `Player.getDisplayName()`: the team-formatted name with `/tell`
    /// suggestion, entity hover and insertion; with `feedback`,
    /// `ScoreHolder.getFeedbackDisplayName` (hover = the scoreboard name).
    pub fn player_name(&self, name: &str, uuid: [u8; 16], feedback: bool) -> Component {
        let base = match self.team_of(name).map(|t| self.team(t)) {
            Some(t) => {
                let c = Component::empty()
                    .append(Component::raw(t.prefix.clone()))
                    .append(Component::literal(name.to_owned()))
                    .append(Component::raw(t.suffix.clone()));
                match t.color {
                    Some(i) => c.color(team_text_color(i)),
                    None => c,
                }
            }
            None => Component::literal(name.to_owned()),
        };
        let hover = if feedback {
            Hover::ShowText(Box::new(Component::literal(name.to_owned())))
        } else {
            Hover::ShowEntity {
                id: "minecraft:player".into(),
                uuid,
                name: Some(Box::new(Component::literal(name.to_owned()))),
            }
        };
        base.click(Click::SuggestCommand(format!("/tell {name} ").into()))
            .hover(hover)
            .insertion(name.to_owned())
    }

    /// `ScoreHolder.getFeedbackDisplayName`.
    pub fn feedback_name(&self, h: &HolderRef) -> Component {
        match h.player {
            Some(uuid) => self.player_name(&h.name, uuid, true),
            None => Component::literal(h.name.to_string()),
        }
    }

    /// `ScoreHolder.getDisplayName()` in network NBT (players only).
    pub fn holder_display(&self, h: &HolderRef) -> Option<Box<[u8]>> {
        h.player
            .map(|uuid| self.player_name(&h.name, uuid, false).to_nbt().into())
    }

    // ---- tags ---------------------------------------------------------

    pub fn tags(&self, uuid: [u8; 16]) -> &[Box<str>] {
        self.tags.get(&uuid).map_or(&[], |v| v)
    }
    /// `Entity.addTag`.
    pub fn add_tag(&mut self, uuid: [u8; 16], tag: &str) -> bool {
        let tags = self.tags.entry(uuid).or_default();
        if tags.len() >= MAX_TAGS || tags.iter().any(|t| &**t == tag) {
            return false;
        }
        tags.push(tag.into());
        true
    }
    /// `Entity.removeTag`.
    pub fn remove_tag(&mut self, uuid: [u8; 16], tag: &str) -> bool {
        let Some(tags) = self.tags.get_mut(&uuid) else {
            return false;
        };
        let before = tags.len();
        tags.retain(|t| &**t != tag);
        before != tags.len()
    }

    /// Whether the persistent scoreboard changed since the last call.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }
}

fn old_differs(old: u32, new: Option<u32>) -> bool {
    new != Some(old)
}

fn reset_packet(owner: &str, objective: Option<&str>) -> Vec<u8> {
    let mut e = Encoder::with_capacity(RESET_SCORE, 8 + owner.len());
    e.string(owner);
    match objective {
        Some(o) => {
            e.boolean(true);
            e.string(o);
        }
        None => e.boolean(false),
    }
    e.finish()
}

// ---------------------------------------------------------------------------
// Board
// ---------------------------------------------------------------------------

/// The server scoreboard (`MinecraftServer.getScoreboard`).
pub struct Board {
    state: Mutex<State>,
    ops: Arc<Operators>,
    vitals: AtomicU32,
}

impl Board {
    pub fn new(ops: Arc<Operators>) -> Self {
        Self {
            state: Mutex::new(State::default()),
            ops,
            vitals: AtomicU32::new(0),
        }
    }

    /// Runs `f` on the state and broadcasts what it changed before the
    /// lock is released: to `source` through `inline` (its own reply, so
    /// the packets precede the command feedback), to every other online
    /// player through its notice queue.
    pub fn edit<R>(
        &self,
        source: Option<[u8; 16]>,
        inline: &mut Vec<Vec<u8>>,
        f: impl FnOnce(&mut State) -> R,
    ) -> R {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let r = f(&mut st);
        self.flush(&mut st, source, Some(inline));
        r
    }

    /// Read-only access.
    pub fn read<R>(&self, f: impl FnOnce(&State) -> R) -> R {
        let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        f(&st)
    }

    fn flush(&self, st: &mut State, source: Option<[u8; 16]>, inline: Option<&mut Vec<Vec<u8>>>) {
        if !st.outbox.is_empty() {
            let inline = inline.filter(|_| source.is_some());
            let except = if inline.is_some() { source } else { None };
            let packets: Vec<Arc<[u8]>> = st.outbox.iter().map(|p| Arc::from(&p[..])).collect();
            self.ops.send_batch(except, &packets);
            match inline {
                Some(out) => out.append(&mut st.outbox),
                None => st.outbox.clear(),
            }
        }
        if !st.cells.is_empty() {
            let names = std::mem::take(&mut st.cells);
            for name in names {
                if let Some(cell) = self.ops.cell_by_name(&name) {
                    cell.team.store(st.team_word(&name), Relaxed);
                }
            }
        }
        self.vitals.store(st.vital_mask(), Relaxed);
    }

    /// Registers a joining player with the operator directory and returns
    /// its `PlayerList.updateEntireScoreboard` packets: every team (method
    /// 0 with members), then each displayed objective once, in display
    /// slot order, with its start-tracking packets. The registration and
    /// the snapshot happen under the scoreboard lock, so no broadcast is
    /// both in the snapshot and queued for the joiner.
    pub fn join(&self, uuid: [u8; 16], name: &str, entity: i32) -> (Session, Vec<Vec<u8>>) {
        let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let session = self.ops.join(uuid, name, entity);
        session.cell.team.store(st.team_word(name), Relaxed);
        let mut packets = Vec::new();
        for &t in &st.team_order {
            packets.push(st.team_add_packet(t));
        }
        let mut seen: [Option<u32>; 19] = [None; 19];
        for slot in 0..SLOTS.len() {
            if let Some(o) = st.slots[slot]
                && !seen.contains(&Some(o))
            {
                seen[slot] = Some(o);
                st.start_tracking_packets(o, &mut packets);
            }
        }
        (session, packets)
    }

    /// Bits of the vital criteria (`VITAL_*`) that have objectives; zero
    /// means the per-tick hooks have nothing to do.
    pub fn vitals_mask(&self) -> u32 {
        self.vitals.load(Relaxed)
    }

    /// `ServerPlayer.updateScoreForCriteria`.
    pub fn update_vital(&self, name: &str, uuid: [u8; 16], criteria: Criteria, value: i32) {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let display = st.holder_display(&HolderRef {
            name: Arc::from(name),
            player: Some(uuid),
        });
        st.for_criteria(criteria, name, display.as_deref(), |_| value);
        self.flush(&mut st, None, None);
    }

    /// `ServerPlayer.die` scoreboard part: `DEATH_COUNT` for the victim,
    /// then for a player killer `awardKillScore` (`KILL_COUNT_ALL`,
    /// `KILL_COUNT_PLAYERS`, `handleTeamKill` both ways: the killer gets
    /// `teamkill.<victim team colour>`, the victim `killedByTeam.<killer
    /// team colour>`; uncoloured teams award neither).
    pub fn player_died(&self, victim: (&str, [u8; 16]), killer: Option<(&str, [u8; 16])>) {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let shown = |st: &State, (name, uuid): (&str, [u8; 16])| {
            st.holder_display(&HolderRef {
                name: Arc::from(name),
                player: Some(uuid),
            })
        };
        let victim_display = shown(&st, victim);
        let inc = |v: i32| v.wrapping_add(1);
        st.for_criteria(
            Criteria::DeathCount,
            victim.0,
            victim_display.as_deref(),
            inc,
        );
        if let Some(killer) = killer
            && killer.0 != victim.0
        {
            let killer_display = shown(&st, killer);
            st.for_criteria(
                Criteria::TotalKillCount,
                killer.0,
                killer_display.as_deref(),
                inc,
            );
            st.for_criteria(
                Criteria::PlayerKillCount,
                killer.0,
                killer_display.as_deref(),
                inc,
            );
            if let Some(c) = st.team_of(victim.0).and_then(|t| st.team(t).color) {
                st.for_criteria(
                    Criteria::TeamKill(c),
                    killer.0,
                    killer_display.as_deref(),
                    inc,
                );
            }
            if let Some(c) = st.team_of(killer.0).and_then(|t| st.team(t).color) {
                st.for_criteria(
                    Criteria::KilledByTeam(c),
                    victim.0,
                    victim_display.as_deref(),
                    inc,
                );
            }
        }
        // `ServerPlayer.die` statistics: the victim's `DEATH_COUNT` stat and
        // (for a different-player killer) its `PLAYER_KILL_COUNT` stat. These
        // live server-wide, keyed by name, so they survive a reconnect
        // (`REQUEST_STATS`).
        st.stats
            .entry(Box::<str>::from(victim.0))
            .or_default()
            .deaths += 1;
        if let Some(killer) = killer
            && killer.0 != victim.0
        {
            st.stats
                .entry(Box::<str>::from(killer.0))
                .or_default()
                .player_kills += 1;
        }
        self.flush(&mut st, None, None);
    }

    /// Persistent statistics for `name` (zero when never recorded). Read by
    /// the `REQUEST_STATS` handler.
    pub fn player_stats(&self, name: &str) -> PlayerStats {
        self.read(|st| st.stats.get(name).copied().unwrap_or_default())
    }

    /// Team name of `member` (`Entity.getTeam().getName()`), for selectors.
    pub fn team_name(&self, member: &str) -> Option<String> {
        self.read(|st| st.team_of(member).map(|t| st.team(t).name.to_string()))
    }

    /// Whether `uuid` has `tag` (an empty `tag` asks for no tags at all).
    pub fn has_tag(&self, uuid: [u8; 16], tag: &str) -> bool {
        self.read(|st| {
            let tags = st.tags(uuid);
            if tag.is_empty() {
                !tags.is_empty()
            } else {
                tags.iter().any(|t| &**t == tag)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> Board {
        Board::new(Arc::new(Operators::default()))
    }

    #[test]
    fn vital_record_reports_changes_once() {
        let mut v = VitalRecord::default();
        let all = VITAL_HEALTH | VITAL_FOOD | VITAL_AIR | VITAL_ARMOR;
        let (_, n) = v.record(20.0, 20, 300, 0, 0);
        assert_eq!(n, 0, "no objectives: recorded silently");
        assert_eq!(v.record(20.0, 20, 300, 0, all).1, 0, "unchanged");
        let (u, n) = v.record(16.5, 19, 300, 6, all);
        assert_eq!(
            &u[..n],
            &[
                (Criteria::Health, 17),
                (Criteria::Food, 19),
                (Criteria::Armor, 6)
            ]
        );
    }

    #[test]
    fn criteria_names() {
        assert_eq!(Criteria::parse("dummy"), Some(Criteria::Dummy));
        assert_eq!(
            Criteria::parse("teamkill.red"),
            Some(Criteria::TeamKill(12))
        );
        assert_eq!(
            Criteria::parse("killedByTeam.white"),
            Some(Criteria::KilledByTeam(15))
        );
        assert_eq!(
            Criteria::parse("minecraft.custom:minecraft.jump"),
            Some(Criteria::Stat)
        );
        assert_eq!(Criteria::parse("custom:jump"), Some(Criteria::Stat));
        assert_eq!(
            Criteria::parse("minecraft.mined:minecraft.stone"),
            Some(Criteria::Stat)
        );
        assert_eq!(
            Criteria::parse("minecraft.killed:minecraft.zombie"),
            Some(Criteria::Stat)
        );
        assert_eq!(Criteria::parse("nonsense"), None);
        assert_eq!(Criteria::parse("teamkill.pink"), None);
        assert_eq!(Criteria::parse("minecraft.custom:nope"), None);
        assert!(Criteria::Health.read_only() && !Criteria::Trigger.read_only());
        assert_eq!(Criteria::Health.default_render(), 1);
    }

    #[test]
    fn sync_rules_follow_score_access() {
        let b = board();
        let mut out = Vec::new();
        b.edit(None, &mut out, |st| {
            let o = st.add_objective("o", Criteria::Dummy, literal_nbt("o"), 0);
            st.set_display(1, Some(o));
            assert_eq!(st.outbox.len(), 2, "SetObjective 0 + display");
            st.outbox.clear();
            let mut a = st.access("Foo", o, false);
            assert!(st.set(&mut a, 0, None));
            assert_eq!(st.outbox.len(), 1, "a new score syncs once");
            let mut a = st.access("Foo", o, false);
            st.set(&mut a, 0, None);
            assert_eq!(st.outbox.len(), 1, "unchanged: nothing");
            st.set(&mut a, 5, None);
            assert_eq!(st.outbox.len(), 2);
            st.reset_one("Foo", o);
            assert_eq!(st.outbox.len(), 3, "last score removes the holder");
            assert_eq!(st.holder_id("Foo"), None);
            st.outbox.clear();
        });
    }

    #[test]
    fn remove_objective_keeps_holders_tracked() {
        let b = board();
        let mut out = Vec::new();
        b.edit(None, &mut out, |st| {
            let o = st.add_objective("o", Criteria::Dummy, literal_nbt("o"), 0);
            let mut a = st.access("Foo", o, false);
            st.set(&mut a, 3, None);
            st.remove_objective(o);
            assert_eq!(st.tracked_holders().len(), 1);
            assert_eq!(st.holder_scores("Foo"), vec![]);
            let o2 = st.add_objective("p", Criteria::Dummy, literal_nbt("p"), 0);
            assert_eq!(o2, o, "slab slot reused");
            assert_eq!(st.score("Foo", o2), None, "no stale score");
        });
    }

    #[test]
    fn team_words_gate_friendly_fire() {
        let b = board();
        let mut out = Vec::new();
        let (w1, w2) = b.edit(None, &mut out, |st| {
            let t = st.add_team("red");
            st.join_team("A", t);
            st.join_team("B", t);
            (st.team_word("A"), st.team_word("B"))
        });
        assert!(word::allied(w1, w2));
        assert!(word::can_harm(w1, w2), "friendly fire defaults on");
        let w3 = b.edit(None, &mut out, |st| {
            let t = st.team_id("red").unwrap();
            st.team_mut(t).friendly_fire = false;
            st.team_changed(t);
            st.team_word("A")
        });
        assert!(!word::can_harm(w3, w2));
        assert!(word::can_harm(w3, 0) && word::can_harm(0, w3));
        assert!(!word::allied(0, 0));
    }

    #[test]
    fn restyle_adds_hover_to_literals_and_compounds() {
        let c = restyle(&literal_nbt("X"), "o", false);
        let Some(Tag::Compound(kv)) = decode(&c.to_nbt()) else {
            panic!("compound");
        };
        assert_eq!(kv[0], ("text".to_owned(), Tag::String("X".into())));
        assert_eq!(kv.len(), 2, "text + hover_event");
        let compound = Tag::Compound(vec![
            ("text".into(), Tag::String("Y".into())),
            ("color".into(), Tag::String("red".into())),
        ])
        .encode();
        let c = restyle(&compound, "o", true);
        let Some(Tag::Compound(kv)) = decode(&c.to_nbt()) else {
            panic!("compound");
        };
        let keys: Vec<&str> = kv.iter().map(|(k, _)| &**k).collect();
        for k in ["text", "color", "hover_event", "insertion"] {
            assert!(keys.contains(&k), "{k} in {keys:?}");
        }
    }
}
