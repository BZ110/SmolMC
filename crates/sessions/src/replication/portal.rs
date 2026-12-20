//! Nether portal frames on the world's replication task.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/level/portal/PortalShape.java` (`findEmptyPortalShape` with the
//!   X axis preferred, `findAnyShape`, `calculateBottomLeft`, widths and
//!   heights 2..21 and 3..21 inside an obsidian frame, corners unchecked,
//!   `createPortalBlocks`, `isComplete`).
//! - `world/level/block/BaseFireBlock.java` `onPlace`: fire placed in a
//!   portal dimension (overworld or Nether) inside an empty valid frame
//!   becomes the portal instead.
//! - `world/level/block/NetherPortalBlock.java` `updateShape`: a change
//!   next to a portal block, along its axis or vertically, removes the
//!   portal unless the frame is still complete.
//! - `data/minecraft/tags/block/nether_portal_frame.json` (obsidian).
//!
//! DESIGN: only fire placements and block changes next to portal blocks
//! run these scans (at most 23 x 23 cells); nothing runs per tick.
use smolmc_world::Material;
use smolmc_world::collision::TerrainSnapshot;

const MAX: i32 = 21;

fn frame(m: Material) -> bool {
    m.block().name == "minecraft:obsidian"
}

fn portal(m: Material) -> bool {
    m.block().name == "minecraft:nether_portal"
}

/// `PortalShape.isEmpty`.
fn empty(m: Material) -> bool {
    m.air() || portal(m) || matches!(m.block().name, "minecraft:fire" | "minecraft:soul_fire")
}

/// `nether_portal[axis=x|z]`.
pub(super) fn portal_state(axis_x: bool) -> Material {
    Material::parse(
        "minecraft:nether_portal",
        Some(if axis_x { "axis=x" } else { "axis=z" }),
    )
    .unwrap_or(Material::Air)
}

/// The portal axis of a portal block (`true` = x).
fn axis_x(m: Material) -> bool {
    m.property("axis") != Some("z")
}

fn step(p: [i32; 3], d: [i32; 2], n: i32) -> [i32; 3] {
    [p[0] + d[0] * n, p[1], p[2] + d[1] * n]
}

/// `PortalShape.findAnyShape`: `(bottom left, right dir, width, height,
/// portal blocks inside)`, width/height 0 when invalid.
fn any_shape(
    t: &impl Fn([i32; 3]) -> Material,
    min_y: i32,
    pos: [i32; 3],
    axis_x: bool,
) -> ([i32; 3], [i32; 2], i32, i32, i32) {
    // `rightDir`: WEST for the X axis, SOUTH for Z.
    let right = if axis_x { [-1, 0] } else { [0, 1] };
    let left = [-right[0], -right[1]];
    let dist = |p: [i32; 3], d: [i32; 2]| -> i32 {
        for w in 0..=MAX {
            let at = step(p, d, w);
            let m = t(at);
            if !empty(m) {
                return if frame(m) { w } else { 0 };
            }
            if !frame(t([at[0], at[1] - 1, at[2]])) {
                break;
            }
        }
        0
    };
    // `calculateBottomLeft`.
    let mut p = pos;
    let min_y = (pos[1] - MAX).max(min_y);
    while p[1] > min_y && empty(t([p[0], p[1] - 1, p[2]])) {
        p[1] -= 1;
    }
    let edge = dist(p, left) - 1;
    if edge < 0 {
        return (pos, right, 0, 0, 0);
    }
    let bottom_left = step(p, left, edge);
    // `calculateWidth`.
    let width = dist(bottom_left, right);
    if !(2..=MAX).contains(&width) {
        return (bottom_left, right, 0, 0, 0);
    }
    // `getDistanceUntilTop`.
    let mut count = 0;
    let mut height = MAX;
    'rows: for h in 0..MAX {
        let row = [bottom_left[0], bottom_left[1] + h, bottom_left[2]];
        if !frame(t(step(row, right, -1))) || !frame(t(step(row, right, width))) {
            height = h;
            break;
        }
        for i in 0..width {
            let m = t(step(row, right, i));
            if !empty(m) {
                height = h;
                break 'rows;
            }
            if portal(m) {
                count += 1;
            }
        }
    }
    // `calculateHeight` with `hasTopFrame`.
    let top_ok = (0..width).all(|i| {
        frame(t(step(
            [bottom_left[0], bottom_left[1] + height, bottom_left[2]],
            right,
            i,
        )))
    });
    let height = if (3..=MAX).contains(&height) && top_ok {
        height
    } else {
        0
    };
    (bottom_left, right, width, height, count)
}

