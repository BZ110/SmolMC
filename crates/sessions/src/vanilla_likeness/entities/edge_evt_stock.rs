//! Stock-first EntityEvent catalog rows (`edge_evt`), SCOUT_INVENTORY §3 #2.
//! Status: awaiting independent validation.
//!
//! Every code whose 26.3 emission trigger needs a mob/item the SmolMC spawn
//! surface does not have (only cow/pig/sheep/zombie/skeleton/creeper +
//! tnt/lightning_bolt/snowball/egg/ender_pearl/arrow, `replication/mobs.rs`)
//! gets the full source-backed assertion here after a stock-reachable
//! fixture. On SmolMC the scenario fails at the first unsupported setup step
//! (typically `/summon` of the trigger mob) — a documented setup mask, not a
//! weakened test. The stock witness (`stock_` twin, `#[ignore]`d) is the
//! execution proof of the vanilla contract.
//!
//! All vanilla paths are relative to `unz/net/minecraft/`.

use super::edge_evt_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event};

/// Steps one tick at a time (per-tick event stamps on stock) until `pred`
/// holds on the watcher's window since `mark`, at most `max` ticks. Returns
/// the window (empty predicate result = caller asserts the failure).
async fn poll(
    b: &Backend,
    w: &Client,
    mark: usize,
    max: u64,
    pred: impl Fn(&[Event]) -> bool,
) -> Vec<Event> {
    for _ in 0..max {
        b.tick(1).await;
        b.quiet().await;
        let ev = w.events_since(mark);
        if pred(&ev) {
            return ev;
        }
    }
    w.events_since(mark)
}

/// VANILLA: `world/entity/decoration/ArmorStand.java` `hurtServer`
///   (lines 300-360): a non-creative player hitting an armor stand with a
///   `#minecraft:is_player_attack` damage type (`player_attack` is in the
///   tag, `data/minecraft/tags/damage_type/can_break_armor_stand.json`)
///   takes the incremental path when `level.getGameTime() - lastHit > 5`:
///   `broadcastEntityEvent(this, (byte) 32)` (ARMORSTAND_WOBBLE) +
///   `lastHit = time`. Within 5 ticks the stand instead goes to
///   `brokenByPlayer` + `kill` (RemoveEntities, no wobble). A creative
///   player kills it outright (`source.isCreativePlayer()`).
/// PATH: survival striker adjacent to a summoned armor stand ->
///   `out::attack` -> `hurtServer` -> wobble 32 or break.
/// EXPECT: hit 1 wobbles (event 32, stand alive); hit 2 ~1 tick later (diff
///   <= 5) breaks it (RemoveEntities, no second 32); on a fresh stand, hit
///   after a 10-tick pause (diff > 5) wobbles again.
/// WHY: the threshold is `> 5` on game time (`time - this.lastHit > 5L`);
///   32 = ARMORSTAND_WOBBLE (`EntityEvent.java:39` region).
/// DETECTS: wobble emitted instead of break within the threshold, a missing
///   wobble, break without removal, creative-style instant kill for a
///   survival player.
/// LIMITS: the exact `diff == 5` boundary is not asserted: the attack
///   processing tick has a +-1 harness offset, so "below" uses diff ~1 and
///   "above" uses diff ~11 (open question OQ-1 in the area doc).
async fn armor_stand_wobble_and_break(b: &Backend) {
    let w = watcher(b).await;
    // A creative attacker would kill the stand outright
    // (`ArmorStand.hurtServer`: `source.isCreativePlayer()` -> kill), so the
    // striker is a plain survival player.
    let striker = b.join("Striker").await;
    b.move_player(&striker, "Striker", [4.5, GROUND, 0.5], Some((90.0, 0.0)))
        .await;
    let stand = summon(b, &w, "armor_stand", [2.5, GROUND, 0.5], "{}").await;
    b.tick(2).await;
    b.quiet().await;

    // Hit 1: wobble.
    let m1 = w.mark();
    striker.send(out::attack(stand));
    let ev = poll(b, &w, m1, 5, |ev| has_evt(ev, stand, 32)).await;
    assert!(
        has_evt(&ev, stand, 32),
        "the first survival hit must wobble the stand (EntityEvent 32):\n{}",
        quiet(&ev)
    );
    assert!(
        !removed(&ev, stand),
        "the first hit must not break the stand:\n{}",
        quiet(&ev)
    );

    // Hit 2 immediately (game-time diff ~1 <= 5): break, no second wobble.
    let m2 = w.mark();
    striker.send(out::attack(stand));
    let ev2 = poll(b, &w, m2, 5, |ev| removed(ev, stand)).await;
    assert!(
        removed(&ev2, stand),
        "a hit within 5 ticks of the last must break the stand (RemoveEntities):\n{}",
        quiet(&ev2)
    );
    assert!(
        !has_evt(&ev2, stand, 32),
        "the breaking hit must not also wobble:\n{}",
        quiet(&ev2)
    );

    // Fresh stand, hit, pause 10 ticks (diff > 5), hit again: wobble twice.
    let stand2 = summon(b, &w, "armor_stand", [2.5, GROUND, 0.5], "{}").await;
    b.tick(2).await;
    let m3 = w.mark();
    striker.send(out::attack(stand2));
    let ev3 = poll(b, &w, m3, 5, |ev| has_evt(ev, stand2, 32)).await;
    let wob3 = evt_codes(&ev3, stand2).iter().filter(|&&c| c == 32).count();
    assert_eq!(
        wob3,
        1,
        "fresh stand wobbles exactly once on hit 1:\n{}",
        quiet(&ev3)
    );
    b.tick_bulk(10).await;
    let m4 = w.mark();
    striker.send(out::attack(stand2));
    // The >5-tick-pause wobble lands in THIS window (ev4 starts after the
    // first wobble), so ev4 must carry exactly one more 32 — two wobbles
    // across ev3+ev4, one per window.
    let ev4 = poll(b, &w, m4, 5, |ev| has_evt(ev, stand2, 32)).await;
    let wob4 = evt_codes(&ev4, stand2).iter().filter(|&&c| c == 32).count();
    assert_eq!(
        wob4,
        1,
        "after a >5-tick pause the stand must wobble once more (one 32 in \
         this window, two across both windows):\n{}",
        quiet(&ev4)
    );
    assert!(
        !removed(&ev4, stand2),
        "the second wobble hit must not break the stand:\n{}",
        quiet(&ev4)
    );
    striker.assert_healthy();
    w.assert_healthy();
}

