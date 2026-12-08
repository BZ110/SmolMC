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

fn creative_slot_named(slot: i16, item: &str, name: &str) -> Vec<u8> {
    let mut payload = Wr::default();
    payload.u8(8); // NBT TAG_String
    payload.raw(&(name.len() as u16).to_be_bytes());
    payload.raw(name.as_bytes());

    let mut w = Wr::packet(sb::SET_CREATIVE_MODE_SLOT);
    w.i16(slot)
        .varint(1)
        .varint(vanilla::item_id(item))
        .varint(1)
        .varint(0)
        .varint(vanilla::component_id("custom_name"))
        .varint(payload.0.len() as i32)
        .raw(&payload.0);
    w.finish()
}

/// VANILLA: `world/entity/ai/goal/SwellGoal.java:45-51` (`tick`):
/// `if (this.creeper.distanceToSqr(this.target) > 49.0D) this.creeper.setSwellDir(-1);`.
/// `Creeper.tick` decrements `swell` while `DATA_SWELL_DIR` (index 16) is `-1`, aborting detonation.
/// EXPECT: creeper spawned 2 blocks from a survival player enters swell (`DATA_SWELL_DIR = 1`),
///   then when the player retreats beyond `7.0` blocks (`x = 12.5`), `DATA_SWELL_DIR` returns to
///   `-1`, no `Cb::Explode` occurs, and the creeper remains alive.
/// DETECTS: irreversible creeper fuse once triggered or wrong 7.0-block abort threshold (`49.0`).
#[tokio::test(start_paused = true)]
async fn creeper_swell_aborts_when_player_retreats_beyond_seven_blocks() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Sprinter").await;
    s.fixture_time(18_000, true).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let mark = a.mark();
    let cid = s.fixture_mob("creeper", [2.5, 64.0, 0.5]).await;
    s.until(&a, 15, "creeper starts swelling (DATA_SWELL_DIR=1)", |st| {
        st.events[mark..].iter().any(|e| {
            matches!(
                &e.pkt,
                Cb::EntityData { id, values } if *id == cid && values.iter().any(|(k, v)| *k == 16 && matches!(v, MetaValue::Int(1)))
            )
        })
    })
    .await;

    // Retreat beyond 7.0 blocks (creeper is near x=2.5, player moves to x=12.5 -> dist >= 9.0).
    let retreat_mark = a.mark();
    walk_to(&s, &a, [12.5, 64.0, 0.5]).await;
    s.tick(35).await;

    let ev = a.events_since(retreat_mark);
    let aborted = ev.iter().any(|e| {
        matches!(
            &e.pkt,
            Cb::EntityData { id, values } if *id == cid && values.iter().any(|(k, v)| *k == 16 && matches!(v, MetaValue::Int(-1)))
        )
    });
    assert!(
        aborted,
        "creeper must reset DATA_SWELL_DIR (index 16) to -1 after >7 block retreat:\n{}",
        fmt_events(&ev)
    );
    assert!(
        !ev.iter().any(|e| matches!(e.pkt, Cb::Explode { .. })),
        "aborted creeper must not explode:\n{}",
        fmt_events(&ev)
    );
    assert!(
        a.st().entities.contains_key(&cid),
        "aborted creeper must remain alive"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/monster/Creeper.java:215-235` (`mobInteract`) & `133-152` (`tick`):
/// using `flint_and_steel` (`ItemTags.CREEPER_IGNITERS`) plays `item.flintandsteel.use`,
/// calls `ignite()` (`DATA_IS_IGNITED` index 18 = true), wears the tool by `1` durability,
/// and forces `swellDir = 1` every tick until `explodeCreeper()` at `swell >= 30` even if
/// the player moves away.
/// The ignite sound is `level().playSound(player, ...)` (`Creeper.java:221`),
/// which `PlayerList.broadcast` skips for the interacting player.
/// EXPECT: interacting with a creeper using `flint_and_steel`, then retreating > 7 blocks,
///   still sets `DATA_IS_IGNITED = true`, wears `flint_and_steel` by 1, an
///   observer hears `item.flintandsteel.use` (the igniting player does not),
///   and the creeper detonates (`Cb::Explode { radius: 3.0 }`) after 30 ticks.
/// CORRECTION 2026-12-06: previously required the sound on the igniting player.
/// DETECTS: ignored flint_and_steel interaction on creepers, missing durability cost, or abortable forced ignition.
#[tokio::test(start_paused = true)]
async fn flint_and_steel_ignites_creeper_and_forces_30_tick_explosion() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Saboteur").await;
    // Listener ~9 blocks from the creeper: inside the 16-block sound range,
    // outside the radius-3 explosion.
    let o = s.join("Listener").await;
    walk_to(&s, &o, [0.5, 64.0, 9.5]).await;
    s.fixture_time(18_000, true).await;
    s.fixture_inventory(&a, &[(36, "flint_and_steel", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let cid = s.fixture_mob("creeper", [2.5, 64.0, 0.5]).await;
    let mark = a.mark();
    let omark = o.mark();
    a.send(out::interact(cid, 0, [0.0, 0.5, 0.0], false));
    s.settle().await;
    // Retreat beyond 7.0 blocks so only forced ignition (not SwellGoal proximity) can detonate.
    walk_to(&s, &a, [-8.5, 64.0, 0.5]).await;
    s.tick(35).await;

    let ev = a.events_since(mark);
    let oev = o.events_since(omark);
    assert!(
        has_sound(&oev, "item.flintandsteel.use"),
        "observer expected item.flintandsteel.use sound:\n{}",
        fmt_events(&oev)
    );
    assert!(
        !has_sound(&ev, "item.flintandsteel.use"),
        "the igniting player is excluded from its own flint sound:\n{}",
        fmt_events(&ev)
    );
    let ignited = ev.iter().any(|e| {
        matches!(
            &e.pkt,
            Cb::EntityData { id, values } if *id == cid && values.iter().any(|(k, v)| *k == 18 && matches!(v, MetaValue::Bool(true)))
        )
    });
    assert!(
        ignited,
        "expected DATA_IS_IGNITED (index 18) = true:\n{}",
        fmt_events(&ev)
    );
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::Explode { radius, .. } if (radius - 3.0).abs() < 0.01)),
        "forced creeper ignition must explode at radius 3.0:\n{}",
        fmt_events(&ev)
    );
    assert!(
        !a.st().entities.contains_key(&cid),
        "ignited creeper must be removed after explosion"
    );
    assert_eq!(
        a.st().inventory[36].damage(),
        Some(1),
        "flint_and_steel must take 1 durability damage"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/animal/sheep/Sheep.java:145-187, 254-267` + `loot_table/shearing/sheep/white.json`:
/// interacting with `shears` when `!isSheared() && !isBaby()` plays `entity.sheep.shear`,
/// spawns `1..=3` wool items, sets `DATA_WOOL_ID` (index 18) bit `0x10`, and damages `shears` by 1.
/// A subsequent shear while sheared does nothing (`readyForShearing() == false`).
/// EXPECT: first shear yields `1..=3` `*_wool` drops, sets `DATA_WOOL_ID & 0x10 != 0`, wears shears to 1;
///   second shear spawns 0 wool and keeps shears damage at 1.
/// DETECTS: missing wool drops, missing sheared flag bit 0x10, infinite re-shearing, or missing tool wear.
#[tokio::test(start_paused = true)]
async fn shearing_sheep_drops_wool_sets_sheared_flag_wears_shears_and_blocks_reshear() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Shearer").await;
    s.fixture_inventory(&a, &[(36, "shears", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let sid = s.fixture_mob("sheep", [2.5, 64.0, 0.5]).await;
    let mark1 = a.mark();
    a.send(out::interact(sid, 0, [0.0, 0.5, 0.0], false));
    s.settle().await;
    s.tick(3).await;

    let ev1 = a.events_since(mark1);
    assert!(
        has_sound(&ev1, "entity.sheep.shear"),
        "expected entity.sheep.shear sound:\n{}",
        fmt_events(&ev1)
    );
    let sheared_flag = ev1.iter().any(|e| {
        matches!(
            &e.pkt,
            Cb::EntityData { id, values } if *id == sid && values.iter().any(|(k, v)| *k == 18 && matches!(v, MetaValue::Byte(b) if *b & 0x10 != 0))
        )
    });
    assert!(
        sheared_flag,
        "expected Sheep DATA_WOOL_ID (index 18) & 0x10:\n{}",
        fmt_events(&ev1)
    );

    let item_kind = vanilla::entity_type("item");
    let mut wool_count = 0;
    for e in &ev1 {
        if let Cb::AddEntity { id: eid, kind, .. } = e.pkt
            && kind == item_kind
        {
            if let Some((name, n)) = ev1.iter().find_map(|d| match &d.pkt {
                Cb::EntityData { id: did, values } if *did == eid => {
                    values.iter().find_map(|(k, v)| match (k, v) {
                        (8, MetaValue::Stack(st)) => Some((st.name().to_string(), st.count)),
                        _ => None,
                    })
                }
                _ => None,
            }) {
                assert!(
                    name.ends_with("_wool"),
                    "expected wool drop from shearing, got {name}"
                );
                wool_count += n;
            }
        }
    }
    assert!(
        (1..=3).contains(&wool_count),
        "shearing sheep must drop 1..=3 wool, got {wool_count}"
    );
    assert_eq!(
        a.st().inventory[36].damage(),
        Some(1),
        "shears must wear by 1 durability"
    );

    // Second shear while already sheared must be a no-op.
    let mark2 = a.mark();
    a.send(out::interact(sid, 0, [0.0, 0.5, 0.0], false));
    s.settle().await;
    s.tick(3).await;
    let ev2 = a.events_since(mark2);
    assert!(
        !has_sound(&ev2, "entity.sheep.shear"),
        "already-sheared sheep must not emit shear sound"
    );
    assert!(
        !ev2.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == item_kind)),
        "already-sheared sheep must drop no wool:\n{}",
        fmt_events(&ev2)
    );
    assert_eq!(
        a.st().inventory[36].damage(),
        Some(1),
        "failed re-shear must not wear shears"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/ai/goal/EatBlockGoal.java` + `Sheep.ate()` (`Sheep.java:295-302`):
/// when grazing on `grass_block`, `EatBlockGoal.start` broadcasts `EntityEvent(10)` (`EAT_GRASS`),
/// converts `grass_block` to `dirt` at tick 36 (`eatAnimationTick == 4`), and calls `Sheep.ate()`
/// which clears the `0x10` sheared bit in `DATA_WOOL_ID` (index 18).
/// EXPECT: among 4 sheared sheep standing on flat `grass_block`, at least one emits
///   `EntityEvent(10)` and clears `DATA_WOOL_ID & 0x10` back to `0` after grazing.
/// DETECTS: missing `EatBlockGoal` grazing or wool never regrowing after eating grass.
#[tokio::test(start_paused = true)]
async fn sheared_sheep_eats_grass_with_event_10_and_regrows_wool() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Shepherd").await;
    s.fixture_game_mode(&a, 1).await;
    s.fixture_inventory(&a, &[(36, "shears", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let mut sheep = Vec::new();
    for i in 0..4 {
        let sid = s
            .fixture_mob("sheep", [2.5 + (i as f64) * 0.5, 64.0, 0.5])
            .await;
        a.send(out::interact(sid, 0, [0.0, 0.5, 0.0], false));
        s.tick(1).await;
        sheep.push(sid);
    }

    let mark = a.mark();
    s.until(
        &a,
        2500,
        "at least one sheared sheep emits EntityEvent(10) EAT_GRASS",
        |st| {
            st.events[mark..]
                .iter()
                .any(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 10 } if sheep.contains(&id)))
        },
    )
    .await;
    // Allow remaining 40 ticks of EatBlockGoal animation so eatAnimationTick reaches 4 -> ate().
    s.tick(45).await;

    let ev = a.events_since(mark);
    let eating_id = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::EntityEvent { id, event: 10 } if sheep.contains(&id) => Some(id),
            _ => None,
        })
        .unwrap();
    let regrew = ev.iter().any(|e| {
        matches!(
            &e.pkt,
            Cb::EntityData { id, values } if *id == eating_id && values.iter().any(|(k, v)| *k == 18 && matches!(v, MetaValue::Byte(b) if *b & 0x10 == 0))
        )
    });
    assert!(
        regrew,
        "sheep #{eating_id} must clear sheared bit 0x10 after EntityEvent(10):\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/animal/cow/AbstractCow.java:93-105` (`mobInteract`):
/// using an empty `bucket` on an adult cow plays `entity.cow.milk` and calls
/// `ItemUtils.createFilledResult(itemStack, player, Items.MILK_BUCKET.getDefaultInstance())`.
/// The sound is `player.playSound(...)`, and `Player.playSound`
/// (`Player.java:401-403`) passes the player itself as `except`.
/// EXPECT: (1) a single `bucket` becomes `milk_bucket` x1, an observer hears
///   `entity.cow.milk` and the milking player does not;
///   (2) a stack of 2 `bucket`s shrinks to 1 `bucket` and adds 1 `milk_bucket`.
/// CORRECTION 2026-12-06: previously required the sound on the milking player.
/// DETECTS: missing cow milking, bucket not consumed, or missing `entity.cow.milk` sound.
#[tokio::test(start_paused = true)]
async fn cow_milking_with_empty_bucket_fills_milk_bucket_and_plays_sound() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Dairymaid").await;
    let o = s.join("Listener").await;
    walk_to(&s, &o, [0.5, 64.0, 3.5]).await;
    s.fixture_inventory(&a, &[(36, "bucket", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let cid = s.fixture_mob("cow", [2.5, 64.0, 0.5]).await;
    let mark = a.mark();
    let omark = o.mark();
    a.send(out::interact(cid, 0, [0.0, 0.5, 0.0], false));
    s.settle().await;
    s.tick(2).await;

    let ev = a.events_since(mark);
    let oev = o.events_since(omark);
    assert!(
        has_sound(&oev, "entity.cow.milk"),
        "observer expected entity.cow.milk sound:\n{}",
        fmt_events(&oev)
    );
    assert!(
        !has_sound(&ev, "entity.cow.milk"),
        "the milking player is excluded from its own milk sound:\n{}",
        fmt_events(&ev)
    );
    {
        let st = a.st();
        assert_eq!(
            (st.inventory[36].name(), st.inventory[36].count),
            ("milk_bucket", 1)
        );
    }

    // Also test stacked buckets (2 -> 1 bucket + 1 milk_bucket elsewhere in inventory).
    s.fixture_inventory(&a, &[(36, "bucket", 2)]).await;
    a.send(out::interact(cid, 0, [0.0, 0.5, 0.0], false));
    s.settle().await;
    s.tick(2).await;
    {
        let st = a.st();
        assert_eq!(
            (st.inventory[36].name(), st.inventory[36].count),
            ("bucket", 1)
        );
        let milk_total: i32 = st
            .inventory
            .iter()
            .filter(|stack| stack.name() == "milk_bucket")
            .map(|stack| stack.count)
            .sum();
        assert_eq!(
            milk_total, 1,
            "milking with 2-bucket stack must grant 1 milk_bucket"
        );
    }
    a.assert_healthy();
}

/// VANILLA: `world/entity/animal/Animal.java:47, 144-242` (`mobInteract`, `setInLove`,
/// `spawnChildFromBreeding`), `AgeableMob.DATA_BABY_ID` (index 16):
/// feeding two adult cows `wheat` consumes 1 `wheat` each, emits `EntityEvent(18)` (`IN_LOVE_HEARTS`),
/// spawns a baby `cow` (`DATA_BABY_ID = true`), drops `1..=7` XP (`experience_orb`), and sets
/// both parents' age to `6000` (rejecting immediate re-feeding).
/// EXPECT: baby cow spawns with `DATA_BABY_ID = true`, wheat drops 4 -> 2, XP orb spawns and
///   yields 1..=7 XP on pickup, and feeding a parent again does not consume wheat.
/// DETECTS: broken breeding, missing baby flag, missing XP orb, or missing 6000-tick cooldown.
#[tokio::test(start_paused = true)]
async fn breeding_two_cows_with_wheat_emits_love_spawns_baby_awards_xp_and_sets_cooldown() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Rancher").await;
    s.fixture_inventory(&a, &[(36, "wheat", 4)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let c1 = s.fixture_mob("cow", [2.0, 64.0, 0.5]).await;
    let c2 = s.fixture_mob("cow", [2.5, 64.0, 1.0]).await;
    let mark = a.mark();
    a.send(out::interact(c1, 0, [0.0, 0.5, 0.0], false));
    a.send(out::interact(c2, 0, [0.0, 0.5, 0.0], false));
    s.settle().await;

    let cow_kind = vanilla::entity_type("cow");
    let orb_kind = vanilla::entity_type("experience_orb");
    s.until(&a, 100, "baby cow and XP orb spawned from breeding", |st| {
        let has_baby = st.entities.iter().any(|(&id, e)| {
            id != c1
                && id != c2
                && e.kind == cow_kind
                && matches!(e.meta.get(&16), Some(MetaValue::Bool(true)))
        });
        let has_orb = st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == orb_kind));
        has_baby && has_orb
    })
    .await;

    let ev = a.events_since(mark);
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 18 } if id == c1)),
        "cow 1 must emit EntityEvent(18) IN_LOVE_HEARTS:\n{}",
        fmt_events(&ev)
    );
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 18 } if id == c2)),
        "cow 2 must emit EntityEvent(18) IN_LOVE_HEARTS:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        a.st().inventory[36].count,
        2,
        "feeding two cows must consume 2 wheat"
    );

    // Walk to parents to pick up the breeding XP orb and confirm 1..=7 XP.
    walk_to(&s, &a, [2.2, 64.0, 0.7]).await;
    s.tick(5).await;
    let xp_total = a
        .events_since(mark)
        .iter()
        .rev()
        .find_map(|e| match e.pkt {
            Cb::Experience { total, .. } => Some(total),
            _ => None,
        })
        .unwrap_or(0);
    assert!(
        (1..=7).contains(&xp_total),
        "breeding XP reward must be 1..=7, got {xp_total}"
    );

    // Immediate re-feed must be rejected due to 6000-tick breeding cooldown (`age == 6000`).
    let mark2 = a.mark();
    a.send(out::interact(c1, 0, [0.0, 0.5, 0.0], false));
    s.settle().await;
    s.tick(3).await;
    assert_eq!(
        a.st().inventory[36].count,
        2,
        "parent cow on 6000-tick cooldown must not consume wheat"
    );
    assert!(
        !a.events_since(mark2)
            .iter()
            .any(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 18 } if id == c1)),
        "parent cow on cooldown must not re-enter love mode"
    );
    a.assert_healthy();
}

