//! `entities::edge_tax_boss_wither_bar` — the Wither boss-bar lifecycle:
//! the summon ADD (purple/progress/darken), the 220-tick charge-progress
//! ramp of the three-skull ritual, and the death REMOVE. Status:
//! **Awaiting validation**. Full source map and citations in
//! `edge_tax_boss_wither_support.rs` (module header).
//!
//! SmolMC (U10, 2026-12-20): the roster premise is STALE — WitherBoss IS
//! rostered (mobs.rs:145/:191), `/summon minecraft:wither` succeeds, and
//! the summon-based rows EXECUTE (their reds are genuine defect reports);
//! the ritual row is SETUP-masked via `require_ritual_surface` (the ritual
//! spawn surface is absent — U2 ruling); the stock witnesses carry the
//! contract.

use super::edge_phys_support::dual;
use super::edge_spawn_support::step_until;
use super::edge_tax_boss_wither_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::Cb;

/// VANILLA: `/summon minecraft:wither` spawns a Wither with
/// `invulnerableTicks = 0` (default, `WitherBoss.java:121` — `makeInvulnerable`
/// has no caller on the summon path: the only production caller is
/// `WitherSkullBlock.java:68`), full 300 HP (`:520` MAX_HEALTH) and the
/// boss event `PURPLE`/`PROGRESS`/darken (`:87-89`). The operator tracking
/// the Wither triggers `startSeenByPlayer` → `addPlayer` → ONE ADD packet
/// (`ServerBossEvent.addPlayer`) carrying the CURRENT state: name
/// `entity.minecraft.wither` (no custom name — `Entity.java:3255-3263` +
/// `EntityType.java:525-527`), progress 1.0 (BossEvent default `BossEvent.java:27`;
/// the normal-path `setProgress(health/maxHealth)` = 300/300 = 1.0 is
/// equality-suppressed — `ServerBossEvent.setProgress`), color 5, overlay 0,
/// flags 1 (darken only). No REMOVE/NAME/STYLE/PROPERTIES and no
/// UPDATE_PROGRESS while undamaged.
/// PATH: setup(NIGHT_CREATIVE) → `/summon minecraft:wither 4.5 65 4.5` →
/// wait ADD → step 10 ticks.
/// EXPECT: exactly one ADD with the fields above; AddEntity wither; zero
/// other boss-bar ops through ADD+10.
/// WHY: every field is a literal source value (support module header).
/// DETECTS: a missing/duplicated ADD, a wrong color/overlay/flags/name,
/// a progress value other than 1.0 at ADD, spurious UPDATE_PROGRESS on an
/// undamaged full-health Wither, a premature REMOVE.
/// LIMITS: the ADD tick is not pinned (pairing timing); the Wither's exact
/// position is not asserted (hover drift).
async fn sc_wither_summon_adds_purple_progress_bar(b: &Backend) {
    let c = wither_setup(b, super::edge_spawn_support::Env::NIGHT_CREATIVE).await;
    // The mark MUST precede the summon: pairing sends AddEntity AND the
    // boss ADD in the same tick (startSeenByPlayer rides the tracking
    // pass), so a mark taken after `summon_wither` returns can miss the ADD.
    let mark = c.mark();
    let w = summon_wither(b, &c, [4.5, 65.0, 4.5]).await;
    step_until(b, &c, mark, 40, "wither boss-bar ADD", |ev| {
        boss_hits(ev).iter().any(|h| h.op == 0)
    })
    .await;
    let ev = c.events_since(mark);
    let (_p, a) = single_add(&ev);
    assert_eq!(
        a.name_key.as_deref(),
        Some("entity.minecraft.wither"),
        "ADD name (translatable \"entity.minecraft.wither\", EntityType \
         descriptionId):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        a.progress,
        Some(1.0),
        "ADD progress 1.0 (BossEvent default; 300/300 suppressed)"
    );
    assert_eq!(a.color, Some(COLOR_PURPLE), "ADD color PURPLE (5)");
    assert_eq!(
        a.overlay,
        Some(OVERLAY_PROGRESS),
        "ADD overlay PROGRESS (0)"
    );
    assert_eq!(
        a.flags,
        Some(FLAGS_DARKEN),
        "ADD flags 1 (darkenScreen only)"
    );
    assert_eq!(a.tick >= w.tick, true, "ADD not after the AddEntity");
    // Ten quiet ticks: no other bar traffic while the Wither is undamaged.
    b.tick(10).await;
    b.quiet().await;
    let ev2 = c.events_since(mark);
    let hits = boss_hits(&ev2);
    let stray: Vec<String> = hits
        .iter()
        .filter(|h| h.op != 0)
        .map(|h| format!("op {} at tick {}", h.op, h.tick))
        .collect();
    assert!(
        stray.is_empty(),
        "boss-bar traffic beyond the single ADD (undamaged 300/300 = 1.0 \
         is equality-suppressed):\n{}\n{}",
        stray.join(", "),
        fmt_events(&ev2)
    );
    c.assert_healthy();
}

