//! Candidate right-click equippable branches, generated from 26.3 Items.java.
//! Awaiting independent validation; inventory and observer checks are separate.
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
#[derive(Clone, Copy, Debug)]
enum Old {
    Empty,
    Same,
    Other(&'static str),
}
fn slot_name(slot: usize) -> &'static str {
    match slot {
        5 => "armor.head",
        6 => "armor.chest",
        7 => "armor.legs",
        8 => "armor.feet",
        36 => "hotbar.0",
        45 => "weapon.offhand",
        _ => panic!("invalid fixture slot"),
    }
}
async fn setup_exact(b: &Backend, a: &Client, slots: &[Slot3]) {
    match b {
        Backend::SmolMc(s) => s.fixture_inventory(a, slots).await,
        Backend::Stock(s) => {
            s.clear("EquipProbe").await;
            for &(slot, item, n) in slots {
                s.run(
                    &format!(
                        "item replace entity EquipProbe {} with minecraft:{item} {n}",
                        slot_name(slot)
                    ),
                    "Replaced ",
                )
                .await;
            }
            s.step(1).await;
        }
    }
    b.refresh_inventory(a).await;
    assert_inv(a, slots, None, "PRECONDITION exact initial inventory");
}
async fn use_hand(b: &Backend, a: &Client, off: bool, seq: i32) {
    a.send(out::use_item(if off { 1 } else { 0 }, seq, 0.0, 0.0));
    b.quiet().await;
    b.tick(2).await;
    b.refresh_inventory(a).await;
}
/// Item.use dispatches Equippable.swappable, Equippable.swapWithEquipmentSlot
/// rejects identical stacks and disallowed entities, swaps count-one items,
/// retains a creative input only when equipping into an empty slot.
/// ServerPlayerGameMode.useItem applies heldItemTransformedTo. Fixtures use
/// pristine count-one items (no curse, component changes or damage).
async fn equip(
    b: &Backend,
    item: &'static str,
    slot: usize,
    old: Old,
    off: bool,
    creative: bool,
    observe: bool,
) {
    let a = b.join("EquipProbe").await;
    b.freeze().await;
    let o = if observe {
        Some(b.join("EquipWitness").await)
    } else {
        None
    };
    if creative {
        match b {
            Backend::SmolMc(s) => s.fixture_game_mode(&a, 1).await,
            Backend::Stock(s) => s.gamemode("creative", "EquipProbe").await,
        };
        b.tick(1).await;
    }
    assert_eq!(
        a.st().game_mode,
        Some(if creative { 1 } else { 0 }),
        "PRECONDITION mode"
    );
    let hand = if off { 45 } else { 36 };
    let mut init = vec![(hand, item, 1)];
    let existing = match old {
        Old::Empty => None,
        Old::Same => Some(item),
        Old::Other(i) => Some(i),
    };
    if let Some(i) = existing {
        init.push((slot, i, 1));
    }
    setup_exact(b, &a, &init).await;
    if matches!(old, Old::Same) {
        let st = a.st();
        assert_eq!(
            st.inventory[slot], st.inventory[hand],
            "PRECONDITION exact matching components"
        );
    }
    let prior = a.st().inventory.clone();
    if let Some(ref o) = o {
        let id = a.entity();
        b.until(o, 10, "PRECONDITION witness paired", |st| {
            st.entities.contains_key(&id)
        })
        .await;
        b.tick(2).await;
    }
    let mark = o.as_ref().map(Client::mark);
    use_hand(b, &a, off, 1).await;
    if matches!(old, Old::Same) {
        assert_inv(&a, &init, None, "identical equipment does not swap");
        assert_eq!(
            a.st().inventory,
            prior,
            "identical stacks preserve components"
        );
        // Positive control uses same item and hand with the destination empty.
        setup_exact(b, &a, &[(hand, item, 1)]).await;
        use_hand(b, &a, off, 2).await;
        let mut want = vec![(slot, item, 1)];
        if creative {
            want.push((hand, item, 1));
        }
        assert_inv(
            &a,
            &want,
            None,
            "positive control empty slot equips same item",
        );
    } else {
        let mut want = vec![(slot, item, 1)];
        if let Some(i) = existing {
            want.push((hand, i, 1));
        } else if creative {
            want.push((hand, item, 1));
        }
        assert_inv(&a, &want, None, "equipment exchange exact slots and counts");
        let st = a.st();
        assert_eq!(
            st.inventory[slot], prior[hand],
            "equipped item components preserved"
        );
        if existing.is_some() {
            assert_eq!(
                st.inventory[hand], prior[slot],
                "returned item components preserved"
            );
        }
    }
    if let Some(o) = o {
        let id = a.entity();
        let wire_slot = (10 - slot) as u8; // HEAD=5 CHEST=4 LEGS=3 FEET=2 (EquipmentSlot.ordinal)
        let observed: Vec<_> = o
            .events_since(mark.unwrap())
            .iter()
            .flat_map(|e| match &e.pkt {
                Cb::Equipment { id: i, slots } if *i == id => slots
                    .iter()
                    .filter(|(s, _)| *s == wire_slot)
                    .map(|(_, v)| v.clone())
                    .collect::<Vec<_>>(),
                _ => vec![],
            })
            .collect();
        assert_eq!(
            observed,
            vec![a.st().inventory[slot].clone()],
            "observer receives exact changed equipment once"
        );
        o.assert_healthy();
    }
    a.assert_healthy();
}
/// Item.use passes for non-swappable heads, carved pumpkin, and gear whose
/// allowedEntities excludes players. No player equipment/inventory changes.
/// Same-hand humanoid armor positive control prevents false rejection passes.
async fn reject(b: &Backend, item: &'static str, off: bool) {
    let a = b.join("EquipProbe").await;
    b.freeze().await;
    let hand = if off { 45 } else { 36 };
    setup_exact(b, &a, &[(hand, item, 1)]).await;
    let before = a.st().inventory.clone();
    use_hand(b, &a, off, 1).await;
    assert_inv(
        &a,
        &[(hand, item, 1)],
        None,
        "non-swappable or entity-restricted gear stays in hand",
    );
    assert_eq!(
        a.st().inventory,
        before,
        "rejected gear preserves components"
    );
    setup_exact(b, &a, &[(hand, "iron_helmet", 1)]).await;
    use_hand(b, &a, off, 2).await;
    assert_inv(
        &a,
        &[(5, "iron_helmet", 1)],
        None,
        "PRECONDITION same-hand positive equip control",
    );
    a.assert_healthy();
}
macro_rules! rows{($(($name:ident,$item:literal,$slot:literal,$old:expr,$off:literal,$creative:literal)),* $(,)?)=>{$(
#[tokio::test(start_paused=true)] async fn $name(){let b=Backend::smolmc(Spec::survival()).await;equip(&b,$item,$slot,$old,$off,$creative,false).await;}
)*};}
macro_rules! rejected{($(($name:ident,$item:literal,$off:literal)),* $(,)?)=>{$(
#[tokio::test(start_paused=true)] async fn $name(){let b=Backend::smolmc(Spec::survival()).await;reject(&b,$item,$off).await;}
)*};}
include!("equip_use_matrix_rows.rs");
macro_rules! witnesses{($(($name:ident,$item:literal,$slot:literal,$old:expr,$off:literal)),* $(,)?)=>{$(
mod $name{use super::*;#[tokio::test(start_paused=true)]async fn smolmc(){let b=Backend::smolmc(Spec::survival()).await;equip(&b,$item,$slot,$old,$off,false,true).await;}
#[tokio::test]#[ignore="needs live stock 26.3"]async fn stock(){let b=Backend::stock("smolmc-flat").await;equip(&b,$item,$slot,$old,$off,false,true).await;}}
)*};}
witnesses!(
    (
        witness_head,
        "diamond_helmet",
        5,
        Old::Other("iron_helmet"),
        false
    ),
    (
        witness_chest,
        "elytra",
        6,
        Old::Other("iron_chestplate"),
        true
    ),
    (witness_legs, "iron_leggings", 7, Old::Empty, false),
    (witness_feet, "diamond_boots", 8, Old::Empty, true)
);
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_creative_empty() {
    let b = Backend::stock("smolmc-flat").await;
    equip(&b, "diamond_boots", 8, Old::Empty, true, true, false).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_creative_swap() {
    let b = Backend::stock("smolmc-flat").await;
    equip(
        &b,
        "diamond_helmet",
        5,
        Old::Other("iron_helmet"),
        false,
        true,
        false,
    )
    .await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_same() {
    let b = Backend::stock("smolmc-flat").await;
    equip(&b, "iron_chestplate", 6, Old::Same, true, false, false).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_pumpkin() {
    let b = Backend::stock("smolmc-flat").await;
    reject(&b, "carved_pumpkin", false).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_horse_armor() {
    let b = Backend::stock("smolmc-flat").await;
    reject(&b, "diamond_horse_armor", true).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_carpet() {
    let b = Backend::stock("smolmc-flat").await;
    reject(&b, "red_carpet", false).await;
}