/// VANILLA: `AbstractSkeleton.java` + `RangedBowAttackGoal.java` + `EntitySelector.NO_CREATIVE_OR_SPECTATOR`:
/// skeleton shoots arrows at a visible survival player within `15.0` blocks (`attackRadius`),
/// and stops targeting/firing once the player switches to Creative (`game_mode = 1`).
/// EXPECT: skeleton shoots at survival player at 8 blocks, then fires 0 arrows for 70 ticks after
///   the player switches to Creative.
/// DETECTS: skeletons shooting creative players or retaining stale targets across game-mode change.
#[tokio::test(start_paused = true)]
async fn skeleton_stops_shooting_when_target_switches_to_creative() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("ArcherTarget").await;
    s.fixture_time(18_000, true).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let mark1 = a.mark();
    let _sid = s.fixture_mob("skeleton", [8.5, 64.0, 0.5]).await;
    let arrow = vanilla::entity_type("arrow");
    s.until(&a, 90, "skeleton fires arrow at survival player", |st| {
        st.events[mark1..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == arrow))
    })
    .await;

    // Switch to creative mode and confirm no new arrows are launched.
    s.fixture_game_mode(&a, 1).await;
    s.tick(5).await;
    let mark2 = a.mark();
    s.tick(70).await;
    let ev2 = a.events_since(mark2);
    assert!(
        !ev2.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == arrow)),
        "skeleton must stop shooting when target enters Creative mode:\n{}",
        fmt_events(&ev2)
    );
    a.assert_healthy();
}

