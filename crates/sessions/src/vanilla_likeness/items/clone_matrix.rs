//! Source-derived clone input and stack-limit matrix. Awaiting independent validation.
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// VANILLA: AbstractContainerMenu.doClick CLONE branch ignores buttonNum,
/// requires hasInfiniteMaterials, empty cursor, slotIndex >= 0, hasItem.
/// Slot.safeClone copies item and sets count to item.getMaxStackSize().
/// Player.hasInfiniteMaterials = abilities.instabuild; GameType.updatePlayerAbilities.
/// Items.SNOWBALL.stacksTo(16), Items.BOW.durability(384) sets max stack 1,
/// default COMMON_ITEM_COMPONENTS.MAX_STACK_SIZE = 64 (stone).
/// PATH: ServerGamePacketListenerImpl.handleContainerClick -> clicked -> doClick.
/// EXPECT: exact source slot and unrelated slot preserved; creative cursor
/// receives the item-specific cap for every signed byte button, survival empty.
/// DETECTS: button filtering, wrong cap, depletion, survival duplication.
/// LIMITS: plain stacks, valid non-result slot; custom components not tested here.
async fn scenario(
    b: &Backend,
    name: &str,
    item: &'static str,
    count: i32,
    cap: i32,
    button: i8,
    creative: bool,
) {
    let a = b.join(name).await;
    b.freeze().await;
    let initial = [(36, item, count), (37, "dirt", 3)];
    if creative {
        match b {
            Backend::SmolMc(s) => s.fixture_game_mode(&a, 1).await,
            Backend::Stock(s) => s.gamemode("creative", name).await,
        }
    }
    b.set_hotbar_slots(&a, name, &[(0, item, count), (1, "dirt", 3)])
        .await;
    b.refresh_inventory(&a).await;
    assert_eq!(
        a.st().game_mode,
        Some(if creative { 1 } else { 0 }),
        "PRECONDITION game mode"
    );
    assert_inv(
        &a,
        &initial,
        None,
        "PRECONDITION clone input and empty cursor",
    );
    let m = a.mark();
    let state = a.st().inventory_state;
    let predictions: Vec<_> = (0..46).map(|i| (i, Some(bogus()))).collect();
    a.send(out::container_click(
        0,
        state,
        36,
        button,
        CLONE,
        &predictions,
        Some(bogus()),
    ));
    b.quiet().await;
    b.tick(2).await;
    // Stale local cursor is not evidence of a rejected clone: require the
    // authoritative update produced by deliberately mismatched predictions.
    assert!(
        a.events_since(m).iter().any(|e| matches!(
            e.pkt,
            Cb::CursorItem { .. } | Cb::ContainerContent { window: 0, .. }
        )),
        "PRECONDITION authoritative cursor response to clone"
    );
    assert_inv(
        &a,
        &initial,
        creative.then_some((item, cap)),
        &format!("clone item={item} button={button} creative={creative}"),
    );
    a.assert_healthy();
}
macro_rules! cases {($(($name:ident,$item:literal,$count:literal,$cap:literal,$button:expr,$creative:literal)),* $(,)?)=>{
    $(#[tokio::test(start_paused=true)] async fn $name(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,"CloneProbe",$item,$count,$cap,$button,$creative).await;})*
};}
cases! {
    (stone_creative_min,"stone",5,64,i8::MIN,true),
    (stone_creative_negative,"stone",5,64,-1,true),
    (stone_creative_zero,"stone",5,64,0,true),
    (stone_creative_one,"stone",5,64,1,true),
    (stone_creative_max,"stone",5,64,i8::MAX,true),
    (stone_survival_min,"stone",5,64,i8::MIN,false),
    (stone_survival_negative,"stone",5,64,-1,false),
    (stone_survival_zero,"stone",5,64,0,false),
    (stone_survival_one,"stone",5,64,1,false),
    (stone_survival_max,"stone",5,64,i8::MAX,false),
    (snowball_creative_min,"snowball",3,16,i8::MIN,true),
    (snowball_creative_negative,"snowball",3,16,-1,true),
    (snowball_creative_zero,"snowball",3,16,0,true),
    (snowball_creative_one,"snowball",3,16,1,true),
    (snowball_creative_max,"snowball",3,16,i8::MAX,true),
    (snowball_survival_min,"snowball",3,16,i8::MIN,false),
    (snowball_survival_negative,"snowball",3,16,-1,false),
    (snowball_survival_zero,"snowball",3,16,0,false),
    (snowball_survival_one,"snowball",3,16,1,false),
    (snowball_survival_max,"snowball",3,16,i8::MAX,false),
    (bow_creative_min,"bow",1,1,i8::MIN,true),
    (bow_creative_negative,"bow",1,1,-1,true),
    (bow_creative_zero,"bow",1,1,0,true),
    (bow_creative_one,"bow",1,1,1,true),
    (bow_creative_max,"bow",1,1,i8::MAX,true),
    (bow_survival_min,"bow",1,1,i8::MIN,false),
    (bow_survival_negative,"bow",1,1,-1,false),
    (bow_survival_zero,"bow",1,1,0,false),
    (bow_survival_one,"bow",1,1,1,false),
    (bow_survival_max,"bow",1,1,i8::MAX,false),
}
macro_rules! stock {($(($name:ident,$item:literal,$count:literal,$cap:literal,$button:expr,$creative:literal)),* $(,)?)=>{
    $(#[tokio::test] #[ignore="needs live stock 26.3"] async fn $name(){let b=Backend::stock("smolmc-flat").await;scenario(&b,"CloneProbe",$item,$count,$cap,$button,$creative).await;})*
};}
stock! {
    (stock_stone_creative_min,"stone",5,64,i8::MIN,true),
    (stock_snowball_creative_zero,"snowball",3,16,0,true),
    (stock_bow_creative_max,"bow",1,1,i8::MAX,true),
    (stock_snowball_survival_negative,"snowball",3,16,-1,false),
}
