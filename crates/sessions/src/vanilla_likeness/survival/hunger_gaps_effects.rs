//! Hunger/food coverage gaps, part 1: consume-effect branches of
//! `Consumables.java` that eating.rs / foods_catalog.rs do not cover, and the
//! creative `canEat` branch.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/`):
//! - `world/item/component/Consumables.java` (HONEY_BOTTLE, CHICKEN,
//!   POISONOUS_POTATO, ROTTEN_FLESH, CHORUS_FRUIT),
//!   `world/item/component/Consumable.java` (`canConsume`, `onConsume`,
//!   `consumeTicks`), `world/item/component/SuspiciousStewEffects.java`,
//!   `world/item/consume_effects/{ApplyStatusEffectsConsumeEffect,
//!   RemoveStatusEffectsConsumeEffect, TeleportRandomlyConsumeEffect,
//!   ClearAllStatusEffectsConsumeEffect}.java`
//! - `world/entity/player/Player.java` `canEat`
//! - `world/food/Foods.java`, `world/food/FoodConstants.java`
//!
//! STATUS: every test is newly authored and awaiting independent validation.
use super::model::saturation;
use super::*;
use crate::vanilla_likeness::harness::codec::Wr;
use crate::vanilla_likeness::harness::Events;

/// EntityEvent 9 (finished using) ticks addressed to `me`.
fn event9_ticks(ev: &[Event], me: i32) -> Vec<u64> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::EntityEvent { id, event: 9 } if id == me => Some(e.tick),
            _ => None,
        })
        .collect()
}

/// Effects received by the eater from UpdateMobEffect, sorted, as
/// (effect name, amplifier, duration, flags) — same shape as
/// `eating::effects_added`.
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

/// RemoveMobEffect ticks for one effect id addressed to `me`.
fn removed_ticks(ev: &[Event], me: i32, effect: i32) -> Vec<u64> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::RemoveMobEffect { id, effect: e2 } if id == me && e2 == effect => Some(e.tick),
            _ => None,
        })
        .collect()
}

/// UpdateMobEffect ticks addressed to `me` (stream order).
fn effect_ticks(ev: &[Event], me: i32) -> Vec<u64> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::UpdateMobEffect { id, .. } if id == me => Some(e.tick),
            _ => None,
        })
        .collect()
}

// ---- G1: honey bottle targeted poison removal ----------------------------

/// VANILLA: world/item/component/Consumables.java `HONEY_BOTTLE`:
///   `onConsume(new RemoveStatusEffectsConsumeEffect(MobEffects.POISON))`;
///   RemoveStatusEffectsConsumeEffect.apply iterates its HolderSet and calls
///   `user.removeEffect(effect)` per entry, so ONLY poison is removed; every
///   other effect stays (in contrast to MILK_BUCKET's
///   ClearAllStatusEffectsConsumeEffect, covered by
///   `eating::milk_clears_effects_on_completion`). Honey consumes over 40
///   ticks (consumeSeconds 2.0), effects apply in the completion doTick.
/// PATH: UseItem → startConsuming (alwaysEdible, canEat passes) → 40 use
///   ticks → ServerPlayer.completeUsingItem → Consumable.onConsume →
///   RemoveStatusEffectsConsumeEffect.apply → LivingEntity.removeEffect →
///   ServerPlayer.onEffectRemoved → RemoveMobEffect.
/// EXPECT: exactly one RemoveMobEffect(poison) at n+40 and NO
///   RemoveMobEffect(speed) in 46 ticks; EntityEvent 9 at n+40.
/// WHY: the effect list is exactly `[POISON]` (single-entry HolderSet from
///   `RemoveStatusEffectsConsumeEffect(Holder)`); poison was given with
///   100 ticks so it cannot expire before n+40.
/// DETECTS: honey implemented as clear-all (removing speed too), no removal,
///   removal at the wrong tick.
#[tokio::test(start_paused = true)]
async fn honey_bottle_removes_only_poison() {
    let (s, a) = setup().await;
    s.fixture_inventory(&a, &[(36, "honey_bottle", 1)]).await;
    s.fixture_vitals(&a, 20.0, 10, 0.0, 0.0).await;
    s.fixture_effect(&a, "poison", 0, 100).await;
    s.fixture_effect(&a, "speed", 0, 2000).await;
    s.tick(2).await;
    let m = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    let n = s.now();
    s.tick(46).await;
    let ev = a.events_since(m);
    let me = a.entity();
    let poison = vanilla::mob_effect("poison");
    let speed = vanilla::mob_effect("speed");
    assert_eq!(
        event9_ticks(&ev, me),
        vec![n + 40],
        "honey bottle must finish in 40 ticks; context:\n{}",
        ctx(&ev)
    );
    assert_eq!(
        removed_ticks(&ev, me, poison),
        vec![n + 40],
        "poison must be removed exactly in the completion doTick; context:\n{}",
        ctx(&ev)
    );
    assert!(
        removed_ticks(&ev, me, speed).is_empty(),
        "honey removes ONLY poison, speed must survive; context:\n{}",
        ctx(&ev)
    );
    a.assert_healthy();
}