/// VANILLA: `world/entity/npc/villager/Villager.java` `setLastHurtByMob`
///   (lines 607-621): when the villager is hurt by a living PLAYER,
///   `onReputationEvent(VILLAGER_HURT, ...)` runs and
///   `level.broadcastEntityEvent(this, (byte) 13)` (VILLAGER_ANGRY) fires on
///   the same server tick as the hurt processing.
/// PATH: creative operator adjacent to a summoned NoAI villager ->
///   `out::attack` -> `Villager.hurtServer` -> setLastHurtByMob -> 13 +
///   DamageEvent.
/// EXPECT: EntityEvent(villager, 13) within the attack window together with
///   the DamageEvent positive evidence that the hit landed.
/// WHY: 13 = VILLAGER_ANGRY; the broadcast sits directly in the
///   setLastHurtByMob override, which the hurt path calls synchronously.
/// DETECTS: missing angry event on villager hurt, angry event for non-player
///   attackers, angry event without the hurt.
/// LIMITS: one hit only; the villager's panic AI may move it afterwards
///   (NoAI keeps it put on stock; SmolMC is masked at the summon).
async fn villager_hurt_by_player_emits_angry(b: &Backend) {
    let w = watcher(b).await;
    let v = summon(b, &w, "villager", [2.5, GROUND, 0.5], STILL).await;
    b.tick(2).await;
    b.quiet().await;
    let m = w.mark();
    w.send(out::attack(v));
    let ev = poll(b, &w, m, 5, |ev| has_evt(ev, v, 13)).await;
    assert!(
        has_evt(&ev, v, 13),
        "hurting a villager with a player attack must emit EntityEvent 13:\n{}",
        quiet(&ev)
    );
    assert!(
        damaged(&ev, v) || hurt_anim(&ev, v),
        "PRECONDITION: the hit must land (DamageEvent/HurtAnimation) before the \
         angry event can mean anything:\n{}",
        quiet(&ev)
    );
    w.assert_healthy();
}

/// VANILLA: `world/entity/monster/zombie/ZombieVillager.java` `mobInteract`
///   (lines 167-182) + `startConverting` (lines 200-206): a golden apple on
///   a zombie villager that HAS weakness consumes the apple and runs
///   `startConverting(player, random.nextInt(2401) + 3600)`: DATA_CONVERTING
///   true, weakness removed, STRENGTH added (amplifier
///   `min(difficulty-1, 0)` = 0, duration 3600..6000) and
///   `broadcastEntityEvent(this, (byte) 16)` (ZOMBIE_CONVERTING).
///   26.3 effect-sync model: `LivingEntity.addEffect` (lines 1061-1082) and
///   `removeEffect`/`onEffectsRemoved` (lines 1109-1118, 1155-1179) only set
///   `effectsDirty` and send packets to PASSENGER players — a full
///   `UpdateMobEffect` list goes to a connection only via
///   `PlayerList.sendActiveEffects` (lines 488-496: join/respawn/mount).
///   Tracking players therefore see effect changes exclusively through the
///   `DATA_EFFECT_PARTICLES` entity-data sync: `updateDirtyEffects`
///   (lines 916-923) -> `updateSynchronizedMobEffectParticles`
///   (lines 935-941) publishes one `ENTITY_EFFECT` color particle per visible
///   effect — `MobEffect` particleFactory (`world/effect/MobEffect.java`
///   lines 56-65) = `ColorParticleOption(ENTITY_EFFECT, ARGB(255, color))`,
///   with WEAKNESS color 0x484D48 (`world/effect/MobEffects.java:33`) and
///   STRENGTH color 0xFFC700 (`MobEffects.java:20`).
/// PATH: summon NoAI zombie_villager -> `/effect give` weakness -> capture
///   the weakness particle sync -> operator holds a golden apple ->
///   `out::interact` -> mobInteract -> startConverting -> 16 + particle swap
///   + DATA_CONVERTING flag.
/// EXPECT: EntityEvent(zv, 16) within the interaction window; the zv's
///   synced particle list flips from [255,72,77,72] (ARGB of 0x484D48,
///   captured pre-cure) to [255,255,199,0] (ARGB of 0xFFC700) with the
///   weakness color gone; a Bool(true) entity-data value (DATA_CONVERTING)
///   appears in the window.
/// WHY: the duration bound is `nextInt(2401) + 3600`
///   (`ZombieVillager.java:174`); the amplifier is always 0 because
///   `min(difficulty.getId() - 1, 0) <= 0` for every difficulty id >= 1
///   (`ZombieVillager.java:205`).
/// DETECTS: missing converting event, cure without the effect swap, the
///   wrong particle colors (effect identity), a missing DATA_CONVERTING flag.
/// LIMITS: the STRENGTH amplifier/duration are NOT wire-observable to a
///   tracking player in 26.3 (no effect packets to trackers; the 3600..6000
///   conversion window is too long for a bounded test) — they stay cited
///   source facts. The DATA_CONVERTING metadata index is not asserted (only
///   its Bool(true) value). SmolMC cannot summon zombie_villager (setup mask).
async fn zombie_villager_cure_emits_converting(b: &Backend) {
    let w = watcher(b).await;
    let zv = summon(b, &w, "zombie_villager", [2.5, GROUND, 0.5], "{NoAI:1b}").await;
    let meff = w.mark();
    cmd(
        b,
        &w,
        "effect give @e[type=minecraft:zombie_villager,limit=1] minecraft:weakness 60 0",
        "Applied effect",
        "commands.effect.give.success",
    )
    .await;
    b.tick(2).await;
    b.quiet().await;
    // 26.3 never sends effect-change packets to tracking players (see the
    // doc block): the weakness state is observable only as the synced
    // ENTITY_EFFECT particle. Capture it before the cure.
    let weakness_particle: Vec<u8> = vec![255, 72, 77, 72]; // ARGB(255, 0x484D48)
    let strength_particle: Vec<u8> = vec![255, 255, 199, 0]; // ARGB(255, 0xFFC700)
    let ev_pre = w.events_since(meff);
    let pre = zv_particle_data(&ev_pre, zv);
    assert!(
        pre.contains(&weakness_particle),
        "weakness must reach the tracker as an ENTITY_EFFECT particle with \
         ARGB(255, 0x484D48) = [255,72,77,72], got {pre:?}:\n{}",
        quiet(&ev_pre)
    );
    b.set_hotbar_slots(&w, "Watcher", &[(0, "golden_apple", 1)])
        .await;
    b.tick(2).await;
    b.quiet().await;
    let m = w.mark();
    w.send(out::interact(zv, 0, [2.5, GROUND + 1.0, 0.5], false));
    let ev = poll(b, &w, m, 5, |ev| has_evt(ev, zv, 16)).await;
    assert!(
        has_evt(&ev, zv, 16),
        "curing a weakened zombie villager with a golden apple must emit \
         EntityEvent 16:\n{}",
        quiet(&ev)
    );
    let cured = zv_particle_data(&ev, zv);
    assert!(
        cured.contains(&strength_particle),
        "the cure must swap the zv's synced particles to STRENGTH \
         ARGB(255, 0xFFC700) = [255,255,199,0], got {cured:?}:\n{}",
        quiet(&ev)
    );
    assert!(
        !cured.contains(&weakness_particle),
        "the weakness particle must be gone after the cure, got {cured:?}:\n{}",
        quiet(&ev)
    );
    let converting = ev.iter().any(|e| match &e.pkt {
        Cb::EntityData { id, values } if *id == zv => values
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Bool(true))),
        _ => false,
    });
    assert!(
        converting,
        "startConverting sets DATA_CONVERTING (a Bool(true) entity-data \
         value on the zv):\n{}",
        quiet(&ev)
    );
    w.assert_healthy();
}

