use crate::vanilla_likeness::harness::codec::Wr;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::{self, play_sb as sb};

async fn walk_to(s: &Server, client: &Client, target: [f64; 3]) {
    let start = client.position();
    let dx = target[0] - start[0];
    let dy = target[1] - start[1];
    let dz = target[2] - start[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    let steps = (dist / 4.0).ceil().max(1.0) as usize;
    for i in 1..=steps {
        let t = i as f64 / steps as f64;
        let p = [start[0] + dx * t, start[1] + dy * t, start[2] + dz * t];
        {
            client.st().position = Some(p);
        }
        client.send_all(vec![out::move_pos(p, true), out::client_tick_end()]);
        s.tick(1).await;
    }
}

fn creative_slot_potion(slot: i16, item: &str, potion: &str) -> Vec<u8> {
    let potion_id = vanilla::POTIONS
        .iter()
        .position(|&p| p == potion)
        .unwrap_or_else(|| panic!("unknown potion {potion:?}")) as i32;

    let mut payload = Wr::default();
    payload.u8(1).varint(potion_id); // Optional<Holder<Potion>> = Some(registry_id)
    payload.u8(0); // Optional<Integer> customColor = None
    payload.varint(0); // List<MobEffectInstance> customEffects = []
    payload.u8(0); // Optional<String> customName = None

    let mut w = Wr::packet(sb::SET_CREATIVE_MODE_SLOT);
    w.i16(slot)
        .varint(1)
        .varint(vanilla::item_id(item))
        .varint(1)
        .varint(0)
        .varint(vanilla::component_id("potion_contents"))
        .varint(payload.0.len() as i32)
        .raw(&payload.0);
    w.finish()
}

async fn give_splash_potion(s: &Server, client: &Client, slot: i16, potion: &str) {
    let prev_mode = client.st().game_mode.unwrap_or(0) as u8;
    if prev_mode != 1 {
        s.fixture_game_mode(client, 1).await;
    }
    client.send(creative_slot_potion(slot, "splash_potion", potion));
    s.tick(2).await;
    if prev_mode != 1 {
        s.fixture_game_mode(client, prev_mode).await;
        s.tick(1).await;
    }
}

async fn shoot_bow(
    s: &Server,
    client: &Client,
    yaw: f32,
    pitch: f32,
    draw_ticks: u64,
    seq_base: i32,
) -> (i32, Vec<Event>) {
    let pos = client.position();
    client.send_all(vec![
        out::move_pos_rot(pos, yaw, pitch, true),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    let mark = client.mark();
    client.send(out::use_item(0, seq_base, yaw, pitch));
    s.settle().await;
    s.tick(draw_ticks).await;
    client.send(out::player_action(
        out::RELEASE_USE_ITEM,
        [0; 3],
        0,
        seq_base + 1,
    ));
    s.settle().await;

    let arrow_kind = vanilla::entity_type("arrow");
    s.until(client, 5, "bow releases arrow", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == arrow_kind))
    })
    .await;
    let ev = client.events_since(mark);
    let arrow_id = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == arrow_kind => Some(id),
            _ => None,
        })
        .unwrap();
    (arrow_id, ev)
}

fn latest_health(ev: &[Event], eid: i32) -> Option<f32> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::EntityData { id, values } if *id == eid => {
            values.iter().find_map(|(k, v)| match (k, v) {
                (9, MetaValue::Float(h)) => Some(*h),
                _ => None,
            })
        }
        _ => None,
    })
}