/// VANILLA: `RangedBowAttackGoal.java:77, 132-133` + `Attributes.FOLLOW_RANGE` (`16.0`):
/// skeleton stops firing when target has no line of sight and moves beyond follow/attack range (`> 20` blocks).
/// EXPECT: after shooting once at 8 blocks, retreating behind a 2-high opaque wall at `x = -16`
///   (`dist > 22` blocks) halts skeleton arrow launches for 70 ticks.
/// DETECTS: skeleton shooting through solid walls or firing beyond follow range.
#[tokio::test(start_paused = true)]
async fn skeleton_stops_shooting_when_out_of_range_behind_wall() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("SniperTarget").await;
    s.fixture_time(18_000, true).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let mark1 = a.mark();
    let _sid = s.fixture_mob("skeleton", [8.5, 64.0, 0.5]).await;
    let arrow = vanilla::entity_type("arrow");
    s.until(&a, 90, "skeleton initially fires at 8 blocks", |st| {
        st.events[mark1..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == arrow))
    })
    .await;

    // Place a 2-high stone wall at x = -2 and retreat to x = -16.5 (>22 blocks from skeleton).
    for z in -3..=3 {
        for y in 64..=66 {
            s.fixture_block([-2, y, z], "stone", &[]).await;
        }
    }
    walk_to(&s, &a, [-16.5, 64.0, 0.5]).await;
    s.tick(5).await;
    let mark2 = a.mark();
    s.tick(70).await;
    let ev2 = a.events_since(mark2);
    assert!(
        !ev2.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == arrow)),
        "skeleton must not shoot player >22 blocks away behind stone wall:\n{}",
        fmt_events(&ev2)
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/monster/cubemob/AbstractCubeMob.java:44, 191-221` (`remove`, `ID_SIZE` index 18):
/// when a slime with `size > 1` dies (`isDeadOrDying()`), `remove` spawns `2 + random.nextInt(3)` (`2..=4`)
/// child slimes with `size / 2` (`ID_SIZE = size / 2`).
/// EXPECT: killing a `slime` whose `ID_SIZE > 1` spawns `2..=4` new `slime` entities whose
///   `ID_SIZE` equals `parent_size / 2`.
/// DETECTS: slimes dying without splitting, wrong split count, or wrong child size.
#[tokio::test(start_paused = true)]
async fn slime_size_greater_than_one_splits_into_2_to_4_smaller_slimes_on_death() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("SlimeHunter").await;
    s.fixture_game_mode(&a, 1).await;
    s.fixture_inventory(&a, &[(36, "diamond_sword", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let slime_kind = vanilla::entity_type("slime");
    let mut target_slime: Option<(i32, i32)> = None;
    for attempt in 0..12 {
        let mark = a.mark();
        let x = 2.5 + (attempt as f64) * 0.1;
        let sid = s.fixture_mob("slime", [x, 64.0, 0.5]).await;
        s.tick(2).await;
        let size = a
            .events_since(mark)
            .iter()
            .find_map(|e| match &e.pkt {
                Cb::EntityData { id, values } if *id == sid => {
                    values.iter().find_map(|(k, v)| match (k, v) {
                        (18, MetaValue::Int(sz)) => Some(*sz),
                        _ => None,
                    })
                }
                _ => None,
            })
            .unwrap_or(1);
        if size > 1 {
            target_slime = Some((sid, size));
            break;
        }
        // Clear size-1 slime so it doesn't clutter split count.
        a.send(out::attack(sid));
        s.tick(25).await;
    }

    let (sid, parent_size) =
        target_slime.expect("failed to roll a slime with size > 1 in 12 spawns");
    let split_mark = a.mark();
    for _ in 0..8 {
        if !a.st().entities.contains_key(&sid) {
            break;
        }
        a.send(out::attack(sid));
        s.tick(12).await;
    }
    s.tick(25).await;

    let ev = a.events_since(split_mark);
    assert!(
        !a.st().entities.contains_key(&sid),
        "parent slime #{sid} must die and be removed:\n{}",
        fmt_events(&ev)
    );
    let children: Vec<i32> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == slime_kind && id != sid => Some(id),
            _ => None,
        })
        .collect();
    assert!(
        (2..=4).contains(&children.len()),
        "slime size={parent_size} death must spawn 2..=4 child slimes, got {}:\n{}",
        children.len(),
        fmt_events(&ev)
    );
    for child_id in children {
        let child_size = ev.iter().find_map(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == child_id => {
                values.iter().find_map(|(k, v)| match (k, v) {
                    (18, MetaValue::Int(sz)) => Some(*sz),
                    _ => None,
                })
            }
            _ => None,
        });
        assert_eq!(
            child_size,
            Some(parent_size / 2),
            "split child slime #{child_id} must have size {}",
            parent_size / 2
        );
    }
    a.assert_healthy();
}

/// VANILLA: `LivingEntity.pushEntities` (`unz/net/minecraft/world/entity/LivingEntity.java:3428-3454`)
/// & `GameRules.MAX_ENTITY_CRAMMING = 24` (`GameRules.java:51`):
/// when `pushableEntities.size() > 23` (i.e. >= 25 entities overlapping in a 1x1 cell),
/// each tick has a `1/4` chance to deal `6.0F` `cramming` damage; `<= 24` entities take 0 cramming damage.
/// EXPECT: 24 cows in a 1x1 stone pen take 0 `cramming` damage over 30 ticks; adding a 25th cow
///   triggers `DamageEvent(minecraft:cramming)` / `6.0` damage within 40 ticks.
/// DETECTS: missing `MAX_ENTITY_CRAMMING` rule or off-by-one threshold (<25 or >25).
#[tokio::test(start_paused = true)]
async fn entity_cramming_deals_cramming_damage_above_24_entities_in_1x1_pen() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("CramWatcher").await;
    s.fixture_game_mode(&a, 1).await;

    // 1x1 stone pen around [4, 64, 0] (3 blocks high).
    for (x, z) in [(3, 0), (5, 0), (4, -1), (4, 1)] {
        for y in 64..=66 {
            s.fixture_block([x, y, z], "stone", &[]).await;
        }
    }

    let mut cows = Vec::new();
    for _ in 0..24 {
        cows.push(s.fixture_mob("cow", [4.5, 64.0, 0.5]).await);
    }
    let mark24 = a.mark();
    s.tick(30).await;
    let ev24 = a.events_since(mark24);
    assert!(
        !ev24
            .iter()
            .any(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if cows.contains(&id))),
        "24 cows (<= MAX_ENTITY_CRAMMING) must take 0 cramming damage:\n{}",
        fmt_events(&ev24)
    );

    // 25th cow exceeds MAX_ENTITY_CRAMMING = 24.
    // CORRECTION 2026-12-06 (authorized change to an approved contract, Awaiting validation):
    // require `minecraft:cramming` in the synced `minecraft:damage_type` registry instead
    // of falling back to accepting any damage type via `is_none_or`.
    cows.push(s.fixture_mob("cow", [4.5, 64.0, 0.5]).await);
    let cram_idx = a
        .st()
        .registry_index("minecraft:damage_type", "minecraft:cramming")
        .expect("minecraft:cramming missing from synced minecraft:damage_type registry");
    let mark25 = a.mark();
    s.until(
        &a,
        50,
        "25 cows in 1x1 pen trigger cramming DamageEvent",
        |st| {
            st.events[mark25..].iter().any(|e| matches!(
            e.pkt,
            Cb::DamageEvent { id, source_type, .. } if cows.contains(&id) && source_type == cram_idx
        ))
        },
    )
    .await;
    a.assert_healthy();
}

/// VANILLA: `world/item/NameTagItem.java:18-37` (`interactLivingEntity`) &
/// `world/entity/Mob.java:758-768` (`checkDespawn`):
/// applying a named `name_tag` sets `DATA_CUSTOM_NAME` (index 2) and calls `mob.setPersistenceRequired()`;
/// moving > `128` blocks (`MobCategory.MONSTER.getDespawnDistance() = 128`) away from an un-named
/// monster triggers instant discard, while a name-tagged monster persists and re-pairs upon return.
/// EXPECT: naming zombie A sets `DATA_CUSTOM_NAME` and consumes the `name_tag`; walking >132 blocks away
///   and returning finds zombie A re-paired (`AddEntity`) while un-named zombie B was despawned.
/// DETECTS: name_tag not persisting mobs, missing `DATA_CUSTOM_NAME`, or missing >128-block despawn.
#[tokio::test(start_paused = true)]
async fn named_mob_persists_beyond_128_blocks_while_unnamed_hostile_mob_despawns() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Tagger").await;
    s.fixture_game_mode(&a, 1).await;
    s.fixture_time(18_000, true).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    a.send(creative_slot_named(36, "name_tag", "Buddy"));
    s.tick(2).await;

    let z_named = s.fixture_mob("zombie", [2.5, 64.0, 0.5]).await;
    let z_unnamed = s.fixture_mob("zombie", [2.5, 64.0, 2.5]).await;
    let tag_mark = a.mark();
    a.send(out::interact(z_named, 0, [0.0, 1.0, 0.0], false));
    s.settle().await;
    s.tick(3).await;

    let tag_ev = a.events_since(tag_mark);
    let has_name_meta = tag_ev.iter().any(|e| {
        matches!(
            &e.pkt,
            Cb::EntityData { id, values } if *id == z_named && values.iter().any(|(k, v)| *k == 2 && matches!(v, MetaValue::OptText(Some(_))))
        )
    });
    assert!(
        has_name_meta,
        "name_tag must set DATA_CUSTOM_NAME (index 2):\n{}",
        fmt_events(&tag_ev)
    );

    // Move >128 blocks away (to x=136.5) so ChunkMap untracks both zombies and Mob.checkDespawn runs.
    walk_to(&s, &a, [136.5, 64.0, 0.5]).await;
    s.tick(5).await;

    // Return to [0.5, 64.0, 0.5]: named zombie must re-pair; unnamed zombie must stay despawned.
    let return_mark = a.mark();
    walk_to(&s, &a, [0.5, 64.0, 0.5]).await;
    s.tick(5).await;

    let ret_ev = a.events_since(return_mark);
    assert!(
        a.st().entities.contains_key(&z_named),
        "name-tagged zombie #{z_named} must persist beyond 128 blocks and re-pair:\n{}",
        fmt_events(&ret_ev)
    );
    assert!(
        !a.st().entities.contains_key(&z_unnamed),
        "un-named zombie #{z_unnamed} must despawn beyond 128 blocks:\n{}",
        fmt_events(&ret_ev)
    );
    a.assert_healthy();
}