fn cells(bottom_left: [i32; 3], right: [i32; 2], width: i32, height: i32) -> Vec<[i32; 3]> {
    let mut v = Vec::with_capacity((width * height) as usize);
    for h in 0..height {
        for i in 0..width {
            v.push(step(
                [bottom_left[0], bottom_left[1] + h, bottom_left[2]],
                right,
                i,
            ));
        }
    }
    v
}

/// `BaseFireBlock.onPlace` -> `findEmptyPortalShape(level, pos, X)`: the
/// portal edits for fire placed at `pos`, if it lights a portal.
pub(super) fn ignite(t: &TerrainSnapshot, pos: [i32; 3]) -> Option<Vec<([i32; 3], Material)>> {
    let get = |p: [i32; 3]| t.block(p);
    for axis_x in [true, false] {
        let (bl, right, w, h, count) = any_shape(&get, t.base.bounds.min[1], pos, axis_x);
        if w >= 2 && h >= 3 && count == 0 {
            let state = portal_state(axis_x);
            return Some(
                cells(bl, right, w, h)
                    .into_iter()
                    .map(|c| (c, state))
                    .collect(),
            );
        }
    }
    None
}

/// `NetherPortalBlock.updateShape` for the blocks around `changed`: the
/// portal blocks that turn into air because their frame is no longer
/// complete (the whole connected portal, as the vanilla chain of updates
/// does).
pub(super) fn broken(
    t: &TerrainSnapshot,
    changed: &[[i32; 3]],
    removed: &[[i32; 3]],
) -> Vec<[i32; 3]> {
    // `removed`: positions about to become air (a player's own break).
    let get = |p: [i32; 3]| {
        if removed.contains(&p) {
            Material::Air
        } else {
            t.block(p)
        }
    };
    let min_y = t.base.bounds.min[1];
    let mut out: Vec<[i32; 3]> = Vec::new();
    for &c in changed {
        for d in [
            [1, 0, 0],
            [-1, 0, 0],
            [0, 1, 0],
            [0, -1, 0],
            [0, 0, 1],
            [0, 0, -1],
        ] {
            let p = [c[0] + d[0], c[1] + d[1], c[2] + d[2]];
            let m = get(p);
            if !portal(m) || out.contains(&p) {
                continue;
            }
            let ax = axis_x(m);
            // Only neighbours along the axis or vertical update the shape.
            let along = if ax { d[0] != 0 } else { d[2] != 0 };
            if !(along || d[1] != 0) || portal(get(c)) {
                continue;
            }
            let (_, _, w, h, count) = any_shape(&get, min_y, p, ax);
            if w >= 2 && h >= 3 && count == w * h {
                continue;
            }
            // Flood the connected portal blocks of this axis.
            let mut stack = vec![p];
            while let Some(q) = stack.pop() {
                if out.contains(&q) || out.len() >= (MAX * MAX) as usize {
                    continue;
                }
                let mq = get(q);
                if !portal(mq) || axis_x(mq) != ax {
                    continue;
                }
                out.push(q);
                let side = if ax { [1, 0, 0] } else { [0, 0, 1] };
                for n in [
                    [q[0] + side[0], q[1], q[2] + side[2]],
                    [q[0] - side[0], q[1], q[2] - side[2]],
                    [q[0], q[1] + 1, q[2]],
                    [q[0], q[1] - 1, q[2]],
                ] {
                    stack.push(n);
                }
            }
        }
    }
    out
}

impl super::InstanceDir {
    /// `BaseFireBlock.onPlace` for placed fire and
    /// `NetherPortalBlock.updateShape` around every changed block, after
    /// `placed` (new states) and `removed` (positions) were committed.
    pub(super) fn portal_update(&mut self, placed: &[([i32; 3], Material)], removed: &[[i32; 3]]) {
        let Some(ctx) = self.world_ctx() else {
            return;
        };
        // `Level.setBlock` registration of the sculk-sensor listeners
        // (`replication/vibration.rs`): every committed edit re-registers
        // the position; non-sensor materials drop the listener.
        self.vibration_track(placed, removed, &ctx.terrain);
        let mut edits: Vec<([i32; 3], Material)> = Vec::new();
        for &(pos, material) in placed {
            if material.is_fire()
                && let Some(cells) = ignite(&ctx.terrain, pos)
            {
                edits.extend(cells);
            }
        }
        let changed: Vec<[i32; 3]> = placed
            .iter()
            .map(|e| e.0)
            .chain(removed.iter().copied())
            .collect();
        for pos in broken(&ctx.terrain, &changed, &[]) {
            edits.push((pos, Material::Air));
        }
        if edits.is_empty() {
            return;
        }
        edits.sort_unstable_by_key(|e| e.0);
        edits.dedup_by_key(|e| e.0);
        self.portal_edits = edits;
        self.flush_portal_edits(Some((ctx.terrain, ctx.blocks)));
    }
}
