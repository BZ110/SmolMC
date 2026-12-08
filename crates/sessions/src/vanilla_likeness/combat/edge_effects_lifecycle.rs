//! Effect lifecycle in combat: Absorption amount when the effect ends or
//! downgrades, re-application rules (`MobEffectInstance.update`, hidden
//! effect chain) observed through melee damage, effects at death (removal
//! of the corpse triggers Oozing / Wind Charged / Weaving) and the respawned
//! player starting without effects.
//! Status: AWAITING INDEPENDENT VALIDATION.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/effect/MobEffectInstance.java` `update`: higher amplifier wins
//!   (a shorter higher one hides the old one in `hiddenEffect`, nesting the
//!   previous hidden chain); equal amplifier extends only a longer duration;
//!   a weaker longer one is stored (or merged via `hiddenEffect.update`) as
//!   hidden; returns `changed` only for the top instance. `tickServer` →
//!   `tickDownDuration` (hidden chain too) → `downgradeToHiddenEffect`.
//! - `world/entity/LivingEntity.java` `addEffect` (always calls
//!   `onEffectStarted`, even when `update` changed nothing),
//!   `onEffectUpdated(effect, true)` (modifiers replaced,
//!   `refreshDirtyAttributes` → `onAttributeUpdated(MAX_ABSORPTION)` clamps
//!   the absorption amount), `onEffectsRemoved` (same clamp),
//!   `remove(KILLED)` → `triggerOnDeathMobEffects` (`onMobRemoved` for each
//!   effect, then `activeEffects.clear()` without packets), `tickDeath`
//!   (`remove(KILLED)` once `deathTime >= 20`).
//! - `world/effect/AbsorptionMobEffect.java` `onEffectStarted`:
//!   `setAbsorptionAmount(max(current, 4 × (1 + amp)))`, clamped to
//!   `max_absorption` (`+4 × (amp + 1)` from the effect).
//! - `world/effect/OozingMobEffect.java` (2 slimes of size 2 at
//!   `(x, y + 0.5, z)`, limited by `max_entity_cramming` 24),
//!   `WindChargedMobEffect.java` (explosion at `y + getBbHeight() / 2.0F`,
//!   radius `3 + nextFloat() × 2`), `WeavingMobEffect.java` (2-3 cobwebs,
//!   `BlockPos.randomInCube(random, 15, pos, 1)`, replaceable block on a
//!   sturdy top face, level event 3018 each); all only for
//!   `RemovalReason.KILLED` (Weaving: players always, mobs need mob griefing).
//! - `server/players/PlayerList.java` `respawn` / `ServerPlayer.restoreFrom`
//!   (`restoreAll = false` after death: effects are not copied);
//!   `sendActivePlayerEffects` sends only the new player's effects.
use super::edge_effects_support::*;
use super::*;

/// VANILLA: Absorption II gives max_absorption 8 and amount 8. When it
///   expires (D = 20 → removed in tick 20) `onEffectsRemoved` removes the
///   modifier and `onAttributeUpdated(MAX_ABSORPTION)` clamps the amount to
///   the new maximum 0.
/// EXPECT: RemoveMobEffect(absorption) at t0+20 and the absorption data 0.0
///   synchronised at t0+21 (next `sendChanges`); 8.0 before.
/// DETECTS: unused absorption hearts surviving the end of the effect.
#[tokio::test(start_paused = true)]
async fn absorption_amount_cleared_when_the_effect_expires() {
    let (s, a) = lone("Target", 20.0).await;
    let m = a.mark();
    let t0 = s.now();
    s.fixture_effect(&a, "absorption", 1, 20).await;
    s.tick(25).await;
    let ev = a.events_since(m);
    assert_eq!(
        effect_removals(&ev, a.entity(), "absorption"),
        vec![t0 + 20],
        "{}",
        quiet(&ev)
    );
    assert_eq!(
        absorption_steps(&ev, a.entity(), t0),
        vec![(1, 8.0), (21, 0.0)],
        "{}",
        quiet(&ev)
    );
}

