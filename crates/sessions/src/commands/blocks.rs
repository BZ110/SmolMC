//! `/setblock`, `/fill`, `/clone` and the block reads `/execute` shares.
//!
//! VANILLA: `server/commands/SetBlockCommand.java`, `FillCommand.java`,
//! `CloneCommands.java`; `commands/arguments/coordinates/BlockPosArgument.java`
//! (`getLoadedBlockPos`: `argument.pos.unloaded` before
//! `argument.pos.outofworld`); `commands/arguments/blocks/BlockStateParser.java`
//! and `BlockPredicateArgument.java`; `world/level/Level.java`
//! (`destroyBlock`, `isInWorldBounds`: y -64..319 in the overworld);
//! gamerule `max_block_modifications` (`world/level/gamerules/GameRules.java`).
//!
//! A command reads every block it needs from the committed overlay under
//! one catalog lock, computes the vanilla count and the final states, and
//! queues one bounded terrain transaction per `MAX_EDIT_BATCH` edits on the
//! shared lighting worker. The feedback is sent once the edit commits.
//! Placements outside the stored terrain bounds fail with `command.failed`
//! (SmolMC has no blocks there); chunk columns outside them are unloaded.
use super::block_tags::BLOCK_TAGS;
use super::reader::CommandError;
use super::{Ctx, Deferred, tr};
use crate::replication::WorldOp;
use crate::worlds::commands::Extent;
use smolmc_protocol_777::pvp;
use smolmc_protocol_777::text::{Arg, Component};
use smolmc_world::{MAX_EDIT_BATCH, Material, WorldError, WorldHandle};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

type R<T> = Result<T, CommandError>;

/// `LevelHeightAccessor` of the overworld: min y and height.
const MIN_Y: i32 = -64;
const MAX_Y: i32 = 320;

fn failed() -> CommandError {
    CommandError::new("command.failed")
}

// ---------------------------------------------------------------------------
// World access.
// ---------------------------------------------------------------------------

/// Loaded chunk columns of a level (`ServerLevel.hasChunkAt`). SmolMC
/// holds every chunk of its stored terrain, and streams an empty chunk for
/// every other column within `VIEW_RADIUS` of a player in the world. The
/// overworld and the provisioned Nether hold chunks; the End loads nothing.
#[derive(Clone, Default)]
pub(super) struct Chunks {
    ext: Option<Extent>,
    views: Vec<(i32, i32)>,
}

impl Chunks {
    /// The chunk column of `pos` is loaded.
    pub(super) fn has(&self, pos: [i32; 3]) -> bool {
        let Some(ext) = self.ext else {
            return false;
        };
        if ext.has_chunk(pos[0], pos[2]) {
            return true;
        }
        let bound = smolmc_world::HORIZONTAL_BOUND as u32;
        let (cx, cz) = (pos[0].div_euclid(16), pos[2].div_euclid(16));
        pos[0].unsigned_abs() <= bound
            && pos[2].unsigned_abs() <= bound
            && self.views.iter().any(|&(x, z)| {
                (cx - x).abs() <= smolmc_world::VIEW_RADIUS
                    && (cz - z).abs() <= smolmc_world::VIEW_RADIUS
            })
    }
    /// SmolMC can store a block at `pos`.
    fn editable(&self, pos: [i32; 3]) -> bool {
        self.ext.is_some_and(|e| e.editable(pos))
    }
}

/// The loaded chunks of the source world, as the overworld (`overworld`)
/// or as another level.
pub(super) fn chunks_of(ctx: &Ctx<'_>, overworld: bool) -> R<Chunks> {
    if !overworld {
        return Ok(Chunks::default());
    }
    let ext = ctx
        .svc
        .worlds
        .command_extent(ctx.src.world)
        .map_err(|_| failed())?;
    let world = ctx.src.world.id.0;
    let views = ctx
        .svc
        .commands
        .ops
        .online()
        .iter()
        .filter(|t| t.cell.world.load(Relaxed) == world)
        .map(|t| {
            let p = t.cell.pos();
            (
                (p[0].floor() as i32).div_euclid(16),
                (p[2].floor() as i32).div_euclid(16),
            )
        })
        .collect();
    Ok(Chunks {
        ext: Some(ext),
        views,
    })
}

