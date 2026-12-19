//! Shared support for the `entities::edge_npc_villager_trade_*` slice:
//! villager trade depth — offers packet per profession/level, the full
//! trade → XP → level-up flow and the entity-event side channels
//! (Awaiting validation).
//!
//! Every expectation lives in the scenario modules and comes from
//! `unz/net/minecraft/**` (cited there). This module only re-exports the
//! `edge_drops_support` drivers (dual!, cmd, summon, op_player, place, step,
//! wait, added, removed_at, orb_value) and adds the villager-specific
//! helpers below. It does NOT import the wandering-trader slice internals;
//! the wire decoder is re-derived area-locally in
//! `edge_npc_villager_trade_wire.rs`.
//!
//! # Command setup
//! Identical to `edge_drops_support`: real `ServerboundChatCommandPacket`s
//! from an operator player; [`cmd`] requires the vanilla success key, so a
//! SmolMC gap fails as MISSING FUNCTIONALITY at the precondition. SmolMC's
//! `/summon` knows only the 21-kind `MobKind` roster
//! (`crates/sessions/src/replication/mobs.rs:44-99` — no villager kind), so every scenario here
//! fails there with `commands.summon.failed` — an accepted MISSING mask; the
//! stock witness carries the contract.
//!
//! # Feasibility trace (what this slice can and cannot reach)
//! Reachable on the stock backend (console/chat commands + interact +
//! container packets):
//! - `/summon minecraft:villager` with `VillagerData`/`Xp` NBT:
//!   `SummonCommand.java:50-62` → `EntityType.loadEntityRecursive` →
//!   `Villager.readAdditionalSaveData` (`Villager.java:491-517`) restores
//!   profession, level and xp; `Villager.finalizeSpawn` (`:770-777`) only
//!   overrides the profession for `EntitySpawnReason.BREEDING`, and
//!   `SummonCommand` uses `EntitySpawnReason.COMMAND`.
//! - interact → `Villager.mobInteract` (`:253-283`) → `startTrading`
//!   (`:294-299`) → `Merchant.openTradingScreen`
//!   (`world/item/trading/Merchant.java:39-50`) →
//!   `ClientboundOpenScreenPacket` + `ClientboundMerchantOffersPacket`
//!   (`Villager.java:461` send site; `canRestock()` true `:330-333`;
//!   `showProgressBar()` true `AbstractVillager.java:147-149`);
//! - offers content per level: `updateTrades` (`:862-880`) →
//!   `profession.getTrades(level)` (`VillagerProfession.java:99-101`) →
//!   `addOffersFromTradeSet` (`AbstractVillager.java:236-254`) with the
//!   constant `amount` of `unz/data/minecraft/trade_set/<prof>/level_N.json`
//!   (2 everywhere except librarian level_5 = 3);
//! - trade execution via `ServerboundSelectTradePacket` →
//!   `MerchantMenu.tryMoveItems` (`MerchantMenu.java:198-228`) + result
//!   click → `MerchantResultSlot.onTake` (`:64-84`) → `notifyTrade`
//!   (`AbstractVillager.java:134-142`) → `rewardTradeXp` (`Villager.java:582-604`):
//!   XP orb `3 + random.nextInt(4)` ∈ [3,6] (+5 on level-up), villagerXp
//!   accumulation, level-up at `NEXT_LEVEL_XP_THRESHOLDS`
//!   (`VillagerData.java:20`), REGENERATION 200t (`Villager.java:594`),
//!   offers refresh packet via `increaseMerchantCareer` → `updateTrades` →
//!   `updateSpecialPrices` send (`:461`);
//! - entity events: 14 HAPPY_VILLAGER on the tick after a trade
//!   (`Villager.java:221-225`), 13 ANGRY_VILLAGER when hurt by a player
//!   (`Villager.java:607-620`).
//! - **ResetProfession hazard** (found while root-causing ENT-VTG-02):
//!   `ai/behavior/ResetProfession.java:15-30` (CORE package) fires a
//!   job-site-less villager with `getVillagerXp() == 0 && level() <= 1` →
//!   `setVillagerData(NONE)` nulls `offers` (`Villager.java:556-564`) →
//!   regenerated offers are EMPTY (NONE has no trade set). Multi-trade
//!   scenarios must therefore summon `Xp >= 1` (or level >= 2, or a job
//!   site); single-interact packet snapshots are safe because the interact
//!   is processed before the villager's first entity tick.
//!
//! Excluded, source-backed:
//! - **restock cycle** (`Villager.restock` `:334-352`, `shouldRestock`
//!   `:374-393`): the ONLY caller is `WorkAtPoi.start`
//!   (`ai/behavior/WorkAtPoi.java:44-45`). Reaching it requires, in order:
//!   a claimed JOB_SITE POI (`AcquirePoi`, core package
//!   `VillagerGoalPackages.java:40-42`), the WORK activity — schedule window
//!   `[2000, 9000)` of each 24000-tick day (`unz/data/minecraft/timeline/
//!   villager_schedule.json`; `Villager.java:139` gates WORK on JOB_SITE
//!   presence), proximity ≤ 1.73 blocks to the job site AND a per-check
//!   `random.nextInt(2) != 0` gate with a 300-tick cooldown
//!   (`WorkAtPoi.java:24-31`). `restock()` sends a packet only when a trading
//!   player is present (`updateSpecialPrices` re-sends offers,
//!   `Villager.java:344-348,450-462`); without one, the only
//!   observable is `uses` resets surfacing on a later offers re-send. The
//!   chain is reachable but not deterministically pinnable (two independent
//!   RNG gates plus unpinned villager position), so it is NOT authored here;
//!   recorded as an open question in the area doc.
//! - thunderHit → witch conversion (`Villager.java:800-818`): already
//!   covered by `edge_conv_scenarios.rs` S2
//!   (`sc_baby_villager_becomes_witch_losing_baby_and_equipment`, same
//!   `thunderHit` path with the difficulty/name/equipment contracts);
//!   `setPersistenceRequired` has no packet observable.
//! - zombie conversion of villagers: `vehicles_villagers.rs`
//!   (`zombie_targets_attacks_and_converts_villager_on_hard_difficulty`).
//! - empty-offers interact (`entity.villager.no` + no menu):
//!   `vehicles_villagers.rs`
//!   (`summoned_villager_spawns_cleanly_and_emits_no_sound_without_offers`).
//!   NOTE: this slice still uses the no-offers OBSERVABLE for the level-6
//!   and nitwit rows (a different cause: missing trade set), each with its
//!   own positive trigger in the same scenario.
//! - gossip transfer/decay (`Villager.java:882-905`, `:907+`), breeding
//!   (`canBreed` `:684-687` + `edge_breed*` area), entity events 12/42
//!   (breeding/raid particles), natural villager spawning: out of slice.
//! - wandering trader: `edge_npc_trader_*` slice (different class; the
//!   villager offers differ by profession/level + restock semantics).