/// VANILLA: Absorption I (D = 600) then Absorption II (D = 20) in one gap:
///   `update` hides I (II is higher but shorter), `onEffectUpdated(true)`
///   raises max_absorption to 8 and `onEffectStarted(amp 1)` sets 8. In tick
///   20 II reaches 0 and `downgradeToHiddenEffect` restores I with 580
///   remaining → `onEffectUpdated(effect, true)` → UpdateMobEffect(amp 0,
///   580, flags visible|icon = 6) and max_absorption 4 → amount clamped to 4.
/// EXPECT: packets (0, 600, 14) add, (1, 20, 6) upgrade, then (0, 580, 6)
///   at t0+20; absorption 4.0 at t0+21.
/// DETECTS: downgrade keeping the stronger absorption amount, downgrade not
///   refreshing attribute modifiers.
#[tokio::test(start_paused = true)]
async fn absorption_downgrade_to_hidden_effect_clamps_the_amount() {
    let (s, a) = lone("Target", 20.0).await;
    let m = a.mark();
    let t0 = s.now();
    s.fixture_effect(&a, "absorption", 0, 600).await;
    s.fixture_effect(&a, "absorption", 1, 20).await;
    s.tick(25).await;
    let ev = a.events_since(m);
    let me = a.entity();
    let packets = effect_packets(&ev, me, "absorption");
    let downgrade: Vec<_> = packets
        .iter()
        .filter(|x| (x.1, x.2) == (0, 580))
        .map(|x| (x.0 - t0, x.3))
        .collect();
    assert_eq!(
        downgrade,
        vec![(20, 6)],
        "downgrade packet (tick - t0, flags):\n{}",
        quiet(&ev)
    );
    let shapes: Vec<_> = packets.iter().map(|x| (x.1, x.2, x.3)).collect();
    assert_eq!(
        shapes,
        vec![(0, 600, 14), (1, 20, 6), (0, 580, 6)],
        "absorption packets (amp, duration, flags)"
    );
    assert_eq!(
        absorption_steps(&ev, me, t0).last().copied(),
        Some((21, 4.0)),
        "{}",
        quiet(&ev)
    );
    assert_eq!(effect_removals(&ev, me, "absorption"), Vec::<u64>::new());
}

/// VANILLA: `addEffect` calls `onEffectStarted` even when `update` returns
///   false. With Absorption II active (amount 8) and 6 absorbed by Instant
///   Damage I (amount 2), giving a weaker, shorter Absorption I changes no
///   effect (no packet) but sets the amount to max(2, 4) = 4.
/// EXPECT: no UpdateMobEffect(absorption) after the re-application and the
///   absorption data 4.0 one tick later.
/// DETECTS: re-application ignored entirely, or replacing the stronger effect.
#[tokio::test(start_paused = true)]
async fn weaker_absorption_reapplication_refills_the_amount() {
    let (s, a) = lone("Target", 20.0).await;
    s.fixture_effect(&a, "absorption", 1, 2400).await;
    s.tick(2).await;
    s.fixture_effect(&a, "instant_damage", 0, 1).await;
    s.tick(3).await;
    assert_eq!(
        a.st().self_meta.get(&META_ABSORPTION).cloned(),
        Some(MetaValue::Float(2.0)),
        "PRECONDITION: 8 - 6 absorbed"
    );
    assert_eq!(
        health(&a),
        20.0,
        "PRECONDITION: absorbed hit left health alone"
    );
    let m = a.mark();
    let t0 = s.now();
    s.fixture_effect(&a, "absorption", 0, 100).await;
    s.tick(3).await;
    let ev = a.events_since(m);
    assert_eq!(
        effect_packets(&ev, a.entity(), "absorption"),
        vec![],
        "{}",
        quiet(&ev)
    );
    assert_eq!(
        absorption_steps(&ev, a.entity(), t0),
        vec![(1, 4.0)],
        "{}",
        quiet(&ev)
    );
}

/// VANILLA: `update` with the same amplifier and the same duration: neither
///   branch changes anything and ambient/visible/icon are equal → `changed`
///   false → no `onEffectUpdated` packet.
/// EXPECT: exactly one UpdateMobEffect(strength) (the add, flags 14).
/// DETECTS: every re-application re-sent as an update.
#[tokio::test(start_paused = true)]
async fn identical_strength_reapplication_sends_no_update() {
    let (s, a) = lone("Target", 20.0).await;
    let m = a.mark();
    let t0 = s.now();
    s.fixture_effect(&a, "strength", 0, 600).await;
    s.fixture_effect(&a, "strength", 0, 600).await;
    s.tick(2).await;
    let ev = a.events_since(m);
    let got: Vec<_> = effect_packets(&ev, a.entity(), "strength")
        .into_iter()
        .map(|x| (x.1, x.2, x.3))
        .collect();
    assert_eq!(
        got.len(),
        1,
        "one packet for two identical applications (t0 {t0}): {got:?}\n{}",
        quiet(&ev)
    );
    assert_eq!(got, vec![(0, 600, 14)], "the add packet");
}

