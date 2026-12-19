//! Wandering-trader trading: the merchant-offers packet contract on screen
//! open and one full trade (payment → result → XP orb), plus the
//! no-payment negative (Awaiting validation).
//!
//! Already covered elsewhere and not repeated: experience-orb mechanics
//! themselves (`edge_drops_orbs.rs`), villager empty-offer interact
//! (`vehicles_villagers.rs` — a villager with NO offers; the trader always
//! generates 9).
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/item/trading/Merchant.java:39-50` (`openTradingScreen`):
//!   `openMenu(SimpleMenuProvider(MerchantMenu))` → containerId, then
//!   `sendMerchantOffers(containerId, offers, level, getVillagerXp(),
//!   showProgressBar(), canRestock())`; the trader calls it with level 1
//!   (`WanderingTrader.java:112`), `getVillagerXp()` is 0
//!   (`AbstractVillager.java:87-89`), `showProgressBar()` false
//!   (`WanderingTrader.java:93-95`), `canRestock()` default false
//!   (`Merchant.java:36-38`).
//! - Offer count: `WanderingTrader.java:122-128` adds the three trade sets
//!   BUYING/UNCOMMON/COMMON; `unz/data/minecraft/trade_set/wandering_trader/
//!   {buying,uncommon,common}.json` have constant `amount` 2/2/5 → exactly
//!   9 offers (`TradeSet.java:22-24` `calculateNumberOfTrades` = the
//!   `amount` provider).
//! - Offer fields: `MerchantOffer.java:201-212` wire write; fresh server
//!   offers have `uses = 0` (`:40`), `demand = 0` (`:44`),
//!   `specialPriceDiff = 0` (`:43`), `maxUses = max(data, 1)` and
//!   `xp = max(data.xp, 0)` with the `xp` default `exactly(1)`
//!   (`VillagerTrade.java:43-46,133`), `priceMultiplier =
//!   max(reputationDiscount, 0)` (`VillagerTrade.java:133`; all 100 pool
//!   files carry a non-negative discount), `rewardExp = true`
//!   (`VillagerTrade.java:133` → 6-arg `MerchantOffer` ctor `:65` → `:69` →
//!   `:73` → `:74` passes `true`; no pool file sets `reward_exp`). No pool
//!   file has an additional-wants field → `costB` absent.
//! - Trade execution: `MerchantResultSlot.onTake`
//!   (`world/inventory/MerchantResultSlot.java:64-84`) → `offer.take`
//!   (`MerchantOffer.java:184-194`, shrink) → `merchant.notifyTrade`
//!   (`AbstractVillager.java:134-142`: increaseUses + `rewardTradeXp` +
//!   TRADE trigger) → `WanderingTrader.rewardTradeXp` (`:151-157`):
//!   `shouldRewardExp()` true for every trader offer → one
//!   `ExperienceOrb` of `3 + random.nextInt(4)` ∈ [3, 6] at the trader.
//!   `overrideXp` is a no-op (`AbstractVillager.java:131`).
//! - Payment placement sound: `MerchantContainer.updateSellItem`
//!   (`world/inventory/MerchantContainer.java:95-133`) →
//!   `notifyTradeUpdated(result)` → `AbstractVillager.java:152-158`
//!   (gate `ambientSoundTime > -interval + 20`, interval 80 from
//!   `Mob.java:313-315`, initial `ambientSoundTime = 0` → passes) →
//!   `WanderingTrader.java:181-183` `entity.wandering_trader.yes`.
//! - No-payment negative: `MerchantContainer.updateSellItem:112-114` —
//!   empty slot 0 → result slot EMPTY; `AbstractContainerMenu.doClick`
//!   (`world/inventory/AbstractContainerMenu.java:505-512`) — empty slot +
//!   empty cursor is a no-op.
//!
//! SmolMC masks: `/summon` rejects `wandering_trader`
//! (`crates/sessions/src/replication/mobs.rs:44-99` →
//! `commands.summon.failed`, MISSING); stock carries the contract.

use super::edge_npc_trader_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Event, fmt_events};
use crate::vanilla_likeness::vanilla;