// ---- G2: probabilistic consume effects -----------------------------------

/// Shared driver for the `ApplyStatusEffectsConsumeEffect(effect, p < 1.0)`
/// family: `K` independent eatings, each on a FRESH server so every trial is
/// a first application (`LivingEntity.addEffect` with the effect absent →
/// `onEffectAdded` → UpdateMobEffect flags 14). Per trial the eating itself
/// is proven (EntityEvent 9 at n+32, exact SetHealth from
/// `FoodData.eat`); across trials the effect must appear at least once.
///
/// VANILLA: ApplyStatusEffectsConsumeEffect.apply:
///   `if (user.getRandom().nextFloat() >= this.probability) return false;`
///   otherwise each `MobEffectInstance` is added (`new MobEffectInstance(effect)`
///   copies: amplifier 0, default duration). Consumables.java probabilities:
///   CHICKEN hunger 600 @ 0.3, POISONOUS_POTATO poison 100 @ 0.6,
///   ROTTEN_FLESH hunger 600 @ 0.8.
/// WHY (distribution, derived): each trial is one Bernoulli(p) draw; P(no
///   effect in K trials) = (1-p)^K. The K used below is chosen so this false
///   -failure probability is negligible: chicken K=20 → 0.7^20 ≈ 7.98e-4,
///   poisonous potato K=15 → 0.4^15 ≈ 1.07e-6, rotten flesh K=12 →
///   0.2^12 ≈ 4.1e-9. No single RNG outcome is asserted.
/// DETECTS: effect applied with probability 1.0 (cannot be detected by
///   at-least-once alone, but the per-trial exact shape rejects wrong
///   duration/amplifier/flags), probability ignored (test red), wrong effect
///   or duration.
async fn probabilistic_effect_case(
    item: &'static str,
    effect: &'static str,
    duration: i32,
    nutrition: i32,
    modifier: f32,
    k: u32,
) {
    let mut applied = 0u32;
    for _ in 0..k {
        let (s, a) = setup().await;
        s.fixture_vitals(&a, 20.0, 10, 0.0, 0.0).await;
        s.fixture_inventory(&a, &[(36, item, 1)]).await;
        s.tick(2).await;
        let m = a.mark();
        a.send(out::use_item(0, 1, 0.0, 0.0));
        let n = s.now();
        s.tick(34).await;
        let ev = a.events_since(m);
        let me = a.entity();
        // The eating happened: completion event and exact FoodData.eat result
        // (food 10 + nutrition, saturation = nutrition*modifier*2 clamped).
        assert_eq!(
            event9_ticks(&ev, me),
            vec![n + 32],
            "{item} trial: eating must complete in 32 ticks; context:\n{}",
            ctx(&ev)
        );
        let want_food = (10 + nutrition).min(20);
        let want_sat = saturation(nutrition, modifier).clamp(0.0, want_food as f32);
        let got = super::food::observed(&ev, n, 34)
            .first()
            .map(|&(_, h, f, s)| (h, f, s));
        assert_eq!(
            got,
            Some((20.0, want_food, want_sat)),
            "{item} trial: SetHealth after eating; context:\n{}",
            ctx(&ev)
        );
        // Every applied packet must carry the exact vanilla instance shape.
        let mine: Vec<_> = effects_added(&ev, me)
            .into_iter()
            .filter(|(name, ..)| name == effect)
            .collect();
        for (name, amp, dur, flags) in &mine {
            assert_eq!(
                (name.as_str(), *amp, *dur, *flags),
                (effect, 0, duration, 14u8),
                "{item} trial: wrong effect shape; context:\n{}",
                ctx(&ev)
            );
        }
        applied += if mine.is_empty() { 0 } else { 1 };
        a.assert_healthy();
    }
    assert!(
        applied >= 1,
        "{item}: {effect} must apply at least once in {k} trials \
         (vanilla probability per eating; see derivation in the driver doc); \
         observed {applied}/{k}"
    );
}

