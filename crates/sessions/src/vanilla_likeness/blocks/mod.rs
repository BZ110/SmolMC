//! Blocks: mining, drops, placement, block updates and environment.
//!
//! Sources (`unz/net/minecraft/...`): `server/level/ServerPlayerGameMode`,
//! `server/network/ServerGamePacketListenerImpl` (handlePlayerAction,
//! handleUseItemOn, ackBlockChangesUpTo, tick), `world/level/block/**`,
//! `world/item/BlockItem`, `world/item/context/BlockPlaceContext`,
//! `world/level/material/*Fluid`, `world/entity/item/*`, data
//! `unz/data/minecraft/{tags/block,loot_table/blocks}`.
//! See `docs/vanilla-likeness/areas/blocks.md`.
#![allow(non_snake_case)]
mod doors_farming;
mod drops;
mod explosions;
mod families_catalog;
mod fire_neighbors;
mod fluids;
mod hoppers_dispensers;
mod jukebox_discs_catalog;
mod mechanics_deep;
mod placement;
mod placement_generated;
mod placement_matrix;
mod redstone;
mod terracotta_and_falling_catalog;
mod tools_durability_catalog;
pub mod generated;
pub mod reference;
pub mod util;
pub(crate) mod mining_matrix;

mod cake_matrix;

mod transform_matrix;

mod soil_transform;

mod candle_matrix;

mod snow_layers;

mod cauldron_matrix;

mod note_instruments;

mod potted_matrix;
mod compost_matrix;
mod waterlog_bucket;

mod pumpkin_carve;

mod copper_wax;
