//! Damage feedback packets: DamageEvent, HurtAnimation, sounds, particles,
//! entity data, swing animation and food exhaustion.
//!
//! VANILLA:
//! - `LivingEntity.hurtServer` (full hit) → `ServerLevel.broadcastDamageEvent`
//!   → `sendToTrackingPlayersAndSelf(new ClientboundDamageEventPacket(entity, source))`:
//!   type holder index in the synced damage_type registry, cause/direct entity
//!   ids, `sourcePositionRaw()` (null for entity sources → absent).
//! - `dealDefaultKnockback` → `indicateDamage(xd, zd)` (not blocked) →
//!   `ServerPlayer.indicateDamage`: `hurtDir = (float)(Mth.atan2(zd, xd) *
//!   57.2957763671875D - yRot)`, `connection.send(ClientboundHurtAnimationPacket(this))`
//!   to the victim only.
//! - `playHurtSound` → `makeSound(getHurtSound)` → `Player.playSound` →
//!   `level.playSound(this /* excluded */, x, y, z, sound, PLAYERS, getSoundVolume() 1.0,
//!   getVoicePitch() 1.0 (Player override))`; player_attack has default effects
//!   HURT → `entity.player.hurt` (`DamageEffects.HURT`).
//! - Attack sounds: `Player.playServerSideSound` → `level.playSound(null, x, y, z,
//!   sound, PLAYERS, 1, 1)` (everyone nearby, attacker included).
//! - `SoundEvent.STREAM_CODEC` = `ByteBufCodecs.holder(SOUND_EVENT, DIRECT)`:
//!   built-in sounds are registry references (VarInt id + 1), not inline.
//! - `Player.damageStatsAndHearts`: actual damage > 2 → DAMAGE_INDICATOR,
//!   count `(int)(damage * 0.5D)`, at (x, getY(0.5), z), dist (0.1, 0, 0.1),
//!   speed 0.2 (all axes), to every player within 32 blocks.
//! - Health is synched entity data (LivingEntity index 9) → trackers get
//!   ClientboundSetEntityDataPacket (`ServerEntity.sendDirtyEntityData`).
//! - `handleAttack` never swings; `handlePunch` → `swing(MAIN_HAND, anim,
//!   sendToSwingingEntity = false)` → ClientboundSwingAnimationPacket to
//!   trackers only.
//! - Exhaustion: `Player.attack` `causeFoodExhaustion(0.1F)`;
//!   `Player.actuallyHurt` `causeFoodExhaustion(source.getFoodExhaustion())`
//!   (player_attack.json exhaustion 0.1); `FoodData.tick`: exhaustion > 4 →
//!   −4 and, with saturation 0, food − 1.
use super::formulas::*;
use super::*;
use crate::vanilla_likeness::harness::codec::Rd;

/// VANILLA: DamageEvent(B, player_attack, A, A, absent) to the victim (self).
/// EXPECT: exactly one such packet at B.
/// DETECTS: wrong damage type index, missing cause/direct, a source position
///   for melee damage.
#[tokio::test(start_paused = true)]
async fn damage_event_to_victim() {
    let f = duel(None, &[]).await;
    let m = f.b.mark();
    f.a_hits(f.b.entity()).await;
    let a = f.a.entity();
    assert_eq!(
        damage_events(&f.b.events_since(m), f.b.entity()),
        vec![(player_attack_type(&f.b), a, a, None)]
    );
}

/// VANILLA: the same DamageEvent to players tracking the victim.
/// EXPECT: exactly one at A.
/// DETECTS: observers missing hurt feedback.
#[tokio::test(start_paused = true)]
async fn damage_event_to_tracking_attacker() {
    let f = duel(None, &[]).await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    let a = f.a.entity();
    assert_eq!(
        damage_events(&f.a.events_since(m), f.b.entity()),
        vec![(player_attack_type(&f.a), a, a, None)]
    );
}

