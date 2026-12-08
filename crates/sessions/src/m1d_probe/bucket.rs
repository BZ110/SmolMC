use super::*;
use crate::gameplay::{InventoryPolicy, ItemConfig};
use smolmc_world::{SlabHalf, SlabKind};
use wire::pvp::Item;

fn down_bucket(sequence: i32) -> Vec<u8> {
    let mut packet = login::Encoder::new(0x43);
    packet.varint(0);
    packet.varint(sequence);
    packet.raw(&0.0_f32.to_be_bytes());
    packet.raw(&90.0_f32.to_be_bytes());
    packet.finish()
}

#[tokio::test]
async fn placed_water_crosses_lava_and_cools_source_and_flowing_cells() {
    let mut service = Service::with_terrain_instances(
        1,
        WorldProfile::builder(),
        terrain_fixture(),
        [8.5, 64.0, 8.5],
    )
    .unwrap();
    service
        .configure_items(ItemConfig {
            policy: InventoryPolicy::ItemsKeep,
            ..Default::default()
        })
        .unwrap();
    service.configure_crafting(true).unwrap();
    let world = service.default_world().unwrap();
    let source_lava = [9, 63, 8];
    let flowing_lava = [10, 63, 8];
    service
        .worlds
        .edit_terrain(
            world,
            vec![
                (source_lava, Material::lava(0)),
                (flowing_lava, Material::lava(2)),
            ],
        )
        .await
        .unwrap();
    let service = Arc::new(service);
    let server = Server::serve_service(service.clone(), 1, false).await;
    let player = Client::stationary(server.address).await;
    player
        .wait(|o| o.blocks.get(&source_lava) == Some(&Material::lava(0).state()))
        .await;
    grant_items(&service, &player, &[(36, Item::WaterBucket)]);
    sync_slot(&player, 0).await;
    player.wait(|o| o.stacks[36] == Item::WaterBucket).await;

    player.send(down_bucket(1)).await;
    let obsidian = Material::parse("minecraft:obsidian", None).unwrap().state();
    player
        .wait(|o| {
            o.block_acks.contains(&1)
                && o.blocks.get(&source_lava) == Some(&obsidian)
                && o.blocks.get(&flowing_lava) == Some(&Material::Cobblestone.state())
                && o.blocks.get(&[10, 64, 8]) == Some(&Material::water(2).state())
        })
        .await;
    assert!(!player.stop().await.server_closed);
    let (_, counters) = server.stop().await;
    assert_eq!(counters.protocol_errors, 0);
}

#[tokio::test]
async fn buckets_fill_and_drain_waterlogged_slabs_without_losing_stacked_buckets() {
    let slab = Material::slab_state(SlabKind::Oak, SlabHalf::Bottom);
    let wet = slab.waterlog_slab().unwrap();
    let slab_at = [8, 64, 8];
    let mut service = Service::with_terrain_instances(
        1,
        WorldProfile::builder(),
        terrain_fixture(),
        [8.5, 64.0, 8.5],
    )
    .unwrap();
    service
        .configure_items(ItemConfig {
            policy: InventoryPolicy::ItemsKeep,
            ..Default::default()
        })
        .unwrap();
    service.configure_crafting(true).unwrap();
    let world = service.default_world().unwrap();
    service
        .worlds
        .edit_terrain(world, vec![(slab_at, slab)])
        .await
        .unwrap();
    let service = Arc::new(service);
    let server = Server::serve_service(service.clone(), 1, false).await;
    let player = Client::stationary(server.address).await;
    player
        .wait(|o| o.blocks.get(&slab_at) == Some(&slab.state()))
        .await;
    player
        .send(move_pos_rot([8.5, 64.5, 8.5], 0.0, 0.0, true))
        .await;
    grant_items(
        &service,
        &player,
        &[(36, Item::WaterBucket), (38, Item::Empty)],
    );
    sync_slot(&player, 0).await;
    player.wait(|o| o.stacks[36] == Item::WaterBucket).await;

    player.send(down_bucket(1)).await;
    player
        .wait(|o| o.blocks.get(&slab_at) == Some(&wet.state()) && o.stacks[36] == Item::Bucket)
        .await;
    grant_items(&service, &player, &[(36, Item::Bucket.with_count(3))]);
    sync_slot(&player, 0).await;
    player
        .wait(|o| o.stacks[36] == Item::Bucket.with_count(3))
        .await;

    player.send(down_bucket(2)).await;
    player
        .wait(|o| {
            o.blocks.get(&slab_at) == Some(&slab.state())
                && o.stacks[36] == Item::Bucket.with_count(2)
                && o.stacks[38] == Item::WaterBucket
        })
        .await;
    assert!(!player.stop().await.server_closed);
    let (_, counters) = server.stop().await;
    assert_eq!(counters.protocol_errors, 0);
}
