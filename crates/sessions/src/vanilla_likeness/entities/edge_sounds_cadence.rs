//! `entities::edge_sounds_cadence` — the ambient-sound interval bound after
//! a hurt sound (Awaiting validation).
//!
//! `Mob.playHurtSound` resets the ambient counter to
//! `-getAmbientSoundInterval()` = -80 (`Mob.java:336-343`, interval default
//! 80 at `:313-315`) BEFORE the hurt sound plays. `baseTick` fires the next
//! ambient only when `nextInt(1000) < ambientSoundTime` (post-increment
//! compare, `Mob.java:322-333`), so after a hurt at tick t:
//! - ticks t+1 .. t+81: the counter is <= 0 — firing is IMPOSSIBLE
//!   (`nextInt(1000) >= 0`, and the compare at t+81 sees 0);
//! - tick t+82: first possible fire (counter 1, roll must be 0, p = 1/1000);
//! - tick t+1081: guaranteed fire (counter 1000 > every possible roll).
//! The edge_ai_ambient slice owns the FIRST-sound bound of a fresh mob and
//! explicitly left this inter-sound gap untested; this file owns it.
//!
//! The witness steps one tick at a time on stock so every packet carries its
//! exact arrival tick (the long exact-tick witness slot: ~1081 stepped ticks).

use super::edge_sounds_support::*;
use super::edge_spawn_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::out;

/// VANILLA: `Mob.java` `playHurtSound` -> `resetAmbientSoundTime`
/// (`ambientSoundTime = -getAmbientSoundInterval()` = -80) then
/// `LivingEntity.playHurtSound` -> `makeSound(getHurtSound)`; afterwards
/// `baseTick`'s `nextInt(1000) < ambientSoundTime++` cannot fire until the
/// counter exceeds 0 (tick t+82 at the earliest) and must fire by the time
/// it exceeds 999 (tick t+1081 at the latest).
/// PATH: summon NoAI zombie -> landed punch (hurt sound at tick t) ->
///   per-tick stepping -> the next `entity.zombie.ambient`.
/// EXPECT: the hurt sound arrives (positive evidence the reset ran); ZERO
///   zombie ambients in ticks t+1..t+81; the first zombie ambient in
///   t+82..t+1081 equals `entity.zombie.ambient` exactly (`Zombie.java:312`)
///   with source HOSTILE, volume 1.0 and a voice pitch in (0.8, 1.2).
/// WHY: pure integer arithmetic on `ambientSoundTime` (see the module
/// header); no RNG outcome is predicted — only the impossible band and the
///   guaranteed band, which hold for every seed.
/// DETECTS: ambient cadence not implemented; ambient sounding inside the
///   impossible band (counter not reset, or reset to the wrong value);
///   ambient later than the 1081-tick guarantee (interval not 80, or the
///   reset skipped); wrong id/source/volume on the post-hurt ambient.
/// LIMITS: stock witness steps ~1081 single ticks (the designated long
///   exact-tick witness; run it with --test-threads=1). The zombie is NoAI
///   and the observer creative, so neither moves nor targets on stock; a
///   backend ignoring NoAI could wander the zombie out of the 16-block sound
///   range late in the window (SmolMC emits no ambient at all today, so its
///   failure is the designed MISSING row at the guaranteed band). Ambients
///   that fired BEFORE the hurt tick are outside the contract (the reset
///   discards the prior schedule) and are not asserted.
async fn scenario_ambient_interval_after_hurt(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let zombie_pos = [2.5, 64.0, 2.5];
    let mark0 = c.mark();
    let z = summon(b, &c, "zombie", zombie_pos, "{NoAI:1b}").await.id;
    b.quiet().await;

    // Landed punch: the hurt sound is the positive evidence that
    // `Mob.playHurtSound` (and its reset) ran.
    c.send_all(vec![out::attack(z), out::client_tick_end()]);
    b.quiet().await;
    b.tick(3).await;
    b.quiet().await;
    let hev = c.events_since(mark0);
    let hev_hits = sound_hits(&hev);
    let hurts = hits_named(&hev_hits, sound_ids("zombie", "hurt"));
    assert!(
        !hurts.is_empty(),
        "precondition: the zombie hurt sound never arrived — the reset \
         contract cannot be observed:\n{}",
        fmt_events(&hev)
    );
    // The hurt packet's tick is t; the zombie must still be alive (1 damage
    // on 20 health) and the ambient window starts at t+1.
    let t = hurts[0].tick;
    assert!(
        !entity_events(&hev, z).iter().any(|(_, e)| *e == 3),
        "precondition: the punch killed the zombie:\n{}",
        fmt_events(&hev)
    );

    // Step one tick at a time through the whole guaranteed band.
    let mut first_ambient: Option<SoundHit> = None;
    let mut violations: Vec<String> = Vec::new();
    for k in 1..=1081u64 {
        b.tick(1).await;
        b.quiet().await;
        let ev = c.events_since(mark0);
        let amb: Vec<SoundHit> = hits_named(&sound_hits(&ev), sound_ids("zombie", "ambient"))
            .into_iter()
            .filter(|h| h.tick > t)
            .map(|h| (*h).clone())
            .collect();
        if let Some(h) = amb.first() {
            if first_ambient.is_none() {
                if k <= 81 {
                    violations.push(format!(
                        "ambient '{}' at tick {} = t+{k}: inside the IMPOSSIBLE band \
                         (t+1..t+81 — the counter cannot exceed 0 there)",
                        h.name, h.tick
                    ));
                }
                first_ambient = Some((*h).clone());
            }
            break;
        }
    }
    // Keep stepping is unnecessary once found; if the loop finished without
    // a hit the guarantee was violated.
    let Some(h) = first_ambient else {
        panic!(
            "Mob.baseTick guarantees the post-hurt ambient by t+1081 (counter \
             -80+k-1 > 999); no entity.zombie.ambient arrived in t+1..t+1081 \
             (hurt at tick {t}):\n{}",
            fmt_events(&c.events_since(mark0))
        );
    };
    assert!(
        violations.is_empty(),
        "cadence violations:\n{}",
        violations.join("\n")
    );
    let mut failures: Vec<String> = Vec::new();
    if h.name != "entity.zombie.ambient" {
        failures.push(format!("id '{}' != entity.zombie.ambient", h.name));
    }
    if h.source != SRC_HOSTILE {
        failures.push(format!("source {} != 5 (HOSTILE)", h.source));
    }
    if h.volume != 1.0 {
        failures.push(format!(
            "volume {} != 1.0 (LivingEntity.getSoundVolume)",
            h.volume
        ));
    }
    if !voice_pitch_ok(h.pitch) {
        failures.push(format!("pitch {} outside (0.8, 1.2)", h.pitch));
    }
    let arrived = h.tick.saturating_sub(t);
    if !(82..=1081).contains(&arrived) {
        failures.push(format!(
            "first post-hurt ambient arrived at t+{arrived}, outside [82, 1081]"
        ));
    }
    assert!(
        failures.is_empty(),
        "post-hurt ambient row (hurt t={t}, ambient tick {}):\n{}",
        h.tick,
        failures.join("\n")
    );
    c.assert_healthy();
}

dual! {
    ambient_after_hurt_is_impossible_before_82_and_guaranteed_by_1081 => scenario_ambient_interval_after_hurt();
}
