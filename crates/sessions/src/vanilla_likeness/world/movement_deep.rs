use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// Starts a survival server with control enabled before any player joins.
async fn start_server() -> Server {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    s
}

/// Joins a survival player and returns `(server, client, bx, by, bz, y_floor)`.
async fn setup_player(name: &str) -> (Server, Client, i32, i32, i32, i32) {
    let s = start_server().await;
    let a = s.join(name).await;
    s.tick(1).await;
    let spawn = a.position();
    let bx = spawn[0].floor() as i32;
    let by = spawn[1].floor() as i32;
    let bz = spawn[2].floor() as i32;
    let y_floor = by - 1;
    (s, a, bx, by, bz, y_floor)
}

fn send_move(c: &Client, pos: [f64; 3], on_ground: bool) {
    {
        c.st().position = Some(pos);
    }
    c.send_all(vec![out::move_pos(pos, on_ground), out::client_tick_end()]);
}

async fn step(s: &Server, c: &Client, pos: [f64; 3], on_ground: bool) {
    send_move(c, pos, on_ground);
    s.tick(1).await;
}

/// Climbs to `peak` in 4-block steps, aligns horizontally to `land`, and descends
/// in `step_size` increments ending at `land` with `land_on_ground`.
async fn fall_to(
    s: &Server,
    c: &Client,
    peak: f64,
    land: [f64; 3],
    step_size: f64,
    land_on_ground: bool,
) -> u64 {
    let p = c.position();
    step(s, c, p, false).await;
    let mut y = p[1];
    while y < peak {
        y = (y + 4.0).min(peak);
        step(s, c, [p[0], y, p[2]], false).await;
    }
    if (land[0], land[2]) != (p[0], p[2]) {
        step(s, c, [land[0], y, land[2]], false).await;
    }
    loop {
        let ny = (y - step_size).max(land[1]);
        if ny <= land[1] {
            send_move(c, land, land_on_ground);
            let n = s.now();
            s.tick(1).await;
            return n;
        }
        step(s, c, [land[0], ny, land[2]], false).await;
        y = ny;
    }
}

fn damage_types_for(c: &Client, ev: &[Event], entity: i32) -> Vec<(u64, String)> {
    let names = {
        c.st()
            .registries
            .get("minecraft:damage_type")
            .cloned()
            .unwrap_or_default()
    };
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::DamageEvent {
                id, source_type, ..
            } if id == entity => Some((
                e.tick,
                names
                    .get(source_type as usize)
                    .cloned()
                    .unwrap_or_else(|| format!("<index {source_type}>")),
            )),
            _ => None,
        })
        .collect()
}

fn health_updates(ev: &[Event]) -> Vec<(u64, f32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::Health { health, .. } => Some((e.tick, health)),
            _ => None,
        })
        .collect()
}

fn player_teleports(ev: &[Event]) -> Vec<[f64; 3]> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::PlayerPosition { pos, .. } => Some(pos),
            _ => None,
        })
        .collect()
}

fn entity_meta(viewer: &Client, entity: i32, index: u8) -> Option<MetaValue> {
    viewer
        .st()
        .entities
        .get(&entity)
        .and_then(|e| e.meta.get(&index))
        .cloned()
}

fn ctx(ev: &[Event]) -> String {
    let filtered: Vec<Event> = ev
        .iter()
        .filter(|e| {
            !matches!(
                e.pkt,
                Cb::Chunk { .. }
                    | Cb::KeepAlive { .. }
                    | Cb::ChunkBatchStart
                    | Cb::ChunkBatchFinished { .. }
                    | Cb::SetTime { .. }
            )
        })
        .cloned()
        .collect();
    fmt_events(&filtered[filtered.len().saturating_sub(60)..])
}

/// VANILLA: `world/entity/Avatar.java` `POSES` defines `STANDING` bbox height
/// `1.8F` and `CROUCHING` bbox height `1.5F`; `ServerboundPlayerInputPacket`
/// shift bit `0x20` (`ServerGamePacketListenerImpl.handlePlayerInput`) sets
/// `Pose.CROUCHING` (5) via `Player.updatePlayerPose`. Under a `stone_slab[type=top]`
/// at `by + 1` (occupying `by + 1.5 .. by + 2.0`), the 1.5-block gap rejects
/// standing (`1.8F`) with a corrective `Cb::PlayerPosition` while allowing
/// crouching (`1.5F`) cleanly.
/// EXPECT: standing move into `[bx + 2.5, by, bz + 0.5]` triggers corrective
///   teleport back (`x < bx + 1.8`), while crouching (`0x20`) enters cleanly
///   with zero teleports and retains `Pose.CROUCHING` (5) even after releasing shift.
/// DETECTS: wrong crouch bbox height (`1.5F`), ignoring shift bit `0x20`, or
///   failing to retain `CROUCHING` when standing would suffocate.
#[tokio::test(start_paused = true)]
async fn crouching_enters_one_point_five_block_tunnel_where_standing_collides() {
    let (s, a, bx, by, bz, _y_floor) = setup_player("Croucher").await;
    let viewer = s.join("Viewer").await;
    let aid = a.entity();
    s.until(&viewer, 10, "viewer sees Croucher", |st| {
        st.entities.contains_key(&aid)
    })
    .await;

    s.fixture_block([bx + 2, by + 1, bz], "stone_slab", &[("type", "top")])
        .await;
    s.tick(1).await;

    step(&s, &a, [bx as f64 + 0.5, by as f64, bz as f64 + 0.5], true).await;
    let mark = a.mark();
    step(&s, &a, [bx as f64 + 2.5, by as f64, bz as f64 + 0.5], true).await;
    s.tick(1).await;

    let ev_stand = a.events_since(mark);
    let tps = player_teleports(&ev_stand);
    assert!(
        tps.iter().any(|p| p[0] < bx as f64 + 1.8),
        "standing (height 1.8) into 1.5-block slab gap must teleport back: {tps:?}\n{}",
        ctx(&ev_stand)
    );

    // Reset outside tunnel, crouch (0x20), and enter smoothly.
    step(&s, &a, [bx as f64 + 0.5, by as f64, bz as f64 + 0.5], true).await;
    a.send(out::player_input(0x20));
    s.settle().await;
    s.tick(2).await;
    assert_eq!(entity_meta(&viewer, aid, 6), Some(MetaValue::Pose(5)));

    let mark2 = a.mark();
    step(&s, &a, [bx as f64 + 1.5, by as f64, bz as f64 + 0.5], true).await;
    step(&s, &a, [bx as f64 + 2.5, by as f64, bz as f64 + 0.5], true).await;
    s.tick(1).await;

    let ev_crouch = a.events_since(mark2);
    assert!(
        player_teleports(&ev_crouch).is_empty(),
        "crouching (height 1.5) must fit cleanly under 1.5-block ceiling:\n{}",
        ctx(&ev_crouch)
    );

    // Release shift while still under the 1.5-block ceiling: updatePlayerPose keeps CROUCHING (5).
    a.send(out::player_input(0));
    s.settle().await;
    s.tick(2).await;
    assert_eq!(
        entity_meta(&viewer, aid, 6),
        Some(MetaValue::Pose(5)),
        "Player.updatePlayerPose must keep Pose.CROUCHING (5) inside 1.5-block ceiling"
    );

    a.assert_healthy();
    viewer.assert_healthy();
}

