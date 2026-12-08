//! Gameplay effects beyond `UpdateMobEffect` sync and difficulty-dependent
//! hunger/starvation/regeneration parity.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/`):
//! - `world/entity/player/Player.java`: `getDestroySpeed` (591-619),
//!   `createAttributes` (209-211).
//! - `world/level/block/state/BlockBehaviour.java`: `getDestroyProgress` (321-331).
//! - `world/effect/MobEffects.java` (13-43), `SaturationMobEffect.java` (14-20).
//! - `world/entity/LivingEntity.java`: `onEffectsRemoved` (1157-1181),
//!   `onAttributeUpdated` (1196-1226), `updateGlowingStatus` (942-949),
//!   `isCurrentlyGlowing` (4290-4291), `travelInAir` (2603-2633),
//!   `getEffectiveGravity` (2557-2561), `aiStep` (3302-3304).
//! - `world/entity/Entity.java`: `FLAG_GLOWING = 6` (263).
//! - `server/network/ServerGamePacketListenerImpl.java`: `handleMovePlayer`
//!   (`movedTooQuickly` 1295-1301, `clientIsFloating` 1348).
//! - `world/food/FoodData.java`: `tick` (35-79), `eat` (22-33).
//! - `server/level/ServerPlayer.java`: `tickRegeneration` (844-863).
//! - `world/Difficulty.java` (`PEACEFUL`, `EASY`, `NORMAL`, `HARD`).
use super::food::{jump, observed};
use super::*;
use crate::vanilla_likeness::blocks::reference::{self, Mods};
use crate::vanilla_likeness::blocks::util as block_util;
use crate::vanilla_likeness::harness::packets::AttributeSnapshot;

fn last_attribute(ev: &[Event], entity: i32, attr: &str) -> Option<AttributeSnapshot> {
    let want = vanilla::attribute(attr);
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::UpdateAttributes { id, values } if *id == entity => {
                values.iter().find(|v| v.attribute == want).cloned()
            }
            _ => None,
        })
        .last()
}

fn shared_flags(ev: &[Event], entity: i32) -> Vec<(u64, i8)> {
    meta(ev, entity, META_SHARED_FLAGS)
        .into_iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Byte(b) => Some((t, b)),
            _ => None,
        })
        .collect()
}

// ============================================================================
// 1. Mining speed effects: Haste II & Mining Fatigue I
// ============================================================================

// An early STOP leaves delayed-destruction state in ServerPlayerGameMode.
// Give each boundary probe a fresh game mode and a fresh block.
async fn assert_mining_boundary(
    block: &str,
    effect: &str,
    amplifier: u8,
    progress: f32,
    first_break: u64,
) {
    let initial = vanilla::default_state(block);
    for (ticks, expected) in [(first_break - 1, initial), (first_break, 0)] {
        let (s, a) = setup().await;
        s.fixture_inventory(&a, &[(36, "diamond_pickaxe", 1)]).await;
        a.move_to(block_util::STAND, true);
        s.settle().await;
        s.fixture_effect(&a, effect, amplifier, 600).await;
        s.fixture_block(block_util::P, block, &[]).await;
        s.tick(1).await;
        assert_eq!(block_util::block_at(&a, block_util::P), initial);

        block_util::start(&a, block_util::P, 1);
        s.settle().await;
        s.tick(ticks).await;
        assert_eq!(
            block_util::block_at(&a, block_util::P),
            initial,
            "before STOP"
        );
        block_util::stop(&a, block_util::P, 2);
        s.settle().await;
        s.tick(1).await;
        assert_eq!(
            block_util::block_at(&a, block_util::P),
            expected,
            "{effect} on {block} at STOP k={ticks}, progress {}",
            progress * (ticks + 1) as f32,
        );
        a.assert_healthy();
    }
}