/// VANILLA: `world/item/BowItem.java:47` passes `isCrit = (pow == 1.0F)` to `shoot`;
/// `AbstractArrow.java:67, 70, 798-800` defines `ID_FLAGS` (index 8 after `Entity`'s 0..=7)
/// with `FLAG_CRIT = 1`; `onHitEntity` (`459-481`) adds `random.nextInt(damage/2 + 2)` when crit.
/// EXPECT: 20-tick full draw sets `ID_FLAGS & 0x01 == 0x01` and deals `6..=10` damage to a
///   20 HP villager (remaining HP `10..=14`), whereas 10-tick half draw (`pow = 0.4167`) leaves
///   `FLAG_CRIT == 0` and deals `<= 3` damage (remaining HP `>= 17`).
/// DETECTS: missing `FLAG_CRIT` bit on full draw, crit on partial draw, or wrong draw-to-damage curve.
#[tokio::test(start_paused = true)]
async fn full_draw_arrow_sets_crit_flag_and_deals_more_damage_than_10_tick_draw() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("CritArcher").await;
    s.fixture_inventory(&a, &[(36, "bow", 1), (9, "arrow", 4)])
        .await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    // 20-tick full draw against 20 HP villager at z=4.5.
    let v_crit = s.fixture_mob("villager", [0.5, 64.0, 4.5]).await;
    let mark1 = a.mark();
    let (arrow_crit, _) = shoot_bow(&s, &a, 0.0, 0.0, 20, 1).await;
    s.tick(10).await;
    let ev1 = a.events_since(mark1);
    let crit_flag = ev1.iter().any(|e| {
        matches!(
            &e.pkt,
            Cb::EntityData { id, values } if *id == arrow_crit && values.iter().any(|(k, v)| *k == 8 && matches!(v, MetaValue::Byte(b) if *b & 0x01 != 0))
        )
    });
    assert!(
        crit_flag,
        "full-draw arrow must have FLAG_CRIT (0x01) at index 8:\n{}",
        fmt_events(&ev1)
    );
    let hp_after_crit = latest_health(&ev1, v_crit).unwrap_or_else(|| {
        panic!(
            "villager #{v_crit} must take arrow damage:\n{}",
            fmt_events(&ev1)
        )
    });
    assert!(
        (10.0..=14.0).contains(&hp_after_crit),
        "20-tick full draw must deal 6..=10 damage to 20 HP villager (HP 10..=14), got {hp_after_crit}"
    );

    // 10-tick half draw against second 20 HP villager at x=-3.5 (yaw=90 -> west -X).
    let v_half = s.fixture_mob("villager", [-3.5, 64.0, 0.5]).await;
    let mark2 = a.mark();
    let (arrow_half, _) = shoot_bow(&s, &a, 90.0, 0.0, 10, 10).await;
    s.tick(12).await;
    let ev2 = a.events_since(mark2);
    let half_has_crit = ev2.iter().any(|e| {
        matches!(
            &e.pkt,
            Cb::EntityData { id, values } if *id == arrow_half && values.iter().any(|(k, v)| *k == 8 && matches!(v, MetaValue::Byte(b) if *b & 0x01 != 0))
        )
    });
    assert!(
        !half_has_crit,
        "10-tick half-draw arrow must NOT have FLAG_CRIT:\n{}",
        fmt_events(&ev2)
    );
    let hp_after_half = latest_health(&ev2, v_half).unwrap_or_else(|| {
        panic!(
            "villager #{v_half} must take half-draw arrow damage:\n{}",
            fmt_events(&ev2)
        )
    });
    assert!(
        hp_after_half >= 17.0 && hp_after_half < 20.0,
        "10-tick draw must deal 1..=3 damage (HP 17..19.9), got {hp_after_half}"
    );
    assert!(
        hp_after_crit < hp_after_half,
        "full draw must deal strictly more damage than 10-tick draw"
    );
    a.assert_healthy();
}

/// VANILLA: `AbstractArrow.java:69, 191-195, 208-225, 744-750` (`IN_GROUND` index 10, `SHAKE_TIME = 7`):
/// an arrow hitting solid stone embeds (`IN_GROUND = true`), stops moving, and after `shakeTime <= 0`
/// is picked up by a nearby survival player (`TakeItem`, +1 `arrow` in inventory, `RemoveEntities`).
/// EXPECT: arrow shot at a stone wall at `z = 4` sets `IN_GROUND = true` (index 10), stops, and
///   walking the survival shooter to `[0.5, 64.0, 3.5]` after 8 ticks emits `TakeItem`, removes the
///   arrow, and restores the player's `arrow` count from 0 back to 1.
/// DETECTS: arrows passing through blocks, missing `IN_GROUND` metadata, or broken survival pickup.
#[tokio::test(start_paused = true)]
async fn arrow_embeds_in_stone_and_is_picked_up_by_survival_player() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Retriever").await;
    s.fixture_inventory(&a, &[(36, "bow", 1), (9, "arrow", 1)])
        .await;
    for y in 64..=67 {
        for x in -1..=1 {
            s.fixture_block([x, y, 4], "stone", &[]).await;
        }
    }
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let mark = a.mark();
    let (arrow_id, _) = shoot_bow(&s, &a, 0.0, 0.0, 20, 1).await;
    s.until(&a, 20, "arrow embeds in stone wall (IN_GROUND index 10 = true)", |st| {
        st.events[mark..].iter().any(|e| {
            matches!(
                &e.pkt,
                Cb::EntityData { id, values } if *id == arrow_id && values.iter().any(|(k, v)| *k == 10 && matches!(v, MetaValue::Bool(true)))
            )
        })
    })
    .await;
    assert_eq!(a.st().inventory[9].count, 0, "arrow was consumed on shot");

    // Wait > SHAKE_TIME (7 ticks) before touching arrow.
    s.tick(8).await;
    walk_to(&s, &a, [0.5, 64.0, 3.5]).await;
    s.until(&a, 10, "survival player picks up embedded arrow", |st| {
        !st.entities.contains_key(&arrow_id)
    })
    .await;

    let ev = a.events_since(mark);
    assert!(
        ev.iter().any(|e| matches!(e.pkt, Cb::TakeItem { item, collector, amount: 1 } if item == arrow_id && collector == a.entity())),
        "expected TakeItem for embedded arrow #{arrow_id}:\n{}",
        fmt_events(&ev)
    );
    let total_arrows: i32 = a
        .st()
        .inventory
        .iter()
        .filter(|st| st.name() == "arrow")
        .map(|st| st.count)
        .sum();
    assert_eq!(
        total_arrows, 1,
        "survival player must regain 1 arrow after pickup"
    );
    a.assert_healthy();
}