/// The loaded chunks of the source level. The overworld and the Nether are
/// both provisioned instances; another level (the End) is unloaded.
pub(super) fn chunks(ctx: &Ctx<'_>) -> R<Chunks> {
    chunks_of(ctx, ctx.src.dimension <= 1)
}

/// `BlockPosArgument.getBlockPos`: `BlockPos.containing` of the position.
pub(super) fn block_pos(ctx: &Ctx<'_>, name: &str) -> Option<[i32; 3]> {
    ctx.position(name)
        .map(|p| p.map(|v| v.floor().clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32))
}

fn check_loaded(level: &Chunks, pos: [i32; 3]) -> R<[i32; 3]> {
    if !level.has(pos) {
        Err(CommandError::new("argument.pos.unloaded"))
    } else if !(MIN_Y..MAX_Y).contains(&pos[1]) {
        Err(CommandError::new("argument.pos.outofworld"))
    } else {
        Ok(pos)
    }
}

/// `BlockPosArgument.getLoadedBlockPos`.
pub(super) fn loaded_pos(ctx: &Ctx<'_>, name: &str) -> R<[i32; 3]> {
    let pos = block_pos(ctx, name).ok_or_else(failed)?;
    check_loaded(&chunks(ctx)?, pos)
}

/// One committed block of the source level.
pub(super) fn read_one(ctx: &Ctx<'_>, pos: [i32; 3]) -> R<Material> {
    Ok(read(ctx, &[(pos, pos)])?.remove(0).remove(0))
}

/// Committed blocks of inclusive boxes (x fastest, then y, then z).
pub(super) fn read(ctx: &Ctx<'_>, boxes: &[([i32; 3], [i32; 3])]) -> R<Vec<Vec<Material>>> {
    ctx.svc
        .worlds
        .command_read(ctx.src.world, boxes)
        .map_err(|_| failed())
}

/// `BoundingBox.fromCorners`.
fn corners(a: [i32; 3], b: [i32; 3]) -> ([i32; 3], [i32; 3]) {
    (
        std::array::from_fn(|i| a[i].min(b[i])),
        std::array::from_fn(|i| a[i].max(b[i])),
    )
}

fn span(min: [i32; 3], max: [i32; 3]) -> [i64; 3] {
    std::array::from_fn(|i| i64::from(max[i]) - i64::from(min[i]) + 1)
}

fn volume(min: [i32; 3], max: [i32; 3]) -> i64 {
    span(min, max).iter().product()
}

/// Positions of a box in [`read`] order.
fn positions(min: [i32; 3], max: [i32; 3]) -> impl Iterator<Item = [i32; 3]> {
    (min[2]..=max[2]).flat_map(move |z| {
        (min[1]..=max[1]).flat_map(move |y| (min[0]..=max[0]).map(move |x| [x, y, z]))
    })
}

/// The source world's `max_block_modifications` game rule.
fn limit(ctx: &Ctx<'_>) -> i32 {
    crate::gamerules::of(ctx.src.world.id).get(crate::gamerules::Rule::MaxBlockModifications)
}

// ---------------------------------------------------------------------------
// Block states and predicates.
// ---------------------------------------------------------------------------

/// Splits `id[props]{nbt}` input into the namespaced id, its property
/// list and the raw `{nbt}` text (when present).
fn split(raw: &str) -> (String, Vec<(String, String)>, Option<String>) {
    let tag = raw.starts_with('#');
    let body = raw.strip_prefix('#').unwrap_or(raw);
    let end = body.find(['[', '{']).unwrap_or(body.len());
    let id = super::args::normalize_identifier(&body[..end]).unwrap_or_default();
    let mut props = Vec::new();
    if body[end..].starts_with('[')
        && let Some(close) = body[end..].find(']')
    {
        for part in body[end + 1..end + close].split(',') {
            if let Some((k, v)) = part.split_once('=') {
                let v = v.trim().trim_matches(|c| c == '"' || c == '\'');
                props.push((k.trim().to_owned(), v.to_owned()));
            }
        }
    }
    let nbt = body.find('{').map(|start| body[start..].to_owned());
    (if tag { format!("#{id}") } else { id }, props, nbt)
}

