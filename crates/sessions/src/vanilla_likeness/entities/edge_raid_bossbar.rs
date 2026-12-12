//! `entities::edge_raid_bossbar` — the raid boss-bar lifecycle: the 300-tick
//! inter-wave countdown, the alive-count name, the peaceful stop and the
//! village-loss defeat chain (Awaiting validation).
//!
//! Source map (full citations in `edge_raid_support.rs`):
//! `Raid.tick` ONGOING branch (`Raid.java:286-425`): between waves with
//! `raidCooldownTicks > 0`, `updatePlayers` at cooldown 300 or `% 20 == 0`
//! (raid ticks 1, 21, …, 281 — the player is already in the bar's set after
//! raid tick 1, so those runs send nothing), `--cooldown`, then
//! `setProgress(clamp((300 - cooldown)/300))` — raid tick k carries progress
//! `k/300` (f32, bit-exact: the Java expression casts the int difference to
//! float and divides by `300.0F`). The raid is created during an entity
//! phase, `raids.tick` runs BEFORE the entity phase (`ServerLevel.tick`
//! :381-384 vs :406+), so the first raid tick — with the ADD (cooldown==300
//! → `updatePlayers` → `addPlayer` → ADD packet with the constructor's
//! progress 0.0) and the first UPDATE_PROGRESS (1/300) — is the NEXT server
//! tick after creation (ADD_tick). The countdown branch does NOT return, so
//! at raid tick 300 (ADD_tick+299) the cooldown hits 0, progress reaches
//! 300/300 = 1.0 and the SAME tick's spawn loop
//! (`shouldSpawnGroup` :658-660) spawns wave 1: `spawnGroup` resets
//! `totalHealth`, adds every fresh raider's health (`joinRaid` →
//! `addWaveMob(updateHealth=true)`) and ends with `updateBossbar` —
//! progress 1.0 == 1.0, so NO progress packet; one `RAID_HORN` per group
//! (`playSound` :530-550: NEUTRAL source 6, volume 64.0, pitch 1.0, position
//! 13 blocks from each player toward the spawn center, wire
//! `(int)(coord*8)`). The inter-wave else-if reset (:346-349, guarded by
//! `groupsSpawned > 0` — which is exactly what lets wave 1 through) sets
//! cooldown 300 on the first raid tick after the last wave death and
//! RETURNS; the next wave therefore spawns at (last-death tick)+301.
//! Alive-count name (`Raid.java:352-360`): every `ticksActive % 20 == 0`
//! with `raidersAlive <= 2` → `setName(RAID_NAME_COMPONENT.copy().append(
//! " - ").append(translatable("event.minecraft.raid.raiders_remaining",
//! alive)))` — a COMPOSITE component: the wire form keeps the top-level
//! `translate` key `event.minecraft.raid` and carries the count in `extra`
//! (`ComponentSerialization.java:70-86`); `MutableComponent.equals` compares
//! contents+style+siblings (`MutableComponent.java:115`), so repeated
//! `% 20` runs with the same count send nothing.
//! Inter-wave reset: at the FIRST raid tick with zero raiders alive and
//! `groupsSpawned > 0` (`Raid.java:346-349`): cooldown → 300, `setName` base
//! (broadcast only on change — `ServerBossEvent.setName`), `return`. The
//! next raid tick starts the countdown at progress 1/300. The death's own
//! `updateBossbar` (progress 0.0) is sent at `/kill` command time (between
//! ticks), stamped one frozen tick BEFORE the reset tick.
//! Peaceful stop (`Raid.java:291-294`): `difficulty == PEACEFUL` →
//! `stop()` → `raidEvent.removeAllPlayers()` → REMOVE on the first stepped
//! tick. The illagers themselves are `notInPeaceful` types
//! (`EntityTypes.java:291,303,339,343,218` + all five raid kinds carry
//! `.notInPeaceful()`) → `Mob.checkDespawn` (:754-757) discards them on the
//! same tick.
//! Loss (`Raid.java:304-315` + :428-444): destroying the bed HEAD removes
//! the only village HOME POI (HEAD-only filter, `PoiTypes.java:45-50,108`);
//! the POI removal is deferred through `getServer().execute`
//! (`ServerLevel.updatePOIOnBlockStateChange` :1569-1594), so LOSS lands at
//! the first raid tick after the queue drains (F+1 or F+2 — disclosed
//! window). The `else if (isOver())` celebration branch: `celebrationTicks`
//! increments every tick; every 20th → loss name
//! `event.minecraft.raid.defeat.full` (a simple translatable — top-level
//! `translate`); at `celebrationTicks >= 600` → `stop()` → REMOVE. The
//! name→REMOVE interval is exactly 580 ticks (600 − 20), checked BEFORE the
//! `% 20` name block, so no name packet rides the removal tick. The loss
//! path never touches progress (`setProgress(0.0F)` is victory-only).
//!
//! SmolMC: every scenario fails at the village fixture's villager summon
//! (`commands.summon.failed` — no villager/illager `MobKind`), a uniform
//! SETUP mask; the stock witnesses carry the contract.

