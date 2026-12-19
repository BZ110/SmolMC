//! Shared support for the `entities::edge_npc_trader_*` slice: the
//! wandering-trader lifecycle (Awaiting validation).
//!
//! Every expectation lives in the scenario modules and comes from
//! `unz/net/minecraft/**` (cited there). This module only re-exports the
//! `edge_drops_support` drivers (dual!, cmd, summon, op_player, place,
//! step, wait, added, removed_at, orb_value) and adds the trader-specific
//! wire readers and setup helpers below.
//!
//! # Command setup
//! Identical to `edge_drops_support`: real `ServerboundChatCommandPacket`s
//! from an operator player; [`cmd`] requires the vanilla success key, so a
//! SmolMC gap fails as MISSING FUNCTIONALITY at the precondition. SmolMC's
//! `/summon` knows only the 21-kind `MobKind` roster
//! (`crates/sessions/src/replication/mobs.rs:44-99` — no trader kind), so every scenario
//! here fails there with `commands.summon.failed` — an accepted MISSING
//! mask; the stock witness carries the contract.
//!
//! # Feasibility trace (what this slice can and cannot reach)
//! Reachable on the stock backend (console/chat commands + interact +
//! container packets):
//! - `/summon minecraft:wandering_trader` pairing and lifecycle
//!   (`server/commands/SummonCommand.java` → `EntityType.spawn`);
//! - interact → `WanderingTrader.mobInteract`
//!   (`world/entity/npc/wanderingtrader/WanderingTrader.java:98-119`) →
//!   `Merchant.openTradingScreen`
//!   (`world/item/trading/Merchant.java:39-50`) → `ClientboundOpenScreenPacket`
//!   + `ClientboundMerchantOffersPacket`;
//! - trade execution via `ServerboundSelectTradePacket` →
//!   `MerchantMenu.tryMoveItems` + result-slot click →
//!   `MerchantResultSlot.onTake` → `notifyTrade` → XP orb;
//! - `DespawnDelay` NBT countdown (`WanderingTrader.java:131-143,199-212`);
//! - same-world restart round-trip (`edge_persist_support::Rig::stock`).
//!
//! Excluded, source-backed:
//! - natural spawning (`WanderingTraderSpawner.java:46-69,79-119`): gamerule
//!   + RNG gates (`nextInt(100) <= chance`, `nextInt(10) != 0`) and a first
//!   attempt no earlier than tick 24000 (`DEFAULT_SPAWN_DELAY` 28,
//!   `DEFAULT_TICK_DELAY` 27) — not deterministically reachable;
//! - trader-llama pairing on interact: `registerGoals`
//!   (`WanderingTrader.java:62-85`) has no llama logic; llamas are leashed
//!   only by the spawner (`WanderingTraderSpawner.java:106-108,121-131`),
//!   which is excluded above (the scout's "llama spawn on interact"
//!   hypothesis is disproved by this version's source);
//! - `WanderToPositionGoal` (`WanderingTrader.java:222-270`): `canUse`
//!   requires a non-null `wanderTarget`, set only by the spawner (:111); a
//!   summon leaves it null (:54, :218-220);
//! - invisibility potion / milk `UseItemGoal`s (`WanderingTrader.java:64-69`),
//!   `AvoidEntityGoal`/`PanicGoal`/`InteractGoal`/stroll: random goal
//!   selection and state (held potion, nearby hostiles, day/night) not
//!   deterministically pinnable through summon alone;
//! - empty-offer `CONSUME` branch (`WanderingTrader.java:107-109`): a
//!   trader's offers are lazily generated from the three trade sets
//!   (`WanderingTrader.java:122-128`; constant `amount` 2/2/5 in
//!   `unz/data/minecraft/trade_set/wandering_trader/*.json`) and never
//!   empty, so the branch is unreachable.

use super::edge_npc_trader_wire::{TraderOffersPacket, decode_merchant_offers};
use crate::vanilla_likeness::generated::ids::{play_cb as cb, play_sb as sb};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Wr;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;

pub(super) use super::edge_drops_support::*;

/// Merchant menu type registry id (`MenuType.MERCHANT`,
/// `world/inventory/MenuType.java`; synced menu registry index
/// `generated/ids.rs` MENUS "merchant").
pub(super) fn merchant_menu_id() -> i32 {
    vanilla::menu("merchant")
}

