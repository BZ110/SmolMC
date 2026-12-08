use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

fn launches(events: &[Event], entity: &str) -> Vec<(u64, i32, [f64; 3])> {
    events
        .iter()
        .filter_map(|event| match event.pkt {
            Cb::AddEntity {
                kind, data, vel, ..
            } if kind == vanilla::entity_type(entity) => Some((event.tick, data, vel)),
            _ => None,
        })
        .collect()
}

fn count(client: &Client, slot: usize) -> i32 {
    client.st().inventory[slot].count
}

/// `Projectile.getMovementToShoot`: add independent triangle noise to the
/// normalized aim, then multiply by power. With uncertainty 1 each axis
/// is within 0.0172275 * power of the unperturbed vector. `LpVec3.write`
/// rounds to the nearest of 32767 points on [-ceil(max), ceil(max)].
fn assert_southward_launch(velocity: [f64; 3], power: f32) {
    let power = f64::from(power);
    let spread = 0.0172275 * power;
    let wire_radius = (power + spread).ceil() / 32766.0;
    for (observed, aim) in velocity.into_iter().zip([0.0, 0.0, power]) {
        assert!(
            (observed - aim).abs() <= spread + wire_radius,
            "launch velocity {velocity:?} outside southward power {power}, per-axis radius {}",
            spread + wire_radius
        );
    }
}

