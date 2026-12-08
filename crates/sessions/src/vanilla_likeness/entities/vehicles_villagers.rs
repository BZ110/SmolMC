//! Vanilla vehicle (boat, minecart, powered rail), villager, zombie-villager
//! conversion, and natural mob spawning parity tests derived from `unz/`.
//!
//! Sources (`unz/net/minecraft/...`):
//! - `world/entity/vehicle/boat/Boat.java`, `AbstractBoat.java`, `VehicleEntity.java`
//! - `world/entity/vehicle/minecart/Minecart.java`, `AbstractMinecart.java`, `OldMinecartBehavior.java`
//! - `world/level/block/PoweredRailBlock.java`
//! - `world/entity/Entity.java` (`startRiding`, `stopRiding`, `rideTick`), `world/entity/player/Player.java` (`wantsToStopRiding`)
//! - `server/network/ServerGamePacketListenerImpl.java` (`handlePaddleBoat`, `handleMoveVehicle`, `handlePlayerInput`)
//! - `network/protocol/game/ClientboundSetPassengersPacket.java`, `ServerboundPaddleBoatPacket.java`, `ServerboundMoveVehiclePacket.java`
//! - `world/entity/npc/villager/Villager.java`, `world/inventory/MerchantMenu.java`
//! - `world/entity/monster/zombie/Zombie.java` (`NearestAttackableTargetGoal`, `killedEntity`, `convertVillagerToZombieVillager`)
//! - `world/level/NaturalSpawner.java`, `world/entity/MobCategory.java`, `world/entity/monster/Monster.java`

use crate::vanilla_likeness::harness::codec::{Rd, Wr};
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::{self, play_cb as cb, play_sb as sb};

fn paddle_boat(left: bool, right: bool) -> Vec<u8> {
    Wr::packet(sb::PADDLE_BOAT).bool(left).bool(right).finish()
}

fn move_vehicle(pos: [f64; 3], yaw: f32, pitch: f32, on_ground: bool) -> Vec<u8> {
    let mut w = Wr::packet(sb::MOVE_VEHICLE);
    w.f64(pos[0])
        .f64(pos[1])
        .f64(pos[2])
        .f32(yaw)
        .f32(pitch)
        .bool(on_ground);
    w.finish()
}

fn set_passengers_events(ev: &[Event]) -> Vec<(u64, i32, Vec<i32>)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Other { id, .. } if *id == cb::SET_PASSENGERS => {
                let mut r = Rd::new(&e.raw);
                let vehicle = r.varint().expect("SetPassengers vehicle varint");
                let count = r.varint().expect("SetPassengers count varint");
                let mut passengers = Vec::with_capacity(count.max(0) as usize);
                for _ in 0..count {
                    passengers.push(r.varint().expect("SetPassengers passenger varint"));
                }
                r.finish().expect("SetPassengers trailing bytes");
                Some((e.tick, vehicle, passengers))
            }
            _ => None,
        })
        .collect()
}

fn is_hostile_kind(kind: i32) -> bool {
    [
        "zombie",
        "skeleton",
        "creeper",
        "spider",
        "enderman",
        "witch",
        "slime",
        "drowned",
        "husk",
        "stray",
        "bogged",
        "zombie_villager",
    ]
    .iter()
    .any(|name| vanilla::entity_type(name) == kind)
}

fn has_sound(ev: &[Event], name: &str) -> bool {
    let full = format!("minecraft:{name}");
    let id = vanilla::sound(name);
    ev.iter().any(|e| match &e.pkt {
        Cb::Sound { sound, inline, .. } | Cb::SoundEntity { sound, inline, .. } => {
            *sound == id || inline.as_deref() == Some(full.as_str())
        }
        _ => false,
    })
}

// ============================================================================
// 1. Vehicle Spawning, Mounting, Dismounting & Movement Packets
// ============================================================================

