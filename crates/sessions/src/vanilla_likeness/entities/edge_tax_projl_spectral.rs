//! `edge_tax_projl` LAW rows — SPECTRAL ARROW family (S1, stock-only ×2).
//! Effect-row decode follows the probe P5 pattern (`edge_tax_projl_probe.rs`)
//! and the glow-200 default dual at `combat/pvp_ammo.rs:484` is CITED, not
//! re-authored (memo S1 "absent(=200, cite pvp_ammo)"). Status: AWAITING
//! VALIDATION.
//!
//! VICTIM SURFACE (gate-3 red diagnosis, shard-55emodtd): the glow law is
//! ONLY observable on a PLAYER victim. `UpdateMobEffect` travels on the
//! AFFECTED player's OWN connection (ServerPlayer.java:1850-1853
//! `onEffectAdded` -> `connection.send`; cited by edge_proj3_stock.rs:975/
//! :1172-1175 "UpdateMobEffect is NOT tracker-broadcast"). For a NON-player
//! victim (cow — shard-55emodtd dump: arrow hit + knockback vel [0, 0.36,
//! 0.4] observed, ZERO effect/damage packets in the window) the glow is
//! `LivingEntity.onEffectAdded` (:1120-1126) `effectsDirty = true` ->
//! `updateGlowingStatus` (:942-948) shared flag 6 only — and the harness
//! MoveEntity decode reads `props & 1` (on_ground) ONLY (packets.rs:1776-
//! 1780), never the glow bit. So S1 targets the rig PLAYER (the observer's
//! own window receives the packet); the mob path is cited, not re-authored.

use super::edge_breed_support::await_event;
use super::edge_phys_support::GROUND;
use super::edge_tax_equine_support::*;
use super::edge_tax_projl_support::{removed_at, stock_witness};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::vanilla;

/// S1 (one per duration rung) — the spectral glow ladder on a flying hit: a
/// motion-summoned spectral arrow that hits the player applies GLOWING with
/// amplifier 0 and duration == the arrow's NBT `Duration` (default 200 when
/// absent — the absent rung is covered by the pvp_ammo glow-200 dual,
/// cited), and the arrow is discarded after the entity hit.
///
/// VANILLA: `SpectralArrow.java:19-20` DEFAULT_DURATION 200;
///   `readAdditionalSaveData` (:54) `getIntOr("Duration", 200)`;
///   `doPostHurtEffects` (:43-48) `MobEffectInstance(GLOWING, this.duration,
///   0)` + `addEffect` — on the player victim the packet rides their own
///   connection (ServerPlayer.java:1850-1853); `onHitEntity` (:536-538)
///   discards the non-piercing arrow after a successful hurt. GEOMETRY:
///   point-blank overlap does NOT trigger the arrow collision (shard-
///   1y_abwy9 dump: an arrow spawned INSIDE the cow bb fell through it
///   untouched) — the arrow is summoned 0.8 blocks short of the player bb
///   with Motion [0,0,0.5] so the second physics tick enters the bb with
///   real motion (the standard arrow-hit shape; the shard-55emodtd cow dump
///   confirms the approach hits: knockback vel one tick after summon).
/// EXPECT: exactly one UpdateMobEffect(glowing, 0, D) on the player at the
///   hit tick; the arrow's RemoveEntities within 10 ticks of the hit.
/// DETECTS: a wrong duration rung, a non-zero amplifier, a missing glow,
///   an arrow that neither hits nor discards.
/// LIMITS: the player also takes the arrow's base damage (ceil of speed ×
///   2 — not asserted here); no other effects in the scene.
async fn sc_spectral_glow_duration(b: &Backend, dur: i32) {
    let c = rig(b, "ProjlS1", [20.5, GROUND, 20.5]).await;
    let player = c.entity();
    let m2 = c.mark();
    // 0.8 blocks short of the player bb (z >= 20.2), approaching at 0.5/t.
    let (_, arrow, _, _) = summon_wait_trim(
        b,
        &c,
        "spectral_arrow",
        [20.5, GROUND + 0.6, 19.4],
        &format!("{{Duration:{dur},Motion:[0.0d,0.0d,0.5d]}}"),
    )
    .await;
    let glowing = vanilla::mob_effect("glowing");
    let ev = await_event(b, &c, m2, 10, "the spectral arrow glows the player", |ev| {
        ev.iter().any(|e| {
            matches!(&e.pkt,
                    Cb::UpdateMobEffect { id: t, effect, amplifier, duration, .. }
                    if *t == player && *effect == glowing && *amplifier == 0 && *duration == dur)
        })
    })
    .await;
    let rows: Vec<u64> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::UpdateMobEffect {
                id,
                effect,
                amplifier,
                duration,
                ..
            } if *id == player && *effect == glowing && *amplifier == 0 && *duration == dur => {
                Some(e.tick)
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        rows.len(),
        1,
        "S1(Duration {dur}): exactly one UpdateMobEffect(glowing, 0, {dur}) \
         on the player (SpectralArrow.java:43-48; the packet rides the \
         victim's own connection, ServerPlayer.java:1850-1853), got \
         {rows:?}:\n{}",
        fmt_events(&ev)
    );
    let hit = rows[0];
    b.tick_bulk(10).await;
    let ev = c.events_since(m2);
    let r = removed_at(&ev, arrow);
    assert!(
        r.is_some_and(|t| (hit..hit + 10).contains(&t)),
        "S1(Duration {dur}): the spectral arrow is discarded after the \
         entity hit (AbstractArrow.java:536-538), hit={hit}, got {r:?}:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

stock_witness! {
    edge_tax_projl_spectral_glow_duration_50 => sc_spectral_glow_duration(50);
    edge_tax_projl_spectral_glow_duration_100 => sc_spectral_glow_duration(100);
}