/// VANILLA: `AbstractArrow.java:99-103, 764-766` (`Pickup.CREATIVE_ONLY` via `INTANGIBLE_PROJECTILE`):
/// an arrow fired by a creative-mode player cannot be picked up by a survival player,
/// whereas a creative player walking onto it picks it up (discarding it).
/// EXPECT: survival player B walking onto creative player A's embedded arrow does NOT pick it up;
///   creative player A walking onto it emits `TakeItem` and removes it.
/// DETECTS: creative arrows duplicating infinite arrows for survival players.
#[tokio::test(start_paused = true)]
async fn creative_shot_arrow_is_creative_only_pickup() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let creative = s.join("CreativeArcher").await;
    let survival = s.join("SurvivalScavenger").await;
    s.fixture_game_mode(&creative, 1).await;
    s.fixture_inventory(&creative, &[(36, "bow", 1)]).await;
    for y in 64..=67 {
        for x in -1..=1 {
            s.fixture_block([x, y, 4], "stone", &[]).await;
        }
    }
    creative.move_to([0.5, 64.0, 0.5], true);
    survival.move_to([5.5, 64.0, 0.5], true);
    s.tick(1).await;

    let mark = creative.mark();
    let (arrow_id, _) = shoot_bow(&s, &creative, 0.0, 0.0, 20, 1).await;
    s.until(&creative, 20, "creative arrow embeds in wall", |st| {
        st.events[mark..].iter().any(|e| {
            matches!(
                &e.pkt,
                Cb::EntityData { id, values } if *id == arrow_id && values.iter().any(|(k, v)| *k == 10 && matches!(v, MetaValue::Bool(true)))
            )
        })
    })
    .await;
    s.tick(8).await;

    // Survival player walks right over the embedded arrow: must NOT pick it up.
    walk_to(&s, &survival, [0.5, 64.0, 3.5]).await;
    s.tick(6).await;
    assert!(
        survival.st().entities.contains_key(&arrow_id),
        "survival player must NOT pick up CREATIVE_ONLY arrow #{arrow_id}"
    );
    let surv_arrows: i32 = survival
        .st()
        .inventory
        .iter()
        .filter(|st| st.name() == "arrow")
        .map(|st| st.count)
        .sum();
    assert_eq!(
        surv_arrows, 0,
        "survival player must gain 0 arrows from creative-shot arrow"
    );

    // Creative player walks over it: picks it up and removes entity.
    walk_to(&s, &creative, [0.5, 64.0, 3.5]).await;
    s.until(
        &creative,
        10,
        "creative player removes CREATIVE_ONLY arrow on touch",
        |st| !st.entities.contains_key(&arrow_id),
    )
    .await;
    creative.assert_healthy();
    survival.assert_healthy();
}

