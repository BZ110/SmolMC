//! Eating and drinking.
//!
//! VANILLA PATH: ServerboundUseItemPacket → ServerPlayerGameMode.useItem →
//! Item.use → Consumable.startConsuming (FAIL unless `Player.canEat(
//! canAlwaysEat)` = invulnerable || canAlwaysEat || food < 20) →
//! LivingEntity.startUsingItem (useItemRemaining = consumeTicks =
//! `(int)(consumeSeconds * 20)`, living flag bit 1 set). Each doTick:
//! LivingEntity.updatingUsingItem → updateUsingItem: onUseTick(remaining),
//! `--remaining == 0` → ServerPlayer.completeUsingItem sends EntityEvent 9
//! to the eater, then Consumable.onConsume → FoodProperties.onConsume
//! (GENERIC_EAT NEUTRAL 1.0 / triangle(1, 0.4) to everyone, FoodData.eat,
//! PLAYER_BURP PLAYERS 0.5 / [0.9, 1.0) to everyone), on-consume effects,
//! stack.consume(1), use remainder (bowl/bottle/bucket). FoodData.tick and
//! the SetHealth check follow in the same doTick.
//!
//! TIMING: the use packet is sent at virtual tick `n`, handled before tick
//! `n + 1`, so with 32 consume ticks completion is at doTick `n + 32`.
use super::food::observed;
use super::model::saturation;
use super::*;
use crate::vanilla_likeness::harness::Events;

/// Food 10, saturation 0, full health: no regeneration (not hurt), no
/// starvation, and every vanilla food fits under the 20 cap except where a
/// test says otherwise.
const START_FOOD: i32 = 10;

/// Puts `item` × `count` in hotbar slot 0 (menu slot 36, the selected slot),
/// sets vitals, then sends one UseItem (main hand). Returns (server, client,
/// n = tick the packet was sent, events from just before the packet to
/// `n + wait`).
pub(super) async fn use_item(
    item: &str,
    count: i32,
    food: i32,
    sat: f32,
    wait: u64,
) -> (Server, Client, u64, Vec<Event>) {
    let (s, a) = setup().await;
    s.fixture_inventory(&a, &[(36, item, count)]).await;
    s.fixture_vitals(&a, 20.0, food, sat, 0.0).await;
    s.tick(2).await;
    let m = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    let n = s.now();
    s.tick(wait).await;
    let ev = a.events_since(m);
    (s, a, n, ev)
}
fn event9_ticks(ev: &[Event], me: i32) -> Vec<u64> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::EntityEvent { id, event: 9 } if id == me => Some(e.tick),
            _ => None,
        })
        .collect()
}