/// Every particle `data` byte list from the entity's EntityData particle
/// syncs in `ev` — the 26.3 tracker-visible effect state (see the zv doc
/// block for why effect packets never reach trackers).
fn zv_particle_data(ev: &[Event], id: i32) -> Vec<Vec<u8>> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == id => Some(values),
            _ => None,
        })
        .flat_map(|values| values.iter())
        .filter_map(|(_, v)| match v {
            MetaValue::Particles(ps) => {
                Some(ps.iter().map(|p| p.data.clone()).collect::<Vec<Vec<u8>>>())
            }
            _ => None,
        })
        .flat_map(|ps| ps.into_iter())
        .collect()
}

/// VANILLA: `world/entity/animal/wolf/Wolf.java` — `aiStep` (lines 291-300):
///   `!isClientSide && isWet && !isShaking && !isPathFinding && onGround`
///   sets `isShaking` and broadcasts 8 (SHAKE_WETNESS); `tick` (lines
///   308-322): while `isInWaterOrRain()`, `isWet = true` and a shaking wolf
///   broadcasts 56 (CANCEL_SHAKE_WETNESS) + `cancelShake()`. Within one
///   tick `LivingEntity.tick` runs `aiStep` (8) BEFORE the Wolf.tick water
///   block (56), so continuous rain oscillates (8, 56) EVERY tick. After the
///   rain stops, `isWet` latches true until the 40-tick dry-off
///   (`shakeAnimO >= 2.0`, lines 329-338) — at most ONE final 8, and 56 can
///   never fire without water/rain.
/// PATH: NoAI wolf on open ground -> `/weather rain` -> the rain level ramps
///   +0.01/tick until it crosses the 0.2 wet gate (~step 21) -> wet tick ->
///   per-tick (8, 56) oscillation -> `/weather clear` -> the level falls
///   back below 0.2 (~15-17 steps) -> silence after the latched final 8.
/// EXPECT: no 8/56 in clear weather (positive baseline); RAIN_LEVEL_CHANGE
///   (game event 7) params exceed 0.2 in the rain window (positive evidence
///   the weather command took effect); the first (8, 56) pair lands at
///   derived step 20-22 (+-3 margin); from then on every wolf event tick
///   carries exactly [8, 56] in that order with 1-tick gaps; after clear,
///   zero 56s and at most one 8 in the final window.
/// WHY: the order 8-then-56 inside one tick follows the call order
///   (aiStep before the Wolf.tick water block); 56 strictly requires
///   `isInWaterOrRain()` (`Entity.java:1727-1729`); the late start is the
///   rainLevel gate: `Level.isRaining()` (lines 750-752) is
///   `canHaveWeather() && getRainLevel > 0.2`, and `ServerLevel.tickWeather`
///   (lines 798-806) moves the level by +-0.01 per tick, broadcasting
///   RAIN_LEVEL_CHANGE (`ClientboundGameEventPacket.Type` line 20).
/// DETECTS: a missing shake start, a shake without cancel under rain, 56
///   without water/rain, wrong intra-tick order, oscillation stopping early,
///   a weather command that silently failed (the RAIN_LEVEL_CHANGE
///   precondition).
/// LIMITS: the wolf must see the sky (`Level.canHaveWeather`, lines
///   742-744; flat open harness world, plains biome precipitates RAIN);
///   NoAI keeps it on the ground (`OnGround:1b`); SmolMC cannot summon
///   wolves (setup mask).
async fn wolf_rain_shake_oscillates(b: &Backend) {
    let w = watcher(b).await;
    let wolf = summon(b, &w, "wolf", [SITE_X, GROUND, SITE_Z], STILL).await;
    b.tick(3).await;
    b.quiet().await;

    // Baseline: clear weather emits no shake events.
    let base = w.mark();
    b.tick_bulk(2).await;
    b.quiet().await;
    let ev0 = w.events_since(base);
    let codes0 = evt_codes(&ev0, wolf);
    assert!(
        !codes0.contains(&8) && !codes0.contains(&56),
        "a dry wolf in clear weather must not shake:\n{}",
        quiet(&ev0)
    );

    cmd(
        b,
        &w,
        "weather rain",
        "Set the weather to rain",
        "commands.weather.set.rain",
    )
    .await;
    // 35 per-tick steps; collect the wolf's codes per event tick. The rain
    // level ramps +0.01/tick from the command (ServerLevel.tickWeather,
    // lines 798-806) and `isRaining()` needs rainLevel > 0.2
    // (`Level.java:750-752`), so the wolf only gets wet around step 20-22 --
    // the oscillation starts late BY DESIGN (RAIN_LEVEL_CHANGE game events
    // in the window are the visible ramp).
    let m = w.mark();
    let mut rows: Vec<(u64, Vec<i8>)> = Vec::new();
    let mut first_pair_step: Option<u64> = None;
    for step in 0..35u64 {
        b.tick(1).await;
        let ev = w.events_since(m);
        let ticks: Vec<u64> = {
            let mut t: Vec<u64> = Vec::new();
            for (tick, _) in evt_at(&ev, wolf) {
                if !t.contains(&tick) {
                    t.push(tick);
                }
            }
            t
        };
        rows = ticks
            .iter()
            .map(|&t| {
                (
                    t,
                    evt_at(&ev, wolf)
                        .into_iter()
                        .filter(|(tt, _)| *tt == t)
                        .map(|(_, c)| c)
                        .collect(),
                )
            })
            .collect();
        if first_pair_step.is_none()
            && rows
                .iter()
                .any(|(_, cs)| cs.len() >= 2 && cs[0] == 8 && cs[1] == 56)
        {
            first_pair_step = Some(step);
        }
    }
    let ev_rain = w.events_since(m);
    // Positive evidence that rain actually started: the server broadcasts
    // RAIN_LEVEL_CHANGE (game event 7, `ClientboundGameEventPacket.Type`
    // line 20) with the ramping rain level, and the wet gate is exactly
    // rainLevel > 0.2.
    let max_rain_level = ev_rain
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::GameEvent { event: 7, param } => Some(*param),
            _ => None,
        })
        .fold(0.0f32, f32::max);
    assert!(
        max_rain_level > 0.2,
        "PRECONDITION: /weather rain must raise the rain level past the 0.2 \
         wet gate (RAIN_LEVEL_CHANGE param); max seen {max_rain_level}\n{}",
        quiet(&ev_rain)
    );
    let Some(fp) = first_pair_step else {
        panic!(
            "rain must start the (8, 56) shake oscillation within 35 ticks; \
             per-tick wolf codes: {rows:?}\n{}",
            quiet(&ev_rain)
        );
    };
    // Derived window: rainLevel crosses 0.2 at ramp tick 21 (0.01*21 > 0.2;
    // 0.01*20 < 0.2), the wolf gets wet that tick (no event yet), and the
    // (8, 56) pair fires the next tick -> first pair at loop step ~20-22,
    // with a +-3 margin for command/tick alignment.
    assert!(
        (17..=26).contains(&fp),
        "the first oscillation must land at derived step 20-22 (+-3 margin), \
         got step {fp}: rows {rows:?}\n{}",
        quiet(&ev_rain)
    );
    // Every wolf event tick carries exactly [8, 56] in that order (aiStep 8
    // runs before the Wolf.tick water block 56).
    for (i, (t, cs)) in rows.iter().enumerate() {
        assert_eq!(
            cs,
            &vec![8i8, 56],
            "tick {t} (row {i}) must carry exactly [8, 56] in that order \
             while it rains:\n{rows:?}"
        );
    }
    // The oscillation must not skip a tick between pairs.
    let pair_ticks: Vec<u64> = rows.iter().map(|(t, _)| *t).collect();
    for wdw in pair_ticks.windows(2) {
        assert_eq!(
            wdw[1] - wdw[0],
            1,
            "the oscillation must run every tick: gaps at {pair_ticks:?}"
        );
    }
    // The rain never stops on its own within the window: at least 8 pair
    // ticks must be observed (the first pair lands at step <= 26 of 35).
    assert!(
        rows.len() >= 8,
        "at least 8 oscillation ticks must be observed, got {rows:?}"
    );

    cmd(
        b,
        &w,
        "weather clear",
        "Set the weather to clear",
        "commands.weather.set.clear",
    )
    .await;
    // Settle: rainLevel falls -0.01/tick from ~0.35, so `isRaining()` turns
    // false ~15-17 steps after the clear command; the oscillation and the
    // one latched final 8 finish inside 25 steps, leaving the final window
    // silent.
    for _ in 0..25 {
        b.tick(1).await;
    }
    let m2 = w.mark();
    for _ in 0..5 {
        b.tick(1).await;
    }
    b.quiet().await;
    let ev2 = w.events_since(m2);
    let codes2 = evt_codes(&ev2, wolf);
    assert!(
        !codes2.contains(&56),
        "code 56 requires isInWaterOrRain(); none may fire after the rain \
          stops (positive evidence: 56s fired every rain tick above):\n{}",
        quiet(&ev2)
    );
    let eights = codes2.iter().filter(|&&c| c == 8).count();
    assert!(
        eights <= 1,
        "isWet latches until the 40-tick dry-off completes, so at most ONE \
          final 8 may fire after the rain stops, got {eights}\n{}",
        quiet(&ev2)
    );
    w.assert_healthy();
}