/// VANILLA: `isShorterDurationThan(other)` is true when the other is
///   infinite (-1): the same amplifier with infinite duration replaces 200 →
///   UpdateMobEffect(0, -1, 6).
/// EXPECT: second packet (0, -1, 6).
/// DETECTS: infinite durations unsupported or treated as shorter.
#[tokio::test(start_paused = true)]
async fn infinite_strength_extends_a_finite_one() {
    let (s, a) = lone("Target", 20.0).await;
    let m = a.mark();
    s.fixture_effect(&a, "strength", 0, 200).await;
    s.fixture_effect(&a, "strength", 0, -1).await;
    s.tick(2).await;
    let ev = a.events_since(m);
    let got: Vec<_> = effect_packets(&ev, a.entity(), "strength")
        .into_iter()
        .map(|x| (x.1, x.2, x.3))
        .collect();
    assert_eq!(got, vec![(0, 200, 14), (0, -1, 6)], "{}", quiet(&ev));
}

/// VANILLA: Strength I (600), Strength III (20), Strength II (100) in one
///   gap. III hides I; II is weaker than III but longer, so it goes to
///   `hiddenEffect.update(II)`, where it is stronger and shorter than I and
///   hides I one level deeper (no packet: the top is unchanged). Downgrades:
///   tick 20 → II with 80 left, tick 100 → I with 500 left. Melee damage
///   follows the active amplifier: 7 + 9, 7 + 6, 7 + 3.
/// EXPECT: packets (0, 600, 14) add, (2, 20, 6) upgrade (II changes
///   nothing at the top), then downgrades (1, 80, 6) at t0+20 and
///   (0, 500, 6) at t0+100; B loses 16 at t0+10, 13 at t0+50 and
///   10 at t0+110 (reset to 20 between hits).
/// DETECTS: a flat "latest wins" rule, lost hidden effects, damage not
///   following a downgrade.
#[tokio::test(start_paused = true)]
async fn strength_hidden_chain_controls_melee_damage() {
    let f = duel_ctl(Some("diamond_sword"), &[]).await;
    let m = f.a.mark();
    let t0 = f.s.now();
    f.s.fixture_effect(&f.a, "strength", 0, 600).await;
    f.s.fixture_effect(&f.a, "strength", 2, 20).await;
    f.s.fixture_effect(&f.a, "strength", 1, 100).await;
    let mut got = Vec::new();
    for (at, want) in [(10u64, 4.0f32), (50, 7.0), (110, 10.0)] {
        let now = f.s.now() - t0;
        f.s.tick(at - now).await;
        f.a.send(out::attack(f.b.entity()));
        f.s.tick(2).await;
        got.push((at, health(&f.b), want));
        f.s.fixture_vitals(&f.b, 20.0, 17, 0.0, 0.0).await;
    }
    let ev = f.a.events_since(m);
    for (at, h, want) in got {
        assert_eq!(h, want, "B's health after A's hit at t0+{at}");
    }
    let packets = effect_packets(&ev, f.a.entity(), "strength");
    let downgrades: Vec<_> = packets
        .iter()
        .filter(|x| x.0 > t0 + 1)
        .map(|x| (x.0 - t0, x.1, x.2, x.3))
        .collect();
    assert_eq!(
        downgrades,
        vec![(20, 1, 80, 6), (100, 0, 500, 6)],
        "downgrades (tick - t0, amp, duration, flags)"
    );
    let shapes: Vec<_> = packets.iter().map(|x| (x.1, x.2, x.3)).collect();
    assert_eq!(
        shapes,
        vec![(0, 600, 14), (2, 20, 6), (1, 80, 6), (0, 500, 6)],
        "strength packets (amp, duration, flags)"
    );
}

