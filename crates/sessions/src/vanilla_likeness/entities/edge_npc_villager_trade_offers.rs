//! Villager offers-packet contract per profession/level (matrix; Awaiting
//! validation).
//!
//! Already covered elsewhere and not repeated: the no-offers interact itself
//! (`vehicles_villagers.rs::summoned_villager_spawns_cleanly_and_emits_no_sound_without_offers`
//! — profession NONE); the wandering-trader offers contract
//! (`edge_npc_trader_trade.rs`, different class: level 1 hardcoded, xp 0,
//! `showProgressBar` false, `canRestock` false, 9 fixed offers).
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - Summon restores profession/level/xp: `SummonCommand.java:50-62` →
//!   `EntityType.loadEntityRecursive` → `Villager.readAdditionalSaveData`
//!   (`Villager.java:491-517`; `VillagerData.CODEC` `VillagerData.java:21-30`;
//!   `Xp` at `:509`). `finalizeSpawn` (`:770-777`) only overrides the
//!   profession for BREEDING; COMMAND spawns keep the NBT data.
//! - Offers generation: first `getOffers()` (`AbstractVillager.java:112-124`)
//!   → `Villager.updateTrades` (`:862-880`) → `VillagerProfession.getTrades(level)`
//!   (`VillagerProfession.java:99-101`, `Int2ObjectMap` of levels 1-5;
//!   NITWIT/NONE registered without trade sets, `VillagerProfession.java:82,93`)
//!   → `addOffersFromTradeSet` (`AbstractVillager.java:236-254`) draws the
//!   constant `amount` from `unz/data/minecraft/trade_set/<prof>/level_N.json`
//!   without duplicates (`:277-291`): amount 2 for all 65 sets except
//!   `librarian/level_5` (amount 3), whose `#minecraft:librarian/level_5`
//!   tag holds only 2 trades (`unz/data/minecraft/tags/villager_trade/
//!   librarian/level_5.json`), so the effective count is min(3, 2) = 2; the
//!   other tag pools hold >= amount (librarian L1-L4: 3/3/3/4, farmer L3: 2).
//! - Packet fields (`Villager.java:461` send site via
//!   `Merchant.openTradingScreen` `Merchant.java:39-50`):
//!   `villagerLevel = getVillagerData().level()`, `villagerXp = getVillagerXp()`
//!   (NBT `Xp`, default 0), `showProgress = showProgressBar()` TRUE
//!   (`AbstractVillager.java:147-149`), `canRestock` TRUE (`Villager.java:330-333`).
//! - Level clamp: `VillagerData` constructor `level = Math.max(1, level)`
//!   (`VillagerData.java:36-39`). Level 6 has NO trade set
//!   (`Int2ObjectMap.get(6)` → null, `VillagerProfession.java:99-101`) →
//!   empty offers → `mobInteract` noOffers branch (`Villager.java:262,266-268,
//!   272-274`): `setUnhappy` → `entity.villager.no` (`:286-291`,
//!   `SoundEvents.java:1682`) and CONSUME, no merchant screen.
//! - Fresh offer fields: `uses = 0` (`MerchantOffer.java:40`), `demand = 0`
//!   (`:44`), `specialPriceDiff = 0` (`:43`), `maxUses = max(data, 1)` and
//!   `xp = max(data.xp, 0)` with the `xp` default `exactly(1)`
//!   (`VillagerTrade.java:43-46,133`), `priceMultiplier =
//!   max(reputationDiscount, 0)` (`VillagerTrade.java:133`); the pool files
//!   carry ONLY `reputation_discount` 0.05 (239 files) or 0.2 (52 files)
//!   (`unz/data/minecraft/villager_trade/*/*/*.json`, verified by grep), so
//!   the wire value is exactly one of those two floats. The only villager
//!   trade with `additional_wants` in the librarian L1 pool is
//!   `emerald_and_book_enchanted_book` (book, count default 1,
//!   `TradeCost.java:15`), so `buy_b` is absent or (book, 1).
//!
//! WHY: the matrix pins the per-level trade-set amounts (the only
//! profession/level-dependent observable of the packet), the villager-vs-
//! trader differentiators (`show_progress`/`can_restock` true), the NBT
//! xp/level restoration incl. the level clamp, and the two no-trade-set
//! professions (level overflow, nitwit) through their in-scenario positive
//! trigger (`entity.villager.no` proves the noOffers branch ran).
//! DETECTS: wrong trade-set amounts, level/xp not restored from NBT, the
//! clamp missing, progress-bar/restock flags swapped with the trader's,
//! stale offer counters, a price multiplier outside the pool discounts, a
//! trade-set lookup crash on level 6 / nitwit.
//! LIMITS: WHICH trades are drawn from each pool is RNG
//! (`AbstractVillager.java:277-291`) — only structural invariants are
//! asserted; the librarian enchanted-book trade's buy count is the
//! deterministic pool default 1 (`TradeCost.java:15`, asserted `== 1`; the
//! RNG is the result enchantment), entity-event particles
//! are client-side; the player is re-placed 2 blocks from each row's villager
//! because `handleInteract` gates on a 3.0 interaction range
//! (`ServerGamePacketListenerImpl.java:2137`); the xp-0 rows (L1-L4, clamp)
//! are later fired by `ResetProfession` (`ResetProfession.java:15-30`) —
//! deterministic here because the interact is processed before the
//! villager's first entity tick, so the offers packet is captured first;
//! SmolMC cannot summon a villager (MISSING mask at the
//! `commands.summon.success` precondition), stock carries the contract.