/// VANILLA: `world/entity/animal/squid/Squid.java` `aiStep` (lines 115-133):
///   server side, `tentacleMovement += tentacleSpeed` every tick; when it
///   exceeds 6.2831853 it wraps (`-= 6.2831855`) and broadcasts 19
///   (SQUID_ANIM_SYNCH). `tentacleSpeed = 1/(nextFloat+1) * 0.2` is fixed at
///   construction (line 57) in (0.1, 0.2], so the first wrap happens on
///   entity tick n with n*speed > 6.2831853, i.e. n in [32, 63], and every
///   later wrap after n' in [31, 63] ticks.
/// PATH: `/fill` a 4x4x3 water pool -> NoAI squid inside -> per-tick steps.
/// EXPECT: the squid emits code 19 (and nothing else) with the first event
///   32..63 steps after the summon and each following event 31..63 steps
///   after the previous one, within a 130-step window (>= 2 events
///   guaranteed: 63 + 63 = 126 <= 130).
/// WHY: bounds derived from tentacleSpeed in (0.1, 0.2]: 6.2831853/0.2 =
///   31.4 -> n >= 32; 6.2831853/0.1 = 62.8 -> n <= 63; the wrap residual
///   shortens the next period by at most one tick.
/// DETECTS: missing tentacle sync, events outside the derived period band,
///   extra event codes for the squid.
/// LIMITS: the step count equals the entity tick count on stock (summon
///   during `tick freeze`, no ticks until stepped); on SmolMC the scenario
///   is masked at the squid summon.
async fn squid_tentacle_sync_period(b: &Backend) {
    let w = watcher(b).await;
    fill(b, &w, [5, 63, 2], [8, 65, 5], "water").await;
    let pre = w.mark();
    let sq = summon(b, &w, "squid", [6.5, 64.0, 3.5], "{NoAI:1b}").await;
    // Anchor: the AddEntity tick stamp. The squid aiSteps once per world
    // tick (the tentacle block in Squid.aiStep is not goal-gated), so
    // (event tick - AddEntity tick) = the squid's entity tick count.
    let t0 = added_at(&w.events_since(pre), sq).unwrap_or_else(|| {
        panic!(
            "PRECONDITION: AddEntity for the squid:\n{}",
            quiet(&w.events_since(pre))
        )
    });
    b.tick(2).await;
    b.quiet().await;
    let m = w.mark();
    let mut found: Vec<u64> = Vec::new();
    let mut steps = 0u64;
    while steps < 130 && found.len() < 2 {
        b.tick(1).await;
        steps += 1;
        let ev = w.events_since(m);
        for (t, c) in evt_at(&ev, sq) {
            if c == 19 && !found.contains(&t) {
                found.push(t);
            }
        }
    }
    b.quiet().await;
    let ev = w.events_since(m);
    assert!(
        found.len() >= 2,
        "a squid must complete its tentacle loop at least twice within 130 \
         ticks (max period 63): found {found:?}\n{}",
        quiet(&ev)
    );
    let first = found[0] - t0;
    assert!(
        (32..=63).contains(&first),
        "the first tentacle sync must land on entity tick 32..63 \
         (tentacleSpeed in (0.1, 0.2], first wrap at n*speed > 6.2831853), \
         got entity tick {first}"
    );
    let gap = found[1] - found[0];
    assert!(
        (31..=63).contains(&gap),
        "consecutive tentacle-sync events must be 31..63 ticks apart (wrap \
         residual shortens the next period by at most one tick), gap = {gap}"
    );
    let codes = evt_codes(&ev, sq);
    assert!(
        codes.iter().all(|&c| c == 19),
        "the squid must emit only code 19 in the window, got {codes:?}"
    );
    w.assert_healthy();
}