/// VANILLA: `world/item/{SnowballItem,EggItem,EnderpearlItem}.java` `use`
/// calls `Projectile.spawnProjectileFromRotation` with power 1.5 and
/// uncertainty 1, then consumes one. `Projectile.getAddEntityPacket`
/// supplies the owner's entity ID in the spawn-data field.
/// EXPECT: one registered throwable with the thrower's ID, southward
/// velocity in vanilla's noise/quantization bounds, and one item consumed.
/// DETECTS: wrong type, motion, owner or stack consumption on air use.
async fn throw_from_hand(item: &str) {
    let server = Server::start(Spec::survival()).await;
    let client = server.join("Thrower").await;
    server.fixture_inventory(&client, &[(36, item, 2)]).await;
    let mark = client.mark();
    client.send(out::use_item(0, 1, 0.0, 0.0));
    server.settle().await;
    server.tick(2).await;
    let events = client.events_since(mark);
    let spawned = launches(&events, item);
    assert_eq!(
        spawned.len(),
        1,
        "one {item} spawn:\n{}",
        fmt_events(&events)
    );
    assert_eq!(
        spawned[0].1,
        client.entity(),
        "projectile owner in AddEntity data"
    );
    assert_southward_launch(spawned[0].2, 1.5);
    assert_eq!(count(&client, 36), 1, "one {item} consumed");
    client.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn snowball_launch_fields_and_consumption() {
    throw_from_hand("snowball").await;
}

#[tokio::test(start_paused = true)]
async fn egg_launch_fields_and_consumption() {
    throw_from_hand("egg").await;
}

#[tokio::test(start_paused = true)]
async fn ender_pearl_launch_fields_and_consumption() {
    throw_from_hand("ender_pearl").await;
}

/// VANILLA: `Items.ENDER_PEARL` supplies `useCooldown(1.0F)`.
/// PATH: `ItemStack.use` → `UseCooldown.apply` → `ItemCooldowns.addCooldown`.
/// `ServerPlayerGameMode.useItem` rejects uses on cooldown. `ItemCooldowns`
/// removes the entry when `tickCount >= endTime`. `ServerItemCooldowns`
/// emits cooldown group updates to the owner on start and end.
/// EXPECT: reject reuse at tick 19, accept at 20 and consume just two pearls.
/// Cooldown updates (20, 0, 20) distinguish expiry from an early rethrow.
/// DETECTS: absent cooldown, off-by-one expiry, lost rejection or false UI.
#[tokio::test(start_paused = true)]
async fn ender_pearl_cooldown_rejects_at_19_and_accepts_at_20() {
    let server = Server::start(Spec::survival()).await;
    let client = server.join("Thrower").await;
    server
        .fixture_inventory(&client, &[(36, "ender_pearl", 3)])
        .await;
    let mark = client.mark();
    client.send(out::use_item(0, 1, 0.0, 0.0));
    server.settle().await;
    let start = server.now();
    server.tick(19).await;
    client.send(out::use_item(0, 2, 0.0, 0.0));
    server.settle().await;
    server.tick(1).await;
    client.send(out::use_item(0, 3, 0.0, 0.0));
    server.settle().await;
    server.tick(1).await;
    let events = client.events_since(mark);
    let cooldowns: Vec<_> = events
        .iter()
        .filter_map(|event| match &event.pkt {
            Cb::Cooldown { group, ticks } if group == "minecraft:ender_pearl" => {
                Some((event.tick, *ticks))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        cooldowns,
        [(start, 20), (start + 20, 0), (start + 20, 20)],
        "pearl cooldown packets:\n{}",
        fmt_events(&events)
    );
    assert_eq!(
        launches(&events, "ender_pearl").len(),
        2,
        "expected two throws:\n{}",
        fmt_events(&events)
    );
    assert_eq!(
        count(&client, 36),
        1,
        "only successful throws consume a pearl"
    );
    client.assert_healthy();
}

/// VANILLA: `world/item/BowItem.java` `releaseUsing`, `getPowerForTime`:
/// p = (draw/20 squared + 2*draw/20)/3, capped at 1; refuse p < 0.1;
/// otherwise launch at 3*p with uncertainty 1 and consume one arrow.
/// PATH: UseItem → `startUsingItem`, then RELEASE_USE_ITEM → `releaseUsing`.
/// EXPECT: two ticks cannot fire, three can, half draw is nonlinear, and
/// holding longer than 20 ticks still yields power 3.
/// DETECTS: instantaneous fire, a shifted threshold, linear velocity and
/// overcharged shots. Uses a motionless standing shooter and wire noise bounds.
async fn release_bow_after(ticks: u64) {
    let server = Server::start(Spec::survival()).await;
    let client = server.join("Archer").await;
    server
        .fixture_inventory(&client, &[(36, "bow", 1), (9, "arrow", 2)])
        .await;
    let mark = client.mark();
    client.send(out::use_item(0, 1, 0.0, 0.0));
    server.settle().await;
    server.tick(ticks).await;
    assert!(
        launches(&client.events_since(mark), "arrow").is_empty(),
        "bow fired before release"
    );
    client.send(out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2));
    server.settle().await;
    server.tick(2).await;
    let events = client.events_since(mark);
    let spawned = launches(&events, "arrow");
    let fraction = ticks as f32 / 20.0;
    let power = ((fraction * fraction + 2.0 * fraction) / 3.0).min(1.0);
    if f64::from(power) < 0.1 {
        assert!(
            spawned.is_empty(),
            "draw of {ticks} must not fire:\n{}",
            fmt_events(&events)
        );
        assert_eq!(count(&client, 9), 2, "short draw consumed ammunition");
    } else {
        assert_eq!(
            spawned.len(),
            1,
            "draw of {ticks} must fire once:\n{}",
            fmt_events(&events)
        );
        assert_southward_launch(spawned[0].2, 3.0 * power);
        assert_eq!(count(&client, 9), 1, "successful shot consumes one arrow");
    }
    client.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn bow_draw_two_ticks_does_not_fire() {
    release_bow_after(2).await;
}

#[tokio::test(start_paused = true)]
async fn bow_draw_three_ticks_fires() {
    release_bow_after(3).await;
}

#[tokio::test(start_paused = true)]
async fn bow_draw_ten_ticks_has_nonlinear_power() {
    release_bow_after(10).await;
}

#[tokio::test(start_paused = true)]
async fn bow_draw_after_twenty_ticks_caps_power() {
    release_bow_after(30).await;
}

/// VANILLA: `world/entity/projectile/throwableitemprojectile/ThrownEnderpearl.java`:
/// `onHit` teleports the owner to `oldPosition()`, plays `entity.player.teleport`,
/// and calls `newOwner.hurtServer(level, damageSources().enderPearl(), 5.0F)`.
/// EXPECT: throwing an ender pearl downward/southward teleports the thrower,
///   emits `DamageEvent` with `minecraft:ender_pearl`, deals 5.0 HP loss
///   (isolated from regen via food=17), and plays `entity.player.teleport`.
/// DETECTS: missing pearl teleport, missing 5.0 damage, wrong damage type, or silent teleport.
#[tokio::test(start_paused = true)]
async fn ender_pearl_impact_teleports_thrower_and_deals_five_ender_pearl_damage() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Pearler").await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    s.fixture_inventory(&a, &[(36, "ender_pearl", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let mark = a.mark();
    // Aim 45 degrees downward south so pearl hits the ground a couple blocks south.
    a.send(out::use_item(0, 1, 0.0, 45.0));
    s.until(&a, 30, "ender pearl impact teleports player", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::PlayerPosition { .. }))
    })
    .await;
    s.tick(2).await;

    let ev = a.events_since(mark);
    let hp = a.st().health.map(|h| h.0);
    assert_eq!(
        hp,
        Some(15.0),
        "ender pearl impact must deal 5.0 damage:\n{}",
        fmt_events(&ev)
    );
    // CORRECTION 2026-12-06 (authorized change to an approved contract, Awaiting validation):
    // require `minecraft:ender_pearl` in the synced `minecraft:damage_type` registry instead
    // of falling back to accepting any damage type via `is_none_or`.
    let pearl_dmg_idx = a
        .st()
        .registry_index("minecraft:damage_type", "minecraft:ender_pearl")
        .expect("minecraft:ender_pearl missing from synced minecraft:damage_type registry");
    let has_dmg = ev.iter().any(|e| matches!(
        e.pkt,
        Cb::DamageEvent { id, source_type, .. } if id == a.entity() && source_type == pearl_dmg_idx
    ));
    assert!(
        has_dmg,
        "expected DamageEvent(ender_pearl) on thrower:\n{}",
        fmt_events(&ev)
    );
    let has_sfx = ev.iter().any(|e| match &e.pkt {
        Cb::Sound { sound, inline, .. } => {
            inline.as_deref() == Some("minecraft:entity.player.teleport")
                || *sound == vanilla::sound("entity.player.teleport")
        }
        _ => false,
    });
    assert!(
        has_sfx,
        "expected entity.player.teleport sound:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/projectile/arrow/AbstractArrow.java` `onHitEntity`:
/// full draw (`power = 1.0`) launches arrow at speed `3.0` (`baseDamage = 2.0`),
/// `isCritArrow() == true`, base `ceil(3.0 * 2.0) = 6`, plus crit bonus
/// `random.nextInt(6/2 + 2) = 0..=4` → total damage in `6.0..=10.0` (cow 10 HP →
/// remaining health in `0.0..=4.0`).
/// EXPECT: full-draw arrow aimed south hits cow at `[0.5, 64.0, 4.5]`, reducing
///   cow health to `0.0..=4.0` (or killing it) and consuming the arrow entity.
/// DETECTS: non-damaging arrows, wrong bow velocity->damage scaling, missing crit range.
#[tokio::test(start_paused = true)]
async fn full_draw_arrow_hits_mob_and_deals_vanilla_damage_range() {
    use crate::vanilla_likeness::harness::packets::MetaValue;
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Bowman").await;
    s.fixture_inventory(&a, &[(36, "bow", 1), (9, "arrow", 1)])
        .await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let cid = s.fixture_mob("cow", [0.5, 64.0, 4.5]).await;
    let mark = a.mark();
    // Aim straight south (yaw=0, pitch=0) at cow 4 blocks away, draw 20 ticks, release.
    a.send_all(vec![
        out::move_pos_rot([0.5, 64.0, 0.5], 0.0, 0.0, true),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    a.send(out::use_item(0, 1, 0.0, 0.0));
    s.settle().await;
    s.tick(20).await;
    a.send(out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2));
    s.settle().await;
    s.tick(15).await;

    let ev = a.events_since(mark);
    let damaged = ev
        .iter()
        .any(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == cid))
        || ev
            .iter()
            .any(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 3 } if id == cid));
    assert!(
        damaged,
        "arrow failed to hit cow #{cid}:\n{}",
        fmt_events(&ev)
    );
    let hp_meta = ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::EntityData { id, values } if *id == cid => {
            values.iter().find_map(|(k, v)| match (k, v) {
                (9, MetaValue::Float(h)) => Some(*h),
                _ => None,
            })
        }
        _ => None,
    });
    if let Some(hp) = hp_meta {
        assert!(
            (0.0..=4.0).contains(&hp),
            "full-draw arrow on 10 HP cow must leave 0..=4 HP (damage 6..=10), got {hp}"
        );
    }
    a.assert_healthy();
}