use super::edge_drops_support::cmd;
// The `/`-form `dual!` (SmolMC test + ignored stock witness per scenario)
// from `edge_phys_support`; the explicit import shadows the differently
// shaped `dual!` re-exported by the `edge_spawn_support` glob below.
use super::edge_phys_support::dual;
use super::edge_raid_support::*;
use super::edge_sounds_support::{SoundHit, hits_named, pos_disp, sound_hits};
use super::edge_spawn_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::{Event, fmt_events};

/// The wave-1 raider AddEntities at tick `wave_tick` inside `ev`.
fn wave1_at(ev: &[Event], wave_tick: u64) -> Vec<RaiderAdd> {
    raiders_at(ev, wave_tick)
}

/// VANILLA: the 300-tick countdown — ONE boss-bar ADD (name
/// `event.minecraft.raid`, progress 0.0, color RED 2, overlay NOTCHED_10 2,
/// flags 0: `BossEvent` boolean defaults are false, `Raid` never sets them),
/// then UPDATE_PROGRESS `k/300` (f32 bit-exact) at ADD_tick+(k−1) for
/// k = 1..=300, and NOTHING else: no name change (the `% 20` name runs with
/// zero raiders set the base name — equal, no packet), no style/properties,
/// no REMOVE — through wave 1's spawn tick (ADD_tick+299, the tick the cooldown hits 0), which carries the
/// wave's AddEntities and exactly one RAID_HORN 13 blocks from the player.
/// PATH: village fixture → Bad Omen conversion → 1-tick Raid Omen → raid
/// created → countdown stepped tick-by-tick 300 ticks.
/// EXPECT: as derived; wave 1 on EASY = 4-5 pillagers + 0-1 vindicator
/// (`spawnsPerWaveBeforeBonus` wave 1 + the easy `{0,1}` bonus roll —
/// `Raid.java:887,797-829`), no evoker/witch/ravager anywhere in the window.
/// WHY: the countdown formula, the ADD field values and the horn geometry
/// are all literal source values (module header).
/// DETECTS: a wrong countdown denominator/offset, duplicate or missing
/// progress packets, a wrong bar color/overlay/flags/name, extra bar traffic
/// during the countdown, a wrong wave-1 composition, a missing/misplaced
/// raid horn.
/// LIMITS: the spawn-position search is RNG-bound but the horn assertion
/// uses only its geometric invariant (exactly 13 blocks from the player,
/// `Raid.playSound` :530-550); the horn seed is never asserted. This is a
/// LONG witness (~300 stock steps) and runs on a single test thread.
async fn sc_raid_boss_bar_counts_down_one_progress_packet_per_tick(b: &Backend) {
    let c = village(b, "Bar1", Env::NIGHT_CREATIVE).await;
    let (mark, _conv) = start_raid_via_omen(b, &c, 0).await;
    let (a_tick, a) = single_add(&c.events_since(mark));
    assert_eq!(
        a.name_key.as_deref(),
        Some("event.minecraft.raid"),
        "ADD name (translatable \"event.minecraft.raid\"):\n{}",
        fmt_events(&c.events_since(mark))
    );
    assert_eq!(a.progress, Some(0.0), "ADD progress 0.0 (Raid constructor)");
    assert_eq!(a.color, Some(2), "ADD color RED (BossBarColor ordinal 2)");
    assert_eq!(a.overlay, Some(2), "ADD overlay NOTCHED_10 (ordinal 2)");
    assert_eq!(a.flags, Some(0), "ADD flags 0 (no darkenScreen/music/fog)");
    // Step the countdown: ticks a_tick+1 .. a_tick+299; wave 1 spawns ON
    // a_tick+299 (the tick the cooldown hits 0 — the spawn loop falls
    // through in the same raid tick).
    b.tick(299).await;
    b.quiet().await;
    let ev = c.events_since(mark);
    let hits = boss_hits(&ev);
    let prog: Vec<&BossHit> = hits.iter().filter(|h| h.op == 2).collect();
    assert_eq!(
        prog.len(),
        300,
        "PRECONDITION: exactly 300 UPDATE_PROGRESS packets (k = 1..=300):\n{}",
        fmt_events(&ev)
    );
    let mut failures: Vec<String> = Vec::new();
    for (k, h) in prog.iter().enumerate() {
        let want_k = k as u64 + 1;
        if h.tick != a_tick + want_k - 1 {
            failures.push(format!(
                "row k={want_k}: progress packet at tick {} != {} (ADD_tick+(k-1))",
                h.tick,
                a_tick + want_k - 1
            ));
        }
        if h.progress != Some(countdown_progress(want_k)) {
            failures.push(format!(
                "row k={want_k}: progress {:?} != {:?} (k/300 f32 bit-exact)",
                h.progress,
                countdown_progress(want_k)
            ));
        }
    }
    // No other boss traffic through the wave-1 spawn tick.
    let other: Vec<String> = hits
        .iter()
        .filter(|h| h.op != 0 && h.op != 2)
        .map(|h| format!("op {} at tick {}", h.op, h.tick))
        .collect();
    if !other.is_empty() {
        failures.push(format!(
            "non-countdown boss packets in the window: {}",
            other.join(", ")
        ));
    }
    assert!(
        failures.is_empty(),
        "countdown matrix rows:\n{}\n{}",
        failures.join("\n"),
        fmt_events(&ev)
    );
    // Wave 1 at a_tick+299: EASY composition bounds.
    let w1 = wave1_at(&ev, a_tick + 299);
    assert!(
        (4..=6).contains(&w1.len()),
        "wave 1 at ADD_tick+299: {} raiders (EASY: 4-5 pillagers + 0-1 \
         vindicator):\n{}",
        w1.len(),
        fmt_events(&ev)
    );
    let vind = w1.iter().filter(|r| r.kind == "vindicator").count();
    assert!(vind <= 1, "wave 1 vindicators {vind} > 1 (easy bonus roll)");
    let non_wave1 = raider_adds(&ev, &["evoker", "witch", "ravager"]);
    assert!(
        non_wave1.is_empty(),
        "evoker/witch/ravager spawned on EASY wave 1 (spawnsPerWaveBeforeBonus \
         wave 1 = 0 for all three, bonus rolls 0):\n{}",
        fmt_events(&ev)
    );
    // Exactly one RAID_HORN at the spawn tick, 13 blocks from the player.
    let sounds = sound_hits(&ev);
    let horns: Vec<&SoundHit> = hits_named(&sounds, &["event.raid.horn"])
        .into_iter()
        .filter(|h| h.tick == a_tick + 299)
        .collect();
    assert_eq!(
        horns.len(),
        1,
        "PRECONDITION: exactly one RAID_HORN at the wave-1 spawn tick:\n{}",
        fmt_events(&ev)
    );
    let horn = horns[0];
    assert_eq!(horn.source, 6, "RAID_HORN source NEUTRAL (6)");
    assert_eq!(horn.volume, 64.0, "RAID_HORN volume 64.0");
    assert_eq!(horn.pitch, 1.0, "RAID_HORN pitch 1.0");
    let ppos = {
        let st = c.st();
        st.position
            .expect("PRECONDITION: client knows the player position")
    };
    let wire = horn
        .pos
        .expect("PRECONDITION: ClientboundSoundPacket carries a position");
    let dist = pos_disp(wire, ppos);
    assert!(
        (12.8..=13.2).contains(&dist),
        "RAID_HORN position {dist:.3} blocks from the player (expected 13, \
         wire (int)(coord*8) truncation ±1/8 per axis): wire {wire:?}, \
         player {ppos:?}"
    );
    assert!(
        (wire[1] as f64 / 8.0 - ppos[1]).abs() < 0.01,
        "RAID_HORN y {} != player y {} (playSound sends player.getY())",
        wire[1] as f64 / 8.0,
        ppos[1]
    );
    c.assert_healthy();
}