/// VANILLA: `Avatar.POSES` sets `Pose.SWIMMING` (3) height `0.6F` (`CROUCHING`
/// `1.5F`, `STANDING` `1.8F`). `Entity.updateSwimming` activates swimming when
/// `isSprinting() && isUnderWater()`, and `Player.updatePlayerPose` preserves
/// `Pose.SWIMMING` inside a 1-block-tall gap (`stone` ceiling at `by + 1`).
/// EXPECT: standing and crouching both collide against the 1-block gap (`Cb::PlayerPosition`),
///   whereas swimming (`START_SPRINTING` in 2-deep water -> `Pose.SWIMMING = 3`)
///   enters the 1-block gap cleanly with zero corrective teleports.
/// DETECTS: wrong `SWIMMING` hitbox height (`0.6F`) or failing to enter/hold
///   `Pose.SWIMMING` in a 1-block tunnel.
#[tokio::test(start_paused = true)]
async fn swimming_enters_one_block_gap_where_standing_and_crouching_collide() {
    let (s, a, bx, by, bz, _y_floor) = setup_player("Swimmer").await;
    let viewer = s.join("Viewer").await;
    let aid = a.entity();
    s.until(&viewer, 10, "viewer sees Swimmer", |st| {
        st.entities.contains_key(&aid)
    })
    .await;

    // Clear the spawn cell first: the wall at [bx, by+1, bz] is its head
    // space, both players joined there, and a solid edit inside a player's
    // box is refused (fixture_block then stayed Busy until its retry bound;
    // corrected 2026-12-06). The swimmer's later steps all start from the
    // pool cell; the viewer only needs to keep tracking it.
    step(&s, &a, [bx as f64 + 1.5, by as f64, bz as f64 + 0.5], true).await;
    step(
        &s,
        &viewer,
        [bx as f64 - 1.5, by as f64, bz as f64 + 0.5],
        true,
    )
    .await;
    // 2-deep water pool at [bx+1, by..=by+1, bz], enclosed so water stays put,
    // leading into a 1-block tunnel at [bx+2, by, bz] under stone at [bx+2, by+1, bz].
    for dz in [-1, 1] {
        for dy in [0, 1] {
            s.fixture_block([bx + 1, by + dy, bz + dz], "stone", &[])
                .await;
            s.fixture_block([bx + 2, by + dy, bz + dz], "stone", &[])
                .await;
        }
    }
    s.fixture_block([bx, by + 1, bz], "stone", &[]).await;
    s.fixture_block([bx + 2, by + 1, bz], "stone", &[]).await;
    s.tick(1).await;
    s.fixture_block([bx + 1, by, bz], "water", &[("level", "0")])
        .await;
    s.tick(1).await;
    s.fixture_block([bx + 1, by + 1, bz], "water", &[("level", "0")])
        .await;
    s.tick(1).await;
    s.fixture_block([bx + 2, by, bz], "water", &[("level", "0")])
        .await;
    s.tick(2).await;

    // 1) Standing into the 1-block gap collides.
    step(&s, &a, [bx as f64 + 1.5, by as f64, bz as f64 + 0.5], false).await;
    let m1 = a.mark();
    step(&s, &a, [bx as f64 + 2.5, by as f64, bz as f64 + 0.5], false).await;
    s.tick(1).await;
    assert!(
        !player_teleports(&a.events_since(m1)).is_empty(),
        "standing (1.8F) must collide against 1-block gap"
    );

    // 2) Crouching into the 1-block gap also collides (1.5F > 1.0F).
    step(&s, &a, [bx as f64 + 1.5, by as f64, bz as f64 + 0.5], false).await;
    a.send(out::player_input(0x20));
    s.settle().await;
    s.tick(2).await;
    let m2 = a.mark();
    step(&s, &a, [bx as f64 + 2.5, by as f64, bz as f64 + 0.5], false).await;
    s.tick(1).await;
    assert!(
        !player_teleports(&a.events_since(m2)).is_empty(),
        "crouching (1.5F) must collide against 1-block gap"
    );
    a.send(out::player_input(0));
    s.tick(1).await;

    // 3) Enter 2-deep water, sprint to activate SWIMMING (Pose 3, height 0.6F), then enter 1-block gap.
    step(&s, &a, [bx as f64 + 1.5, by as f64, bz as f64 + 0.5], false).await;
    s.tick(2).await; // baseTick sets wasEyeInWater = true
    a.send(out::player_command(aid, out::START_SPRINTING, 0));
    s.tick(3).await;
    assert_eq!(
        entity_meta(&viewer, aid, 6),
        Some(MetaValue::Pose(3)),
        "sprinting underwater must set Pose.SWIMMING (3)"
    );

    let m3 = a.mark();
    step(&s, &a, [bx as f64 + 2.5, by as f64, bz as f64 + 0.5], false).await;
    s.tick(2).await;
    let ev_swim = a.events_since(m3);
    assert!(
        player_teleports(&ev_swim).is_empty(),
        "swimming/crawling (height 0.6F) must pass through 1-block gap without teleport:\n{}",
        ctx(&ev_swim)
    );
    assert_eq!(entity_meta(&viewer, aid, 6), Some(MetaValue::Pose(3)));

    a.assert_healthy();
    viewer.assert_healthy();
}

/// VANILLA: `Input.STREAM_CODEC` packs `FORWARD=1, BACK=2, LEFT=4, RIGHT=8,
/// JUMP=16, SHIFT=32, SPRINT=64`. `ServerGamePacketListenerImpl.handlePlayerInput`
/// reads only `input.shift()` for `setShiftKeyDown` (`Entity` shared flag bit 1),
/// while `handlePlayerCommand` (`START_SPRINTING=1`/`STOP_SPRINTING=2`) sets
/// `LivingEntity.setSprinting` (shared flag bit 3). `Player.getDesiredPose()`
/// prioritizes `SWIMMING` (3) ahead of `CROUCHING` (5).
/// EXPECT: full bitmask `0x7f` on dry land yields shared flags `0x02` (shift only,
///   not sprint bit `0x08`) and `Pose.CROUCHING (5)`; adding `START_SPRINTING`
///   yields `0x02 | 0x08` (`Pose.CROUCHING`); while underwater swimming + shift
///   yields `Pose.SWIMMING (3)` over `CROUCHING (5)`.
/// DETECTS: decoding `player_input` sprint bit as entity sprint flag, rejecting
///   combined input flags, or inverting `SWIMMING` vs `CROUCHING` pose priority.
#[tokio::test(start_paused = true)]
async fn player_input_bitmask_and_pose_priority_swimming_over_crouching() {
    let (s, a, bx, by, bz, _y_floor) = setup_player("InputActor").await;
    let viewer = s.join("Viewer").await;
    let aid = a.entity();
    s.until(&viewer, 10, "viewer sees InputActor", |st| {
        st.entities.contains_key(&aid)
    })
    .await;

    // Dry land: all 7 input bits set (FORWARD|BACK|LEFT|RIGHT|JUMP|SHIFT|SPRINT = 0x7f).
    a.send(out::player_input(
        0x01 | 0x02 | 0x04 | 0x08 | 0x10 | 0x20 | 0x40,
    ));
    s.settle().await;
    s.tick(2).await;
    assert_eq!(
        entity_meta(&viewer, aid, 0),
        Some(MetaValue::Byte(1 << 1)),
        "player_input(0x7f) must set shift bit (0x02) without setting sprint bit (0x08)"
    );
    assert_eq!(entity_meta(&viewer, aid, 6), Some(MetaValue::Pose(5)));

    // Adding PlayerCommand START_SPRINTING sets bit 3 alongside bit 1; dry pose remains CROUCHING (5).
    a.send(out::player_command(aid, out::START_SPRINTING, 0));
    s.settle().await;
    s.tick(2).await;
    assert_eq!(
        entity_meta(&viewer, aid, 0),
        Some(MetaValue::Byte((1 << 1) | (1 << 3)))
    );
    assert_eq!(entity_meta(&viewer, aid, 6), Some(MetaValue::Pose(5)));

    // Now submerge in 2-deep water while sprinting: SWIMMING (3) outranks CROUCHING (5).
    a.send(out::player_input(0));
    s.tick(1).await;
    for dz in [-1, 1] {
        for dy in [0, 1] {
            s.fixture_block([bx + 3, by + dy, bz + dz], "stone", &[])
                .await;
        }
    }
    for dx in [2, 4] {
        for dy in [0, 1] {
            s.fixture_block([bx + dx, by + dy, bz], "stone", &[]).await;
        }
    }
    s.fixture_block([bx + 3, by, bz], "water", &[("level", "0")])
        .await;
    s.fixture_block([bx + 3, by + 1, bz], "water", &[("level", "0")])
        .await;
    s.tick(1).await;

    step(&s, &a, [bx as f64 + 3.5, by as f64, bz as f64 + 0.5], false).await;
    s.tick(2).await;
    a.send(out::player_command(aid, out::START_SPRINTING, 0));
    s.tick(2).await;
    a.send(out::player_input(0x20 | 0x40 | 0x01));
    s.settle().await;
    s.tick(2).await;

    assert_eq!(
        entity_meta(&viewer, aid, 6),
        Some(MetaValue::Pose(3)),
        "Player.getDesiredPose must prioritize SWIMMING (3) over CROUCHING (5)"
    );
    let flags = match entity_meta(&viewer, aid, 0) {
        Some(MetaValue::Byte(b)) => b,
        other => panic!("expected shared flags byte, got {other:?}"),
    };
    assert_ne!(flags & (1 << 4), 0, "swimming shared flag (bit 4) expected");
    assert_ne!(flags & (1 << 1), 0, "shift shared flag (bit 1) expected");

    a.assert_healthy();
    viewer.assert_healthy();
}