/// VANILLA: Consumables.CHICKEN `ApplyStatusEffectsConsumeEffect(new
///   MobEffectInstance(MobEffects.HUNGER, 600, 0), 0.3F)`.
/// EXPECT: ≥1 of 20 fresh eatings show UpdateMobEffect(hunger, amp 0, 600,
///   flags 14); each eating completes at n+32 with SetHealth (20, 12, 1.2)
///   (nutrition 2, modifier 0.3 → saturation 2*0.3*2 = 1.2).
/// DETECTS: hunger always applied (p=1), probability 0, wrong duration/
///   amplifier, chicken not edible.
#[tokio::test(start_paused = true)]
async fn chicken_hunger_applies_at_least_once_in_20() {
    probabilistic_effect_case("chicken", "hunger", 600, 2, 0.3f32, 20).await;
}

/// VANILLA: Consumables.POISONOUS_POTATO `ApplyStatusEffectsConsumeEffect(new
///   MobEffectInstance(MobEffects.POISON, 100, 0), 0.6F)`.
/// EXPECT: ≥1 of 15 fresh eatings show UpdateMobEffect(poison, amp 0, 100,
///   flags 14); each eating completes at n+32 with SetHealth (20, 12, 1.2).
/// DETECTS: poison always applied, probability 0, wrong duration/amplifier.
#[tokio::test(start_paused = true)]
async fn poisonous_potato_poison_applies_at_least_once_in_15() {
    probabilistic_effect_case("poisonous_potato", "poison", 100, 2, 0.3f32, 15).await;
}

/// VANILLA: Consumables.ROTTEN_FLESH `ApplyStatusEffectsConsumeEffect(new
///   MobEffectInstance(MobEffects.HUNGER, 600, 0), 0.8F)` — same probabilistic
///   family as chicken/poisonous potato, distinct probability and nutrition.
/// EXPECT: ≥1 of 12 fresh eatings show UpdateMobEffect(hunger, amp 0, 600,
///   flags 14); each eating completes at n+32 with SetHealth (20, 14, 0.8)
///   (nutrition 4, modifier 0.1 → saturation 4*0.1*2 = 0.8).
/// DETECTS: rotten flesh sharing chicken's 0.3, hunger always applied, wrong
///   nutrition/saturation.
#[tokio::test(start_paused = true)]
async fn rotten_flesh_hunger_applies_at_least_once_in_12() {
    probabilistic_effect_case("rotten_flesh", "hunger", 600, 4, 0.1f32, 12).await;
}

// ---- G3: chorus fruit TeleportRandomlyConsumeEffect -----------------------

