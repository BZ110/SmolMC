//! Villager trade flow: payment → result → XP orb → villagerXp
//! accumulation → level-up (offers refresh packet + REGENERATION + bigger
//! orb + event 14), and the player-hurt entity event 13 (Awaiting
//! validation).
//!
//! Already covered elsewhere and not repeated: orb pickup mechanics
//! (`edge_drops_orbs.rs`); the unpaid-click negative on the identical
//! MerchantMenu (`edge_npc_trader_trade.rs::trader_result_click_without_payment_does_nothing`
//! — same `AbstractContainerMenu.doClick`/`MerchantResultSlot.mayPickup`
//! gate); villager→witch thunderHit conversion (`edge_conv_scenarios.rs`
//! S2); villager zombie conversion and the no-offers interact
//! (`vehicles_villagers.rs`).
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - Trade execution: `ServerboundSelectTradePacket` →
//!   `ServerGamePacketListenerImpl.handleSelectTrade:1091-1099` →
//!   `MerchantMenu.tryMoveItems` (`MerchantMenu.java:198-228`: returns old
//!   payments to inventory, then `moveFromInventoryToPaymentSlot` fills
//!   slot 0 from slots 3-38) → result click → `MerchantResultSlot.onTake`
//!   (`:64-84`) → `MerchantOffer.take` (`:184-194`, shrink by cost) →
//!   `AbstractVillager.notifyTrade` (`:134-142`: increaseUses +
//!   `rewardTradeXp` + TRADE trigger).
//! - XP reward: `Villager.rewardTradeXp` (`:582-604`): `popXp = 3 +
//!   random.nextInt(4)` ∈ [3,6]; `villagerXp += offer.getXp()`;
//!   `shouldIncreaseLevel()` (`:737-741`: `canLevelUp(level) && villagerXp
//!   >= getMaxXpPerLevel(level)`) → on the crossing trade:
//!   `increaseMerchantCareer` (`:743-746`: level+1 + `updateTrades`) +
//!   `MobEffects.REGENERATION` 200t amp 0 (`:594`) + `popXp += 5` → [8,11];
//!   every villager offer has `rewardExp = true` (`VillagerTrade.java:133`
//!   → 8-arg `MerchantOffer` ctor `MerchantOffer.java:73-75` passes true;
//!   no pool file sets `reward_exp`), so one `ExperienceOrb` per trade.
//! - Level thresholds: `VillagerData.NEXT_LEVEL_XP_THRESHOLDS =
//!   {0, 10, 70, 150, 250}` (`VillagerData.java:20`); level 1 → level 2
//!   needs `villagerXp >= 10` (`getMaxXpPerLevel(1)` = `:67-69` →
//!   `NEXT_LEVEL_XP_THRESHOLDS[1]` = 10; `canLevelUp` `:71-73`).
//! - Offers refresh on level-up: `updateTrades` (`Villager.java:862-880`)
//!   adds the level-2 trade set (amount 2,
//!   `unz/data/minecraft/trade_set/librarian/level_2.json`) to the EXISTING
//!   offers — the no-duplicate draw dedupes within the drawn set only
//!   (`AbstractVillager.java:277-291`), not against existing offers — then
//!   re-sends to the trading player (`:461`) with the NEW level and the
//!   accumulated xp.
//! - Event 14: `customServerAiStep` (`Villager.java:221-224`) broadcasts
//!   HAPPY_VILLAGER on the first villager tick after `lastTradedPlayer` is
//!   set (`rewardTradeXp` `:586`).
//! - Event 13: `setLastHurtByMob` (`Villager.java:607-621`) broadcasts
//!   ANGRY_VILLAGER when the attacker is a player and the villager is
//!   alive; reached from `handleAttack` (`ServerGamePacketListenerImpl.
//!   java:2080+`: range check 3.0 → `player.attack`).
//!
//! WHY: the level-1 → level-2 threshold is exactly 10
//! (`VillagerData.NEXT_LEVEL_XP_THRESHOLDS[1]`) and the librarian L1 pool
//! trades carry xp 1 (`emerald_bookshelf`, default `VillagerTrade.java:45-46`)
//! or 2 (`paper_emerald`, `"xp": 2`); the summon carries `Xp:1` so the
//! crossing trade count is 9 or 5 and the refreshed packet's villagerXp is
//! 10 or 11 (accumulated = 1 + trades * xp_per). `Xp:1` is REQUIRED, not
//! cosmetic: `ResetProfession` (`ai/behavior/ResetProfession.java:15-30`,
//! CORE package) fires a job-site-less villager with `getVillagerXp() == 0
//! && level() <= 1` → `setVillagerData(NONE)` nulls `offers`
//! (`Villager.java:556-564`) → NONE has no trade set → regenerated offers
//! are EMPTY → `mobInteract` noOffers branch and `tryMoveItems` size gate
//! (`MerchantMenu.java:199`) no-op. Root-caused via stock diagnostics
//! 2026-12-15/16 (ENT-VTG-02): re-interact after the reset hit
//! `entity.villager.no`, while the /data probe proved the payment was
//! server-side. The orb value ranges are the bounded formulas above.
//! DETECTS: missing/extra orb, out-of-range orb value, xp not accumulated,
//! missing level-up refresh (level/offers/xp fields), missing REGENERATION,
//! payment not consumed, result not delivered, missing entity events 13/14,
//! a trade that pays without the level-up side effects.
//! LIMITS: which of the 3 librarian L1 trades is drawn is RNG
//! (`AbstractVillager.java:277-291`); the scenario trades the first
//! buy_b-free offer and gives its exact decoded cost, so the flow itself is
//! deterministic. The villager's own AI can move it within the 4-block
//! `stillValid` range (`AbstractVillager.java:305-308`); a departure would
//! fail the scenario loudly. `ResetProfession` itself (profession reset of
//! job-site-less level-1 xp-0 villagers) is NOT asserted here — it is an
//! AI/behavior contract recorded in the area doc. SmolMC cannot summon a
//! villager (MISSING mask at the `commands.summon.success` precondition);
//! stock carries the contract.