use super::edge_npc_villager_trade_wire::{VillagerOffersPacket, decode_merchant_offers};
use crate::vanilla_likeness::generated::ids::{play_cb as cb, play_sb as sb};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Wr;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, Particle};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;

pub(super) use super::edge_drops_support::*;

/// `LivingEntity.DATA_EFFECT_PARTICLES` entity-data index (`world/entity/
/// LivingEntity.java:186`; accessor order verified by the
/// `edge_breed_transform.rs` effect-particle assertions).
pub(super) const IDX_EFFECT_PARTICLES: u8 = 10;

/// `VillagerData` + `Xp` summon NBT. `VillagerData.CODEC`
/// (`VillagerData.java:21-30`): `type`/`profession` are registry-name
/// strings (defaulting plains/NONE), `level` an int defaulting 1; the
/// constructor clamps `level = Math.max(1, level)` (`:36-39`). `Xp` is read
/// by `Villager.readAdditionalSaveData` (`Villager.java:509`:
/// `villagerXp = input.getIntOr("Xp", 0)`).
pub(super) fn villager_data_nbt(profession: &str, level: i32, xp: i32) -> String {
    format!(
        "{{VillagerData:{{type:\"minecraft:plains\",profession:\"minecraft:{profession}\",level:{level}}},Xp:{xp}}}"
    )
}

/// Summons a villager next to the operator and returns (add tick, id,
/// position). Confirms the tracked kind is `villager` (a summon that pairs
/// something else cannot run a villager contract). Setup helper.
pub(super) async fn summon_villager(b: &Backend, c: &Client, nbt: &str) -> (u64, i32, [f64; 3]) {
    let kind = vanilla::entity_type("villager");
    let pos = [SPAWN[0] + 2.0, SPAWN[1], SPAWN[2]];
    let (tick, id, got_pos, _vel) = summon(b, c, "villager", pos, nbt).await;
    assert_eq!(
        got_pos, pos,
        "villager #{id} summoned at {got_pos:?}, vanilla expects {pos:?}"
    );
    let st = c.st();
    let view = st
        .entities
        .get(&id)
        .unwrap_or_else(|| panic!("villager #{id} not tracked after summon"));
    assert_eq!(
        view.kind,
        kind,
        "tracked entity #{id} is {}, not villager",
        vanilla::entity_type_name(view.kind)
    );
    (tick, id, got_pos)
}

/// `Cb::Other` merchant-offers events: (tick, decoded packet). The packet id
/// is `play_cb::MERCHANT_OFFERS` (`generated/ids.rs`, from
/// `ClientboundMerchantOffersPacket.type()` → `GamePacketTypes.
/// CLIENTBOUND_MERCHANT_OFFERS`). Decode failures panic with the raw length
/// so a wire-layout drift is a loud failure, never a silent skip.
pub(super) fn offer_packets(ev: &[Event]) -> Vec<(u64, VillagerOffersPacket)> {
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
            Cb::OpenScreen { window, menu, .. } if *menu == vanilla::menu("merchant") => {
                Some((e.tick, *window))
            }
            _ => None,
        })
        .collect()
}

