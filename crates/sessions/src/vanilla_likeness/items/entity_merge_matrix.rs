//! Stack-cap and deterministic contact boundary for actual Ctrl+Q item entities.
//! Awaiting independent validation.
use crate::vanilla_likeness::{
    harness::{
        Client, Event, Spec,
        backend::Backend,
        packets::{Cb, MetaValue, out},
    },
    vanilla,
};

fn dropped(ev: &[Event]) -> Vec<i32> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("item") => Some(id),
            _ => None,
        })
        .collect()
}
fn stack(c: &Client, id: i32) -> Option<(String, i32, [f64; 3])> {
    let st = c.st();
    let e = st.entities.get(&id)?;
    match e.meta.get(&8)? {
        MetaValue::Stack(s) => Some((s.name().to_string(), s.count, e.pos)),
        _ => None,
    }
}
/// VANILLA: ItemEntity.isMergable/tryToMerge/areMergable/merge; ItemStack
/// getMaxStackSize and isSameItemSameComponents. Two actual drops from the
/// same stationary origin looking straight down constrain horizontal velocity
/// to the 0.02 random spread. After leaving pickup range, either the larger
/// entity survives with the exact total, or BOTH remain and are demonstrably
/// within merge contact range. Equal counts permit either entity (tick order).
/// No fixture spawns, no deterministic RNG seed or invented merge tick.
async fn scenario(b: &Backend, item: &str, first: i32, second: i32, cap: i32) {
    let a = b.join("MergeActor").await;
    let o = b.join("MergeWatch").await;
    b.freeze().await;
    let p = [0.5, 64.0, 0.5];
    b.move_player(&a, "MergeActor", p, Some((0.0, 90.0))).await;
    b.move_player(&o, "MergeWatch", [4.5, 64.0, 0.5], None)
        .await;
    a.send_all(vec![
        out::move_pos_rot(p, 0.0, 90.0, true),
        out::client_tick_end(),
    ]);
    b.tick_bulk(1).await;
    match b {
        Backend::SmolMc(s) => {
            s.fixture_inventory(&a, &[(36, item, first), (37, item, second)])
                .await
        }
        Backend::Stock(s) => {
            s.clear("MergeActor").await;
            for (slot, count) in [(0, first), (1, second)] {
                s.run(
                    &format!(
                        "item replace entity MergeActor hotbar.{slot} with minecraft:{item} {count}"
                    ),
                    "Replaced ",
                )
                .await;
            }
        }
    }
    b.refresh_inventory(&a).await;
    {
        let st = a.st();
        for (slot, count) in [(36, first), (37, second)] {
            assert_eq!(
                (st.inventory[slot].name(), st.inventory[slot].count),
                (item, count),
                "PRECONDITION drop stack in {slot}"
            );
        }
    }
    let am = a.mark();
    let om = o.mark();
    a.send_all(vec![
        out::player_action(out::DROP_ALL_ITEMS, [0; 3], 0, 1),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(1).await;
    let f = dropped(&o.events_since(om));
    assert_eq!(f.len(), 1, "PRECONDITION exactly one first drop");
    let id1 = f[0];
    let s1 = stack(&o, id1).expect("PRECONDITION first drop metadata");
    assert_eq!(
        (s1.0.as_str(), s1.1),
        (item, first),
        "PRECONDITION first drop count"
    );
    a.send_all(vec![
        out::set_carried_item(1),
        out::player_action(out::DROP_ALL_ITEMS, [0; 3], 0, 2),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(1).await;
    let ids = dropped(&o.events_since(om));
    assert_eq!(
        ids.len(),
        2,
        "PRECONDITION exactly two distinct item spawns"
    );
    assert_ne!(ids[0], ids[1]);
    let id2 = ids[1];
    // Authoritative initial metadata even if merge happens before latest state read.
    let spawned = o
        .events_since(om)
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == id2 => {
                values.iter().find_map(|(k, v)| match v {
                    MetaValue::Stack(s) if *k == 8 => Some((s.name().to_string(), s.count)),
                    _ => None,
                })
            }
            _ => None,
        })
        .expect("PRECONDITION second drop initial metadata");
    assert_eq!(
        (spawned.0.as_str(), spawned.1),
        (item, second),
        "PRECONDITION second drop count"
    );
    if b.is_stock() {
        b.move_player(&a, "MergeActor", [0.5, 64.0, -3.5], None)
            .await;
    } else {
        for i in 1..=16 {
            a.move_to([0.5, 64.0, 0.5 - i as f64 * 0.25], true);
            b.tick_bulk(1).await;
        }
    }
    b.refresh_inventory(&a).await;
    assert!(
        a.st().inventory[36].is_empty() && a.st().inventory[37].is_empty(),
        "PRECONDITION both drops removed from inventory"
    );
    b.tick_bulk(80).await;
    let ev = o.events_since(om);
    assert!(
        !ev.iter()
            .any(|e| matches!(e.pkt,Cb::TakeItem{item,..} if ids.contains(&item))),
        "PRECONDITION neither drop picked up"
    );
    let one = stack(&o, id1);
    let two = stack(&o, id2);
    if first + second <= cap {
        let (survivor, count) = match (one, two) {
            (Some(s), None) => (id1, s),
            (None, Some(s)) => (id2, s),
            (x, y) => panic!("compatible nearby drops must merge: {x:?}, {y:?}"),
        };
        assert_eq!(
            (count.0.as_str(), count.1),
            (item, first + second),
            "conserved merged total"
        );
        if first != second {
            assert_eq!(
                survivor,
                if first > second { id1 } else { id2 },
                "larger stack entity survives"
            );
        }
        let removed = if survivor == id1 { id2 } else { id1 };
        assert!(
            ev.iter()
                .any(|e| matches!(&e.pkt,Cb::RemoveEntities{ids} if ids.contains(&removed))),
            "observer receives discarded entity removal"
        );
        assert_eq!(
            stack(&a, survivor).map(|s| (s.0, s.1)),
            Some((item.to_string(), first + second)),
            "actor and observer agree on merged total"
        );
    } else {
        let x = one.expect("over-cap first item retained");
        let y = two.expect("over-cap second item retained");
        assert!(
            (x.2[0] - y.2[0]).abs() < 0.5
                && (x.2[2] - y.2[2]).abs() < 0.5
                && (x.2[1] - y.2[1]).abs() < 0.2,
            "PRECONDITION over-cap items demonstrably in merge range: {:?} {:?}",
            x.2,
            y.2
        );
        assert_eq!(
            (x.0.as_str(), x.1, y.0.as_str(), y.1),
            (item, first, item, second),
            "reject merge without partial transfers"
        );
        assert!(!ev.iter().any(|e|matches!(&e.pkt,Cb::RemoveEntities{ids:gone} if gone.iter().any(|id|ids.contains(id)))),"both item IDs survive");
    }
    assert!(
        !a.events_since(am)
            .iter()
            .any(|e| matches!(e.pkt,Cb::TakeItem{item,..} if ids.contains(&item))),
        "actor observes no pickup"
    );
    a.assert_healthy();
    o.assert_healthy();
}
macro_rules! rows{($(($id:ident,$item:literal,$a:expr,$b:expr,$cap:expr)),*$(,)?)=>{$(
#[tokio::test(start_paused=true)]async fn $id(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$item,$a,$b,$cap).await;}
)*};}
rows! {(stone_equal,"stone",1,1,64),(stone_larger_first,"stone",63,1,64),(stone_larger_second,"stone",1,63,64),(stone_below,"stone",62,1,64),(stone_exact,"stone",32,32,64),(stone_over,"stone",32,33,64),(stone_full,"stone",64,1,64),
(pearl_equal,"ender_pearl",1,1,16),(pearl_larger_first,"ender_pearl",15,1,16),(pearl_larger_second,"ender_pearl",1,15,16),(pearl_below,"ender_pearl",14,1,16),(pearl_exact,"ender_pearl",8,8,16),(pearl_over,"ender_pearl",8,9,16),(pearl_full,"ender_pearl",16,1,16),
(egg_equal,"egg",1,1,16),(egg_larger_first,"egg",15,1,16),(egg_larger_second,"egg",1,15,16),(egg_below,"egg",14,1,16),(egg_exact,"egg",8,8,16),(egg_over,"egg",8,9,16),(egg_full,"egg",16,1,16),(sword_cap_one,"diamond_sword",1,1,1)}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_stone_exact() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, "stone", 63, 1, 64).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_pearl_over() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, "ender_pearl", 8, 9, 16).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_egg_exact() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, "egg", 8, 8, 16).await;
}

#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_larger_second() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, "stone", 1, 63, 64).await;
}