use super::edge_npc_villager_trade_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::vanilla;

/// VANILLA: see module doc — full trade chain, xp accumulation, level-up at
/// the level-1 threshold with offers refresh + REGENERATION + [8,11] orb +
/// event 14.
/// PATH: summon librarian L1 with Xp:1 → interact → decode offers → pick
/// first buy_b-free offer → per trade: give exact cost → SELECT_TRADE →
/// click slot 2 → orb; the crossing trade also produces the refreshed offers
/// packet.
/// EXPECT: per trade one orb ([3,6], [8,11] on the crossing trade), payment
/// slot exact, result slot exact; after the crossing trade: one new offers
/// packet (level 2, 4 offers, xp == accumulated), the REGENERATION effect
/// visible via the index-10 effect particle sync (color 13458603; duration/
/// amplifier unobservable on mobs — wire truth), event 14 for the villager,
/// villager alive.
/// WHY: `ResetProfession` (`ai/behavior/ResetProfession.java:15-30`, CORE
/// package `VillagerGoalPackages.java:40-42`) FIRES a job-site-less villager
/// whose `getVillagerXp() == 0 && level() <= 1`: `setVillagerData(NONE)` →
/// `offers = null` (`Villager.java:556-564`) → regenerated offers are empty
/// (NONE has no trade set) → `mobInteract` noOffers branch and
/// `tryMoveItems` no-op (`MerchantMenu.java:199` size gate). The summon
/// therefore carries `Xp:1` (defeats the `== 0` gate; source-backed) and the
/// arithmetic starts from 1: trades = ceil((10 - 1) / offer.xp),
/// accumulated = 1 + trades * offer.xp ∈ {10, 11} (xp 1/2).
/// DETECTS/LIMITS: module doc.
async fn villager_trade_levels_up_and_refreshes_offers(b: &Backend) {
    let c = op_player(b, "VillagerFlow", SPAWN).await;
    b.freeze().await;
    let (_t, id, _pos) = summon_villager(b, &c, &villager_data_nbt("librarian", 1, 1)).await;

    // Open the screen; precondition packet: 2 offers, level 1, xp 1 (NBT).
    let mark = c.mark();
    c.send(out::interact(id, 0, [0.0, 1.0, 0.0], false));
    let ev = wait(b, &c, mark, 20, "merchant screen + offers", |ev| {
        !merchant_screens(ev).is_empty() && !offer_packets(ev).is_empty()
    })
    .await;
    let pkt = assert_villager_offers_for(&ev, merchant_screens(&ev)[0].1, 2);
    let window = pkt.container_id;
    assert_eq!(pkt.villager_level, 1, "precondition: level 1");
    assert_eq!(
        pkt.villager_xp, 1,
        "precondition: xp 1 (NBT Xp, Villager.java:509; also defeats \
         ResetProfession's `getVillagerXp() == 0` gate)"
    );

    // Trade the first plain-cost offer. The L1 pool holds 3 trades and only
    // emerald_and_book_enchanted_book carries additional_wants (buy_b), and
    // the set draws 2 of 3 without duplicates (AbstractVillager.java:277-291),
    // so at least one buy_b-free offer always exists. Its xp is 1 or 2
    // (paper_emerald xp 2; emerald_bookshelf default 1), both dividing the
    // level-1 threshold 10, and maxUses >= 12 > 10 trades, so the same offer
    // stays valid for the whole run.
    let (idx, offer) = pkt
        .offers
        .iter()
        .enumerate()
        .find(|(_, o)| o.buy_b.is_none() && o.buy_components.is_empty())
        .map(|(i, o)| (i, o.clone()))
        .expect("at least one buy_b-free offer (only 1 of 3 pool trades has buy_b)");
    let cost_item = vanilla::item_name(offer.buy_item).to_string();
    let cost_count = offer.buy_count;
    let xp_per = offer.xp;
    assert!(xp_per >= 1, "offer xp >= 1 (VillagerTrade.java:45-46)");
    // Level-1 threshold is 10 (VillagerData.NEXT_LEVEL_XP_THRESHOLDS[1]);
    // the villager starts at 1 (NBT Xp). The buy_b-free L1 trades carry xp 1
    // (emerald_bookshelf, default VillagerTrade.java:45-46) or 2
    // (paper_emerald "xp": 2); both divide the remaining 9 closely enough
    // that the crossing trade is the first with accumulated >= 10.
    let start_xp = 1i32;
    let trades = (10 - start_xp + xp_per - 1) / xp_per; // ceil(9 / xp_per)
    let accumulated = start_xp + trades * xp_per;
    assert!(
        (10..=11).contains(&accumulated),
        "threshold arithmetic: xp_per {xp_per} from {start_xp} must cross 10 with \
         accumulated <= 11 (one trade over), got {accumulated} over {trades} trades"
    );

    for t in 0..trades {
        let last = t == trades - 1;
        give_items(b, &c, "VillagerFlow", &cost_item, cost_count).await;

        // SELECT_TRADE moves the exact payment to slot 0 and the result to 2.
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
            .rev()
            .find(|(s, _, _)| *s == 0)
            .unwrap_or_else(|| panic!("slot 0 update missing:\n{}", fmt_events(&ev)));
        assert_eq!(
            (slot0.1.as_str(), slot0.2),
            (cost_item.as_str(), cost_count),
            "trade {t}: payment slot 0 must hold the exact cost {cost_item} x{cost_count} \
             (MerchantMenu.java:232-255), got {} x{}",
            slot0.1,
            slot0.2
        );
        let slot2 = updates
            .iter()
            .rev()
            .find(|(s, _, _)| *s == 2)
            .unwrap_or_else(|| panic!("slot 2 update missing:\n{}", fmt_events(&ev)));
        assert_eq!(
            (slot2.1.as_str(), slot2.2),
            (offer.result.name(), offer.result.count),
            "trade {t}: result slot 2 must show {} x{} (MerchantContainer.java:95-133), \
             got {} x{}",
            offer.result.name(),
            offer.result.count,
            slot2.1,
            slot2.2
        );

        // Click the result (PICKUP, primary button, empty cursor).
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
            "trade {t}: exactly one XP orb per trade (Villager.java:582-604, every offer \
             rewardExp=true), got {}:\n{}",
            orbs.len(),
            fmt_events(&ev)
        );
        let value = orb_value(&ev, orbs[0].1).unwrap_or_else(|| {
            panic!(
                "trade {t}: orb #{} sent no DATA_VALUE:\n{}",
                orbs[0].1,
                fmt_events(&ev)
            )
        });
        let (lo, hi) = if last { (8, 11) } else { (3, 6) };
        assert!(
            (lo..=hi).contains(&value),
            "trade {t}: orb value must be {}..={} (3+nextInt(4){}), got {value}",
            lo,
            hi,
            if last { " +5 on level-up" } else { "" }
        );

        if last {
            // Level-up side effects in the same window: the refreshed offers
            // packet (level 2, 2 existing + 2 from level_2, xp == accumulated
            // 10 or 11),
            // REGENERATION 200t amp 0, and event 14 on the next villager tick.
            let ev = wait(b, &c, mark, 5, "level-up offers refresh", |ev| {
                !offer_packets(ev).is_empty()
            })
            .await;
            let refreshed = offer_packets(&ev);
            assert_eq!(
                refreshed.len(),
                1,
                "exactly one refreshed offers packet on level-up, got {}:\n{}",
                refreshed.len(),
                fmt_events(&ev)
            );
            let (_, rp) = &refreshed[0];
            assert_eq!(
                rp.villager_level, 2,
                "level-up must report level 2 (VillagerData.java:20,10; \
                 increaseMerchantCareer Villager.java:743-746), got {}",
                rp.villager_level
            );
            assert_eq!(
                rp.villager_xp, accumulated,
                "refreshed xp must be the accumulated {accumulated} (rewardTradeXp \
                 adds before the threshold check, Villager.java:585-587), got {}",
                rp.villager_xp
            );
            assert_eq!(
                rp.offers.len(),
                4,
                "level_2 adds 2 trades to the 2 existing (no-duplicate draw dedupes \
                 within the set only, AbstractVillager.java:277-291; \
                 trade_set/librarian/level_2.json amount 2), got {}",
                rp.offers.len()
            );
            assert!(
                rp.show_progress && rp.can_restock,
                "flags must stay true on the refresh"
            );

            // 26.3 wire truth (see support::entity_effect_particles): a mob's
            // effects reach tracking clients ONLY via the index-10 effect
            // particle sync; Update/RemoveMobEffect packets are
            // player/passenger-only, so duration/amplifier are unobservable
            // for the villager. REGENERATION is a visible effect whose
            // particle options carry the effect color 13458603 = 0xCD5CAB →
            // ARGB bytes [255, 205, 92, 171] (MobEffects.java:25).
            let regen_particle = vec![255u8, 205, 92, 171];
            let evp = wait(b, &c, mark, 5, "regeneration effect particles", |evp| {
                entity_effect_particles(evp, id)
                    .iter()
                    .any(|(_, ps)| ps.iter().any(|p| p.data == regen_particle))
            })
            .await;
            assert!(
                entity_effect_particles(&evp, id)
                    .iter()
                    .any(|(_, ps)| ps.iter().any(|p| p.data == regen_particle)),
                "level-up must apply REGENERATION (Villager.java:594), visible via the \
                 index-10 effect particle sync with color 13458603:\n{}",
                fmt_events(&evp)
            );

            let ev2 = wait(b, &c, mark, 5, "event 14 after the trade", |ev2| {
                entity_events(ev2, id).iter().any(|(_, e)| *e == 14)
            })
            .await;
            assert!(
                entity_events(&ev2, id).iter().any(|(_, e)| *e == 14),
                "customServerAiStep must broadcast HAPPY_VILLAGER (14) after a trade \
                 (Villager.java:221-224):\n{}",
                fmt_events(&ev2)
            );

            // Payment consumed, result on the cursor, villager alive.
            let post = slot_updates(&ev2, window);
            let slot0_after = post.iter().rev().find(|(s, _, _)| *s == 0);
            assert!(
                slot0_after
                    .map(|(_, n, ct)| *ct == 0 || n.is_empty())
                    .unwrap_or(true),
                "payment slot 0 must be emptied by offer.take (MerchantOffer.java:184-194), \
                 last update {slot0_after:?}:\n{}",
                fmt_events(&ev2)
            );
            let cursor = { c.st().cursor.clone() };
            // Every trade's result PICKUP merges onto the retained cursor
            // stack (AbstractContainerMenu.doClick :518-541: PRIMARY click,
            // non-empty cursor, same item+components → safeInsert/tryRemove
            // merge up to maxStackSize 64), so the final cursor holds
            // result.count * trades of the traded offer's result.
            assert_eq!(
                (cursor.item, cursor.count),
                (offer.result.item, offer.result.count * trades as i32),
                "the cursor must hold the accumulated results {} x{} ({} trades x {}, \
                 AbstractContainerMenu.doClick PICKUP merge), got {} x{}",
                offer.result.item,
                offer.result.count * trades as i32,
                trades,
                offer.result.count,
                cursor.name(),
                cursor.count
            );
            assert_eq!(
                removed_at(&ev2, id),
                None,
                "the villager must survive its own trade:\n{}",
                fmt_events(&ev2)
            );
        }
    }

    c.send(out::container_close(window));
    c.assert_healthy();
}

