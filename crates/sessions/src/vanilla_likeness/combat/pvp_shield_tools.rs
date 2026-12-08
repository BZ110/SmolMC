//! Shield wear around threshold 3 and cooldown across every registered tool tier.
//! Awaiting independent validation. Separate cost and cooldown assertions avoid masking.
use super::pvp_layers::{expect_slot, hit, prepare};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

async fn blocked(b: &Backend, item: &str, hand: usize) -> (Client, Client, Vec<Event>, Vec<Event>) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(36, item, 1)], &[(hand, "shield", 1)]).await;
    let h = if hand == 45 { 1 } else { 0 };
    d.send_all(vec![
        out::use_item(h, 1, YAW_NEG_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(8).await;
    assert!(
        matches!(a.st().entities.get(&d.entity()).and_then(|e|e.meta.get(&8)),Some(MetaValue::Byte(v)) if v&3==if hand==45{3}else{1}),
        "PRECONDITION shield is active in requested hand"
    );
    let (ae, de) = hit(b, &a, &d).await;
    assert_health(&d, 20.0, "frontal shield blocks fully");
    assert!(
        has_sound(&ae, "item.shield.block"),
        "positive shield block feedback"
    );
    assert!(
        damage_events(&de, d.entity()).is_empty(),
        "no damage event on full block"
    );
    (a, d, ae, de)
}
/// VANILLA: ToolMaterial, Items, Player.attack, LivingEntity.applyItemBlocking,
/// Items.SHIELD ItemDamageFunction(3,1,1).apply -> floor(1+raw) if raw>=3.
/// Covers subthreshold 1/2/2.5, exact threshold 3, fractional above 3, and
/// all higher raw weapon values. No armor/effects, fresh fully raised shield.
async fn wear(b: &Backend, item: &str, hand: usize, raw: f32) {
    let (_a, d, _, _) = blocked(b, item, hand).await;
    b.refresh_inventory(&d).await;
    expect_slot(
        &d,
        hand,
        "shield",
        if raw < 3.0 {
            0
        } else {
            (1.0 + raw).floor() as i32
        },
        "blocked damage shield wear threshold/floor",
    );
}
/// VANILLA: Item.Properties.axe -> ToolMaterial.applyToolProperties(...,5),
/// all other listed tools/swords disable 0. Player.blockUsingItem ->
/// BlocksAttacks.disable -> ServerItemCooldowns sends 100, stops use, sound.
/// This separate scenario does not depend on the shield wear contract.
async fn cooldown(b: &Backend, item: &str, hand: usize, axe: bool) {
    let (a, d, ae, de) = blocked(b, item, hand).await;
    let cds: Vec<_> = de
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::Cooldown { group, ticks } => Some((group.as_str(), *ticks)),
            _ => None,
        })
        .collect();
    assert_eq!(
        cds,
        if axe {
            vec![("minecraft:shield", 100)]
        } else {
            vec![]
        },
        "defender shield cooldown group and ticks"
    );
    assert!(
        !ae.iter().any(|e| matches!(e.pkt, Cb::Cooldown { .. })),
        "attacker does not receive defender cooldown"
    );
    assert_eq!(
        has_sound(&ae, "item.shield.break"),
        axe,
        "axe-only disable sound"
    );
    let flags = a
        .st()
        .entities
        .get(&d.entity())
        .and_then(|e| e.meta.get(&8))
        .cloned();
    assert!(
        matches!(flags,Some(MetaValue::Byte(v)) if (v&1==0)==axe),
        "shield use cleared only on disable: {flags:?}"
    );
}
macro_rules! rows{($(($id:ident,$item:literal,$hand:expr,$raw:expr,$axe:expr)),*$(,)?)=>{$(
mod $id{use super::*;
#[tokio::test(start_paused=true)]async fn durability(){let b=Backend::smolmc(Spec::survival()).await;wear(&b,$item,$hand,$raw).await;}
#[tokio::test(start_paused=true)]async fn disable(){let b=Backend::smolmc(Spec::survival()).await;cooldown(&b,$item,$hand,$axe).await;}
}
)*};}
include!("pvp_shield_tools_rows.rs");
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_below() {
    let b = Backend::stock("smolmc-flat").await;
    wear(&b, "wooden_shovel", 36, 2.5).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_at() {
    let b = Backend::stock("smolmc-flat").await;
    wear(&b, "copper_pickaxe", 45, 3.0).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_fraction() {
    let b = Backend::stock("smolmc-flat").await;
    wear(&b, "iron_shovel", 45, 4.5).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_axe_disable() {
    let b = Backend::stock("smolmc-flat").await;
    cooldown(&b, "diamond_axe", 36, true).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_pickaxe_no_disable() {
    let b = Backend::stock("smolmc-flat").await;
    cooldown(&b, "iron_pickaxe", 45, false).await;
}

/// VANILLA: ItemCooldowns.addCooldown/tick; ServerItemCooldowns.onCooldownEnded;
/// ServerPlayerGameMode.useItem rejects an item on cooldown before Item.use.
/// Re-raising the disabled shield is rejected while the cooldown exists, then
/// re-enabled only after a fresh zero-tick packet; the same axe can disable again.
/// Stock player ticks are not frozen by /tick freeze; use packet order and bounded
/// waits instead of treating world steps as the exact player cooldown clock.
async fn lifecycle(b: &Backend, item: &str, hand: usize) {
    let (a, d, _, de) = blocked(b, item, hand).await;
    let packet = |e: &Event, want| matches!(&e.pkt,Cb::Cooldown{group,ticks} if group=="minecraft:shield"&&*ticks==want);
    assert_eq!(
        de.iter().filter(|e| packet(e, 100)).count(),
        1,
        "PRECONDITION shield was disabled for 100 ticks"
    );
    let flags = || {
        a.st()
            .entities
            .get(&d.entity())
            .and_then(|e| e.meta.get(&8))
            .cloned()
    };
    assert!(
        matches!(flags(),Some(MetaValue::Byte(v)) if v&1==0),
        "PRECONDITION shield use stopped"
    );
    let dm = d.mark();
    let am = a.mark();
    let h = if hand == 45 { 1 } else { 0 };
    d.send_all(vec![
        out::use_item(h, 2, YAW_NEG_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(8).await;
    assert!(
        !d.events_since(dm).iter().any(|e| packet(e, 0)),
        "PRECONDITION cooldown has not expired during rejected-use window"
    );
    assert!(
        matches!(flags(),Some(MetaValue::Byte(v)) if v&1==0),
        "shield use rejected during active cooldown"
    );
    assert!(!a.events_since(am).iter().any(|e|matches!(&e.pkt,Cb::EntityData{id,values} if *id==d.entity() && values.iter().any(|(index,v)|*index==8&&matches!(v,MetaValue::Byte(x) if x&1!=0)))),"no transient raised-shield observer update during cooldown");
    b.tick_bulk(105).await;
    assert_eq!(
        d.events_since(dm).iter().filter(|e| packet(e, 0)).count(),
        1,
        "one expiration packet for defender"
    );
    assert!(
        !a.events_since(am).iter().any(|e| packet(e, 0)),
        "no defender expiration packet sent to attacker"
    );
    d.send_all(vec![
        out::use_item(h, 3, YAW_NEG_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(8).await;
    assert!(
        matches!(flags(),Some(MetaValue::Byte(v)) if v&3==if hand==45{3}else{1}),
        "shield can be raised again after expiry"
    );
    let (ae, de) = hit(b, &a, &d).await;
    assert_health(&d, 20.0, "re-raised shield blocks second axe hit");
    assert!(
        has_sound(&ae, "item.shield.block"),
        "second positive block feedback"
    );
    assert_eq!(
        de.iter().filter(|e| packet(e, 100)).count(),
        1,
        "new cooldown starts on second axe hit"
    );
}
macro_rules! life{($(($id:ident,$item:literal,$slot:expr)),*$(,)?)=>{$(
#[tokio::test(start_paused=true)]async fn $id(){let b=Backend::smolmc(Spec::survival()).await;lifecycle(&b,$item,$slot).await;}
)*};}
life! {(life_wood_main,"wooden_axe",36),(life_wood_off,"wooden_axe",45),(life_stone_main,"stone_axe",36),(life_stone_off,"stone_axe",45),(life_copper_main,"copper_axe",36),(life_copper_off,"copper_axe",45),(life_iron_main,"iron_axe",36),(life_iron_off,"iron_axe",45),(life_gold_main,"golden_axe",36),(life_gold_off,"golden_axe",45),(life_diamond_main,"diamond_axe",36),(life_diamond_off,"diamond_axe",45),(life_netherite_main,"netherite_axe",36),(life_netherite_off,"netherite_axe",45)}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_life_diamond_off() {
    let b = Backend::stock("smolmc-flat").await;
    lifecycle(&b, "diamond_axe", 45).await;
}
