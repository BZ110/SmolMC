//! Fall damage from client-reported movement.
//!
//! VANILLA PATH (26.3): handleMovePlayer → handlePlayerPositionChange →
//! `player.doCheckFallDamage(dx, dy, dz, packet.onGround)` →
//! LivingEntity.checkFallDamage (`updateFluidInteraction` when not yet in
//! water) → Entity.checkFallDamage: `if (!isInWater() && ya < 0)
//! fallDistance -= (float) ya`; `if (onGround) { if (fallDistance > 0)
//! block.fallOn(...); resetFallDistance(); }`. Upward packets reset the
//! distance (`if (movedUpwards) player.resetFallDistance()`). Block.fallOn →
//! causeFallDamage(fd × (1 - fallDistanceReduction), 1.0, fall) → Player
//! (mayfly → none) → LivingEntity.causeFallDamage: dmg =
//! `floor((fd + 1e-6 - safe_fall_distance) × modifier × fall_damage_multiplier)`;
//! if dmg > 0: playSound(small_fall if dmg <= 4 else big_fall),
//! playBlockFallSound, hurt(fall, dmg). The ServerPlayer's server-side
//! `move` does not check fall damage (players are client-authoritative:
//! `isLocalInstanceAuthoritative` is false on the server).
//!
//! The landing packet is sent at tick `n` and handled before tick `n + 1`;
//! DamageEvent and SetHealth arrive at `n + 1`.
use super::food::observed;
use super::*;
use crate::vanilla_likeness::harness::Events;

const SPAWN: [f64; 3] = [0.5, 64.0, 0.5];

/// Falls `height` blocks onto the spawn surface in 1.0 steps; returns
/// (n, vanilla fall distance, events).
async fn drop_on_spawn(s: &Server, a: &Client, height: f64, step: f64) -> (u64, f64, Vec<Event>) {
    let m = a.mark();
    let (n, fd) = fall(s, a, SPAWN[1] + height, SPAWN, step, true).await;
    s.tick(5).await;
    (n, fd, a.events_since(m))
}