/// `Cb::Sound`/`Cb::SoundEntity` carries `sound == vanilla::sound(name)`.
fn has_sound(ev: &[Event], name: &str) -> bool {
    let id = vanilla::sound(name);
    ev.iter().any(|e| match &e.pkt {
        Cb::Sound { sound, .. } | Cb::SoundEntity { sound, .. } => *sound == id,
        _ => false,
    })
}

/// Container-slot events for `window`: (slot, item name, count).
fn slot_updates(ev: &[Event], window: i32) -> Vec<(i16, String, i32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::ContainerSlot {
                window: w,
                slot,
                item,
                ..
            } if *w == window => Some((*slot, item.name().to_string(), item.count)),
            _ => None,
        })
        .collect()
}

/// VANILLA: `Merchant.java:39-50` + `WanderingTrader.java:93-95,112`,
/// `AbstractVillager.java:87-89`, trade sets 2/2/5
/// (`unz/data/minecraft/trade_set/wandering_trader/*.json`).
/// PATH: summon → interact → `ClientboundOpenScreenPacket` +
/// `ClientboundMerchantOffersPacket` (decoded area-locally,
/// `edge_npc_trader_wire.rs`).
/// EXPECT: one merchant screen; one offers packet with containerId == the
/// screen window, exactly 9 offers, `villager_level == 1`,
/// `villager_xp == 0`, `show_progress == false`, `can_restock == false`;
/// every offer: `uses == 0`, `demand == 0`, `special_price_diff == 0`,
/// `max_uses >= 1`, `xp >= 1`, `price_multiplier >= 0`, `buy_b` absent,
/// `buy_count >= 1`, `result.count >= 1`, not out of stock.
/// WHY: the trader hardcodes level 1 and exposes xp 0 / no progress bar /
/// no restock; 9 = 2+2+5 constant amounts; fresh offers start at uses/demand/
/// special 0; `VillagerTrade.java:133` clamps maxUses ≥ 1 and the xp
/// default is exactly 1; at most one offer can carry a buy component
/// (`water_bottle_emerald` is the only pool trade with a component `wants`,
/// and the buying set draws 2 of 6 distinct trades without duplicates).
/// DETECTS: wrong merchant fields (level/xp/progress/restock), wrong offer
/// count, stale offer counters, missing second-cost handling.
/// LIMITS: WHICH trades are selected from the 6/16/78-entry pools is RNG
/// (`AbstractVillager.java:256-289`) — only the structural invariants above
/// are asserted, never a specific pool entry.
async fn trader_offers_packet_carries_trader_contract(b: &Backend) {
    let c = op_player(b, "TraderOffers", SPAWN).await;
    b.freeze().await;
    let (_t_add, id, _pos) = summon_trader(b, &c, "{}").await;

    let mark = c.mark();
    c.send(out::interact(id, 0, [0.0, 1.0, 0.0], false));
    let ev = wait(b, &c, mark, 20, "merchant screen + offers", |ev| {
        !merchant_screens(ev).is_empty() && !offer_packets(ev).is_empty()
    })
    .await;
    let screens = merchant_screens(&ev);
    assert_eq!(
        screens.len(),
        1,
        "one screen expected:\n{}",
        fmt_events(&ev)
    );
    let pkt = assert_offers_for(&ev, screens[0].1, 9);

    assert_eq!(
        pkt.villager_level, 1,
        "merchant level must be 1 (WanderingTrader.java:112)"
    );
    assert_eq!(
        pkt.villager_xp, 0,
        "trader xp is always 0 (AbstractVillager.java:87-89)"
    );
    assert!(
        !pkt.show_progress,
        "showProgressBar is false (WanderingTrader.java:93-95)"
    );
    assert!(
        !pkt.can_restock,
        "canRestock default false (Merchant.java:36-38)"
    );
    let mut component_offers = 0;
    for (i, o) in pkt.offers.iter().enumerate() {
        let ctx = format!(
            "offer {i} ({}, x{} -> {}):",
            vanilla::item_name(o.buy_item),
            o.buy_count,
            o.result.name()
        );
        assert_eq!(o.uses, 0, "fresh offer uses must be 0 {ctx}");
        assert_eq!(o.demand, 0, "fresh offer demand must be 0 {ctx}");
        assert_eq!(
            o.special_price_diff, 0,
            "fresh offer specialPriceDiff must be 0 {ctx}"
        );
        assert!(
            !o.out_of_stock,
            "fresh offer must not be out of stock {ctx}"
        );
        assert!(
            o.max_uses >= 1,
            "maxUses clamped >= 1 (VillagerTrade.java:133) {ctx}"
        );
        assert!(
            o.xp >= 1,
            "xp default exactly 1 (VillagerTrade.java:45-46) {ctx}"
        );
        assert!(
            o.price_multiplier >= 0.0 && o.price_multiplier <= 1.0,
            "priceMultiplier in [0,1] {ctx}"
        );
        assert!(
            o.buy_b.is_none(),
            "no trader trade has an additional want {ctx}"
        );
        assert!(o.buy_count >= 1, "buy count >= 1 {ctx}");
        assert!(o.result.count >= 1, "result count >= 1 {ctx}");
        if !o.buy_components.is_empty() {
            component_offers += 1;
            assert_eq!(
                o.buy_components,
                vec!["potion_contents".to_string()],
                "the only component-bearing pool trade is water_bottle_emerald \
                 (wants potion_contents water) {ctx}"
            );
        }
    }
    assert!(
        component_offers <= 1,
        "at most the water-bottle trade can appear (buying draws 2 of 6 \
         distinct trades), got {component_offers} component offers"
    );
    c.send(out::container_close(pkt.container_id));
    c.assert_healthy();
}