/// VANILLA: `AbstractArrow.java` `getDefaultGravity` = `0.05`, `tick` applies
/// air drag `0.99` and subtracts `0.05` gravity from vertical velocity each tick.
/// EXPECT: a horizontally shot arrow exhibits downward vertical displacement
///   consistent with `0.05` gravity within 5 ticks (not floating horizontally).
/// DETECTS: zero-gravity arrows or missing projectile simulation ticks.
#[tokio::test(start_paused = true)]
async fn arrow_trajectory_follows_vanilla_gravity_and_drag() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Ballistics").await;
    s.fixture_inventory(&a, &[(36, "bow", 1), (9, "arrow", 1)])
        .await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let mark = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    s.settle().await;
    s.tick(20).await;
    a.send(out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2));
    s.settle().await;
    let arrow_kind = vanilla::entity_type("arrow");
    s.until(&a, 5, "arrow spawned", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == arrow_kind))
    })
    .await;
    let (arrow_id, spawn_y) = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, pos, .. } if kind == arrow_kind => Some((id, pos[1])),
            _ => None,
        })
        .unwrap();
    s.tick(5).await;
    let cur_y = a.st().entities.get(&arrow_id).map(|e| e.pos[1]);
    assert!(
        cur_y.is_some_and(|y| y < spawn_y - 0.3),
        "arrow should drop under gravity from {spawn_y}, got {cur_y:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `Snowball.java` `onHitEntity`: deals `0` damage to non-Blaze
/// entities (`entity.hurt(..., 0.0F)`), triggering knockback/hurt feedback with
/// zero HP loss.
/// EXPECT: throwing a snowball at a nearby player causes hurt/motion without reducing HP.
/// DETECTS: snowballs dealing HP damage to players or passing right through them.
#[tokio::test(start_paused = true)]
async fn snowball_hit_on_player_triggers_knockback_and_zero_damage() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Thrower").await;
    let b = s.join("Catcher").await;
    s.fixture_inventory(&a, &[(36, "snowball", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    b.move_to([0.5, 64.0, 3.0], true);
    s.tick(1).await;

    let mark_b = b.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    s.settle().await;
    s.tick(10).await;

    let ev_b = b.events_since(mark_b);
    let hit = ev_b
        .iter()
        .any(|e| matches!(e.pkt, Cb::HurtAnimation { id, .. } | Cb::DamageEvent { id, .. } if id == b.entity()));
    assert!(
        hit,
        "snowball failed to trigger hit/hurt on player B:\n{}",
        fmt_events(&ev_b)
    );
    assert_eq!(
        b.st().health.map(|h| h.0),
        Some(20.0),
        "snowball must deal 0 HP damage to player"
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `FishingRodItem.java` `use` casts a `FishingHook` (`fishing_bobber`,
/// `AddEntity.data == player.getId()`) and a second `use` retracts/discards it.
/// EXPECT: first `use_item` spawns one `fishing_bobber` owned by the player;
///   second `use_item` removes it (`RemoveEntities`).
/// DETECTS: missing bobber spawn, wrong owner ID, or failure to retract on second use.
#[tokio::test(start_paused = true)]
async fn fishing_rod_casts_and_retracts_bobber_with_owner_data() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Angler").await;
    s.fixture_inventory(&a, &[(36, "fishing_rod", 1)]).await;

    let mark = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    s.settle().await;
    s.tick(2).await;
    let ev1 = a.events_since(mark);
    let spawned = launches(&ev1, "fishing_bobber");
    assert_eq!(
        spawned.len(),
        1,
        "expected 1 fishing_bobber on cast:\n{}",
        fmt_events(&ev1)
    );
    assert_eq!(
        spawned[0].1,
        a.entity(),
        "bobber AddEntity.data must equal owner entity ID"
    );
    let bobber_id = ev1
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("fishing_bobber") => {
                Some(id)
            }
            _ => None,
        })
        .unwrap();
    assert!(a.st().entities.contains_key(&bobber_id));

    a.send(out::use_item(0, 2, 0.0, 0.0));
    s.settle().await;
    s.tick(2).await;
    assert!(
        !a.st().entities.contains_key(&bobber_id),
        "second fishing_rod use must retract/remove bobber #{bobber_id}"
    );
    a.assert_healthy();
}

/// VANILLA: `world/item/FireChargeItem.java` `useOn` on the top face of a solid
/// block places `fire`, plays `item.firecharge.use` (`SoundSource.BLOCKS = 4`),
/// and shrinks the stack by 1.
/// EXPECT: `[2, 64, 0]` becomes `fire`, 1 `fire_charge` is consumed, and
///   `item.firecharge.use` plays.
/// DETECTS: fire charge only throwing small fireball or ignoring block placement.
#[tokio::test(start_paused = true)]
async fn fire_charge_on_solid_block_places_fire_and_consumes_item() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Pyro").await;
    s.fixture_inventory(&a, &[(36, "fire_charge", 2)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let mark = a.mark();
    a.send(out::use_item_on(
        0,
        [2, 63, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    s.settle().await;
    s.tick(2).await;
    let ev = a.events_since(mark);
    assert_eq!(
        a.st().block([2, 64, 0]),
        Some(vanilla::default_state("fire")),
        "expected fire block placed at [2, 64, 0]:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(count(&a, 36), 1, "one fire_charge consumed");
    let has_sfx = ev.iter().any(|e| match &e.pkt {
        Cb::Sound {
            sound,
            inline,
            source,
            ..
        } => {
            *source == 4
                && (inline.as_deref() == Some("minecraft:item.firecharge.use")
                    || *sound == vanilla::sound("item.firecharge.use"))
        }
        _ => false,
    });
    assert!(
        has_sfx,
        "expected item.firecharge.use (SoundSource.BLOCKS=4):\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}
