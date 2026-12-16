//! Area-local decoder for `ClientboundMerchantOffersPacket` for the
//! `entities::edge_npc_villager_trade_*` slice (Awaiting validation).
//!
//! The harness keeps untyped clientbound packets as `Cb::Other` with the raw
//! payload in `Event.raw`; `harness/packets.rs` has no `MERCHANT_OFFERS`
//! variant. The wire format is identical to the one the wandering-trader
//! slice decodes (same packet class), so this module re-derives it from
//! `unz/` area-locally instead of importing trader internals:
//!
//! 1. `containerId` — `RegistryFriendlyByteBuf.readContainerId`
//!    (`network/FriendlyByteBuf.java:584-590`, VarInt).
//! 2. `MerchantOffers.STREAM_CODEC` — `world/item/trading/MerchantOffers.java:21`:
//!    `ByteBufCodecs.collection` = VarInt count + each `MerchantOffer`.
//! 3. `villagerLevel`, `villagerXp` — VarInt (`readVarInt`).
//! 4. `showProgress`, `canRestock` — booleans.
//!    (`network/protocol/game/ClientboundMerchantOffersPacket.java:28-44`.)
//!
//! Each `MerchantOffer` (`world/item/trading/MerchantOffer.java:201-232`,
//! `writeToStream`/`createFromStream`):
//!
//! - `ItemCost` buy — `world/item/trading/ItemCost.java:23`: item registry
//!   id (VarInt), count (VarInt), `DataComponentExactPredicate`
//!   (`core/component/DataComponentExactPredicate.java:25`:
//!   `TypedDataComponent` list = VarInt count + per component a VarInt type
//!   id and the type's payload).
//! - `ItemStack` result — the harness `read_stack`
//!   (`harness/packets.rs:795`, same `ItemStack.STREAM_CODEC` layout).
//! - `Optional<ItemCost>` buyB — boolean present flag, then `ItemCost`.
//! - `isOutOfStock` boolean, then five fixed `writeInt` fields
//!   (`uses`, `maxUses`, `xp`, `specialPriceDiff`), one `writeFloat`
//!   (`priceMultiplier`) and one fixed `writeInt` (`demand`).
//!
//! Villager-specific data note: NO file under `unz/data/minecraft/
//! villager_trade/<profession>/<level>/` carries a `components` predicate in
//! `wants` or `additional_wants` (verified by grep over the whole pool,
//! 266 files; `TradeCost.CODEC` `components` field defaults to
//! `DataComponentExactPredicate.EMPTY`, `TradeCost.java:15-18`), so this
//! decoder REQUIRES an empty component predicate on both costs and fails
//! loudly otherwise. A `gives` entry may carry components on the RESULT
//! stack (the librarian's `emerald_and_book_enchanted_book` applies
//! `enchant_randomly`); `read_stack` decodes the component map generically.
//!
//! Expectations never live here; this module only turns bytes into fields.

use crate::vanilla_likeness::harness::codec::{R, Rd};
use crate::vanilla_likeness::harness::packets::{Stack, read_stack};

/// One decoded `MerchantOffer` (field names from `MerchantOffer.java`).
#[derive(Debug, Clone)]
pub struct VillagerOffer {
    /// `ItemCost` baseCostA: item registry id.
    pub buy_item: i32,
    /// `ItemCost` baseCostA: count.
    pub buy_count: i32,
    /// `ItemCost` baseCostA component predicate type names
    /// (`DataComponentExactPredicate` = `TypedDataComponent` list). Must be
    /// empty for every villager trade (see module doc).
    pub buy_components: Vec<String>,
    /// `result` ItemStack (components possible, e.g. enchanted book).
    pub result: Stack,
    /// `costB` when present: (item id, count). The only villager trade with
    /// an `additional_wants` in the librarian L1 pool is
    /// `emerald_and_book_enchanted_book` (book, count default 1,
    /// `unz/data/minecraft/villager_trade/librarian/1/
    /// emerald_and_book_enchanted_book.json`).
    pub buy_b: Option<(i32, i32)>,
    /// `isOutOfStock` flag on the wire.
    pub out_of_stock: bool,
    /// `uses`.
    pub uses: i32,
    /// `maxUses`.
    pub max_uses: i32,
    /// `xp`.
    pub xp: i32,
    /// `specialPriceDiff`.
    pub special_price_diff: i32,
    /// `priceMultiplier` (float).
    pub price_multiplier: f32,
    /// `demand`.
    pub demand: i32,
}

