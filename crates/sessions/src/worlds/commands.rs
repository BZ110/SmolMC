//! Region reads for block commands (`/fill`, `/clone`, `/execute if
//! block(s)`, `/setblock`). One catalog lock per command reads every box it
//! needs from the committed overlay; writes go through the bounded
//! [`Worlds::submit_terrain`] transaction like every other terrain edit.
use super::*;

/// Where a world holds terrain (`Level.hasChunkAt` for SmolMC).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Extent {
    /// Imported or generated terrain: blocks exist only inside these
    /// bounds (min inclusive, max exclusive).
    Bounded { min: [i32; 3], max: [i32; 3] },
    /// The procedural flat template: every column within the horizontal
    /// bound exists; edits are allowed inside the template dimension's y
    /// range (`min_y` inclusive, `min_y + height` exclusive).
    Flat { min_y: i32, max_y: i32 },
}

impl Extent {
    /// The chunk column containing block (x, z) holds terrain.
    pub(crate) fn has_chunk(self, x: i32, z: i32) -> bool {
        let bound = smolmc_world::HORIZONTAL_BOUND as i32;
        if x.unsigned_abs() > bound as u32 || z.unsigned_abs() > bound as u32 {
            return false;
        }
        match self {
            Extent::Bounded { min, max } => {
                let (cx, cz) = (x.div_euclid(16), z.div_euclid(16));
                cx >= min[0].div_euclid(16)
                    && cx <= (max[0] - 1).div_euclid(16)
                    && cz >= min[2].div_euclid(16)
                    && cz <= (max[2] - 1).div_euclid(16)
            }
            Extent::Flat { .. } => true,
        }
    }
    /// SmolMC can store a block at `pos`.
    pub(crate) fn editable(self, pos: [i32; 3]) -> bool {
        let bound = smolmc_world::HORIZONTAL_BOUND as i32;
        if pos[0].unsigned_abs() > bound as u32 || pos[2].unsigned_abs() > bound as u32 {
            return false;
        }
        match self {
            Extent::Bounded { min, max } => (0..3).all(|i| pos[i] >= min[i] && pos[i] < max[i]),
            Extent::Flat { min_y, max_y } => pos[1] >= min_y && pos[1] < max_y,
        }
    }
}

impl Worlds {
    /// The terrain extent of `handle`.
    pub(crate) fn command_extent(&self, handle: WorldHandle) -> Result<Extent, WorldError> {
        let c = self.catalog.lock().unwrap();
        let i = c.manager.validate(handle)?;
        Ok(match &i.template.terrain {
            Some(t) => {
                // The imported terrain only stores blocks inside its bounds
                // (reads outside are air), but the editable y range is the
                // template dimension's: vanilla builds the nether 0..256
                // and the overworld -64..320 regardless of where the
                // imported/generated terrain stops.
                let dim = i.template.signature.dimension;
                Extent::Bounded {
                    min: [
                        t.bounds.min[0],
                        t.bounds.min[1].max(dim.min_y),
                        t.bounds.min[2],
                    ],
                    max: [
                        t.bounds.max[0],
                        t.bounds.max[1].max(dim.min_y + dim.height),
                        t.bounds.max[2],
                    ],
                }
            }
            None => {
                let dim = i.template.signature.dimension;
                Extent::Flat {
                    min_y: dim.min_y,
                    max_y: dim.min_y + dim.height,
                }
            }
        })
    }

    /// The synchronised `dimension_type` holder id of the world's template
    /// (`ServerPlayer.createCommonSpawnInfo`'s `dimensionTypeRegistration`).
    pub(crate) fn template_dimension_key(&self, handle: WorldHandle) -> Result<i32, WorldError> {
        let c = self.catalog.lock().unwrap();
        Ok(c.manager.validate(handle)?.template.signature.dimension.key)
    }

    /// Committed blocks of each inclusive box, x fastest, then y, then z
    /// (`BlockPos.betweenClosed` order). The caller bounds the volume.
    pub(crate) fn command_read(
        &self,
        handle: WorldHandle,
        boxes: &[([i32; 3], [i32; 3])],
    ) -> Result<Vec<Vec<Material>>, WorldError> {
        let c = self.catalog.lock().unwrap();
        let i = c.manager.validate(handle)?;
        Ok(boxes
            .iter()
            .map(|&(min, max)| {
                let size: [usize; 3] =
                    std::array::from_fn(|a| (i64::from(max[a]) - i64::from(min[a]) + 1) as usize);
                let mut out = Vec::with_capacity(size[0] * size[1] * size[2]);
                for z in min[2]..=max[2] {
                    for y in min[1]..=max[1] {
                        for x in min[0]..=max[0] {
                            let p = [x, y, z];
                            out.push(
                                i.overlay
                                    .override_at(p)
                                    .unwrap_or_else(|| i.template.material(p)),
                            );
                        }
                    }
                }
                out
            })
            .collect())
    }
}
