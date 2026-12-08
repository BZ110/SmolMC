//! Exact crossbow charge boundaries, with and without Quick Charge.
//! Awaiting independent validation.

use super::pvp_layers::{equip_enchantment, expect_slot, prepare};
use super::pvp_support::{begin_exact, end_exact, living_flags, send_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Component, Stack};

fn charged(stack: &Stack) -> Vec<Stack> {
    let component = vanilla::component_id("charged_projectiles");
    match stack.components.iter().find(|(id, _)| *id == component) {
        Some((_, Component::ChargedProjectiles(items))) => items.clone(),
        Some((_, value)) => panic!("unexpected charged projectiles component {value:?}"),
        // Items.CROSSBOW's prototype carries ChargedProjectiles.EMPTY.
        None => Vec::new(),
    }
}

/// `CrossbowItem.getChargeDuration`: `Mth.floor(duration * 20.0F)`, where
/// `EnchantmentHelper.modifyCrossbowChargingTime` adds the
/// `crossbow_charge_time` value of `enchantment/quick_charge.json`:
/// `linear(base -0.25, per_level_above_first -0.25)`.
fn charge_ticks(level: i32) -> i32 {
    let mut duration = 1.25_f32;
    if level > 0 {
        duration += -0.25_f32 + -0.25_f32 * (level - 1) as f32;
    }
    (duration * 20.0_f32).floor() as i32
}

/// VANILLA: CrossbowItem.use/onUseTick/releaseUsing/getChargeDuration/
/// getPowerForTime/tryLoadProjectiles, LivingEntity.startUsingItem/
/// updatingUsingItem/updateUsingItem/releaseUsingItem, and
/// data/minecraft/enchantment/quick_charge.json.
/// PATH: use the crossbow, let exactly `held` player ticks pass, then
/// release. Stock runs the exact-tick driver in `pvp_support`.
/// EXPECT: charge time is 25, 20, 15 or 10 ticks for Quick Charge 0 to 3.
/// Each tick calls onUseTick with elapsed 0, 1, ... before the remaining
/// count drops. Because the crossbow uses useOnRelease, release calls
/// onUseTick once more with elapsed = `held`. Release after `d` ticks loads
/// the arrow. Release after `d - 1` ticks leaves the crossbow empty and the
/// arrow in the offhand. The start sound is the level's quick-charge sound
/// (`item.crossbow.loading_start` without the enchantment) at volume 0.5.
/// The middle sound exists only without Quick Charge. The end sound plays
/// only on load, at volume 1 and pitch 1/(r*0.5+1)+0.2 for r in [0, 1).
/// WHY: charge_ticks ports the float arithmetic. Pitch bounds follow from r.
/// DETECTS: off-by-one charge boundaries, ignoring Quick Charge, loading on
/// release without the extra use tick, and using the wrong charging sounds.
/// LIMITS: plain arrow, no Multishot, main-hand crossbow, survival.
async fn charge(b: &Backend, level: i32, early: bool) {
    let (a, d) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "crossbow", 1), (OFFHAND, "arrow", 1)],
        &[],
    )
    .await;
    if level > 0 {
        equip_enchantment(b, &a, "quick_charge", level).await;
    }
    let duration = charge_ticks(level);
    let held = if early { duration - 1 } else { duration };
    let mark = d.mark();
    begin_exact(b).await;
    send_exact(
        b,
        &a,
        vec![out::use_item(0, 1, YAW_POS_X, 0.0), out::client_tick_end()],
    )
    .await;
    ticks_exact(b, held as u64).await;
    let using = living_flags(&d, a.entity());
    send_exact(
        b,
        &a,
        vec![
            out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
            out::client_tick_end(),
        ],
    )
    .await;
    ticks_exact(b, 1).await;
    end_exact(b).await;
    b.tick_bulk(2).await;
    assert_eq!(
        using & 3,
        1,
        "PRECONDITION main-hand crossbow still in use before release"
    );
    assert_eq!(living_flags(&d, a.entity()) & 1, 0, "release ends use");

    b.refresh_inventory(&a).await;
    let loaded = !early;
    {
        let state = a.st();
        let projectiles = charged(&state.inventory[HOTBAR0]);
        let expected = if loaded {
            vec![Stack {
                count: 1,
                item: vanilla::item_id("arrow"),
                ..Stack::default()
            }]
        } else {
            vec![]
        };
        assert_eq!(
            projectiles, expected,
            "charged projectiles after release at {held} of {duration} ticks"
        );
        assert_eq!(
            state.inventory[OFFHAND].is_empty(),
            loaded,
            "offhand arrow consumed only by a load: {}",
            state.inventory[OFFHAND].show()
        );
    }
    expect_slot(&a, HOTBAR0, "crossbow", 0, "loading costs no durability");

    let events = d.events_since(mark);
    let heard = sounds(&events);
    let start = if level == 0 {
        "item.crossbow.loading_start".to_owned()
    } else {
        format!("item.crossbow.quick_charge_{level}")
    };
    let starts: Vec<_> = heard.iter().filter(|s| s.name == start).collect();
    assert_eq!(
        starts.len(),
        1,
        "one start sound {start}:\n{}",
        quiet(&events)
    );
    assert_eq!(
        (starts[0].source, starts[0].volume, starts[0].pitch),
        (SRC_PLAYERS, 0.5, 1.0),
        "start sound parameters"
    );
    let mids = heard
        .iter()
        .filter(|s| s.name == "item.crossbow.loading_middle")
        .count();
    assert_eq!(
        mids,
        usize::from(level == 0),
        "middle sound only without Quick Charge:\n{}",
        quiet(&events)
    );
    let ends: Vec<_> = heard
        .iter()
        .filter(|s| s.name == "item.crossbow.loading_end")
        .collect();
    assert_eq!(
        ends.len(),
        usize::from(loaded),
        "end sound only on load:\n{}",
        quiet(&events)
    );
    if let Some(end) = ends.first() {
        assert_eq!(
            (end.source, end.volume),
            (SRC_PLAYERS, 1.0),
            "end sound source and volume"
        );
        assert!(
            (1.0 / 1.5 + 0.2 - 1e-6..1.2).contains(&end.pitch),
            "end sound pitch {}",
            end.pitch
        );
    }
    assert!(
        super::pvp_support::added(&events, "arrow").is_empty(),
        "loading never launches an arrow"
    );
    a.assert_healthy();
    d.assert_healthy();
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $level:literal, $early:literal)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            charge(&Backend::smolmc(Spec::survival()).await, $level, $early).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            charge(&Backend::stock("smolmc-flat").await, $level, $early).await;
        }
    )*};
}

cases! {
    (plain_released_one_tick_early, stock_plain_released_one_tick_early, 0, true),
    (plain_released_at_charge, stock_plain_released_at_charge, 0, false),
    (quick_charge_1_released_one_tick_early, stock_quick_charge_1_released_one_tick_early, 1, true),
    (quick_charge_1_released_at_charge, stock_quick_charge_1_released_at_charge, 1, false),
    (quick_charge_2_released_one_tick_early, stock_quick_charge_2_released_one_tick_early, 2, true),
    (quick_charge_2_released_at_charge, stock_quick_charge_2_released_at_charge, 2, false),
    (quick_charge_3_released_one_tick_early, stock_quick_charge_3_released_one_tick_early, 3, true),
    (quick_charge_3_released_at_charge, stock_quick_charge_3_released_at_charge, 3, false),
}

#[test]
fn charge_duration_ports() {
    assert_eq!([0, 1, 2, 3].map(charge_ticks), [25, 20, 15, 10]);
}