/// VANILLA: `LivingEntity.onClimbable()` checks `BlockTags.CLIMBABLE` (`ladder`,
/// `vine`), and `LivingEntity.handleOnClimbable()` calls `this.resetFallDistance()`.
/// `ServerGamePacketListenerImpl.handlePlayerPositionChange` checks `onClimbable`
/// after `doCheckFallDamage`, while `Entity.move` resets `fallDistance` on
/// `FALLDAMAGE_RESETTING` blocks (`BlockTags.CLIMBABLE` is in `FALL_DAMAGE_RESETTING`).
/// EXPECT: dropping 12 blocks through air onto a `ladder` or `vine` and landing
///   at the bottom yields `0` fall damage (no `Health` drop, no `DamageEvent`).
/// DETECTS: ladder or vine missing `CLIMBABLE` / `FALL_DAMAGE_RESETTING` fall reset.
#[tokio::test(start_paused = true)]
async fn ladder_and_vine_climbing_reset_fall_distance() {
    let (s, a, bx, by, bz, _y_floor) = setup_player("Climber").await;

    // Stone support wall behind ladder (x = bx+3, z = bz+1) and vine (x = bx+6, z = bz+1).
    for y_off in 0..=11 {
        s.fixture_block([bx + 3, by + y_off, bz + 1], "stone", &[])
            .await;
        s.fixture_block([bx + 6, by + y_off, bz + 1], "stone", &[])
            .await;
    }
    for y_off in 1..=10 {
        s.fixture_block([bx + 3, by + y_off, bz], "ladder", &[("facing", "north")])
            .await;
        s.fixture_block([bx + 6, by + y_off, bz], "vine", &[("south", "true")])
            .await;
    }
    s.tick(2).await;

    // 1) Fall 12 blocks through ladder down to ground at [bx+3.5, by, bz+0.5].
    let m1 = a.mark();
    fall_to(
        &s,
        &a,
        by as f64 + 12.0,
        [bx as f64 + 3.5, by as f64, bz as f64 + 0.5],
        1.0,
        true,
    )
    .await;
    s.tick(3).await;
    let ev1 = a.events_since(m1);
    assert!(
        health_updates(&ev1).is_empty() && damage_types_for(&a, &ev1, a.entity()).is_empty(),
        "descending through ladder must reset fallDistance (0 fall damage):\n{}",
        ctx(&ev1)
    );

    // 2) Fall 12 blocks through vine down to ground at [bx+6.5, by, bz+0.5].
    let m2 = a.mark();
    fall_to(
        &s,
        &a,
        by as f64 + 12.0,
        [bx as f64 + 6.5, by as f64, bz as f64 + 0.5],
        1.0,
        true,
    )
    .await;
    s.tick(3).await;
    let ev2 = a.events_since(m2);
    assert!(
        health_updates(&ev2).is_empty() && damage_types_for(&a, &ev2, a.entity()).is_empty(),
        "descending through vine must reset fallDistance (0 fall damage):\n{}",
        ctx(&ev2)
    );

    a.assert_healthy();
}

/// VANILLA: `WebBlock.entityInside` calls `entity.makeStuckInBlock(state,
/// Vec3(0.25, 0.05, 0.25))` which calls `entity.resetFallDistance()`; `cobweb`
/// is also in `BlockTags.FALL_DAMAGE_RESETTING` (`Entity.move` clip).
/// EXPECT: a 20-block fall into `cobweb` deals `0` fall damage (no `Health`
///   change, no `DamageEvent`), whereas an adjacent 20-block fall onto grass
///   deals `floor(20 + 1e-6 - 3) = 17` damage.
/// DETECTS: cobweb failing to reset `fallDistance` on fall entry.
#[tokio::test(start_paused = true)]
async fn cobweb_resets_fall_distance_on_twenty_block_fall() {
    let (s, a, bx, by, bz, _y_floor) = setup_player("WebFaller").await;
    s.fixture_block([bx + 3, by, bz], "cobweb", &[]).await;
    s.tick(2).await;

    let mark = a.mark();
    fall_to(
        &s,
        &a,
        by as f64 + 20.0,
        [bx as f64 + 3.5, by as f64, bz as f64 + 0.5],
        1.0,
        true,
    )
    .await;
    s.tick(4).await;
    let ev = a.events_since(mark);
    assert!(
        health_updates(&ev).is_empty() && damage_types_for(&a, &ev, a.entity()).is_empty(),
        "20-block fall into cobweb must deal 0 damage:\n{}",
        ctx(&ev)
    );

    // Control fall onto adjacent open grass deals 17 damage (20 -> 3 HP).
    let mark_ctrl = a.mark();
    fall_to(
        &s,
        &a,
        by as f64 + 20.0,
        [bx as f64 + 5.5, by as f64, bz as f64 + 0.5],
        1.0,
        true,
    )
    .await;
    s.tick(4).await;
    let ev_ctrl = a.events_since(mark_ctrl);
    assert_eq!(
        health_updates(&ev_ctrl).first().map(|x| x.1),
        Some(3.0),
        "control 20-block fall onto grass must leave 3.0 HP:\n{}",
        ctx(&ev_ctrl)
    );
    a.assert_healthy();
}