/// VANILLA: the three-skull ritual via the placement path
/// (`WitherSkullBlock.checkSpawn` :51-84, triggered by the THIRD skull's
/// `setPlacedBy` — `BlockItem.java:45,57,85`) spawns the Wither and calls
/// `makeInvulnerable()` (:362-366): invulnerableTicks 220, boss progress
/// 0.0, health 100 (300/3). The ADD (pairing in the chunkSource phase,
/// BEFORE the entity phase — `ServerLevel.java:386` vs :406; the placement
/// handler runs between ticks, `MinecraftServer.java:929-930`) carries 0.0;
/// then the charge branch (`WitherBoss.java:257-270`) emits
/// UPDATE_PROGRESS `1 - i/220` EVERY tick (i = 219..0 → charge tick k =
/// k/220, bit-exact f32), charge tick k at tick P+k (P = ADD tick): the
/// placement handler adds the wither during P's packet phase; ChunkMap
/// pairs it in the chunkSource phase (`ServerLevel.java:386-387` → ADD at
/// P) but the ENTITY phase (:406) skips it — `entityTickList` membership
/// only lands via `onTickingStart` (`ServerLevel.java:2052-2055`) when
/// `entityManager.tick` (:443, AFTER the entity phase) flushes the pending
/// add — so the first `customServerAiStep` runs at P+1 (gate-3-observed,
/// fully explained by this phase chain). At k = 220 (tick P+220) the
/// progress reaches exactly 1.0
/// and the end-of-charge explosion fires (:260-265 — the SURVIVAL DamageEvent
/// leg is `sc_wither_charge_end_explosion_damages_a_nearby_player`). After
/// the charge, health is back at 300 (the charge branch heals 10 every 10
/// ticks, :268-270 — capped), so `setProgress(300/300)` = 1.0 is
/// equality-suppressed: no further rows.
/// PATH: placement ritual fixture (creative observer) → wait ADD → step
/// 220 ticks → step 10 more.
/// EXPECT: ADD(0.0, purple/progress/flags 1) at P; exactly 220
/// UPDATE_PROGRESS rows with values k/220 at P+k, k = 1..=220; last row
/// 1.0 at P+220; no other boss ops ever; no rows after P+220.
/// WHY: the ramp formula is the literal Java expression; the tick model is
/// the phase-order chain in `ritual_wither_placed`'s doc.
/// DETECTS: a wrong denominator/offset (e.g. 221 or k−1 rows), duplicate or
/// missing rows, a progress value off the k/220 grid, rows continuing past
/// the charge, a wrong ADD style, a ritual that does not spawn.
/// LIMITS: the mid-charge heal cadence (tickCount%10 alignment) is not
/// pinned — the ramp does not depend on health; the ritual block updates
/// (skull placements, pumpkin-free pattern) are not asserted beyond the
/// AddEntity precondition.
async fn sc_wither_ritual_charge_progress_ramp_exact(b: &Backend) {
    require_ritual_surface(b, "wither_ritual_charge_progress_ramp_exact");
    let c = wither_setup(b, super::edge_spawn_support::Env::NIGHT_CREATIVE).await;
    let (w, mark) = ritual_wither_placed(b, &c).await;
    let (_p_tick, a) = single_add(&c.events_since(mark));
    assert_eq!(
        a.progress,
        Some(0.0),
        "ADD progress 0.0 (makeInvulnerable setProgress(0.0F) before the \
         first aiStep; pairing precedes the entity phase):\n{}",
        fmt_events(&c.events_since(mark))
    );
    assert_eq!(a.color, Some(COLOR_PURPLE), "ADD color PURPLE (5)");
    assert_eq!(
        a.overlay,
        Some(OVERLAY_PROGRESS),
        "ADD overlay PROGRESS (0)"
    );
    assert_eq!(a.flags, Some(FLAGS_DARKEN), "ADD flags 1 (darkenScreen)");
    assert!(
        w.tick <= a.tick,
        "ADD tick {} before AddEntity tick {}",
        a.tick,
        w.tick
    );
    // Step the whole charge: rows k = 1..=220 at P+k.
    b.tick(222).await;
    b.quiet().await;
    let ev = c.events_since(mark);
    let hits = boss_hits(&ev);
    let prog: Vec<&BossHit> = hits.iter().filter(|h| h.op == 2).collect();
    assert_eq!(
        prog.len(),
        220,
        "PRECONDITION: exactly 220 charge UPDATE_PROGRESS rows (k = 1..=220):\n{}",
        fmt_events(&ev)
    );
    let mut failures: Vec<String> = Vec::new();
    for (k, h) in prog.iter().enumerate() {
        let want_k = k as u64 + 1;
        if h.tick != a.tick + want_k {
            failures.push(format!(
                "row k={want_k}: at tick {} != {} (ADD_tick+k)",
                h.tick,
                a.tick + want_k
            ));
        }
        if h.progress != Some(charge_progress(want_k)) {
            failures.push(format!(
                "row k={want_k}: progress {:?} != {:?} (1 - (220-k)/220 f32 \
                 bit-exact)",
                h.progress,
                charge_progress(want_k)
            ));
        }
    }
    let other: Vec<String> = hits
        .iter()
        .filter(|h| h.op != 0 && h.op != 2)
        .map(|h| format!("op {} at tick {}", h.op, h.tick))
        .collect();
    if !other.is_empty() {
        failures.push(format!("non-ramp boss packets: {}", other.join(", ")));
    }
    assert!(
        failures.is_empty(),
        "charge ramp matrix rows:\n{}\n{}",
        failures.join("\n"),
        fmt_events(&ev)
    );
    // Post-charge: health 300/300 = 1.0 → equality-suppressed; no rows.
    b.tick(10).await;
    b.quiet().await;
    let ev2 = c.events_since(mark);
    let post: Vec<String> = boss_hits(&ev2)
        .iter()
        .filter(|h| h.op == 2 && h.tick > a.tick + 220)
        .map(|h| format!("op 2 progress {:?} at tick {}", h.progress, h.tick))
        .collect();
    assert!(
        post.is_empty(),
        "UPDATE_PROGRESS rows after the charge (300/300 = 1.0 is suppressed): {}",
        post.join(", ")
    );
    c.assert_healthy();
}