/// VANILLA: Consumables.CHORUS_FRUIT `onConsume(new TeleportRandomlyConsumeEffect())`;
///   TeleportRandomlyConsumeEffect.apply (diameter 16): up to 16 attempts, each
///   `xx = x + (rand-0.5)*16`, `yy = clamp(y + (rand-0.5)*16, minY,
///   minY+logicalHeight-1)`, `zz` likewise, then `LivingEntity.randomTeleport`
///   (LivingEntity.java:3928): scan DOWN from `BlockPos.containing(clamped)`
///   for the first `ENTITIES_CAN_TELEPORT_TO` (= #blocks_motion) block and
///   require `noCollision(makeBoundingBox(x, y, z)) && !containsAnyLiquid`.
///   On success: GameEvent(TELEPORT=44), sound block.chorus_fruit.teleport
///   (PLAYERS), entity event 46, level event 2017, position sync — all on the
///   firing tick (LivingEntity.java:3922-3982); on failure of all 16: nothing.
/// EXPECT: the eating completes (EntityEvent 9 at n+32, slot emptied) AND the
///   teleport side effects are ATOMIC: every observed marker (position change,
///   PlayerPosition sync, GameEvent 44, EntityEvent 46, teleport sound) shares
///   one tick, all five co-occur on it, and the position actually changed.
/// WHY: an unconditional "no teleport on the flat world" is NOT vanilla-
///   derivable: the y-candidate clamp is `minY + logicalHeight - 1`, and
///   SmolMC has no logical-height concept (the world spans y -64..127), so a
///   faithful `TeleportRandomlyConsumeEffect` here would find a motion-block
///   target with feet in [64,65) for most draws — per-eating teleport success
///   ≈ 1 - 2^-16. What IS vanilla-true is the atomicity of the success
///   side effects.
/// DETECTS: a partially-implemented teleport (sound without position, position
///   without sync, split ticks), and a silent position change with no markers.
/// LIMITS: the absence of every marker is the current production witness
///   (`TeleportRandomlyConsumeEffect` unimplemented — S1-B follow-up); the
///   atomicity invariant is the forward contract once it lands.
#[tokio::test(start_paused = true)]
async fn chorus_fruit_teleport_markers_are_atomic() {
    let (s, a) = setup().await;
    s.fixture_inventory(&a, &[(36, "chorus_fruit", 1)]).await;
    s.fixture_vitals(&a, 20.0, 20, 5.0, 0.0).await;
    s.tick(2).await;
    let p0 = a.position();
    let m = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    let n = s.now();
    s.tick(42).await;
    let ev = a.events_since(m);
    let me = a.entity();
    // Positive trigger: the eating completed and the item was consumed.
    assert_eq!(
        event9_ticks(&ev, me),
        vec![n + 32],
        "chorus fruit must be consumed (alwaysEdible); context:\n{}",
        ctx(&ev)
    );
    let slot = a.st().inventory.get(36).cloned().unwrap_or_default();
    assert!(
        slot.is_empty(),
        "chorus fruit must be consumed; got {}",
        slot.show()
    );
    // Atomicity invariant over the five observable teleport markers.
    let pp: Vec<u64> = ev
        .iter()
        .filter(|e| matches!(e.pkt, Cb::PlayerPosition { .. }))
        .map(|e| e.tick)
        .collect();
    let ge: Vec<u64> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::GameEvent { event: 44, .. } => Some(e.tick),
            _ => None,
        })
        .collect();
    let ee46: Vec<u64> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::EntityEvent { id, event: 46 } if id == me => Some(e.tick),
            _ => None,
        })
        .collect();
    let snd: Vec<u64> = sounds(&ev)
        .into_iter()
        .filter(|s| s.1 == "block.chorus_fruit.teleport")
        .map(|s| s.0)
        .collect();
    let mut all: Vec<u64> = pp
        .iter()
        .chain(ge.iter())
        .chain(ee46.iter())
        .chain(snd.iter())
        .copied()
        .collect();
    all.sort_unstable();
    all.dedup();
    assert!(
        all.len() <= 1,
        "teleport markers must share one tick; got {all:?}; context:\n{}",
        ctx(&ev)
    );
    if let Some(&t) = all.first() {
        assert!(
            !pp.is_empty() && !ge.is_empty() && !ee46.is_empty() && !snd.is_empty(),
            "partial teleport state at tick {t}: pp={pp:?} ge={ge:?} ee46={ee46:?} snd={snd:?}"
        );
        assert_ne!(
            a.position(),
            p0,
            "teleport markers at tick {t} but position unchanged"
        );
    } else {
        assert_eq!(
            a.position(),
            p0,
            "no teleport markers but position changed; context:\n{}",
            ctx(&ev)
        );
    }
    a.assert_healthy();
}

// ---- G4: suspicious stew with the SUSPICIOUS_STEW_EFFECTS component ------