/// VANILLA: `HayBlock.fallOn` calls `entity.causeFallDamage(fallDistance, 0.2F,
/// level.damageSources().fall())`. `LivingEntity.calculateFallDamage` computes
/// `floor((10.0 + 1e-6 - 3.0) * (double) 0.2F) = floor(1.4) = 1`.
/// EXPECT: 10-block fall onto `hay_block` drops `Health` from `20.0` to `19.0`
///   with one `minecraft:fall` `DamageEvent`.
/// DETECTS: `HayBlock` dealing full fall damage (`7`), `0` damage, or wrong divisor.
#[tokio::test(start_paused = true)]
async fn hay_block_fall_on_reduces_fall_damage_to_twenty_percent() {
    let (s, a, bx, by, bz, _y_floor) = setup_player("HayFaller").await;
    s.fixture_block([bx + 3, by, bz], "hay_block", &[]).await;
    s.tick(2).await;

    let mark = a.mark();
    let n = fall_to(
        &s,
        &a,
        by as f64 + 11.0,
        [bx as f64 + 3.5, by as f64 + 1.0, bz as f64 + 0.5],
        1.0,
        true,
    )
    .await;
    s.tick(4).await;

    let ev = a.events_since(mark);
    assert_eq!(
        health_updates(&ev),
        vec![(n + 1, 19.0)],
        "10-block fall onto hay_block must deal floor(7 * 0.2) = 1 damage:\n{}",
        ctx(&ev)
    );
    assert_eq!(
        damage_types_for(&a, &ev, a.entity()),
        vec![(n + 1, "minecraft:fall".to_string())]
    );
    a.assert_healthy();
}

/// VANILLA: `world/level/block/SlimeBlock.java` `fallOn`:
/// `if (!entity.isSuppressingBounce()) { entity.causeFallDamage(fallDistance, 0.0F, level.damageSources().fall()); }`
/// (note: in 26.3 `SlimeBlock.fallOn` has no `else super.fallOn(...)` branch,
/// while `SlimeBlock.stepOn` also checks `!entity.isSteppingCarefully()`).
/// EXPECT: 15-block fall onto `slime_block` while standing (`shift=false`)
///   deals `0` damage, and 15-block fall while sneaking (`player_input(0x20)`)
///   also matches 26.3 `SlimeBlock.fallOn` (`0` damage).
/// DETECTS: applying standard `1.0F` fall damage to `slime_block`.
#[tokio::test(start_paused = true)]
async fn slime_block_fall_on_negates_fall_damage_standing_and_sneaking() {
    let (s, a, bx, by, bz, _y_floor) = setup_player("SlimeFaller").await;
    s.fixture_block([bx + 3, by, bz], "slime_block", &[]).await;
    s.tick(2).await;

    // Standing (not sneaking).
    let m1 = a.mark();
    fall_to(
        &s,
        &a,
        by as f64 + 16.0,
        [bx as f64 + 3.5, by as f64 + 1.0, bz as f64 + 0.5],
        1.0,
        true,
    )
    .await;
    s.tick(3).await;
    let ev1 = a.events_since(m1);
    assert!(
        health_updates(&ev1).is_empty() && damage_types_for(&a, &ev1, a.entity()).is_empty(),
        "standing fall onto slime_block must deal 0 damage:\n{}",
        ctx(&ev1)
    );

    // Sneaking (`player_input(0x20)` -> `isSuppressingBounce() == true`).
    step(&s, &a, [bx as f64 + 0.5, by as f64, bz as f64 + 0.5], true).await;
    a.send(out::player_input(0x20));
    s.tick(2).await;
    let m2 = a.mark();
    fall_to(
        &s,
        &a,
        by as f64 + 16.0,
        [bx as f64 + 3.5, by as f64 + 1.0, bz as f64 + 0.5],
        1.0,
        true,
    )
    .await;
    s.tick(3).await;
    let ev2 = a.events_since(m2);
    assert!(
        health_updates(&ev2).is_empty() && damage_types_for(&a, &ev2, a.entity()).is_empty(),
        "26.3 SlimeBlock.fallOn has no super.fallOn else-branch when sneaking:\n{}",
        ctx(&ev2)
    );
    a.assert_healthy();
}

/// VANILLA: `Blocks.HONEY_BLOCK` has `speedFactor = 0.4F`, `jumpFactor = 0.5F`,
/// `HoneyBlock.SHAPE` top `0.9375` (`15/16`), `HoneyBlock.fallOn` deals `0.2F`
/// fall damage (`10`-block fall -> `1` damage), and `HoneyBlock.entityInside`
/// (`doSlideMovement`) calls `entity.resetFallDistance()` when sliding down the
/// side of a honey block (`dx > 0.4375 + bbWidth/2`). `Blocks.SOUL_SAND` has
/// `speedFactor = 0.4F` and `SoulSandBlock.SHAPE` top `0.875` (`14/16`).
/// EXPECT: 10-block fall onto `honey_block` deals `1` fall damage (`19.0` HP);
///   sliding 10 blocks down the side of a `honey_block` column deals `0` damage;
///   stepping onto `soul_sand` (`by + 0.875`) succeeds without corrective teleport.
/// DETECTS: wrong honey fall multiplier, missing honey side-slide `resetFallDistance`,
///   or rejecting soul_sand `14/16` surface height.
#[tokio::test(start_paused = true)]
async fn honey_block_and_soul_sand_fall_reduction_and_side_slide_reset() {
    let (s, a, bx, by, bz, _y_floor) = setup_player("HoneySoul").await;
    s.fixture_block([bx + 3, by, bz], "honey_block", &[]).await;
    for y_off in 1..=10 {
        s.fixture_block([bx + 6, by + y_off, bz], "honey_block", &[])
            .await;
    }
    s.fixture_block([bx + 9, by, bz], "soul_sand", &[]).await;
    s.tick(2).await;

    // 1) 10-block fall directly onto honey_block (top y = by + 0.9375) -> 1 damage.
    let m1 = a.mark();
    let n = fall_to(
        &s,
        &a,
        by as f64 + 10.9375,
        [bx as f64 + 3.5, by as f64 + 0.9375, bz as f64 + 0.5],
        1.0,
        true,
    )
    .await;
    s.tick(3).await;
    let ev1 = a.events_since(m1);
    assert_eq!(
        health_updates(&ev1),
        vec![(n + 1, 19.0)],
        "10-block fall onto honey_block must deal floor(7 * 0.2) = 1 damage:\n{}",
        ctx(&ev1)
    );

    // 2) Slide 10 blocks down the side of honey_block column (x = bx+5.76 -> dx = 0.74 > 0.7375, inside [6, 7]) -> 0 damage.
    step(&s, &a, [bx as f64 + 5.76, by as f64, bz as f64 + 0.5], true).await;
    let m2 = a.mark();
    fall_to(
        &s,
        &a,
        by as f64 + 10.0,
        [bx as f64 + 5.76, by as f64, bz as f64 + 0.5],
        0.5,
        true,
    )
    .await;
    s.tick(3).await;
    let ev2 = a.events_since(m2);
    assert!(
        health_updates(&ev2).is_empty() && damage_types_for(&a, &ev2, a.entity()).is_empty(),
        "sliding down honey_block side must reset fallDistance (0 damage):\n{}",
        ctx(&ev2)
    );

    // 3) Stepping onto soul_sand surface (by + 0.875) is accepted cleanly.
    step(&s, &a, [bx as f64 + 8.5, by as f64, bz as f64 + 0.5], true).await;
    let m3 = a.mark();
    step(
        &s,
        &a,
        [bx as f64 + 9.5, by as f64 + 0.875, bz as f64 + 0.5],
        true,
    )
    .await;
    s.tick(1).await;
    assert!(
        player_teleports(&a.events_since(m3)).is_empty(),
        "stepping onto soul_sand (14/16 height) must not trigger corrective teleport"
    );

    a.assert_healthy();
}