/// Decoded `ClientboundMerchantOffersPacket`.
#[derive(Debug, Clone)]
pub struct VillagerOffersPacket {
    pub container_id: i32,
    pub offers: Vec<VillagerOffer>,
    /// `villagerLevel` on the wire (the `merchantLevel` argument:
    /// `getVillagerData().level()` via `Villager.startTrading`).
    pub villager_level: i32,
    /// `villagerXp` on the wire (the `merchantXp` argument).
    pub villager_xp: i32,
    /// `showProgress` on the wire — `AbstractVillager.showProgressBar()` is
    /// `true` for villagers (unlike the wandering trader).
    pub show_progress: bool,
    /// `canRestock` on the wire — `Villager.canRestock()` is `true`.
    pub can_restock: bool,
}

/// `ItemCost.java:23` composite: VarInt item id, VarInt count, component
/// predicate (`DataComponentExactPredicate.java:25` = `TypedDataComponent`
/// list). Villager trades never carry components (module doc), so a
/// non-empty predicate is a loud failure.
fn read_item_cost(r: &mut Rd<'_>) -> R<(i32, i32, Vec<String>)> {
    let item = r.varint()?;
    let count = r.varint()?;
    let n = r.varint()?;
    if n != 0 {
        return Err(crate::vanilla_likeness::harness::codec::DecodeError(
            format!(
                "villager offer buy component count {n}: no villager_trade pool file \
                 carries a components predicate (TradeCost.java:15-18 defaults EMPTY)"
            ),
        ));
    }
    Ok((item, count, Vec::new()))
}

/// Decode the payload of a `Cb::Other { id: MERCHANT_OFFERS }` event.
pub fn decode_merchant_offers(raw: &[u8]) -> R<VillagerOffersPacket> {
    let mut r = Rd::new(raw);
    let container_id = r.varint()?;
    let count = r.varint()?;
    // A villager accumulates at most one trade set per level: 2+2+2+2+2 = 10
    // offers after levelling 1 -> 5 (trade_set amounts; librarian/level_5 has
    // amount 3 but its tag pool carries only 2 entries and within-set
    // duplicates are refused). 16 leaves headroom for a decode drift
    // without silently accepting garbage.
    if !(1..=16).contains(&count) {
        return Err(crate::vanilla_likeness::harness::codec::DecodeError(
            format!("merchant offers count {count} outside the villager's reachable range"),
        ));
    }
    let mut offers = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let (buy_item, buy_count, buy_components) = read_item_cost(&mut r)?;
        let result = read_stack(&mut r)?;
        let buy_b = r.optional(|r2| {
            let (item, cnt, comps) = read_item_cost(r2)?;
            if !comps.is_empty() {
                return Err(crate::vanilla_likeness::harness::codec::DecodeError(
                    "villager buyB with components is out of scope".into(),
                ));
            }
            Ok((item, cnt))
        })?;
        let out_of_stock = r.bool()?;
        let uses = r.i32()?;
        let max_uses = r.i32()?;
        let xp = r.i32()?;
        let special_price_diff = r.i32()?;
        let price_multiplier = r.f32()?;
        let demand = r.i32()?;
        offers.push(VillagerOffer {
            buy_item,
            buy_count,
            buy_components,
            result,
            buy_b,
            out_of_stock,
            uses,
            max_uses,
            xp,
            special_price_diff,
            price_multiplier,
            demand,
        });
    }
    let villager_level = r.varint()?;
    let villager_xp = r.varint()?;
    let show_progress = r.bool()?;
    let can_restock = r.bool()?;
    r.finish()?;
    Ok(VillagerOffersPacket {
        container_id,
        offers,
        villager_level,
        villager_xp,
        show_progress,
        can_restock,
    })
}