/// VANILLA: the alive-count name and the inter-wave reset chain. Killing
/// down to exactly 2 raiders puts the bar on the COMPOSITE
/// `event.minecraft.raid.raiders_remaining` name at the next `ticksActive %
/// 20 == 0` tick (top-level `translate` stays `event.minecraft.raid`; the
/// count rides in `extra`). Killing the last two: the death's own
/// `updateBossbar` sends progress 0.0 at command time (frozen tick F), the
/// first raid tick after that (F+1) resets cooldown to 300 and re-sends the
/// base name, and the next tick (F+2) carries countdown progress 1/300.
/// PATH: village fixture → raid → wave 1 → kill N−2 by console UUID → wait
/// for the count name → kill the last two → observe the reset chain.
/// EXPECT: exactly one raiders_remaining(2) UPDATE_NAME (repeated `% 20`
/// runs are equality-suppressed); exactly one base-name UPDATE_NAME at
/// exactly F+1; UPDATE_PROGRESS(0.0) at exactly F; UPDATE_PROGRESS(1/300)
/// at exactly F+2; every wave-1 raider really removed (bounded window).
/// WHY: `Raid.java:346-349` (reset), :352-360 (count name),
/// `ServerBossEvent.setName/setProgress` (change-only broadcast),
/// `Raider.die` → `removeFromRaid(false)` → `updateBossbar` at command time.
/// DETECTS: a missing/wrong alive-count name, a count that is not the int
/// `with` argument, a reset off by one tick, a progress packet that fires
/// without a change, raiders that are not actually removed.
/// LIMITS: the `% 20` phase of the count name is not pinned (≤40-tick
/// window); the RemoveEntities untrack sweep timing is not source-pinned
/// (≤20-tick window); the kill burst's intermediate progress packets
/// (48/T etc.) are not asserted row-by-row.
async fn sc_raid_boss_bar_reports_remaining_raiders(b: &Backend) {
    let c = village(b, "Bar2", Env::NIGHT_CREATIVE).await;
    let (mark, _conv) = start_raid_via_omen(b, &c, 0).await;
    let (a_tick, _a) = single_add(&c.events_since(mark));
    let wave_tick = a_tick + 299;
    b.tick(299).await;
    b.quiet().await;
    let w1 = wave1_at(&c.events_since(mark), wave_tick);
    let n = w1.len();
    assert!(
        (4..=6).contains(&n),
        "PRECONDITION: wave 1 has 4-6 raiders, got {n}:\n{}",
        fmt_events(&c.events_since(mark))
    );
    // Kill all but two (commands between ticks; die() runs at command time).
    for r in &w1[..n - 2] {
        kill_uuid(b, &c, r.uuid).await;
    }
    // The alive-count name at the next %20 tick.
    let m2 = c.mark();
    let is_remaining2 = |h: &BossHit| {
        h.op == 3
            && h.name_key.as_deref() == Some("event.minecraft.raid")
            && h.extra_ints
                .iter()
                .any(|(k, v)| k == "event.minecraft.raid.raiders_remaining" && *v == 2)
    };
    step_until(b, &c, m2, 40, "raiders_remaining(2) UPDATE_NAME", |ev| {
        boss_hits(ev).iter().any(|h| is_remaining2(h))
    })
    .await;
    let hits2 = boss_hits(&c.events_since(m2));
    let rem: Vec<&BossHit> = hits2.iter().filter(|h| is_remaining2(h)).collect();
    assert_eq!(
        rem.len(),
        1,
        "PRECONDITION: exactly one raiders_remaining(2) UPDATE_NAME \
         (repeated % 20 runs are equality-suppressed):\n{}",
        fmt_events(&c.events_since(m2))
    );
    // Kill the last two; F = the frozen tick the commands applied at.
    for r in &w1[n - 2..] {
        kill_uuid(b, &c, r.uuid).await;
    }
    let s = stock_only(b, "bossbar raiders_remaining");
    let f_tick = s.game_time().await;
    // The inter-wave reset: base name at the first raid tick after the last
    // death.
    let m3 = c.mark();
    let is_base_name = |h: &BossHit| {
        h.op == 3
            && h.name_key.as_deref() == Some("event.minecraft.raid")
            && h.extra_ints.is_empty()
            && h.name_with.is_none()
    };
    step_until(
        b,
        &c,
        m3,
        40,
        "base-name UPDATE_NAME (inter-wave reset)",
        |ev| boss_hits(ev).iter().any(|h| is_base_name(h)),
    )
    .await;
    let hits3 = boss_hits(&c.events_since(m3));
    let base: Vec<&BossHit> = hits3.iter().filter(|h| is_base_name(h)).collect();
    assert_eq!(
        base.len(),
        1,
        "PRECONDITION: exactly one base-name UPDATE_NAME from the reset:\n{}",
        fmt_events(&c.events_since(m3))
    );
    let g_tick = base[0].tick;
    assert_eq!(
        g_tick,
        f_tick + 1,
        "the inter-wave reset (cooldown 300 + base name) runs on the FIRST \
         raid tick after the last kill: base name at {g_tick}, frozen tick \
         after the kill commands {f_tick}"
    );
    // The next countdown tick carries progress 1/300; the death's own 0.0
    // was stamped at F.
    b.tick(1).await;
    b.quiet().await;
    let ev = c.events_since(mark);
    let hits4 = boss_hits(&ev);
    let p1: Vec<&BossHit> = hits4
        .iter()
        .filter(|h| h.op == 2 && h.tick == g_tick + 1)
        .collect();
    assert_eq!(
        p1.len(),
        1,
        "PRECONDITION: exactly one UPDATE_PROGRESS at reset+1:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        p1[0].progress,
        Some(countdown_progress(1)),
        "countdown restarts at 1/300 (Raid.java:344)"
    );
    let p0: Vec<&BossHit> = hits4
        .iter()
        .filter(|h| h.op == 2 && h.tick == f_tick && h.progress == Some(0.0))
        .collect();
    assert_eq!(
        p0.len(),
        1,
        "PRECONDITION: the last death's updateBossbar sent progress 0.0 at \
         the command's frozen tick {f_tick}:\n{}",
        fmt_events(&ev)
    );
    // Action proof: every wave-1 raider was really removed.
    step_until(
        b,
        &c,
        mark,
        20,
        "RemoveEntities of all wave-1 raiders",
        |ev| w1.iter().all(|r| !remove_ticks(ev, r.id).is_empty()),
    )
    .await;
    c.assert_healthy();
}