/// VANILLA: killing the Wither ends the bar: `die` broadcasts EntityEvent 3
/// (`LivingEntity.java:1611` `broadcastEntityEvent(this, (byte) 3)`), the
/// death animation removes the entity 20 ticks later (`LivingEntity.tickDeath`
/// — the raid slice's proven untrack sweep), and the untrack calls
/// `stopSeenByPlayer` → `bossEvent.removePlayer` → ONE REMOVE packet
/// (`ServerBossEvent.removePlayer`, wire op 1, `ClientboundBossEventPacket.java:21-34`).
/// PATH: setup → summon → wait ADD → console `kill <uuid>` (generic_kill —
/// bypasses any invulnerability, though a summoned Wither has none) → wait
/// RemoveEntities.
/// EXPECT: EntityEvent 3 for the Wither id; exactly one REMOVE with the ADD
/// bar id, after the kill; RemoveEntities naming the id within 40 ticks of
/// the kill; no boss traffic after the REMOVE.
/// WHY: the death→untrack→REMOVE chain is source-cited (above); the 20-tick
/// removal is the established raid-slice death-animation fact.
/// DETECTS: a bar that survives the death, a duplicate REMOVE, a REMOVE
/// without the death, a bar id mismatch.
/// LIMITS: the RemoveEntities sweep tick is windowed (≤40), not pinned.
async fn sc_wither_bar_removed_on_death(b: &Backend) {
    let c = wither_setup(b, super::edge_spawn_support::Env::NIGHT_CREATIVE).await;
    // Mark before the summon (same-tick AddEntity+ADD pairing — see B1).
    let mark = c.mark();
    let w = summon_wither(b, &c, [4.5, 65.0, 4.5]).await;
    step_until(b, &c, mark, 40, "wither boss-bar ADD", |ev| {
        boss_hits(ev).iter().any(|h| h.op == 0)
    })
    .await;
    let (_, a) = single_add(&c.events_since(mark));
    let kill_mark = c.mark();
    kill_wither(b, &c, w.uuid).await;
    step_until(
        b,
        &c,
        kill_mark,
        40,
        "wither RemoveEntities (death sweep)",
        |ev| remove_ticks(ev, w.id).first().copied().is_some(),
    )
    .await;
    let ev = c.events_since(mark);
    // Positive trigger evidence: the death broadcast really happened.
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 3 } if id == w.id)),
        "PRECONDITION: EntityEvent 3 (death) for the Wither:\n{}",
        fmt_events(&ev)
    );
    let hits = boss_hits(&ev);
    let removes: Vec<&BossHit> = hits.iter().filter(|h| h.op == 1).collect();
    assert_eq!(
        removes.len(),
        1,
        "PRECONDITION: exactly one boss-bar REMOVE after the death:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(removes[0].id, a.id, "REMOVE carries the ADD bar UUID");
    let sweep = remove_ticks(&ev, w.id)
        .first()
        .copied()
        .expect("PRECONDITION: wither RemoveEntities");
    assert!(
        removes[0].tick >= sweep,
        "REMOVE at tick {} before the death sweep tick {} (untrack drives it)",
        removes[0].tick,
        sweep
    );
    let after: Vec<String> = boss_hits(&ev)
        .iter()
        .filter(|h| h.tick > removes[0].tick)
        .map(|h| format!("op {} at tick {}", h.op, h.tick))
        .collect();
    assert!(
        after.is_empty(),
        "boss-bar packets after the REMOVE: {}",
        after.join(", ")
    );
    c.assert_healthy();
}

dual! {
    wither_summon_adds_purple_progress_bar / stock_wither_summon_adds_purple_progress_bar => sc_wither_summon_adds_purple_progress_bar();
    wither_ritual_charge_progress_ramp_exact / stock_wither_ritual_charge_progress_ramp_exact => sc_wither_ritual_charge_progress_ramp_exact();
    wither_bar_removed_on_death / stock_wither_bar_removed_on_death => sc_wither_bar_removed_on_death();
}