macro_rules! food_item {
    ($($name:ident: $item:literal, nutrition = $n:expr, modifier = $m:expr, ticks = $t:expr;)*) => {$(
        /// VANILLA: world/food/Foods.java + FoodProperties.Builder.build:
        ///   saturation = `(float) nutrition * modifier * 2.0F`; eating calls
        ///   FoodData.add: food = clamp(food + nutrition, 0, 20), saturation =
        ///   clamp(saturation + sat, 0, food). Consume time from Consumables
        ///   (default 1.6 s = 32 ticks; dried kelp 0.8 s; honey bottle 2.0 s).
        /// EXPECT: from food 10 / saturation 0 the first SetHealth after the
        ///   UseItem packet is (20.0, min(10 + nutrition, 20), clamp(sat, 0, food)).
        /// DETECTS: wrong nutrition or saturation modifier for this item,
        ///   integer/rounded saturation, missing saturation clamp, item not edible.
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let (_s, a, n, ev) = use_item($item, 1, START_FOOD, 0.0, $t + 6).await;
            let food = (START_FOOD + $n).clamp(0, 20);
            let sat = (0.0f32 + saturation($n, $m)).clamp(0.0, food as f32);
            let got = observed(&ev, n, $t + 6).first().map(|&(_, h, f, s)| (h, f, s));
            assert_eq!(got, Some((20.0, food, sat)), "eating {} (nutrition {}, modifier {}); context:\n{}", $item, $n, $m, ctx(&ev));
            a.assert_healthy();
        }
    )*};
}
food_item! {
    eat_apple: "apple", nutrition = 4, modifier = 0.3f32, ticks = 32;
    eat_baked_potato: "baked_potato", nutrition = 5, modifier = 0.6f32, ticks = 32;
    eat_beef: "beef", nutrition = 3, modifier = 0.3f32, ticks = 32;
    eat_beetroot: "beetroot", nutrition = 1, modifier = 0.6f32, ticks = 32;
    eat_beetroot_soup: "beetroot_soup", nutrition = 6, modifier = 0.6f32, ticks = 32;
    eat_bread: "bread", nutrition = 5, modifier = 0.6f32, ticks = 32;
    eat_carrot: "carrot", nutrition = 3, modifier = 0.6f32, ticks = 32;
    eat_chicken: "chicken", nutrition = 2, modifier = 0.3f32, ticks = 32;
    eat_chorus_fruit: "chorus_fruit", nutrition = 4, modifier = 0.3f32, ticks = 32;
    eat_cod: "cod", nutrition = 2, modifier = 0.1f32, ticks = 32;
    eat_cooked_beef: "cooked_beef", nutrition = 8, modifier = 0.8f32, ticks = 32;
    eat_cooked_chicken: "cooked_chicken", nutrition = 6, modifier = 0.6f32, ticks = 32;
    eat_cooked_cod: "cooked_cod", nutrition = 5, modifier = 0.6f32, ticks = 32;
    eat_cooked_mutton: "cooked_mutton", nutrition = 6, modifier = 0.8f32, ticks = 32;
    eat_cooked_porkchop: "cooked_porkchop", nutrition = 8, modifier = 0.8f32, ticks = 32;
    eat_cooked_rabbit: "cooked_rabbit", nutrition = 5, modifier = 0.6f32, ticks = 32;
    eat_cooked_salmon: "cooked_salmon", nutrition = 6, modifier = 0.8f32, ticks = 32;
    eat_cookie: "cookie", nutrition = 2, modifier = 0.1f32, ticks = 32;
    eat_dried_kelp: "dried_kelp", nutrition = 1, modifier = 0.3f32, ticks = 16;
    eat_enchanted_golden_apple: "enchanted_golden_apple", nutrition = 4, modifier = 1.2f32, ticks = 32;
    eat_golden_apple: "golden_apple", nutrition = 4, modifier = 1.2f32, ticks = 32;
    eat_golden_carrot: "golden_carrot", nutrition = 6, modifier = 1.2f32, ticks = 32;
    eat_honey_bottle: "honey_bottle", nutrition = 6, modifier = 0.1f32, ticks = 40;
    eat_melon_slice: "melon_slice", nutrition = 2, modifier = 0.3f32, ticks = 32;
    eat_mushroom_stew: "mushroom_stew", nutrition = 6, modifier = 0.6f32, ticks = 32;
    eat_mutton: "mutton", nutrition = 2, modifier = 0.3f32, ticks = 32;
    eat_poisonous_potato: "poisonous_potato", nutrition = 2, modifier = 0.3f32, ticks = 32;
    eat_porkchop: "porkchop", nutrition = 3, modifier = 0.3f32, ticks = 32;
    eat_potato: "potato", nutrition = 1, modifier = 0.3f32, ticks = 32;
    eat_pufferfish: "pufferfish", nutrition = 1, modifier = 0.1f32, ticks = 32;
    eat_pumpkin_pie: "pumpkin_pie", nutrition = 8, modifier = 0.3f32, ticks = 32;
    eat_rabbit: "rabbit", nutrition = 3, modifier = 0.3f32, ticks = 32;
    eat_rabbit_stew: "rabbit_stew", nutrition = 10, modifier = 0.6f32, ticks = 32;
    eat_rotten_flesh: "rotten_flesh", nutrition = 4, modifier = 0.1f32, ticks = 32;
    eat_salmon: "salmon", nutrition = 2, modifier = 0.1f32, ticks = 32;
    eat_spider_eye: "spider_eye", nutrition = 2, modifier = 0.8f32, ticks = 32;
    eat_suspicious_stew: "suspicious_stew", nutrition = 6, modifier = 0.6f32, ticks = 32;
    eat_sweet_berries: "sweet_berries", nutrition = 2, modifier = 0.1f32, ticks = 32;
    eat_glow_berries: "glow_berries", nutrition = 2, modifier = 0.1f32, ticks = 32;
    eat_tropical_fish: "tropical_fish", nutrition = 1, modifier = 0.1f32, ticks = 32;
}