/// A numeric NBT tag as `i64` (`Slot`/`count` accept any integer tag).
/// LIMIT: the command SNBT parser keeps `0b`-style suffixed literals as
/// unquoted strings (the `b` collides with the binary prefix), so the
/// numeric suffix is normalized here instead of the shared parser.
fn tag_i64(tag: &super::snbt::Tag) -> Option<i64> {
    match tag {
        super::snbt::Tag::Byte(v) => Some(i64::from(*v)),
        super::snbt::Tag::Short(v) => Some(i64::from(*v)),
        super::snbt::Tag::Int(v) => Some(i64::from(*v)),
        super::snbt::Tag::Long(v) => Some(*v),
        super::snbt::Tag::String(s) => {
            let body = s.strip_suffix(['b', 'B', 's', 'S', 'l', 'L', 'f', 'F', 'd', 'D'])?;
            body.parse().ok()
        }
        _ => None,
    }
}

/// The `Items` container of a setblock block-entity NBT:
/// `Items:[{Slot:0b,id:"minecraft:arrow",count:1}, ...]`
/// (`DispenserBlockEntity`'s `Container`). Entries whose slot is outside
/// `0..9`, whose id is unknown, or whose count is outside `1..=64` are
/// dropped; a repeated slot keeps the later entry (`Container.setItem`
/// overwrites). LIMIT: `/fill` and `/clone` carry no NBT here, and the
/// loot-table container (`LootTable` key) is not unpacked.
fn container_items(nbt: Option<&str>) -> Vec<(u8, pvp::Item)> {
    let Some(nbt) = nbt else {
        return Vec::new();
    };
    let mut reader = super::reader::Reader::new(nbt);
    let Ok(compound) = super::snbt::parse_compound(&mut reader) else {
        return Vec::new();
    };
    let Some(super::snbt::Tag::List(entries)) = compound.get("Items") else {
        return Vec::new();
    };
    let mut slots: [Option<pvp::Item>; 9] = std::array::from_fn(|_| None);
    for entry in entries {
        let super::snbt::Tag::Compound(fields) = entry else {
            continue;
        };
        let Some(slot) = fields
            .iter()
            .find(|(k, _)| k == "Slot")
            .and_then(|(_, v)| tag_i64(v))
            .and_then(|v| u8::try_from(v).ok())
            .filter(|v| *v < 9)
        else {
            continue;
        };
        let Some(id) = fields
            .iter()
            .find(|(k, _)| k == "id")
            .and_then(|(_, v)| v.as_str())
        else {
            continue;
        };
        let Some(count) = fields
            .iter()
            .find(|(k, _)| k == "count")
            .and_then(|(_, v)| tag_i64(v))
            .filter(|v| (1..=64).contains(v))
            .and_then(|v| u8::try_from(v).ok())
        else {
            continue;
        };
        let Some(item) = pvp::Item::named(id, count) else {
            continue;
        };
        slots[usize::from(slot)] = Some(item);
    }
    slots
        .into_iter()
        .enumerate()
        .filter_map(|(slot, item)| item.map(|item| (slot as u8, item)))
        .collect()
}

/// `RecipesUsed` compound of the block NBT: resolved recipe names as
/// `SMELTING` indices with their use counts (vanilla's map is unbounded;
/// the BE stores 8 distinct recipes, repeats merge). Unresolvable names
/// are dropped — vanilla's recipe holder codec cannot resolve them either.
fn recipes_used(nbt: Option<&str>) -> [(u16, u32); 8] {
    let mut out = [(0u16, 0u32); 8];
    let Some(nbt) = nbt else {
        return out;
    };
    let mut reader = super::reader::Reader::new(nbt);
    let Ok(compound) = super::snbt::parse_compound(&mut reader) else {
        return out;
    };
    let Some(super::snbt::Tag::Compound(entries)) = compound.get("RecipesUsed") else {
        return out;
    };
    for (name, value) in entries {
        let Some(count) = tag_i64(value).and_then(|v| u32::try_from(v).ok()) else {
            continue;
        };
        let Some(idx) = crate::furnace::smelt_index(name) else {
            continue;
        };
        let slot = out
            .iter()
            .position(|(i, _)| *i == idx)
            .or_else(|| out.iter().position(|&(_, n)| n == 0));
        if let Some(slot) = slot {
            out[slot] = (idx, out[slot].1.saturating_add(count));
        }
    }
    out
}

