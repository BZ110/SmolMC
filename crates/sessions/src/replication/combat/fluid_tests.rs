use super::*;
use crate::Service;
use smolmc_world::{BuiltinPreset, WorldProfile, collision::TerrainSnapshot, generate_world};
use std::time::Duration;

#[tokio::test]
async fn lava_damage_uses_the_hurt_window_instead_of_an_independent_clock() {
    let (base, _) = generate_world(BuiltinPreset::Flat, 0).unwrap();
    let now = Instant::now();
    let spawn = [8.5, 64.0, 8.5];
    let service =
        Service::with_terrain_instances(1, WorldProfile::builder(), base.clone(), spawn).unwrap();
    let handle = service.default_world().unwrap();
    service
        .worlds
        .edit_terrain(handle, vec![([9, 64, 8], Material::lava(0))])
        .await
        .unwrap();
    let membership = service.worlds.attach(1, handle).unwrap();
    let mut state = gameplay::State::new(now, spawn);
    state.survival = true;
    state.terrain = Some(TerrainSnapshot {
        base,
        overlay: membership.terrain.borrow().clone(),
    });
    state.blocks = Some(gameplay::BlockOwner {
        terrain: membership.terrain.clone(),
        worlds: service.worlds.clone(),
        handle,
    });
    let game = Arc::new(SlotMutex::new(state));
    let mut index = InstanceDir::new(Arc::default());
    let mut view = smolmc_world::ChunkView::default();
    while let Some(chunk) = view.next_missing() {
        view.insert(chunk);
    }
    let pose = EntitySnapshot {
        position: [9.5, 64., 8.5],
        rotation: [0.; 2],
        on_ground: true,
        crouching: false,
        sprinting: false,
    };
    let ingress = pending(Replica {
        state: pose,
        view,
        ready: true,
        version: 0,
        at: now,
    });
    let _inbox = index
        .join_with_game(
            1,
            1,
            Arc::new(Profile {
                uuid: [1; 16],
                name: "Lava".into(),
                properties: Vec::new(),
            }),
            ingress.clone(),
            Some(game.clone()),
        )
        .unwrap();

    let health = || game.lock().unwrap().health;
    let entry = now + Duration::from_millis(50);
    index.sync_fluid_hazards(1, pose.position, false, true, entry);
    assert_eq!(health(), 16.0);
    for tick in 0..10 {
        // The tenth world tick is only 475 ms after entry.
        index.sim_tick_hazards(entry + Duration::from_millis(25 + tick * 50));
        assert_eq!(health(), 16.0);
    }
    index.sim_tick_hazards(entry + Duration::from_millis(525));
    assert_eq!(health(), 12.0);
    assert_eq!(game.lock().unwrap().fire_ticks, 300);

    ingress.lock().unwrap().latest.state.position = spawn;
    let exit = entry + Duration::from_millis(550);
    for tick in 0..21 {
        index.sim_tick_hazards(exit + Duration::from_millis(tick * 50));
        assert_eq!(health(), 12.0);
    }
    // Re-derivation under the exit-tick re-ignition sweep: the exit tick's
    // decrement (300 -> 299) is refreshed to 300, so the remaining counter
    // runs one tick behind the pre-sweep timeline. The loop's last pass
    // (exit + 1000) ends at 280 and the hit pass (exit + 1050) starts at
    // 280 (`% 20 == 0`), landing the first post-exit on_fire hit there —
    // one tick later than the pre-sweep exit + 1000 witness.
    index.sim_tick_hazards(exit + Duration::from_millis(1050));
    assert_eq!(health(), 11.0);
}