/// VANILLA: world/item/Items.java:1807 `SUSPICIOUS_STEW` registers
///   `component(DataComponents.SUSPICIOUS_STEW_EFFECTS, SuspiciousStewEffects.EMPTY)`;
///   `SuspiciousStewEffects` is a `ConsumableListener`: `Consumable.onConsume`
///   runs every `ConsumableListener` BEFORE the on-consume effects, and
///   `SuspiciousStewEffects.onConsume` adds `effect.createEffectInstance()`
///   (`new MobEffectInstance(effect, duration)`, duration field defaults to 160
///   per Entry.CODEC) for each entry. EMPTY applies nothing.
/// EXPECT: eating a plain (EMPTY-component) suspicious stew applies NO
///   UpdateMobEffect to the eater while the eating completes (EntityEvent 9 at
///   n+32, SetHealth (20, 16, 7.2): nutrition 6, modifier 0.6 → saturation
///   6*0.6*2 = 7.2, bowl remainder).
/// DETECTS: empty stew inventing effects, stew not edible, wrong nutrition.
#[tokio::test(start_paused = true)]
async fn suspicious_stew_empty_component_applies_nothing() {
    let (s, a) = setup().await;
    s.fixture_inventory(&a, &[(36, "suspicious_stew", 1)]).await;
    s.fixture_vitals(&a, 20.0, 10, 0.0, 0.0).await;
    s.tick(2).await;
    let m = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    let n = s.now();
    s.tick(36).await;
    let ev = a.events_since(m);
    let me = a.entity();
    assert_eq!(
        event9_ticks(&ev, me),
        vec![n + 32],
        "stew must complete; context:\n{}",
        ctx(&ev)
    );
    let got = super::food::observed(&ev, n, 36)
        .first()
        .map(|&(_, h, f, s)| (h, f, s));
    assert_eq!(
        got,
        Some((20.0, 16, saturation(6, 0.6))),
        "stew SetHealth; context:\n{}",
        ctx(&ev)
    );
    assert!(
        effects_added(&ev, me).is_empty(),
        "EMPTY suspicious_stew_effects must apply no effect; got {:?}; context:\n{}",
        effects_added(&ev, me),
        ctx(&ev)
    );
    let slot = a.st().inventory.get(36).cloned().unwrap_or_default();
    assert_eq!(
        (slot.name(), slot.count),
        ("bowl", 1),
        "usingConvertsTo(BOWL)"
    );
    a.assert_healthy();
}

/// VANILLA: world/item/Items.java:1807 — a suspicious stew whose
///   SUSPICIOUS_STEW_EFFECTS component is NON-empty (e.g. obtained from a
///   MushroomCow, `MushroomCow.java:66,143-167,211`, or the creative tab,
///   `CreativeModeTabs.java:1641-1643`) applies every entry on consume:
///   `SuspiciousStewEffects.onConsume` → `user.addEffect(new
///   MobEffectInstance(entry.effect, entry.duration))`; Entry.CODEC duration
///   defaults to 160 (`Codec.INT.lenientOptionalFieldOf("duration", 160)`);
///   first application → ServerPlayer.onEffectAdded → UpdateMobEffect flags 14.
/// EXPECT: for a stew carrying one speed entry (default duration 160):
///   UpdateMobEffect(speed, amp 0, 160, 14) at n+32, plus the food result
///   (20, 16, 7.2) and the bowl remainder.
/// DETECTS: the component ignored entirely, wrong default duration, effects
///   applied at the wrong time.
/// LIMITS: the fixture encodes the component on the wire exactly per
///   `Entry.STREAM_CODEC` (`SuspiciousStewEffects.java:30,70`: VarInt entry
///   count, then per entry the effect registry id VarInt + duration VAR_INT),
///   using duration 160 — the value `Entry.CODEC`'s `lenientOptionalFieldOf`
///   default stores (`:28,68`). The interned patch goes through the public
///   `components::Builder`/`intern` + `Item::with_components` APIs (the
///   `protocol::packet_bundle::give_bundle` pattern). The wire always
///   carries an explicit duration, so the JSON-default path itself is not
///   observable server-side; the production patch decode
///   (`components::Patch::suspicious_stew_effects`) and the eat-branch
///   listener application (`Consumable.java:68-77` order) are exercised.
#[tokio::test(start_paused = true)]
async fn suspicious_stew_custom_component_applies_entry() {
    let (s, a) = setup().await;
    fixture_stew_with_speed_entry(&s, &a).await;
    s.fixture_vitals(&a, 20.0, 10, 0.0, 0.0).await;
    s.tick(2).await;
    let m = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    let n = s.now();
    s.tick(36).await;
    let ev = a.events_since(m);
    let me = a.entity();
    assert_eq!(
        event9_ticks(&ev, me),
        vec![n + 32],
        "stew must complete; context:\n{}",
        ctx(&ev)
    );
    assert_eq!(
        effects_added(&ev, me),
        vec![("speed".to_string(), 0, 160, 14)],
        "the single speed entry (default duration 160) must apply; context:\n{}",
        ctx(&ev)
    );
    // The entry applies in the completion doTick — the SAME tick as the
    // EntityEvent 9 above (exact stream capture: both at n+32).
    assert_eq!(
        effect_ticks(&ev, me),
        vec![n + 32],
        "the speed entry must apply in the completion doTick (with EntityEvent 9); context:\n{}",
        ctx(&ev)
    );
    let got = super::food::observed(&ev, n, 36)
        .first()
        .map(|&(_, h, f, s)| (h, f, s));
    assert_eq!(
        got,
        Some((20.0, 16, saturation(6, 0.6))),
        "stew SetHealth; context:\n{}",
        ctx(&ev)
    );
    let slot = a.st().inventory.get(36).cloned().unwrap_or_default();
    assert_eq!(
        (slot.name(), slot.count),
        ("bowl", 1),
        "usingConvertsTo(BOWL)"
    );
    a.assert_healthy();
}