/// VANILLA: HurtAnimation yaw = atan2(0, -2)·57.2957763671875 − 90 (B yaw).
/// EXPECT: B receives HurtAnimation(B, that float) once.
/// DETECTS: wrong hurt direction formula / reference yaw.
#[tokio::test(start_paused = true)]
async fn hurt_animation_yaw_to_victim() {
    let f = duel(None, &[]).await;
    let m = f.b.mark();
    f.a_hits(f.b.entity()).await;
    let got: Vec<_> =
        f.b.events_since(m)
            .iter()
            .filter_map(|e| match e.pkt {
                Cb::HurtAnimation { id, yaw } => Some((id, yaw)),
                _ => None,
            })
            .collect();
    assert_eq!(
        got,
        vec![(
            f.b.entity(),
            hurt_dir(A_POS[0] - B_POS[0], A_POS[2] - B_POS[2], YAW_NEG_X)
        )]
    );
}

/// VANILLA: `ServerPlayer.indicateDamage` uses `this.connection.send` → only
///   the victim. Observers animate from the DamageEvent.
/// EXPECT: A receives no HurtAnimation.
/// DETECTS: HurtAnimation broadcast to trackers.
#[tokio::test(start_paused = true)]
async fn hurt_animation_not_sent_to_attacker() {
    let f = duel(None, &[]).await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    let n =
        f.a.events_since(m)
            .iter()
            .filter(|e| matches!(e.pkt, Cb::HurtAnimation { .. }))
            .count();
    assert_eq!(n, 0, "HurtAnimation is self-only in vanilla");
}

/// VANILLA: entity.player.hurt at B, PLAYERS, volume 1.0, pitch 1.0.
/// EXPECT: A hears it exactly once with those parameters.
/// DETECTS: generic hurt sound, random pitch, wrong source.
#[tokio::test(start_paused = true)]
async fn victim_hurt_sound_heard_by_attacker() {
    let f = duel(None, &[]).await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    let s: Vec<_> = sounds(&f.a.events_since(m))
        .into_iter()
        .filter(|s| s.name == "entity.player.hurt")
        .map(|s| (s.source, s.pos, s.volume, s.pitch))
        .collect();
    assert_eq!(s, vec![(SRC_PLAYERS, sound_pos(B_POS), 1.0, 1.0)]);
}

/// VANILLA: `Player.playSound` excludes the player itself.
/// EXPECT: the hit lands (B's health drops below 20 and the attacker A
///   receives `entity.player.hurt`), and B does not receive
///   `entity.player.hurt`.
/// DETECTS: doubled hurt sound for the victim (client plays it locally from
///   the DamageEvent).
/// CORRECTION 2026-12-06 (authorized change to an approved contract): the
///   only assertion was negative, so the test also passed if the hit never
///   landed or no hurt sound was played at all. The exclusion requirement is
///   unchanged; positive evidence of the hit and the sound is now required.
#[tokio::test(start_paused = true)]
async fn victim_does_not_receive_own_hurt_sound() {
    let f = duel(None, &[]).await;
    let m = f.b.mark();
    let ma = f.a.mark();
    f.a_hits(f.b.entity()).await;
    assert!(
        health(&f.b) < 20.0,
        "precondition: the hit must land on B (health {})",
        health(&f.b)
    );
    assert!(
        has_sound(&f.a.events_since(ma), "entity.player.hurt"),
        "precondition: the hurt sound must be played (attacker A hears it); sounds at A: {:?}",
        sound_names(&f.a.events_since(ma))
    );
    assert!(
        !has_sound(&f.b.events_since(m), "entity.player.hurt"),
        "sounds at B: {:?}",
        sound_names(&f.b.events_since(m))
    );
}

/// VANILLA: full-strength axe hit (no crit, no sweep) → PLAYER_ATTACK_STRONG
///   at A, PLAYERS, 1, 1, heard by attacker and victim.
/// EXPECT: one strong sound at A and one at B.
/// DETECTS: missing attack sounds, sound only for the attacker.
#[tokio::test(start_paused = true)]
async fn strong_attack_sound_heard_by_both() {
    let f = duel(Some("diamond_axe"), &[]).await;
    let (ma, mb) = (f.a.mark(), f.b.mark());
    f.a_hits(f.b.entity()).await;
    for (who, ev) in [("A", f.a.events_since(ma)), ("B", f.b.events_since(mb))] {
        let s: Vec<_> = sounds(&ev)
            .into_iter()
            .filter(|s| s.name == "entity.player.attack.strong")
            .map(|s| (s.source, s.pos, s.volume, s.pitch))
            .collect();
        assert_eq!(
            s,
            vec![(SRC_PLAYERS, sound_pos(A_POS), 1.0, 1.0)],
            "strong attack sound at {who}"
        );
    }
}