/// A observes B (`B_POS`) dying from Wither (D = 40, due at k = 1) while B
/// also has `effect`; returns (fight, t0, A's events over 30 ticks).
async fn wither_death_with(effect: &str) -> (Fight, u64, Vec<Event>) {
    let f = duel_ctl(None, &[]).await;
    f.s.fixture_vitals(&f.b, 1.0, 17, 0.0, 0.0).await;
    f.s.fixture_effect(&f.b, effect, 0, 2400).await;
    f.s.tick(2).await;
    let m = f.a.mark();
    let t0 = f.s.now();
    f.s.fixture_effect(&f.b, "wither", 0, 40).await;
    f.s.tick(30).await;
    let ev = f.a.events_since(m);
    assert!(
        kill_messages(&f.b.events_since(0)).len() == 1,
        "PRECONDITION: B died to Wither"
    );
    (f, t0, ev)
}

/// VANILLA: B dies in tick 1 (Wither in `tickEffects`, after this tick's
///   `tickDeath` check). `tickDeath` runs in ticks 2..21; at deathTime 20
///   (tick 21) `remove(KILLED)` → `OozingMobEffect.onMobRemoved` → 2 slimes
///   at (2.5, 64.5, 0.5) (`y + 0.5`; cramming limit 24, no slimes nearby).
///   B never respawns in this test, so this cannot be the respawn.
/// EXPECT: exactly two slime AddEntity at t0+21 at (2.5, 64.5, 0.5).
/// DETECTS: Oozing ignored for players, slimes at death instead of corpse
///   removal, wrong count/height.
#[tokio::test(start_paused = true)]
async fn oozing_spawns_two_slimes_when_the_corpse_is_removed() {
    let (_f, t0, ev) = wither_death_with("oozing").await;
    let slimes: Vec<_> = added_of(&ev, "slime")
        .into_iter()
        .map(|(t, _, p)| (t - t0, p))
        .collect();
    assert_eq!(
        slimes,
        vec![(21, [2.5, 64.5, 0.5]), (21, [2.5, 64.5, 0.5])],
        "{}",
        quiet(&ev)
    );
}

/// VANILLA: Wind Charged's `onMobRemoved(KILLED)` explodes at
///   `(x, y + (double)(1.8F / 2.0F), z)` = (2.5, 64.89999997615814, 0.5) with
///   radius `3.0F + nextFloat() × 2.0F` ∈ [3, 5), at corpse removal (t0+21).
/// EXPECT: one Explode packet at t0+21 with that centre and a radius in [3, 5).
/// DETECTS: Wind Charged not bursting on death, bursting at death time.
#[tokio::test(start_paused = true)]
async fn wind_charged_bursts_when_the_corpse_is_removed() {
    let (_f, t0, ev) = wither_death_with("wind_charged").await;
    let bursts: Vec<_> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::Explode { center, radius, .. } => Some((e.tick - t0, center, radius)),
            _ => None,
        })
        .collect();
    assert_eq!(bursts.len(), 1, "{}", quiet(&ev));
    let (t, c, r) = bursts[0];
    assert_eq!(
        (t, c),
        (21, [2.5, 64.0 + f64::from(1.8f32 / 2.0f32), 0.5]),
        "burst tick and centre"
    );
    assert!((3.0..5.0).contains(&r), "radius {r} outside [3, 5)");
}

/// VANILLA: Weaving's `onMobRemoved(KILLED)` (players always) places up to
///   `randomBetweenInclusive(2, 3)` cobwebs among 15 random positions in the
///   3×3×3 cube around B's block (2, 64, 0); only air above a sturdy top
///   face qualifies, i.e. y = 64 on the flat grass. Each placement sends level
///   event 3018. The count can be lower for unlucky draws, never higher.
/// EXPECT: no 3018 event before t0+21; at most 3, all at t0+21, each at
///   y = 64 with |x - 2| <= 1 and |z| <= 1, and a cobweb block update for each.
/// DETECTS: Weaving at death time instead of removal, cobwebs floating or
///   outside the cube, more than three webs.
#[tokio::test(start_paused = true)]
async fn weaving_places_cobwebs_when_the_corpse_is_removed() {
    let (_f, t0, ev) = wither_death_with("weaving").await;
    let webs: Vec<(u64, [i32; 3])> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::LevelEvent {
                kind: 3018, pos, ..
            } => Some((e.tick - t0, pos)),
            _ => None,
        })
        .collect();
    assert!(webs.len() <= 3, "at most 3 cobwebs: {webs:?}");
    let cobweb = vanilla::default_state("cobweb");
    let mut placed: Vec<[i32; 3]> = Vec::new();
    for e in &ev {
        match &e.pkt {
            Cb::BlockUpdate { pos, state } if *state == cobweb => placed.push(*pos),
            Cb::SectionBlocks { updates } => {
                placed.extend(updates.iter().filter(|u| u.1 == cobweb).map(|u| u.0))
            }
            _ => {}
        }
    }
    for (t, p) in &webs {
        assert_eq!(*t, 21, "cobweb event tick for {p:?}");
        assert!(
            p[1] == 64 && (p[0] - 2).abs() <= 1 && p[2].abs() <= 1,
            "cobweb {p:?} outside the valid cube"
        );
        assert!(
            placed.contains(p),
            "no cobweb block update at {p:?}: {placed:?}"
        );
    }
    assert_eq!(
        placed.len(),
        webs.len(),
        "one cobweb per level event: {placed:?} vs {webs:?}"
    );
}

