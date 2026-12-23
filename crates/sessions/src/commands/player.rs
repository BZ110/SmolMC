//! Player-state command family: `/experience` (`/xp`), `/spawnpoint`,
//! `/setworldspawn`, and the per-player state they act on (experience,
//! previous game mode, forced spawn point), plus the game-mode change
//! packets (`ServerPlayer.setGameMode`).
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/player/Player.java` `giveExperiencePoints` (float
//!   progress, `Mth.clamp(total + i, 0, MAX)` on a wrapping int sum, borrow
//!   then carry loops), `giveExperienceLevels` (`IntMath.saturatedAdd`;
//!   below zero resets level, progress and total; level-up sound at a
//!   positive multiple of 5 with `lastLevelUpTime < tickCount - 100` in
//!   float), `getXpNeededForNextLevel` (int arithmetic, wraps).
//! - `server/level/ServerPlayer.java` `setExperiencePoints` /
//!   `setExperienceLevels` (dirty only on a change), `giveExperience*`
//!   (ignore 0, otherwise `lastSentExp = -1`), `doTick` (sends
//!   `ClientboundSetExperiencePacket` when `totalExperience !=
//!   lastSentExp`; `lastSentExp` starts at -99999999), `restoreFrom`
//!   (spectators keep their experience), `setGameMode`.
//! - `server/commands/ExperienceCommand.java`, `SetSpawnCommand.java`,
//!   `SetWorldSpawnCommand.java`, `CommandResponseTracker.java`.
//! - `world/level/storage/LevelData.java` `RespawnData.of`
//!   (`Mth.wrapDegrees(yaw)`, `Mth.clamp(pitch, -90, 90)`).
//! - `server/level/ServerPlayerGameMode.java` `changeGameModeForPlayer`,
//!   `isInRangeOfGround`; `world/level/GameType.java`
//!   `updatePlayerAbilities`; `world/entity/Entity.java`
//!   `getAvailableSpaceBelow`.
//!
//! Performance: every state here is a few words inside the player's
//! existing `gameplay::State`; nothing runs per tick. Packets are encoded
//! only when a command or game-mode change produces them.
use super::args::Value;
use super::ops::Target;
use super::{CommandError, Ctx, resolve_coords, tr};
use smolmc_protocol_777::login::Encoder;
use smolmc_protocol_777::text::Component;
use std::sync::Mutex;
use std::sync::atomic::Ordering::Relaxed;
use tokio::time::Instant;

type R = Result<i32, CommandError>;

/// `ClientboundSetExperiencePacket` id (protocol 777).
const SET_EXPERIENCE: i32 = 0x69;
/// `ClientboundSoundPacket` id.
const SOUND: i32 = 0x77;
/// `ClientboundSetDefaultSpawnPositionPacket` id.
const SET_DEFAULT_SPAWN_POSITION: i32 = 0x63;
/// `SoundEvents.PLAYER_LEVELUP` (`entity.player.levelup`): its protocol id
/// in the 26.3 `minecraft:sound_event` registry (data generator
/// `registries.json`, mirrored in `vanilla_likeness/generated/ids.rs`).
const LEVELUP_SOUND: i32 = 1321;
/// `SoundSource.PLAYERS` ordinal (`sounds/SoundSource.java`).
const PLAYERS: i32 = 7;
/// The level key SmolMC's command-visible overworld reports
/// (`Level.OVERWORLD`); every SmolMC world is an overworld-type level.
pub const OVERWORLD: &str = "minecraft:overworld";

// ---------------------------------------------------------------------------
// Experience
// ---------------------------------------------------------------------------

/// `Player.experienceLevel`, `totalExperience`, `experienceProgress`,
/// `lastLevelUpTime` and `ServerPlayer.lastSentExp`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Experience {
    pub level: i32,
    pub total: i32,
    pub progress: f32,
    last_sent: i32,
    last_level_up: i32,
}

impl Default for Experience {
    fn default() -> Self {
        Self {
            level: 0,
            total: 0,
            progress: 0.0,
            last_sent: -99_999_999,
            last_level_up: 0,
        }
    }
}