/// VANILLA: `world/entity/animal/rabbit/Rabbit.java` `jumpFromGround`
///   (lines 173-188): every server-side rabbit jump broadcasts 1 (JUMP).
///   The hop AI (`customServerAiStep`, lines 233-268) calls
///   `startJumping()` whenever the rabbit has a wanted position
///   (`moveControl.hasWanted()`) and `jumpDelayTicks` has elapsed.
///   Trigger (26.3 quirk — the stroll is NOT a deterministic trigger):
///   `RandomStrollGoal` runs with `checkNoActionTime = true`
///   (`RandomStrollGoal.java` lines 29-35) and dies permanently once
///   `noActionTime >= 100` (line 43) — `noActionTime` increments every AI
///   tick (`Mob.java:785`) and only damage resets it
///   (`LivingEntity.java:1266`); the stroll roll is 1/`reducedTickDelay(120)`
///   = 1/60 per tick (`RandomStrollGoal.java:47`), so P(never strolling
///   inside the 100-tick window) ≈ (59/60)^100 ≈ 18% — a stroll-driven
///   test flakes at that rate (observed: one stock run missed the 400-tick
///   window, a rerun passed). The deterministic trigger is the panic path:
///   a survival punch deals `minecraft:player_attack`, which is in
///   `#minecraft:is_player_attack` ⊂ `data/minecraft/tags/damage_type/
///   panic_causes.json`; `PanicGoal.shouldPanic` (lines 65-67) then enables
///   `RabbitPanicGoal` (priority 1, `Rabbit.java:583-597`), which sets a
///   flee wanted position -> `customServerAiStep` -> `startJumping` ->
///   `jumpFromGround` -> 1.
/// PATH: AI rabbit summoned + survival striker 2 blocks away ->
///   `out::attack` -> DamageEvent (positive evidence the hit landed) +
///   panic -> hop -> 1.
/// EXPECT: EntityEvent(rabbit, 1) within 40 ticks of the attack; a
///   DamageEvent or HurtAnimation for the rabbit in the same window (the
///   panic trigger actually fired); 1 is the only EntityEvent code the
///   rabbit emits.
/// WHY: the panic chain is deterministic (damage type in the panic tag ->
///   goal -> wanted position -> jump); the hop cadence (3-10 ticks after
///   landing) bounds jump COUNT in the window, not the first jump.
/// DETECTS: a missing jump event, a missing panic trigger (the hop could
///   not otherwise be attributed), extra event codes for the rabbit.
/// LIMITS: the rabbit must have AI (NoAI never runs goals — no hop); a
///   creative attacker would kill the rabbit outright (no panic hop), so a
///   survival striker is used; SmolMC cannot summon rabbits (setup mask).
async fn rabbit_hop_emits_jump(b: &Backend) {
    let w = watcher(b).await;
    // Survival striker (join default): a creative attacker would kill the
    // rabbit outright instead of panicking it.
    let striker = b.join("Striker").await;
    b.move_player(&striker, "Striker", [4.5, GROUND, 0.5], Some((90.0, 0.0)))
        .await;
    let r = summon(b, &w, "rabbit", [2.5, GROUND, 0.5], "{}").await;
    b.tick(2).await;
    b.quiet().await;
    let m = w.mark();
    striker.send(out::attack(r));
    let ev = poll(b, &w, m, 40, |ev| has_evt(ev, r, 1)).await;
    assert!(
        has_evt(&ev, r, 1),
        "a panicked rabbit must hop (EntityEvent 1) within 40 ticks of the \
          survival punch:\n{}",
        quiet(&ev)
    );
    // Positive evidence the trigger fired: the punch landed.
    assert!(
        damaged(&ev, r) || hurt_anim(&ev, r),
        "PRECONDITION: the striker's punch must land (DamageEvent/\
          HurtAnimation) before the panic hop means anything:\n{}",
        quiet(&ev)
    );
    let codes = evt_codes(&ev, r);
    assert!(
        codes.iter().all(|&c| c == 1),
        "the rabbit must emit only code 1, got {codes:?}"
    );
    striker.assert_healthy();
    w.assert_healthy();
}

/// VANILLA: `world/entity/vehicle/minecart/MinecartTNT.java` `primeFuse`
///   (lines 157-178): sets `fuse = 80` (gated by the `tnt_explodes`
///   gamerule, default true) and broadcasts 70 (TNT_PRIME) + the TNT_PRIMED
///   sound. The only server-side trigger is `activateMinecart(state=true)`
///   (lines 140-144: `state && fuse < 0`, fresh cart fuse -1), called from
///   the rail behaviors when the cart rides an activator rail whose POWERED
///   state is true (`NewMinecartBehavior.java:269`,
///   `OldMinecartBehavior.java:67`; in 26.3 the activator rail is a
///   `PoweredRailBlock` instance, `Blocks.java:1031`).
/// PATH: `setblock` a redstone block BELOW the rail spot, then the
///   activator rail itself: `BaseRailBlock.onPlace -> updateState` reads
///   `hasNeighborSignal` and sets POWERED=true (the
///   `world/edge_wres_feat_cmdcart.rs` fixture pattern; a bare
///   `[powered=true]` setblock state is not assumed to survive `onPlace`).
///   Summon the tnt_minecart at rail level (y = GROUND, the cmdcart fixture
///   summons its cart at the rail block's y) -> rail behavior tick ->
///   activateMinecart -> primeFuse -> 70.
/// EXPECT: EntityEvent(cart, 70) within 15 ticks of the summon; 70 is the
///   cart's only EntityEvent code in the window (the fuse explosion at
///   tick 80 is outside it); the cart is not removed.
/// WHY: 70 = TNT_PRIME; the power source must be a real neighbor signal
///   (redstone block), not a requested block state — that is how the rail
///   becomes POWERED in the engine's own placement path.
/// DETECTS: missing prime event on a powered activator rail, priming without
///   the rail, priming when the gamerule gate is closed, extra event codes
///   for the cart before the fuse runs out.
/// LIMITS: the `tnt_explodes` gamerule stays at its default (true); SmolMC
///   cannot summon minecarts (setup mask).
async fn tnt_minecart_primes_on_powered_activator_rail(b: &Backend) {
    let w = watcher(b).await;
    setblock(b, &w, [SITE[0], SITE[1] - 1, SITE[2]], "redstone_block").await;
    setblock(b, &w, [SITE[0], SITE[1], SITE[2]], "activator_rail").await;
    let cart = summon(b, &w, "tnt_minecart", [SITE_X, GROUND, SITE_Z], "{}").await;
    let m = w.mark();
    let ev = poll(b, &w, m, 15, |ev| has_evt(ev, cart, 70)).await;
    assert!(
        has_evt(&ev, cart, 70),
        "a TNT minecart on a powered activator rail must prime (EntityEvent 70) \
          within 15 ticks:\n{}",
        quiet(&ev)
    );
    let codes = evt_codes(&ev, cart);
    assert!(
        codes.iter().all(|&c| c == 70),
        "the cart must emit only code 70 before the 80-tick fuse runs out, \
          got {codes:?}"
    );
    assert!(
        !removed(&ev, cart),
        "a primed (not exploded) cart must not be removed:\n{}",
        quiet(&ev)
    );
    w.assert_healthy();
}