/// VANILLA: built-in sound events are sent as registry references.
/// EXPECT: every sound packet A receives for a hit is a registry reference
///   (holder id + 1), none inline.
/// DETECTS: inline (direct) sound holders for registered sounds.
#[tokio::test(start_paused = true)]
async fn attack_sounds_use_registry_references() {
    let f = duel(Some("diamond_axe"), &[]).await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    let s = sounds(&f.a.events_since(m));
    assert!(!s.is_empty(), "no sounds at all");
    let inline: Vec<_> = s
        .iter()
        .filter(|s| s.inline)
        .map(|s| s.name.clone())
        .collect();
    assert!(
        inline.is_empty(),
        "inline sound holders for registered sounds: {inline:?}"
    );
}

fn indicator(ev: &[Event]) -> Vec<([f64; 3], [f32; 3], [f32; 3], i32, bool, bool)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Particles {
                particle,
                long_distance,
                always,
                pos,
                dist,
                speed,
                count,
                ..
            } if particle.name() == "damage_indicator" => {
                Some((*pos, *dist, *speed, *count, *long_distance, *always))
            }
            _ => None,
        })
        .collect()
}
fn indicator_at_b(count: i32) -> ([f64; 3], [f32; 3], [f32; 3], i32, bool, bool) {
    (
        [B_POS[0], B_POS[1] + f64::from(1.8f32) * 0.5, B_POS[2]],
        [0.1, 0.0, 0.1],
        [0.2, 0.2, 0.2],
        count,
        false,
        false,
    )
}

/// VANILLA: 9 damage (diamond axe) → count (int)(4.5) = 4 at B mid-height.
/// EXPECT: exactly one DAMAGE_INDICATOR packet with those fields at A and at B.
/// DETECTS: wrong count, position or spread; particles for only one player.
#[tokio::test(start_paused = true)]
async fn damage_indicator_particles_for_nine() {
    let f = duel(Some("diamond_axe"), &[]).await;
    let (ma, mb) = (f.a.mark(), f.b.mark());
    f.a_hits(f.b.entity()).await;
    assert_eq!(
        indicator(&f.a.events_since(ma)),
        vec![indicator_at_b(4)],
        "at A"
    );
    assert_eq!(
        indicator(&f.b.events_since(mb)),
        vec![indicator_at_b(4)],
        "at B"
    );
}

/// VANILLA: `actualDamage > 2.0F` is strict: exactly 2.0 (wooden pickaxe)
///   sends no indicator.
/// EXPECT: no DAMAGE_INDICATOR packet.
/// DETECTS: `>=` threshold.
#[tokio::test(start_paused = true)]
async fn no_damage_indicator_for_exactly_two() {
    let f = duel(Some("wooden_pickaxe"), &[]).await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    assert_eq!(indicator(&f.a.events_since(m)), vec![], "2.0 damage");
}

/// VANILLA: 2.5 (wooden shovel) → count (int)(1.25) = 1.
/// EXPECT: one packet with count 1.
/// DETECTS: rounding instead of truncation.
#[tokio::test(start_paused = true)]
async fn damage_indicator_count_truncates() {
    let f = duel(Some("wooden_shovel"), &[]).await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    assert_eq!(
        indicator(&f.a.events_since(m)),
        vec![indicator_at_b(1)],
        "2.5 damage"
    );
}

/// VANILLA: indicator uses the health actually lost, so armour lowers it:
///   7 vs full diamond → 20 − after_armor(7, 20, 8); lost < 2 → no particles.
/// EXPECT: no DAMAGE_INDICATOR packet.
/// DETECTS: indicator computed from pre-armour damage.
#[tokio::test(start_paused = true)]
async fn damage_indicator_uses_health_lost() {
    let items = [
        (HEAD, "diamond_helmet", 1),
        (CHEST, "diamond_chestplate", 1),
        (LEGS, "diamond_leggings", 1),
        (FEET, "diamond_boots", 1),
    ];
    let f = duel(Some("diamond_sword"), &items).await;
    assert!(
        after_armor(7.0, 20.0, 8.0) <= 2.0,
        "precondition of this test's arithmetic"
    );
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    assert_eq!(indicator(&f.a.events_since(m)), vec![], "armoured victim");
}