/// VANILLA: `difficulty peaceful` stops the raid on the very next tick
/// (`Raid.java:291-294` → `stop()` → `raidEvent.removeAllPlayers()` → REMOVE)
/// and discards the illagers themselves — all five raid kinds are registered
/// `.notInPeaceful()` (`EntityTypes.java:218,291,303,339,343`) so
/// `Mob.checkDespawn` (:754-757) removes them in the same tick's entity
/// phase. No boss packet ever follows the stop (the raid leaves the map,
/// `Raids.java:98-99`).
/// PATH: village fixture → raid → wave 1 → `difficulty peaceful` (console,
/// between ticks) → one stepped tick → bounded discard window.
/// EXPECT: exactly one REMOVE at frozen_tick+1 (the first stepped tick);
/// every wave-1 raider removed within 20 ticks; zero boss packets after the
/// REMOVE.
/// WHY: the peaceful clause is the first check of the ONGOING branch;
/// `raids.tick` runs before the entity phase, so the REMOVE and the discards
/// land on the same tick; the raid is gone from the map afterwards.
/// DETECTS: a raid that survives peaceful, a delayed REMOVE, illagers that
/// persist, post-stop bar traffic.
/// LIMITS: the discard (RemoveEntities) sweep timing is not source-pinned to
/// one tick (≤20-tick window); the difficulty command applies between ticks
/// (the harness console path), so the +1 anchor is the frozen tick read via
/// `time query gametime`.
async fn sc_raid_stops_and_illagers_are_discarded_on_peaceful(b: &Backend) {
    let c = village(b, "Bar3", Env::NIGHT_CREATIVE).await;
    let (mark, _conv) = start_raid_via_omen(b, &c, 0).await;
    let (a_tick, _a) = single_add(&c.events_since(mark));
    let wave_tick = a_tick + 299;
    b.tick(299).await;
    b.quiet().await;
    let w1 = wave1_at(&c.events_since(mark), wave_tick);
    assert!(
        !w1.is_empty(),
        "PRECONDITION: wave 1 spawned before the difficulty change:\n{}",
        fmt_events(&c.events_since(mark))
    );
    let s = stock_only(b, "bossbar peaceful stop");
    let f_tick = s.game_time().await;
    s.difficulty("peaceful").await;
    s.step(1).await;
    s.quiet().await;
    let ev = c.events_since(mark);
    let hits = boss_hits(&ev);
    let removes: Vec<&BossHit> = hits.iter().filter(|h| h.op == 1).collect();
    assert_eq!(
        removes.len(),
        1,
        "PRECONDITION: exactly one boss-bar REMOVE (the peaceful stop):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        removes[0].tick,
        f_tick + 1,
        "the REMOVE lands on the first stepped tick after `difficulty \
         peaceful` (raids.tick runs before the entity phase; frozen tick {f_tick})"
    );
    // The illagers are discarded on the same tick's entity phase.
    step_until(
        b,
        &c,
        mark,
        20,
        "RemoveEntities of the peaceful-discarded wave-1 raiders",
        |ev| w1.iter().all(|r| !remove_ticks(ev, r.id).is_empty()),
    )
    .await;
    // No boss traffic after the stop (the raid left the map).
    let ev_all = c.events_since(mark);
    let hits_all = boss_hits(&ev_all);
    let after: Vec<String> = hits_all
        .iter()
        .filter(|h| h.tick > removes[0].tick)
        .map(|h| format!("op {} at tick {}", h.op, h.tick))
        .collect();
    assert!(
        after.is_empty(),
        "boss-bar packets after the peaceful stop: {}",
        after.join(", ")
    );
    c.assert_healthy();
}

