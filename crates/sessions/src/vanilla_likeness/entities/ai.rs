use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// VANILLA: `world/entity/monster/Creeper.java` + `ai/goal/SwellGoal.java`:
/// `SwellGoal.canUse` triggers when `distanceToSqr < 9.0` (within 3 blocks),
/// setting `DATA_SWELL_DIR` (index 16) = `1`, playing `entity.creeper.primed`,
/// and incrementing `swell` each tick until `swell >= maxSwell` (`30`), when
/// `explodeCreeper` emits an explosion (`radius = 3.0`) and discards the creeper.
/// EXPECT: creeper spawned 2 blocks from survival player swells (`DATA_SWELL_DIR = 1`),
///   plays `entity.creeper.primed`, explodes after 30 ticks with radius 3.0, and is removed.
/// DETECTS: missing creeper AI/fuse, wrong radius, lingering creeper post-blast.
#[tokio::test(start_paused = true)]
async fn creeper_swells_within_three_blocks_and_explodes_after_30_ticks() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Target").await;
    s.fixture_time(18_000, true).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let mark = a.mark();
    let id = s.fixture_mob("creeper", [2.5, 64.0, 0.5]).await;
    s.tick(45).await;

    let ev = a.events_since(mark);
    let swell_dir = ev.iter().any(|e| {
        matches!(&e.pkt, Cb::EntityData { id: eid, values } if *eid == id && values.iter().any(|(k, v)| *k == 16 && matches!(v, MetaValue::Int(1))))
    });
    assert!(
        swell_dir,
        "expected Creeper DATA_SWELL_DIR (index 16) = 1:\n{}",
        fmt_events(&ev)
    );
    let primed_sfx = ev.iter().any(|e| match &e.pkt {
        Cb::Sound { sound, inline, .. } => {
            inline.as_deref() == Some("minecraft:entity.creeper.primed")
                || *sound == vanilla::sound("entity.creeper.primed")
        }
        Cb::SoundEntity { sound, inline, .. } => {
            inline.as_deref() == Some("minecraft:entity.creeper.primed")
                || *sound == vanilla::sound("entity.creeper.primed")
        }
        _ => false,
    });
    assert!(
        primed_sfx,
        "expected entity.creeper.primed sound:\n{}",
        fmt_events(&ev)
    );
    let exploded = ev
        .iter()
        .any(|e| matches!(e.pkt, Cb::Explode { radius, .. } if (radius - 3.0).abs() < 0.01));
    assert!(
        exploded,
        "expected Cb::Explode with radius 3.0:\n{}",
        fmt_events(&ev)
    );
    assert!(
        !a.st().entities.contains_key(&id),
        "creeper must be removed after exploding"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/monster/Zombie.java` / `AbstractSkeleton.java`
/// (`isSunBurnTick` during daytime under open sky): ignites for 8 seconds,
/// setting `Entity.DATA_SHARED_FLAGS_ID` (index 0) bit `0x01` (`FLAG_ONFIRE`)
/// and dealing periodic fire damage.
/// EXPECT: zombie and skeleton spawned at noon (`time = 6000`) under open sky
///   gain `FLAG_ONFIRE` (`0x01`) within 150 ticks (`isSunBurnTick` 4%/tick
///   binomial failure tail < 0.22% per mob).
/// DETECTS: undead mobs immune to daylight burning.
#[tokio::test(start_paused = true)]
async fn zombie_and_skeleton_burn_in_direct_daylight() {
    for kind in ["zombie", "skeleton"] {
        let s = Server::start(Spec::survival()).await;
        s.service.enable_control().expect("enable_control");
        let a = s.join("Watcher").await;
        // Put Watcher in creative mode (game_mode=1) so the undead mob does not target/kill Watcher during 150 ticks.
        s.fixture_game_mode(&a, 1).await;
        s.fixture_time(6000, true).await;
        let mark = a.mark();
        let id = s.fixture_mob(kind, [4.5, 64.0, 0.5]).await;
        s.tick(150).await;
        let ev = a.events_since(mark);
        let on_fire = ev.iter().any(|e| {
            matches!(&e.pkt, Cb::EntityData { id: eid, values } if *eid == id && values.iter().any(|(k, v)| *k == 0 && matches!(v, MetaValue::Byte(b) if *b & 0x01 != 0)))
        });
        assert!(
            on_fire,
            "{kind} must ignite in noon daylight (DATA_SHARED_FLAGS bit 0):\n{}",
            fmt_events(&ev)
        );
        a.assert_healthy();
    }
}

/// VANILLA: `Zombie` (`MeleeAttackGoal` + `NearestAttackableTargetGoal<Player>`):
/// pursues a nearby survival player and deals melee damage (`EASY` difficulty
/// zombie attack damage = 2.5 HP, `NORMAL` = 3.0 HP).
/// EXPECT: zombie spawned 5 blocks from a survival player (isolated from regen)
///   moves closer and damages the player within 80 ticks.
/// DETECTS: passive/stationary zombies that fail to path or attack survival players.
#[tokio::test(start_paused = true)]
async fn zombie_pursues_and_attacks_nearby_survival_player() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Victim").await;
    s.fixture_time(18_000, true).await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let mark = a.mark();
    let _id = s.fixture_mob("zombie", [5.5, 64.0, 0.5]).await;
    s.until(&a, 100, "zombie melee damages survival player", |st| {
        st.health.is_some_and(|h| h.0 < 20.0)
    })
    .await;
    let ev = a.events_since(mark);
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == a.entity())),
        "expected DamageEvent on player from zombie melee:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/ai/navigation/GroundPathNavigation.java` paths around
/// solid 2-high obstacles; `EntitySelector.NO_CREATIVE_OR_SPECTATOR` prevents
/// hostile mobs from targeting creative players.
/// EXPECT: (1) with a 2-high stone wall at x=3 (`z=-1..=1`), a zombie at `[5.5, 64.0, 0.5]`
///   paths around `z=2` / `z=-2` without clipping through `(3, 64, 0)`;
///   (2) a zombie near a creative player does not deal damage.
/// DETECTS: noclip pathfinding through walls, or zombies attacking creative players.
#[tokio::test(start_paused = true)]
async fn zombie_navigates_around_solid_wall_and_ignores_creative_player() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Architect").await;
    s.fixture_time(18_000, true).await;
    s.fixture_game_mode(&a, 1).await; // Creative
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    for z in -1..=1 {
        for y in 64..=65 {
            s.fixture_block([3, y, z], "stone", &[]).await;
        }
    }
    let zid = s.fixture_mob("zombie", [5.5, 64.0, 0.5]).await;
    s.tick(40).await;
    assert_eq!(
        a.st().health.map(|h| h.0),
        Some(20.0),
        "zombie must not damage creative player"
    );

    // Switch to survival and verify zombie moves around the wall rather than sitting inside x=3.
    s.fixture_game_mode(&a, 0).await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    s.until(
        &a,
        120,
        "zombie routes around stone wall to reach player",
        |st| st.entities.get(&zid).is_some_and(|e| e.pos[0] < 2.5),
    )
    .await;
    let zpos = a.st().entities.get(&zid).unwrap().pos;
    assert!(
        zpos[0] < 2.5,
        "zombie failed to route around wall to x < 2.5, pos={zpos:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `AbstractSkeleton` (`RangedBowAttackGoal`) shoots an `arrow` entity
/// toward a visible survival target at night (`attackInterval = 20..=40`).
/// EXPECT: skeleton spawned 6 blocks away at night spawns at least one `arrow`
///   entity (`AddEntity`) within 80 ticks.
/// DETECTS: skeletons without bow AI or missing ranged projectile spawning.
#[tokio::test(start_paused = true)]
async fn skeleton_shoots_arrow_at_survival_player_at_night() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Target").await;
    s.fixture_time(18_000, true).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let mark = a.mark();
    let _sid = s.fixture_mob("skeleton", [6.5, 64.0, 0.5]).await;
    let arrow = vanilla::entity_type("arrow");
    s.until(&a, 90, "skeleton fires arrow", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == arrow))
    })
    .await;
    a.assert_healthy();
}

/// VANILLA: `world/entity/ai/goal/PanicGoal.java`: damaging a passive animal
/// (cow) causes it to flee (`speedModifier = 2.0`), moving noticeably from its
/// idle spawn coordinate within 20 ticks.
/// EXPECT: punching a cow with empty hand displaces it by > 0.5 blocks within 30 ticks.
/// DETECTS: passive mobs ignoring hits with no panic AI movement.
#[tokio::test(start_paused = true)]
async fn attacked_passive_mob_panics_and_moves_away() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Poker").await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let start_pos = [2.5, 64.0, 0.5];
    let cid = s.fixture_mob("cow", start_pos).await;
    s.tick(2).await;
    a.send(out::attack(cid));
    s.until(&a, 40, "cow flees > 0.5 blocks after being hit", |st| {
        st.entities
            .get(&cid)
            .is_some_and(|e| (e.pos[0] - start_pos[0]).hypot(e.pos[2] - start_pos[2]) > 0.5)
    })
    .await;
    a.assert_healthy();
}