/// VANILLA: `world/entity/projectile/FireworkRocketEntity.java` — `tick`
///   increments `life` and explodes when `life > lifetime` (lines 169-186);
///   `explode` (lines 189-195) broadcasts 17 (FIREWORKS_EXPLODE), fires the
///   EXPLODE game event, deals the (empty) explosion damage and discards.
///   `readAdditionalSaveData` (lines 302-309) takes `Life`/`LifeTime` from
///   the summon NBT, overriding the constructor's RNG lifetime, so
///   `{LifeTime:5}` makes the rocket explode on its 6th entity tick.
/// PATH: `/summon firework_rocket {LifeTime:5}` in open air -> per-tick
///   steps -> explosion -> 17 + RemoveEntities.
/// EXPECT: EntityEvent(rocket, 17) within 12 steps of the summon, then a
///   RemoveEntities for the rocket, and 17 is the rocket's only code.
/// WHY: `life` starts at 0 (NBT), increments once per entity tick, explodes
///   at life 6 > lifetime 5 — the 6th entity tick; the 12-step bound covers
///   the harness summon-to-first-tick offset on both backends.
/// DETECTS: missing explosion event, early/late explosion beyond the bound,
///   explosion without discard, extra codes.
/// LIMITS: the exact step is backend-offset dependent (documented in the
///   area doc from the stock log); the rocket flies up ~0.05/tick with a
///   +-0.0023 lateral spread and hits nothing in open air within 6 ticks.
async fn firework_rocket_explodes_after_lifetime(b: &Backend) {
    let w = watcher(b).await;
    let fw = summon(
        b,
        &w,
        "firework_rocket",
        [SITE_X, GROUND + 2.0, SITE_Z],
        "{LifeTime:5}",
    )
    .await;
    let m = w.mark();
    let ev = poll(b, &w, m, 12, |ev| has_evt(ev, fw, 17)).await;
    assert!(
        has_evt(&ev, fw, 17),
        "a firework rocket with LifeTime:5 must explode (EntityEvent 17) \
         within 12 ticks:\n{}",
        quiet(&ev)
    );
    b.tick_bulk(3).await;
    b.quiet().await;
    let ev = w.events_since(m);
    assert!(
        removed(&ev, fw),
        "explode() discards the rocket; the client must see RemoveEntities:\n{}",
        quiet(&ev)
    );
    let codes = evt_codes(&ev, fw);
    assert_eq!(
        codes,
        vec![17],
        "the rocket's only EntityEvent is 17:\n{}",
        quiet(&ev)
    );
    w.assert_healthy();
}

/// VANILLA: `world/entity/animal/feline/Ocelot.java` `mobInteract`
///   (lines 170-192): interacting with an ocelot that is not yet trusting,
///   while it is within 3 blocks and holds `#minecraft:ocelot_food`
///   (cod/salmon, `data/minecraft/tags/item/ocelot_food.json`) in the hand,
///   consumes the item and rolls `random.nextInt(3) == 0`: success sets
///   trusting and broadcasts 41 (TRUSTING_SUCCEEDED), failure broadcasts 40
///   (TRUSTING_FAILED). A trusting ocelot takes the `else` branch (no event).
///   The goal gate `temptGoal.isRunning()` requires AI (NoAI ocelots never
///   run their goals, `LivingEntity.aiStep` -> `isEffectiveAi` gate), so the
///   fixture uses an AI ocelot tempted by the held fish (TemptGoal navigates
///   to the player and stops within 2.5 blocks).
/// PATH: summoned AI ocelot + operator holding cod (the 26.3 raw-cod item
///   id is `minecraft:cod`, `data/minecraft/tags/item/ocelot_food.json`:
///   cod/salmon) -> repeated
///   `out::interact` -> one event per feed until 41, then silence.
/// EXPECT: every feed emits exactly one code in {40, 41}; 41 appears within
///   30 feeds ((2/3)^30 < 5e-6); after the first 41, three more feeds emit
///   no further trust events (40/41); an 18 love fall-through is legitimate
///   per `Animal.java:144-158`.
/// WHY: bounded-RNG invariant in the established wolf-taming pattern
///   (`edge_sync_events.rs`: at most 40 bones, (2/3)^40 < 1e-7).
/// DETECTS: missing trust events, both events per feed, events after trust,
///   wrong code mapping (40 = failed, 41 = succeeded).
/// LIMITS: the ocelot must stay within 3 blocks (the TemptGoal keeps it
///   within 2.5 while the operator holds fish and stays still); fish
///   consumption is not asserted (the harness has no slot reader for the
///   stock backend here).
async fn ocelot_feeding_emits_trust_events(b: &Backend) {
    let w = watcher(b).await;
    // Re-aim the watcher to yaw/pitch (0,0): the tempt goal's first
    // canContinueToUse compares the player's rotation against the
    // uninitialized (0,0) (see the doc block) — a -90 yaw stops the goal
    // within two ticks and the feed then falls through to
    // `Animal.mobInteract` -> `setInLove` -> EntityEvent 18.
    b.move_player(&w, "Watcher", [0.5, GROUND, 0.5], Some((0.0, 0.0)))
        .await;
    let ocelot = summon(b, &w, "ocelot", [2.5, GROUND, 0.5], "{}").await;
    b.set_hotbar_slots(&w, "Watcher", &[(0, "cod", 64)]).await;
    b.tick(4).await;
    b.quiet().await;
    let mut trusted = false;
    let mut feeds = 0u32;
    for _ in 0..30 {
        if trusted {
            break;
        }
        let m = w.mark();
        w.send(out::interact(ocelot, 0, [2.5, GROUND + 0.5, 0.5], false));
        b.tick(2).await;
        b.quiet().await;
        let ev = w.events_since(m);
        let codes = evt_codes(&ev, ocelot);
        assert_eq!(
            codes.len(),
            1,
            "each feed must emit exactly one trust event (40 or 41), feed #{feeds}: \
             {codes:?}\n{}",
            quiet(&ev)
        );
        feeds += 1;
        assert!(
            codes[0] == 40 || codes[0] == 41,
            "feed #{feeds} emitted code {} — expected 40 (failed) or 41 \
             (succeeded):\n{}",
            codes[0],
            quiet(&ev)
        );
        if codes[0] == 41 {
            trusted = true;
        }
    }
    assert!(
        trusted,
        "the ocelot must trust within 30 feeds ((2/3)^30 < 5e-6); {feeds} feeds \
         ran without 41"
    );
    // After trust: no more 40/41.
    let m2 = w.mark();
    for _ in 0..3 {
        w.send(out::interact(ocelot, 0, [2.5, GROUND + 0.5, 0.5], false));
        b.tick(2).await;
    }
    b.quiet().await;
    let ev2 = w.events_since(m2);
    let codes2 = evt_codes(&ev2, ocelot);
    // A trusting ocelot fed cod falls through to `Animal.mobInteract`
    // (lines 144-158): `isFood(cod)` + `canFallInLove()` -> `setInLove`
    // -> a legitimate EntityEvent 18 (LOVE). The trust contract is that no
    // FURTHER 40/41 ever fires — 18 may (and on the first post-trust feed
    // does).
    assert!(
        !codes2.contains(&40) && !codes2.contains(&41),
        "a trusting ocelot must emit no further trust events (40/41), got \
          {codes2:?} (18 = the love fall-through is legitimate)\n{}",
        quiet(&ev2)
    );
    w.assert_healthy();
}