/// VANILLA: `Player.getDestroySpeed` (`Player.java:598-600`):
/// `MobEffectUtil.hasDigSpeed`: `speed *= 1.0F + (amp + 1) * 0.2F`.
/// Haste II (`amp = 1`) -> `*1.4F` (`+40%`).
/// On `deepslate` (`hardness = 3.0`) with `diamond_pickaxe` (`8.0`):
/// `8.0 * 1.4 / 3.0 / 30 = 0.12444444F` -> `stop_ticks = 5` (`k = 4` -> `0.6222 < 0.7`,
/// `k = 5` -> `0.7467 >= 0.7`; unenchanted/no-haste needs `k = 7`).
/// EXPECT: with Haste II, STOP at `k = 4` is rejected and STOP at `k = 5` breaks `deepslate`.
/// DETECTS: Haste II not applied to mining progress, wrong +20%/(amp+1) factor.
#[tokio::test(start_paused = true)]
async fn haste_ii_speeds_mining_matching_get_destroy_progress() {
    let p = reference::progress(
        "diamond_pickaxe",
        reference::facts("deepslate"),
        Mods {
            haste: Some(1),
            ..Default::default()
        },
    );
    assert_eq!(
        reference::stop_ticks(p),
        Some(5),
        "reference Haste II deepslate stop_ticks"
    );

    assert_mining_boundary("deepslate", "haste", 1, p, 5).await;
}

/// VANILLA: `Player.getDestroySpeed` (`Player.java:602-607`):
/// `MINING_FATIGUE`: `speed *= (float) Math.pow(0.3D, (double)(amp + 1))`.
/// Mining Fatigue I (`amp = 0`) -> `*0.3F`.
/// On `stone` (`hardness = 1.5`) with `diamond_pickaxe` (`8.0`):
/// `8.0 * 0.3 / 1.5 / 30 = 0.053333335F` -> `stop_ticks = 13` (`k = 12` -> `0.6933 < 0.7`,
/// `k = 13` -> `0.7467 >= 0.7`; without fatigue `k = 3`).
/// EXPECT: with Mining Fatigue I, STOP at `k = 12` is rejected and STOP at `k = 13` breaks `stone`.
/// DETECTS: Mining Fatigue ignored on mining progress or wrong `0.3^(amp+1)` scale.
#[tokio::test(start_paused = true)]
async fn mining_fatigue_i_slows_mining_matching_get_destroy_progress() {
    let p = reference::progress(
        "diamond_pickaxe",
        reference::facts("stone"),
        Mods {
            fatigue: Some(0),
            ..Default::default()
        },
    );
    assert_eq!(
        reference::stop_ticks(p),
        Some(13),
        "reference Mining Fatigue I stone stop_ticks"
    );

    assert_mining_boundary("stone", "mining_fatigue", 0, p, 13).await;
}

// ============================================================================
// 2. Speed II & Slowness II attributes + movement acceptance
// ============================================================================

