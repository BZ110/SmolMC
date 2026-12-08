//! Thrown tridents against players: Channeling under each weather and
//! cover, the target's damage window, and a raised shield. Awaiting
//! independent validation.

use super::edge_proj_support::{
    TARGET, bystander, damage_type, draw_release, exact_off, exact_on, relocate,
};
use super::edge_proj2_support::*;
use super::pvp_layers::{equip_enchantment, prepare};
use super::pvp_support::{added, living_flags, op_command, send_exact, settle_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const FAR: [f64; 3] = [6.5, 64.0, 0.5];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Sky {
    /// `/weather thunder`, open sky: lightning.
    Thunder,
    /// `/weather rain`: raining but not thundering.
    Rain,
    /// Clear weather.
    Clear,
    /// Thunder, but a stone block 3 above the target's head.
    Roofed,
}

/// VANILLA: data/minecraft/enchantment/channeling.json `post_attack`
///   (affected victim, enchanted attacker; requires `weather_check
///   thundering`, the victim (`this`) at a location that `can_see_sky`, and
///   a trident as direct attacker; effects `summon_entity lightning_bolt`
///   and `play_sound item.trident.thunder` volume 5, pitch 1);
///   ThrownTrident.onHitEntity (post-attack effects only when the hurt
///   succeeded); SummonEntityEffect.apply (spawn at the block, then
///   `snapTo` the victim position; cause = the thrower); PlaySoundEffect
///   (at the victim position, the victim's sound source PLAYERS);
///   WeatherCheck.test → Level.isThundering (`thunderLevel * rainLevel >
///   0.9`); ServerLevel.advanceWeatherCycle (both levels +0.01 per tick, so
///   95 ticks after `/weather thunder`); WeatherCommand (`rain`: raining
///   only); LightningBolt.tick (from its first tick `thunderHit` on every
///   entity within 3 blocks); Entity.thunderHit (5 lightning damage);
///   LivingEntity.hurtServer (inside the trident's 20-tick window: 5 <=
///   lastHurt 8 is rejected).
/// PATH: exact driver; Channeling trident thrown at a target at x 6.5
///   (hit on trident tick 3), weather set 120 ticks earlier.
/// EXPECT: thunder and open sky: exactly one lightning_bolt AddEntity at
///   the target's feet (6.5, 64, 0.5) and one item.trident.thunder sound
///   there (PLAYERS, volume 5, pitch 1); the target stays at 12 through the
///   bolt's first strikes (two ticks after the hit). Rain, clear weather,
///   or a roof: no bolt and no thunder sound, health 12.
/// DETECTS: Channeling in any rain, ignoring cover, missing lightning or
///   sound, lightning damage bypassing the trident's damage window.
/// LIMITS: the bolt's later flashes are random (`random.nextInt(10)`) and
///   may land after the window, so health is asserted only two ticks after
///   the hit; the thrower is 6 blocks away, outside the 3-block strike box.
async fn channeling(b: &Backend, sky: Sky) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "trident", 1)], &[]).await;
    equip_enchantment(b, &a, "channeling", 1).await;
    relocate(b, &d, TARGET, FAR, YAW_NEG_X).await;
    if sky == Sky::Roofed {
        b.set_block([6, 67, 0], "stone", &[]).await;
        b.tick_bulk(2).await;
        assert_eq!(
            a.st().block([6, 67, 0]),
            Some(vanilla::default_state("stone")),
            "PRECONDITION roof"
        );
    }
    match sky {
        Sky::Thunder | Sky::Roofed => weather(b, &a, "thunder", 120).await,
        Sky::Rain => weather(b, &a, "rain", 120).await,
        Sky::Clear => weather(b, &a, "clear", 5).await,
    }
    let bounds = trident_bounds(FAR, 0);
    let am = a.mark();
    let dm = d.mark();
    exact_on(b).await;
    let flags = draw_release(b, &a, &d, 15, YAW_POS_X, 0.0).await;
    ticks_exact(b, u64::from(bounds.hit_tick) + 2).await;
    settle_exact(b).await;
    exact_off(b).await;
    assert_eq!(flags & 1, 1, "PRECONDITION trident in use before release");
    let ae = a.events_since(am);
    let de = d.events_since(dm);
    let thrown = added(&ae, "trident");
    assert_eq!(thrown.len(), 1, "one thrown trident:\n{}", quiet(&ae));
    let ty = damage_type(&d, "trident");
    assert_eq!(
        damage_events(&de, d.entity()).first().copied(),
        Some((ty, a.entity(), thrown[0].0, None)),
        "the trident's DamageEvent comes first"
    );
    assert_health(
        &d,
        12.0,
        "trident 8; lightning 5 inside the window is rejected",
    );
    let bolts = added_at(&ae, "lightning_bolt");
    let thunder: Vec<Snd> = sounds(&ae)
        .into_iter()
        .filter(|s| s.name == "item.trident.thunder")
        .collect();
    if sky == Sky::Thunder {
        assert_eq!(bolts.len(), 1, "one channeled bolt:\n{}", quiet(&ae));
        assert_eq!(bolts[0].1, FAR, "bolt at the victim's feet");
        assert_eq!(thunder.len(), 1, "one thunder sound: {thunder:?}");
        let s = &thunder[0];
        assert_eq!(
            (s.pos, s.source, s.volume, s.pitch),
            (sound_pos(FAR), SRC_PLAYERS, 5.0, 1.0),
            "thunder sound at the victim"
        );
    } else {
        assert!(
            bolts.is_empty(),
            "no lightning for {sky:?}:\n{}",
            quiet(&ae)
        );
        assert!(thunder.is_empty(), "no thunder sound for {sky:?}");
    }
    a.assert_healthy();
    d.assert_healthy();
}

