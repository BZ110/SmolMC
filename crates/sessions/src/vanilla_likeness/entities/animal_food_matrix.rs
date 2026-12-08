//! Adult animal food tags, hand routing and in-love rejection.
//! Awaiting independent validation. VANILLA: Animal.mobInteract,
//! Animal.setInLove/canFallInLove, AgeableMob.DATA_BABY_ID, EntityEvent(18),
//! subclass isFood delegates and tags/item/<species>_food.json. Cow uses
//! AbstractCow; sheep, pig, goat, sniffer delegate when not special tools.
//! Turtle requires !hasEgg (fresh adult). Other species have direct delegates.
use crate::vanilla_likeness::{
    harness::{
        Client, Spec,
        backend::Backend,
        packets::{Cb, MetaValue, out},
    },
    items::{Slot3, assert_inv},
    vanilla,
};
fn love(c: &Client, mark: usize, id: i32) -> usize {
    c.events_since(mark)
        .iter()
        .filter(|e| matches!(e.pkt,Cb::EntityEvent{id:i,event:18} if i==id))
        .count()
}
/// EXPECT: stone does nothing; accepted food costs one from the selected
/// hand and emits one event 18 to the actor; repeat while in love costs zero.
/// DETECTS: wrong tag mapping, hand mix-up, duplicate consumption/events,
/// refeeding adults already in love. LIMITS: one freshly summoned adult,
/// no mating, no random AI-dependent outcome, survival, unenchanted items.
async fn scenario(b: &Backend, animal: &str, food: &'static str, offhand: bool) {
    let a = b.join("FeedTester").await;
    b.freeze().await;
    b.move_player(&a, "FeedTester", [0.5, 64.0, 0.5], None)
        .await;
    if offhand {
        b.set_hotbar_slots(&a, "FeedTester", &[(0, food, 3), (1, "stone", 2)])
            .await;
        b.refresh_inventory(&a).await;
        assert_inv(
            &a,
            &[(36, food, 3), (37, "stone", 2)],
            None,
            "PRECONDITION before hand swap",
        );
        a.send(out::player_action(
            out::SWAP_ITEM_WITH_OFFHAND,
            [0, 0, 0],
            0,
            0,
        ));
        b.quiet().await;
        b.tick(1).await;
        a.send(out::set_carried_item(1));
    } else {
        b.set_hotbar_slots(&a, "FeedTester", &[(0, "stone", 2), (1, food, 3)])
            .await;
        a.send(out::set_carried_item(0));
    }
    b.quiet().await;
    b.tick(1).await;
    b.refresh_inventory(&a).await;
    let before: Vec<Slot3> = if offhand {
        vec![(37, "stone", 2), (45, food, 3)]
    } else {
        vec![(36, "stone", 2), (37, food, 3)]
    };
    assert_inv(
        &a,
        &before,
        None,
        "PRECONDITION exact food and nonfood stacks",
    );
    let id = b.summon_mob(&a, animal, [2.5, 64.0, 0.5]).await;
    {
        let st = a.st();
        let e = st
            .entities
            .get(&id)
            .expect("PRECONDITION summoned animal paired");
        assert_eq!(e.kind, vanilla::entity_type(animal));
        assert!(
            !matches!(e.meta.get(&16), Some(MetaValue::Bool(true))),
            "PRECONDITION adult (default metadata false)"
        );
    }
    let bytes = a.st().entities.get(&id).unwrap().uuid;
    let hex = bytes.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let target = format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    );
    if let Backend::Stock(s) = b {
        // Frog.canBeABaby() is false; AgeableMob.addAdditionalSaveData
        // deliberately omits Age for frogs. Do not require a nonexistent tag.
        if animal == "frog" {
            let q = s
                .run(
                    &format!("data get entity {target} Age"),
                    "Found no elements matching Age",
                )
                .await;
            assert!(
                q.ends_with("Found no elements matching Age"),
                "PRECONDITION frog age omitted: {q}"
            );
        } else {
            let q = s
                .run(
                    &format!("data get entity {target} Age"),
                    "has the following entity data:",
                )
                .await;
            assert!(
                q.ends_with(": 0"),
                "PRECONDITION authoritative adult age zero: {q}"
            );
        }
        let q = s
            .run(
                &format!("data get entity {target} InLove"),
                "has the following entity data:",
            )
            .await;
        assert!(q.ends_with(": 0"), "PRECONDITION not in love: {q}");
    }
    let m = a.mark();
    a.send(out::interact(id, 0, [0.0, 0.2, 0.0], false));
    b.quiet().await;
    b.tick(2).await;
    b.refresh_inventory(&a).await;
    assert_inv(&a, &before, None, "nonfood does not consume inventory");
    assert_eq!(love(&a, m, id), 0, "nonfood must not enter love");
    if !offhand {
        a.send(out::set_carried_item(1));
        b.quiet().await;
        b.tick(1).await;
    }
    let hand = if offhand { 1 } else { 0 };
    let m = a.mark();
    let stock_time = if let Backend::Stock(s) = b {
        Some(s.game_time().await)
    } else {
        None
    };
    a.send(out::interact(id, hand, [0.0, 0.2, 0.0], false));
    b.quiet().await;
    if let Backend::Stock(s) = b {
        let q = s
            .run(
                &format!("data get entity {target} InLove"),
                "has the following entity data:",
            )
            .await;
        assert!(
            q.ends_with(": 600"),
            "authoritative immediate love time: {q}"
        );
        assert_eq!(
            s.game_time().await,
            stock_time.unwrap(),
            "interaction during freeze"
        );
    }
    b.tick(2).await;
    b.refresh_inventory(&a).await;
    let mut after = before;
    for slot in &mut after {
        if slot.1 == food {
            slot.2 = 2;
        }
    }
    assert_inv(
        &a,
        &after,
        None,
        "accepted food consumes exactly one from actual hand",
    );
    assert_eq!(
        love(&a, m, id),
        1,
        "accepted food must emit exactly one target love event"
    );
    if let Backend::Stock(s) = b {
        let q = s
            .run(
                &format!("data get entity {target} InLove"),
                "has the following entity data:",
            )
            .await;
        let n = q
            .rsplit_once(": ")
            .and_then(|(_, v)| v.parse::<i32>().ok())
            .expect("authoritative InLove integer");
        assert_eq!(
            s.game_time().await,
            stock_time.unwrap() + 3,
            "two steps plus refresh step"
        );
        assert_eq!(n, 597, "InLove after three stepped entity ticks: {q}");
    }
    let m = a.mark();
    a.send(out::interact(id, hand, [0.0, 0.2, 0.0], false));
    b.quiet().await;
    b.tick(2).await;
    b.refresh_inventory(&a).await;
    assert_inv(
        &a,
        &after,
        None,
        "already-in-love adult must not consume again",
    );
    assert_eq!(
        love(&a, m, id),
        0,
        "already-in-love adult must not emit another love event"
    );
    a.assert_healthy();
}
macro_rules! cases {($($name:ident:$animal:literal,$food:literal,$off:literal;)+)=>{
    $(#[tokio::test(start_paused=true)] async fn $name(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$animal,$food,$off).await;})+
};}
include!("animal_food_matrix_rows.rs");
macro_rules! stock {
    ($name:ident,$animal:literal,$food:literal,$off:literal) => {
        #[tokio::test]
        #[ignore = "needs live stock 26.3"]
        async fn $name() {
            let b = Backend::stock("smolmc-flat").await;
            scenario(&b, $animal, $food, $off).await;
        }
    };
}
stock!(stock_cow_wheat_mainhand, "cow", "wheat", false);
stock!(stock_pig_beetroot_offhand, "pig", "beetroot", true);
stock!(stock_chicken_pitcher_pod, "chicken", "pitcher_pod", false);
stock!(stock_frog_slime_ball_offhand, "frog", "slime_ball", true);