/// VANILLA: `Entity.java` (`ENTITY_COUNTER` unique IDs & UUIDs), `EntityType` (`oak_boat`,
/// `minecart`), `ServerEntity.sendPairingData` -> `ClientboundAddEntityPacket`.
/// EXPECT: summoned `oak_boat` and `minecart` emit `Cb::AddEntity` with matching vanilla
///   `EntityType` IDs, distinct entity IDs and UUIDs, and remain tracked by the client.
/// DETECTS: missing boat/minecart entity registration, ID collisions, or omitted `AddEntity`.
#[tokio::test(start_paused = true)]
async fn oak_boat_and_minecart_spawn_with_vanilla_entity_types_and_distinct_ids() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Shipwright").await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.fixture_block([4, 64, 0], "rail", &[("shape", "east_west")])
        .await;
    s.tick(1).await;

    let mark = a.mark();
    let boat_id = s.fixture_mob("oak_boat", [2.5, 64.0, 0.5]).await;
    let cart_id = s.fixture_mob("minecart", [4.5, 64.0625, 0.5]).await;
    s.tick(2).await;

    assert_ne!(
        boat_id, cart_id,
        "boat and minecart must have distinct entity IDs"
    );
    let ev = a.events_since(mark);
    let boat_uuid = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, uuid, kind, .. }
                if id == boat_id && kind == vanilla::entity_type("oak_boat") =>
            {
                Some(uuid)
            }
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "missing AddEntity for oak_boat #{boat_id}:\n{}",
                fmt_events(&ev)
            )
        });
    let cart_uuid = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, uuid, kind, .. }
                if id == cart_id && kind == vanilla::entity_type("minecart") =>
            {
                Some(uuid)
            }
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "missing AddEntity for minecart #{cart_id}:\n{}",
                fmt_events(&ev)
            )
        });
    assert_ne!(
        boat_uuid, cart_uuid,
        "boat and minecart must have distinct UUIDs"
    );

    {
        let st = a.st();
        assert!(st.entities.contains_key(&boat_id));
        assert!(st.entities.contains_key(&cart_id));
    }
    a.assert_healthy();
}

/// VANILLA: `AbstractBoat.interact` (`player.startRiding(this)`),
/// `ClientboundSetPassengersPacket` (`play_cb::SET_PASSENGERS`, `vehicle` + `passengers[]`),
/// `ServerGamePacketListenerImpl.handlePlayerInput` (`shift` bit `0x20`), and
/// `Player.rideTick` (`wantsToStopRiding` -> `stopRiding()`).
/// EXPECT: interacting with `oak_boat` emits `SetPassengers(boat_id, [player_id])`;
///   sending `PlayerInput(0x20)` emits `SetPassengers(boat_id, [])`.
/// DETECTS: boat interaction failing to mount, missing `SetPassengers`, or shift failing to dismount.
#[tokio::test(start_paused = true)]
async fn interacting_with_oak_boat_mounts_player_and_shift_input_dismounts() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Sailor").await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let boat_id = s.fixture_mob("oak_boat", [2.5, 64.0, 0.5]).await;
    let player_id = a.entity();

    let mount_mark = a.mark();
    a.send(out::interact(boat_id, 0, [0.0, 0.2, 0.0], false));
    s.until(&a, 10, "SetPassengers mounts player in boat", |st| {
        set_passengers_events(&st.events[mount_mark..])
            .iter()
            .any(|(_, v, ps)| *v == boat_id && *ps == vec![player_id])
    })
    .await;

    let dismount_mark = a.mark();
    a.send_all(vec![out::player_input(0x20), out::client_tick_end()]);
    s.until(
        &a,
        10,
        "SetPassengers dismounts player from boat on shift",
        |st| {
            set_passengers_events(&st.events[dismount_mark..])
                .iter()
                .any(|(_, v, ps)| *v == boat_id && ps.is_empty())
        },
    )
    .await;

    // Clear shift flag cleanly.
    a.send_all(vec![out::player_input(0), out::client_tick_end()]);
    s.tick(1).await;
    a.assert_healthy();
}