/// The melee attacker's spot: two blocks from the target, off the throw line.
const C_AT: [f64; 3] = [2.5, 64.0, 2.5];

/// VANILLA: LivingEntity.hurtServer (inside the window, `invulnerableTime >
///   10`: `damage <= lastHurt` returns false, otherwise `actuallyHurt(damage
///   - lastHurt)` without a DamageEvent); ThrownTrident.onHitEntity (8.0;
///   `projectileReceivesSideEffectsOnHit` is true for players whether or
///   not the hurt succeeded: TRIDENT_HIT sound and deflect either way);
///   MinecraftServer.tickChildren (the trident ticks before player
///   connections, so a melee hit handled in the same packet gap leaves the
///   window at 20); Items IRON_SWORD (1 + 3 + 2 = 6), NETHERITE_SWORD
///   (1 + 3 + 4 = 8), TRIDENT melee (1 + 8 = 9, TridentItem.
///   createAttributes); TridentItem.releaseUsing (power 2.5: the trident
///   crosses x 2.2 on its first tick).
/// PATH: exact driver; C at (2.5, 64, 2.5) hits the target at B_POS in the
///   same packet gap as A's trident release; the trident hits next tick.
/// EXPECT: health `20 - max(melee, 8)`: iron 6 -> the trident adds the
///   difference 2 (12); netherite 8 -> rejected (12); trident melee 9 ->
///   rejected (11). Only C's DamageEvent is broadcast; the trident's hit
///   sound plays in every case.
/// DETECTS: tridents bypassing the window, applying full damage inside it,
///   a DamageEvent for a difference hit, a silent rejected trident.
async fn window(b: &Backend, weapon: &str, melee: f32) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "trident", 1)], &[]).await;
    let c = bystander(b, C_AT, 180.0, &[(HOTBAR0, weapon, 1)]).await;
    exact_on(b).await;
    send_exact(
        b,
        &a,
        vec![out::use_item(0, 1, YAW_POS_X, 0.0), out::client_tick_end()],
    )
    .await;
    ticks_exact(b, 15).await;
    let using = living_flags(&d, a.entity());
    let am = a.mark();
    let dm = d.mark();
    send_exact(b, &c, vec![out::attack(d.entity()), out::client_tick_end()]).await;
    send_exact(
        b,
        &a,
        vec![
            out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
            out::client_tick_end(),
        ],
    )
    .await;
    ticks_exact(b, 3).await;
    settle_exact(b).await;
    exact_off(b).await;
    assert_eq!(using & 1, 1, "PRECONDITION trident in use before release");
    let ae = a.events_since(am);
    let de = d.events_since(dm);
    assert_eq!(
        added(&ae, "trident").len(),
        1,
        "one thrown trident:\n{}",
        quiet(&ae)
    );
    let attack = player_attack_type(&d);
    assert_eq!(
        damage_events(&de, d.entity()),
        vec![(attack, c.entity(), c.entity(), None)],
        "only the melee hit broadcasts a DamageEvent:\n{}",
        quiet(&de)
    );
    assert_health(
        &d,
        20.0 - melee.max(8.0),
        &format!("{weapon} ({melee}) then the trident (8) inside the window"),
    );
    assert!(
        has_sound(&ae, "item.trident.hit"),
        "the trident's hit sound plays either way:\n{}",
        quiet(&ae)
    );
    a.assert_healthy();
    d.assert_healthy();
    c.assert_healthy();
}