/// VANILLA: `MerchantResultSlot.onTake` (`world/inventory/MerchantResultSlot.
/// java:64-84`) → `MerchantOffer.take` (`:184-194`) →
/// `AbstractVillager.notifyTrade` (`:134-142`) →
/// `WanderingTrader.rewardTradeXp` (`:151-157`): one ExperienceOrb of
/// `3 + nextInt(4)` ∈ [3,6]; payment slots consumed; result on the cursor;
/// `entity.wandering_trader.yes` on payment placement
/// (`MerchantContainer.updateSellItem` → `AbstractVillager.java:152-158` →
/// `WanderingTrader.java:181-183`; interval 80, `Mob.java:313-315`).
/// PATH: summon → interact → decode offers → pick the first plain-cost
/// offer → `/give` its
/// exact cost → `ServerboundSelectTradePacket(0)` →
/// `MerchantMenu.tryMoveItems` (`world/inventory/MerchantMenu.java:198-230`)
/// fills slot 0 → click slot 2 (PICKUP, button 0) → `onTake` → trade.
/// EXPECT: payment moved to window slot 0 with the exact cost, result shown
/// in slot 2, `entity.wandering_trader.yes` heard; after the result click:
/// exactly one `experience_orb` AddEntity with `DATA_VALUE` in [3,6],
/// window slot 0 emptied, the result on the cursor, trader still alive.
/// WHY: every trader offer has `rewardExp = true` (see module doc), so the
/// orb spawns deterministically in count; its value is the bounded range
/// `3 + nextInt(4)`; `take` shrinks exactly the paid count.
/// DETECTS: missing XP reward, out-of-range orb value, payment not
/// consumed, result not delivered, missing trade sound, a trade that
/// silently fails.
/// LIMITS: which offer is traded is RNG pool selection (the first
/// plain-cost offer of the
/// decoded list, its cost given exactly); the orb pickup is not asserted
/// (`edge_drops_orbs.rs` covers orb mechanics); `overrideXp` is a no-op
/// (`AbstractVillager.java:131`) so no xp change is observable; the cursor
/// item is dropped by the closing container (vanilla
/// `ServerPlayer.doCloseContainer`).
async fn trader_trade_pays_result_and_spawns_xp_orb(b: &Backend) {
    let c = op_player(b, "TraderTrade", SPAWN).await;
    b.freeze().await;
    let (_t_add, id, _pos) = summon_trader(b, &c, "{}").await;

    // Open the screen and decode the offers.
    let mark = c.mark();
    c.send(out::interact(id, 0, [0.0, 1.0, 0.0], false));
    let ev = wait(b, &c, mark, 20, "merchant screen + offers", |ev| {
        !merchant_screens(ev).is_empty() && !offer_packets(ev).is_empty()
    })
    .await;
    let pkt = assert_offers_for(&ev, merchant_screens(&ev)[0].1, 9);
    let window = pkt.container_id;
    // Trade a plain-cost offer: the buying pool's only component trade
    // (water bottle) cannot be given as a bare item, and at most one of the
    // 9 offers can carry it (see the offers-contract test), so a plain
    // offer always exists. Index and object are taken together (the nine
    // trades are distinct: pools are disjoint and duplicates are refused
    // per set, `AbstractVillager.java:246-250`).
    let (idx, offer) = pkt
        .offers
        .iter()
        .enumerate()
        .find(|(_, o)| o.buy_components.is_empty())
        .map(|(i, o)| (i, o.clone()))
        .expect("at least one plain-cost offer exists (water bottle is at most one of nine)");
    let cost_item = vanilla::item_name(offer.buy_item).to_string();
    let cost_count = offer.buy_count;

    // Give the exact payment.
    give_items(b, &c, "TraderTrade", &cost_item, cost_count).await;

    // Select the plain offer → payment moves to slot 0, result to 2.
    let mark = c.mark();
    c.send(select_trade(idx as i32));
    let ev = wait(
        b,
        &c,
        mark,
        20,
        "payment slots filled after SELECT_TRADE",
        |ev| slot_updates(ev, window).iter().any(|(s, _, _)| *s == 2),
    )
    .await;
    let updates = slot_updates(&ev, window);
    let slot0 = updates
        .iter()
        .find(|(s, _, _)| *s == 0)
        .expect("slot 0 update");
    assert_eq!(
        (slot0.1.as_str(), slot0.2),
        (cost_item.as_str(), cost_count),
        "payment slot 0 must hold the exact cost {} x{cost_count}, got {} x{}: \
         vanilla tryMoveItems moves it from the inventory \
         (MerchantMenu.java:232-255)",
        cost_item,
        slot0.1,
        slot0.2
    );
    let slot2 = updates
        .iter()
        .find(|(s, _, _)| *s == 2)
        .expect("slot 2 update");
    assert_eq!(
        (slot2.1.as_str(), slot2.2),
        (offer.result.name(), offer.result.count),
        "result slot 2 must show the offer result {} x{} (MerchantContainer. \
         java:95-133)",
        offer.result.name(),
        offer.result.count
    );
    assert!(
        has_sound(&ev, "entity.wandering_trader.yes"),
        "payment placement must play entity.wandering_trader.yes \
         (AbstractVillager.java:152-158, WanderingTrader.java:181-183):\n{}",
        fmt_events(&ev)
    );

    // Click the result slot (PICKUP, primary button, empty cursor).
    let state = { c.st().window_state };
    let mark = c.mark();
    c.send(out::container_click(
        window,
        state,
        2,
        0,
        out::PICKUP,
        &[],
        None,
    ));
    let ev = wait(b, &c, mark, 10, "xp orb from the trade", |ev| {
        !added(ev, vanilla::entity_type("experience_orb")).is_empty()
    })
    .await;

    let orbs = added(&ev, vanilla::entity_type("experience_orb"));
    assert_eq!(
        orbs.len(),
        1,
        "exactly one XP orb per trade (WanderingTrader.java:151-157), got {}:\n{}",
        orbs.len(),
        fmt_events(&ev)
    );
    let value = orb_value(&ev, orbs[0].1).unwrap_or_else(|| {
        panic!(
            "orb #{} sent no DATA_VALUE:\n{}",
            orbs[0].1,
            fmt_events(&ev)
        )
    });
    assert!(
        (3..=6).contains(&value),
        "orb value must be 3 + nextInt(4) in [3,6] (WanderingTrader.java:153), got {value}"
    );

    // Payment consumed, result on the cursor, trader alive.
    let post = slot_updates(&ev, window);
    let slot0_after = post.iter().rev().find(|(s, _, _)| *s == 0);
    assert!(
        slot0_after
            .map(|(_, n, ct)| *ct == 0 || n.is_empty())
            .unwrap_or(true),
        "payment slot 0 must be emptied by offer.take (MerchantOffer.java:184-194), \
         last update {slot0_after:?}:\n{}",
        fmt_events(&ev)
    );
    let cursor = { c.st().cursor.clone() };
    assert_eq!(
        (cursor.item, cursor.count),
        (offer.result.item, offer.result.count),
        "the result must land on the cursor (AbstractContainerMenu.doClick \
         PICKUP path), got {} x{}",
        cursor.name(),
        cursor.count
    );
    assert_eq!(
        removed_at(&ev, id),
        None,
        "the trader must survive its own trade:\n{}",
        fmt_events(&ev)
    );

    c.send(out::container_close(window));
    c.assert_healthy();
}