/// `Cb::Other` merchant-offers events: (tick, decoded packet). The packet id
/// is `play_cb::MERCHANT_OFFERS` (`generated/ids.rs:129`, from
/// `ClientboundMerchantOffersPacket.type()` → `GamePacketTypes.
/// CLIENTBOUND_MERCHANT_OFFERS`). Decode failures panic with the raw length
/// so a wire-layout drift is a loud failure, never a silent skip.
pub(super) fn offer_packets(ev: &[Event]) -> Vec<(u64, TraderOffersPacket)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Other { id, .. } if *id == cb::MERCHANT_OFFERS => {
                match decode_merchant_offers(&e.raw) {
                    Ok(p) => Some((e.tick, p)),
                    Err(err) => panic!(
                        "merchant offers packet ({} bytes) failed to decode: {err}",
                        e.raw.len()
                    ),
                }
            }
            _ => None,
        })
        .collect()
}

/// `Cb::OpenScreen` events whose menu is the merchant menu:
/// (tick, container id). `ClientboundOpenScreenPacket.java:17-21` writes
/// container id, menu registry id, title.
pub(super) fn merchant_screens(ev: &[Event]) -> Vec<(u64, i32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::OpenScreen { window, menu, .. } if *menu == merchant_menu_id() => {
                Some((e.tick, *window))
            }
            _ => None,
        })
        .collect()
}

/// `ServerboundSelectTradePacket` encoder:
/// `network/protocol/game/ServerboundSelectTradePacket.java:20-30` — one
/// VarInt `item`.
pub(super) fn select_trade(index: i32) -> Vec<u8> {
    Wr::packet(sb::SELECT_TRADE).varint(index).finish()
}

/// `/give <name> minecraft:<item> <count>` from operator `c`, requiring the
/// vanilla success key (`server/commands/GiveCommand.java:29-33`:
/// `commands.give.success.single` for count 1, otherwise
/// `commands.give.success.multiple`), then refreshes the client inventory
/// mirror. Setup only.
pub(super) async fn give_items(b: &Backend, c: &Client, name: &str, item: &str, count: i32) {
    let key = if count == 1 {
        "commands.give.success.single"
    } else {
        "commands.give.success.multiple"
    };
    cmd(b, c, &format!("give {name} minecraft:{item} {count}"), key).await;
    b.refresh_inventory(c).await;
}

/// Asserts exactly one merchant-open sequence for `container_id`: one
/// `OpenScreen` and one `MERCHANT_OFFERS` whose container id matches, both
/// after `mark`. Panics with the event context otherwise.
pub(super) fn assert_offers_for(
    ev: &[Event],
    container_id: i32,
    want_offers: usize,
) -> TraderOffersPacket {
    let screens = merchant_screens(ev);
    assert_eq!(
        screens.len(),
        1,
        "expected exactly one merchant OpenScreen, got {}: {}",
        screens.len(),
        fmt_events(ev)
    );
    assert_eq!(
        screens[0].1, container_id,
        "OpenScreen container {} != offers window {container_id}",
        screens[0].1
    );
    let offers = offer_packets(ev);
    assert_eq!(
        offers.len(),
        1,
        "expected exactly one merchant-offers packet, got {}: {}",
        offers.len(),
        fmt_events(ev)
    );
    let (tick, pkt) = &offers[0];
    assert_eq!(
        pkt.container_id, container_id,
        "offers packet container {} != OpenScreen window {container_id} (tick {tick})",
        pkt.container_id
    );
    assert_eq!(
        pkt.offers.len(),
        want_offers,
        "expected {want_offers} offers (2 buying + 2 uncommon + 5 common per \
         unz/data/minecraft/trade_set/wandering_trader/*.json), got {}",
        pkt.offers.len()
    );
    pkt.clone()
}

/// Summons a wandering trader next to the operator and returns
/// (add tick, id, position, velocity) plus the offers packet of a first
/// interact. Setup helper shared by the trade scenarios.
pub(super) async fn summon_trader(b: &Backend, c: &Client, nbt: &str) -> (u64, i32, [f64; 3]) {
    let kind = vanilla::entity_type("wandering_trader");
    let pos = [SPAWN[0] + 2.0, SPAWN[1], SPAWN[2]];
    let (tick, id, got_pos, _vel) = summon(b, c, "wandering_trader", pos, nbt).await;
    assert_eq!(
        got_pos, pos,
        "trader #{id} summoned at {got_pos:?}, vanilla expects {pos:?}"
    );
    // Confirm the pairing is really the trader kind.
    let st = c.st();
    let view = st
        .entities
        .get(&id)
        .unwrap_or_else(|| panic!("trader #{id} not tracked after summon"));
    assert_eq!(
        view.kind,
        kind,
        "tracked entity #{id} is {}, not wandering_trader",
        vanilla::entity_type_name(view.kind)
    );
    (tick, id, got_pos)
}