/// VANILLA: LivingEntity.applyItemBlocking (trident from the front within
///   the shield's 90 degree arc; `damage_type/trident` is not in
///   `#bypasses_shield`); Items.SHIELD BlocksAttacks (ItemDamageFunction(3,
///   1, 1): wear `floor(1 + 8)` = 9); LivingEntity.hurtServer (fully
///   blocked: block sound, no DamageEvent, returns false);
///   ThrownTrident.onHitEntity (hit sound and REVERSE deflection even when
///   the hurt failed; `dealtDamage` set before the hurt).
/// PATH: the target raises an offhand shield towards A for 10 ticks; A
///   throws a trident from 2 blocks.
/// EXPECT: health 20, shield damage exactly 9, item.shield.block and
///   item.trident.hit sounds, no DamageEvent, the trident's first motion
///   after the hit points back towards A (x < 0).
/// DETECTS: tridents ignoring shields, approximate shield wear, consuming
///   the trident on a block.
async fn shielded(b: &Backend) {
    let (a, d) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "trident", 1)],
        &[(OFFHAND, "shield", 1)],
    )
    .await;
    d.send_all(vec![
        out::use_item(1, 1, YAW_NEG_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(10).await;
    assert_eq!(
        living_flags(&a, d.entity()) & 3,
        3,
        "PRECONDITION offhand shield raised"
    );
    a.send_all(vec![
        out::use_item(0, 1, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(15).await;
    let am = a.mark();
    let dm = d.mark();
    a.send_all(vec![
        out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    for _ in 0..4 {
        b.tick(1).await;
    }
    let ae = a.events_since(am);
    let de = d.events_since(dm);
    let thrown = added(&ae, "trident");
    assert_eq!(thrown.len(), 1, "one thrown trident:\n{}", quiet(&ae));
    assert_health(&d, 20.0, "a front shield blocks the whole trident");
    assert!(
        damage_events(&de, d.entity()).is_empty(),
        "no DamageEvent for a blocked trident:\n{}",
        quiet(&de)
    );
    assert!(
        has_sound(&de, "item.shield.block"),
        "shield block sound:\n{}",
        quiet(&de)
    );
    assert!(
        has_sound(&ae, "item.trident.hit"),
        "trident hit sound:\n{}",
        quiet(&ae)
    );
    let deflected = motions(&ae, thrown[0].0);
    assert!(
        deflected.first().is_some_and(|m| m[0] < 0.0),
        "the blocked trident is reversed: {deflected:?}"
    );
    b.refresh_inventory(&d).await;
    assert_eq!(
        slot_damage(&d, OFFHAND),
        Some(9),
        "shield wear floor(1 + 8): {}",
        slot_show(&d, OFFHAND)
    );
    a.assert_healthy();
    d.assert_healthy();
}

/// `ServerLevel.advanceWeatherCycle` level after `k` ramp steps from 0:
/// `level = clamp(level + 0.01F, 0, 1)` in float arithmetic.
fn ramp(k: u32) -> f32 {
    let mut v = 0.0f32;
    for _ in 0..k {
        v = (v + 0.01f32).clamp(0.0, 1.0);
    }
    v
}

/// Ramp steps of every THUNDER_LEVEL_CHANGE (`ClientboundGameEventPacket`
/// type 8) in `events`, matched bit-exactly against `ramp`.
fn thunder_steps(events: &[Event]) -> Vec<u32> {
    events
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::GameEvent { event: 8, param } => Some(
                (0..=100)
                    .find(|k| ramp(*k).to_bits() == param.to_bits())
                    .unwrap_or_else(|| panic!("thunder level {param} is not on the ramp from 0")),
            ),
            _ => None,
        })
        .collect()
}

/// VANILLA: ServerLevel.advanceWeatherCycle (in the level tick before the
///   entities: `thunderLevel` and `rainLevel` each `+0.01F` per tick while
///   `/weather thunder` holds, clamped, and broadcast as
///   `ClientboundGameEventPacket` THUNDER_LEVEL_CHANGE (8) /
///   RAIN_LEVEL_CHANGE (7) whenever they change); Level.isThundering
///   (`(double) getThunderLevel(1.0F) > 0.9D`, `getThunderLevel(1) =
///   lerp(1, o, thunder) * lerp(1, o, rain)`; the lerp returns the new
///   level exactly, so after `k` steps the test is `ramp(k)^2 > 0.9`: k 94
///   gives 0.8836, k 95 gives 0.9025); channeling.json `post_attack`
///   (`weather_check thundering`); TickRateManager.runsNormally (no ramp
///   while frozen, so the ramp starts with the exact driver).
/// PATH: `/weather thunder` from clear weather while the stock server is
///   frozen, then the exact driver observes the ramp packets and starts a
///   15-tick Channeling trident draw so the trident (hit on its tick 3)
///   hits the target at x 6.5 on ramp step 94 or 95.
/// EXPECT: PRECONDITION the first ramp packet is step 1 and the tick of
///   the trident's DamageEvent carries the planned step; step 95: one
///   lightning_bolt at the target's feet and one item.trident.thunder;
///   step 94: neither. Health 12 either way.
/// DETECTS: Channeling as soon as `/weather thunder` runs, any other
///   threshold than `thunder * rain > 0.9`, checking only the thunder level.
/// LIMITS: one tick on each side of the threshold; open sky.
async fn channeling_threshold(b: &Backend, step: u32) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "trident", 1)], &[]).await;
    equip_enchantment(b, &a, "channeling", 1).await;
    relocate(b, &d, TARGET, FAR, YAW_NEG_X).await;
    let bounds = trident_bounds(FAR, 0);
    assert_eq!(bounds.hit_tick, 3, "test design: hit on trident tick 3");
    let draw = 15;
    let start = step - draw - bounds.hit_tick;
    let am = a.mark();
    let dm = d.mark();
    op_command(
        b,
        &a,
        "weather thunder",
        "weather",
        "commands.weather.set.thunder",
    )
    .await;
    exact_on(b).await;
    let mut driven = 0;
    loop {
        let seen = thunder_steps(&a.events_since(am));
        if let Some(first) = seen.first() {
            assert_eq!(
                *first, 1,
                "PRECONDITION the thunder ramp starts from clear weather: {seen:?}"
            );
        }
        match seen.last() {
            Some(&last) if last == start => break,
            Some(&last) => assert!(
                last < start,
                "test design: missed ramp step {start} (at {last})"
            ),
            None => {}
        }
        driven += 1;
        assert!(
            driven <= u64::from(start) + 5,
            "no thunder ramp after {driven} ticks: {seen:?}"
        );
        ticks_exact(b, 1).await;
        settle_exact(b).await;
    }
    let flags = draw_release(b, &a, &d, draw.into(), YAW_POS_X, 0.0).await;
    let ticks = per_tick(b, &a, u64::from(bounds.hit_tick) + 2).await;
    exact_off(b).await;
    assert_eq!(flags & 1, 1, "PRECONDITION trident in use before release");
    let ae = a.events_since(am);
    let de = d.events_since(dm);
    let thrown = added(&ae, "trident");
    assert_eq!(thrown.len(), 1, "one thrown trident:\n{}", quiet(&ae));
    let hit = ticks
        .iter()
        .position(|ev| !damage_events(ev, d.entity()).is_empty())
        .unwrap_or_else(|| panic!("the trident never hit:\n{}", quiet(&ae)));
    assert_eq!(
        thunder_steps(&ticks[hit]),
        vec![step],
        "PRECONDITION the hit tick runs on ramp step {step}"
    );
    assert_eq!(
        damage_events(&de, d.entity()).first().map(|e| e.0),
        Some(damage_type(&d, "trident")),
        "the trident's DamageEvent comes first"
    );
    assert_health(
        &d,
        12.0,
        "trident 8; any lightning inside the window is rejected",
    );
    let bolts = added_at(&ae, "lightning_bolt");
    let thunder = sounds(&ae)
        .into_iter()
        .filter(|s| s.name == "item.trident.thunder")
        .count();
    let product = f64::from(ramp(step) * ramp(step));
    if product > 0.9 {
        assert_eq!(
            bolts.len(),
            1,
            "one channeled bolt at thunder level {product}:\n{}",
            quiet(&ae)
        );
        assert_eq!(bolts[0].1, FAR, "bolt at the victim's feet");
        assert_eq!(thunder, 1, "one thunder sound");
    } else {
        assert!(
            bolts.is_empty(),
            "no lightning at thunder level {product}:\n{}",
            quiet(&ae)
        );
        assert_eq!(thunder, 0, "no thunder sound at thunder level {product}");
    }
    a.assert_healthy();
    d.assert_healthy();
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $call:expr)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            let b = Backend::smolmc(Spec::survival()).await;
            ($call)(&b).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            ($call)(&b).await;
        }
    )*};
}