macro_rules! fall_height {
    ($($name:ident: height = $h:expr;)*) => {$(
        /// VANILLA: LivingEntity.calculateFallDamage on grass (no fall
        ///   reduction, safe_fall_distance 3.0, fall_damage_multiplier 1.0):
        ///   `floor(fd + 1e-6 - 3.0)`; fall damage has no EASY scaling (no
        ///   causing entity) and bypasses armor.
        /// EXPECT: if damage > 0, SetHealth (20 - dmg, 20, 5.0) at n+1 and a
        ///   minecraft:fall DamageEvent at n+1; otherwise no SetHealth and no
        ///   DamageEvent within 5 ticks.
        /// DETECTS: wrong safe distance (3 vs 3.5/4), rounding instead of
        ///   floor, distance measured from the wrong reference, scaling.
        /// LIMITS: descent in 1.0-block packets (last one shorter).
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let (s, a) = setup().await;
            let (n, fd, ev) = drop_on_spawn(&s, &a, $h, 1.0).await;
            let dmg = fall_damage(fd, 1.0, 3.0);
            let want_h: Vec<_> = if dmg > 0 { vec![(1, 20.0 - dmg as f32, 20, 5.0)] } else { vec![] };
            let want_d: Vec<_> = if dmg > 0 { vec![(n + 1, "minecraft:fall".to_string())] } else { vec![] };
            assert_eq!(observed(&ev, n, 5), want_h, "fall of {} blocks (fd {fd}) → vanilla damage {dmg}; context:\n{}", $h, ctx(&ev));
            assert_eq!(damage_events(&a, &ev, a.entity()), want_d);
            a.assert_healthy();
        }
    )*};
}
fall_height! {
    fall_3_0_blocks_no_damage: height = 3.0;
    fall_3_5_blocks_no_damage: height = 3.5;
    fall_3_99_blocks_no_damage: height = 3.99;
    fall_4_0_blocks_one_damage: height = 4.0;
    fall_4_5_blocks_one_damage: height = 4.5;
    fall_5_0_blocks_two_damage: height = 5.0;
    fall_6_0_blocks_three_damage: height = 6.0;
    fall_7_0_blocks_four_damage: height = 7.0;
    fall_7_5_blocks_four_damage: height = 7.5;
    fall_8_0_blocks_five_damage: height = 8.0;
    fall_10_blocks_seven_damage: height = 10.0;
    fall_12_blocks_nine_damage: height = 12.0;
    fall_15_blocks_twelve_damage: height = 15.0;
    fall_20_blocks_seventeen_damage: height = 20.0;
    fall_22_blocks_leaves_one_health: height = 22.0;
}
/// VANILLA: a 23-block fall deals floor(23 + 1e-6 - 3) = 20 ≥ 20 HP → death
///   (LivingEntity.hurtServer → die); SetHealth carries health 0.0.
/// EXPECT: first SetHealth after landing has health 0.0 at n+1.
/// DETECTS: lethal falls clamped to 1 HP.
#[tokio::test(start_paused = true)]
async fn fall_23_blocks_is_lethal() {
    let (s, a) = setup().await;
    let (n, _fd, ev) = drop_on_spawn(&s, &a, 23.0, 1.0).await;
    assert_eq!(
        observed(&ev, n, 5).first().map(|x| (x.0, x.1)),
        Some((1, 0.0)),
        "{}",
        ctx(&ev)
    );
}
/// VANILLA: Entity.checkFallDamage subtracts `(double)(float) ya` per packet;
///   40-odd packets of 0.1 sum (in float steps) to slightly more than 4.0,
///   and the 1e-6 epsilon in calculateFallPower guarantees floor(...) = 1.
/// EXPECT: damage equals the f32-accumulated port (1), SetHealth (19,20,5) at n+1.
/// DETECTS: float drift turning a 4-block fall into no damage, damage based
///   on start/end height instead of accumulated packets.
#[tokio::test(start_paused = true)]
async fn fall_4_blocks_in_small_packets_accumulates() {
    let (s, a) = setup().await;
    let (n, fd, ev) = drop_on_spawn(&s, &a, 4.0, 0.1).await;
    let dmg = fall_damage(fd, 1.0, 3.0);
    assert_eq!(dmg, 1, "port sanity (fd {fd})");
    assert_eq!(
        observed(&ev, n, 5),
        vec![(1, 19.0, 20, 5.0)],
        "{}",
        ctx(&ev)
    );
}
/// VANILLA: 3.0 blocks in 0.1 packets: f32 sum ≈ 3.00000004 → floor(…+1e-6-3) = 0.
/// EXPECT: no SetHealth, no DamageEvent.
/// DETECTS: epsilon/rounding that turns exactly-3 falls into damage.
#[tokio::test(start_paused = true)]
async fn fall_3_blocks_in_small_packets_no_damage() {
    let (s, a) = setup().await;
    let (n, fd, ev) = drop_on_spawn(&s, &a, 3.0, 0.1).await;
    assert_eq!(fall_damage(fd, 1.0, 3.0), 0, "port sanity (fd {fd})");
    assert_eq!(observed(&ev, n, 5), vec![], "{}", ctx(&ev));
}
/// VANILLA: handlePlayerPositionChange: `if (movedUpwards)
///   player.resetFallDistance()`. Climb to +6, descend 3, rise 1 (reset),
///   then fall 4 → only the last 4 blocks count → 1 damage (not 7).
/// EXPECT: SetHealth (19, 20, 5) at n+1.
/// DETECTS: fall distance measured from the highest point.
#[tokio::test(start_paused = true)]
async fn upward_movement_resets_fall_distance() {
    let (s, a) = setup().await;
    let m = a.mark();
    let p = SPAWN;
    step(&s, &a, p, false).await;
    for y in [68.0, 70.0, 69.0, 68.0, 67.0, 68.0, 67.0, 66.0, 65.0] {
        step(&s, &a, [p[0], y, p[2]], false).await;
    }
    send_move(&a, p, true);
    let n = s.now();
    s.tick(5).await;
    let ev = a.events_since(m);
    assert_eq!(
        observed(&ev, n, 5),
        vec![(1, 19.0, 20, 5.0)],
        "{}",
        ctx(&ev)
    );
}
/// VANILLA: fall damage is applied only when a packet reports onGround=true
///   (Entity.checkFallDamage `if (onGround)`); reaching the surface with
///   onGround=false keeps fallDistance. A later status-only packet
///   (ServerboundMovePlayerPacket.StatusOnly, position unchanged) with
///   onGround=true then applies the full 10-block fall (7 damage).
/// EXPECT: no SetHealth while onGround=false (3 ticks); SetHealth (13,20,5)
///   one tick after the status packet.
/// DETECTS: server-side ground detection replacing the client flag, fall
///   distance lost without landing.
#[tokio::test(start_paused = true)]
async fn fall_damage_waits_for_on_ground_flag() {
    let (s, a) = setup().await;
    let m = a.mark();
    let (n0, _fd) = fall(&s, &a, SPAWN[1] + 10.0, SPAWN, 1.0, false).await;
    s.tick(2).await;
    let early = observed(&a.events_since(m), n0, 3);
    a.send_all(vec![out::move_status(true), out::client_tick_end()]);
    let n = s.now();
    s.tick(5).await;
    let ev = a.events_since(m);
    assert_eq!(
        early,
        vec![],
        "no damage before onGround=true:\n{}",
        ctx(&ev)
    );
    assert_eq!(
        observed(&ev, n, 5),
        vec![(1, 13.0, 20, 5.0)],
        "{}",
        ctx(&ev)
    );
}
/// VANILLA: LivingEntity.checkFallDamage calls updateFluidInteraction before
///   accumulating; landing inside water resets fallDistance
///   (Entity.updateFluidInteraction → resetFallDistance) and the landing
///   packet adds nothing (`!isInWater()`), so a 10-block drop into 1-deep
///   water deals no damage.
/// EXPECT: no SetHealth, no DamageEvent.
/// DETECTS: fall damage through water.
#[tokio::test(start_paused = true)]
async fn landing_in_water_prevents_fall_damage() {
    let (s, a) = setup().await;
    s.fixture_block([3, 64, 0], "water", &[("level", "0")])
        .await;
    s.tick(3).await;
    let m = a.mark();
    let (n, _) = fall(&s, &a, 74.0, [3.5, 64.0, 0.5], 1.0, true).await;
    s.tick(5).await;
    let ev = a.events_since(m);
    assert_eq!(observed(&ev, n, 5), vec![], "{}", ctx(&ev));
    assert!(damage_events(&a, &ev, a.entity()).is_empty());
}
/// VANILLA: HayBlock.fallOn → causeFallDamage(fd, 0.2F, fall): 13-block fall
///   → floor((13 + 1e-6 - 3) × (double) 0.2F) = 2.
/// EXPECT: SetHealth (18, 20, 5) at n+1.
/// DETECTS: hay bale not reducing damage.
#[tokio::test(start_paused = true)]
async fn hay_bale_reduces_fall_damage_to_a_fifth() {
    let (s, a) = setup().await;
    s.fixture_block([3, 64, 0], "hay_block", &[]).await;
    s.tick(2).await;
    let m = a.mark();
    let (n, fd) = fall(&s, &a, 78.0, [3.5, 65.0, 0.5], 1.0, true).await;
    s.tick(5).await;
    let ev = a.events_since(m);
    let dmg = fall_damage(fd, 0.2, 3.0);
    assert_eq!(dmg, 2, "port sanity");
    assert_eq!(
        observed(&ev, n, 5),
        vec![(1, 18.0, 20, 5.0)],
        "{}",
        ctx(&ev)
    );
}
/// VANILLA: Blocks.BED properties `.fallDistanceReduction(0.5F)`;
///   Block.fallOn multiplies fd by (1 - 0.5): 10 blocks → 5 → 2 damage.
///   Standing height on a bed is 0.5625 (BedBlock shape), so the player
///   lands at y = 64.5625 (getOnPosLegacy → the bed block).
/// EXPECT: SetHealth (18, 20, 5) at n+1.
/// DETECTS: beds not halving fall distance.
#[tokio::test(start_paused = true)]
async fn bed_halves_fall_distance() {
    let (s, a) = setup().await;
    s.fixture_block([3, 64, 0], "white_bed", &[("part", "foot")])
        .await;
    s.tick(2).await;
    let m = a.mark();
    let (n, fd) = fall(&s, &a, 74.5625, [3.5, 64.5625, 0.5], 1.0, true).await;
    s.tick(5).await;
    let ev = a.events_since(m);
    assert_eq!(fall_damage(fd * 0.5, 1.0, 3.0), 2, "port sanity");
    assert_eq!(
        observed(&ev, n, 5),
        vec![(1, 18.0, 20, 5.0)],
        "{}",
        ctx(&ev)
    );
}
/// VANILLA: SlimeBlock.fallOn (not sneaking) → causeFallDamage(fd, 0.0F) →
///   floor(x × 0) = 0: no damage from any height.
/// EXPECT: no SetHealth, no DamageEvent after a 20-block fall.
#[tokio::test(start_paused = true)]
async fn slime_block_negates_fall_damage() {
    let (s, a) = setup().await;
    s.fixture_block([3, 64, 0], "slime_block", &[]).await;
    s.tick(2).await;
    let m = a.mark();
    let (n, _) = fall(&s, &a, 85.0, [3.5, 65.0, 0.5], 1.0, true).await;
    s.tick(5).await;
    let ev = a.events_since(m);
    assert_eq!(observed(&ev, n, 5), vec![], "{}", ctx(&ev));
}
/// VANILLA: MobEffects.JUMP_BOOST adds `1.0 × (amp + 1)` (ADD_VALUE) to
///   safe_fall_distance: amplifier 0 → 4.0, so a 4-block fall is harmless
///   and a 5-block fall deals 1.
/// EXPECT: 4 blocks → no SetHealth; 5 blocks → (19, 20, 5).
/// DETECTS: jump boost not raising the safe fall distance.
#[tokio::test(start_paused = true)]
async fn jump_boost_raises_safe_fall_distance() {
    let (s, a) = setup().await;
    s.fixture_effect(&a, "jump_boost", 0, 2000).await;
    s.tick(2).await;
    let (n, fd, ev) = drop_on_spawn(&s, &a, 4.0, 1.0).await;
    assert_eq!(fall_damage(fd, 1.0, 4.0), 0);
    assert_eq!(
        observed(&ev, n, 5),
        vec![],
        "4 blocks with jump boost I:\n{}",
        ctx(&ev)
    );
    let (n, fd, ev) = drop_on_spawn(&s, &a, 5.0, 1.0).await;
    assert_eq!(fall_damage(fd, 1.0, 4.0), 1);
    assert_eq!(
        observed(&ev, n, 5),
        vec![(1, 19.0, 20, 5.0)],
        "5 blocks with jump boost I:\n{}",
        ctx(&ev)
    );
}
/// VANILLA: LivingEntity.getDamageAfterMagicAbsorb: resistance reduces by
///   `(amp + 1) × 5 / 25`; fall is not in bypasses_resistance. 8 blocks →
///   5 damage → ×20/25 = 4.0 with Resistance I.
/// EXPECT: SetHealth (16, 20, 5) at n+1.
/// DETECTS: resistance ignored for fall damage.
#[tokio::test(start_paused = true)]
async fn resistance_reduces_fall_damage() {
    let (s, a) = setup().await;
    s.fixture_effect(&a, "resistance", 0, 2000).await;
    s.tick(2).await;
    let (n, _fd, ev) = drop_on_spawn(&s, &a, 8.0, 1.0).await;
    assert_eq!(
        observed(&ev, n, 5),
        vec![(1, 16.0, 20, 5.0)],
        "{}",
        ctx(&ev)
    );
}
/// VANILLA: ClientboundDamageEventPacket for fall: source type
///   minecraft:fall, no causing/direct entity (written as 0 → -1), no
///   source position (DamageSource.sourcePositionRaw null).
/// EXPECT: exactly one DamageEvent {fall, cause -1, direct -1, pos None}.
/// DETECTS: fall damage attributed to an entity or position.
#[tokio::test(start_paused = true)]
async fn fall_damage_event_has_no_cause_or_position() {
    let (s, a) = setup().await;
    let (_n, _fd, ev) = drop_on_spawn(&s, &a, 10.0, 1.0).await;
    let me = a.entity();
    let fall_idx = a
        .st()
        .registry_index("minecraft:damage_type", "minecraft:fall");
    let d: Vec<_> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::DamageEvent {
                id,
                source_type,
                cause,
                direct,
                pos,
            } if id == me => Some((Some(source_type), cause, direct, pos)),
            _ => None,
        })
        .collect();
    assert_eq!(d, vec![(fall_idx, -1, -1, None)]);
}
/// VANILLA: `fall` is in tags/damage_type/no_knockback.json → hurtServer
///   skips dealDefaultKnockback → no ServerPlayer.indicateDamage → no
///   ClientboundHurtAnimationPacket.
/// EXPECT: no HurtAnimation after a damaging fall.
/// DETECTS: directional hurt animation for fall damage.
#[tokio::test(start_paused = true)]
async fn fall_damage_sends_no_hurt_animation() {
    let (s, a) = setup().await;
    let (_n, _fd, ev) = drop_on_spawn(&s, &a, 10.0, 1.0).await;
    assert_eq!(
        damage_events(&a, &ev, a.entity()).len(),
        1,
        "precondition: damaging fall\n{}",
        ctx(&ev)
    );
    assert!(
        ev.of(|p| matches!(p, Cb::HurtAnimation { .. })).is_empty(),
        "{}",
        ctx(&ev)
    );
}
macro_rules! fall_sound {
    ($($(#[$doc:meta])* $name:ident: height = $h:expr, sound = $snd:literal;)*) => {$(
        $(#[$doc])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let (s, a, b) = setup_two().await;
            let mb = b.mark();
            let (n, _fd, ev_a) = drop_on_spawn(&s, &a, $h, 1.0).await;
            let ev_b = b.events_since(mb);
            let at_landing: Vec<_> = sounds(&ev_b).into_iter().filter(|x| x.0 == n + 1).map(|x| (x.1, x.2, x.3, x.4)).collect();
            assert!(at_landing.contains(&($snd.to_string(), PLAYERS, 1.0, 1.0)), "observer must hear {} (PLAYERS, 1.0, 1.0) at landing; got {at_landing:?}", $snd);
            assert!(at_landing.contains(&("block.grass.fall".to_string(), PLAYERS, 0.5, 0.75)), "observer must hear block.grass.fall (PLAYERS, 0.5, 0.75); got {at_landing:?}");
            let own: Vec<_> = sounds(&ev_a).into_iter().filter(|x| x.1.ends_with("_fall") || x.1.ends_with(".fall")).collect();
            assert!(own.is_empty(), "Player.playSound excludes the falling player; it received {own:?}");
        }
    )*};
}
fall_sound! {
    /// VANILLA: LivingEntity.getFallDamageSound: dmg > 4 ? big : small;
    ///   Player.getFallSounds = PLAYER_SMALL_FALL / PLAYER_BIG_FALL, played by
    ///   Player.playSound (source PLAYERS, volume 1.0, pitch 1.0, excluding
    ///   the player). playBlockFallSound adds the grass SoundType fall sound
    ///   at volume 1.0 × 0.5 and pitch 1.0 × 0.75 (SoundType.GRASS). 7 blocks
    ///   → 4 damage → small.
    /// EXPECT: observer hears entity.player.small_fall and block.grass.fall at
    ///   n+1; the faller hears neither.
    /// DETECTS: wrong small/big threshold, sounds echoed to the faller.
    fall_four_damage_plays_small_fall_to_others: height = 7.0, sound = "entity.player.small_fall";
    /// VANILLA: 8 blocks → 5 damage (> 4) → PLAYER_BIG_FALL.
    /// EXPECT: observer hears entity.player.big_fall and block.grass.fall at n+1.
    fall_five_damage_plays_big_fall_to_others: height = 8.0, sound = "entity.player.big_fall";
}
/// VANILLA: causeFallDamage plays fall sounds only when dmg > 0; a 3.5-block
///   fall deals 0 → no small_fall/big_fall sound for anyone.
/// EXPECT: observer receives no *_fall sound within 5 ticks of landing.
/// DETECTS: fall sounds for harmless landings.
#[tokio::test(start_paused = true)]
async fn harmless_fall_plays_no_fall_sound() {
    let (s, a, b) = setup_two().await;
    let mb = b.mark();
    let (_n, _fd, _ev) = drop_on_spawn(&s, &a, 3.5, 1.0).await;
    let snd: Vec<_> = sounds(&b.events_since(mb))
        .into_iter()
        .filter(|x| x.1.contains("fall"))
        .collect();
    assert!(snd.is_empty(), "{snd:?}");
}
/// VANILLA: Player.causeFallDamage returns false when `abilities.mayfly`
///   (creative), before any damage.
/// EXPECT: no SetHealth and no DamageEvent after a 20-block creative fall.
#[tokio::test(start_paused = true)]
async fn creative_takes_no_fall_damage() {
    let (s, a) = setup().await;
    s.fixture_game_mode(&a, 1).await;
    s.tick(2).await;
    let (n, _fd, ev) = drop_on_spawn(&s, &a, 20.0, 1.0).await;
    assert_eq!(observed(&ev, n, 5), vec![], "{}", ctx(&ev));
    assert!(damage_events(&a, &ev, a.entity()).is_empty());
}
/// VANILLA: LivingEntity.aiStep: `if (hasEffect(SLOW_FALLING) ||
///   hasEffect(LEVITATION)) resetFallDistance()` every tick, so a descent of
///   0.5 blocks per tick never accumulates more than the landing packet's
///   own 0.5.
/// EXPECT: no damage after descending 10 blocks at 0.5/tick with slow falling.
/// DETECTS: slow falling not preventing fall damage.
#[tokio::test(start_paused = true)]
async fn slow_falling_prevents_fall_damage() {
    let (s, a) = setup().await;
    s.fixture_effect(&a, "slow_falling", 0, 2000).await;
    s.tick(2).await;
    let (n, _fd, ev) = drop_on_spawn(&s, &a, 10.0, 0.5).await;
    assert_eq!(observed(&ev, n, 5), vec![], "{}", ctx(&ev));
}
/// VANILLA: Player.actuallyHurt: absorption absorbs first (`dmg = max(dmg -
///   absorption, 0)`); with 4 absorption (Absorption I) a 7-block fall (4
///   damage) leaves health at 20. AbsorptionMobEffect.applyEffectTick returns
///   `absorption > 0`, so on the next tick (n+1) tickServer fails and the
///   effect is removed (RemoveMobEffect).
/// EXPECT: no SetHealth below 20; RemoveMobEffect(absorption) at n+1;
///   absorption entity data 0.0.
/// DETECTS: absorption ignored, empty absorption effect lingering.
#[tokio::test(start_paused = true)]
async fn absorption_soaks_fall_and_effect_ends_when_depleted() {
    let (s, a) = setup().await;
    s.fixture_effect(&a, "absorption", 0, 2400).await;
    s.tick(2).await;
    let (n, _fd, ev) = drop_on_spawn(&s, &a, 7.0, 1.0).await;
    let me = a.entity();
    let abs = vanilla::mob_effect("absorption");
    assert!(
        observed(&ev, n, 5).iter().all(|x| x.1 == 20.0),
        "health must stay 20:\n{}",
        ctx(&ev)
    );
    let rem: Vec<u64> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::RemoveMobEffect { id, effect } if id == me && effect == abs => Some(e.tick),
            _ => None,
        })
        .collect();
    assert_eq!(rem, vec![n + 1], "{}", ctx(&ev));
    assert_eq!(
        meta(&ev, me, META_ABSORPTION).last().map(|x| x.1.clone()),
        Some(MetaValue::Float(0.0))
    );
}