impl Experience {
    /// `Player.getXpNeededForNextLevel` (Java int arithmetic wraps).
    pub fn needed(level: i32) -> i32 {
        if level >= 30 {
            112i32.wrapping_add(level.wrapping_sub(30).wrapping_mul(9))
        } else if level >= 15 {
            37 + (level - 15) * 5
        } else {
            7 + level * 2
        }
    }

    /// `ServerPlayer.giveExperienceLevels` → `Player.giveExperienceLevels`.
    /// Returns the level-up sound volume when one plays.
    pub fn give_levels(&mut self, amount: i32, tick: i32) -> Option<f32> {
        if amount == 0 {
            return None;
        }
        self.last_sent = -1;
        self.levels_raw(amount, tick)
    }

    fn levels_raw(&mut self, amount: i32, tick: i32) -> Option<f32> {
        self.level = self.level.saturating_add(amount);
        if self.level < 0 {
            self.level = 0;
            self.progress = 0.0;
            self.total = 0;
        }
        if amount > 0 && self.level % 5 == 0 && (self.last_level_up as f32) < tick as f32 - 100.0 {
            let vol = if self.level > 30 {
                1.0
            } else {
                self.level as f32 / 30.0
            };
            self.last_level_up = tick;
            return Some(vol * 0.75);
        }
        None
    }

    /// `ServerPlayer.giveExperiencePoints` → `Player.giveExperiencePoints`
    /// (the loops are exactly vanilla's, so a huge grant takes as many
    /// iterations as on a stock server).
    pub fn give_points(&mut self, i: i32, tick: i32) -> Option<f32> {
        if i == 0 {
            return None;
        }
        let mut sound = None;
        self.progress += i as f32 / Self::needed(self.level) as f32;
        self.total = self.total.wrapping_add(i).clamp(0, i32::MAX);
        while self.progress < 0.0 {
            let remaining = self.progress * Self::needed(self.level) as f32;
            if self.level > 0 {
                sound = self.levels_raw(-1, tick).or(sound);
                self.progress = 1.0 + remaining / Self::needed(self.level) as f32;
            } else {
                sound = self.levels_raw(-1, tick).or(sound);
                self.progress = 0.0;
            }
        }
        while self.progress >= 1.0 {
            self.progress = (self.progress - 1.0) * Self::needed(self.level) as f32;
            sound = self.levels_raw(1, tick).or(sound);
            self.progress /= Self::needed(self.level) as f32;
        }
        self.last_sent = -1;
        sound
    }

    /// `ExperienceCommand.Type.POINTS` setter: false when `amount` is not
    /// below the level's need; otherwise `ServerPlayer.setExperiencePoints`.
    pub fn set_points(&mut self, amount: i32) -> bool {
        if amount >= Self::needed(self.level) {
            return false;
        }
        let limit = Self::needed(self.level) as f32;
        let max = (limit - 1.0) / limit;
        // `Mth.clamp(float, float, float)`.
        let value = amount as f32 / limit;
        let value = if value < 0.0 {
            0.0
        } else if value > max {
            max
        } else {
            value
        };
        if value != self.progress {
            self.progress = value;
            self.last_sent = -1;
        }
        true
    }

    /// `ServerPlayer.setExperienceLevels`.
    pub fn set_levels(&mut self, amount: i32) {
        if amount != self.level {
            self.level = amount;
            self.last_sent = -1;
        }
    }

    /// `ExperienceCommand.Type.POINTS` query: `Mth.floor(progress * need)`.
    pub fn query_points(&self) -> i32 {
        (self.progress * Self::needed(self.level) as f32).floor() as i32
    }

    /// The `ServerPlayer.doTick` experience step: a SetExperience packet
    /// when the total differs from the last one sent.
    pub fn take_packet(&mut self) -> Option<Vec<u8>> {
        if self.total == self.last_sent {
            return None;
        }
        self.last_sent = self.total;
        Some(self.packet())
    }

    /// `ClientboundSetExperiencePacket`: float progress, VarInt level,
    /// VarInt total.
    pub fn packet(&self) -> Vec<u8> {
        let mut e = Encoder::with_capacity(SET_EXPERIENCE, 12);
        e.raw(&self.progress.to_be_bytes());
        e.varint(self.level);
        e.varint(self.total);
        e.finish()
    }