/// VANILLA: `Blocks.ICE` (`0.98F`), `Blocks.PACKED_ICE` (`0.98F`), `Blocks.BLUE_ICE`
/// (`0.989F`) vs `Blocks.STONE` (`0.6F`); `ServerGamePacketListenerImpl.handlePlayerPositionChange`
/// accepts movement within the `100.0 * deltaPackets` squared speed envelope
/// (`<= 10.0` blocks/tick) and records `getKnownMovement`, while exceeding `10.0`
/// blocks/tick (`> 100.0` squared) triggers a `moved too quickly` corrective teleport.
/// EXPECT: fast ice-sprint steps (`1.5` blocks/tick) across `stone`, `ice`, `packed_ice`,
///   and `blue_ice` are accepted with zero teleports, while a single `10.5`-block jump
///   along `blue_ice` triggers a corrective `Cb::PlayerPosition`.
/// DETECTS: false-positive anti-cheat teleports on slippery ice or missing speed cap.
#[tokio::test(start_paused = true)]
async fn ice_packed_ice_blue_ice_vs_stone_server_movement_validation() {
    let (s, a, bx, by, bz, y_floor) = setup_player("IceSkater").await;
    let blocks = ["stone", "ice", "packed_ice", "blue_ice"];
    for (idx, block) in blocks.iter().enumerate() {
        let z = bz + (idx as i32) * 2;
        for dx in 0..=15 {
            s.fixture_block([bx + dx, y_floor, z], block, &[]).await;
        }
    }
    s.tick(2).await;

    for (idx, block) in blocks.iter().enumerate() {
        let z = bz as f64 + (idx as f64) * 2.0 + 0.5;
        step(&s, &a, [bx as f64 + 0.5, by as f64, z], true).await;
        let mark = a.mark();
        for step_i in 1..=6 {
            let x = bx as f64 + 0.5 + (step_i as f64) * 1.5;
            step(&s, &a, [x, by as f64, z], true).await;
        }
        let ev = a.events_since(mark);
        assert!(
            player_teleports(&ev).is_empty(),
            "1.5 blocks/tick movement across {block} must be accepted:\n{}",
            ctx(&ev)
        );
    }

    // Exceeding the 10.0 blocks/tick envelope (10.5 blocks -> 110.25 > 100.0) on blue_ice teleports back.
    let blue_z = bz as f64 + 6.5;
    step(&s, &a, [bx as f64 + 0.5, by as f64, blue_z], true).await;
    let mark_fast = a.mark();
    step(&s, &a, [bx as f64 + 11.0, by as f64, blue_z], true).await;
    s.tick(1).await;
    let ev_fast = a.events_since(mark_fast);
    assert!(
        player_teleports(&ev_fast)
            .iter()
            .any(|p| p[0] < bx as f64 + 2.0),
        "moving 10.5 blocks in 1 tick on blue_ice must trigger corrective teleport:\n{}",
        ctx(&ev_fast)
    );

    a.assert_healthy();
}

/// VANILLA: `PowderSnowBlock.entityInside` applies `InsideBlockEffectType.FREEZE`
/// (`DATA_TICKS_FROZEN`, index 7, `+1`/tick up to `140` = 7s). `LivingEntity.aiStep`
/// deals `1.0F` `minecraft:freeze` damage every `40` ticks (`tickCount % 40 == 0`)
/// once `isFullyFrozen()`. Wearing any `ItemTags.FREEZE_IMMUNE_WEARABLES` piece
/// (e.g. `leather_boots` in armor slot 8) makes `canFreeze()` return `false` and
/// decays `ticksFrozen` by `2`/tick. `PowderSnowBlock.fallOn` deals `0` fall damage.
/// EXPECT: (1) 20-block fall into `powder_snow` deals `0` damage; (2) standing
///   inside `powder_snow` raises `DATA_TICKS_FROZEN` (index 7) to `140` and deals
///   `1.0` `minecraft:freeze` damage within 185 ticks; (3) equipping `leather_boots`
///   prevents freezing and resets `ticksFrozen` to `0` with no freeze damage.
/// DETECTS: powder snow fall damage, wrong `140`-tick cap or `40`-tick hurt cadence,
///   or ignoring leather armor freeze immunity.
#[tokio::test(start_paused = true)]
async fn powder_snow_freezing_ticks_freeze_damage_armor_immunity_and_no_fall_damage() {
    let (s, a, bx, by, bz, _y_floor) = setup_player("Freezer").await;
    let viewer = s.join("Viewer").await;
    let aid = a.entity();
    s.until(&viewer, 10, "viewer sees Freezer", |st| {
        st.entities.contains_key(&aid)
    })
    .await;

    s.fixture_block([bx + 3, by, bz], "powder_snow", &[]).await;
    s.fixture_block([bx + 3, by + 1, bz], "powder_snow", &[])
        .await;
    s.tick(2).await;

    // 1) 20-block fall into powder_snow deals 0 fall damage.
    let m_fall = a.mark();
    fall_to(
        &s,
        &a,
        by as f64 + 20.0,
        [bx as f64 + 3.5, by as f64, bz as f64 + 0.5],
        1.0,
        true,
    )
    .await;
    s.tick(2).await;
    let ev_fall = a.events_since(m_fall);
    assert!(
        damage_types_for(&a, &ev_fall, aid).is_empty(),
        "20-block fall into powder_snow must deal 0 fall damage:\n{}",
        ctx(&ev_fall)
    );

    // 2) Stand in powder snow for 185 ticks: ticksFrozen reaches 140 and deals 1.0 freeze damage.
    let m_freeze = a.mark();
    s.tick(185).await;
    let ev_freeze = a.events_since(m_freeze);
    assert_eq!(
        entity_meta(&viewer, aid, 7),
        Some(MetaValue::Int(140)),
        "DATA_TICKS_FROZEN (index 7) must cap at 140 (7s) inside powder snow"
    );
    let freeze_dmgs: Vec<_> = damage_types_for(&a, &ev_freeze, aid)
        .into_iter()
        .filter(|(_, ty)| ty == "minecraft:freeze")
        .collect();
    assert!(
        !freeze_dmgs.is_empty(),
        "expected minecraft:freeze damage after reaching 140 frozen ticks:\n{}",
        ctx(&ev_freeze)
    );
    assert!(
        health_updates(&ev_freeze).iter().any(|(_, h)| *h <= 19.0),
        "freeze damage must reduce health by >= 1.0 HP:\n{}",
        ctx(&ev_freeze)
    );

    // 3) Equip leather_boots in FEET slot (InventoryMenu slot 8): canFreeze() = false,
    //    ticksFrozen decays by 2/tick to 0, and no further freeze damage occurs.
    s.fixture_inventory(&a, &[(8, "leather_boots", 1)]).await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    let m_immune = a.mark();
    s.tick(80).await;
    let ev_immune = a.events_since(m_immune);
    assert_eq!(
        entity_meta(&viewer, aid, 7),
        Some(MetaValue::Int(0)),
        "leather_boots must clear DATA_TICKS_FROZEN back to 0"
    );
    assert!(
        damage_types_for(&a, &ev_immune, aid).is_empty(),
        "leather_boots must prevent all freeze damage:\n{}",
        ctx(&ev_immune)
    );

    a.assert_healthy();
    viewer.assert_healthy();
}

