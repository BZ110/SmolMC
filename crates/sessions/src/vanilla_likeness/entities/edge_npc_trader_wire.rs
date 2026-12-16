//! Area-local decoder for `ClientboundMerchantOffersPacket` (the harness
//! keeps untyped clientbound packets as `Cb::Other` with the raw payload in
//! `Event.raw`; `harness/packets.rs` has no `MERCHANT_OFFERS` variant).
//!
//! Wire format, traced from `unz/net/minecraft/network/protocol/game/
//! ClientboundMerchantOffersPacket.java:28-38` (decode) and the codecs it
//! composes:
//!
//! 1. `containerId` — `RegistryFriendlyByteBuf.readContainerId`
//!    (`network/FriendlyByteBuf.java:584-590`, VarInt).
//! 2. `MerchantOffers.STREAM_CODEC` — `world/item/trading/MerchantOffers.java:21`:
//!    `ByteBufCodecs.collection` = VarInt count + each `MerchantOffer`.
//! 3. `villagerLevel`, `villagerXp` — VarInt (`readVarInt`).
//! 4. `showProgress`, `canRestock` — booleans.
//!
//! Each `MerchantOffer` (`world/item/trading/MerchantOffer.java:214-232`,
//! `createFromStream`):
//!
//! - `ItemCost` buy — `world/item/trading/ItemCost.java:23`: item registry
//!   id (VarInt), count (VarInt), `DataComponentExactPredicate`
//!   (`core/component/DataComponentExactPredicate.java:25`:
//!   `TypedDataComponent` list = VarInt count + per component a VarInt type
//!   id and the type's payload). Trader trade data
//!   (`unz/data/minecraft/villager_trade/wandering_trader/*.json`) has no
//!   component-bearing `wants`, so this decoder REQUIRES an empty predicate
//!   and fails loudly otherwise.
//! - `ItemStack` result — the harness `read_stack`
//!   (`harness/packets.rs:795`, same `ItemStack.STREAM_CODEC` layout:
//!   VarInt count, item id, added/removed component maps).
//! - `Optional<ItemCost>` buyB — boolean present flag, then `ItemCost`.
//! - `isOutOfStock` boolean, then five fixed `writeInt` fields
//!   (`uses`, `maxUses`, `xp`, `specialPriceDiff`), one `writeFloat`
//!   (`priceMultiplier`) and one fixed `writeInt` (`demand`)
//!   (`MerchantOffer.java:201-212`).
//!
//! Expectations never live here; this module only turns bytes into fields.

use crate::vanilla_likeness::harness::codec::{R, Rd};
use crate::vanilla_likeness::harness::packets::{Stack, read_stack};
use crate::vanilla_likeness::vanilla;

/// One decoded `MerchantOffer` (field names from `MerchantOffer.java`).
#[derive(Debug, Clone)]
pub struct TraderOffer {
    /// `ItemCost` baseCostA: item registry id.
    pub buy_item: i32,
    /// `ItemCost` baseCostA: count.
    pub buy_count: i32,
    /// `ItemCost` baseCostA component predicate: component type names
    /// (`DataComponentExactPredicate` = `TypedDataComponent` list). The
    /// buying pool contains exactly one component-bearing trade
    /// (`water_bottle_emerald`: `potion_contents`), so payloads are decoded
    /// for that type and any other type fails loudly for re-tracing.
    pub buy_components: Vec<String>,
    /// `result` ItemStack.
    pub result: Stack,
    /// `costB` when present: (item id, count).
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
pub struct TraderOffersPacket {
    pub container_id: i32,
    pub offers: Vec<TraderOffer>,
    /// `villagerLevel` on the wire (the `merchantLevel` argument).
    pub villager_level: i32,
    /// `villagerXp` on the wire (the `merchantXp` argument).
    pub villager_xp: i32,
    /// `showProgress` on the wire.
    pub show_progress: bool,
    /// `canRestock` on the wire.
    pub can_restock: bool,
}

/// `PotionContents.STREAM_CODEC` payload
/// (`world/item/alchemy/PotionContents.java:52`): optional potion holder
/// (bool + VarInt), optional custom color (`ByteBufCodecs.INT`, fixed 4
/// bytes, `network/codec/ByteBufCodecs.java:102-110`), list of custom
/// `MobEffectInstance`s (VarInt count — the water bottle carries none),
/// optional custom name (bool + utf8).
fn skip_potion_contents_payload(r: &mut Rd<'_>) -> R<()> {
    if r.bool()? {
        r.varint()?;
    }
    if r.bool()? {
        r.i32()?;
    }
    let effects = r.varint()?;
    if effects != 0 {
        return Err(crate::vanilla_likeness::harness::codec::DecodeError(
            format!(
                "trader buy potion_contents carries {effects} custom effects; \
             the water-bottle trade data has none"
            ),
        ));
    }
    if r.bool()? {
        r.string()?;
    }
    Ok(())
}

/// `ItemCost.java:23` composite: VarInt item id, VarInt count, component
/// predicate (`DataComponentExactPredicate.java:25` = `TypedDataComponent`
/// list: VarInt count + per entry a VarInt type id and the type's payload).
fn read_item_cost(r: &mut Rd<'_>) -> R<(i32, i32, Vec<String>)> {
    let item = r.varint()?;
    let count = r.varint()?;
    let n = r.varint()?;
    if !(0..=16).contains(&n) {
        return Err(crate::vanilla_likeness::harness::codec::DecodeError(
            format!("buy component count {n} outside the plausible range"),
        ));
    }
    let mut components = Vec::with_capacity(n as usize);
    for _ in 0..n {
        let ty = r.varint()?;
        let name = vanilla::DATA_COMPONENT_TYPES
            .get(ty as usize)
            .copied()
            .unwrap_or("?")
            .to_string();
        match name.as_str() {
            "potion_contents" => skip_potion_contents_payload(r)?,
            other => {
                return Err(crate::vanilla_likeness::harness::codec::DecodeError(
                    format!(
                        "trader buy component {other} (id {ty}) has no local payload codec; \
                     re-trace the matching DataComponents registration"
                    ),
                ));
            }
        }
        components.push(name);
    }
    Ok((item, count, components))
}

/// Decode the payload of a `Cb::Other { id: MERCHANT_OFFERS }` event.
pub fn decode_merchant_offers(raw: &[u8]) -> R<TraderOffersPacket> {
    let mut r = Rd::new(raw);
    let container_id = r.varint()?;
    let count = r.varint()?;
    if !(1..=64).contains(&count) {
        return Err(crate::vanilla_likeness::harness::codec::DecodeError(
            format!("merchant offers count {count} outside the trader's reachable range"),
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
                    "trader buyB with components is out of scope".into(),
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
        offers.push(TraderOffer {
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
    Ok(TraderOffersPacket {
        container_id,
        offers,
        villager_level,
        villager_xp,
        show_progress,
        can_restock,
    })
}