use super::edge_npc_villager_trade_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::vanilla;

/// One matrix row: summoned NBT, expected offers packet (or `None` = no
/// trade set → no merchant screen, `entity.villager.no` instead).
struct Row {
    prof: &'static str,
    level: i32,
    xp: i32,
    want_offers: Option<usize>,
    want_level: i32,
    /// Why the row exists (failure context).
    why: &'static str,
}

const ROWS: &[Row] = &[
    Row {
        prof: "librarian",
        level: 1,
        xp: 0,
        want_offers: Some(2),
        want_level: 1,
        why: "trade_set/librarian/level_1.json amount 2",
    },
    Row {
        prof: "librarian",
        level: 2,
        xp: 0,
        want_offers: Some(2),
        want_level: 2,
        why: "level_2 amount 2",
    },
    Row {
        prof: "librarian",
        level: 3,
        xp: 0,
        want_offers: Some(2),
        want_level: 3,
        why: "level_3 amount 2",
    },
    Row {
        prof: "librarian",
        level: 4,
        xp: 0,
        want_offers: Some(2),
        want_level: 4,
        why: "level_4 amount 2",
    },
    Row {
        prof: "librarian",
        level: 5,
        xp: 0,
        want_offers: Some(2),
        want_level: 5,
        why: "librarian/level_5.json amount 3 but the #minecraft:librarian/level_5 tag holds only 2 trades (emerald_red/yellow_candle): the no-duplicate draw over a 2-entry pool yields min(3, 2) = 2",
    },
    Row {
        prof: "farmer",
        level: 3,
        xp: 0,
        want_offers: Some(2),
        want_level: 3,
        why: "cross-profession: farmer/level_3 amount 2",
    },
    Row {
        prof: "librarian",
        level: 0,
        xp: 0,
        want_offers: Some(2),
        want_level: 1,
        why: "VillagerData ctor clamps level to max(1, 0) = 1",
    },
    Row {
        prof: "librarian",
        level: 1,
        xp: 7,
        want_offers: Some(2),
        want_level: 1,
        why: "NBT Xp:7 restored (Villager.java:509)",
    },
    Row {
        prof: "librarian",
        level: 6,
        xp: 0,
        want_offers: None,
        want_level: 0,
        why: "getTrades(6) -> null: no trade set -> no offers -> entity.villager.no",
    },
    Row {
        prof: "nitwit",
        level: 1,
        xp: 0,
        want_offers: None,
        want_level: 0,
        why: "NITWIT registered without trade sets (VillagerProfession.java:93)",
    },
];

