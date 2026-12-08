use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

struct HookSpawn {
    id: i32,
    position: [f64; 3],
    velocity: [f64; 3],
}

async fn cast(server: &Server, angler: &Client, hand: i32, pitch: f32) -> HookSpawn {
    let mark = angler.mark();
    angler.send(out::use_item(hand, 1, 0.0, pitch));
    server.settle().await;
    server.tick(1).await;
    let events = angler.events_since(mark);
    let hooks: Vec<_> = events
        .iter()
        .filter_map(|event| match event.pkt {
            Cb::AddEntity {
                id,
                kind,
                data,
                pos,
                vel,
                ..
            } if kind == vanilla::entity_type("fishing_bobber") => Some((
                HookSpawn {
                    id,
                    position: pos,
                    velocity: vel,
                },
                data,
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        hooks.len(),
        1,
        "one fishing hook after casting:\n{}",
        fmt_events(&events)
    );
    assert_eq!(
        hooks[0].1,
        angler.entity(),
        "hook owner in the pairing packet"
    );
    hooks.into_iter().next().unwrap().0
}

/// VANILLA: `FishingHook(Player, Level, int, int)` starts at the player's
/// eye Y, offsets horizontally by 0.3, and builds a velocity from aim.
/// `Avatar.STANDING_DIMENSIONS` sets eye height at 1.62F. At zero yaw and
/// pitch, the constructor's triangle factor is 0.0103365 around 1.1 on Z.
/// PATH: `FishingHook.getAddEntityPacket` uses the pairing movement encoded
/// by `Vec3.LP_STREAM_CODEC` in `ClientboundAddEntityPacket`.
/// DETECTS: wrong spawn origin, lateral/upward launch, or wrong cast speed.
#[tokio::test(start_paused = true)]
async fn level_cast_starts_at_eye_height_and_flies_along_aim() {
    let server = Server::start(Spec::survival()).await;
    let angler = server.join("Angler").await;
    server
        .fixture_inventory(&angler, &[(36, "fishing_rod", 1)])
        .await;
    let HookSpawn {
        position, velocity, ..
    } = cast(&server, &angler, 0, 0.0).await;
    let [x, y, z] = angler.position();
    let expected_position = [x, y + f64::from(1.62_f32), z + 0.3];
    for (actual, expected) in position.into_iter().zip(expected_position) {
        assert!(
            (actual - expected).abs() <= 1e-7,
            "hook position {position:?}, expected {expected_position:?}"
        );
    }
    // LpVec3 uses scale 2 for all three components at this speed.
    let wire_error = 2.0 / 32766.0;
    for (actual, expected, spread) in [
        (velocity[0], 0.0, 0.0),
        (velocity[1], 0.0, 0.0),
        (velocity[2], 1.1, 0.0103365),
    ] {
        assert!(
            (actual - expected).abs() <= spread + wire_error,
            "hook velocity {velocity:?}"
        );
    }
    angler.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleUseItem` applies the request's
/// pitch before `FishingHook` reads it. At 80 degrees the hook clamps its
/// direction to [0, -5, 1]. Each component is then multiplied by
/// `0.6 / sqrt(26) + triangular(0.5, 0.0103365)` independently.
/// DETECTS: ignoring the packet's pitch or omitting the vertical clamp.
#[tokio::test(start_paused = true)]
async fn steep_cast_uses_the_use_item_pitch_and_clamps_vertical_direction() {
    let server = Server::start(Spec::survival()).await;
    let angler = server.join("Angler").await;
    server
        .fixture_inventory(&angler, &[(36, "fishing_rod", 1)])
        .await;
    let velocity = cast(&server, &angler, 0, 80.0).await.velocity;
    let center = 0.6 / 26.0_f64.sqrt() + 0.5;
    let wire_error = 4.0 / 32766.0;
    for (actual, axis) in velocity.into_iter().zip([0.0_f64, -5.0, 1.0]) {
        let bound = axis.abs() * 0.0103365 + wire_error;
        assert!(
            (actual - axis * center).abs() <= bound,
            "steep hook velocity {velocity:?}"
        );
    }
    angler.assert_healthy();
}

/// VANILLA: `world/entity/projectile/FishingHook.java` `tick` calls
/// `shouldStopFishing`, which permits either hand to hold the rod.
/// PATH: `ServerGamePacketListenerImpl.handleSetCarriedItem` changes the
/// selected hotbar slot. It does not itself stop the hook.
/// EXPECT: changing from a main-hand rod to a non-rod with an empty offhand
/// removes the hook. With an offhand rod, the same hook survives the switch
/// and a main-hand use. An offhand use then reels it in.
/// DETECTS: hook leaking without a rod, or requiring a main-hand rod.
async fn select_away_from_rod(offhand_rod: bool) {
    let server = Server::start(Spec::survival()).await;
    let angler = server.join("Angler").await;
    let mut slots = vec![(36, "fishing_rod", 1), (37, "stone", 1)];
    if offhand_rod {
        slots.push((45, "fishing_rod", 1));
    }
    server.fixture_inventory(&angler, &slots).await;
    let hook = cast(&server, &angler, 0, 0.0).await.id;
    assert!(angler.st().entities.contains_key(&hook));
    let mark = angler.mark();
    angler.send(out::set_carried_item(1));
    server.settle().await;
    server.tick(3).await;
    let events = angler.events_since(mark);
    let removals = events
        .iter()
        .filter(|event| matches!(&event.pkt, Cb::RemoveEntities { ids } if ids.contains(&hook)))
        .count();
    assert_eq!(
        removals,
        usize::from(!offhand_rod),
        "hook removals with offhand rod {offhand_rod}:\n{}",
        fmt_events(&events)
    );
    assert_eq!(angler.st().entities.contains_key(&hook), offhand_rod);
    assert!(!events.iter().any(|event| matches!(event.pkt, Cb::AddEntity { kind, .. } if kind == vanilla::entity_type("fishing_bobber"))));
    if offhand_rod {
        // The main-hand use also verifies that the slot selection took effect.
        angler.send(out::use_item(0, 2, 0.0, 0.0));
        server.settle().await;
        server.tick(1).await;
        assert!(
            angler.st().entities.contains_key(&hook),
            "using the selected stone keeps the hook"
        );

        let mark = angler.mark();
        angler.send(out::use_item(1, 3, 0.0, 0.0));
        server.settle().await;
        server.tick(1).await;
        let events = angler.events_since(mark);
        assert!(
            events.iter().any(
                |event| matches!(&event.pkt, Cb::RemoveEntities { ids } if ids.contains(&hook))
            ),
            "offhand rod retrieves the original hook:\n{}",
            fmt_events(&events)
        );
    }
    angler.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn hook_is_discarded_when_neither_hand_holds_a_rod() {
    select_away_from_rod(false).await;
}

#[tokio::test(start_paused = true)]
async fn hook_remains_when_only_the_offhand_holds_a_rod() {
    select_away_from_rod(true).await;
}

/// VANILLA: `world/item/FishingRodItem.java` `use` calls `FishingHook.retrieve`
/// and uses its return value as the rod's damage. `retrieve` has no wear
/// when the hook has caught no entity and has no bite. On ground, it sets
/// wear to two.
/// EXPECT: reeling in empties either a midair or grounded hook, with the
/// exact wear for that state. The fixture uses dry terrain and no targets.
/// DETECTS: unconditional rod damage, missing wear on ground or an
/// incorrect hook lifetime after reeling in.
async fn retrieve_empty_hook(grounded: bool) {
    let server = Server::start(Spec::survival()).await;
    let angler = server.join("Angler").await;
    server
        .fixture_inventory(&angler, &[(36, "fishing_rod", 1)])
        .await;
    let pitch = if grounded { 80.0 } else { 0.0 };
    let hook = cast(&server, &angler, 0, pitch).await.id;
    if grounded {
        server
            .until(&angler, 20, "hook landed on dry ground", |state| {
                state.entities.get(&hook).is_some_and(|e| e.on_ground)
            })
            .await;
    } else {
        assert!(
            !angler
                .st()
                .entities
                .get(&hook)
                .expect("midair hook")
                .on_ground
        );
    }
    let mark = angler.mark();
    angler.send(out::use_item(0, 2, 0.0, pitch));
    server.settle().await;
    server.tick(3).await;
    let events = angler.events_since(mark);
    assert!(
        events
            .iter()
            .any(|event| matches!(&event.pkt, Cb::RemoveEntities { ids } if ids.contains(&hook))),
        "retrieval removes the hook:\n{}",
        fmt_events(&events)
    );
    let rod = angler.st().inventory[36].clone();
    assert_eq!(rod.name(), "fishing_rod");
    assert_eq!(
        rod.damage().unwrap_or(0),
        if grounded { 2 } else { 0 },
        "rod wear on retrieval, grounded={grounded}:\n{}",
        fmt_events(&events)
    );
    angler.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn retrieving_empty_midair_hook_does_not_wear_rod() {
    retrieve_empty_hook(false).await;
}

#[tokio::test(start_paused = true)]
async fn retrieving_empty_grounded_hook_wears_rod_by_two() {
    retrieve_empty_hook(true).await;
}

/// VANILLA: `FishingRodItem.use` plays THROW at volume 0.5 and RETRIEVE at
/// volume 1.0, both NEUTRAL at the angler's position. The pitch is
/// `0.4F / (nextFloat() * 0.4F + 0.8F)` on both branches.
/// PATH: `SoundSource` defines NEUTRAL at ordinal 6. `ClientboundSoundPacket`
/// encodes the source and player position scaled by eight.
/// EXPECT: exact order, volumes and source, with the binary32 interval
/// derived from the 24-bit `nextFloat` range for both sounds.
/// DETECTS: silent retrieval, swapped sound IDs and incorrect volume/source.
#[tokio::test(start_paused = true)]
async fn cast_and_retrieve_emit_separate_neutral_sounds() {
    let server = Server::start(Spec::survival()).await;
    let angler = server.join("Angler").await;
    server
        .fixture_inventory(&angler, &[(36, "fishing_rod", 1)])
        .await;
    let mark = angler.mark();
    cast(&server, &angler, 0, 0.0).await;
    angler.send(out::use_item(0, 2, 0.0, 0.0));
    server.settle().await;
    server.tick(2).await;
    let events = angler.events_since(mark);
    let names = [
        "entity.fishing_bobber.throw",
        "entity.fishing_bobber.retrieve",
    ];
    let mut observed = Vec::new();
    for event in &events {
        if let Cb::Sound {
            sound,
            inline,
            source,
            volume,
            pitch,
            pos,
            ..
        } = &event.pkt
        {
            for (id, name) in names.iter().enumerate() {
                if *sound == vanilla::sound(name)
                    || inline
                        .as_deref()
                        .and_then(|value| value.strip_prefix("minecraft:"))
                        == Some(*name)
                {
                    observed.push((id, *source, *volume, *pitch, *pos));
                }
            }
        }
    }
    let wire_sounds: Vec<_> = observed
        .iter()
        .map(|&(id, source, volume, _, _)| (id, source, volume))
        .collect();
    assert_eq!(
        wire_sounds,
        [(0, 6, 0.5), (1, 6, 1.0)],
        "cast and retrieve sounds:\n{}",
        fmt_events(&events)
    );
    let min_pitch = 0.4_f32 / (1.0_f32.next_down() * 0.4_f32 + 0.8_f32);
    let expected_position = angler.position().map(|coord| (coord * 8.0) as i32);
    for (_, _, _, pitch, position) in observed {
        assert!(
            (min_pitch..=0.5).contains(&pitch),
            "fishing sound pitch {pitch}"
        );
        assert_eq!(
            position, expected_position,
            "fishing sound originates at angler"
        );
    }
    angler.assert_healthy();
}