/// VANILLA: `Minecart.interact` (`player.startRiding(this)`),
/// `ClientboundSetPassengersPacket`, `Player.rideTick` (`wantsToStopRiding` -> `stopRiding()`).
/// EXPECT: interacting with `minecart` on a `rail` emits `SetPassengers(cart_id, [player_id])`;
///   sending `PlayerInput(0x20)` dismounts cleanly with `SetPassengers(cart_id, [])`.
/// DETECTS: minecart failing to mount, missing `SetPassengers`, or shift dismount broken.
#[tokio::test(start_paused = true)]
async fn interacting_with_minecart_mounts_player_and_shift_input_dismounts() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Conductor").await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.fixture_block([2, 64, 0], "rail", &[("shape", "east_west")])
        .await;
    s.tick(1).await;

    let cart_id = s.fixture_mob("minecart", [2.5, 64.0625, 0.5]).await;
    let player_id = a.entity();

    let mount_mark = a.mark();
    a.send(out::interact(cart_id, 0, [0.0, 0.3, 0.0], false));
    s.until(&a, 10, "SetPassengers mounts player in minecart", |st| {
        set_passengers_events(&st.events[mount_mark..])
            .iter()
            .any(|(_, v, ps)| *v == cart_id && *ps == vec![player_id])
    })
    .await;

    let dismount_mark = a.mark();
    a.send_all(vec![out::player_input(0x20), out::client_tick_end()]);
    s.until(
        &a,
        10,
        "SetPassengers dismounts player from minecart on shift",
        |st| {
            set_passengers_events(&st.events[dismount_mark..])
                .iter()
                .any(|(_, v, ps)| *v == cart_id && ps.is_empty())
        },
    )
    .await;

    a.send_all(vec![out::player_input(0), out::client_tick_end()]);
    s.tick(1).await;
    a.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handlePaddleBoat` (`ServerboundPaddleBoatPacket`,
/// sets `DATA_ID_PADDLE_LEFT` index 11 and `DATA_ID_PADDLE_RIGHT` index 12) and
/// `ServerGamePacketListenerImpl.handleMoveVehicle` (`ServerboundMoveVehiclePacket`,
/// updates boat position on water when controlled by rider).
/// EXPECT: while riding `oak_boat` on water, alternating asymmetric `PADDLE_BOAT`
///   inputs update each paddle's metadata, and `MOVE_VEHICLE` advances the boat.
/// DETECTS: `PADDLE_BOAT` or `MOVE_VEHICLE` decode failures, false anti-cheat kicks, or ignored boat motion.
#[tokio::test(start_paused = true)]
async fn paddle_boat_and_move_vehicle_packets_accepted_on_water_boat() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Rower").await;
    let b = s.join("Observer").await;
    a.move_to([0.5, 64.0, 0.5], true);
    b.move_to([0.5, 64.0, 3.5], true);
    for x in 2..=8 {
        for z in -1..=1 {
            s.fixture_block([x, 63, z], "water", &[("level", "0")])
                .await;
        }
    }
    s.tick(1).await;

    let boat_id = s.fixture_mob("oak_boat", [2.5, 64.0, 0.5]).await;
    let player_id = a.entity();

    let mount_mark = a.mark();
    a.send(out::interact(boat_id, 0, [0.0, 0.2, 0.0], false));
    s.until(&a, 10, "mounted in oak_boat", |st| {
        set_passengers_events(&st.events[mount_mark..])
            .iter()
            .any(|(_, v, ps)| *v == boat_id && *ps == vec![player_id])
    })
    .await;

    // Paddle metadata defaults to false and only changes are sent after pairing.
    let mut observed_paddles = [false, false];
    for expected in [[true, false], [false, true], [true, false]] {
        let paddle_mark = b.mark();
        a.send_all(vec![
            paddle_boat(expected[0], expected[1]),
            out::client_tick_end(),
        ]);
        s.tick(2).await;
        let paddle_ev = b.events_since(paddle_mark);
        for event in &paddle_ev {
            if let Cb::EntityData { id, values } = &event.pkt
                && *id == boat_id
            {
                for (index, value) in values {
                    if matches!(*index, 11 | 12) {
                        let MetaValue::Bool(active) = value else {
                            panic!("boat paddle metadata {index} must be a boolean: {value:?}");
                        };
                        observed_paddles[usize::from(*index - 11)] = *active;
                    }
                }
            }
        }
        assert_eq!(
            observed_paddles,
            expected,
            "observer must see both paddle states after PADDLE_BOAT({expected:?}):\n{}",
            fmt_events(&paddle_ev)
        );
    }

    // Paddle forward and send MOVE_VEHICLE steps east across the water pool.
    for x in [3.2, 4.0, 4.8] {
        a.send_all(vec![
            paddle_boat(true, true),
            move_vehicle([x, 64.0, 0.5], -90.0, 0.0, false),
            out::client_tick_end(),
        ]);
        s.tick(1).await;
    }

    let boat_x = b.st().entities.get(&boat_id).expect("tracked boat").pos[0];
    assert!(
        boat_x >= 4.0,
        "boat must move eastward on MOVE_VEHICLE: boat_x={boat_x}"
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `Minecart` inherits `Entity.getControllingPassenger`, which returns null.
/// `ServerGamePacketListenerImpl.handleMoveVehicle` sends `ClientboundMoveVehiclePacket`
/// to a non-controlling rider who reports a position more than one block from the vehicle.
/// EXPECT: a rider's attempted one-and-a-half-block move gets a correction at the
///   stationary cart position, which the observer continues to track.
/// DETECTS: a minecart following the rider's packet or a missing position correction.
#[tokio::test(start_paused = true)]
async fn minecart_rider_move_vehicle_is_corrected_to_server_position() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Engineer").await;
    let b = s.join("Trackside").await;
    a.move_to([0.5, 64.0, 0.5], true);
    b.move_to([0.5, 64.0, 3.5], true);
    for x in 2..=6 {
        s.fixture_block([x, 64, 0], "rail", &[("shape", "east_west")])
            .await;
    }
    s.tick(1).await;

    let cart_pos = [2.5, 64.0625, 0.5];
    let cart_id = s.fixture_mob("minecart", cart_pos).await;
    let player_id = a.entity();

    let mount_mark = a.mark();
    a.send(out::interact(cart_id, 0, [0.0, 0.3, 0.0], false));
    s.until(&a, 10, "mounted in minecart", |st| {
        set_passengers_events(&st.events[mount_mark..])
            .iter()
            .any(|(_, v, ps)| *v == cart_id && *ps == vec![player_id])
    })
    .await;

    s.tick(1).await;
    assert_eq!(
        b.st().entities.get(&cart_id).expect("tracked cart").pos,
        cart_pos
    );

    let move_mark = a.mark();
    a.send_all(vec![
        move_vehicle([4.0, cart_pos[1], cart_pos[2]], -90.0, 0.0, true),
        out::client_tick_end(),
    ]);
    s.tick(3).await;

    let ev = a.events_since(move_mark);
    let correction = ev
        .iter()
        .find(|e| e.id == cb::MOVE_VEHICLE)
        .unwrap_or_else(|| panic!("missing mount position correction:\n{}", fmt_events(&ev)));
    // ClientboundMoveVehiclePacket uses PositionAndRotation without the serverbound onGround bit.
    let mut r = Rd::new(&correction.raw);
    let corrected_pos = [
        r.f64().expect("MoveVehicle x"),
        r.f64().expect("MoveVehicle y"),
        r.f64().expect("MoveVehicle z"),
    ];
    r.f32().expect("MoveVehicle yaw");
    r.f32().expect("MoveVehicle pitch");
    r.finish().expect("MoveVehicle trailing bytes");
    assert_eq!(corrected_pos, cart_pos);
    assert_eq!(
        b.st().entities.get(&cart_id).expect("tracked cart").pos,
        cart_pos,
        "observer must continue to track the stationary minecart"
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `OldMinecartBehavior.java:192-199, 261-293` + `PoweredRailBlock.java`:
/// - Powered `powered_rail` next to a redstone-conductor block (`stone` at west end)
///   gives stationary minecart initial velocity `0.02` and adds `+0.06` per tick along track.
/// - Unpowered `powered_rail` (`haltTrack = true`) multiplies horizontal speed by `0.5` each tick
///   until `< 0.03`, then zeros velocity (`Vec3.ZERO`).
/// EXPECT: Cart A on powered `powered_rail` accelerates far east (`x > 7.5` within 40 ticks),
///   while Cart B boosted briefly into unpowered `powered_rail` brakes to a halt (`x < 6.0`).
/// DETECTS: unpowered booster rails failing to brake or powered rails failing to propel minecarts.
#[tokio::test(start_paused = true)]
async fn powered_rail_accelerates_minecart_while_unpowered_rail_brakes_it() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("RailWatcher").await;
    a.move_to([5.5, 64.0, 1.5], true);

    // Track A (z=0): stone bumper at x=1, redstone_block underneath x=2,6, powered_rail x=2..=10.
    s.fixture_block([1, 64, 0], "stone", &[]).await;
    s.fixture_block([2, 63, 0], "redstone_block", &[]).await;
    s.fixture_block([6, 63, 0], "redstone_block", &[]).await;
    for x in 2..=10 {
        s.fixture_block(
            [x, 64, 0],
            "powered_rail",
            &[("powered", "true"), ("shape", "east_west")],
        )
        .await;
    }

    // Track B (z=3): stone bumper at x=1, powered_rail[powered=true] at x=2..=3,
    // regular `rail` separator at x=4 (stops PoweredRailBlock 8-block propagation so
    // x=5..=10 remain legally powered=false in vanilla), unpowered powered_rail at x=5..=10.
    s.fixture_block([1, 64, 3], "stone", &[]).await;
    s.fixture_block([2, 63, 3], "redstone_block", &[]).await;
    for x in 2..=3 {
        s.fixture_block(
            [x, 64, 3],
            "powered_rail",
            &[("powered", "true"), ("shape", "east_west")],
        )
        .await;
    }
    s.fixture_block([4, 64, 3], "rail", &[("shape", "east_west")])
        .await;
    for x in 5..=10 {
        s.fixture_block(
            [x, 64, 3],
            "powered_rail",
            &[("powered", "false"), ("shape", "east_west")],
        )
        .await;
    }
    s.tick(1).await;

    let cart_a = s.fixture_mob("minecart", [2.5, 64.0625, 0.5]).await;
    let cart_b = s.fixture_mob("minecart", [2.5, 64.0625, 3.5]).await;

    s.tick(30).await;
    let b_x_30 = a.st().entities.get(&cart_b).expect("cart_b").pos[0];
    s.tick(10).await;
    let a_x_40 = a.st().entities.get(&cart_a).expect("cart_a").pos[0];
    let b_x_40 = a.st().entities.get(&cart_b).expect("cart_b").pos[0];

    assert!(
        a_x_40 > 7.5,
        "powered_rail[powered=true] must propel minecart A far east: a_x_40={a_x_40}"
    );
    assert!(
        b_x_40 < 6.0 && (b_x_40 - b_x_30).abs() < 0.05,
        "unpowered powered_rail must brake minecart B to a stop: b_x_30={b_x_30}, b_x_40={b_x_40}"
    );
    a.assert_healthy();
}

// ============================================================================
// 2. Villagers & Zombie Conversion (`Villager.java`, `Zombie.java`)
// ============================================================================

/// VANILLA: `Villager.java` (`createAttributes`: `Mob.createMobAttributes()` -> `MAX_HEALTH = 20.0`,
/// `mobInteract`: a newly summoned villager with empty offers plays `SoundEvents.VILLAGER_NO`
/// (`entity.villager.no`) and sets `unhappyCounter = 40` without opening `MerchantMenu`).
/// EXPECT: summoned `villager` emits `Cb::AddEntity` (`entity_type("villager")`) and
///   interacting with it emits `entity.villager.no` and opens no screen.
/// DETECTS: missing villager entity type, missing pairing, or crashing on villager interact.
#[tokio::test(start_paused = true)]
async fn summoned_villager_spawns_cleanly_and_emits_no_sound_without_offers() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Trader").await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let spawn_mark = a.mark();
    let vid = s.fixture_mob("villager", [2.5, 64.0, 0.5]).await;
    s.tick(2).await;

    let spawn_ev = a.events_since(spawn_mark);
    assert!(
        spawn_ev
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { id, kind, .. } if id == vid && kind == vanilla::entity_type("villager"))),
        "missing AddEntity for villager #{vid}:\n{}",
        fmt_events(&spawn_ev)
    );

    let int_mark = a.mark();
    a.send(out::interact(vid, 0, [0.0, 1.0, 0.0], false));
    s.settle().await;
    s.tick(2).await;

    let int_ev = a.events_since(int_mark);
    assert!(
        has_sound(&int_ev, "entity.villager.no"),
        "expected entity.villager.no when interacting with offerless villager:\n{}",
        fmt_events(&int_ev)
    );
    assert!(
        a.st().window.is_none(),
        "offerless villager must not open MerchantMenu"
    );
    a.assert_healthy();
}

/// VANILLA: `Zombie.java:130` (`NearestAttackableTargetGoal<>(this, AbstractVillager.class, false)`) +
/// `Zombie.java:386-400` (`killedEntity`: on `Difficulty.HARD`, 100% chance to call
/// `convertVillagerToZombieVillager`, spawning `EntityTypes.ZOMBIE_VILLAGER` and emitting
/// `LevelEvent(1026)` `SOUND_ZOMBIE_INFECTED`).
/// EXPECT: on `difficulty hard` at night in an enclosed pen, a `zombie` targets and attacks
///   the `villager` (`HurtAnimation`/`DamageEvent`) and converts it into a `zombie_villager`
///   with `LevelEvent(1026)`.
/// DETECTS: zombie ignoring villagers, missing Hard conversion, or missing `zombie_villager` spawn.
#[tokio::test(start_paused = true)]
async fn zombie_targets_attacks_and_converts_villager_on_hard_difficulty() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Witness").await;
    s.set_difficulty(&a, "hard", 3).await;
    s.fixture_time(18_000, true).await;
    // Creative mode so zombie targets the villager rather than the player.
    s.fixture_game_mode(&a, 1).await;
    a.move_to([0.5, 64.0, 0.5], true);

    // Enclosed 5x2x5 stone pen at x=2..=6, z=-2..=2 so neither mob flees out of range.
    for x in 2..=6 {
        for z in -2..=2 {
            if x == 2 || x == 6 || z == -2 || z == 2 {
                s.fixture_block([x, 64, z], "stone", &[]).await;
                s.fixture_block([x, 65, z], "stone", &[]).await;
            }
        }
    }
    s.tick(1).await;

    let mark = a.mark();
    let vid = s.fixture_mob("villager", [3.5, 64.0, 0.5]).await;
    let _zid = s.fixture_mob("zombie", [4.8, 64.0, 0.5]).await;

    let zv_kind = vanilla::entity_type("zombie_villager");
    s.until(
        &a,
        300,
        "zombie converts villager into zombie_villager",
        |st| {
            st.events[mark..]
                .iter()
                .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == zv_kind))
        },
    )
    .await;

    let ev = a.events_since(mark);
    assert!(
        ev.iter().any(|e| matches!(
            e.pkt,
            Cb::HurtAnimation { id, .. } | Cb::DamageEvent { id, .. } if id == vid
        )),
        "villager #{vid} must be attacked before conversion:\n{}",
        fmt_events(&ev)
    );
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::LevelEvent { kind: 1026, .. })),
        "expected LevelEvent 1026 (SOUND_ZOMBIE_INFECTED) on conversion:\n{}",
        fmt_events(&ev)
    );
    assert!(
        !a.st().entities.contains_key(&vid),
        "converted villager must be removed"
    );
    a.assert_healthy();
}

// ============================================================================
// 3. Natural Spawner (`NaturalSpawner.java`, `Monster.java`, `MobCategory.java`)
// ============================================================================

/// VANILLA: `NaturalSpawner.java:60, 252-254` (`MIN_SPAWN_DISTANCE = 24`,
/// `if (nearestPlayerDistanceSqr <= 576.0D) return false;`):
/// natural spawning never places a mob within 24 blocks of a player.
/// EXPECT: across 200 night ticks (`time = 18000`, `difficulty normal`), zero hostile mobs
///   spawn at distance `<= 24.0` from the player at `[0.5, 64.0, 0.5]`.
/// DETECTS: hostile mobs spawning inside the 24-block safety sphere around players.
#[tokio::test(start_paused = true)]
async fn natural_spawner_respects_24_block_player_exclusion_zone() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Camper").await;
    s.set_difficulty(&a, "normal", 2).await;
    s.fixture_time(18_000, true).await;
    let origin = [0.5, 64.0, 0.5];
    a.move_to(origin, true);
    s.tick(1).await;

    let mark = a.mark();
    s.until(&a, 400, "at least 1 natural hostile spawn outside 24-block exclusion zone (positive provenance control)", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if is_hostile_kind(kind)))
    })
    .await;
    s.tick(60).await;

    let ev = a.events_since(mark);
    let mut outside_spawns = 0usize;
    for e in &ev {
        if let Cb::AddEntity { kind, pos, .. } = e.pkt
            && is_hostile_kind(kind)
        {
            let dx = pos[0] - origin[0];
            let dy = pos[1] - origin[1];
            let dz = pos[2] - origin[2];
            let dist_sq = dx * dx + dy * dy + dz * dz;
            assert!(
                dist_sq > 576.0,
                "hostile mob kind={} spawned at {pos:?} within <=24 blocks (dist_sq={dist_sq}) of player",
                vanilla::entity_type_name(kind)
            );
            outside_spawns += 1;
        }
    }
    assert!(
        outside_spawns >= 1,
        "positive control: natural spawner must produce >=1 dark-night hostile beyond 24 blocks"
    );
    a.assert_healthy();
}

/// VANILLA: `Monster.java:87-105` (`isDarkEnoughToSpawn`: Overworld
/// `monsterSpawnBlockLightLimit = 0`, so `block_light > 0` prevents monster spawns) +
/// `NaturalSpawner.java` + `MobCategory.MONSTER` (`max = 70`).
/// EXPECT: at night (`time = 18000`, `difficulty normal`), natural hostile mobs spawn in dark
///   areas beyond 24 blocks, never spawn directly on a `glowstone` (`block_light = 15`)
///   platform at `x=26..=30, z=-2..=2`, and live hostile count never exceeds `70`.
/// DETECTS: missing natural night spawning, monsters spawning on lit glowstone, or unbounded mob cap.
#[tokio::test(start_paused = true)]
async fn natural_spawner_allows_dark_night_spawns_blocks_glowstone_and_caps_monsters() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("NightWatch").await;
    s.set_difficulty(&a, "normal", 2).await;
    s.fixture_time(18_000, true).await;
    a.move_to([0.5, 64.0, 0.5], true);

    // Place a 5x5 glowstone pad (block_light = 15) beyond the 24-block exclusion zone.
    for x in 26..=30 {
        for z in -2..=2 {
            s.fixture_block([x, 63, z], "glowstone", &[]).await;
        }
    }
    s.tick(1).await;

    let mark = a.mark();
    s.until(
        &a,
        400,
        "at least 1 natural hostile spawn in dark night chunks",
        |st| {
            st.events[mark..]
                .iter()
                .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if is_hostile_kind(kind)))
        },
    )
    .await;
    s.tick(60).await;

    let ev = a.events_since(mark);
    let mut monster_spawns = 0usize;
    for e in &ev {
        if let Cb::AddEntity { kind, pos, .. } = e.pkt
            && is_hostile_kind(kind)
        {
            monster_spawns += 1;
            let on_glowstone_pad =
                (26.0..=31.0).contains(&pos[0]) && (-2.0..=3.0).contains(&pos[2]);
            assert!(
                !on_glowstone_pad,
                "hostile mob kind={} spawned on lit glowstone pad at {pos:?} (block_light=15)",
                vanilla::entity_type_name(kind)
            );
        }
    }
    assert!(
        monster_spawns >= 1,
        "expected at least one dark-night hostile spawn"
    );

    let live_hostiles = a
        .st()
        .entities
        .values()
        .filter(|e| is_hostile_kind(e.kind))
        .count();
    assert!(
        live_hostiles <= 70,
        "live hostile mob count {live_hostiles} exceeded MobCategory.MONSTER cap (70)"
    );
    a.assert_healthy();
}
