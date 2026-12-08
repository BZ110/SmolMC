//! Honeycomb use and already-waxed rejection; awaiting independent validation.
use super::util::{P, SOURCE_BLOCKS, STAND, UP, face_center, sound_pos, sounds};
use crate::vanilla_likeness::{
    harness::{
        Event, Spec,
        backend::Backend,
        packets::{Cb, out},
    },
    vanilla,
};

/// VANILLA: HoneycombItem.WAXABLES/getWaxed/useOn, WeatheringCopperCollection,
/// Block.withPropertiesOf, ServerPlayerGameMode.useItemOn (creative restoration),
/// ServerLevel.levelEvent/playSound (actor excluded). Fixture disables random
/// oxidation on stock; stable single-block shapes only. A rejection case first
/// uses on an already-waxed block, then establishes a positive control with the
/// exact same item and un-waxed counterpart. Multi-block doors/chests and
/// interactive trapdoors and statue poses need independent fixtures.
async fn scenario(
    b: &Backend,
    src: &str,
    dst: &str,
    props: &[(&str, &str)],
    creative: bool,
    reject: bool,
) {
    let a = b.join("WaxActor").await;
    let o = b.join("WaxWitness").await;
    b.freeze().await;
    if let Backend::Stock(s) = b {
        let rule = s
            .run(
                "gamerule minecraft:random_tick_speed",
                "is currently set to",
            )
            .await;
        if !rule.ends_with(" 0") {
            s.run("gamerule minecraft:random_tick_speed 0", "is now set to 0")
                .await;
        }
        assert!(
            s.run(
                "gamerule minecraft:random_tick_speed",
                "is currently set to"
            )
            .await
            .ends_with(" 0")
        );
    }
    if creative {
        match b {
            Backend::SmolMc(s) => s.fixture_game_mode(&a, 1).await,
            Backend::Stock(s) => s.gamemode("creative", "WaxActor").await,
        }
    }
    b.move_player(&a, "WaxActor", STAND, None).await;
    b.move_player(&o, "WaxWitness", [0.5, 64.0, 3.5], None)
        .await;
    let slot = if creative { 45 } else { 36 };
    let hand = if creative { 1 } else { 0 };
    match b {
        Backend::SmolMc(s) => s.fixture_inventory(&a, &[(slot, "honeycomb", 2)]).await,
        Backend::Stock(s) => {
            s.clear("WaxActor").await;
            s.run(
                &format!(
                    "item replace entity WaxActor {} with minecraft:honeycomb 2",
                    if creative {
                        "weapon.offhand"
                    } else {
                        "hotbar.0"
                    }
                ),
                "Replaced ",
            )
            .await;
        }
    }
    b.refresh_inventory(&a).await;
    assert_eq!(
        a.st().game_mode,
        Some(if creative { 1 } else { 0 }),
        "PRECONDITION game mode"
    );
    let inventory = |expected| {
        let s = a.st();
        assert_eq!(
            (s.inventory[slot].name(), s.inventory[slot].count),
            ("honeycomb", expected),
            "honeycomb hand/count"
        );
    };
    inventory(2);
    let setup = |name: &str| vanilla::state(name, props);
    let wax_sound = |ev: &[Event]| {
        sounds(ev)
            .into_iter()
            .filter(|s| s.1.strip_prefix("minecraft:").unwrap_or(&s.1) == "item.honeycomb.wax_on")
            .collect::<Vec<_>>()
    };
    let particles = |ev: &[Event]| {
        ev.iter()
            .filter(|e| {
                matches!(
                    e.pkt,
                    Cb::LevelEvent {
                        kind: 3003,
                        pos: P,
                        data: 0,
                        global: false
                    }
                )
            })
            .count()
    };
    for (seq, initial, negative) in if reject {
        vec![(1, dst, true), (2, src, false)]
    } else {
        vec![(1, src, false)]
    } {
        b.set_block(P, initial, props).await;
        b.tick_bulk(2).await;
        for c in [&a, &o] {
            assert_eq!(
                c.st().block(P),
                Some(setup(initial)),
                "PRECONDITION exact {initial} {props:?}"
            );
        }
        let am = a.mark();
        let om = o.mark();
        a.send_all(vec![
            out::use_item_on(hand, P, UP as i32, face_center(UP), false, seq),
            out::client_tick_end(),
        ]);
        b.quiet().await;
        b.tick_bulk(3).await;
        let ae = a.events_since(am);
        let oe = o.events_since(om);
        assert!(
            ae.iter()
                .any(|e| matches!(e.pkt,Cb::BlockChangedAck{sequence} if sequence>=seq)),
            "PRECONDITION acknowledged use"
        );
        for c in [&a, &o] {
            assert_eq!(
                c.st().block(P),
                Some(setup(dst)),
                "wax state {src} -> {dst}, negative={negative}"
            );
        }
        b.refresh_inventory(&a).await;
        inventory(if negative || creative { 2 } else { 1 });
        assert_eq!(
            particles(&oe),
            usize::from(!negative),
            "observer wax particles"
        );
        assert_eq!(particles(&ae), 0, "actor excluded from wax level event");
        let heard = wax_sound(&oe);
        assert_eq!(
            heard.len(),
            usize::from(!negative),
            "observer wax sound: {heard:?}"
        );
        assert!(wax_sound(&ae).is_empty(), "actor excluded from wax sound");
        if !negative {
            assert_eq!(
                (heard[0].2, heard[0].3, heard[0].4, heard[0].5),
                (SOURCE_BLOCKS, sound_pos(P), 1.0, 1.0),
                "wax sound properties"
            );
        }
    }
    a.assert_healthy();
    o.assert_healthy();
}
macro_rules! rows{($(($id:ident,$src:literal,$dst:literal,$props:expr)),*$(,)?)=>{$(
mod $id{use super::*;
#[tokio::test(start_paused=true)]async fn survival(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$src,$dst,$props,false,false).await;}
#[tokio::test(start_paused=true)]async fn creative(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$src,$dst,$props,true,false).await;}
#[tokio::test(start_paused=true)]async fn already_waxed(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$src,$dst,$props,false,true).await;}
}
)*};}
include!("copper_wax_rows.rs");
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_copper() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, "copper_block", "waxed_copper_block", &[], false, false).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_slab() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(
        &b,
        "exposed_cut_copper_slab",
        "waxed_exposed_cut_copper_slab",
        &[("type", "top"), ("waterlogged", "false")],
        true,
        false,
    )
    .await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_reject() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(
        &b,
        "oxidized_copper",
        "waxed_oxidized_copper",
        &[],
        false,
        true,
    )
    .await;
}