    /// Experience restored from a save (`Player.readAdditionalSaveData`):
    /// sent on the next step because `lastSentExp` starts unset.
    pub fn restored(level: i32, total: i32, progress: f32) -> Self {
        Self {
            level,
            total,
            progress,
            ..Self::default()
        }
    }
}

// ---------------------------------------------------------------------------
// Per-player and per-server state
// ---------------------------------------------------------------------------

/// `LevelData.RespawnData`: block position, yaw, pitch and the level the
/// config points at (`ServerPlayer.RespawnConfig.respawnData.dimension`;
/// `AnchorRespawnBlock.useWithoutItem` stores `serverLevel.dimension()`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RespawnData {
    pub pos: [i32; 3],
    pub yaw: f32,
    pub pitch: f32,
    /// Index into `commands::exec::DIMENSIONS` (0 overworld, 1 nether).
    /// LIMIT: not part of the fixed `PlayerSave` record; a restored config
    /// defaults to the overworld (as before, when the packet hardcoded it).
    pub dimension: u8,
}

impl RespawnData {
    /// `RespawnData.of`: wrapped yaw, clamped pitch; overworld dimension.
    pub fn of(pos: [i32; 3], yaw: f32, pitch: f32) -> Self {
        Self::of_dim(pos, yaw, pitch, 0)
    }

    /// `RespawnData.of` with an explicit dimension index.
    pub fn of_dim(pos: [i32; 3], yaw: f32, pitch: f32, dimension: u8) -> Self {
        Self {
            pos,
            yaw: wrap_degrees(yaw),
            pitch: pitch.clamp(-90.0, 90.0),
            dimension,
        }
    }

    /// `ClientboundSetDefaultSpawnPositionPacket`
    /// (`RespawnData.STREAM_CODEC`: `GlobalPos`, float yaw, float pitch).
    pub fn packet(&self) -> Vec<u8> {
        let mut e = Encoder::with_capacity(SET_DEFAULT_SPAWN_POSITION, 40);
        e.string(super::exec::DIMENSIONS[usize::from(self.dimension)]);
        e.raw(&smolmc_protocol_777::play::pack_block_pos(self.pos).to_be_bytes());
        e.raw(&self.yaw.to_be_bytes());
        e.raw(&self.pitch.to_be_bytes());
        e.finish()
    }

    /// `ServerPlayer.findRespawnAndUseSpawnBlock` for a forced, free spawn
    /// position: `(x + 0.5, y + 0.1, z + 0.5)` with the stored angle.
    pub fn forced_position(&self) -> [f64; 3] {
        [
            f64::from(self.pos[0]) + 0.5,
            f64::from(self.pos[1]) + 0.1,
            f64::from(self.pos[2]) + 0.5,
        ]
    }
}

/// `Mth.wrapDegrees(float)`.
pub fn wrap_degrees(v: f32) -> f32 {
    let mut w = v % 360.0;
    if w >= 180.0 {
        w -= 360.0;
    }
    if w < -180.0 {
        w += 360.0;
    }
    w
}

/// State the family keeps per player, inside `gameplay::State`.
#[derive(Clone, Copy, Debug)]
pub struct PlayerState {
    pub xp: Experience,
    /// `ServerPlayerGameMode.previousGameModeForPlayer`.
    pub previous_mode: Option<u8>,
    /// `ServerPlayer.respawnConfig` set by `/spawnpoint` (forced).
    pub spawn: Option<RespawnData>,
    /// `Abilities.flying`, mirrored by the connection for saving.
    pub flying: bool,
    /// Start of `Entity.tickCount` (the player's own tick counter).
    born: Instant,
}

impl PlayerState {
    pub fn new(now: Instant) -> Self {
        Self {
            xp: Experience::default(),
            previous_mode: None,
            spawn: None,
            flying: false,
            born: now,
        }
    }