/// `BlockStateParser` + `BlockInput.getState`: the default state of the
/// block with the given properties applied.
pub(super) fn parse_state(raw: &str) -> R<Material> {
    let (id, props, _) = split(raw);
    let Some(default) = Material::parse(&id, None) else {
        return Err(failed());
    };
    let row = default.block();
    for (k, _) in &props {
        if !row.properties().any(|(n, _)| n == k) {
            return Err(CommandError::with_args(
                "argument.block.property.unknown",
                vec![Arg::Str(id.clone().into()), Arg::Str(k.clone().into())],
            ));
        }
    }
    let mut assignment = String::new();
    for (name, values) in row.properties() {
        let value = match props.iter().rev().find(|(k, _)| k == name) {
            Some((k, v)) => {
                if !values.contains(&v.as_str()) {
                    return Err(CommandError::with_args(
                        "argument.block.property.invalid",
                        vec![
                            Arg::Str(id.clone().into()),
                            Arg::Str(v.clone().into()),
                            Arg::Str(k.clone().into()),
                        ],
                    ));
                }
                v.as_str()
            }
            None => default.property(name).unwrap_or_default(),
        };
        if !assignment.is_empty() {
            assignment.push(',');
        }
        assignment.push_str(name);
        assignment.push('=');
        assignment.push_str(value);
    }
    Material::parse(&id, Some(&assignment)).ok_or_else(failed)
}

/// Membership of `block` (no namespace) in block tag `tag` (no namespace).
fn tag_contains(tag: &str, block: &str, depth: u8) -> Option<bool> {
    let i = BLOCK_TAGS.binary_search_by(|(n, _)| (*n).cmp(tag)).ok()?;
    if depth > 16 {
        return Some(false);
    }
    Some(BLOCK_TAGS[i].1.iter().any(|e| match e.strip_prefix('#') {
        Some(t) => tag_contains(t, block, depth + 1).unwrap_or(false),
        None => *e == block,
    }))
}

/// `BlockPredicateArgument`: a block id or `#tag`, plus property values.
pub(super) struct Predicate {
    id: String,
    tag: bool,
    props: Vec<(String, String)>,
}

impl Predicate {
    pub(super) fn parse(raw: &str) -> R<Self> {
        let (id, props, _) = split(raw);
        let tag = id.starts_with('#');
        let id = id.trim_start_matches('#').to_owned();
        if tag {
            let bare = id.strip_prefix("minecraft:").unwrap_or(&id);
            if BLOCK_TAGS
                .binary_search_by(|(n, _)| (*n).cmp(bare))
                .is_err()
            {
                return Err(CommandError::with_args(
                    "arguments.block.tag.unknown",
                    vec![Arg::Str(id.into())],
                ));
            }
        }
        Ok(Self { id, tag, props })
    }
    pub(super) fn test(&self, m: Material) -> bool {
        let info = m.info();
        let name_ok = if self.tag {
            let tag = self.id.strip_prefix("minecraft:").unwrap_or(&self.id);
            let block = info.name.strip_prefix("minecraft:").unwrap_or(info.name);
            tag_contains(tag, block, 0).unwrap_or(false)
        } else {
            info.name == self.id
        };
        name_ok
            && self
                .props
                .iter()
                .all(|(k, v)| m.property(k) == Some(v.as_str()))
    }
}

fn predicate(ctx: &Ctx<'_>, name: &str) -> R<Option<Predicate>> {
    match ctx.str(name) {
        Some(raw) => Predicate::parse(raw).map(Some),
        None => Ok(None),
    }
}

// ---------------------------------------------------------------------------
// Terrain jobs.
// ---------------------------------------------------------------------------

/// A computed block command: the edits, their side effects and the
/// feedback sent once they commit.
pub struct Job {
    /// The executing source (`execute as` keeps its own display name).
    src: super::source::Source,
    world: WorldHandle,
    edits: Vec<([i32; 3], Material)>,
    destroyed: Vec<([i32; 3], Material)>,
    updated: Vec<([i32; 3], Material)>,
    /// `Items` container data of the placements that carried block-entity
    /// NBT (`/setblock` only; `/fill` and `/clone` model no NBT).
    // Shared block-entity `Items` payload across /setblock, /fill, /clone.
    #[allow(clippy::type_complexity)]
    items: Vec<([i32; 3], Vec<(u8, pvp::Item)>)>,
    #[allow(clippy::type_complexity)]
    /// Furnace BE placements with their `RecipesUsed` data and bench
    /// (`/setblock` only): (pos, used, bench).
    furnaces: Vec<([i32; 3], [(u16, u32); 8], u8)>,
    message: Component,
}