macro_rules! consume_time {
    ($($(#[$doc:meta])* $name:ident: $item:literal, ticks = $t:expr;)*) => {$(
        $(#[$doc])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let (_s, a, n, ev) = use_item($item, 1, START_FOOD, 0.0, $t + 8).await;
            let me = a.entity();
            assert_eq!(event9_ticks(&ev, me), vec![n + $t], "EntityEvent 9 (finished using) must arrive exactly {} ticks after the UseItem packet; context:\n{}", $t, ctx(&ev));
            let first = observed(&ev, n, $t + 8).first().map(|x| x.0);
            assert_eq!(first, Some($t), "the food SetHealth is sent in the completion doTick");
        }
    )*};
}
consume_time! {
    /// VANILLA: Consumables.defaultFood consumeSeconds 1.6 → consumeTicks
    ///   `(int)(1.6F * 20.0F)` = 32; ServerPlayer.completeUsingItem sends
    ///   ClientboundEntityEventPacket(player, 9) to the eater.
    /// EXPECT: EntityEvent 9 and the food SetHealth both at n+32.
    /// DETECTS: wall-clock eating, 1.6 s rounded to 31/33 ticks, missing event 9.
    bread_takes_exactly_32_ticks: "bread", ticks = 32;
    /// VANILLA: Consumables.DRIED_KELP consumeSeconds 0.8 → 16 ticks.
    /// EXPECT: EntityEvent 9 and SetHealth at n+16.
    /// DETECTS: one consume time for every food.
    dried_kelp_takes_exactly_16_ticks: "dried_kelp", ticks = 16;
    /// VANILLA: Consumables.HONEY_BOTTLE consumeSeconds 2.0 → 40 ticks.
    /// EXPECT: EntityEvent 9 and SetHealth at n+40.
    /// DETECTS: honey treated as a 1.6 s drink.
    honey_bottle_takes_exactly_40_ticks: "honey_bottle", ticks = 40;
    /// VANILLA: golden apple uses defaultFood → 32 ticks.
    /// EXPECT: EntityEvent 9 and SetHealth at n+32.
    golden_apple_takes_exactly_32_ticks: "golden_apple", ticks = 32;
}

/// VANILLA: Consumable.canConsume → Player.canEat(false) is false at food 20
///   (FoodData.needsFood: food < 20) → startConsuming returns FAIL; nothing
///   is used or eaten.
/// EXPECT: no EntityEvent 9 and no SetHealth within 45 ticks; bread kept.
/// DETECTS: eating when full.
#[tokio::test(start_paused = true)]
async fn cannot_eat_bread_at_full_food() {
    let (_s, a, n, ev) = use_item("bread", 1, 20, 5.0, 45).await;
    assert!(event9_ticks(&ev, a.entity()).is_empty(), "{}", ctx(&ev));
    assert_eq!(observed(&ev, n, 45), vec![]);
    let slot = a.st().inventory.get(36).cloned().unwrap_or_default();
    assert_eq!((slot.name(), slot.count), ("bread", 1));
}
macro_rules! always_edible {
    ($($(#[$doc:meta])* $name:ident: $item:literal, ticks = $t:expr;)*) => {$(
        $(#[$doc])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let (_s, a, n, ev) = use_item($item, 1, 20, 5.0, $t + 6).await;
            assert_eq!(event9_ticks(&ev, a.entity()), vec![n + $t], "{} is `alwaysEdible` in Foods.java and must be consumed at food 20; context:\n{}", $item, ctx(&ev));
        }
    )*};
}
always_edible! {
    /// VANILLA: Foods.GOLDEN_APPLE `.alwaysEdible()` → canEat(true).
    /// EXPECT: EntityEvent 9 at n+32 although food is 20.
    /// DETECTS: golden apples blocked by a full food bar.
    golden_apple_edible_at_full_food: "golden_apple", ticks = 32;
    /// VANILLA: Foods.ENCHANTED_GOLDEN_APPLE `.alwaysEdible()`.
    /// EXPECT: EntityEvent 9 at n+32 at food 20.
    enchanted_golden_apple_edible_at_full_food: "enchanted_golden_apple", ticks = 32;
    /// VANILLA: Foods.CHORUS_FRUIT `.alwaysEdible()`.
    /// EXPECT: EntityEvent 9 at n+32 at food 20.
    chorus_fruit_edible_at_full_food: "chorus_fruit", ticks = 32;
    /// VANILLA: Foods.HONEY_BOTTLE `.alwaysEdible()`, 40 consume ticks.
    /// EXPECT: EntityEvent 9 at n+40 at food 20.
    honey_bottle_drinkable_at_full_food: "honey_bottle", ticks = 40;
    /// VANILLA: Foods.SUSPICIOUS_STEW `stew(6).alwaysEdible()`.
    /// EXPECT: EntityEvent 9 at n+32 at food 20.
    suspicious_stew_edible_at_full_food: "suspicious_stew", ticks = 32;
}

/// VANILLA: FoodData.add clamps saturation to the NEW food level: food 2 +
///   cooked beef (8, saturation 12.8) → food 10, saturation min(12.8, 10) = 10.
/// EXPECT: SetHealth (20.0, 10, 10.0) after eating.
/// DETECTS: saturation clamped to 20 instead of the food level, or unclamped.
#[tokio::test(start_paused = true)]
async fn saturation_is_clamped_to_food_level() {
    let (_s, _a, n, ev) = use_item("cooked_beef", 1, 2, 0.0, 40).await;
    assert_eq!(
        observed(&ev, n, 40).first().map(|&(_, h, f, s)| (h, f, s)),
        Some((20.0, 10, 10.0)),
        "{}",
        ctx(&ev)
    );
}
/// VANILLA: FoodData.add clamps food at 20: food 19 + bread (5) → 20, and
///   saturation 3 + 6.0000005 (f32) → 9.0000005 (< 20, unclamped).
/// EXPECT: SetHealth (20.0, 20, 3.0 + saturation(5, 0.6)).
/// DETECTS: food above 20, nutrition lost when near full.
#[tokio::test(start_paused = true)]
async fn food_is_clamped_at_twenty() {
    let (_s, _a, n, ev) = use_item("bread", 1, 19, 3.0, 40).await;
    let sat = (saturation(5, 0.6) + 3.0f32).clamp(0.0, 20.0);
    assert_eq!(
        observed(&ev, n, 40).first().map(|&(_, h, f, s)| (h, f, s)),
        Some((20.0, 20, sat)),
        "{}",
        ctx(&ev)
    );
}
/// VANILLA: Consumable.onConsume → `stack.consume(1, user)`; the shrunk
///   stack stays in the hand and is synced (InventoryMenu broadcastChanges).
/// EXPECT: after eating one of three breads, menu slot 36 holds 2 bread.
/// DETECTS: whole stack consumed, count not synced.
#[tokio::test(start_paused = true)]
async fn eating_consumes_exactly_one_item() {
    let (_s, a, _n, ev) = use_item("bread", 3, START_FOOD, 0.0, 40).await;
    let slot = a.st().inventory.get(36).cloned().unwrap_or_default();
    assert_eq!((slot.name(), slot.count), ("bread", 2), "{}", ctx(&ev));
}
macro_rules! remainder {
    ($($(#[$doc:meta])* $name:ident: $item:literal -> $rem:literal, food = $food:expr, ticks = $t:expr;)*) => {$(
        $(#[$doc])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let (_s, a, _n, ev) = use_item($item, 1, $food, 0.0, $t + 8).await;
            let slot = a.st().inventory.get(36).cloned().unwrap_or_default();
            assert_eq!((slot.name(), slot.count), ($rem, 1), "after consuming {} the hand must hold its use remainder; context:\n{}", $item, ctx(&ev));
        }
    )*};
}
remainder! {
    /// VANILLA: Items.MUSHROOM_STEW `.usingConvertsTo(Items.BOWL)` (use_remainder).
    /// EXPECT: menu slot 36 = 1 bowl after eating.
    /// DETECTS: bowl lost, stew left in hand.
    mushroom_stew_leaves_bowl: "mushroom_stew" -> "bowl", food = START_FOOD, ticks = 32;
    /// VANILLA: Items.RABBIT_STEW `.usingConvertsTo(Items.BOWL)`.
    /// EXPECT: menu slot 36 = 1 bowl.
    rabbit_stew_leaves_bowl: "rabbit_stew" -> "bowl", food = START_FOOD, ticks = 32;
    /// VANILLA: Items.BEETROOT_SOUP `.usingConvertsTo(Items.BOWL)`.
    /// EXPECT: menu slot 36 = 1 bowl.
    beetroot_soup_leaves_bowl: "beetroot_soup" -> "bowl", food = START_FOOD, ticks = 32;
    /// VANILLA: Items.HONEY_BOTTLE `.usingConvertsTo(Items.GLASS_BOTTLE)`, 40 ticks.
    /// EXPECT: menu slot 36 = 1 glass_bottle.
    honey_bottle_leaves_glass_bottle: "honey_bottle" -> "glass_bottle", food = START_FOOD, ticks = 40;
    /// VANILLA: Items.MILK_BUCKET `.usingConvertsTo(Items.BUCKET)`; milk has no
    ///   FOOD component, so canConsume is true even at food 20.
    /// EXPECT: menu slot 36 = 1 bucket.
    milk_bucket_leaves_bucket: "milk_bucket" -> "bucket", food = 20, ticks = 32;
}

/// Effects received by the eater from UpdateMobEffect, sorted, as
/// (effect name, amplifier, duration, flags).
fn effects_added(ev: &[Event], me: i32) -> Vec<(String, i32, i32, u8)> {
    let mut v: Vec<_> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::UpdateMobEffect {
                id,
                effect,
                amplifier,
                duration,
                flags,
            } if id == me => Some((
                vanilla::MOB_EFFECTS
                    .get(effect as usize)
                    .copied()
                    .unwrap_or("?")
                    .to_string(),
                amplifier,
                duration,
                flags,
            )),
            _ => None,
        })
        .collect();
    v.sort();
    v
}
/// VANILLA: Consumables.GOLDEN_APPLE: ApplyStatusEffectsConsumeEffect
///   [regeneration 100 ticks amp 1, absorption 2400 ticks amp 0], each
///   `new MobEffectInstance(effect, duration, amp)` (ambient false, visible
///   and icon true) added via LivingEntity.addEffect → ServerPlayer
///   .onEffectAdded → UpdateMobEffect with blend → flags 2|4|8 = 14.
/// EXPECT: exactly those two UpdateMobEffect packets for the eater.
/// DETECTS: wrong golden apple effects, durations, amplifiers or flags.
#[tokio::test(start_paused = true)]
async fn golden_apple_applies_regeneration_ii_and_absorption() {
    let (_s, a, _n, ev) = use_item("golden_apple", 1, START_FOOD, 0.0, 34).await;
    assert_eq!(
        effects_added(&ev, a.entity()),
        vec![
            ("absorption".into(), 0, 2400, 14),
            ("regeneration".into(), 1, 100, 14)
        ],
        "{}",
        ctx(&ev)
    );
}
/// VANILLA: Consumables.ENCHANTED_GOLDEN_APPLE: regeneration 400 amp 1,
///   resistance 6000 amp 0, fire_resistance 6000 amp 0, absorption 2400 amp 3.
/// EXPECT: exactly those four UpdateMobEffect packets (flags 14).
/// DETECTS: notch apple sharing the golden apple's effects.
#[tokio::test(start_paused = true)]
async fn enchanted_golden_apple_applies_four_effects() {
    let (_s, a, _n, ev) = use_item("enchanted_golden_apple", 1, START_FOOD, 0.0, 34).await;
    assert_eq!(
        effects_added(&ev, a.entity()),
        vec![
            ("absorption".into(), 3, 2400, 14),
            ("fire_resistance".into(), 0, 6000, 14),
            ("regeneration".into(), 1, 400, 14),
            ("resistance".into(), 0, 6000, 14)
        ],
        "{}",
        ctx(&ev)
    );
}
/// VANILLA: AbsorptionMobEffect.onEffectStarted → setAbsorptionAmount(max(cur,
///   4 × (1 + amp))); Player stores it in DATA_PLAYER_ABSORPTION_ID (entity
///   data index 17, FLOAT), synced to the player itself by ServerEntity.
/// EXPECT: golden apple → absorption data value 4.0; enchanted → 16.0.
/// DETECTS: absorption hearts missing or wrong size.
#[tokio::test(start_paused = true)]
async fn golden_apple_absorption_amount_is_4() {
    let (_s, a, _n, ev) = use_item("golden_apple", 1, START_FOOD, 0.0, 36).await;
    let v: Vec<_> = meta(&ev, a.entity(), META_ABSORPTION)
        .into_iter()
        .map(|(_, v)| v)
        .collect();
    assert_eq!(
        v.last(),
        Some(&MetaValue::Float(4.0)),
        "absorption entity data values: {v:?}; context:\n{}",
        ctx(&ev)
    );
}
#[tokio::test(start_paused = true)]
async fn enchanted_golden_apple_absorption_amount_is_16() {
    let (_s, a, _n, ev) = use_item("enchanted_golden_apple", 1, START_FOOD, 0.0, 36).await;
    let v: Vec<_> = meta(&ev, a.entity(), META_ABSORPTION)
        .into_iter()
        .map(|(_, v)| v)
        .collect();
    assert_eq!(
        v.last(),
        Some(&MetaValue::Float(16.0)),
        "absorption entity data values: {v:?}; context:\n{}",
        ctx(&ev)
    );
}
/// VANILLA: Consumables.SPIDER_EYE: poison 100 ticks amp 0 with probability
///   1.0 (ApplyStatusEffectsConsumeEffect default).
/// EXPECT: exactly one UpdateMobEffect (poison, 0, 100, 14).
#[tokio::test(start_paused = true)]
async fn spider_eye_always_poisons() {
    let (_s, a, _n, ev) = use_item("spider_eye", 1, START_FOOD, 0.0, 34).await;
    assert_eq!(
        effects_added(&ev, a.entity()),
        vec![("poison".into(), 0, 100, 14)],
        "{}",
        ctx(&ev)
    );
}
/// VANILLA: Consumables.PUFFERFISH: poison 1200 amp 1, hunger 300 amp 2,
///   nausea 300 amp 0 (all certain).
/// EXPECT: exactly those three UpdateMobEffect packets (flags 14).
#[tokio::test(start_paused = true)]
async fn pufferfish_applies_poison_hunger_nausea() {
    let (_s, a, _n, ev) = use_item("pufferfish", 1, START_FOOD, 0.0, 34).await;
    assert_eq!(
        effects_added(&ev, a.entity()),
        vec![
            ("hunger".into(), 2, 300, 14),
            ("nausea".into(), 0, 300, 14),
            ("poison".into(), 1, 1200, 14)
        ],
        "{}",
        ctx(&ev)
    );
}
/// VANILLA: Consumables.MILK_BUCKET → ClearAllStatusEffectsConsumeEffect →
///   LivingEntity.removeAllEffects → ServerPlayer.onEffectsRemoved sends
///   RemoveMobEffect for each, during the completion doTick (n+32).
/// EXPECT: RemoveMobEffect(speed) for the drinker at n+32.
/// DETECTS: milk not clearing effects, clearing late.
#[tokio::test(start_paused = true)]
async fn milk_clears_effects_on_completion() {
    let (s, a) = setup().await;
    s.fixture_inventory(&a, &[(36, "milk_bucket", 1)]).await;
    s.fixture_effect(&a, "speed", 0, 2000).await;
    s.tick(2).await;
    let m = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    let n = s.now();
    s.tick(40).await;
    let ev = a.events_since(m);
    let me = a.entity();
    let speed = vanilla::mob_effect("speed");
    let rem: Vec<u64> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::RemoveMobEffect { id, effect } if id == me && effect == speed => Some(e.tick),
            _ => None,
        })
        .collect();
    assert_eq!(rem, vec![n + 32], "{}", ctx(&ev));
}
/// VANILLA: FoodProperties.onConsume plays GENERIC_EAT (NEUTRAL, volume 1.0,
///   pitch `triangle(1.0, 0.4)` ∈ [0.6, 1.4]) and PLAYER_BURP (PLAYERS,
///   volume 0.5, pitch `randomBetween(0.9, 1.0)` ∈ [0.9, 1.0)) with
///   `except = null`, so the eater hears both. The per-use-tick eating sounds
///   go through Player.playSound, which excludes the player itself.
/// EXPECT: the eater receives exactly two sounds in the whole use: eat
///   (NEUTRAL) and burp (PLAYERS) at n+32, values in range.
/// DETECTS: missing/duplicated eat sounds for the eater, wrong categories.
#[tokio::test(start_paused = true)]
async fn eater_hears_only_completion_eat_and_burp() {
    let (_s, _a, n, ev) = use_item("bread", 1, START_FOOD, 0.0, 40).await;
    let snd = sounds(&ev);
    let names: Vec<_> = snd.iter().map(|s| (s.0, s.1.as_str(), s.2)).collect();
    assert_eq!(
        names,
        vec![
            (n + 32, "entity.generic.eat", NEUTRAL),
            (n + 32, "entity.player.burp", PLAYERS)
        ],
        "sounds: {snd:?}"
    );
    let eat = &snd[0];
    assert!(
        eat.3 == 1.0 && (0.6..=1.4).contains(&eat.4),
        "eat volume/pitch {snd:?}"
    );
    let burp = &snd[1];
    assert!(
        burp.3 == 0.5 && (0.9..1.0).contains(&burp.4),
        "burp volume/pitch {snd:?}"
    );
}
/// VANILLA: Consumable.shouldEmitParticlesAndSounds: used ticks >
///   `(int)(32 × 0.21875)` = 7 and `remaining % 4 == 0` → use ticks 9, 13, 17,
///   21, 25, 29 (remaining 24..4), plus the 16-particle burst at completion
///   (onConsume → emitParticlesAndSounds, tick 32). These use Player.playSound
///   (source PLAYERS, volume 0.5 or 1.0, pitch triangle(1.0, 0.2)), which
///   other players hear.
/// EXPECT: observer Bob receives entity.generic.eat with source PLAYERS at
///   exactly n+9, n+13, n+17, n+21, n+25, n+29, n+32.
/// DETECTS: eating with no audible chewing for others, wrong cadence.
#[tokio::test(start_paused = true)]
async fn observer_hears_chewing_cadence() {
    let (s, a, b) = setup_two().await;
    s.fixture_inventory(&a, &[(36, "bread", 1)]).await;
    s.fixture_vitals(&a, 20.0, START_FOOD, 0.0, 0.0).await;
    s.tick(2).await;
    let m = b.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    let n = s.now();
    s.tick(40).await;
    let ev = b.events_since(m);
    let snd = sounds(&ev);
    let chew: Vec<u64> = snd
        .iter()
        .filter(|s| s.1 == "entity.generic.eat" && s.2 == PLAYERS)
        .map(|s| s.0)
        .collect();
    assert_eq!(
        chew,
        [9, 13, 17, 21, 25, 29, 32].map(|k| n + k).to_vec(),
        "observer sounds: {snd:?}"
    );
    for s in snd
        .iter()
        .filter(|s| s.1 == "entity.generic.eat" && s.2 == PLAYERS)
    {
        assert!(
            (s.3 == 0.5 || s.3 == 1.0) && (0.8..=1.2).contains(&s.4),
            "chew volume/pitch {s:?}"
        );
    }
}
/// VANILLA: LivingEntity.startUsingItem sets living flag bit 1 (entity data
///   index 8) during packet handling → broadcast by the tracker in tick
///   n+1; stopUsingItem in the completion doTick (n+32) clears it → sent in
///   tick n+33.
/// EXPECT: Bob sees Alice's index-8 values [(n+1, 1), (n+33, 0)].
/// DETECTS: missing eating animation for others, flag left set.
#[tokio::test(start_paused = true)]
async fn using_flag_is_set_then_cleared_for_observers() {
    let (s, a, b) = setup_two().await;
    s.fixture_inventory(&a, &[(36, "bread", 1)]).await;
    s.fixture_vitals(&a, 20.0, START_FOOD, 0.0, 0.0).await;
    s.tick(2).await;
    let m = b.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    let n = s.now();
    s.tick(40).await;
    let ev = b.events_since(m);
    let v = meta(&ev, a.entity(), META_LIVING_FLAGS);
    assert_eq!(
        v,
        vec![(n + 1, MetaValue::Byte(1)), (n + 33, MetaValue::Byte(0))],
        "{}",
        ctx(&ev)
    );
}
/// VANILLA: LivingEntity.updatingUsingItem: if the item in the used hand is
///   no longer the same item (`ItemStack.isSameItem`), stopUsingItem() and
///   nothing is eaten. Selecting hotbar slot 1 (empty) at n+10 cancels.
/// EXPECT: no EntityEvent 9 and no SetHealth within 45 ticks; bread still in slot 36.
/// DETECTS: eating completing after switching items.
#[tokio::test(start_paused = true)]
async fn switching_slot_cancels_eating() {
    let (s, a) = setup().await;
    s.fixture_inventory(&a, &[(36, "bread", 1)]).await;
    s.fixture_vitals(&a, 20.0, START_FOOD, 0.0, 0.0).await;
    s.tick(2).await;
    let m = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    let n = s.now();
    s.tick(10).await;
    a.send(out::set_carried_item(1));
    s.tick(35).await;
    let ev = a.events_since(m);
    assert!(event9_ticks(&ev, a.entity()).is_empty(), "{}", ctx(&ev));
    assert_eq!(observed(&ev, n, 45), vec![]);
    let slot = a.st().inventory.get(36).cloned().unwrap_or_default();
    assert_eq!((slot.name(), slot.count), ("bread", 1));
}
/// VANILLA: ServerboundPlayerActionPacket RELEASE_USE_ITEM →
///   player.releaseUsingItem() → stopUsingItem (food has no releaseUsing
///   behaviour) → not eaten.
/// EXPECT: releasing at n+10 → no EntityEvent 9, no SetHealth within 45 ticks.
/// DETECTS: eating that completes regardless of release.
#[tokio::test(start_paused = true)]
async fn releasing_use_cancels_eating() {
    let (s, a) = setup().await;
    s.fixture_inventory(&a, &[(36, "bread", 1)]).await;
    s.fixture_vitals(&a, 20.0, START_FOOD, 0.0, 0.0).await;
    s.tick(2).await;
    let m = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    let n = s.now();
    s.tick(10).await;
    a.send(out::player_action(out::RELEASE_USE_ITEM, [0, 0, 0], 0, 0));
    s.tick(35).await;
    let ev = a.events_since(m);
    assert!(event9_ticks(&ev, a.entity()).is_empty(), "{}", ctx(&ev));
    assert_eq!(observed(&ev, n, 45), vec![]);
}
/// VANILLA: food never sends particle packets for eating: spawnItemParticles
///   uses Level.addParticle, which is a no-op on ServerLevel; clients draw
///   the crumbs themselves from the using flag / entity event 9.
/// EXPECT: no LevelParticles packets to the eater during and after eating.
/// DETECTS: server-side particle spam for eating.
#[tokio::test(start_paused = true)]
async fn eating_sends_no_particle_packets() {
    let (_s, _a, _n, ev) = use_item("bread", 1, START_FOOD, 0.0, 40).await;
    assert!(
        ev.of(|p| matches!(p, Cb::Particles { .. })).is_empty(),
        "{}",
        ctx(&ev)
    );
}