/// VANILLA: tracker receives SetEntityData(B, [9 → 13.0]).
/// EXPECT: A's view of B's health meta is 13.0.
/// DETECTS: health not synced to observers (health bars/plugins).
#[tokio::test(start_paused = true)]
async fn victim_health_synced_to_tracker() {
    let f = duel(Some("diamond_sword"), &[]).await;
    f.a_hits(f.b.entity()).await;
    assert_eq!(tracked_health(&f.a, f.b.entity()), Some(13.0));
}

fn swings(ev: &[Event]) -> Vec<i32> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::SWING_ANIMATION)
        .map(|e| Rd::new(&e.raw).varint().expect("SwingAnimation entity id"))
        .collect()
}

/// VANILLA: `handleAttack` → `Player.attack` contains no swing; only the
///   client's Punch causes a swing broadcast.
/// EXPECT: neither A nor B receives a SwingAnimation for an Attack packet alone.
/// DETECTS: server-generated swings (double swing animations for observers).
#[tokio::test(start_paused = true)]
async fn attack_alone_does_not_swing() {
    let f = duel(None, &[]).await;
    let (ma, mb) = (f.a.mark(), f.b.mark());
    f.a_hits(f.b.entity()).await;
    assert_eq!(swings(&f.a.events_since(ma)), Vec::<i32>::new(), "at A");
    assert_eq!(swings(&f.b.events_since(mb)), Vec::<i32>::new(), "at B");
}

/// VANILLA: Punch → `swing(MAIN_HAND, anim, false)` → trackers only.
/// EXPECT: B receives SwingAnimation(A); A receives none.
/// DETECTS: swing not broadcast, or echoed to the swinging player.
#[tokio::test(start_paused = true)]
async fn punch_swing_goes_to_trackers_only() {
    let f = duel(None, &[]).await;
    let (ma, mb) = (f.a.mark(), f.b.mark());
    f.a.send(out::punch());
    f.s.tick(2).await;
    assert_eq!(swings(&f.b.events_since(mb)), vec![f.a.entity()], "at B");
    assert_eq!(swings(&f.a.events_since(ma)), Vec::<i32>::new(), "at A");
}

/// VANILLA: attacker exhaustion +0.1 per successful hit: 3.95 → 4.05 > 4 →
///   with saturation 0, food 20 → 19.
/// EXPECT: A's food 19 two ticks after the hit.
/// DETECTS: no attack exhaustion.
#[tokio::test(start_paused = true)]
async fn attack_exhausts_attacker() {
    let f = duel(None, &[]).await;
    f.s.fixture_vitals(&f.a, 20.0, 20, 0.0, 3.95).await;
    f.a_hits(f.b.entity()).await;
    assert_eq!(
        food(&f.a),
        19,
        "attacker food after one hit at exhaustion 3.95"
    );
}

/// VANILLA: 3.85 + 0.1 = 3.95, not > 4 → food unchanged.
/// EXPECT: A's food stays 20.
/// DETECTS: exhaustion cost larger than 0.1.
#[tokio::test(start_paused = true)]
async fn attack_exhaustion_is_point_one() {
    let f = duel(None, &[]).await;
    f.s.fixture_vitals(&f.a, 20.0, 20, 0.0, 3.85).await;
    f.a_hits(f.b.entity()).await;
    assert_eq!(
        food(&f.a),
        20,
        "attacker food after one hit at exhaustion 3.85"
    );
}

/// VANILLA: victim exhaustion +0.1 (player_attack.json `exhaustion`).
/// EXPECT: B (exhaustion 3.95, saturation 0) drops to food 19.
/// DETECTS: damage taken not exhausting the victim.
#[tokio::test(start_paused = true)]
async fn damage_exhausts_victim() {
    let f = duel(None, &[]).await;
    f.s.fixture_vitals(&f.b, 20.0, 20, 0.0, 3.95).await;
    f.a_hits(f.b.entity()).await;
    assert_eq!(
        food(&f.b),
        19,
        "victim food after one hit at exhaustion 3.95"
    );
}