impl Job {
    /// Commits the edits (one bounded transaction per `MAX_EDIT_BATCH`),
    /// then sends the world-task side effects and the feedback.
    pub async fn finish(self, ctx: &mut Ctx<'_>) {
        let worlds = &ctx.svc.worlds;
        let mut result = Ok(());
        'batches: for batch in self.edits.chunks(MAX_EDIT_BATCH) {
            let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
            loop {
                let (tx, rx) = tokio::sync::oneshot::channel();
                match worlds.submit_terrain(
                    self.world,
                    batch.to_vec(),
                    false,
                    None,
                    crate::worlds::lighting::Reply::Control(tx),
                ) {
                    Ok(()) => {
                        result = rx.await.unwrap_or(Err(WorldError::Busy));
                        if result.is_err() {
                            break 'batches;
                        }
                        break;
                    }
                    // Another transaction holds the world's lighting slot.
                    Err(WorldError::Busy) if tokio::time::Instant::now() < deadline => {
                        tokio::time::sleep(Duration::from_millis(2)).await;
                    }
                    Err(e) => {
                        result = Err(e);
                        break 'batches;
                    }
                }
            }
        }
        if result.is_err() {
            ctx.out.failure(&self.src, Component::key("command.failed"));
            return;
        }
        if (!self.destroyed.is_empty() || !self.updated.is_empty())
            && let Some(hub) = ctx.svc.replication.get()
        {
            let _ = hub.control_world(
                self.world.id,
                WorldOp::CommandBlocks {
                    destroyed: self.destroyed,
                    updated: self.updated,
                    items: self.items,
                    furnaces: self.furnaces,
                },
            );
        }
        let ops = std::sync::Arc::clone(&ctx.svc.commands.ops);
        ctx.out
            .success(&ops, ctx.svc.commands.rules, &self.src, self.message, true);
    }
}

/// Queues `job`, or sends its feedback now when nothing changes.
fn submit(ctx: &mut Ctx<'_>, level: &Chunks, job: Job) -> R<()> {
    if job.edits.is_empty() && job.destroyed.is_empty() {
        ctx.success(job.message, true);
        return Ok(());
    }
    if !job.edits.iter().all(|(p, _)| level.editable(*p)) {
        return Err(failed());
    }
    ctx.deferred.push(Deferred::Blocks(Box::new(job)));
    Ok(())
}

/// `Level.destroyBlock`: the state left behind (the fluid's legacy block,
/// else air) and whether the block was destroyed.
fn destroy(current: Material) -> (Material, bool) {
    if current.air() {
        return (current, false);
    }
    let after = if current.is_fluid() {
        current
    } else {
        Material::Air
    };
    (after, after != current)
}

// ---------------------------------------------------------------------------
// Commands.
// ---------------------------------------------------------------------------

/// `SetBlockCommand.setBlock`.
pub fn setblock(ctx: &mut Ctx<'_>) -> R<i32> {
    let level = chunks(ctx)?;
    let pos = check_loaded(&level, block_pos(ctx, "pos").ok_or_else(failed)?)?;
    let raw = ctx.str("block").unwrap_or("");
    let state = parse_state(raw)?;
    let (_, _, nbt) = split(raw);
    let strict = ctx.literal("strict");
    let current = read_one(ctx, pos)?;
    if ctx.literal("keep") && !current.air() {
        return Err(CommandError::new("commands.setblock.failed"));
    }
    let mut destroyed = Vec::new();
    let (after, place) = if ctx.literal("destroy") {
        let (after, _) = destroy(current);
        if !current.air() {
            destroyed.push((pos, current));
        }
        (after, !state.air() || !after.air())
    } else {
        (current, true)
    };
    if place && state == after {
        return Err(CommandError::new("commands.setblock.failed"));
    }
    let end = if place { state } else { after };
    let message = tr(
        "commands.setblock.success",
        vec![pos[0].into(), pos[1].into(), pos[2].into()],
    );
    let edits = if end != current {
        vec![(pos, end)]
    } else {
        Vec::new()
    };
    let updated = if strict { Vec::new() } else { edits.clone() };
    let items = if edits.is_empty() {
        Vec::new()
    } else {
        vec![(pos, container_items(nbt.as_deref()))]
    };
    // `RecipesUsed` of a furnace BE placement: `Level.setBlockState`
    // replaces the block entity with the stored recipe uses.
    let furnaces = if edits.is_empty() {
        Vec::new()
    } else if let Some(bench) = end.furnace_type() {
        vec![(pos, recipes_used(nbt.as_deref()), bench)]
    } else {
        Vec::new()
    };
    submit(
        ctx,
        &level,
        Job {
            src: ctx.src.clone(),
            world: ctx.src.world,
            edits,
            destroyed,
            updated,
            items,
            furnaces,
            message,
        },
    )?;
    Ok(1)
}