    /// The persisted part (`ServerPlayer.addAdditionalSaveData`:
    /// `playerGameType`, `previousPlayerGameType`, `respawn`;
    /// `Player.addAdditionalSaveData`: `XpP`, `XpLevel`, `XpTotal`,
    /// `abilities.flying`).
    pub fn save(&self, mode: i32) -> PlayerSave {
        PlayerSave {
            mode: Some(mode.clamp(0, 3) as u8),
            previous: self.previous_mode,
            flying: self.flying,
            level: self.xp.level,
            total: self.xp.total,
            progress: self.xp.progress,
            spawn: self.spawn,
        }
    }

    /// `readAdditionalSaveData`; the experience is resent on the next
    /// step (`lastSentExp` unset).
    pub fn restore(&mut self, saved: &PlayerSave) {
        self.previous_mode = saved.previous;
        self.flying = saved.flying;
        self.xp = Experience::restored(saved.level, saved.total, saved.progress);
        self.spawn = saved.spawn;
    }

    /// `Entity.tickCount` from the player's creation.
    pub fn tick(&self, now: Instant) -> i32 {
        (now.saturating_duration_since(self.born).as_millis() / 50).min(i32::MAX as u128) as i32
    }

    /// The state the respawned player inherits (`ServerPlayer.restoreFrom`):
    /// previous game mode and respawn config always; experience only for a
    /// spectator (`KEEP_INVENTORY` is not modelled); `lastSentExp = -1`.
    pub fn respawned(&self, now: Instant, spectator: bool) -> Self {
        // `ServerPlayer` respawn: experience persists (the death path
        // already zeroed it via the `award` reset when KEEP_INVENTORY is
        // off and the orbs dropped); `lastSentExp` resets so the respawn
        // sync re-sends the current experience.
        let mut xp = self.xp;
        xp.last_sent = -1;
        if spectator {
            xp.last_level_up = 0;
        }
        Self {
            xp,
            previous_mode: self.previous_mode,
            spawn: self.spawn,
            flying: false,
            born: now,
        }
    }
}

/// The family's per-player save record (world save V8, see
/// `world_save/item_section.rs`). `mode = None` means the world's default.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerSave {
    pub mode: Option<u8>,
    pub previous: Option<u8>,
    pub flying: bool,
    pub level: i32,
    pub total: i32,
    pub progress: f32,
    pub spawn: Option<RespawnData>,
}

impl PlayerSave {
    /// Fixed record size: mode, previous, flags, level, total, progress,
    /// spawn (x, y, z, yaw, pitch).
    pub const BYTES: usize = 3 + 4 + 4 + 4 + 20;

    /// Whether the record carries anything beyond a fresh survival player.
    pub fn is_default(&self) -> bool {
        matches!(self.mode, None | Some(0))
            && self.previous.is_none()
            && !self.flying
            && self.level == 0
            && self.total == 0
            && self.progress == 0.0
            && self.spawn.is_none()
    }

    pub fn encode(&self, out: &mut Vec<u8>) {
        out.push(self.mode.unwrap_or(0xff));
        out.push(self.previous.unwrap_or(0xff));
        out.push(u8::from(self.flying) | (u8::from(self.spawn.is_some()) << 1));
        out.extend(self.level.to_be_bytes());
        out.extend(self.total.to_be_bytes());
        out.extend(self.progress.to_be_bytes());
        let spawn = self.spawn.unwrap_or(RespawnData {
            pos: [0; 3],
            yaw: 0.0,
            pitch: 0.0,
            dimension: 0,
        });
        for v in spawn.pos {
            out.extend(v.to_be_bytes());
        }
        out.extend(spawn.yaw.to_be_bytes());
        out.extend(spawn.pitch.to_be_bytes());
    }