/// VANILLA: Oozing on a melee death: A's punch kills B (1 health) in the
///   gap before tick 1; `tickDeath` removes the corpse in tick 20 → 2 slimes.
///   Knockback may move the corpse, so only count and tick are asserted.
/// EXPECT: exactly two slime AddEntity, both at hit+20, none earlier.
/// DETECTS: death-triggered effects missing on combat deaths.
#[tokio::test(start_paused = true)]
async fn oozing_on_melee_death_spawns_two_slimes_twenty_ticks_later() {
    let f = duel_ctl(None, &[]).await;
    f.s.fixture_vitals(&f.b, 1.0, 17, 0.0, 0.0).await;
    f.s.fixture_effect(&f.b, "oozing", 0, 2400).await;
    f.s.tick(2).await;
    let m = f.a.mark();
    let t0 = f.s.now();
    f.a.send(out::attack(f.b.entity()));
    f.s.tick(25).await;
    let ev = f.a.events_since(m);
    assert_health(&f.b, 0.0, "PRECONDITION: B killed by the punch");
    let ticks: Vec<u64> = added_of(&ev, "slime")
        .into_iter()
        .map(|x| x.0 - t0)
        .collect();
    assert_eq!(ticks, vec![20, 20], "{}", quiet(&ev));
}

/// VANILLA: effects are not cleared at death; the corpse's
///   `triggerOnDeathMobEffects` clears them without RemoveMobEffect packets,
///   and the respawned ServerPlayer is new (`restoreFrom(.., false)` copies
///   no effects; `sendActivePlayerEffects` sends none). Wither (D = 1239,
///   first due at k = 40) therefore never hurts the respawned player.
/// EXPECT: B receives no RemoveMobEffect between the kill and the respawn,
///   no UpdateMobEffect after the Respawn packet, and no DamageEvent / health
///   below 20 in the 100 ticks after respawning.
/// DETECTS: effects carried over a death, spurious removal packets.
#[tokio::test(start_paused = true)]
async fn respawned_player_starts_without_the_corpse_effects() {
    let f = duel_ctl(None, &[]).await;
    f.s.fixture_vitals(&f.b, 1.0, 17, 0.0, 0.0).await;
    f.s.fixture_effect(&f.b, "strength", 1, 2400).await;
    f.s.fixture_effect(&f.b, "wither", 0, 1239).await;
    f.s.tick(1).await;
    let mb = f.b.mark();
    f.a_hits(f.b.entity()).await;
    f.s.tick(28).await;
    let before = f.b.events_since(mb);
    assert_health(&f.b, 0.0, "PRECONDITION: B killed by the punch");
    assert_eq!(
        all_removals(&before, f.b.entity()),
        vec![],
        "no RemoveMobEffect from death to corpse removal:\n{}",
        quiet(&before)
    );
    let mr = f.b.mark();
    f.b.send(out::client_command(0));
    f.s.tick(100).await;
    let after = f.b.events_since(mr);
    let respawn_at = after
        .iter()
        .find(|e| e.id == vanilla::play_cb::RESPAWN)
        .map(|e| e.seq)
        .expect("PRECONDITION: Respawn packet");
    let resent: Vec<_> = after
        .iter()
        .filter(|e| e.seq > respawn_at && matches!(e.pkt, Cb::UpdateMobEffect { .. }))
        .collect();
    assert!(resent.is_empty(), "no effects after respawn: {resent:?}");
    assert_eq!(
        damage_events(&after, f.b.entity()),
        vec![],
        "{}",
        quiet(&after)
    );
    assert_eq!(f.b.st().health.map(|h| h.0), Some(20.0), "respawned health");
}