#[derive(Clone, Copy, PartialEq)]
enum FillMode {
    Replace,
    Outline,
    Hollow,
    Destroy,
}

/// `FillCommand.fillBlocks`.
pub fn fill(ctx: &mut Ctx<'_>) -> R<i32> {
    let level = chunks(ctx)?;
    let from = check_loaded(&level, block_pos(ctx, "from").ok_or_else(failed)?)?;
    let to = check_loaded(&level, block_pos(ctx, "to").ok_or_else(failed)?)?;
    let target = parse_state(ctx.str("block").unwrap_or(""))?;
    let filter = predicate(ctx, "filter")?;
    let keep = ctx.literal("keep");
    let strict = ctx.literal("strict");
    let mode = if ctx.literal("outline") {
        FillMode::Outline
    } else if ctx.literal("hollow") {
        FillMode::Hollow
    } else if ctx.literal("destroy") {
        FillMode::Destroy
    } else {
        FillMode::Replace
    };
    let (min, max) = corners(from, to);
    let area = volume(min, max);
    let limit = limit(ctx);
    if area > i64::from(limit) {
        return Err(CommandError::with_args(
            "commands.fill.toobig",
            vec![limit.into(), Arg::Long(area)],
        ));
    }
    let current = read(ctx, &[(min, max)])?.remove(0);
    let mut count = 0i32;
    let mut edits = Vec::new();
    let mut destroyed = Vec::new();
    for (pos, &old) in positions(min, max).zip(&current) {
        if keep && !old.air() {
            continue;
        }
        if filter.as_ref().is_some_and(|f| !f.test(old)) {
            continue;
        }
        let (after, affected) = if mode == FillMode::Destroy {
            if !old.air() && !old.is_fire() {
                destroyed.push((pos, old));
            }
            destroy(old)
        } else {
            (old, false)
        };
        let shell = (0..3).any(|i| pos[i] == min[i] || pos[i] == max[i]);
        let block = match mode {
            FillMode::Outline if !shell => None,
            FillMode::Hollow if !shell => Some(Material::Air),
            _ => Some(target),
        };
        let end = match block {
            Some(b) if b != after => {
                count += 1;
                b
            }
            _ => {
                count += i32::from(affected);
                after
            }
        };
        if end != old {
            edits.push((pos, end));
        }
    }
    if count == 0 {
        return Err(CommandError::new("commands.fill.failed"));
    }
    let message = tr("commands.fill.success", vec![count.into()]);
    let updated = if strict { Vec::new() } else { edits.clone() };
    submit(
        ctx,
        &level,
        Job {
            src: ctx.src.clone(),
            world: ctx.src.world,
            edits,
            destroyed,
            updated,
            items: Vec::new(),
            furnaces: Vec::new(),
            message,
        },
    )?;
    Ok(count)
}

#[derive(Clone, Copy, PartialEq)]
enum CloneMode {
    Force,
    Move,
    Normal,
}

/// `DimensionArgument.getDimension` for `clone from|to`, defaulting to
/// the source level.
fn dimension_of(ctx: &Ctx<'_>, name: &str) -> R<u8> {
    match ctx.str(name) {
        None => Ok(ctx.src.dimension),
        Some(id) => super::exec::dimension_index(id).ok_or_else(|| {
            CommandError::with_args(
                "argument.dimension.invalid",
                vec![Arg::Str(id.to_owned().into())],
            )
        }),
    }
}