    pub fn decode(raw: &[u8; Self::BYTES]) -> Option<Self> {
        let int = |i: usize| i32::from_be_bytes([raw[i], raw[i + 1], raw[i + 2], raw[i + 3]]);
        let float = |i: usize| f32::from_bits(int(i) as u32);
        let mode = |b: u8| match b {
            0..=3 => Some(Some(b)),
            0xff => Some(None),
            _ => None,
        };
        if raw[2] & !3 != 0 {
            return None;
        }
        let progress = float(11);
        let spawn = RespawnData {
            pos: [int(15), int(19), int(23)],
            yaw: float(27),
            pitch: float(31),
            dimension: 0,
        };
        let valid = progress.is_finite()
            && (0.0..=1.0).contains(&progress)
            && int(3) >= 0
            && int(7) >= 0
            && spawn.yaw.is_finite()
            && (-180.0..=180.0).contains(&spawn.yaw)
            && (-90.0..=90.0).contains(&spawn.pitch)
            && spawn.pos.iter().all(|v| v.abs() <= 30_000_000);
        if !valid {
            return None;
        }
        Some(Self {
            mode: mode(raw[0])?,
            previous: mode(raw[1])?,
            flying: raw[2] & 1 != 0,
            level: int(3),
            total: int(7),
            progress,
            spawn: (raw[2] & 2 != 0).then_some(spawn),
        })
    }
}

/// Server-wide state of the family, held by `commands::Core`.
#[derive(Default)]
pub struct Family {
    /// `LevelData.getRespawnData` once `/setworldspawn` changed it.
    world_spawn: Mutex<Option<RespawnData>>,
}

impl Family {
    /// The overworld respawn data: the configured spawn
    /// (`BlockPos.containing`, zero angle) until `/setworldspawn`.
    pub fn world_spawn(&self, default: [f64; 3]) -> RespawnData {
        self.world_spawn
            .lock()
            .unwrap()
            .unwrap_or_else(|| RespawnData::of(default.map(|v| v.floor() as i32), 0.0, 0.0))
    }
}

// ---------------------------------------------------------------------------
// Game-mode change packets
// ---------------------------------------------------------------------------

/// `ClientboundPlayerAbilitiesPacket` flags for `GameType.updatePlayerAbilities`:
/// 1 invulnerable, 2 flying, 4 may fly, 8 instabuild.
pub fn ability_flags(mode: u8, flying: bool) -> u8 {
    match mode {
        1 => 0x0d | (u8::from(flying) << 1),
        3 => 0x05 | (u8::from(flying) << 1),
        _ => 0,
    }
}

/// `flying` after `ServerPlayerGameMode.changeGameModeForPlayer` with the
/// abilities of `GameType.updatePlayerAbilities`.
pub fn flying_after_change(
    mode: u8,
    flying: bool,
    in_range_of_ground: impl FnOnce() -> bool,
) -> bool {
    let flying = match mode {
        1 => flying,
        3 => true,
        _ => false,
    };
    flying && !(mode != 3 && in_range_of_ground())
}

/// `ServerPlayerGameMode.isInRangeOfGround`: nothing collides with the
/// player's box and `getAvailableSpaceBelow(1.0) < 1.0`.
pub fn in_range_of_ground(t: &smolmc_world::collision::TerrainSnapshot, pos: [f64; 3]) -> bool {
    t.body_clear(pos)
        && smolmc_world::collision::resolve(pos, [0.0, -1.0, 0.0], false, false, |p| t.block(p))
            .is_some_and(|r| -r.delta[1] < 1.0)
}

/// `handleChangeGameMode` decode outcome (GMD-02): `Trailing` carries the
/// extra-byte count for the `PacketDecoder` rendering
/// (`PacketDecoder.java:41-44` — leftover bytes throw BEFORE the handler);
/// `Decode` is any body fault (the shared `IdDispatchCodec` fault text).
#[derive(Debug)]
pub enum GamemodeFault {
    Decode,
    Trailing(usize),
}

