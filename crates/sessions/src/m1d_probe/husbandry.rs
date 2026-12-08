use super::*;
use crate::gameplay::{InventoryPolicy, ItemConfig};
use wire::pvp::Item;

fn interact(target: i32, hand: i32) -> Vec<u8> {
    let mut packet = login::Encoder::new(0x1a);
    packet.varint(target);
    packet.varint(hand);
    wire::pvp::write_lp(&mut packet, [0.0, 0.9, 0.0]);
    packet.boolean(false);
    packet.finish()
}

fn use_main_hand(sequence: i32) -> Vec<u8> {
    let mut packet = login::Encoder::new(0x43);
    packet.varint(0);
    packet.varint(sequence);
    packet.raw(&0f32.to_be_bytes());
    packet.raw(&0f32.to_be_bytes());
    packet.finish()
}

#[tokio::test]
async fn milk_drink_and_dyed_sheep_shear_over_encrypted_play() {
    let mut service = Service::with_terrain_instances(
        1,
        WorldProfile::builder(),
        terrain_fixture(),
        [8.5, 64., 8.5],
    )
    .unwrap();
    service
        .configure_items(ItemConfig {
            policy: InventoryPolicy::ItemsKeep,
            ..Default::default()
        })
        .unwrap();
    service.configure_crafting(true).unwrap();
    service.enable_control().unwrap();
    let world = service.default_world().unwrap();
    let service = Arc::new(service);
    let server = Server::serve_service(service.clone(), 1, false).await;
    let player = Client::stationary(server.address).await;
    player
        .wait(|o| o.recipe_count == Some(73) && o.health == Some(20.))
        .await;
    let red = Item::named("minecraft:red_dye", 2).unwrap();
    grant_items(
        &service,
        &player,
        &[
            (36, Item::Bucket.with_count(2)),
            (37, red),
            (38, Item::Empty),
            (45, Item::Shears),
        ],
    );
    sync_slot(&player, 0).await;
    player
        .wait(|o| o.stacks[36] == Item::Bucket.with_count(2))
        .await;

    let cow = service
        .spawn_mob(world, "cow", [10.5, 64.0, 8.5])
        .await
        .unwrap();
    player
        .wait(|o| o.sim_entities.get(&cow) == Some(&wire::pvp::ENTITY_COW))
        .await;
    player.send(interact(cow, 0)).await;
    player
        .wait(|o| o.stacks[36] == Item::Bucket && o.stacks[38] == Item::MilkBucket)
        .await;
    player.send(interact(cow, 0)).await;
    player.wait(|o| o.stacks[36] == Item::MilkBucket).await;

    let identity = service
        .list_players()
        .into_iter()
        .find(|p| p.entity == player.observe().self_entity)
        .unwrap();
    for effect in ["speed", "absorption"] {
        service
            .give_effect(identity.entity, identity.uuid, effect, 0, 400)
            .await
            .unwrap();
    }
    player
        .wait(|o| o.mob_effects.len() == 2 && o.absorption == 4.)
        .await;
    player.send(use_main_hand(1)).await;
    player.wait(|o| o.block_acks.contains(&1)).await;
    assert_eq!(player.observe().stacks[36], Item::MilkBucket);
    player
        .wait(|o| o.stacks[36] == Item::Bucket && o.mob_effects.is_empty() && o.absorption == 0.)
        .await;
    assert_eq!(player.observe().food, Some(20));

    let sheep = service
        .spawn_mob(world, "sheep", [10.5, 64.0, 8.5])
        .await
        .unwrap();
    player
        .wait(|o| o.sim_entities.get(&sheep) == Some(&wire::pvp::ENTITY_SHEEP))
        .await;
    player.send(vec![0x36, 0, 1]).await;
    player.send(interact(sheep, 0)).await;
    player
        .wait(|o| o.stacks[37] == red.with_count(1) && o.sheep_coats.get(&sheep) == Some(&14))
        .await;

    player.send(interact(sheep, 1)).await;
    let wool = Item::named("minecraft:red_wool", 1).unwrap();
    player
        .wait(|o| {
            o.sheep_coats.get(&sheep) == Some(&30)
                && o.stacks[45].damage() == 1
                && o.items
                    .values()
                    .filter(|stack| stack.id() == wool.id())
                    .count()
                    > 0
        })
        .await;
    player.send(interact(sheep, 1)).await;
    player.send(interact(sheep, 0)).await;
    player.send(use_main_hand(2)).await;
    player.wait(|o| o.block_acks.contains(&2)).await;
    let observed = player.observe();
    assert_eq!(observed.stacks[45].damage(), 1);
    assert_eq!(observed.stacks[37], red.with_count(1));
    assert_eq!(observed.sheep_coats.get(&sheep), Some(&30));
    assert!(!player.stop().await.server_closed);
    let (_, wire) = server.stop().await;
    assert_eq!(wire.protocol_errors, 0);
}