/// VANILLA: see module doc (one row per profession/level/NBT edge).
/// PATH: per row: `/summon villager` with `VillagerData`/`Xp` NBT →
/// interact → (offers packet | `entity.villager.no` + no screen).
/// EXPECT: per row the packet's level/xp/flags/offer count and the fresh
/// offer invariants, or the no-screen observable with its positive trigger.
/// WHY/DETECTS/LIMITS: module doc.
async fn villager_offers_matrix_profession_level(b: &Backend) {
    let c = op_player(b, "VillagerOffers", SPAWN).await;
    b.freeze().await;

    for (ri, row) in ROWS.iter().enumerate() {
        let ctx = format!(
            "row {ri} ({}, level {}, NBT xp {}): {}",
            row.prof, row.level, row.xp, row.why
        );
        // Distinct x per row so overlapping villagers never pair ambiguously.
        let pos = [SPAWN[0] + 2.0 + ri as f64 * 3.0, SPAWN[1], SPAWN[2]];
        let id = {
            let kind = vanilla::entity_type("villager");
            let nbt = villager_data_nbt(row.prof, row.level, row.xp);
            let (_tick, id, got_pos, _vel) = summon(b, &c, "villager", pos, &nbt).await;
            assert_eq!(
                got_pos, pos,
                "{ctx}: summoned at {got_pos:?}, expected {pos:?}"
            );
            let st = c.st();
            let view = st
                .entities
                .get(&id)
                .unwrap_or_else(|| panic!("{ctx}: villager #{id} not tracked after summon"));
            assert_eq!(
                view.kind,
                kind,
                "{ctx}: tracked entity #{id} is {}",
                vanilla::entity_type_name(view.kind)
            );
            id
        };
        // Stay within the server-side interaction range: `handleInteract`
        // gates on `isWithinEntityInteractionRange(targetBounds, 3.0)`
        // (`ServerGamePacketListenerImpl.java:2137`), and rows accumulate at
        // increasing x, so move the player to 2 blocks from each row's villager.
        place(b, &c, "VillagerOffers", [pos[0] - 2.0, pos[1], pos[2]]).await;

        let mark = c.mark();
        c.send(out::interact(id, 0, [0.0, 1.0, 0.0], false));

        match row.want_offers {
            Some(want) => {
                let ev = wait(
                    b,
                    &c,
                    mark,
                    20,
                    &format!("{ctx}: merchant screen + offers"),
                    |ev| !merchant_screens(ev).is_empty() && !offer_packets(ev).is_empty(),
                )
                .await;
                let screens = merchant_screens(&ev);
                assert_eq!(
                    screens.len(),
                    1,
                    "{ctx}: one screen expected:\n{}",
                    fmt_events(&ev)
                );
                let pkt = assert_villager_offers_for(&ev, screens[0].1, want);

                assert_eq!(
                    pkt.villager_level, row.want_level,
                    "{ctx}: merchant level must be {} (getVillagerData().level()), got {}",
                    row.want_level, pkt.villager_level
                );
                assert_eq!(
                    pkt.villager_xp, row.xp,
                    "{ctx}: merchant xp must be {} (NBT Xp), got {}",
                    row.xp, pkt.villager_xp
                );
                assert!(
                    pkt.show_progress,
                    "{ctx}: showProgressBar is true for villagers (AbstractVillager.java:147-149)"
                );
                assert!(
                    pkt.can_restock,
                    "{ctx}: canRestock is true for villagers (Villager.java:330-333)"
                );
                for (i, o) in pkt.offers.iter().enumerate() {
                    let octx = format!(
                        "{ctx}: offer {i} ({}, x{} -> {})",
                        vanilla::item_name(o.buy_item),
                        o.buy_count,
                        o.result.name()
                    );
                    assert_eq!(
                        o.uses, 0,
                        "{octx}: fresh uses must be 0 (MerchantOffer.java:40)"
                    );
                    assert_eq!(
                        o.demand, 0,
                        "{octx}: fresh demand must be 0 (MerchantOffer.java:44)"
                    );
                    assert_eq!(
                        o.special_price_diff, 0,
                        "{octx}: fresh specialPriceDiff must be 0 (MerchantOffer.java:43, no reputation yet)"
                    );
                    assert!(
                        !o.out_of_stock,
                        "{octx}: fresh offer must not be out of stock"
                    );
                    assert!(
                        o.max_uses >= 1,
                        "{octx}: maxUses clamped >= 1 (VillagerTrade.java:133)"
                    );
                    assert!(
                        o.xp >= 1,
                        "{octx}: xp default exactly 1, pool values >= 1 (VillagerTrade.java:45-46)"
                    );
                    // Pool reputation_discount is exactly 0.05 or 0.2
                    // (grep over unz/data/minecraft/villager_trade/*/*/*.json);
                    // priceMultiplier = max(discount, 0) (VillagerTrade.java:133).
                    let pm = o.price_multiplier;
                    assert!(
                        (pm - 0.05f32).abs() < 1e-6 || (pm - 0.2f32).abs() < 1e-6,
                        "{octx}: priceMultiplier must be the pool discount 0.05 or 0.2, got {pm}"
                    );
                    match o.buy_b {
                        None => {}
                        Some((item, count)) => {
                            assert_eq!(
                                (vanilla::item_name(item), count),
                                ("book", 1),
                                "{octx}: the only villager additional_wants is the librarian book (count default 1, TradeCost.java:15)"
                            );
                        }
                    }
                    assert!(o.buy_count >= 1, "{octx}: buy count >= 1");
                    assert!(o.result.count >= 1, "{octx}: result count >= 1");
                }
                c.send(out::container_close(pkt.container_id));
            }
            None => {
                // Positive trigger: entity.villager.no proves mobInteract ran
                // the noOffers branch (Villager.java:262-274, setUnhappy :286-291).
                let ev = wait(
                    b,
                    &c,
                    mark,
                    20,
                    &format!("{ctx}: entity.villager.no (no-offers branch)"),
                    |ev| has_sound(ev, "entity.villager.no"),
                )
                .await;
                assert!(
                    merchant_screens(&ev).is_empty(),
                    "{ctx}: a villager without a trade set must NOT open a merchant screen:\n{}",
                    fmt_events(&ev)
                );
                assert!(
                    offer_packets(&ev).is_empty(),
                    "{ctx}: a villager without a trade set must NOT send offers:\n{}",
                    fmt_events(&ev)
                );
                assert_eq!(
                    removed_at(&ev, id),
                    None,
                    "{ctx}: the villager must survive the refused interaction:\n{}",
                    fmt_events(&ev)
                );
            }
        }
    }
    c.assert_healthy();
}

dual! {
    smol_villager_offers_matrix / stock_villager_offers_matrix => villager_offers_matrix_profession_level();
}