/// VANILLA: `Villager.setLastHurtByMob` (`Villager.java:607-621`): on a
/// player attack that leaves the villager alive, broadcast entity event 13
/// (ANGRY_VILLAGER) to tracking players; reached via `handleAttack`
/// (`ServerGamePacketListenerImpl.java:2080+`, 3.0-block range check →
/// `player.attack` → hurt with the player as source).
/// PATH: summon villager 2 blocks away → `/attack` (ServerboundAttackPacket)
/// → wait for `Cb::EntityEvent { id, event: 13 }`.
/// EXPECT: event 13 for the villager within 5 ticks; the villager survives
/// (one bare-hand hit < 20 HP); no merchant screen/offers (attack is not an
/// interact). Positive evidence in the same window: the villager was tracked
/// before the attack and event 13 can only be produced by a live villager
/// with a player attacker (`:610-617` gate).
/// WHY: the broadcast is unconditional for a live player-hurt villager; the
/// mark is taken after the summon, so any event 13 in the window is
/// post-attack (no prior damage source exists).
/// DETECTS: missing angry-event broadcast, event sent for the wrong entity,
/// a spurious event 13 without an attack, attack killing a 1-HP villager.
/// LIMITS: the hurt sound/damage animation are not asserted (noise-prone);
/// reputation side effects (`onReputationEvent VILLAGER_HURT`) have no
/// packet observable; SmolMC cannot summon a villager (MISSING mask).
async fn villager_player_attack_emits_event_13(b: &Backend) {
    let c = op_player(b, "VillagerAngry", SPAWN).await;
    b.freeze().await;
    let (_t, id, _pos) = summon_villager(b, &c, &villager_data_nbt("librarian", 1, 0)).await;

    let mark = c.mark();
    c.send(out::attack(id));
    let ev = wait(b, &c, mark, 5, "entity event 13 after the attack", |ev| {
        entity_events(ev, id).iter().any(|(_, e)| *e == 13)
    })
    .await;

    let events = entity_events(&ev, id);
    assert!(
        events.iter().any(|(_, e)| *e == 13),
        "a player attack must broadcast entity event 13 for the villager \
         (Villager.java:607-621), got {events:?}:\n{}",
        fmt_events(&ev)
    );
    assert!(
        merchant_screens(&ev).is_empty() && offer_packets(&ev).is_empty(),
        "an attack must not open a merchant screen:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        removed_at(&ev, id),
        None,
        "one bare-hand hit must not kill a 20-HP villager:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

dual! {
    smol_villager_trade_levels_up / stock_villager_trade_levels_up => villager_trade_levels_up_and_refreshes_offers();
    smol_villager_attack_event_13 / stock_villager_attack_event_13 => villager_player_attack_emits_event_13();
}