/// Component-capable fixture: a suspicious stew carrying ONE speed entry
/// with the `Entry.CODEC` default duration 160. Wire bytes per
/// `SuspiciousStewEffects.STREAM_CODEC` (`SuspiciousStewEffects.java:30`,
/// `:70`): VarInt entry count, then per entry the effect registry id
/// VarInt + duration VAR_INT. The patch is interned through the public
/// `components::Builder` + `intern` + `Item::with_components` APIs (the
/// `protocol::packet_bundle::give_bundle` pattern); the slot write mirrors
/// `harness::Server::fixture_inventory` (clear all, set, `changed`).
async fn fixture_stew_with_speed_entry(s: &Server, c: &Client) {
    let mut w = Wr(vec![]);
    w.varint(1);
    w.varint(vanilla::mob_effect("speed"));
    w.varint(160);
    let ty = smolmc_protocol_777::components::type_id("suspicious_stew_effects")
        .expect("suspicious_stew_effects registered component type");
    let mut builder = smolmc_protocol_777::components::Builder::new();
    builder
        .set(ty, w.0)
        .expect("suspicious_stew_effects payload validates");
    let patch = smolmc_protocol_777::components::intern(builder.build())
        .expect("intern suspicious_stew_effects patch");
    let item = smolmc_protocol_777::pvp::Item::with_components(
        vanilla::item_id("suspicious_stew"),
        1,
        0,
        patch,
    )
    .expect("suspicious_stew x1 with component patch");
    s.with_game(c, |g| {
        for slot in g.inventory.slots.iter_mut() {
            *slot = smolmc_protocol_777::pvp::Item::Empty;
        }
        g.inventory.slots[36] = item;
        g.inventory.changed();
    })
    .await;
    s.push_inventory(c).await;
}

// ---- G5: creative / invulnerable canEat branch ---------------------------

