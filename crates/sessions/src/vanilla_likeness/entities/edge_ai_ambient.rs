//! `entities::edge_ai_ambient` — mob ambient sound cadence bounds end to end
//! (Awaiting validation).
//!
//! The scenario runs once on SmolMC and once as an ignored stock witness
//! through `edge_spawn_support::dual!`. The expectation comes only from
//! `unz/net/minecraft/` (cited below).
use super::edge_ai_support::*;
use super::edge_spawn_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::fmt_events;

/// VANILLA: `world/entity/Mob.java`:
///   `baseTick`: `if (this.isAlive() && this.random.nextInt(1000) <
///   this.ambientSoundTime++) { this.resetAmbientSoundTime();
///   this.playAmbientSound(); }`; `ambientSoundTime` starts at 0 for a fresh
///   entity and `resetAmbientSoundTime` sets it to `-getAmbientSoundInterval()`
///   = -80. Since `random.nextInt(1000) <= 999`, the counter (which
///   increments once per baseTick from 0) exceeds any roll by its 1000th
///   increment at the latest: **the first ambient sound of a freshly spawned
///   mob is guaranteed within 1000 baseTicks of its first tick**.
///   `playAmbientSound` -> `makeSound(getAmbientSound())` ->
///   `LivingEntity.makeSound` -> `playSound(event, getSoundVolume(),
///   getVoicePitch())` -> `Entity.playSound` -> `Level.playSound(null, x, y,
///   z, ...)` -> `ServerLevel.playSound` -> `playerlist.broadcast(player, x,
///   y, z, sound.getRange(volume), dimension, ClientboundSoundPacket)`
///   (`ServerLevel.java:1127`); `SoundEvent.getRange` without a fixed range
///   is 16.0 * max(volume, 1) = 16.0 blocks, so the observer must be within
///   16 blocks of the mob to hear it.
///   `SoundEvents.ZOMBIE_AMBIENT = register("entity.zombie.ambient")`
///   (`sounds/SoundEvents.java:1811`, no fixed range).
///   The cadence is independent of AI (`baseTick` runs for every living
///   entity); a `{NoAI:1b}` zombie still plays it and never moves, keeping
///   the 16-block sound range exact on stock.
/// PATH: summon -> zombie baseTick each server tick -> ambientSoundTime
///   crosses the roll -> ClientboundSoundPacket(entity.zombie.ambient) to
///   players within 16 blocks of the zombie.
/// EXPECT: a creative observer hears `entity.zombie.ambient` from a zombie
///   spawned 8.0 blocks away within the 1020-tick detection window (the
///   source bound is 1000 baseTicks + the 1-tick spawn offset + chunk
///   granularity).
/// WHY: per-seed guarantee — `nextInt(1000)` is at most 999 and the counter
///   increments every baseTick, so the 1000th baseTick fires unconditionally.
///   The observer stays creative so the zombie never targets/attacks it for
///   the long window (and cannot kill it); on stock the NoAI flag keeps the
///   zombie at its spawn point inside the 16-block sound range. If a backend
///   lets the zombie drift (SmolMC ignores summon NBT), the observer steps
///   back toward the zombie whenever it passes 10 blocks, which keeps every
///   sound inside the 16-block broadcast range without changing what is
///   asserted.
/// DETECTS: mob ambient sounds never sent; ambient cadence not implemented;
///   sounds restricted to the wrong range.
/// LIMITS: only the first-sound bound is asserted (a second-sound gap check
///   would need up to 1080 more ticks per witness — runtime); the sound's
///   volume/pitch fields are not asserted (`makeSound` passes
///   `getSoundVolume()`/`getVoicePitch()`, whose values depend on the
///   species' sound volume/pitch accessors not re-verified here); the
///   inter-sound gap bound ([81, 1080] ticks after the -80 reset) is
///   source-derived but not wire-tested.
async fn scenario_ambient_first_sound_bound(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let z = summon(b, &c, "zombie", [8.5, 64.0, 0.5], "{NoAI:1b}").await;
    let mark = c.mark();
    // 51 chunks of 20 ticks = 1020 ticks >= the 1000-baseTick guarantee +
    // the spawn-tick offset + detection granularity.
    let mut done = false;
    for _ in 0..51 {
        // Keep the zombie within the 16-block sound broadcast range: a
        // no-op on stock (NoAI zombie never moves); on a backend where the
        // zombie drifts, the observer closes half the gap when it passes
        // 10 blocks.
        let (zpos, cpos) = {
            let st = c.st();
            (st.entities.get(&z.id).map(|e| e.pos), st.position)
        };
        if let (Some(zp), Some(cp)) = (zpos, cpos) {
            if horizontal_disp(zp, cp) > 10.0 {
                let np = [
                    cp[0] + (zp[0] - cp[0]) * 0.5,
                    cp[1],
                    cp[2] + (zp[2] - cp[2]) * 0.5,
                ];
                c.move_to(np, true);
                c.send(out::client_tick_end());
            }
        }
        b.tick_bulk(20).await;
        // sound_count matches both the numeric SoundEvent id and the inline
        // "minecraft:..." name a backend may send instead (SmolMC sends
        // sound: -1 with an inline name), so this does not miss the sound.
        if sound_count(&c.events_since(mark), "entity.zombie.ambient") > 0 {
            done = true;
            break;
        }
    }
    assert!(
        done,
        "Mob.baseTick guarantees the first ambient sound within 1000 baseTicks \
         (nextInt(1000) <= 999 < the counter after 1000 increments); no \
         entity.zombie.ambient reached the observer within 1020 ticks:\n{}",
        fmt_events(&c.events_since(mark))
    );
    c.assert_healthy();
}

dual! {
    zombie_first_ambient_sound_within_the_1000_tick_bound => scenario_ambient_first_sound_bound();
}