/// VANILLA: `world/entity/Entity.java` `checkFallDamage` (lines 1673-1690):
///   on landing (`onGround`) with `fallDistance > 0` the supporting block's
///   `fallOn` runs; `world/level/block/HoneyBlock.java` `fallOn`
///   (lines 45-56) broadcasts 54 (HONEY_JUMP) server-side for ANY entity
///   (plus the slide sound and the 0.2-damage-modifier fall damage).
///   The drop entity must be an AI mob: `LivingEntity` (lines 3317-3319)
///   gates `travel(input)` — gravity, movement and collision — behind
///   `isEffectiveAi()`, so a `{NoAI:1b}` mob never falls at all (the first
///   stock run proved it: a NoAI cow hovered with `delta [0,0,0]`,
///   `on_ground false` re-syncs). Players are the wrong fixture too: player
///   fall distance is client-driven (the combat `fall()` helper steps
///   movement packets by hand) and the harness stock client sends none.
/// PATH: a 3x3 honey patch at y=63 (drift margin) -> an AI cow summoned at
///   y=66 (2 blocks of air above the honey top) falls ~2 blocks under
///   server-side gravity (fallDistance ~2 > 0) -> lands on the honey ->
///   `fallOn` -> 54.
/// EXPECT: EntityEvent(cow, 54) within the fall window; the cow's tracked
///   position settles on the honey top (64.0) and it is still tracked — the
///   settle + 54 together are the positive evidence that the landing (the
///   trigger) actually happened.
/// WHY: fallDistance accumulates over the fall (`checkFallDamage` lines
///   1675-1677: `fallDistance -= ya` while falling, any magnitude > 0
///   triggers `fallOn`; the fall-damage threshold does NOT gate the event);
///   54 = HONEY_JUMP is the landing event (the slide event 53 needs the
///   separate RNG-gated `maybeDoSlideEffects` path, not asserted here).
/// DETECTS: missing landing event on honey, landing without the event, the
///   cow never falling (the NoAI trap), landing off the honey.
/// LIMITS: the exact landing tick is physics-dependent (bounded window, not
///   exact); a 2-block fall deals no damage ((2-3)*0.2 < 0), so fall damage
///   is not asserted; SmolMC's mob fall simulation is not assumed (a red
///   there is a valid MISSING report — the cow summon is supported and
///   SmolMC does drop it, but emits no 54).
async fn falling_onto_honey_emits_landing_event(b: &Backend) {
    let w = watcher(b).await;
    // 3x3 honey patch: an AI cow may drift slightly while falling.
    fill(
        b,
        &w,
        [SITE[0] - 1, 63, SITE[2] - 1],
        [SITE[0] + 1, 63, SITE[2] + 1],
        "honey_block",
    )
    .await;
    // AI cow (NO NoAI: travel/gravity is gated by isEffectiveAi), dropped
    // from 2 blocks of air above the honey top.
    let cow = summon(b, &w, "cow", [SITE_X, GROUND + 2.0, SITE_Z], "{}").await;
    let wm = w.mark();
    let ev = poll(b, &w, wm, 30, |ev| has_evt(ev, cow, 54)).await;
    assert!(
        has_evt(&ev, cow, 54),
        "landing on a honey block with fallDistance > 0 must emit EntityEvent \
          54:\n{}",
        quiet(&ev)
    );
    // Positive evidence of the landing: the cow settled on the honey top
    // (64.0) and is still tracked. The state guard is scoped so it is
    // released before assert_healthy() re-locks (deadlock guard).
    let pos = {
        let st = w.st();
        match st.entities.get(&cow) {
            None => panic!(
                "the cow must still be tracked after the landing:\n{}",
                quiet(&ev)
            ),
            Some(view) => view.pos,
        }
    };
    assert!(
        (pos[0] - SITE_X).abs() < 0.6
            && (pos[1] - GROUND).abs() < 0.3
            && (pos[2] - SITE_Z).abs() < 0.6,
        "the cow must land on the honey (top 64.0), settled at {pos:?}"
    );
    w.assert_healthy();
}

