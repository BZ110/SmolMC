//! World-task side effects of committed block commands.
//!
//! VANILLA: `world/level/Level.java` `destroyBlock(pos, true)` (level event
//! 2001 with `Block.getId(state)` for every non-fire block, then
//! `Block.dropResources`), `server/players/PlayerList.java` `broadcast`
//! (64-block radius of `ServerLevel.levelEvent`), and the neighbour updates
//! of non-strict `/setblock`, `/fill` and `/clone` placements
//! (`Level.updateNeighboursOnBlockSet`, `FallingBlock.onPlace`).
use super::*;
use smolmc_world::Material;
use std::time::Duration;

/// `ClientboundLevelEventPacket(2001, pos, stateId, false)`.
fn destroy_event(pos: [i32; 3], state: i32) -> Vec<u8> {
    let mut out = smolmc_protocol_777::login::Encoder::new(0x2f);
    out.raw(&2001i32.to_be_bytes());
    out.raw(&smolmc_protocol_777::play::pack_block_pos(pos).to_be_bytes());
    out.raw(&state.to_be_bytes());
    out.boolean(false);
    out.finish()
}

impl InstanceDir {
    pub(super) fn command_blocks(
        &mut self,
        destroyed: &[([i32; 3], Material)],
        updated: &[([i32; 3], Material)],
    ) {
        let at = Instant::now();
        for &(pos, material) in destroyed {
            if !material.is_fire() {
                let center = pos.map(|c| f64::from(c) + 0.5);
                let packets: Arc<[Vec<u8>]> = Arc::from([destroy_event(pos, material.state())]);
                let recipients: Vec<i32> = self
                    .members
                    .iter()
                    .filter(|(_, member)| {
                        let pose = member.pending.lock().unwrap().latest;
                        pose.ready
                            && (0..3)
                                .map(|i| (pose.state.position[i] - center[i]).powi(2))
                                .sum::<f64>()
                                < 64.0 * 64.0
                    })
                    .map(|(&id, _)| id)
                    .collect();
                for viewer in recipients {
                    self.critical(
                        viewer,
                        gameplay::Delivery::Packets {
                            entity: None,
                            packets: Arc::clone(&packets),
                            at,
                        },
                    );
                }
            }
        }
        let Some(ctx) = self.world_ctx() else {
            return;
        };
        if ctx.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
            for &(pos, material) in destroyed {
                // `Block.popResource`: the block centre, default pickup delay.
                let stack = items::explosion_loot(material);
                if stack == pvp::Item::Empty {
                    continue;
                }
                let Some(reservation) = self.reserve_item(ctx.item_config) else {
                    break;
                };
                self.item_spawn(
                    stack,
                    pos.map(|c| f64::from(c) + 0.5),
                    [0.0, 0.1, 0.0],
                    Duration::from_millis(500),
                    reservation,
                );
            }
        }
        for &(pos, _) in updated {
            self.sim.queue_gravity(pos);
            self.sim.queue_gravity([pos[0], pos[1] + 1, pos[2]]);
        }
        if !updated.is_empty() {
            self.fluids.notify_neighbors_from(updated, &ctx.terrain, at);
        }
        let changed: Vec<[i32; 3]> = destroyed.iter().map(|e| e.0).collect();
        self.portal_update(updated, &changed);
    }
}