/// `CloneCommands.clone`.
pub fn clone(ctx: &mut Ctx<'_>) -> R<i32> {
    // Only the overworld holds blocks; another level is unloaded.
    let from_dim = dimension_of(ctx, "sourceDimension")?;
    let to_dim = dimension_of(ctx, "targetDimension")?;
    let from_level = chunks_of(ctx, from_dim == 0)?;
    let level = chunks_of(ctx, to_dim == 0)?;
    let same_level = from_dim == to_dim;
    let begin = check_loaded(&from_level, block_pos(ctx, "begin").ok_or_else(failed)?)?;
    let end = check_loaded(&from_level, block_pos(ctx, "end").ok_or_else(failed)?)?;
    let dest = check_loaded(&level, block_pos(ctx, "destination").ok_or_else(failed)?)?;
    let strict = ctx.literal("strict");
    let mode = if ctx.literal("force") {
        CloneMode::Force
    } else if ctx.literal("move") {
        CloneMode::Move
    } else {
        CloneMode::Normal
    };
    let masked = ctx.literal("masked");
    let filter = predicate(ctx, "filter")?;
    let (min, max) = corners(begin, end);
    let len = span(min, max);
    let dmax: [i32; 3] = std::array::from_fn(|i| {
        (i64::from(dest[i]) + len[i] - 1).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
    });
    let (dmin, dmax) = corners(dest, dmax);
    let intersects = (0..3).all(|i| max[i] >= dmin[i] && min[i] <= dmax[i]);
    if mode == CloneMode::Normal && same_level && intersects {
        return Err(CommandError::new("commands.clone.overlap"));
    }
    let area = volume(min, max);
    let limit = limit(ctx);
    if area > i64::from(limit) {
        return Err(CommandError::with_args(
            "commands.clone.toobig",
            vec![limit.into(), Arg::Long(area)],
        ));
    }
    // `Level.hasChunksAt` over both boxes.
    let chunks_loaded = |l: &Chunks, a: [i32; 3], b: [i32; 3]| {
        (a[0].div_euclid(16)..=b[0].div_euclid(16)).all(|cx| {
            (a[2].div_euclid(16)..=b[2].div_euclid(16)).all(|cz| l.has([cx * 16, 0, cz * 16]))
        })
    };
    if !chunks_loaded(&from_level, min, max) || !chunks_loaded(&level, dmin, dmax) {
        return Err(CommandError::new("argument.pos.unloaded"));
    }
    let mut boxes = read(ctx, &[(min, max), (dmin, dmax)])?;
    let dest_now = boxes.pop().unwrap_or_default();
    let source = boxes.pop().unwrap_or_default();
    let offset: [i32; 3] = std::array::from_fn(|i| dmin[i] - min[i]);
    let mut count = 0;
    // Final states: MOVE clears the included sources first, then every
    // included source lands at the destination (`setBlock` from barrier,
    // so even an identical state counts).
    let mut writes: Vec<([i32; 3], Material)> = Vec::new();
    let mut placed = Vec::new();
    for (pos, &state) in positions(min, max).zip(&source) {
        let include = if masked {
            !state.air()
        } else {
            filter.as_ref().is_none_or(|f| f.test(state))
        };
        if !include {
            continue;
        }
        if mode == CloneMode::Move {
            writes.push((pos, Material::Air));
        }
        let to: [i32; 3] = std::array::from_fn(|i| pos[i] + offset[i]);
        placed.push((to, state));
        count += 1;
    }
    if count == 0 {
        return Err(CommandError::new("commands.clone.failed"));
    }
    writes.extend(placed);
    // Last write wins; drop writes that leave a block unchanged.
    let current_at = |p: [i32; 3]| -> Material {
        let inside = |lo: [i32; 3], hi: [i32; 3]| (0..3).all(|i| p[i] >= lo[i] && p[i] <= hi[i]);
        let index = |lo: [i32; 3], hi: [i32; 3]| {
            let s = span(lo, hi);
            ((i64::from(p[2] - lo[2]) * s[1] + i64::from(p[1] - lo[1])) * s[0]
                + i64::from(p[0] - lo[0])) as usize
        };
        if inside(dmin, dmax) {
            dest_now[index(dmin, dmax)]
        } else {
            source[index(min, max)]
        }
    };
    let mut edits: Vec<([i32; 3], Material)> = Vec::with_capacity(writes.len());
    {
        let mut order: Vec<usize> = (0..writes.len()).collect();
        order.sort_by_key(|&i| (writes[i].0, std::cmp::Reverse(i)));
        let mut last = None;
        for i in order {
            let (p, m) = writes[i];
            if last == Some(p) {
                continue;
            }
            last = Some(p);
            if current_at(p) != m {
                edits.push((p, m));
            }
        }
    }
    let message = tr("commands.clone.success", vec![count.into()]);
    let updated = if strict { Vec::new() } else { edits.clone() };
    submit(
        ctx,
        &level,
        Job {
            src: ctx.src.clone(),
            world: ctx.src.world,
            edits,
            destroyed: Vec::new(),
            updated,
            items: Vec::new(),
            furnaces: Vec::new(),
            message,
        },
    )?;
    Ok(count)
}