/// VANILLA: `world/entity/LivingEntity.java` `doHurtEquipment` (lines
///   2006-2024): for every worn damageable armor slot,
///   `durabilityDamage = (int) max(1, damage / 4)` (PRE-armor, PRE-
///   resistance: `getDamageAfterArmorAbsorb` calls `hurtArmor` first and
///   `Player.hurtArmor` (Player.java:731-733) passes {FEET, LEGS, CHEST,
///   HEAD}); a slot whose wear reaches max durability breaks and
///   `onEquippedItemBroken` broadcasts `entityEventForEquipmentBreak(slot)`:
///   FEET 52, LEGS 51, CHEST 50 (`LivingEntity.java:4167-4203` — the switch
///   lists FEET before LEGS). `minecraft:generic` is in
///   `data/minecraft/tags/damage_type/bypasses_armor.json` (no wear), so the
///   trigger uses the `minecraft:player_attack` type (not in that tag);
///   `ItemStack.canBeHurtBy` (ItemStack.java:1211-1215) only consults the
///   `damage_resistant` component, which leather lacks. Leather durability =
///   `ArmorType.unitDurability` x LEATHER multiplier 5
///   (`world/item/equipment/ArmorType.java`: BOOTS 13, LEGGINGS 15,
///   CHESTPLATE 16; `ArmorMaterials.java:10`): 65 < 75 < 80 — at any
///   positive uniform wear rate the FEET slot breaks FIRST, then LEGS, then
///   CHEST, and within one hit the break events follow the {FEET, LEGS,
///   CHEST, HEAD} slot order: 52, 51, 50.
/// PATH: wearer equipped with leather boots/leggings/chestplate + resistance
///   amplifier 4 (`(4+1)*5 = 25` absorb -> damage * 0/25 = 0,
///   `LivingEntity.getDamageAfterMagicAbsorb` lines 2035-2041; armor wear is
///   pre-resistance, so the fixture cannot mask the mechanic) ->
///   `/damage Wearer 1000 minecraft:player_attack` -> one hit breaks all
///   three slots.
/// EXPECT: the three break events for the wearer arrive as exactly
///   [52, 51, 50] (FEET before LEGS before CHEST, in slot order).
/// WHY: order-only assertion — the exact break-hit counts would need the
///   full damage chain (the items slice's 22.5 pre-armor crit -> wear 5/hit
///   -> hits 13/15/16); the durability-derived order invariant 65 < 75 < 80
///   holds at ANY uniform wear rate, which is what this row pins down.
/// DETECTS: missing slot break events, wrong slot->code mapping (e.g.
///   CHEST/LEGS swapped, per the switch's FEET-before-LEGS ordering),
///   armor breaking against the slot order, wear bypassing the
///   bypasses-armor type distinction.
/// LIMITS: a single 1000-damage hit breaks all three slots at once (wear
///   250/slot), so the sequential depletion across hits is implied, not
///   exercised; the wearer's survival rests on the resistance fixture;
///   SmolMC's `item replace` armor-slot syntax and `/damage` type argument
///   are not assumed (a red there is a setup mask).
async fn leather_armor_breaks_in_durability_order(b: &Backend) {
    let w = watcher(b).await;
    let wearer = b.join("Wearer").await;
    // Keep the wearer alive: resistance amplifier 4 -> 0 final damage. The
    // armor wear itself happens before resistance (see VANILLA above).
    cmd(
        b,
        &w,
        "effect give Wearer resistance 2000 4",
        "Applied effect",
        "commands.effect.give.success",
    )
    .await;
    for (slot, item) in [
        ("armor.feet", "leather_boots"),
        ("armor.legs", "leather_leggings"),
        ("armor.chest", "leather_chestplate"),
    ] {
        cmd(
            b,
            &w,
            &format!("item replace entity Wearer {slot} with minecraft:{item} 1"),
            "Replaced ",
            "commands.item.entity.replace.success.single.known_item",
        )
        .await;
    }
    b.tick(2).await;
    b.quiet().await;
    let m = w.mark();
    // `minecraft:player_attack` (not in bypasses_armor); 1000 damage ->
    // wear (int)(1000/4) = 250 per slot >= 80 (max leather chestplate).
    cmd(
        b,
        &w,
        "damage Wearer 1000 minecraft:player_attack",
        // DamageCommand success (commands.damage.success) renders as
        // "Applied <amount> damage to <target>" on the server console.
        "damage to Wearer",
        "commands.damage.success",
    )
    .await;
    b.tick(3).await;
    b.quiet().await;
    let ev = w.events_since(m);
    let codes = evt_codes(&ev, wearer.entity());
    assert_eq!(
        codes,
        vec![52, 51, 50],
        "one player_attack hit must break leather FEET(65) < LEGS(75) < \
         CHEST(80) in slot order, emitting [52, 51, 50]; got {codes:?}\n{}",
        quiet(&ev)
    );
    wearer.assert_healthy();
    w.assert_healthy();
}

dual! {
    armor_stand_wobbles_and_breaks_at_the_5_tick_threshold / stock_armor_stand_wobbles_and_breaks_at_the_5_tick_threshold => armor_stand_wobble_and_break();
    villager_hurt_by_player_emits_angry_13 / stock_villager_hurt_by_player_emits_angry_13 => villager_hurt_by_player_emits_angry();
    zombie_villager_cure_emits_converting_16 / stock_zombie_villager_cure_emits_converting_16 => zombie_villager_cure_emits_converting();
    wolf_in_rain_oscillates_shake_8_and_cancel_56 / stock_wolf_in_rain_oscillates_shake_8_and_cancel_56 => wolf_rain_shake_oscillates();
    squid_tentacle_sync_19_period_32_to_63 / stock_squid_tentacle_sync_19_period_32_to_63 => squid_tentacle_sync_period();
    rabbit_hop_emits_jump_1 / stock_rabbit_hop_emits_jump_1 => rabbit_hop_emits_jump();
    tnt_minecart_on_powered_activator_rail_primes_70 / stock_tnt_minecart_on_powered_activator_rail_primes_70 => tnt_minecart_primes_on_powered_activator_rail();
    firework_rocket_explodes_after_lifetime_17 / stock_firework_rocket_explodes_after_lifetime_17 => firework_rocket_explodes_after_lifetime();
    ocelot_feeding_emits_trust_40_or_41 / stock_ocelot_feeding_emits_trust_40_or_41 => ocelot_feeding_emits_trust_events();
    falling_onto_honey_emits_landing_54 / stock_falling_onto_honey_emits_landing_54 => falling_onto_honey_emits_landing_event();
    leather_armor_breaks_in_durability_order_52_51_50 / stock_leather_armor_breaks_in_durability_order_52_51_50 => leather_armor_breaks_in_durability_order();
}