/// VANILLA: `SweetBerryBushBlock.entityInside` hurts `LivingEntity` for `1.0F`
/// `minecraft:sweet_berry_bush` damage only when `AGE != 0` and horizontal
/// movement (`entity.getKnownMovement()`) has `abs(x) >= 0.003F || abs(z) >= 0.003F`.
/// Stationary ticks (`knownMovement == ZERO`) and `age = 0` saplings deal `0` damage.
/// EXPECT: standing still inside `sweet_berry_bush[age=2]` deals `0` damage;
///   moving horizontally inside `age=0` deals `0` damage; moving `0.2` blocks
///   horizontally inside `age=2` deals `1.0` `minecraft:sweet_berry_bush` damage
///   (`Health` `20.0 -> 19.0`).
/// DETECTS: hurting stationary players, hurting in `age=0` bushes, or missing
///   berry bush horizontal movement damage.
#[tokio::test(start_paused = true)]
async fn sweet_berry_bush_damages_only_when_moving_horizontally_in_grown_bush() {
    let (s, a, bx, by, bz, _y_floor) = setup_player("BerryWalker").await;
    s.fixture_block([bx + 3, by, bz], "sweet_berry_bush", &[("age", "2")])
        .await;
    s.fixture_block([bx + 6, by, bz], "sweet_berry_bush", &[("age", "0")])
        .await;
    s.tick(2).await;

    // 1) Enter bush[age=2], then stand completely still for 15 ticks (knownMovement = 0).
    step(&s, &a, [bx as f64 + 3.2, by as f64, bz as f64 + 0.5], true).await;
    s.tick(1).await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    let m_still = a.mark();
    for _ in 0..10 {
        step(&s, &a, [bx as f64 + 3.2, by as f64, bz as f64 + 0.5], true).await;
    }
    let ev_still = a.events_since(m_still);
    assert!(
        damage_types_for(&a, &ev_still, a.entity()).is_empty(),
        "standing still inside grown sweet_berry_bush must deal 0 damage:\n{}",
        ctx(&ev_still)
    );

    // 2) Move horizontally inside age=0 bush -> 0 damage.
    step(&s, &a, [bx as f64 + 6.2, by as f64, bz as f64 + 0.5], true).await;
    let m_young = a.mark();
    step(&s, &a, [bx as f64 + 6.6, by as f64, bz as f64 + 0.5], true).await;
    s.tick(2).await;
    assert!(
        damage_types_for(&a, &a.events_since(m_young), a.entity()).is_empty(),
        "moving in sweet_berry_bush[age=0] must deal 0 damage"
    );

    // 3) Move horizontally (>= 0.003F) inside age=2 bush -> 1.0 sweet_berry_bush damage.
    step(&s, &a, [bx as f64 + 3.2, by as f64, bz as f64 + 0.5], true).await;
    s.tick(2).await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    let m_move = a.mark();
    step(&s, &a, [bx as f64 + 3.6, by as f64, bz as f64 + 0.5], true).await;
    s.tick(2).await;
    let ev_move = a.events_since(m_move);
    assert_eq!(
        health_updates(&ev_move).first().map(|x| x.1),
        Some(19.0),
        "moving horizontally in sweet_berry_bush[age=2] must deal 1.0 damage:\n{}",
        ctx(&ev_move)
    );
    assert!(
        damage_types_for(&a, &ev_move, a.entity())
            .iter()
            .any(|(_, ty)| ty == "minecraft:sweet_berry_bush"),
        "expected minecraft:sweet_berry_bush DamageEvent:\n{}",
        ctx(&ev_move)
    );

    a.assert_healthy();
}

/// VANILLA: `Player.getDestroySpeed` multiplies mining speed by
/// `Attributes.SUBMERGED_MINING_SPEED` (`0.2D` = 1/5x) when `isEyeInFluid(WATER)`
/// and divides by `5.0F` when `!onGround()`. With an `iron_pickaxe` (`6.0F`)
/// on `stone` (`1.5F`, harvestable):
/// - dry on ground: `p = 6.0 / 1.5 / 30 = 0.13333334F` -> breaks at `5` ticks (`>= 0.7F`).
/// - eye submerged on ground: `p = 1.2 / 1.5 / 30 = 0.026666667F` -> `10` ticks gives
///   `0.2933 < 0.7F` (does NOT break), `26` ticks gives `0.72 >= 0.7F` (breaks).
/// EXPECT: submerged `stone` survives `STOP_DESTROY_BLOCK` at `10` ticks and
///   breaks at `26` ticks, and `!on_ground` in water does not break at `26` ticks.
/// DETECTS: ignoring `SUBMERGED_MINING_SPEED` (`1/5x`) or `!onGround()` (`1/5x`) penalty.
#[tokio::test(start_paused = true)]
async fn underwater_mining_takes_five_times_longer_than_dry_ground() {
    let (s, a, bx, by, bz, _y_floor) = setup_player("DiverMiner").await;
    s.fixture_inventory(&a, &[(36, "iron_pickaxe", 1)]).await;

    // 2-deep water enclosure at [bx, by..=by+1, bz] with target stone at [bx+2, by+1, bz].
    for dz in [-1, 1] {
        for dy in [0, 1] {
            s.fixture_block([bx, by + dy, bz + dz], "stone", &[]).await;
            s.fixture_block([bx + 1, by + dy, bz + dz], "stone", &[])
                .await;
        }
    }
    s.fixture_block([bx - 1, by, bz], "stone", &[]).await;
    s.fixture_block([bx - 1, by + 1, bz], "stone", &[]).await;
    s.fixture_block([bx + 2, by, bz], "stone", &[]).await;
    let target = [bx + 2, by + 1, bz];
    s.fixture_block(target, "stone", &[]).await;
    s.fixture_block([bx, by, bz], "water", &[("level", "0")])
        .await;
    s.fixture_block([bx, by + 1, bz], "water", &[("level", "0")])
        .await;
    s.fixture_block([bx + 1, by, bz], "water", &[("level", "0")])
        .await;
    s.fixture_block([bx + 1, by + 1, bz], "water", &[("level", "0")])
        .await;
    s.tick(2).await;

    // Stand on ground underwater (eyes at by + 1.62 are inside [bx, by+1, bz] water).
    step(&s, &a, [bx as f64 + 0.5, by as f64, bz as f64 + 0.5], true).await;
    s.tick(2).await; // ensure eye-in-water state is updated

    let stone_id = vanilla::default_state("stone");
    assert_eq!(a.st().block(target), Some(stone_id));

    // 10 ticks is well over the dry-ground 5-tick threshold, but underwater 0.02667 * 11 = 0.293 < 0.7.
    a.send(out::player_action(out::START_DESTROY_BLOCK, target, 4, 1));
    s.settle().await;
    s.tick(10).await;
    a.send(out::player_action(out::STOP_DESTROY_BLOCK, target, 4, 2));
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        a.st().block(target),
        Some(stone_id),
        "underwater stone must NOT break in 10 ticks (needs 26 ticks with 1/5x speed)"
    );

    // Fresh start underwater on ground for 26 ticks: 0.02667 * 27 = 0.72 >= 0.7 -> breaks.
    a.send(out::player_action(out::ABORT_DESTROY_BLOCK, target, 4, 3));
    s.tick(1).await;
    a.send(out::player_action(out::START_DESTROY_BLOCK, target, 4, 4));
    s.settle().await;
    s.tick(26).await;
    a.send(out::player_action(out::STOP_DESTROY_BLOCK, target, 4, 5));
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        a.st().block(target),
        Some(0),
        "underwater stone on ground must break after 26 ticks with iron_pickaxe"
    );

    // Replace stone and float (!onGround) underwater: 1/25x speed -> 26 ticks must NOT break.
    s.fixture_block(target, "stone", &[]).await;
    step(
        &s,
        &a,
        [bx as f64 + 0.5, by as f64 + 0.2, bz as f64 + 0.5],
        false,
    )
    .await;
    s.tick(2).await;
    a.send(out::player_action(out::START_DESTROY_BLOCK, target, 4, 6));
    s.settle().await;
    s.tick(26).await;
    a.send(out::player_action(out::STOP_DESTROY_BLOCK, target, 4, 7));
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        a.st().block(target),
        Some(stone_id),
        "underwater AND floating (!onGround) must apply additional 1/5x penalty (26 ticks insufficient)"
    );

    a.assert_healthy();
}