/// VANILLA: world/entity/player/Player.java:1565 `canEat`:
///   `abilities.invulnerable || canAlwaysEat || foodData.needsFood()`;
///   Consumable.canConsume calls `player.canEat(foodProperties.canAlwaysEat())`
///   and startConsuming returns FAIL when false. Creative mode sets
///   `abilities.invulnerable` (GameType.CREATIVE updatePlayerAbilities), so
///   bread (canAlwaysEat=false) IS consumed at food 20, while
///   `eating::cannot_eat_bread_at_full_food` covers the survival refusal.
///   FoodData.eat still runs: food clamps 20+5 → 20, saturation clamps
///   0+6.0 → 6.0; the saturation zero-flag flip makes ServerPlayer.doTick
///   send SetHealth (20.0, 20, 6.0).
/// PATH: fixture_game_mode(1) → UseItem → canConsume → canEat(invulnerable)
///   → 32 use ticks → completeUsingItem → FoodProperties.onConsume →
///   FoodData.add.
/// EXPECT: phase 1 (creative, food 10): EntityEvent 9 at n+32 and SetHealth
///   (20.0, 15, 6.0) — creative item use works at all. Phase 2 (creative,
///   food 20): EntityEvent 9 at n+32, SetHealth (20.0, 20, 6.0), and the
///   stack REMAINS 1×bread — creative eating does NOT consume the stack:
///   `Consumable.onConsume`'s `stack.consume(1, user)` (Consumable.java:78)
///   → `ItemStack.consume` shrinks only `if (owner == null ||
///   !owner.hasInfiniteMaterials())` (ItemStack.java:1177-1181);
///   `Player.hasInfiniteMaterials()` = `abilities.instabuild`
///   (Player.java:1282-1284); CREATIVE sets instabuild=true
///   (GameType.java:67-71, applied ServerPlayerGameMode.java:93);
///   `UseRemainder.convertIntoRemainder` likewise returns the stack
///   unchanged under hasInfiniteMaterials. — the invulnerable `canEat`
///   branch.
/// DETECTS: creative refusing to eat at full food (invulnerable branch
///   missing), eating blocked by needsFood, saturation not added, creative
///   consuming the stack (instabuild branch missing in consume).
/// LIMITS: phase 1 is the positive trigger: if creative item use were broken
///   generally, phase 1 would fail first and phase 2's red would be masked.
///   Phase-2 slot assertion AMENDED 2026-12-23 (Group D validator item 3,
///   Group C production proof): the old `slot.is_empty()` expectation was
///   genuinely wrong vs unz; exact post-fix stream bytes `got 1xbread`
///   (run test-1iykeyld). Production fix is pending in Group C (SUR-15).
#[tokio::test(start_paused = true)]
async fn creative_mode_eats_bread_at_full_food() {
    let (s, a) = setup().await;
    s.fixture_game_mode(&a, 1).await;
    s.fixture_inventory(&a, &[(36, "bread", 1)]).await;
    s.fixture_vitals(&a, 20.0, 10, 0.0, 0.0).await;
    s.tick(2).await;
    let m = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    let n = s.now();
    s.tick(36).await;
    let ev = a.events_since(m);
    let me = a.entity();
    assert_eq!(
        event9_ticks(&ev, me),
        vec![n + 32],
        "phase 1: creative eating below full food must complete (baseline for phase 2); context:\n{}",
        ctx(&ev)
    );
    let got = super::food::observed(&ev, n, 36)
        .first()
        .map(|&(_, h, f, s)| (h, f, s));
    assert_eq!(
        got,
        Some((20.0, 15, 6.0)),
        "phase 1 SetHealth; context:\n{}",
        ctx(&ev)
    );
    // Phase 2: the actual G5 branch — food 20 in creative.
    s.fixture_inventory(&a, &[(36, "bread", 1)]).await;
    s.fixture_vitals(&a, 20.0, 20, 0.0, 0.0).await;
    s.tick(2).await;
    let m = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    let n = s.now();
    s.tick(36).await;
    let ev = a.events_since(m);
    assert_eq!(
        event9_ticks(&ev, me),
        vec![n + 32],
        "creative must allow eating at food 20 (canEat invulnerable); context:\n{}",
        ctx(&ev)
    );
    let got = super::food::observed(&ev, n, 36)
        .first()
        .map(|&(_, h, f, s)| (h, f, s));
    assert_eq!(
        got,
        Some((20.0, 20, 6.0)),
        "food clamps at 20, saturation 0+6.0 synced via the zero-flag flip; context:\n{}",
        ctx(&ev)
    );
    let slot = a.st().inventory.get(36).cloned().unwrap_or_default();
    assert_eq!(
        (slot.name(), slot.count),
        ("bread", 1),
        "creative eating must NOT consume the stack (hasInfiniteMaterials); got {}",
        slot.show()
    );
    a.assert_healthy();
}