/// `ServerGamePacketListenerImpl.handleChangeGameMode`: the command a
/// gamemaster's request runs (`GameModeCommand.setGameMode(player, mode)`
/// reports with the player's own source, exactly as `/gamemode <mode>`),
/// or `None` for a player without `COMMANDS_GAMEMASTER` (level 2).
/// `GameType.STREAM_CODEC` maps unknown ids to survival (`ByIdMap.continuous`
/// with `ZERO`).
pub fn change_game_mode_request(packet: &[u8], level: u8) -> Result<Option<String>, GamemodeFault> {
    let mut r = smolmc_protocol_777::Reader::new(packet);
    r.varint().map_err(|_| GamemodeFault::Decode)?;
    let id = r.varint().map_err(|_| GamemodeFault::Decode)?;
    let trailing = r.remaining().len();
    if trailing > 0 {
        return Err(GamemodeFault::Trailing(trailing));
    }
    if level < 2 {
        return Ok(None);
    }
    let name = match id {
        1 => "creative",
        2 => "adventure",
        3 => "spectator",
        _ => "survival",
    };
    Ok(Some(format!("gamemode {name}")))
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

fn state_of(ctx: &Ctx<'_>, t: &Target) -> Result<crate::gameplay::Shared, CommandError> {
    ctx.svc
        .worlds
        .player_game(t.entity)
        .ok_or_else(|| CommandError::new("command.failed"))
}

/// `level.playSound(null, player, PLAYER_LEVELUP, PLAYERS, vol, 1)`: sent to
/// every player in the target's world within the sound's 16-block range.
fn levelup_sound(ctx: &mut Ctx<'_>, t: &Target, volume: f32, seed: i64) {
    let pos = t.cell.pos();
    let mut e = Encoder::with_capacity(SOUND, 40);
    e.varint(LEVELUP_SOUND + 1);
    e.varint(PLAYERS);
    for v in pos {
        e.raw(&((v * 8.0) as i32).to_be_bytes());
    }
    e.raw(&volume.to_be_bytes());
    e.raw(&1.0f32.to_be_bytes());
    e.raw(&seed.to_be_bytes());
    let packet = e.finish();
    let world = t.cell.world.load(Relaxed);
    let range = 16.0 * f64::from(volume.max(1.0));
    for p in ctx.svc.commands.ops.online() {
        let q = p.cell.pos();
        let d2: f64 = (0..3).map(|i| (q[i] - pos[i]).powi(2)).sum();
        if p.cell.world.load(Relaxed) == world && d2 < range * range {
            ctx.send_to(&p, packet.clone());
        }
    }
}

/// `ExperienceCommand` (`/experience`, `/xp`).
pub fn experience(ctx: &mut Ctx<'_>) -> R {
    let levels = ctx.literal("levels");
    let kind = if levels { "levels" } else { "points" };
    if ctx.literal("query") {
        let t = ctx.player("target")?;
        let game = state_of(ctx, &t)?;
        let v = {
            let g = game.lock().unwrap();
            if levels {
                g.player.xp.level
            } else {
                g.player.xp.query_points()
            }
        };
        let key = if levels {
            "commands.experience.query.levels"
        } else {
            "commands.experience.query.points"
        };
        ctx.success(tr(key, vec![t.display_name().into(), v.into()]), false);
        return Ok(v);
    }
    let add = ctx.literal("add");
    let targets = ctx.players("target")?;
    let amount = ctx
        .int("amount")
        .ok_or_else(|| CommandError::new("command.failed"))?;
    let now = Instant::now();
    let mut tracked: Vec<Target> = Vec::with_capacity(targets.len());
    let mut packets = Vec::with_capacity(targets.len());
    for t in &targets {
        let game = state_of(ctx, t)?;
        let (ok, sound, packet, seed) = {
            let mut g = game.lock().unwrap();
            let tick = g.player.tick(now);
            let xp = &mut g.player.xp;
            let (ok, sound) = match (add, levels) {
                (true, true) => (true, xp.give_levels(amount, tick)),
                (true, false) => (true, xp.give_points(amount, tick)),
                (false, true) => {
                    xp.set_levels(amount);
                    (true, None)
                }
                (false, false) => (xp.set_points(amount), None),
            };
            let seed = i64::from(xp.total) ^ (i64::from(t.entity) << 32) ^ i64::from(tick);
            (ok, sound, xp.take_packet(), seed)
        };
        if let Some(volume) = sound {
            levelup_sound(ctx, t, volume, seed);
        }
        if let Some(p) = packet {
            packets.push((t.clone(), p));
        }
        if ok {
            tracked.push(t.clone());
        }
    }
    // `CommandResponseTracker` (NON_ZERO): `set` fails when no player
    // accepted the amount; one tracked player → `.single`, else `.multiple`.
    if tracked.is_empty() {
        return Err(CommandError::new("commands.experience.set.points.invalid"));
    }
    let (single, multiple) = keys(if add { "add" } else { "set" }, kind);
    let msg = if tracked.len() == 1 {
        tr(
            single,
            vec![amount.into(), tracked[0].display_name().into()],
        )
    } else {
        tr(multiple, vec![amount.into(), (tracked.len() as i32).into()])
    };
    ctx.success(msg, true);
    // `ServerPlayer.doTick` sends the packet after the command's feedback.
    for (t, p) in packets {
        ctx.send_to(&t, p);
    }
    Ok(tracked.len() as i32)
}

fn keys(verb: &str, kind: &str) -> (&'static str, &'static str) {
    match (verb, kind) {
        ("add", "points") => (
            "commands.experience.add.points.success.single",
            "commands.experience.add.points.success.multiple",
        ),
        ("add", _) => (
            "commands.experience.add.levels.success.single",
            "commands.experience.add.levels.success.multiple",
        ),
        (_, "points") => (
            "commands.experience.set.points.success.single",
            "commands.experience.set.points.success.multiple",
        ),
        _ => (
            "commands.experience.set.levels.success.single",
            "commands.experience.set.levels.success.multiple",
        ),
    }
}

/// `BlockPosArgument.getSpawnablePos` (or `BlockPos.containing` of the
/// source position when `pos` is absent).
fn spawn_pos(ctx: &Ctx<'_>) -> Result<[i32; 3], CommandError> {
    let Some(p) = ctx.position("pos") else {
        return Ok(ctx.src.pos.map(|v| v.floor() as i32));
    };
    let b = p.map(|v| v.floor() as i32);
    // `Level.isInSpawnableBounds`.
    if !(-20_000_000..20_000_000).contains(&b[1])
        || !(-30_000_000..30_000_000).contains(&b[0])
        || !(-30_000_000..30_000_000).contains(&b[2])
    {
        return Err(CommandError::new("argument.pos.outofbounds"));
    }
    Ok(b)
}

/// `RotationArgument.getRotation` (yaw, pitch) or zero rotation.
fn rotation(ctx: &Ctx<'_>) -> (f32, f32) {
    match ctx.arg("rotation") {
        Some(Value::Coords(c)) => {
            // Stored as (x = pitch, y = yaw), relative to the source's
            // `Vec2(xRot, yRot)` (`WorldCoordinates.getRotation`).
            let origin = [f64::from(ctx.src.rot[1]), f64::from(ctx.src.rot[0]), 0.0];
            let r = resolve_coords(c, origin, [0.0, 0.0]);
            (r[1] as f32, r[0] as f32)
        }
        _ => (0.0, 0.0),
    }
}

/// `SetSpawnCommand` (`/spawnpoint`).
pub fn spawnpoint(ctx: &mut Ctx<'_>) -> R {
    let targets = if ctx.arg("targets").is_some() {
        ctx.players("targets")?
    } else {
        vec![ctx.source_player()?]
    };
    let pos = spawn_pos(ctx)?;
    let (yaw, pitch) = rotation(ctx);
    // `SetSpawnCommand`: the config points at the source level
    // (`execute in <dim>` sets it; `Source.dimension`).
    let data = RespawnData::of_dim(pos, yaw, pitch, ctx.src.dimension);
    for t in &targets {
        if let Ok(game) = state_of(ctx, t) {
            let mut g = game.lock().unwrap();
            g.player.spawn = Some(data);
            g.respawn_pos = None;
        }
    }
    let mut args: Vec<smolmc_protocol_777::text::Arg> = vec![
        data.pos[0].into(),
        data.pos[1].into(),
        data.pos[2].into(),
        data.yaw.into(),
        data.pitch.into(),
        Component::literal(super::exec::DIMENSIONS[usize::from(data.dimension)]).into(),
    ];
    let msg = if targets.len() == 1 {
        args.push(targets[0].display_name().into());
        tr("commands.spawnpoint.success.single", args)
    } else {
        args.push((targets.len() as i32).into());
        tr("commands.spawnpoint.success.multiple", args)
    };
    ctx.success(msg, true);
    Ok(targets.len() as i32)
}

/// `SetWorldSpawnCommand` (`/setworldspawn`). `MinecraftServer.setRespawnData`
/// broadcasts the packet to every player only when the data changed.
pub fn setworldspawn(ctx: &mut Ctx<'_>) -> R {
    let pos = spawn_pos(ctx)?;
    let (yaw, pitch) = rotation(ctx);
    let data = RespawnData::of(pos, yaw, pitch);
    let default = ctx.svc.gameplay_config().spawn;
    let changed = {
        let family = &ctx.svc.commands.player;
        let mut current = family.world_spawn.lock().unwrap();
        let before =
            current.unwrap_or_else(|| RespawnData::of(default.map(|v| v.floor() as i32), 0.0, 0.0));
        *current = Some(data);
        before != data
    };
    ctx.svc.commands.protection.set_spawn(pos[0], pos[2]);
    if changed {
        let packet = data.packet();
        for p in ctx.svc.commands.ops.online() {
            ctx.send_to(&p, packet.clone());
        }
    }
    ctx.success(
        tr(
            "commands.setworldspawn.success",
            vec![
                pos[0].into(),
                pos[1].into(),
                pos[2].into(),
                data.yaw.into(),
                data.pitch.into(),
                OVERWORLD.into(),
            ],
        ),
        true,
    );
    Ok(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_and_clamp() {
        assert_eq!(RespawnData::of([0; 3], 370.0, 100.0).yaw, 10.0);
        assert_eq!(RespawnData::of([0; 3], 180.0, -90.5).yaw, -180.0);
        assert_eq!(RespawnData::of([0; 3], 400.0, -100.0).pitch, -90.0);
        assert_eq!(wrap_degrees(-180.0), -180.0);
    }

    #[test]
    fn carry_and_borrow() {
        let mut x = Experience::default();
        x.give_points(7, 0);
        assert_eq!((x.level, x.total, x.progress), (1, 7, 0.0));
        x.give_points(-8, 0);
        assert_eq!((x.level, x.total, x.progress), (0, 0, 0.0));
        x.give_levels(i32::MAX, 0);
        x.give_levels(1, 0);
        assert_eq!(x.level, i32::MAX);
        x.give_levels(i32::MIN, 0);
        assert_eq!((x.level, x.total, x.progress), (0, 0, 0.0));
    }

    #[test]
    fn set_points_limits_and_dirty() {
        let mut x = Experience::default();
        assert!(x.take_packet().is_some());
        assert!(x.take_packet().is_none());
        assert!(!x.set_points(7));
        assert!(x.set_points(0));
        assert!(x.take_packet().is_none(), "unchanged progress");
        x.set_levels(3);
        assert!(x.take_packet().is_some());
        assert!(x.set_points(2));
        assert!(x.take_packet().is_some());
    }

    #[test]
    fn levelup_sound_rules() {
        let mut x = Experience::default();
        assert_eq!(x.give_levels(5, 110), Some(5.0 / 30.0 * 0.75));
        assert_eq!(x.give_levels(5, 110), None, "cooldown");
        assert_eq!(x.give_levels(-5, 300), None, "negative");
        assert_eq!(x.give_levels(30, 300), Some(0.75), "capped volume");
    }

    #[test]
    fn save_round_trip() {
        let s = PlayerSave {
            mode: Some(1),
            previous: Some(0),
            flying: true,
            level: 1,
            total: 10,
            progress: 0.333_333_37,
            spawn: Some(RespawnData::of([5, 64, 3], 90.0, 0.0)),
        };
        let mut out = Vec::new();
        s.encode(&mut out);
        assert_eq!(out.len(), PlayerSave::BYTES);
        let raw: [u8; PlayerSave::BYTES] = out.try_into().unwrap();
        assert_eq!(PlayerSave::decode(&raw), Some(s));
        assert!(PlayerSave::default().is_default());
    }

    #[test]
    fn abilities() {
        assert_eq!(ability_flags(1, false), 13);
        assert_eq!(ability_flags(1, true), 15);
        assert_eq!(ability_flags(3, true), 7);
        assert_eq!(ability_flags(0, true), 0);
        assert!(flying_after_change(1, true, || false));
        assert!(!flying_after_change(1, true, || true));
        assert!(flying_after_change(3, false, || true));
        assert!(!flying_after_change(2, true, || false));
    }
}