/// VANILLA: `BubbleColumnBlock.entityInside` calls `onInsideBubbleColumn(dragDown)`
/// / `onAboveBubbleColumn(dragDown, pos)`. `Entity.handleOnInsideBubbleColumn`
/// accelerates `yd` upward (`min(0.7, yd + 0.06)`) when `drag=false` (`soul_sand`)
/// and downward (`max(-0.3, yd - 0.03)`) when `drag=true` (`magma_block`), and
/// calls `resetFallDistance()`.
/// EXPECT: a `cow` mob in `bubble_column[drag=false]` rises above its spawn Y,
///   while a `cow` in `bubble_column[drag=true]` sinks below its spawn Y; and a
///   player falling 12 blocks into a `bubble_column` takes `0` fall damage.
/// DETECTS: missing bubble column vertical push, inverted `drag` boolean, or
///   failing to reset fall distance in bubble columns.
#[tokio::test(start_paused = true)]
async fn bubble_column_upward_soul_sand_vs_whirlpool_magma_vertical_push() {
    let (s, a, bx, by, bz, y_floor) = setup_player("Bubbler").await;

    // Build 1x1 glass/stone shafts for upward (soul_sand, drag=false) and whirlpool (magma_block, drag=true).
    let up_x = bx + 4;
    let down_x = bx + 8;
    for col_x in [up_x, down_x] {
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            for y_off in 0..=5 {
                s.fixture_block([col_x + dx, by + y_off, bz + dz], "glass", &[])
                    .await;
            }
        }
    }
    s.fixture_block([up_x, y_floor, bz], "soul_sand", &[]).await;
    s.fixture_block([down_x, y_floor, bz], "magma_block", &[])
        .await;
    for y_off in 0..=4 {
        s.fixture_block(
            [up_x, by + y_off, bz],
            "bubble_column",
            &[("drag", "false")],
        )
        .await;
        s.fixture_block(
            [down_x, by + y_off, bz],
            "bubble_column",
            &[("drag", "true")],
        )
        .await;
    }
    s.tick(2).await;

    let up_start_y = by as f64 + 1.2;
    let down_start_y = by as f64 + 3.5;
    let up_cow = s
        .fixture_mob("cow", [up_x as f64 + 0.5, up_start_y, bz as f64 + 0.5])
        .await;
    let down_cow = s
        .fixture_mob("cow", [down_x as f64 + 0.5, down_start_y, bz as f64 + 0.5])
        .await;
    s.tick(20).await;

    let (up_y, down_y) = {
        let st = a.st();
        (
            st.entities.get(&up_cow).map(|e| e.pos[1]),
            st.entities.get(&down_cow).map(|e| e.pos[1]),
        )
    };
    assert!(
        up_y.is_some_and(|y| y > up_start_y + 0.4),
        "upward bubble_column (drag=false) must push cow up from {up_start_y}, got {up_y:?}"
    );
    assert!(
        down_y.is_some_and(|y| y < down_start_y - 0.3),
        "whirlpool bubble_column (drag=true) must pull cow down from {down_start_y}, got {down_y:?}"
    );

    // Falling 12 blocks into the upward bubble column resets fallDistance (0 damage).
    let mark = a.mark();
    fall_to(
        &s,
        &a,
        by as f64 + 14.0,
        [up_x as f64 + 0.5, by as f64 + 2.0, bz as f64 + 0.5],
        1.0,
        true,
    )
    .await;
    s.tick(3).await;
    let ev = a.events_since(mark);
    assert!(
        damage_types_for(&a, &ev, a.entity()).is_empty(),
        "landing in bubble_column must reset fallDistance (0 damage):\n{}",
        ctx(&ev)
    );

    a.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleMovePlayer` calls
/// `containsInvalidValues(x, y, z, yRot, xRot)` (`!Floats.isFinite(yRot)`),
/// disconnecting with `multiplayer.disconnect.invalid_player_movement` even on
/// rotation-only (`move_rot`) packets. For position packets in 1 server tick,
/// `deltaPackets = receivedMovePacketCount - knownMovePacketCount` (clamped to
/// `1` if `> 5`), scaling the `100.0 * deltaPackets` squared speed budget.
/// EXPECT: sending 2 moves of `6.0` blocks (`144.0 <= 200.0`) with `client_tick_end`
///   between them in 1 server tick is accepted; sending 6 moves of `2.0` blocks
///   (`144.0 > 100.0 * 1` after `deltaPackets > 5` clamps to 1) triggers corrective
///   `Cb::PlayerPosition`; sending `move_rot(f32::NAN, 0.0, true)` disconnects
///   with `multiplayer.disconnect.invalid_player_movement`.
/// DETECTS: ignoring `deltaPackets` cumulative budget, missing `> 5` clamp, or
///   skipping `containsInvalidValues` on `move_rot`.
#[tokio::test(start_paused = true)]
async fn cumulative_move_packets_per_tick_and_nan_rotation_disconnect() {
    let (s, a, bx, by, bz, _y_floor) = setup_player("PacketCheater").await;
    step(&s, &a, [bx as f64 + 0.5, by as f64, bz as f64 + 0.5], true).await;

    // 1) Two 6.0-block moves in the same server tick (with client_tick_end between them):
    //    deltaPackets = 2, movedDist = 12^2 = 144 <= 200.0 -> accepted.
    let m1 = a.mark();
    a.send_all(vec![
        out::move_pos([bx as f64 + 6.5, by as f64, bz as f64 + 0.5], true),
        out::client_tick_end(),
        out::move_pos([bx as f64 + 12.5, by as f64, bz as f64 + 0.5], true),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    let ev1 = a.events_since(m1);
    assert!(
        player_teleports(&ev1).is_empty(),
        "2 moves totaling 12 blocks in 1 tick (144 <= 100*2) must be accepted:\n{}",
        ctx(&ev1)
    );
    {
        a.st().position = Some([bx as f64 + 12.5, by as f64, bz as f64 + 0.5]);
    }

    // 2) Six 2.0-block moves in 1 server tick: packet #6 has deltaPackets = 6 > 5 -> clamped to 1,
    //    and cumulative dist 12^2 = 144 > 100*1 -> triggers corrective Cb::PlayerPosition.
    let m2 = a.mark();
    let mut burst = Vec::new();
    for i in 1..=6 {
        burst.push(out::move_pos(
            [
                bx as f64 + 12.5 + (i as f64) * 2.0,
                by as f64,
                bz as f64 + 0.5,
            ],
            true,
        ));
        burst.push(out::client_tick_end());
    }
    a.send_all(burst);
    s.tick(1).await;
    let ev2 = a.events_since(m2);
    assert!(
        !player_teleports(&ev2).is_empty(),
        "6 moves totaling 12 blocks in 1 tick (deltaPackets>5 clamped to 1) must trigger teleport:\n{}",
        ctx(&ev2)
    );

    // 3) Rotation-only packet with NaN yaw disconnects with invalid_player_movement.
    let m3 = a.mark();
    a.send(out::move_rot(f32::NAN, 0.0, true));
    s.settle().await;
    s.tick(2).await;
    let ev3 = a.events_since(m3);
    let kicked = ev3.iter().any(|e| match &e.pkt {
        Cb::Disconnect { reason } => reason
            .plain()
            .contains("multiplayer.disconnect.invalid_player_movement"),
        _ => false,
    });
    assert!(
        kicked,
        "NaN yaw in move_rot must disconnect with multiplayer.disconnect.invalid_player_movement:\n{}",
        ctx(&ev3)
    );
}

/// VANILLA: `Attributes.STEP_HEIGHT` = `0.6D` (`LivingEntity.maxUpStep() = 0.6F`).
/// `Entity.collide` steps up obstacles `<= 0.6F` (`stone_slab[type=bottom]` = `0.5`)
/// when `onGround()` is true, whereas a `1.0`-block `stone` step (`1.0 > 0.6F`)
/// stops horizontal `player.move` and triggers a `"moved wrongly"` corrective
/// `Cb::PlayerPosition` when attempted without jumping (`dy = 0.0`).
/// EXPECT: pure horizontal step onto a `0.5`-block bottom slab (`[bx+2.5, by, bz+0.5]`)
///   succeeds without corrective teleport, while pure horizontal move into a `1.0`-block
///   `stone` wall (`[bx+5.5, by, bz+0.5]`) triggers corrective `Cb::PlayerPosition`.
/// DETECTS: wrong `STEP_HEIGHT` (`< 0.5` or `>= 1.0`), or failing to simulate `collide` step-up.
#[tokio::test(start_paused = true)]
async fn step_height_zero_point_six_steps_onto_half_slab_but_not_full_block() {
    let (s, a, bx, by, bz, _y_floor) = setup_player("Stepper").await;
    s.fixture_block([bx + 2, by, bz], "stone_slab", &[("type", "bottom")])
        .await;
    s.fixture_block([bx + 5, by, bz], "stone", &[]).await;
    s.tick(2).await;

    // 1) Horizontal step into 0.5-tall bottom slab -> step-up succeeds (0.5 <= 0.6F).
    step(&s, &a, [bx as f64 + 1.5, by as f64, bz as f64 + 0.5], true).await;
    let m1 = a.mark();
    step(&s, &a, [bx as f64 + 2.5, by as f64, bz as f64 + 0.5], true).await;
    s.tick(1).await;
    let ev1 = a.events_since(m1);
    assert!(
        player_teleports(&ev1).is_empty(),
        "stepping horizontally onto 0.5-block slab (<= STEP_HEIGHT 0.6F) must succeed:\n{}",
        ctx(&ev1)
    );

    // 2) Horizontal move into 1.0-tall stone block (dy=0, 1.0 > 0.6F) -> collides and teleports back.
    step(&s, &a, [bx as f64 + 4.5, by as f64, bz as f64 + 0.5], true).await;
    let m2 = a.mark();
    step(&s, &a, [bx as f64 + 5.5, by as f64, bz as f64 + 0.5], true).await;
    s.tick(1).await;
    let ev2 = a.events_since(m2);
    assert!(
        player_teleports(&ev2)
            .iter()
            .any(|p| p[0] < bx as f64 + 4.8),
        "horizontal move into 1.0-block stone (> STEP_HEIGHT 0.6F) must trigger corrective teleport:\n{}",
        ctx(&ev2)
    );

    a.assert_healthy();
}

/// VANILLA: `MagmaBlock.stepOn`:
/// `if (!entity.isSteppingCarefully() && entity instanceof LivingEntity) entity.hurt(level.damageSources().hotFloor(), 1.0F);`
/// `HOT_FLOOR` is in `DamageTypeTags.IS_FIRE`, so `MobEffects.FIRE_RESISTANCE`
/// also grants immunity.
/// EXPECT: stepping onto `magma_block` while standing deals `1.0` `minecraft:hot_floor`
///   damage (`20.0 -> 19.0` HP); sneaking (`player_input(0x20)`) on `magma_block`
///   deals `0` damage; standing with `fire_resistance` also deals `0` damage.
/// DETECTS: missing `MagmaBlock.stepOn` hot-floor damage, hurting while sneaking,
///   or `hot_floor` ignoring `fire_resistance`.
#[tokio::test(start_paused = true)]
async fn magma_block_deals_one_hot_floor_damage_unless_sneaking_or_fire_resistant() {
    let (s, a, bx, by, bz, y_floor) = setup_player("MagmaWalker").await;
    s.fixture_block([bx + 3, y_floor, bz], "magma_block", &[])
        .await;
    s.tick(2).await;

    // Prevent natural regen while testing 1-HP hot-floor ticks.
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;

    // 1) Standing on magma_block -> 1.0 minecraft:hot_floor damage.
    let m1 = a.mark();
    step(&s, &a, [bx as f64 + 3.5, by as f64, bz as f64 + 0.5], true).await;
    s.tick(2).await;
    let ev1 = a.events_since(m1);
    assert_eq!(
        health_updates(&ev1).first().map(|x| x.1),
        Some(19.0),
        "standing on magma_block must deal 1.0 HP damage:\n{}",
        ctx(&ev1)
    );
    assert!(
        damage_types_for(&a, &ev1, a.entity())
            .iter()
            .any(|(_, ty)| ty == "minecraft:hot_floor"),
        "expected minecraft:hot_floor DamageEvent:\n{}",
        ctx(&ev1)
    );

    // 2) Sneaking (isSteppingCarefully) on magma_block -> 0 damage.
    s.tick(12).await; // clear invulnerableTime
    a.send(out::player_input(0x20));
    s.tick(2).await;
    let m2 = a.mark();
    for i in 0..10 {
        let dx = if i % 2 == 0 { 3.4 } else { 3.6 };
        step(&s, &a, [bx as f64 + dx, by as f64, bz as f64 + 0.5], true).await;
    }
    let ev2 = a.events_since(m2);
    assert!(
        damage_types_for(&a, &ev2, a.entity()).is_empty(),
        "sneaking on magma_block must deal 0 hot_floor damage:\n{}",
        ctx(&ev2)
    );

    // 3) Un-sneak with fire_resistance -> 0 damage.
    a.send(out::player_input(0));
    s.fixture_effect(&a, "fire_resistance", 0, 200).await;
    s.tick(2).await;
    let m3 = a.mark();
    for i in 0..10 {
        let dx = if i % 2 == 0 { 3.4 } else { 3.6 };
        step(&s, &a, [bx as f64 + dx, by as f64, bz as f64 + 0.5], true).await;
    }
    let ev3 = a.events_since(m3);
    assert!(
        damage_types_for(&a, &ev3, a.entity()).is_empty(),
        "fire_resistance must prevent magma_block hot_floor damage:\n{}",
        ctx(&ev3)
    );

    a.assert_healthy();
}