/// VANILLA: destroying the bed HEAD removes the only village HOME POI (the
/// HEAD-only filter, `PoiTypes.java:45-50,108`); with waves already spawned
/// the raid goes to LOSS (`Raid.java:304-315`: `groupsSpawned > 0`), the
/// celebration branch names the bar `event.minecraft.raid.defeat.full` at
/// celebration tick 20 (`Raid.java:428-444`) and REMOVEs it at tick 600 —
/// exactly 580 ticks after the name. The loss path never touches progress.
/// PATH: village fixture → raid → wave 1 → `setblock <bed head> air`
/// (chat command, applied between ticks at frozen tick F) → observe the
/// defeat name (window F+20..=F+24: the POI removal is deferred through
/// `getServer().execute`, `ServerLevel.java:1569-1594`, so LOSS ∈ {F+1,
/// F+2}) → bulk-step exactly 580 ticks → the REMOVE must land on the LAST
/// bulk tick.
/// EXPECT: exactly one defeat.full UPDATE_NAME in the window; zero
/// UPDATE_PROGRESS from the name tick on (the loss branch only sets the
/// name); exactly one REMOVE at name_tick+580; no boss packet after it.
/// WHY: the name→REMOVE interval is 600 − 20 = 580 ticks by the celebration
/// counter, and the `>= 600` stop check runs BEFORE the `% 20` name block
/// (no name packet rides the removal tick).
/// DETECTS: a village loss that keeps the bar, a wrong defeat key, a wrong
/// celebration cadence, a REMOVE at the wrong offset, progress packets on
/// the loss path.
/// LIMITS: the LOSS tick itself is not observed directly (the boss bar is
/// the only observable; the F+20..=F+24 name window absorbs the execute-queue
/// deferral); the 580-tick stretch uses ONE bulk `tick step 580` (packets
/// inside it are stamped with the end tick — sufficient because the only
/// expected traffic in the stretch is the final REMOVE; any stray packet
/// would still be caught by the after-window assertions).
async fn sc_raid_bar_reports_defeat_when_the_village_is_destroyed(b: &Backend) {
    let c = village(b, "Bar4", Env::NIGHT_CREATIVE).await;
    let (mark, _conv) = start_raid_via_omen(b, &c, 0).await;
    let (a_tick, _a) = single_add(&c.events_since(mark));
    let wave_tick = a_tick + 299;
    b.tick(299).await;
    b.quiet().await;
    let w1 = wave1_at(&c.events_since(mark), wave_tick);
    assert!(
        !w1.is_empty(),
        "PRECONDITION: wave 1 spawned before the bed destruction:\n{}",
        fmt_events(&c.events_since(mark))
    );
    // Destroy the bed HEAD (the HOME POI).
    cmd(
        b,
        &c,
        &format!(
            "setblock {} {} {} minecraft:air",
            BED_HEAD[0], BED_HEAD[1], BED_HEAD[2]
        ),
        "commands.setblock.success",
    )
    .await;
    let s = stock_only(b, "bossbar village loss");
    let f_tick = s.game_time().await;
    // The defeat name (window F+20..=F+24).
    let m2 = c.mark();
    let is_defeat = |h: &BossHit| {
        h.op == 3 && h.name_key.as_deref() == Some("event.minecraft.raid.defeat.full")
    };
    step_until(
        b,
        &c,
        m2,
        40,
        "defeat.full UPDATE_NAME (celebration tick 20)",
        |ev| boss_hits(ev).iter().any(|h| is_defeat(h)),
    )
    .await;
    let ev = c.events_since(mark);
    let hits = boss_hits(&ev);
    let names: Vec<&BossHit> = hits.iter().filter(|h| is_defeat(h)).collect();
    assert_eq!(
        names.len(),
        1,
        "PRECONDITION: exactly one defeat.full UPDATE_NAME:\n{}",
        fmt_events(&ev)
    );
    let n_tick = names[0].tick;
    assert!(
        (f_tick + 20..=f_tick + 24).contains(&n_tick),
        "defeat name at {n_tick}, expected frozen tick {f_tick} + 20..=24 \
         (LOSS at the first raid tick after the deferred POI removal, name \
         at celebration tick 20)"
    );
    // Bulk-step exactly 580 ticks: the REMOVE must land on the last tick.
    b.tick_bulk(580).await;
    b.quiet().await;
    let ev = c.events_since(mark);
    let hits = boss_hits(&ev);
    let removes: Vec<&BossHit> = hits.iter().filter(|h| h.op == 1).collect();
    assert_eq!(
        removes.len(),
        1,
        "PRECONDITION: exactly one boss-bar REMOVE (celebration tick 600):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        removes[0].tick,
        n_tick + 580,
        "REMOVE at defeat-name+580 exactly (celebrationTicks 600, checked \
         before the % 20 name block)"
    );
    // No progress packets from the name tick on (loss path never sets them);
    // no boss traffic after the REMOVE.
    let stray_prog: Vec<String> = hits
        .iter()
        .filter(|h| h.op == 2 && h.tick >= n_tick)
        .map(|h| format!("op 2 progress {:?} at tick {}", h.progress, h.tick))
        .collect();
    assert!(
        stray_prog.is_empty(),
        "UPDATE_PROGRESS on the loss celebration path: {}",
        stray_prog.join(", ")
    );
    let after: Vec<String> = hits
        .iter()
        .filter(|h| h.tick > removes[0].tick)
        .map(|h| format!("op {} at tick {}", h.op, h.tick))
        .collect();
    assert!(
        after.is_empty(),
        "boss-bar packets after the defeat REMOVE: {}",
        after.join(", ")
    );
    c.assert_healthy();
}

dual! {
    raid_boss_bar_counts_down_one_progress_packet_per_tick / stock_raid_boss_bar_counts_down_one_progress_packet_per_tick => sc_raid_boss_bar_counts_down_one_progress_packet_per_tick();
    raid_boss_bar_reports_remaining_raiders / stock_raid_boss_bar_reports_remaining_raiders => sc_raid_boss_bar_reports_remaining_raiders();
    raid_stops_and_illagers_are_discarded_on_peaceful / stock_raid_stops_and_illagers_are_discarded_on_peaceful => sc_raid_stops_and_illagers_are_discarded_on_peaceful();
    raid_bar_reports_defeat_when_the_village_is_destroyed / stock_raid_bar_reports_defeat_when_the_village_is_destroyed => sc_raid_bar_reports_defeat_when_the_village_is_destroyed();
}
