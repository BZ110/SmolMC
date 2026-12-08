//! Awaiting independent validation. Registry-wide stable pot interactions.
use super::util::{P, STAND, UP, use_on};
use crate::vanilla_likeness::{
    harness::{
        Client, Spec,
        backend::Backend,
        packets::{Cb, out},
    },
    items::assert_inv,
    vanilla,
};
#[derive(Clone, Copy, Debug)]
enum Action {
    Insert,
    Remove,
    Occupied,
}
/// VANILLA: world/level/block/FlowerPotBlock.java useItemOn/useWithoutItem;
/// Blocks.java FlowerPotBlock constructor registrations (generated rows).
/// ItemStack.consume skips infinite-material owners; Player.addItem -> Inventory.add.
/// PATH: ServerGamePacketListenerImpl.handleUseItemOn -> ServerPlayerGameMode.useItemOn.
/// EXPECT: insert consumes exactly one plant in survival (zero in creative),
/// removal returns exactly one plant, occupied pot rejects another pottable plant
/// without replacing, consuming or placing adjacent blocks. Occupied negative
/// cases then empty-hand remove as positive control of interaction and reach.
/// DETECTS: incorrect registry mapping, item duplication/loss, wrong occupied gate.
/// LIMITS: supported floor, empty spare inventory, no random-ticking eyeblossoms;
/// not full inventory/drop, statistics, clone-item or support removal coverage.
async fn click(b: &Backend, a: &Client, seq: i32) {
    let mark = a.mark();
    use_on(a, P, UP, [0.5, 0.375, 0.5], seq);
    b.quiet().await;
    b.tick(2).await;
    assert!(
        a.events_since(mark)
            .iter()
            .any(|e| matches!(e.pkt,Cb::BlockChangedAck{sequence} if sequence>=seq)),
        "PRECONDITION acknowledged use sequence {seq}"
    );
    a.assert_healthy();
}
async fn scenario(b: &Backend, plant: &'static str, pot: &str, action: Action, creative: bool) {
    let name = "PotProbe";
    let a = b.join(name).await;
    b.freeze().await;
    if creative {
        match b {
            Backend::SmolMc(s) => s.fixture_game_mode(&a, 1).await,
            Backend::Stock(s) => s.gamemode("creative", name).await,
        }
    }
    b.move_player(&a, name, STAND, None).await;
    let held = match action {
        Action::Remove => None,
        _ => Some((plant, 2)),
    };
    b.set_hotbar0(&a, name, held).await;
    b.refresh_inventory(&a).await;
    assert_eq!(
        a.st().game_mode,
        Some(if creative { 1 } else { 0 }),
        "PRECONDITION mode"
    );
    let initial: Vec<_> = held.into_iter().map(|(it, n)| (36, it, n)).collect();
    assert_inv(&a, &initial, None, "PRECONDITION pot input inventory");
    let start = if matches!(action, Action::Insert) {
        "flower_pot"
    } else {
        pot
    };
    let above = [2, 65, 0];
    b.set_block([2, 63, 0], "stone", &[]).await;
    b.set_block(above, "air", &[]).await;
    b.set_block(P, start, &[]).await;
    b.tick(1).await;
    assert_eq!(
        a.st().block(P),
        Some(vanilla::default_state(start)),
        "PRECONDITION exact pot state {start}"
    );
    assert_eq!(
        a.st().block(above),
        Some(vanilla::default_state("air")),
        "PRECONDITION air above pot"
    );
    click(b, &a, 1).await;
    let expected = match action {
        Action::Insert | Action::Occupied => pot,
        Action::Remove => "flower_pot",
    };
    assert_eq!(
        a.st().block(P),
        Some(vanilla::default_state(expected)),
        "pot {plant} {action:?} exact transition"
    );
    assert_eq!(
        a.st().block(above),
        Some(vanilla::default_state("air")),
        "no adjacent placement"
    );
    b.refresh_inventory(&a).await;
    let n = match action {
        Action::Insert => {
            if creative {
                2
            } else {
                1
            }
        }
        Action::Remove => 1,
        Action::Occupied => 2,
    };
    assert_inv(
        &a,
        &[(36, plant, n)],
        None,
        "pot exact inventory after action",
    );
    if matches!(action, Action::Occupied) {
        // Select empty hotbar 1; no fixtures change the pot or original item.
        a.send(out::set_carried_item(1));
        b.quiet().await;
        b.tick(1).await;
        click(b, &a, 2).await;
        assert_eq!(
            a.st().block(P),
            Some(vanilla::default_state("flower_pot")),
            "positive control empty-hand removal after occupied rejection"
        );
        b.refresh_inventory(&a).await;
        assert_inv(
            &a,
            &[(36, plant, 3)],
            None,
            "positive control returned plant merges original stack",
        );
    }
    a.assert_healthy();
}
macro_rules! cases {($($name:ident:$plant:literal,$pot:literal,$act:ident;)+)=>{
    $(#[tokio::test(start_paused=true)] async fn $name(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$plant,$pot,Action::$act,false).await;})+
};}
include!("potted_matrix_rows.rs");
macro_rules! creative {($($name:ident:$plant:literal,$pot:literal;)+)=>{
    $(#[tokio::test(start_paused=true)] async fn $name(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$plant,$pot,Action::Insert,true).await;})+
};}
creative! {creative_dandelion:"dandelion","potted_dandelion";creative_cactus:"cactus","potted_cactus";creative_azalea:"azalea","potted_azalea_bush";}
macro_rules! stock {
    ($name:ident,$plant:literal,$pot:literal,$act:ident,$creative:literal) => {
        #[tokio::test]
        #[ignore = "needs live stock 26.3"]
        async fn $name() {
            let b = Backend::stock("smolmc-flat").await;
            scenario(&b, $plant, $pot, Action::$act, $creative).await;
        }
    };
}
stock!(
    stock_dandelion_insert,
    "dandelion",
    "potted_dandelion",
    Insert,
    false
);
stock!(
    stock_azalea_remove,
    "azalea",
    "potted_azalea_bush",
    Remove,
    false
);
stock!(
    stock_bamboo_occupied,
    "bamboo",
    "potted_bamboo",
    Occupied,
    false
);
stock!(
    stock_cactus_creative,
    "cactus",
    "potted_cactus",
    Insert,
    true
);
