use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// VANILLA: `world/entity/monster/Monster.java` sets `xpReward = 5`;
/// `Mob.getBaseExperienceReward` drops an `ExperienceOrb` worth 5 XP on death.
/// `Player.getXpNeededForNextLevel` at level 0 is `7 + 0 * 2 = 7` (`Player.java:1541`),
/// so 5 XP yields `level = 0, total = 5, progress = 5.0 / 7.0`.
/// EXPECT: killing a zombie spawns `experience_orb`, and walking onto it sets
///   `Cb::Experience { level: 0, total: 5, progress: 5.0 / 7.0 }`.
/// DETECTS: missing XP orbs on mob death, wrong monster XP reward, or wrong level-0 formula.
#[tokio::test(start_paused = true)]
async fn killing_zombie_spawns_experience_orb_worth_five_xp() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Farmer").await;
    s.fixture_time(18_000, true).await;
    s.fixture_inventory(&a, &[(36, "diamond_sword", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let mark = a.mark();
    let zid = s.fixture_mob("zombie", [2.5, 64.0, 0.5]).await;
    for _ in 0..5 {
        if !a.st().entities.contains_key(&zid) {
            break;
        }
        a.send(out::attack(zid));
        s.tick(13).await;
    }
    let orb_kind = vanilla::entity_type("experience_orb");
    s.until(&a, 25, "experience_orb spawned by killed zombie", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == orb_kind))
    })
    .await;

    // Walk to the death site to collect the orb.
    a.send_all(vec![
        out::move_pos([2.5, 64.0, 0.5], true),
        out::client_tick_end(),
    ]);
    s.until(&a, 20, "SetExperience after picking up 5 XP orb", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::Experience { total, .. } if total > 0))
    })
    .await;
    let ev = a.events_since(mark);
    let xp = ev
        .iter()
        .rev()
        .find_map(|e| match e.pkt {
            Cb::Experience {
                progress,
                level,
                total,
            } => Some((progress, level, total)),
            _ => None,
        })
        .unwrap();
    assert_eq!(xp.1, 0, "expected level 0 with 5 XP, got {xp:?}");
    assert_eq!(xp.2, 5, "expected total 5 XP from zombie, got {xp:?}");
    assert!(
        (xp.0 - (5.0f32 / 7.0f32)).abs() <= 1e-5,
        "expected progress 5/7, got {}",
        xp.0
    );
    a.assert_healthy();
}

/// VANILLA: `Player.giveExperiencePoints` (`Player.java:1487`):
/// 5 + 5 = 10 XP crosses level 0→1 at threshold `7`, leaving `3` XP toward
/// level 2 (`getXpNeededForNextLevel(1) = 7 + 1*2 = 9`), so `level = 1,
/// total = 10, progress = 3.0 / 9.0`.
/// EXPECT: killing two zombies and collecting both orbs yields `level = 1`,
///   `total = 10`, `progress ≈ 1/3`.
/// DETECTS: incorrect level rollover arithmetic or total XP tracking.
#[tokio::test(start_paused = true)]
async fn killing_two_zombies_crosses_level_one_at_seven_xp() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Leveler").await;
    s.fixture_time(18_000, true).await;
    s.fixture_inventory(&a, &[(36, "diamond_sword", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let mark = a.mark();
    for _ in 0..2 {
        let zid = s.fixture_mob("zombie", [2.5, 64.0, 0.5]).await;
        for _ in 0..5 {
            if !a.st().entities.contains_key(&zid) {
                break;
            }
            a.send(out::attack(zid));
            s.tick(13).await;
        }
        s.tick(25).await;
    }
    a.send_all(vec![
        out::move_pos([2.5, 64.0, 0.5], true),
        out::client_tick_end(),
    ]);
    s.until(&a, 25, "SetExperience reaches total >= 10", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::Experience { total, .. } if total >= 10))
    })
    .await;
    let ev = a.events_since(mark);
    let xp = ev
        .iter()
        .rev()
        .find_map(|e| match e.pkt {
            Cb::Experience {
                progress,
                level,
                total,
            } => Some((progress, level, total)),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        (xp.1, xp.2),
        (1, 10),
        "10 XP must be level 1, total 10; got {xp:?}\n{}",
        fmt_events(&ev)
    );
    assert!(
        (xp.0 - (3.0f32 / 9.0f32)).abs() <= 1e-5,
        "expected progress 3/9 after crossing 7 XP, got {}",
        xp.0
    );
    a.assert_healthy();
}

/// VANILLA: `Animal.getBaseExperienceReward` (`Animal.java:138`) returns
/// `1 + random.nextInt(3)` (`1..=3` XP).
/// EXPECT: killing a cow spawns an `experience_orb`, and collecting it adds `1..=3` total XP.
/// DETECTS: zero XP from passive mobs or fixed monster XP applied to animals.
#[tokio::test(start_paused = true)]
async fn passive_mob_kill_spawns_one_to_three_xp() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Rancher").await;
    s.fixture_inventory(&a, &[(36, "diamond_sword", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let mark = a.mark();
    let cid = s.fixture_mob("cow", [2.5, 64.0, 0.5]).await;
    a.send(out::attack(cid));
    s.tick(13).await;
    a.send(out::attack(cid));
    let orb_kind = vanilla::entity_type("experience_orb");
    s.until(&a, 25, "cow drops experience_orb", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == orb_kind))
    })
    .await;
    a.send_all(vec![
        out::move_pos([2.5, 64.0, 0.5], true),
        out::client_tick_end(),
    ]);
    s.until(&a, 20, "SetExperience after collecting cow orb", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::Experience { total, .. } if total > 0))
    })
    .await;
    let ev = a.events_since(mark);
    let total = ev
        .iter()
        .rev()
        .find_map(|e| match e.pkt {
            Cb::Experience { total, .. } => Some(total),
            _ => None,
        })
        .unwrap();
    assert!(
        (1..=3).contains(&total),
        "cow XP must be in 1..=3, got {total}"
    );
    a.assert_healthy();
}