/// VANILLA: `MobEffects.SPEED` (`MobEffects.java:16`):
/// `Attributes.MOVEMENT_SPEED` (`0.10000000149011612` base) modifier
/// `minecraft:effect.speed` `+0.20000000298023224 * (amp + 1)` (`ADD_MULTIPLIED_TOTAL`, op 2).
/// Speed II (`amp = 1`) syncs `+0.4000000059604645` and `handleMovePlayer` accepts
/// continuous `0.4`-block/tick walking steps without corrective teleport.
/// EXPECT: `UpdateAttributes` `movement_speed` matches Speed II, 10 steps of `+0.4`
///   produce zero `Cb::PlayerPosition` teleports, and Bob sees Alice at `x = 4.5`.
/// DETECTS: wrong Speed II modifier or false-positive speed rubberbanding under Speed II.
#[tokio::test(start_paused = true)]
async fn speed_ii_syncs_attribute_and_accepts_movement() {
    let (s, a, b) = setup_two().await;
    step(&s, &a, [0.5, 64.0, 0.5], true).await;
    step(&s, &b, [0.5, 64.0, 3.5], true).await;
    let m = a.mark();
    s.fixture_effect(&a, "speed", 1, 600).await;
    s.tick(2).await;

    let ev_attr = a.events_since(m);
    assert_eq!(
        last_attribute(&ev_attr, a.entity(), "movement_speed"),
        Some(AttributeSnapshot {
            attribute: vanilla::attribute("movement_speed"),
            base: 0.10000000149011612,
            modifiers: vec![(
                "minecraft:effect.speed".into(),
                0.20000000298023224 * 2.0,
                2
            )],
        }),
        "Speed II movement_speed attribute:\n{}",
        ctx(&ev_attr)
    );

    let m_move = a.mark();
    for i in 1..=10 {
        step(&s, &a, [0.5 + 0.4 * (i as f64), 64.0, 0.5], true).await;
    }
    s.tick(2).await;
    let ev_move = a.events_since(m_move);
    assert!(
        !ev_move
            .iter()
            .any(|e| matches!(e.pkt, Cb::PlayerPosition { .. })),
        "Speed II movement must not trigger corrective teleport:\n{}",
        ctx(&ev_move)
    );
    let aid = a.entity();
    let obs_pos = b.st().entities.get(&aid).map(|e| e.pos);
    assert!(
        obs_pos.is_some_and(|p| (p[0] - 4.5).abs() <= 0.05),
        "observer must see Alice at x=4.5, got {obs_pos:?}"
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `MobEffects.SLOWNESS` (`MobEffects.java:17`):
/// `Attributes.MOVEMENT_SPEED` modifier `minecraft:effect.slowness`
/// `-0.15000000596046448 * (amp + 1)` (`ADD_MULTIPLIED_TOTAL`, op 2).
/// Slowness II (`amp = 1`) syncs `-0.30000001192092896` and `handleMovePlayer`
/// accepts normal slow movement (`0.15` blocks/tick) cleanly.
/// EXPECT: `UpdateAttributes` `movement_speed` matches Slowness II, 10 steps of `+0.15`
///   produce zero teleports, and Bob sees Alice at `x = 2.0`.
/// DETECTS: wrong Slowness II modifier or broken movement replication under Slowness II.
#[tokio::test(start_paused = true)]
async fn slowness_ii_syncs_attribute_and_accepts_movement() {
    let (s, a, b) = setup_two().await;
    step(&s, &a, [0.5, 64.0, 0.5], true).await;
    step(&s, &b, [0.5, 64.0, 3.5], true).await;
    let m = a.mark();
    s.fixture_effect(&a, "slowness", 1, 600).await;
    s.tick(2).await;

    let ev_attr = a.events_since(m);
    assert_eq!(
        last_attribute(&ev_attr, a.entity(), "movement_speed"),
        Some(AttributeSnapshot {
            attribute: vanilla::attribute("movement_speed"),
            base: 0.10000000149011612,
            modifiers: vec![(
                "minecraft:effect.slowness".into(),
                -0.15000000596046448 * 2.0,
                2
            )],
        }),
        "Slowness II movement_speed attribute:\n{}",
        ctx(&ev_attr)
    );

    let m_move = a.mark();
    for i in 1..=10 {
        step(&s, &a, [0.5 + 0.15 * (i as f64), 64.0, 0.5], true).await;
    }
    s.tick(2).await;
    let ev_move = a.events_since(m_move);
    assert!(
        !ev_move
            .iter()
            .any(|e| matches!(e.pkt, Cb::PlayerPosition { .. })),
        "Slowness II movement must not trigger corrective teleport:\n{}",
        ctx(&ev_move)
    );
    let aid = a.entity();
    let obs_pos = b.st().entities.get(&aid).map(|e| e.pos);
    assert!(
        obs_pos.is_some_and(|p| (p[0] - 2.0).abs() <= 0.05),
        "observer must see Alice at x=2.0, got {obs_pos:?}"
    );
    a.assert_healthy();
    b.assert_healthy();
}

// ============================================================================
// 3. HealthBoost I, Glowing, Levitation I, SlowFalling + JumpBoost II
// ============================================================================

/// VANILLA: `MobEffects.HEALTH_BOOST` (`MobEffects.java:36`) adds `+4.0 * (amp + 1)`
/// (`ADD_VALUE`, op 0) to `Attributes.MAX_HEALTH` (`20.0 -> 24.0`).
/// When removed, `LivingEntity.onEffectsRemoved` -> `refreshDirtyAttributes` ->
/// `onAttributeUpdated(MAX_HEALTH)` (`LivingEntity.java:1199-1203`) clamps
/// `if (getHealth() > getMaxHealth()) setHealth(getMaxHealth())`.
/// EXPECT: Health Boost I (`ticks = 40`) sets `max_health` modifier `+4.0`,
///   `instant_health` II heals Alice to `24.0`, and upon expiry at `t0 + 40`
///   `max_health` returns to `20.0` (no modifiers) and health clamps to `20.0`.
/// DETECTS: Health Boost not raising actual heal cap or expiry leaving health > 20.0.
#[tokio::test(start_paused = true)]
async fn health_boost_i_raises_max_health_and_expiry_clamps_health() {
    let (s, a) = setup().await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    s.tick(2).await;
    let m = a.mark();
    let t0 = s.now();
    s.fixture_effect(&a, "health_boost", 0, 40).await;
    s.tick(2).await;

    let ev1 = a.events_since(m);
    assert_eq!(
        last_attribute(&ev1, a.entity(), "max_health"),
        Some(AttributeSnapshot {
            attribute: vanilla::attribute("max_health"),
            base: 20.0,
            modifiers: vec![("minecraft:effect.health_boost".into(), 4.0, 0)],
        }),
        "Health Boost I max_health modifier:\n{}",
        ctx(&ev1)
    );

    // Heal up to the new 24.0 cap.
    s.fixture_effect(&a, "instant_health", 1, 1).await;
    s.tick(2).await;
    let boosted_hp = a.st().health.expect("SetHealth").0;
    assert_eq!(
        boosted_hp, 24.0,
        "Health Boost I must allow healing up to 24.0"
    );

    // Wait past t0 + 40 for expiry.
    let elapsed = s.now() - t0;
    if elapsed < 43 {
        s.tick(43 - elapsed).await;
    }
    let ev2 = a.events_since(m);
    assert_eq!(
        last_attribute(&ev2, a.entity(), "max_health"),
        Some(AttributeSnapshot {
            attribute: vanilla::attribute("max_health"),
            base: 20.0,
            modifiers: vec![],
        }),
        "max_health modifier must be removed on expiry:\n{}",
        ctx(&ev2)
    );
    let final_hp = a.st().health.expect("SetHealth").0;
    assert_eq!(
        final_hp, 20.0,
        "health 24.0 must clamp back down to 20.0 on Health Boost expiry"
    );
    a.assert_healthy();
}

/// VANILLA: `LivingEntity.isCurrentlyGlowing` (`LivingEntity.java:4290-4291`) and
/// `updateGlowingStatus` (`LivingEntity.java:942-949`): sets shared flag bit `6`
/// (`0x40`, `Entity.FLAG_GLOWING`, `Entity.java:263`) in entity data index `0`,
/// synced to tracking players and self, and cleared upon expiry.
/// EXPECT: Bob observes Alice's entity data index `0` with `0x40` set while `glowing`
///   is active (`ticks = 20`), and with `0x40` cleared after expiry.
/// DETECTS: Glowing effect missing `FLAG_GLOWING` (`0x40`) metadata bit or stuck bit.
#[tokio::test(start_paused = true)]
async fn glowing_sets_and_clears_shared_flag_for_observer() {
    let (s, a, b) = setup_two().await;
    let ma = a.mark();
    let mb = b.mark();
    let t0 = s.now();
    s.fixture_effect(&a, "glowing", 0, 20).await;
    s.tick(25).await;

    let eva = a.events_since(ma);
    let evb = b.events_since(mb);
    let obs_flags: Vec<(u64, bool)> = shared_flags(&evb, a.entity())
        .into_iter()
        .map(|(t, f)| (t, f & 0x40 != 0))
        .collect();
    assert!(
        obs_flags.iter().any(|&(t, g)| g && t <= t0 + 2),
        "observer Bob must receive FLAG_GLOWING (0x40) for Alice: {obs_flags:?}"
    );
    assert_eq!(
        obs_flags.last().map(|x| x.1),
        Some(false),
        "observer Bob must see FLAG_GLOWING cleared after expiry: {obs_flags:?}"
    );
    let self_flags: Vec<(u64, bool)> = shared_flags(&eva, a.entity())
        .into_iter()
        .map(|(t, f)| (t, f & 0x40 != 0))
        .collect();
    assert!(
        self_flags.iter().any(|&(_, g)| g),
        "Alice self_meta must also receive 0x40"
    );
    assert_eq!(
        self_flags.last().map(|x| x.1),
        Some(false),
        "Alice 0x40 must clear on expiry"
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `MobEffects.LEVITATION` (`LivingEntity.travelInAir` `LivingEntity.java:2608-2612`:
/// `(0.05 * (amp + 1) - y) * 0.2`, terminal ~`0.9 * 0.05 = 0.045` blocks/tick),
/// `ServerGamePacketListenerImpl.handleMovePlayer` (`1348`: `!hasEffect(LEVITATION)`
/// prevents `clientIsFloating` fly kick), and `LivingEntity.aiStep` (`3302-3304`:
/// `hasEffect(LEVITATION)` calls `resetFallDistance()` every tick).
/// EXPECT: 110 client ticks of `+0.045` provide more than 80 ticks outside
/// the `noBlocksAround` support scan. With Levitation I the player stays
/// connected, receives no correction, and takes no damage on descent.
/// DETECTS: anti-fly kicking levitating players or applying fall damage under Levitation.
#[tokio::test(start_paused = true)]
async fn levitation_i_allows_ascent_without_fly_kick_and_prevents_fall_damage() {
    let (s, a) = setup().await;
    s.fixture_effect(&a, "levitation", 0, 200).await;
    s.tick(1).await;

    let m = a.mark();
    let [x, ground_y, z] = a.position();
    let mut y = ground_y;
    for _ in 0..110 {
        y += 0.045;
        send_move(&a, [x, y, z], false);
        s.settle().await;
        s.tick(1).await;
    }
    assert!(
        a.st().closed.is_none(),
        "Levitation I must exempt player from flying kick"
    );
    let ev_up = a.events_since(m);
    assert!(
        !ev_up
            .iter()
            .any(|e| matches!(e.pkt, Cb::PlayerPosition { .. })),
        "Levitation I ascent must not trigger corrective teleports:\n{}",
        ctx(&ev_up)
    );

    // Descend to the spawn surface while Levitation I is active.
    let m_down = a.mark();
    while y > ground_y + 0.5 {
        y -= 0.5;
        step(&s, &a, [x, y, z], false).await;
    }
    step(&s, &a, [x, ground_y, z], true).await;
    s.tick(3).await;
    let ev_down = a.events_since(m_down);
    assert!(
        damage_events(&a, &ev_down, a.entity()).is_empty(),
        "Levitation I must reset fallDistance and prevent fall damage:\n{}",
        ctx(&ev_down)
    );
    assert_eq!(a.st().health.expect("SetHealth").0, 20.0);
    a.assert_healthy();
}

/// VANILLA: `MobEffects.SLOW_FALLING` (`LivingEntity.aiStep` `LivingEntity.java:3302-3304`:
/// `resetFallDistance()` every tick; `getEffectiveGravity` `2560`: `0.01D`) combined with
/// `MobEffects.JUMP_BOOST` II (`amp = 1`: `SAFE_FALL_DISTANCE` `3.0 + 2.0 = 5.0`).
/// EXPECT: `safe_fall_distance` has `+2.0` modifier, and a 15-block descent (`0.5`/tick)
///   onto spawn deals `0` fall damage (no `SetHealth` drop, no `minecraft:fall` `DamageEvent`).
/// DETECTS: Slow Falling + Jump Boost interaction breaking fall-distance reset.
#[tokio::test(start_paused = true)]
async fn slow_falling_with_jump_boost_ii_negates_fall_damage() {
    let (s, a) = setup().await;
    let m_eff = a.mark();
    s.fixture_effect(&a, "slow_falling", 0, 600).await;
    s.fixture_effect(&a, "jump_boost", 1, 600).await;
    s.tick(2).await;

    assert_eq!(
        last_attribute(&a.events_since(m_eff), a.entity(), "safe_fall_distance"),
        Some(AttributeSnapshot {
            attribute: vanilla::attribute("safe_fall_distance"),
            base: 3.0,
            modifiers: vec![("minecraft:effect.jump_boost".into(), 2.0, 0)],
        }),
        "Jump Boost II safe_fall_distance modifier"
    );

    let m = a.mark();
    let (n, _fd) = fall(&s, &a, 64.0 + 15.0, [0.5, 64.0, 0.5], 0.5, true).await;
    s.tick(5).await;
    let ev = a.events_since(m);
    assert!(
        observed(&ev, n, 5).is_empty(),
        "Slow Falling + Jump Boost II must negate fall damage:\n{}",
        ctx(&ev)
    );
    assert!(damage_events(&a, &ev, a.entity()).is_empty());
    a.assert_healthy();
}

// ============================================================================
// 4. Saturation I & II (`SaturationMobEffect`)
// ============================================================================

/// VANILLA: `SaturationMobEffect.applyEffectTick` (`SaturationMobEffect.java:16`):
/// `player.getFoodData().eat(amplification + 1, 1.0F)`.
/// `FoodData.eat(food, satMod)` -> `add(food, food * satMod * 2.0F)` (`FoodData.java:22-29`):
/// - Saturation I (`amp = 0`): `+1` food, `+2.0` saturation (clamped to `[0, foodLevel]`)
/// - Saturation II (`amp = 1`): `+2` food, `+4.0` saturation.
/// EXPECT: immediate `SetHealth` on `t0 + 1` with `(11, 2.0)` for `amp = 0` from `(10, 0.0)`,
///   `(20, 20.0)` clamped to `foodLevel` for `amp = 0` from `(19, 19.0)`, and `(12, 4.0)`
///   for `amp = 1` from `(10, 0.0)`.
/// DETECTS: wrong saturation multiplier, missing clamp `saturation <= foodLevel`, delayed tick.
#[tokio::test(start_paused = true)]
async fn saturation_restores_food_and_saturation_and_clamps_to_food_level() {
    // 1. Saturation I (amp=0) from (10, 0.0) -> (11, 2.0)
    {
        let (s, a) = setup().await;
        s.fixture_vitals(&a, 20.0, 10, 0.0, 0.0).await;
        s.tick(2).await;
        let m = a.mark();
        let t0 = s.now();
        s.fixture_effect(&a, "saturation", 0, 1).await;
        s.tick(3).await;
        let ev = a.events_since(m);
        let got: Vec<_> = healths(&ev)
            .into_iter()
            .filter(|x| x.0 > t0)
            .map(|x| (x.0 - t0, x.2, x.3))
            .collect();
        assert_eq!(
            got,
            vec![(1, 11, 2.0)],
            "Saturation I (amp=0) from (10, 0.0):\n{}",
            ctx(&ev)
        );
        a.assert_healthy();
    }
    // 2. Saturation I (amp=0) from (19, 19.0) -> (20, 20.0) clamped to foodLevel
    {
        let (s, a) = setup().await;
        s.fixture_vitals(&a, 20.0, 19, 19.0, 0.0).await;
        s.tick(2).await;
        let m = a.mark();
        let t0 = s.now();
        s.fixture_effect(&a, "saturation", 0, 1).await;
        s.tick(3).await;
        let ev = a.events_since(m);
        let got: Vec<_> = healths(&ev)
            .into_iter()
            .filter(|x| x.0 > t0)
            .map(|x| (x.0 - t0, x.2, x.3))
            .collect();
        assert_eq!(
            got,
            vec![(1, 20, 20.0)],
            "Saturation I must clamp saturation <= foodLevel:\n{}",
            ctx(&ev)
        );
        a.assert_healthy();
    }
    // 3. Saturation II (amp=1) from (10, 0.0) -> (12, 4.0)
    {
        let (s, a) = setup().await;
        s.fixture_vitals(&a, 20.0, 10, 0.0, 0.0).await;
        s.tick(2).await;
        let m = a.mark();
        let t0 = s.now();
        s.fixture_effect(&a, "saturation", 1, 1).await;
        s.tick(3).await;
        let ev = a.events_since(m);
        let got: Vec<_> = healths(&ev)
            .into_iter()
            .filter(|x| x.0 > t0)
            .map(|x| (x.0 - t0, x.2, x.3))
            .collect();
        assert_eq!(
            got,
            vec![(1, 12, 4.0)],
            "Saturation II (amp=1) from (10, 0.0):\n{}",
            ctx(&ev)
        );
        a.assert_healthy();
    }
}

// ============================================================================
// 5. Difficulty-dependent passive regen & starvation (`FoodData.tick` + `ServerPlayer`)
// ============================================================================

/// VANILLA: `ServerPlayer.tickRegeneration` (`ServerPlayer.java:844-863`) &
/// `FoodData.tick` (`FoodData.java:43`) on `Difficulty.PEACEFUL`:
/// - `tickRegeneration`: every 20 ticks (`tickCount % 20 == 0`) heals `+1.0` HP
///   and `+1.0` saturation; every 10 ticks (`tickCount % 10 == 0`) restores `+1` food.
/// - `FoodData.tick`: `else if (difficulty != Difficulty.PEACEFUL)` prevents
///   exhaustion > 4.0 from decreasing `foodLevel` below 20.
/// EXPECT: on Peaceful from `(health = 10.0, food = 10, sat = 0.0)` over 60 ticks,
///   3 health heals (`+1.0` each, 20 ticks apart -> `13.0`) and 6 food increments
///   (`+1` each, 10 ticks apart -> `16`) occur; jumping at `(20.0, 20, 0.0, 3.96)`
///   does NOT drop food below 20.
/// DETECTS: missing Peaceful passive heal/food regen or food draining on Peaceful.
#[tokio::test(start_paused = true)]
async fn peaceful_difficulty_passively_heals_every_20_ticks_and_prevents_hunger_drain() {
    let (s, a) = setup().await;
    // Set vitals while still on EASY (food=10 < 18 -> no FoodData regen yet), then switch to Peaceful.
    s.fixture_vitals(&a, 10.0, 10, 0.0, 0.0).await;
    let m = a.mark();
    s.set_difficulty(&a, "peaceful", 0).await;
    s.tick(60).await;
    let ev = a.events_since(m);

    let mut heal_ticks = Vec::new();
    let mut food_ticks = Vec::new();
    let mut prev_hp = 10.0f32;
    let mut prev_food = 10i32;
    for (t, h, f, sat) in healths(&ev) {
        if h > prev_hp {
            assert_eq!(h, prev_hp + 1.0, "Peaceful heal must be +1.0 per 20 ticks");
            heal_ticks.push(t);
            assert_eq!(
                sat,
                heal_ticks.len() as f32,
                "Peaceful saturation at each heal"
            );
            prev_hp = h;
        }
        if f > prev_food {
            assert_eq!(
                f,
                prev_food + 1,
                "Peaceful food regen must be +1 per 10 ticks"
            );
            food_ticks.push(t);
            prev_food = f;
        }
    }
    assert_eq!(
        prev_hp,
        13.0,
        "60 Peaceful ticks must heal 3.0 HP (10 -> 13); events:\n{}",
        ctx(&ev)
    );
    assert_eq!(heal_ticks.len(), 3);
    assert_eq!(
        heal_ticks[1] - heal_ticks[0],
        20,
        "Peaceful heals must be 20 ticks apart: {heal_ticks:?}"
    );
    assert_eq!(
        heal_ticks[2] - heal_ticks[1],
        20,
        "Peaceful heals must be 20 ticks apart: {heal_ticks:?}"
    );
    assert_eq!(
        prev_food, 16,
        "60 Peaceful ticks must restore 6 food (10 -> 16)"
    );
    assert_eq!(food_ticks.len(), 6);
    for w in food_ticks.windows(2) {
        assert_eq!(
            w[1] - w[0],
            10,
            "Peaceful food restores must be 10 ticks apart: {food_ticks:?}"
        );
    }

    // Verify exhaustion > 4.0 does NOT decrease food on Peaceful.
    s.fixture_vitals(&a, 20.0, 20, 0.0, 3.96).await;
    s.tick(1).await;
    let m2 = a.mark();
    jump(&s, &a).await;
    s.tick(15).await;
    let ev2 = a.events_since(m2);
    assert!(
        healths(&ev2).iter().all(|(_, _, f, _)| *f == 20),
        "Peaceful exhaustion > 4.0 must NOT decrease food below 20:\n{}",
        ctx(&ev2)
    );
    a.assert_healthy();
}

/// VANILLA: `FoodData.tick` (`FoodData.java:69`) on `Difficulty.EASY`:
/// starves `-1.0` every 80 ticks while `player.getHealth() > 10.0F`.
/// EXPECT: from `(12.0, 1, 0.0, 3.96)` after jumping to food `0`, health drops
///   `12.0 -> 11.0` at `n + 80` and `11.0 -> 10.0` at `n + 160`, then stops at `10.0`.
/// DETECTS: Easy starvation dropping below `10.0` HP.
/// PATH: EASY is the dedicated server default
///   (`DedicatedServerProperties.java:125`), so no command is sent:
///   `/difficulty easy` would fail with `commands.difficulty.failure`. The
///   join-time `ChangeDifficulty(1)` is the precondition gate.
#[tokio::test(start_paused = true)]
async fn easy_difficulty_starvation_stops_at_ten_health() {
    let (s, a) = setup().await;
    assert_eq!(
        a.observed_difficulty(),
        Some(1),
        "precondition: a joining player receives ChangeDifficulty(EASY = 1)"
    );
    s.fixture_vitals(&a, 12.0, 1, 0.0, 3.96).await;
    s.tick(1).await;
    let m = a.mark();
    let n = jump(&s, &a).await;
    s.tick(260).await;
    let ev = a.events_since(m);
    assert_eq!(
        observed(&ev, n, 260),
        vec![(1, 12.0, 0, 0.0), (80, 11.0, 0, 0.0), (160, 10.0, 0, 0.0)],
        "Easy starvation must stop strictly at 10.0:\n{}",
        ctx(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `FoodData.tick` (`FoodData.java:69`) on `Difficulty.NORMAL`:
/// starves `-1.0` every 80 ticks while `player.getHealth() > 1.0F && difficulty == NORMAL`.
/// EXPECT: from `(3.0, 1, 0.0, 3.96)` after jumping to food `0`, health drops
///   `3.0 -> 2.0` at `n + 80` and `2.0 -> 1.0` at `n + 160`, then stops at `1.0` (survives).
/// DETECTS: Normal starvation stopping at 10.0 (Easy) or killing to 0.0 (Hard).
#[tokio::test(start_paused = true)]
async fn normal_difficulty_starvation_stops_at_one_health() {
    let (s, a) = setup().await;
    s.set_difficulty(&a, "normal", 2).await;
    s.fixture_vitals(&a, 3.0, 1, 0.0, 3.96).await;
    s.tick(1).await;
    let m = a.mark();
    let n = jump(&s, &a).await;
    s.tick(260).await;
    let ev = a.events_since(m);
    assert_eq!(
        observed(&ev, n, 260),
        vec![(1, 3.0, 0, 0.0), (80, 2.0, 0, 0.0), (160, 1.0, 0, 0.0)],
        "Normal starvation must stop strictly at 1.0:\n{}",
        ctx(&ev)
    );
    assert!(
        !ev.iter()
            .any(|e| matches!(e.pkt, Cb::PlayerCombatKill { .. })),
        "Normal starvation must never kill"
    );
    a.assert_healthy();
}

/// VANILLA: `FoodData.tick` (`FoodData.java:69`) on `Difficulty.HARD`:
/// `difficulty == Difficulty.HARD` starves unconditionally every 80 ticks down to `0.0` death.
/// EXPECT: from `(2.0, 1, 0.0, 3.96)` after jumping to food `0`, health drops
///   `2.0 -> 1.0` at `n + 80` and `1.0 -> 0.0` at `n + 160`, emitting `minecraft:starve`
///   `DamageEvent`s and `PlayerCombatKill` (`death.attack.starve`).
/// DETECTS: Hard starvation clamping at 1.0 or 10.0 instead of killing.
#[tokio::test(start_paused = true)]
async fn hard_difficulty_starvation_kills_player_to_zero() {
    let (s, a) = setup().await;
    s.set_difficulty(&a, "hard", 3).await;
    s.fixture_vitals(&a, 2.0, 1, 0.0, 3.96).await;
    s.tick(1).await;
    let m = a.mark();
    let n = jump(&s, &a).await;
    s.tick(180).await;
    let ev = a.events_since(m);
    assert_eq!(
        observed(&ev, n, 180),
        vec![(1, 2.0, 0, 0.0), (80, 1.0, 0, 0.0), (160, 0.0, 0, 0.0)],
        "Hard starvation must kill to 0.0:\n{}",
        ctx(&ev)
    );
    assert_eq!(
        damage_events(&a, &ev, a.entity()),
        vec![
            (n + 80, "minecraft:starve".to_string()),
            (n + 160, "minecraft:starve".to_string())
        ]
    );
    let kill = ev.iter().find_map(|e| match &e.pkt {
        Cb::PlayerCombatKill { id, message } if *id == a.entity() => {
            message.translate_key().map(str::to_owned)
        }
        _ => None,
    });
    assert_eq!(kill.as_deref(), Some("death.attack.starve"));
    a.assert_healthy();
}