cases! {
    (channeling_strikes_in_thunder_under_open_sky, stock_channeling_strikes_in_thunder_under_open_sky, |b| channeling(b, Sky::Thunder)),
    (channeling_does_not_strike_in_plain_rain, stock_channeling_does_not_strike_in_plain_rain, |b| channeling(b, Sky::Rain)),
    (channeling_does_not_strike_in_clear_weather, stock_channeling_does_not_strike_in_clear_weather, |b| channeling(b, Sky::Clear)),
    (channeling_does_not_strike_a_roofed_target, stock_channeling_does_not_strike_a_roofed_target, |b| channeling(b, Sky::Roofed)),
    (trident_after_iron_sword_adds_the_difference, stock_trident_after_iron_sword_adds_the_difference, |b| window(b, "iron_sword", 6.0)),
    (trident_equal_to_netherite_sword_is_rejected, stock_trident_equal_to_netherite_sword_is_rejected, |b| window(b, "netherite_sword", 8.0)),
    (trident_below_trident_melee_is_rejected, stock_trident_below_trident_melee_is_rejected, |b| window(b, "trident", 9.0)),
    (front_shield_blocks_trident_with_exact_wear, stock_front_shield_blocks_trident_with_exact_wear, shielded),
    (channeling_waits_for_ramp_step_95, stock_channeling_waits_for_ramp_step_95, |b| channeling_threshold(b, 95)),
    (channeling_not_on_ramp_step_94, stock_channeling_not_on_ramp_step_94, |b| channeling_threshold(b, 94)),
}