/// VANILLA: `LavaFluid.java:122` -> `Entity.lavaIgnite()` (`FLAG_ONFIRE = 0x01` at index 0),
/// `AbstractArrow.onHitEntity:490-492` (`if (this.isOnFire()) entity.igniteForSeconds(5.0F)`).
/// EXPECT: firing an arrow through a lava block at `[0, 65, 3]` sets `FLAG_ONFIRE` (`0x01` at
///   index 0) on the arrow and ignites the struck villager at `[0.5, 64.0, 6.5]`.
/// DETECTS: projectiles not checking fluid/block inside effects or flaming arrows failing to ignite targets.
#[tokio::test(start_paused = true)]
async fn arrow_passing_through_lava_gains_on_fire_flag_and_ignites_target() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("PyroArcher").await;
    s.fixture_inventory(&a, &[(36, "bow", 1), (9, "arrow", 1)])
        .await;
    // Raised lava source at [0, 65, 3] on stone, with glass on its east and
    // west sides. North and south stay open for the arrow. Lava spreads only
    // after its 30-tick delay (`LavaFluid.getTickDelay`); the arrow crosses
    // the cell about 17 ticks after placement, so the source is still a single
    // cell then. Arrow path (spawn y = eye - 0.1 = 65.52, 14-tick draw ->
    // velocity 1.89, pitch -3 deg): tick 2 crosses z = 3..4 at y ~= 65.65,
    // inside the source's fluid height, and tick 4 reaches the villager at
    // y ~= 65.66. `ServerEntity.sendChanges` sends dirty entity data at once,
    // so the arrow's fire flag is broadcast on tick 3, before the hit.
    // (Cleaned 2026-12-06: the earlier comments described a sealed basin and
    // placed, then removed, glass at [0, 65, 2]. Same final layout.)
    s.fixture_block([0, 64, 3], "stone", &[]).await;
    s.fixture_block([-1, 65, 3], "glass", &[]).await;
    s.fixture_block([1, 65, 3], "glass", &[]).await;
    s.fixture_block([0, 64, 4], "stone", &[]).await;
    s.fixture_block([0, 65, 3], "lava", &[("level", "0")]).await;

    let target = s.fixture_mob("villager", [0.5, 64.0, 6.5]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let mark = a.mark();
    let (arrow_id, _) = shoot_bow(&s, &a, 0.0, -3.0, 14, 1).await;
    s.tick(15).await;

    let ev = a.events_since(mark);
    let arrow_lit = ev.iter().any(|e| {
        matches!(
            &e.pkt,
            Cb::EntityData { id, values } if *id == arrow_id && values.iter().any(|(k, v)| *k == 0 && matches!(v, MetaValue::Byte(b) if *b & 0x01 != 0))
        )
    });
    assert!(
        arrow_lit,
        "arrow passing through lava must gain FLAG_ONFIRE (0x01):\n{}",
        fmt_events(&ev)
    );
    let target_lit = ev.iter().any(|e| {
        matches!(
            &e.pkt,
            Cb::EntityData { id, values } if *id == target && values.iter().any(|(k, v)| *k == 0 && matches!(v, MetaValue::Byte(b) if *b & 0x01 != 0))
        )
    });
    assert!(
        target_lit,
        "flaming arrow hit must ignite villager #{target} (FLAG_ONFIRE 0x01):\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/projectile/throwableitemprojectile/Snowball.java:58-64` (`onHitEntity`):
/// `int damage = entity instanceof Blaze ? 3 : 0;`.
/// EXPECT: hitting a `blaze` (`20 HP`) with 1 `snowball` deals `3.0` damage (`17.0 HP` remaining).
///   The cow control is `snowball_hit_on_cow_registers_but_deals_zero_damage`.
/// DETECTS: snowballs dealing 0 damage to blazes or non-zero damage to other mobs.
/// CORRECTION 2026-12-06: the cow control moved to its own test.
#[tokio::test(start_paused = true)]
async fn snowball_deals_three_damage_specifically_to_blaze() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Frosty").await;
    s.fixture_game_mode(&a, 1).await;
    s.fixture_inventory(&a, &[(36, "snowball", 2)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let blaze = s.fixture_mob("blaze", [0.5, 64.0, 3.0]).await;
    let mark_b = a.mark();
    a.send_all(vec![
        out::move_pos_rot([0.5, 64.0, 0.5], 0.0, 0.0, true),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    a.send(out::use_item(0, 1, 0.0, 0.0));
    s.settle().await;
    s.tick(10).await;

    let ev_b = a.events_since(mark_b);
    assert!(
        ev_b.iter()
            .any(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == blaze)),
        "snowball must emit DamageEvent on blaze:\n{}",
        fmt_events(&ev_b)
    );
    assert_eq!(
        latest_health(&ev_b, blaze),
        Some(17.0),
        "snowball must deal exactly 3.0 damage to 20 HP blaze:\n{}",
        fmt_events(&ev_b)
    );

    a.assert_healthy();
}

/// VANILLA: `world/entity/projectile/throwableitemprojectile/Snowball.java:58-64`
///   (`onHitEntity`): non-blaze targets take `0` damage.
/// `LivingEntity.hurtServer` (1254-1325) reaches `level.broadcastDamageEvent`
/// even for `0.0` damage (no early return for zero), so a cow hit is visible
/// as a `DamageEvent` while its health stays `10.0` (an unchanged value marks
/// no entity data dirty, so no health update is expected).
/// EXPECT: a snowball thrown into a `cow` (`10 HP`) emits a cow `DamageEvent`
///   and leaves the cow at `10.0 HP`.
/// WHY (cow aim): `ThrowableItemProjectile` spawns at `getEyeY() - 0.1`
///   (y = 65.52), and `ProjectileUtil.computeMargin` is 0 for the first two
///   ticks. A level throw crosses the 1.4-tall cow (`EntityTypes.COW`,
///   top 65.4) at y ~= 65.40-65.45, so the hit depended on the +/-0.026
///   random spread. Pitch 15 deg down (gravity 0.03, inertia 0.99) crosses
///   x = -2.05..-2.35 on tick 2 at y ~= 64.67-64.76, inside the box under
///   any spread.
/// DETECTS: snowballs damaging non-blaze mobs, or missing hit registration.
/// CORRECTION 2026-12-06: the cow control accepted "no health update", so a
///   snowball that missed or never flew passed. It now requires the hit.
#[tokio::test(start_paused = true)]
async fn snowball_hit_on_cow_registers_but_deals_zero_damage() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Frosty").await;
    s.fixture_game_mode(&a, 1).await;
    s.fixture_inventory(&a, &[(36, "snowball", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    // Non-blaze control: cow at x=-2.5 (yaw=90 -> west -X) takes 0 HP damage.
    let cow = s.fixture_mob("cow", [-2.5, 64.0, 0.5]).await;
    let mark_c = a.mark();
    a.send_all(vec![
        out::move_pos_rot([0.5, 64.0, 0.5], 90.0, 15.0, true),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    a.send(out::use_item(0, 1, 90.0, 15.0));
    s.settle().await;
    s.tick(10).await;

    let ev_c = a.events_since(mark_c);
    assert!(
        ev_c.iter()
            .any(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == cow)),
        "snowball hit on cow must broadcast a DamageEvent even for 0.0 damage:\n{}",
        fmt_events(&ev_c)
    );
    assert!(
        latest_health(&ev_c, cow).is_none_or(|h| (h - 10.0).abs() < 1e-4),
        "snowball must deal 0 HP damage to cow:\n{}",
        fmt_events(&ev_c)
    );
    a.assert_healthy();
}

/// VANILLA: `ThrownEgg.java:57-96` (`onHitEntity`, `onHit`):
/// hitting a player deals `0.0F` damage (`HurtAnimation` / `DamageEvent`, 0 HP lost), broadcasts
/// `EntityEvent(3)`, and each impact has `1/8` chance (`random.nextInt(8) == 0`) to hatch a baby `chicken`.
/// EXPECT: (1) egg hitting player B triggers hurt feedback with 0 HP loss and `EntityEvent(3)`;
///   (2) throwing 64 eggs onto the ground hatches >= 1 baby `chicken` (`DATA_BABY_ID` index 16 = true;
///   0-hatch failure tail `(7/8)^64 < 0.02%`).
/// DETECTS: egg dealing HP damage, missing break event 3, or missing chicken hatching on impact.
#[tokio::test(start_paused = true)]
async fn thrown_egg_deals_zero_damage_and_hatches_baby_chicken_statistically() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("EggThrower").await;
    let b = s.join("EggTarget").await;
    s.fixture_inventory(&a, &[(36, "egg", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    b.move_to([0.5, 64.0, 2.8], true);
    s.tick(1).await;

    let mark_b = b.mark();
    let mark_a = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    s.settle().await;
    s.tick(10).await;

    let ev_b = b.events_since(mark_b);
    let ev_a = a.events_since(mark_a);
    assert!(
        ev_b.iter().any(|e| matches!(e.pkt, Cb::HurtAnimation { id, .. } | Cb::DamageEvent { id, .. } if id == b.entity())),
        "egg impact must trigger HurtAnimation/DamageEvent on player B:\n{}",
        fmt_events(&ev_b)
    );
    assert_eq!(
        b.st().health.map(|h| h.0),
        Some(20.0),
        "egg must deal 0.0 HP damage"
    );
    let egg_kind = vanilla::entity_type("egg");
    let egg_id = ev_a
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == egg_kind => Some(id),
            _ => None,
        })
        .unwrap();
    assert!(
        ev_a.iter()
            .any(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 3 } if id == egg_id)),
        "egg impact must emit EntityEvent(3):\n{}",
        fmt_events(&ev_a)
    );

    // Part 2: throw 64 eggs downward in creative mode; at least 1 baby chicken must hatch.
    s.fixture_game_mode(&a, 1).await;
    s.fixture_inventory(&a, &[(36, "egg", 16)]).await;
    let hatch_mark = a.mark();
    for seq in 2..=65 {
        a.send(out::use_item(0, seq, 0.0, 85.0));
        s.tick(1).await;
    }
    s.tick(10).await;

    let ev_h = a.events_since(hatch_mark);
    let chicken_kind = vanilla::entity_type("chicken");
    let hatched_baby = a.st().entities.iter().any(|(_, e)| {
        e.kind == chicken_kind && matches!(e.meta.get(&16), Some(MetaValue::Bool(true)))
    }) || ev_h
        .iter()
        .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == chicken_kind));
    assert!(
        hatched_baby,
        "64 thrown eggs must hatch >= 1 baby chicken:\n{}",
        fmt_events(&ev_h)
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `ThrownSplashPotion.java:43-88` + `HealOrHarmMobEffect.java:29-44`:
/// `scale = 1.0 - sqrt(distSqr) / 4.0`, `amount = (int)(scale * 6.0 + 0.5)` for `harming`
/// within `SPLASH_RANGE = 4.0` blocks (`distSqr < 16.0`), `0` beyond `4.0` blocks.
/// EXPECT: throwing `splash_potion[potion_contents=harming]` onto `[0.5, 64.0, 2.5]` deals
///   highest damage to a villager at `d ≈ 0` (`~6` dmg -> `~14 HP`), strictly less damage to
///   a villager at `d = 2.0` (`~3` dmg -> `~17 HP`), and `0` damage to a villager at `d = 5.5` (`20 HP`).
/// DETECTS: flat unscaled splash potion damage or wrong 4.0-block AOE radius.
#[tokio::test(start_paused = true)]
async fn splash_potion_of_harming_scales_damage_inversely_with_distance_up_to_4_blocks() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Alchemist").await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    give_splash_potion(&s, &a, 36, "harming").await;
    let v_near = s.fixture_mob("villager", [0.5, 64.0, 2.5]).await;
    let v_mid = s.fixture_mob("villager", [2.5, 64.0, 2.5]).await;
    let v_far = s.fixture_mob("villager", [6.0, 64.0, 2.5]).await;
    s.tick(1).await;

    let mark = a.mark();
    // Aim downward at [0.5, 64.0, 2.5] (dx=0, dz=2, dy=-1.5 -> pitch ~ 37 degrees).
    a.send_all(vec![
        out::move_pos_rot([0.5, 64.0, 0.5], 0.0, 35.0, true),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    a.send(out::use_item(0, 1, 0.0, 35.0));
    s.settle().await;
    s.tick(15).await;

    let ev = a.events_since(mark);
    let hp_near = latest_health(&ev, v_near).unwrap_or_else(|| {
        panic!(
            "near villager must be damaged by harming splash:\n{}",
            fmt_events(&ev)
        )
    });
    let hp_mid = latest_health(&ev, v_mid).unwrap_or_else(|| {
        panic!(
            "2-block villager must be damaged by harming splash:\n{}",
            fmt_events(&ev)
        )
    });
    let hp_far = latest_health(&ev, v_far).unwrap_or(20.0);

    assert!(
        hp_near < hp_mid && hp_mid < 20.0,
        "splash damage must decrease with distance: hp_near={hp_near}, hp_mid={hp_mid}"
    );
    assert!(
        (hp_far - 20.0).abs() < 1e-4,
        "villager >4.0 blocks away must take 0 damage, got hp_far={hp_far}"
    );
    a.assert_healthy();
}

/// VANILLA: `ThrownSplashPotion.java:73-80` (`poison` applies scaled `MobEffects.POISON`) &
/// `AbstractThrownPotion.java:66-76, 131-166` (`water` splash potion matches `PotionTags.DOUSES_FIRE`
/// & `EXTINGUISHES_ENTITIES`, destroying `fire` blocks and extinguishing burning entities).
/// EXPECT: (1) `splash_potion` of `poison` inflicts `minecraft:poison` (`UpdateMobEffect`) on a
///   nearby survival player; (2) `splash_potion` of `water` extinguishes a `fire` block at `[0, 64, 3]`
///   and clears `FLAG_ONFIRE` on a burning `cow`.
/// DETECTS: non-instant splash effects failing to apply or water splash potions not dousing fire.
#[tokio::test(start_paused = true)]
async fn splash_potion_poison_applies_effect_and_water_splash_extinguishes_fire() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Brewer").await;
    let b = s.join("TestSubject").await;
    a.move_to([0.5, 64.0, 0.5], true);
    b.move_to([0.5, 64.0, 2.5], true);
    s.tick(1).await;

    give_splash_potion(&s, &a, 36, "poison").await;
    let mark_b = b.mark();
    a.send(out::use_item(0, 1, 0.0, 35.0));
    s.settle().await;
    s.tick(12).await;

    let poison_id = vanilla::mob_effect("poison");
    let ev_b = b.events_since(mark_b);
    assert!(
        ev_b.iter().any(|e| matches!(e.pkt, Cb::UpdateMobEffect { id, effect, duration, .. } if id == b.entity() && effect == poison_id && duration > 0)),
        "poison splash potion must apply UpdateMobEffect(poison) to player B:\n{}",
        fmt_events(&ev_b)
    );

    // Move B out of the way, place fire at [0, 64, 3] + cow at [0.5, 64.0, 3.5], and douse with water splash.
    walk_to(&s, &b, [10.5, 64.0, 0.5]).await;
    s.fixture_block([0, 64, 3], "fire", &[]).await;
    let cow = s.fixture_mob("cow", [0.5, 64.0, 3.5]).await;
    s.until(&a, 10, "cow ignites in fire before water splash", |st| {
        st.entities.get(&cow).is_some_and(
            |e| matches!(e.meta.get(&0), Some(MetaValue::Byte(flags)) if *flags & 0x01 != 0),
        )
    })
    .await;

    give_splash_potion(&s, &a, 36, "water").await;
    let douse_mark = a.mark();
    a.send(out::use_item(0, 2, 0.0, 35.0));
    s.settle().await;
    s.tick(12).await;

    let ev_d = a.events_since(douse_mark);
    assert_eq!(
        a.st().block([0, 64, 3]),
        Some(vanilla::default_state("air")),
        "water splash potion must extinguish fire at [0, 64, 3]:\n{}",
        fmt_events(&ev_d)
    );
    let extinguished_cow = ev_d.iter().any(|e| {
        matches!(
            &e.pkt,
            Cb::EntityData { id, values } if *id == cow && values.iter().any(|(k, v)| *k == 0 && matches!(v, MetaValue::Byte(b) if *b & 0x01 == 0))
        )
    });
    assert!(
        extinguished_cow
            || a.st()
                .entities
                .get(&cow)
                .is_some_and(|e| matches!(e.meta.get(&0), None | Some(MetaValue::Byte(0)))),
        "burning cow near water splash must be extinguished:\n{}",
        fmt_events(&ev_d)
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `ThrownEnderpearl.java:113-168`:
/// (1) Creative player throws pearl -> teleports (`PlayerPosition` + `entity.player.teleport`), takes 0 damage.
/// (2) Owner disconnects while pearl is airborne -> pearl lands and discards cleanly (`RemoveEntities`).
/// (3) Pearl thrown into void (`Spec::void()`) below `min_y - 64` discards without teleporting or damaging owner.
/// EXPECT: creative pearl deals 0 HP loss; disconnected-owner pearl cleanly discards; void pearl discards safely.
/// DETECTS: creative pearl self-damage, panic on offline owner, or void pearl infinite fall / crash.
#[tokio::test(start_paused = true)]
async fn ender_pearl_creative_no_damage_offline_owner_and_void_edge_behaviors() {
    // 1. Creative player: teleports without 5.0 pearl damage.
    {
        let s = Server::start(Spec::survival()).await;
        s.service.enable_control().expect("enable_control");
        let a = s.join("CreativePearler").await;
        s.fixture_game_mode(&a, 1).await;
        s.fixture_inventory(&a, &[(36, "ender_pearl", 2)]).await;
        a.move_to([0.5, 64.0, 0.5], true);
        s.tick(1).await;

        let mark = a.mark();
        a.send(out::use_item(0, 1, 0.0, 45.0));
        s.until(&a, 30, "creative pearl teleports owner", |st| {
            st.events[mark..]
                .iter()
                .any(|e| matches!(e.pkt, Cb::PlayerPosition { .. }))
        })
        .await;
        s.tick(2).await;
        assert_eq!(
            a.st().health.map(|h| h.0),
            Some(20.0),
            "creative pearl must deal 0 HP damage"
        );

        // 2. Throw straight up and disconnect owner while airborne; observer sees clean RemoveEntities.
        let watcher = s.join("PearlWatcher").await;
        s.tick(2).await;
        let w_mark = watcher.mark();
        a.send(out::use_item(0, 2, 0.0, -90.0));
        s.tick(2).await;
        let pearl_kind = vanilla::entity_type("ender_pearl");
        let pearl_id = watcher
            .events_since(w_mark)
            .iter()
            .find_map(|e| match e.pkt {
                Cb::AddEntity { id, kind, .. } if kind == pearl_kind => Some(id),
                _ => None,
            })
            .expect("watcher should observe airborne ender_pearl");
        a.disconnect().await;
        s.until(
            &watcher,
            100,
            "offline-owner pearl lands and discards cleanly",
            |st| !st.entities.contains_key(&pearl_id),
        )
        .await;
        watcher.assert_healthy();
    }

    // 3. Void world: throw pearl down into the void; must discard without teleporting or damaging player.
    {
        let s = Server::start(Spec::void()).await;
        s.service.enable_control().expect("enable_control");
        let a = s.join("VoidPearler").await;
        s.fixture_block([0, 63, 0], "stone", &[]).await;
        s.fixture_inventory(&a, &[(36, "ender_pearl", 1)]).await;
        a.move_to([0.5, 64.0, 0.5], true);
        s.tick(1).await;

        let mark = a.mark();
        a.send(out::use_item(0, 1, 180.0, 75.0));
        s.settle().await;
        let pearl_kind = vanilla::entity_type("ender_pearl");
        s.until(&a, 5, "void pearl spawned", |st| {
            st.events[mark..]
                .iter()
                .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == pearl_kind))
        })
        .await;
        let pearl_id = a
            .events_since(mark)
            .iter()
            .find_map(|e| match e.pkt {
                Cb::AddEntity { id, kind, .. } if kind == pearl_kind => Some(id),
                _ => None,
            })
            .unwrap();
        s.tick(120).await;
        let ev = a.events_since(mark);
        assert!(
            !a.st().entities.contains_key(&pearl_id),
            "void pearl must discard below world:\n{}",
            fmt_events(&ev)
        );
        assert!(
            !ev.iter()
                .any(|e| matches!(e.pkt, Cb::PlayerPosition { .. })),
            "void-discarded pearl must not teleport player"
        );
        assert_eq!(
            a.st().health.map(|h| h.0),
            Some(20.0),
            "void-discarded pearl must deal 0 HP damage"
        );
        a.assert_healthy();
    }
}

/// VANILLA: `world/entity/projectile/FishingHook.java:62, 288-305, 457-528`:
/// hitting an entity sets `DATA_HOOKED_ENTITY` (index 8) = `entity.getId() + 1`;
/// retrieving the rod calls `pullEntity` (imparts `(owner - hook) * 0.1` velocity toward angler),
/// emits `EntityEvent(31)` (`FISHING_ROD_REEL_IN`), and damages `fishing_rod` by `5` for a mob
/// (`3` for an `ItemEntity`).
/// EXPECT: casting `fishing_rod` at a nearby `cow` hooks it (`DATA_HOOKED_ENTITY = cow + 1`),
///   and retracting emits `EntityEvent(31)`, imparts velocity toward the angler, and wears
///   `fishing_rod` by `5` durability.
/// DETECTS: bobbers ignoring entities, missing pull velocity, or wrong 5-durability rod wear.
#[tokio::test(start_paused = true)]
async fn fishing_bobber_hooks_cow_pulls_toward_angler_and_wears_rod_by_five() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Fisher").await;
    s.fixture_inventory(&a, &[(36, "fishing_rod", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let cow = s.fixture_mob("cow", [0.5, 64.0, 3.0]).await;
    let mark = a.mark();
    a.send_all(vec![
        out::move_pos_rot([0.5, 64.0, 0.5], 0.0, 0.0, true),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    a.send(out::use_item(0, 1, 0.0, 0.0));
    s.settle().await;

    let bobber_kind = vanilla::entity_type("fishing_bobber");
    s.until(&a, 10, "bobber hooks cow (DATA_HOOKED_ENTITY = cow + 1)", |st| {
        st.events[mark..].iter().any(|e| {
            matches!(
                &e.pkt,
                Cb::EntityData { values, .. } if values.iter().any(|(k, v)| *k == 8 && matches!(v, MetaValue::Int(h) if *h == cow + 1))
            )
        })
    })
    .await;

    let bobber_id = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == bobber_kind => Some(id),
            _ => None,
        })
        .unwrap();

    let pull_mark = a.mark();
    a.send(out::use_item(0, 2, 0.0, 0.0));
    s.settle().await;
    s.tick(3).await;

    let ev_pull = a.events_since(pull_mark);
    assert!(
        ev_pull
            .iter()
            .any(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 31 } if id == bobber_id)),
        "expected EntityEvent(31) FISHING_ROD_REEL_IN on bobber #{bobber_id}:\n{}",
        fmt_events(&ev_pull)
    );
    let pulled_vel = ev_pull.iter().find_map(|e| match e.pkt {
        Cb::EntityMotion { id, vel } if id == cow => Some(vel),
        _ => None,
    });
    assert!(
        pulled_vel.is_some_and(|v| v[2] < -0.05),
        "retracting hooked bobber must impart -Z velocity toward angler, got {pulled_vel:?}\n{}",
        fmt_events(&ev_pull)
    );
    assert_eq!(
        a.st().inventory[36].damage(),
        Some(5),
        "reeling in a hooked mob must wear fishing_rod by 5 durability"
    );
    a.assert_healthy();
}

/// VANILLA: `FishingHook.java:283-285, 467` (`canHitEntity` includes `ItemEntity`,
/// `dmg = this.hookedIn instanceof ItemEntity ? 3 : 5`).
/// EXPECT: dropping a `stone` item entity, casting `fishing_rod` onto it, and retrieving
///   hooks the `ItemEntity` (`DATA_HOOKED_ENTITY = item + 1`), imparts velocity toward the
///   angler, and wears `fishing_rod` by `3` durability.
/// DETECTS: bobbers unable to hook item entities or charging 5 instead of 3 durability for items.
#[tokio::test(start_paused = true)]
async fn fishing_bobber_hooks_item_entity_pulls_and_wears_rod_by_three() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("ItemFisher").await;
    s.fixture_inventory(&a, &[(36, "fishing_rod", 1), (37, "stone", 1)])
        .await;
    a.send_all(vec![
        out::move_pos_rot([0.5, 64.0, 0.5], 0.0, 0.0, true),
        out::set_carried_item(1),
        out::player_action(out::DROP_ITEM, [0; 3], 0, 0),
        out::set_carried_item(0),
        out::client_tick_end(),
    ]);
    s.settle().await;
    let item_kind = vanilla::entity_type("item");
    s.until(&a, 10, "dropped stone ItemEntity spawns", |st| {
        st.entities.values().any(|e| e.kind == item_kind)
    })
    .await;
    // Wait a few ticks for item entity to settle ~2 blocks south, then cast rod at it.
    s.tick(8).await;
    let item_id = a
        .st()
        .entities
        .iter()
        .find_map(|(&id, e)| (e.kind == item_kind).then_some(id))
        .unwrap();
    let item_pos = a.st().entities.get(&item_id).unwrap().pos;
    let dx = item_pos[0] - 0.5;
    let dy = (item_pos[1] + 0.12) - (64.0 + 1.62);
    let dz = item_pos[2] - 0.5;
    let horiz = dx.hypot(dz);
    let yaw = (-dx.atan2(dz)).to_degrees() as f32;
    let pitch = (-dy.atan2(horiz)).to_degrees() as f32;

    let mark = a.mark();
    a.send_all(vec![
        out::move_pos_rot([0.5, 64.0, 0.5], yaw, pitch, true),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    a.send(out::use_item(0, 1, yaw, pitch));
    s.settle().await;
    s.until(&a, 15, "bobber hooks dropped ItemEntity", |st| {
        st.events[mark..].iter().any(|e| {
            matches!(
                &e.pkt,
                Cb::EntityData { values, .. } if values.iter().any(|(k, v)| *k == 8 && matches!(v, MetaValue::Int(h) if *h == item_id + 1))
            )
        })
    })
    .await;

    let pull_mark = a.mark();
    a.send(out::use_item(0, 2, yaw, pitch));
    s.settle().await;
    s.tick(3).await;
    let ev_pull = a.events_since(pull_mark);
    assert!(
        ev_pull.iter().any(
            |e| matches!(e.pkt, Cb::EntityMotion { id, vel } if id == item_id && vel[2] < -0.02)
        ),
        "retrieving hooked item entity must pull it toward angler:\n{}",
        fmt_events(&ev_pull)
    );
    assert_eq!(
        a.st().inventory[36].damage(),
        Some(3),
        "reeling in a hooked ItemEntity must wear fishing_rod by 3 durability"
    );
    a.assert_healthy();
}