/// `ServerboundSelectTradePacket` encoder:
/// `network/protocol/game/ServerboundSelectTradePacket.java:20-30` — one
/// VarInt `item` (the offer index; handled by
/// `ServerGamePacketListenerImpl.handleSelectTrade:1091-1099` →
/// `MerchantMenu.tryMoveItems`).
pub(super) fn select_trade(index: i32) -> Vec<u8> {
    Wr::packet(sb::SELECT_TRADE).varint(index).finish()
}

/// `/give <name> minecraft:<item> <count>` from operator `c`, requiring the
/// vanilla success key and then refreshing the client inventory mirror.
/// Setup only. Key source: `server/commands/GiveCommand.java:28-33`
/// (`RESPONSE_GIVE` = `CommandResponseTracker.messages(onSingle, onMultiple)`)
/// + `CommandResponseTracker.java:100-104` (`dispatch`: the SINGLE handler
/// fires whenever the tracker has a first element — i.e. one target player —
/// regardless of the item count; `multiple` only for multi-target gives).
/// Verified on stock 26.3: `give VillagerFlow minecraft:paper 24` replies
/// `commands.give.success.single[...]` (gate-3 log 2026-12-15).
pub(super) async fn give_items(b: &Backend, c: &Client, name: &str, item: &str, count: i32) {
    cmd(
        b,
        c,
        &format!("give {name} minecraft:{item} {count}"),
        "commands.give.success.single",
    )
    .await;
    b.refresh_inventory(c).await;
}

/// `Cb::Sound`/`Cb::SoundEntity` carries `sound == vanilla::sound(name)`.
pub(super) fn has_sound(ev: &[Event], name: &str) -> bool {
    let id = vanilla::sound(name);
    ev.iter().any(|e| match &e.pkt {
        Cb::Sound { sound, .. } | Cb::SoundEntity { sound, .. } => *sound == id,
        _ => false,
    })
}

/// Container-slot events for `window`: (slot, item name, count).
pub(super) fn slot_updates(ev: &[Event], window: i32) -> Vec<(i16, String, i32)> {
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

/// `Cb::EntityEvent` packets for entity `id`: (tick, event byte). Decoded by
/// the harness (`harness/packets.rs:1164-1167`, `:1666`;
/// `cb::ENTITY_EVENT`). Vanilla sources: `Level.broadcastEntityEvent` from
/// `Villager.customServerAiStep` (`Villager.java:221-224`, event 14 after a
/// trade) and `Villager.setLastHurtByMob` (`:607-621`, event 13 when a
/// player hurts the villager).
pub(super) fn entity_events(ev: &[Event], id: i32) -> Vec<(u64, i8)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityEvent { id: i, event } if *i == id => Some((e.tick, *event)),
            _ => None,
        })
        .collect()
}

/// `Cb::EntityData` index-10 (`DATA_EFFECT_PARTICLES`,
/// `world/entity/LivingEntity.java:186`; accessor order per the verified
/// `edge_breed_transform.rs` "26.3 wire truth" note) particle syncs for
/// entity `id`: (tick, particles). 26.3 wire truth: a mob's effects reach
/// tracking clients ONLY via this index — `Update/RemoveMobEffect` packets
/// are player/passenger-only (`LivingEntity.java:1128-1139,1166-1177`;
/// `PlayerList.sendActiveEffects` callers are join/startRiding only) — so
/// `Villager.java:594`'s level-up REGENERATION is observable here as its
/// visible-effect particle (color 13458603 = 0xCD5CAB → ARGB bytes
/// [255, 205, 92, 171]).
pub(super) fn entity_effect_particles(ev: &[Event], id: i32) -> Vec<(u64, Vec<Particle>)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == id => {
                values.iter().find_map(|(k, v)| match v {
                    MetaValue::Particles(ps) if *k == IDX_EFFECT_PARTICLES => {
                        Some((e.tick, ps.clone()))
                    }
                    _ => None,
                })
            }
            _ => None,
        })
        .collect()
}

/// Asserts exactly one merchant-open sequence for `container_id`: one
/// `OpenScreen` and one `MERCHANT_OFFERS` whose container id matches, both
/// after `mark`, with the expected offer count. Panics with the event
/// context otherwise.
pub(super) fn assert_villager_offers_for(
    ev: &[Event],
    container_id: i32,
    want_offers: usize,
) -> VillagerOffersPacket {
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
        "expected {want_offers} offers (trade_set amount; \
         unz/data/minecraft/trade_set/<prof>/level_N.json), got {}",
        pkt.offers.len()
    );
    pkt.clone()
}