/// `ExecuteCommand.checkRegions`: the number of compared blocks when every
/// source block equals its destination, else `None`.
pub(super) fn compare_regions(ctx: &Ctx<'_>, masked: bool) -> R<Option<i32>> {
    let level = chunks(ctx)?;
    let start = check_loaded(&level, block_pos(ctx, "start").ok_or_else(failed)?)?;
    let end = check_loaded(&level, block_pos(ctx, "end").ok_or_else(failed)?)?;
    let dest = check_loaded(&level, block_pos(ctx, "destination").ok_or_else(failed)?)?;
    let (min, max) = corners(start, end);
    let area = volume(min, max);
    if area > 32768 {
        return Err(CommandError::with_args(
            "commands.execute.blocks.toobig",
            vec![32768i32.into(), Arg::Long(area)],
        ));
    }
    let len = span(min, max);
    let dmax: [i32; 3] = std::array::from_fn(|i| (i64::from(dest[i]) + len[i] - 1) as i32);
    let mut boxes = read(ctx, &[(min, max), (dest, dmax)])?;
    let other = boxes.pop().unwrap_or_default();
    let source = boxes.pop().unwrap_or_default();
    let mut count = 0;
    for (a, b) in source.iter().zip(&other) {
        // `sourceBlock.is(Blocks.AIR)`: plain air only.
        if masked && *a == Material::Air {
            continue;
        }
        if a != b {
            return Ok(None);
        }
        count += 1;
    }
    Ok(Some(count))
}

/// The heightmap height of a column (`Level.getHeight`): one above the
/// highest block matching the heightmap type, or the level's min y.
pub(super) fn surface(ctx: &Ctx<'_>, x: i32, z: i32, kind: &str) -> R<i32> {
    let column = read(ctx, &[([x, MIN_Y, z], [x, MAX_Y - 1, z])])?.remove(0);
    let matches = |m: Material| -> bool {
        match kind {
            "world_surface" | "world_surface_wg" => !m.air(),
            "ocean_floor" | "ocean_floor_wg" => m.solid(),
            "motion_blocking_no_leaves" => {
                (m.solid() || m.is_fluid()) && !m.info().name.ends_with("_leaves")
            }
            _ => m.solid() || m.is_fluid(),
        }
    };
    Ok(column
        .iter()
        .rposition(|&m| matches(m))
        .map_or(MIN_Y, |i| MIN_Y + i as i32 + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_predicates_and_tags_follow_vanilla_data() {
        assert_eq!(parse_state("minecraft:stone").unwrap(), Material::Stone);
        assert_eq!(parse_state("sand").unwrap(), Material::Sand);
        let gb = parse_state("grass_block").unwrap();
        assert_eq!(gb, Material::GrassBlock);
        let snowy = parse_state("grass_block[snowy=true]").unwrap();
        assert!(snowy.info().properties.contains("snowy=true"));
        assert!(parse_state("grass_block[bogus=1]").is_err());
        let p = Predicate::parse("#minecraft:grass_blocks").unwrap();
        assert!(p.test(gb) && !p.test(Material::Dirt));
        assert!(Predicate::parse("#dirt").unwrap().test(Material::Dirt));
        assert!(!Predicate::parse("#dirt").unwrap().test(gb));
        assert!(Predicate::parse("#nope").is_err());
        assert!(
            Predicate::parse("grass_block[snowy=false]")
                .unwrap()
                .test(gb)
        );
        assert!(
            !Predicate::parse("grass_block[snowy=true]")
                .unwrap()
                .test(gb)
        );
        let order: Vec<[i32; 3]> = positions([0, 0, 0], [1, 1, 0]).collect();
        assert_eq!(order, [[0, 0, 0], [1, 0, 0], [0, 1, 0], [1, 1, 0]]);
        assert!(BLOCK_TAGS.windows(2).all(|w| w[0].0 < w[1].0));
    }
}