/// VANILLA: `MerchantContainer.updateSellItem:112-114` (empty slot 0 →
/// result slot EMPTY) and `AbstractContainerMenu.doClick:505-512` (empty
/// slot + empty cursor → no-op); no `MerchantResultSlot.onTake`, hence no
/// `notifyTrade` and no orb (`AbstractVillager.java:134-142`).
/// PATH: summon → interact → click slot 2 immediately (no payment) → wait.
/// EXPECT: no `experience_orb` AddEntity, no cursor item, trader alive.
/// Positive evidence in the same scenario: the merchant screen opened (menu
/// valid — `handleContainerClick` would log-and-skip otherwise,
/// `server/network/ServerGamePacketListenerImpl.java:2247-2287`), the
/// trader is paired, the click was sent.
/// WHY: without payment `mayPickup`/`doClick` find nothing to take
/// (`MerchantResultSlot.mayPickup:52-62` requires a satisfied offer).
/// DETECTS: a trade that pays out without payment (XP exploit), a spurious
/// orb on an idle screen.
/// LIMITS: menu validity is proven by the OpenScreen + the trader being
/// tracked; the click's state id comes from the client mirror.
async fn trader_result_click_without_payment_does_nothing(b: &Backend) {
    let c = op_player(b, "TraderNoPay", SPAWN).await;
    b.freeze().await;
    let (_t_add, id, _pos) = summon_trader(b, &c, "{}").await;

    let mark = c.mark();
    c.send(out::interact(id, 0, [0.0, 1.0, 0.0], false));
    let ev = wait(b, &c, mark, 20, "merchant screen + offers", |ev| {
        !merchant_screens(ev).is_empty() && !offer_packets(ev).is_empty()
    })
    .await;
    let pkt = assert_offers_for(&ev, merchant_screens(&ev)[0].1, 9);
    let window = pkt.container_id;

    let (state, cursor_before) = {
        let st = c.st();
        (st.window_state, st.cursor.clone())
    };
    assert!(
        cursor_before.count == 0,
        "precondition: cursor must start empty, got {}",
        cursor_before.name()
    );

    let mark = c.mark();
    c.send(out::container_click(
        window,
        state,
        2,
        0,
        out::PICKUP,
        &[],
        None,
    ));
    step(b, 5).await;
    let ev = c.events_since(mark);
    assert!(
        added(&ev, vanilla::entity_type("experience_orb")).is_empty(),
        "an unpaid result click must not spawn an XP orb:\n{}",
        fmt_events(&ev)
    );
    assert!(
        !has_sound(&ev, "entity.wandering_trader.yes"),
        "an unpaid result click must not play the trade sound:\n{}",
        fmt_events(&ev)
    );
    let cursor_after = { c.st().cursor.clone() };
    assert!(
        cursor_after.count == 0,
        "an unpaid result click must leave the cursor empty, got {} x{}",
        cursor_after.name(),
        cursor_after.count
    );
    assert_eq!(
        removed_at(&ev, id),
        None,
        "the trader must survive:\n{}",
        fmt_events(&ev)
    );
    c.send(out::container_close(window));
    c.assert_healthy();
}

dual! {
    smol_trader_offers_contract / stock_trader_offers_contract => trader_offers_packet_carries_trader_contract();
    smol_trader_trade_pays_and_spawns_orb / stock_trader_trade_pays_and_spawns_orb => trader_trade_pays_result_and_spawns_xp_orb();
    smol_trader_unpaid_click_nothing / stock_trader_unpaid_click_nothing => trader_result_click_without_payment_does_nothing();
}
