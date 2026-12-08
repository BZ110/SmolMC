//! Pumpkin interaction branch and orientation matrix, awaiting independent validation.
use super::util::{P, SOURCE_BLOCKS, STAND, face_center, item_drops, sound_pos, sounds};
use crate::vanilla_likeness::{
    combat::slot_damage,
    harness::{
        Spec,
        backend::Backend,
        packets::{Cb, out},
    },
    vanilla,
};
/// VANILLA: PumpkinBlock.useItemOn; CarvedPumpkinBlock.FACING;
/// Direction.fromYRot/from2DDataValue; loot_table/carve/pumpkin.json;
/// ItemStack.hurtAndBreak; Level.playSound(null,...).
/// EXPECT: side clicks set clicked face; vertical clicks set opposite player direction.
/// Four seeds, one block-source sound to actor AND observer, one wear except creative.
/// DETECTS: incorrect orientation/hand, missing loot, sound exclusion, incorrect item cost.
/// LIMITS: no random velocity assertions, no shears enchantments or break boundary.
async fn carve(b: &Backend, yaw: f32, face: u8, hand: i32, creative: bool, expected: &str) {
    let a = b.join("Carver").await;
    let o = b.join("CarveWitness").await;
    b.freeze().await;
    if creative {
        match b {
            Backend::SmolMc(s) => s.fixture_game_mode(&a, 1).await,
            Backend::Stock(s) => s.gamemode("creative", "Carver").await,
        }
    }
    b.move_player(&a, "Carver", STAND, Some((yaw, 0.0))).await;
    b.move_player(&o, "CarveWitness", [0.5, 64.0, 2.5], None)
        .await;
    let slot = if hand == 0 { 36 } else { 45 };
    match b {
        Backend::SmolMc(s) => s.fixture_inventory(&a, &[(slot, "shears", 1)]).await,
        Backend::Stock(s) => {
            s.clear("Carver").await;
            s.run(
                &format!(
                    "item replace entity Carver {} with minecraft:shears",
                    if hand == 0 {
                        "hotbar.0"
                    } else {
                        "weapon.offhand"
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
    assert_eq!(
        a.st().inventory[slot].name(),
        "shears",
        "PRECONDITION shears hand"
    );
    assert_eq!(slot_damage(&a, slot), Some(0), "PRECONDITION fresh shears");
    b.set_block([2, 63, 0], "air", &[]).await;
    b.set_block([2, 65, 0], "air", &[]).await;
    b.set_block(P, "pumpkin", &[]).await;
    b.tick(2).await;
    let start = vanilla::default_state("pumpkin");
    assert_eq!(a.st().block(P), Some(start), "PRECONDITION actor pumpkin");
    assert_eq!(
        o.st().block(P),
        Some(start),
        "PRECONDITION observer pumpkin"
    );
    let am = a.mark();
    let om = o.mark();
    a.send_all(vec![
        out::use_item_on(hand, P, face as i32, face_center(face), false, 1),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(4).await;
    let ae = a.events_since(am);
    let oe = o.events_since(om);
    assert!(
        ae.iter()
            .any(|e| matches!(e.pkt,Cb::BlockChangedAck{sequence} if sequence>=1)),
        "PRECONDITION use acknowledged"
    );
    let state = vanilla::state("carved_pumpkin", &[("facing", expected)]);
    assert_eq!(
        a.st().block(P),
        Some(state),
        "carve face={face},yaw={yaw},hand={hand} facing {expected}"
    );
    assert_eq!(o.st().block(P), Some(state), "observer exact carved state");
    b.refresh_inventory(&a).await;
    assert_eq!(
        slot_damage(&a, slot),
        Some(if creative { 0 } else { 1 }),
        "shears wear"
    );
    for ev in [&ae, &oe] {
        let drops = item_drops(ev);
        assert_eq!(drops.len(), 1, "exact one seed entity: {drops:?}");
        assert_eq!(
            drops[0].3,
            Some(("pumpkin_seeds".to_string(), 4)),
            "exact four seeds"
        );
        // Registry IDs resolve without namespace; inline holders may carry it.
        let s: Vec<_> = sounds(ev)
            .into_iter()
            .filter(|s| s.1.strip_prefix("minecraft:").unwrap_or(&s.1) == "block.pumpkin.carve")
            .collect();
        assert_eq!(s.len(), 1, "one broadcast carve sound: {s:?}");
        assert_eq!(
            (s[0].2, s[0].3, s[0].4, s[0].5),
            (SOURCE_BLOCKS, sound_pos(P), 1.0, 1.0),
            "exact sound"
        );
    }
    a.assert_healthy();
    o.assert_healthy();
}
macro_rules! rows{($(($id:ident,$yaw:expr,$face:expr,$hand:expr,$creative:expr,$expected:literal)),*$(,)?)=>{$(
#[tokio::test(start_paused=true)]async fn $id(){let b=Backend::smolmc(Spec::survival()).await;carve(&b,$yaw,$face,$hand,$creative,$expected).await;}
)*};}
include!("pumpkin_carve_rows.rs");
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_top_main() {
    let b = Backend::stock("smolmc-flat").await;
    carve(&b, 0.0, 1, 0, false, "north").await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_bottom_off() {
    let b = Backend::stock("smolmc-flat").await;
    carve(&b, -90.0, 0, 1, false, "west").await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_creative_east() {
    let b = Backend::stock("smolmc-flat").await;
    carve(&b, 90.0, 5, 1, true, "east").await;
}
