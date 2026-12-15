//! `edge_tax_monsters_melee` CREAKING rows — the heart state machine
//! (S-C1), the natural heart→creaking spawn link (S-C2), the protector
//! invulnerability + resin spread + BYPASSES contrast (S-C3), the
//! twitch-vs-instant teardown ordering (S-C4), the activation/freeze/
//! unfreeze/deactivate cycle (S-C5) and the daytime + stuck-counter
//! teardowns (S-C6). Status: AWAITING VALIDATION.
//!
//! Dedup citations (grep-verified 2026-12-13 — cite, never re-pin):
//! - Creaking attribute bases (max_health 1, attack_damage 3, follow_range
//!   32, movement_speed 0.4000000059604645, step_height 1.0625 —
//!   `Creaking.createAttributes` `Creaking.java:131-133`) are the
//!   `attr_base` matrix rows (`attr_base_rows.rs:3179+`, grep-verified
//!   present — the equine C-1 lesson). Cited; S-C5 probes gaze and movement, not attack damage.
//! - The loot tables (creaking_heart drop / resin) are the `edge_loot2`
//!   data catalog (G15 deferral). Cited.
//! - The full wire-index + constant inventory lives in
//!   `edge_tax_monsters_melee_support` (module doc), incl. the
//!   source-derived consequence that a `{home_pos:...}` NBT summon whose
//!   heart does not list it DIES on its first tick (`Creaking.tick`
//!   `:252-288`) — every living bound creaking in these rows is therefore
//!   a heart-spawned PROTECTOR (the natural-spawn fixture).

use super::edge_spawn_support::{key_of, ok, reply, summon};
use super::edge_tax_monsters_melee_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Rd, Text, Wr};
use crate::vanilla_likeness::harness::packets::{self, MetaValue};
use crate::vanilla_likeness::harness::{Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const OP_STATE: &str = "TaxMmC1";
const OP_SPAWN: &str = "TaxMmC2";
const OP_PROT: &str = "TaxMmC3";
const OP_TEAR: &str = "TaxMmC4";
const OP_LOOK: &str = "TaxMmC5";
const OP_DAY: &str = "TaxMmC6";

/// The fixture heart column: heart at (10, 65, 8) with pale oak logs at
/// (10, 64, 8) and (10, 66, 8) (axis y — `hasRequiredLogs` needs BOTH axis
/// neighbours — `CreakingHeartBlock.java:93-108`).
const HEART: [i32; 3] = [10, 65, 8];
const LOG_BELOW: [i32; 3] = [10, 64, 8];
const LOG_ABOVE: [i32; 3] = [10, 66, 8];
/// The observer position (4.5 blocks from the heart — inside the 32-block
/// spawn-player search `CreakingHeartBlockEntity.java:122` and the 32-block
/// follow range of the activation sensor).
const OBSERVER: [f64; 3] = [10.5, 64.0, 12.5];

/// Sets the overworld clock (the timeline keyframes read the clock —
/// `day.json` creaking_active 12600/23401). A precondition. The success
/// key is `commands.time.set.absolute` (`TimeCommand.java:170-172`); a
/// NO-OP clock throws `commands.time.set.already_at_time` (:164-165) —
/// both establish the SAME precondition (the clock sits at `ticks`).
async fn set_time(b: &Backend, a: &crate::vanilla_likeness::harness::Client, ticks: u64) {
    let (texts, _) = reply(b, a, &format!("time set {ticks}")).await;
    let first = texts.first().cloned().expect("the /time set replies");
    let key = key_of(&first).unwrap_or_default();
    assert!(
        key == "commands.time.set.absolute" || key == "commands.time.set.already_at_time",
        "/time set {ticks}: vanilla replies with `commands.time.set.absolute` (or the no-op rejection); got `{key}`:\n{:?}",
        texts
    );
}

/// Places the heart (UPROOTED default) + both axis logs; returns once the
/// block-tick path settled the state (DORMANT by day, AWAKE by night —
/// `CreakingHeartBlock.updateState` `:86-91`). `since` anchors the
/// transition search (a RE-PLANT in the same scenario must not match the
/// first planting's stale transition rows). Returns the settled state id.
async fn plant_heart(
    b: &Backend,
    a: &crate::vanilla_likeness::harness::Client,
    since: usize,
) -> i32 {
    cmd(
        b,
        a,
        &format!(
            "setblock {} {} {} creaking_heart",
            HEART[0], HEART[1], HEART[2]
        ),
        "commands.setblock.success",
    )
    .await;
    steps(b, 4).await;
    cmd(
        b,
        a,
        &format!(
            "setblock {} {} {} pale_oak_log[axis=y]",
            LOG_BELOW[0], LOG_BELOW[1], LOG_BELOW[2]
        ),
        "commands.setblock.success",
    )
    .await;
    cmd(
        b,
        a,
        &format!(
            "setblock {} {} {} pale_oak_log[axis=y]",
            LOG_ABOVE[0], LOG_ABOVE[1], LOG_ABOVE[2]
        ),
        "commands.setblock.success",
    )
    .await;
    // The second log's neighbour update schedules the heart's 1-tick recheck
    // (`updateShape` `:71-74`) → updateState transitions UPROOTED.
    let dormant = vanilla::state("creaking_heart", &[("creaking_heart_state", "dormant")]);
    let awake = vanilla::state("creaking_heart", &[("creaking_heart_state", "awake")]);
    let ev = await_event(
        b,
        a,
        since,
        12,
        "the UPROOTED → DORMANT/AWAKE transition",
        |ev| {
            state_ticks(ev, HEART)
                .iter()
                .any(|(_, s)| *s == dormant || *s == awake)
        },
    )
    .await;
    let settled = state_ticks(&ev, HEART)
        .into_iter()
        .rev()
        .find(|(_, s)| *s == dormant || *s == awake)
        .map(|(_, s)| s)
        .expect("the await gate proves a transition row");
    assert_eq!(
        block_at(a, HEART),
        settled,
        "PRECONDITION: the fresh heart's settled state must be the modelled state"
    );
    settled
}

/// Awaits the heart-bound protector AddEntity (the BE ticker path —
/// `CreakingHeartBlockEntity.serverTick` `:119-134` → `spawnProtector`
/// `:224-238`) and returns (network id, tick, position). The spawn position
/// is RNG within XZ 16 / Y 8 of the heart (`:226`) — callers bound it.
/// `since` anchors the search window (a SECOND spawn in the same scenario
/// must not match the first spawn's stale AddEntity row).
async fn await_protector(
    b: &Backend,
    a: &crate::vanilla_likeness::harness::Client,
    since: usize,
) -> (i32, u64, [f64; 3]) {
    let want = vanilla::entity_type("creaking");
    let ev = await_event(b, a, since, 90, "the heart-spawned protector AddEntity", |ev| {
        ev.iter()
            .any(|e| matches!(&e.pkt, crate::vanilla_likeness::harness::packets::Cb::AddEntity { kind: k, .. } if *k == want))
    })
    .await;
    let (id, tick, pos) =
        ev.iter()
            .find_map(|e| match &e.pkt {
                crate::vanilla_likeness::harness::packets::Cb::AddEntity {
                    id, kind, pos, ..
                } if *kind == want => Some((*id, e.tick, *pos)),
                _ => None,
            })
            .expect("the await gate proves the AddEntity");
    assert!(
        (pos[0] - HEART[0] as f64 - 0.5).abs() <= 16.5
            && (pos[2] - HEART[2] as f64 - 0.5).abs() <= 16.5
            && pos[1] >= HEART[1] as f64 - 8.5
            && pos[1] <= HEART[1] as f64 + 8.5,
        "PRECONDITION: the protector spawned within the XZ-16/Y-8 search envelope (CreakingHeartBlockEntity.java:226), got {pos:?}"
    );
    (id, tick, pos)
}

/// Moves the player to `pos` with rotation (backend-agnostic): stock uses
/// the console `tp` (the same path `op_player`'s place uses); SmolMC uses
/// the `/tp` command. No vibration is emitted by a player teleport (the
/// TELEPORT game event fires only for endermen/shulkers/chorus fruit —
/// grep-verified). A setup helper.
async fn tp_rot(
    b: &Backend,
    a: &crate::vanilla_likeness::harness::Client,
    name: &str,
    pos: [f64; 3],
    yaw: f32,
    pitch: f32,
) {
    match b {
        Backend::Stock(s) => {
            s.tp(name, pos, Some((yaw, pitch))).await;
            steps(b, 1).await;
        }
        Backend::SmolMc(_) => {
            cmd(
                b,
                a,
                &format!("tp @s {} {} {} {} {}", pos[0], pos[1], pos[2], yaw, pitch),
                "commands.teleport.success.location.single",
            )
            .await;
            steps(b, 1).await;
        }
    }
}

/// VANILLA: the heart block state machine — `CreakingHeartBlock` default
/// state UPROOTED + axis y + natural false (`:45`); `hasRequiredLogs`
/// (`:93-108`): BOTH axis-direction neighbours must be `#minecraft:
/// pale_oak_logs` WITH the same AXIS property; the block-tick path
/// `updateState` (`:86-91`): UPROOTED + logs → AWAKE iff CREAKING_ACTIVE
/// else DORMANT (the timeline window [12600, 23401) — `day.json`);
/// `updateShape` schedules a 1-tick recheck (`:71-74`); the BE path
/// `updateCreakingState` (`CreakingHeartBlockEntity.java:150-158`, ticker
/// `random.nextInt(5)+20` `:107`): no logs + no creaking → UPROOTED.
/// PATH (day, `/time set 1000`): (a) heart alone → UPROOTED stable 30
/// ticks (no logs — no transition on either path); (b) + bottom log →
/// still UPROOTED (only ONE axis neighbour — hasRequiredLogs false);
/// (c) + top log → DORMANT within 5 ticks (block-tick path); (d)
/// `/time set 13000` → AWAKE within 40 (BE ticker); (e) `/time set 1000`
/// → DORMANT within 40; (f) top log → axis=x → UPROOTED within 40 (BE
/// path — the block-tick path cannot leave DORMANT); (g) restore axis=y
/// → DORMANT within 5 (block-tick recovery).
/// EXPECT: the exact state-id sequence via `state_ticks` + the fresh
/// `block_at` reads; the two negative windows assert NO transition row.
/// WHY: the state table is the literal updateState/updateCreakingState
/// pair; the axis property must MATCH (`neighbour.getValue(AXIS) != axis →
/// false` `:102`); the UPROOTED heart has NO BE ticker (`getTicker` `:54-56`
/// returns null for UPROOTED) → only neighbour updates can revive it.
/// DETECTS: a missing logs gate, a wrong axis check, a missing day/night
/// timeline read, a state that never uproots, a transition that fires on
/// the block-tick path it cannot fire on.
/// LIMITS: the NATURAL=false default gates the break XP
/// (`tryAwardExperience` `:183-188` — random 20-24) — recorded, not
/// asserted (no player-break fixture in this slice); the 22-26-tick BE
/// ticker interval is RNG (`random.nextInt(5)+20`) — the 40-tick windows
/// bound it; the timeline window edges (12600/23401) are source-pinned in
/// the support self-check, not walked (1000/13000 are interior points).
async fn sc_creacking_heart_state_machine(b: &Backend) {
    let a = rig(b, OP_STATE, OBSERVER).await;
    set_time(b, &a, 1000).await;
    let uprooted = vanilla::state("creaking_heart", &[("creaking_heart_state", "uprooted")]);
    let dormant = vanilla::state("creaking_heart", &[("creaking_heart_state", "dormant")]);
    let awake = vanilla::state("creaking_heart", &[("creaking_heart_state", "awake")]);

    // (a) heart alone — UPROOTED stable (no logs).
    cmd(
        b,
        &a,
        &format!(
            "setblock {} {} {} creaking_heart",
            HEART[0], HEART[1], HEART[2]
        ),
        "commands.setblock.success",
    )
    .await;
    steps(b, 4).await;
    assert_eq!(
        block_at(&a, HEART),
        uprooted,
        "PRECONDITION: the bare heart is UPROOTED (default state — CreakingHeartBlock.java:45)"
    );
    let m = a.mark();
    steps(b, 30).await;
    let ev = a.events_since(m);
    assert!(
        state_ticks(&ev, HEART).is_empty(),
        "vanilla: an UPROOTED heart WITHOUT logs never transitions (no BE ticker — getTicker :54-56; updateState hasLogs false — :86-91):\n{}",
        fmt_events(&ev)
    );

    // (b) + bottom log only — still UPROOTED (one axis neighbour).
    cmd(
        b,
        &a,
        &format!(
            "setblock {} {} {} pale_oak_log[axis=y]",
            LOG_BELOW[0], LOG_BELOW[1], LOG_BELOW[2]
        ),
        "commands.setblock.success",
    )
    .await;
    steps(b, 6).await;
    let ev = a.events_since(m);
    assert!(
        !state_ticks(&ev, HEART)
            .iter()
            .any(|(_, s)| *s == dormant || *s == awake),
        "vanilla: hasRequiredLogs needs BOTH axis neighbours (CreakingHeartBlock.java:93-108) — one log is not enough:\n{}",
        fmt_events(&ev)
    );

    // (c) + top log → DORMANT (day) within 5 ticks.
    let m_c = a.mark();
    cmd(
        b,
        &a,
        &format!(
            "setblock {} {} {} pale_oak_log[axis=y]",
            LOG_ABOVE[0], LOG_ABOVE[1], LOG_ABOVE[2]
        ),
        "commands.setblock.success",
    )
    .await;
    let ev = await_event(
        b,
        &a,
        m_c,
        8,
        "the UPROOTED → DORMANT transition (day — CREAKING_ACTIVE false)",
        |ev| state_ticks(ev, HEART).iter().any(|(_, s)| *s == dormant),
    )
    .await;
    let _ = ev;
    assert_eq!(
        block_at(&a, HEART),
        dormant,
        "vanilla: the settled state must be DORMANT by day (updateState — CreakingHeartBlock.java:90)"
    );

    // (d) Capture even a transition in the command tick.
    let m2 = a.mark();
    set_time(b, &a, 13000).await;
    let ev = await_event(
        b,
        &a,
        m2,
        40,
        "the DORMANT → AWAKE transition (night — the timeline window)",
        |ev| state_ticks(ev, HEART).iter().any(|(_, s)| *s == awake),
    )
    .await;
    let _ = ev;
    assert_eq!(
        block_at(&a, HEART),
        awake,
        "vanilla: the settled state must be AWAKE at night (updateCreakingState — CreakingHeartBlockEntity.java:154)"
    );

    // (e) day again → DORMANT within 40. Anchored to m_e — the stale DORMANT
    // row from (c) must not satisfy this await (T-10).
    let m_e = a.mark();
    set_time(b, &a, 1000).await;
    let ev = await_event(
        b,
        &a,
        m_e,
        40,
        "the AWAKE → DORMANT transition (day)",
        |ev| state_ticks(ev, HEART).iter().any(|(_, s)| *s == dormant),
    )
    .await;
    let _ = ev;
    assert_eq!(
        block_at(&a, HEART),
        dormant,
        "vanilla: day settles DORMANT (updateCreakingState — :150-158)"
    );

    // (f) wrong-axis top log → UPROOTED within 40 (BE path only). Anchored to
    // m_f — the stale UPROOTED row from the original setblock must not
    // satisfy this await.
    let m_f = a.mark();
    cmd(
        b,
        &a,
        &format!(
            "setblock {} {} {} pale_oak_log[axis=x]",
            LOG_ABOVE[0], LOG_ABOVE[1], LOG_ABOVE[2]
        ),
        "commands.setblock.success",
    )
    .await;
    let ev = await_event(
        b,
        &a,
        m_f,
        40,
        "the DORMANT → UPROOTED transition (axis mismatch — BE path)",
        |ev| state_ticks(ev, HEART).iter().any(|(_, s)| *s == uprooted),
    )
    .await;
    let _ = ev;
    assert_eq!(
        block_at(&a, HEART),
        uprooted,
        "vanilla: an axis-mismatched log fails hasRequiredLogs (CreakingHeartBlock.java:102) — the BE path uproots (:151-152)"
    );

    // (g) restore axis=y → DORMANT within 8 (block-tick recovery). Anchored
    // to m_g — the stale DORMANT rows from (c)/(e) must not satisfy it.
    let m_g = a.mark();
    cmd(
        b,
        &a,
        &format!(
            "setblock {} {} {} pale_oak_log[axis=y]",
            LOG_ABOVE[0], LOG_ABOVE[1], LOG_ABOVE[2]
        ),
        "commands.setblock.success",
    )
    .await;
    let ev = await_event(
        b,
        &a,
        m_g,
        10,
        "the UPROOTED → DORMANT recovery (block-tick path)",
        |ev| state_ticks(ev, HEART).iter().any(|(_, s)| *s == dormant),
    )
    .await;
    let _ = ev;
    assert_eq!(
        block_at(&a, HEART),
        dormant,
        "vanilla: the restored logs revive the heart via updateShape's scheduled recheck (CreakingHeartBlock.java:71-74,86-91)"
    );
    a.assert_healthy();
}

/// VANILLA: the heart→creaking natural spawn link — the BE ticker
/// (`CreakingHeartBlockEntity.serverTick` `:119-134`): creakingInfo == null
/// + STATE == AWAKE + `isSpawningMonsters()` + difficulty != PEACEFUL +
/// nearest player within **32** (`:122`) → `spawnProtector` (`:224-238`):
/// `SpawnUtil.trySpawnMob(CREAKING, SPAWNER, level, heartPos, 5, 16, 8,
/// ON_TOP_OF_COLLIDER_NO_LEAVES, true)` → `GameEvent.ENTITY_PLACE` +
/// EntityEvent **60** + `setTransient(heartPos)` (HOME_POS = the heart —
/// `Creaking.java:99-106`) + CREAKING_SPAWN (`makeSound` → 1.0/(0.8,1.2)
/// OPEN) + CREAKING_HEART_SPAWN `playSound(null, heartPos, ..., 1.0F, 1.0F)`
/// EXACT; `SpawnUtil.java:44` plays `playAmbientSound` → CREAKING_AMBIENT
/// (inactive branch — `Creaking.java:440-443` → 1.0/(0.8,1.2)).
/// PATH: day phase first (DORMANT heart → 45 ticks → ZERO creaking
/// AddEntity — the AWAKE gate negative), then `/time set 13000` → AWAKE →
/// spawn within the bounded window.
/// EXPECT: zero creaking AddEntity in the day phase; then ONE creaking
/// AddEntity (pos within the XZ-16/Y-8 envelope — spawn RNG, disclosed);
/// HOME_POS (index 19) = OptPos(Some(HEART)) within [addTick, addTick+3]
/// (pairing-row or follow-up row — the delivery form is NOT over-pinned,
/// the SA-05 lesson); EntityEvent 60; CREAKING_SPAWN ×1 + CREAKING_AMBIENT
/// ×1 (1.0/(0.8,1.2) OPEN each) + CREAKING_HEART_SPAWN ×1 (1.0/1.0 EXACT).
/// WHY: 32 = the player search radius (`:122`); the AWAKE gate is the
/// `:120` condition; the three sounds are the literal spawn emissions;
/// HOME_POS = heart pos is `setTransient(pos)` (`:235`).
/// DETECTS: a spawn that ignores the day/night gate, a missing HOME_POS
/// link, a missing/wrong spawn sound, an out-of-envelope spawn, a spawn
/// that fires without a nearby player.
/// LIMITS: the spawn POSITION is RNG (XZ 16 / Y 8, 5 attempts —
/// `SpawnUtil.java:29-31`) — bounded, disclosed; the 5-attempt loop could
/// in principle fail on obstructed terrain — the flat world's open grass
/// makes failure implausible (a failure would surface as the await timeout
/// and be root-caused, never pre-accepted); the isSpawningMonsters/difficulty
/// gates are the world defaults (doMobSpawning true, normal) — not walked.
async fn sc_creacking_heart_natural_spawn_link(b: &Backend) {
    let a = rig(b, OP_SPAWN, OBSERVER).await;
    // Day phase: the DORMANT heart must NOT spawn.
    set_time(b, &a, 1000).await;
    let m0 = a.mark();
    let settled = plant_heart(b, &a, m0).await;
    assert_eq!(
        settled,
        vanilla::state("creaking_heart", &[("creaking_heart_state", "dormant")]),
        "PRECONDITION: the day-planted heart is DORMANT"
    );
    let m = a.mark();
    steps(b, 45).await;
    let ev = a.events_since(m);
    let spawns: Vec<_> = ev
        .iter()
        .filter(|e| matches!(&e.pkt, crate::vanilla_likeness::harness::packets::Cb::AddEntity { kind, .. } if *kind == vanilla::entity_type("creaking")))
        .collect();
    assert!(
        spawns.is_empty(),
        "vanilla: a DORMANT heart never spawns (the AWAKE gate — CreakingHeartBlockEntity.java:120):\n{}",
        fmt_events(&ev)
    );
    // Night phase → AWAKE → spawn.
    set_time(b, &a, 13000).await;
    let (id, tick, pos) = await_protector(b, &a, m).await;
    // HOME_POS = the heart (setTransient — Creaking.java:99-106,235): the
    // row may ride the pairing bundle (at the AddEntity tick) or arrive as
    // a follow-up (SA-05 lesson — the delivery form is NOT over-pinned), so
    // settle 4 ticks and scan the [tick, tick+3] window for the value.
    steps(b, 4).await;
    let all = a.events_since(m);
    let home = all
        .iter()
        .filter(|e| e.tick >= tick && e.tick <= tick + 3)
        .find_map(|e| match &e.pkt {
            crate::vanilla_likeness::harness::packets::Cb::EntityData { id: i, values }
                if *i == id =>
            {
                values
                    .iter()
                    .find(|(idx, _)| *idx == IDX_CREAKING_HOME_POS)
                    .map(|(_, v)| v.clone())
            }
            _ => None,
        });
    assert!(
        matches!(home, Some(MetaValue::OptPos(Some(p))) if p == HEART),
        "vanilla: the protector's HOME_POS (index 19) must be the heart position (setTransient — Creaking.java:235), got {home:?}"
    );
    // EntityEvent 60 at the spawn broadcast.
    assert!(
        has_event(&all, id, 60),
        "vanilla: spawnProtector broadcasts EntityEvent 60 (CreakingHeartBlockEntity.java:234):\n{}",
        fmt_events(&all)
    );
    // The three spawn sounds. r3 FIX: CREAKING_SPAWN + CREAKING_AMBIENT are
    // makeSound emissions AT THE CREAKING'S POSITION with volume 1.0 →
    // broadcast range getRange(1.0) = 16.0 (`SoundEvent.java:40-42`) and the
    // delivery gate is `distSq < range²` STRICT (`PlayerList.broadcast`) —
    // the spawn POSITION is RNG within XZ-16/Y-8 of the heart, so delivery
    // is range-conditional on the OBSERVED AddEntity position (the draft's
    // unconditional assertion was RNG-broken — the stock run passed by luck).
    // CREAKING_HEART_SPAWN is played AT THE HEART (4.5 blocks from the
    // observer — always in range) → unconditional.
    let dist_sq = {
        let dx = pos[0] - OBSERVER[0];
        let dy = pos[1] - OBSERVER[1];
        let dz = pos[2] - OBSERVER[2];
        dx * dx + dy * dy + dz * dz
    };
    let spawns = sound_reports(&all, "entity.creaking.spawn");
    let ambients = sound_reports(&all, "entity.creaking.ambient");
    if dist_sq < 256.0 {
        assert_eq!(
            spawns.len(),
            1,
            "vanilla: the protector spawned within broadcast range 16 of the observer — CREAKING_SPAWN must arrive (makeSound — CreakingHeartBlockEntity.java:128), dist_sq {dist_sq}:\n{}",
            fmt_events(&all)
        );
        assert!(
            (spawns[0].1 - 1.0).abs() < 1e-6 && (0.8..=1.2).contains(&spawns[0].2),
            "vanilla: CREAKING_SPAWN volume 1.0 EXACT and voicePitch in (0.8, 1.2), got {:?}",
            spawns[0]
        );
        assert_eq!(
            ambients.len(),
            1,
            "vanilla: CREAKING_AMBIENT must arrive with the spawn (SpawnUtil.java:44 playAmbientSound, inactive branch Creaking.java:440-443), dist_sq {dist_sq}:\n{}",
            fmt_events(&all)
        );
        assert!(
            (ambients[0].1 - 1.0).abs() < 1e-6 && (0.8..=1.2).contains(&ambients[0].2),
            "vanilla: CREAKING_AMBIENT volume 1.0 EXACT and voicePitch in (0.8, 1.2), got {:?}",
            ambients[0]
        );
    } else {
        assert!(
            spawns.is_empty() && ambients.is_empty(),
            "vanilla: the protector spawned OUTSIDE the observer's broadcast range 16 (dist_sq {dist_sq} ≥ 256 — PlayerList.broadcast distSq < range²) — the makeSound emissions must NOT arrive:\n{}",
            fmt_events(&all)
        );
    }
    assert_one_sound_exact(
        &all,
        "block.creaking_heart.spawn",
        1.0,
        1.0,
        "CREAKING_HEART_SPAWN (level.playSound 1.0F/1.0F EXACT — CreakingHeartBlockEntity.java:129; played AT THE HEART — 4.5 blocks from the observer, always delivered)",
    );
    a.assert_healthy();
}

/// VANILLA: the protector invulnerability + resin spread + BYPASSES
/// contrast — `Creaking.hurtServer` (`Creaking.java:150-187`): homePos +
/// !BYPASSES → the directEntity must be a LivingEntity/Projectile or a
/// responsiblePlayer; then `invulnerabilityAnimationRemainingTicks = 8` +
/// EntityEvent **66** + ENTITY_ACTION + (protector: responsiblePlayer →
/// `creakingHurt()` `CreakingHeartBlockEntity.java:250-277` → emitter 100 +
/// 2-3 RESIN_CLUMP spreads while AWAKE + CREAKING_HEART_HURT every 10th
/// tick at volume `emitter/2/100 + 0.5`) + `playHurtSound` → CREAKING_SWAY
/// (`Creaking.java:445-448`) and **returns true WITHOUT damage** —
/// `/damage` replies success yet health never moves. BYPASSES leg:
/// `minecraft:out_of_world` IS in `bypasses_invulnerability.json` →
/// `super.hurtServer` applies the 1 damage (scaling
/// `when_caused_by_living_non_player` is FALSE for a player cause —
/// `DamageSource.java:107-108`) → the 1-health creaking dies →
/// `tickDeath` (bound, NOT tearing → super — `Creaking.java:290-301`) →
/// EntityEvent 60 + RemoveEntities at deathTime ≥ 20
/// (`LivingEntity.java:579-586`).
/// PATH: night-planted heart + logs → AWAKE → protector spawn →
/// `/damage <creaking> 1 minecraft:player_attack by @s` (directEntity =
/// player — `DamageCommand.java:33-34` + `DamageSource.java:49-51`) →
/// invulnerability assertions → 60-tick survival window → out_of_world leg.
/// EXPECT: phase A — success key; EntityEvent 66; CREAKING_SWAY ×1
/// (1.0/(0.8,1.2)); ZERO index-9 health rows; no removal in 60 ticks;
/// RESIN_PLACE ≥ 1 (2-3 clumps RNG — disclosed) with ≥ 1 resin_clump
/// BlockChanged within the BFS depth-2 envelope; CREAKING_HEART_HURT ≥ 1
/// with the FIRST volume 1.0 EXACT (emitter 100). Phase B — success key;
/// the creaking's RemoveEntities within [dmg+1, dmg+30]; EntityEvent 60;
/// NO new EntityEvent 66 in phase B.
/// WHY: 8 = INVULNERABILITY_ANIMATION_DURATION; the health-zero-rows
/// assertion is the literal "returns true without super.hurtServer"
/// contract; out_of_world is the only reachable BYPASSES type that is not
/// generic_kill (`bypasses_invulnerability.json`); 1 ≥ 1-health kill.
/// DETECTS: a bound creaking that takes damage, an invulnerability that
/// also kills the command, a missing 66/sway, a missing resin spread, a
/// bypass gate that never fires, a death without the 20-tick body.
/// EXPECT: 20 immediate trails toward the heart, then the first outward
/// and inward emitter pair. See assert_heart_trails for wire invariants.
/// LIMITS: the resin clump
/// COUNT (2-3) and positions are RNG (shuffled BFS directions —
/// `spreadResin` `:279-328`) — bounded ≥ 1 + envelope; the RESIN_PLACE
/// sound count is delivery-conditional per clump (range 16 from the clump —
/// `PlayerList.broadcast`); the heart-hurt sound POSITIONS interpolate
/// toward the creaking (`:94-100`) — name/volume only; r3: the player is
/// teleported beside the protector after spawn (the spawn is RNG within
/// XZ-16/Y-8 — the OBSERVER-only position could exceed the volume-1.0
/// broadcast range 16 for the creaking-positioned SWAY/heart-hurt
/// emissions — the stock run proved exactly that).
async fn sc_creacking_protector_invulnerability_resin_and_bypass(b: &Backend) {
    let a = rig(b, OP_PROT, OBSERVER).await;
    set_time(b, &a, 13000).await;
    let m0 = a.mark();
    plant_heart(b, &a, m0).await;
    let (id, _tick, pos) = await_protector(b, &a, m0).await;
    // r3 FIX: the protector's spawn position is RNG within XZ-16/Y-8 of the
    // heart — the OBSERVER can be up to ~21 blocks away, beyond the volume-1.0
    // broadcast range 16 (`SoundEvent.getRange` + `PlayerList.broadcast`
    // distSq < 256). The stock run proved it: the resin sounds (AT THE HEART,
    // 4.5 from the observer) arrived while the creaking-positioned SWAY and
    // the early heart-hurt emissions did NOT. Move the player next to the
    // creaking (2.5/2.5 diagonal — 3.54 blocks, outside its 0.9-wide bbox) so
    // every creaking-positioned emission is deterministically in range.
    let player_pos = [pos[0] + 2.5, 64.0, pos[2] + 2.5];
    tp_rot(b, &a, OP_PROT, player_pos, 0.0, 0.0).await;

    // Phase A: the protected hit — event 66, sway, NO damage, resin.
    let m = a.mark();
    ok(
        b,
        &a,
        &format!("damage @e[type=minecraft:creaking,limit=1] 1 minecraft:player_attack by @s"),
        "commands.damage.success",
    )
    .await;
    let ev = await_event(b, &a, 0, 20, "the invulnerability EntityEvent 66", |ev| {
        has_event(ev, id, 66)
    })
    .await;
    let _ = ev;
    // r3 FIX: await the FIRST CREAKING_HEART_HURT before snapshotting — the
    // emitter mechanism runs on the heart BE ticker (CreakingHeartBlockEntity
    // .serverTick :84-104 — emitter 100 → first emission the next tick,
    // volume 100/2/100 + 0.5 = 1.0 EXACT, position 20% from the creaking
    // toward the heart — in range with the player beside the creaking). The
    // draft snapshotted immediately after event 66 and missed both the sway
    // delivery window and the emitter cadence.
    let _hh = await_event(
        b,
        &a,
        m,
        20,
        "the first CREAKING_HEART_HURT (emitter 100)",
        |ev| !sound_reports(ev, "block.creaking_heart.hurt").is_empty(),
    )
    .await;
    let all = a.events_since(m);
    // The sway: the bound creaking's hurt sound — delivered (player 3.54 from
    // the creaking < range 16).
    assert_one_sound_volume_range(
        &all,
        "entity.creaking.sway",
        1.0,
        0.8,
        1.2,
        "the bound creaking's hurt sound is CREAKING_SWAY (getHurtSound bound branch — Creaking.java:445-448)",
    );
    let health_rows = meta_rows(&all, id, IDX_HEALTH);
    assert!(
        health_rows.is_empty(),
        "vanilla: the protected hurtServer returns true WITHOUT applying damage (Creaking.java:150-187 — super.hurtServer never runs) — zero health rows expected, got {health_rows:?}:\n{}",
        fmt_events(&all)
    );
    // The heart's hurt response: emitter 100 → CREAKING_HEART_HURT first
    // volume 1.0 EXACT.
    let heart_hurts = sound_reports(&all, "block.creaking_heart.hurt");
    assert!(
        !heart_hurts.is_empty(),
        "vanilla: the protector's heart answers with CREAKING_HEART_HURT (creakingHurt → emitter — CreakingHeartBlockEntity.java:250-277,84-104):\n{}",
        fmt_events(&all)
    );
    assert!(
        (heart_hurts[0].1 - 1.0).abs() < 1e-6,
        "vanilla: the FIRST heart-hurt volume is emitter/2/100 + 0.5 = 1.0 EXACT (emitter 100 — :98), got {}",
        heart_hurts[0].1
    );
    // The resin clumps: the mechanism is proven by the BLOCK rows (delivered
    // to a tracking client regardless of distance — BlockUpdate OR
    // SectionBlocks, one transmission per change). r3 FIX: the draft scanned
    // BlockUpdate ONLY — the stock run carried the clumps via SectionBlocks;
    // and the RESIN_PLACE sound (volume 1.0 → range 16, played AT THE CLUMP —
    // :266) is delivery-conditional per clump position: sounds == clumps
    // inside the broadcast range.
    let mut clump_positions: Vec<(u64, [i32; 3])> = Vec::new();
    let mut note = |tick: u64, p: &[i32; 3], state: i32| {
        let desc = vanilla::describe_state(state);
        if desc.starts_with("resin_clump")
            && (p[0] - HEART[0]).abs() <= 2
            && (p[1] - HEART[1]).abs() <= 2
            && (p[2] - HEART[2]).abs() <= 2
        {
            let entry = (tick, [p[0], p[1], p[2]]);
            if !clump_positions.contains(&entry) {
                clump_positions.push(entry);
            }
        }
    };
    for e in &all {
        match &e.pkt {
            crate::vanilla_likeness::harness::packets::Cb::BlockUpdate { pos: p, state } => {
                note(e.tick, p, *state)
            }
            crate::vanilla_likeness::harness::packets::Cb::SectionBlocks { updates } => {
                for (p, state) in updates {
                    note(e.tick, p, *state);
                }
            }
            _ => {}
        }
    }
    assert!(
        !clump_positions.is_empty(),
        "vanilla: at least one RESIN_CLUMP block must appear within the BFS depth-2 envelope (spreadResin — CreakingHeartBlockEntity.java:279-328):\n{}",
        fmt_events(&all)
    );
    let resin_places = sound_reports(&all, "block.resin.place");
    let in_range = clump_positions
        .iter()
        .filter(|(_, p)| {
            // The sound position = clump block position + 0.5
            // (Level.playSound BlockPos overload — Level.java:364-366); the
            // player stands at player_pos (no drift — flat ground).
            let dx = p[0] as f64 + 0.5 - player_pos[0];
            let dy = p[1] as f64 + 0.5 - player_pos[1];
            let dz = p[2] as f64 + 0.5 - player_pos[2];
            dx * dx + dy * dy + dz * dz < 256.0
        })
        .count();
    assert_eq!(
        resin_places.len(),
        in_range,
        "vanilla: RESIN_PLACE (1.0/1.0, AT THE CLUMP — :266) arrives exactly for the clumps inside broadcast range 16 (distSq < 256 — PlayerList.broadcast): {} clumps in range {clump_positions:?}, sounds {}:\n{}",
        in_range,
        resin_places.len(),
        fmt_events(&all)
    );
    // 60-tick survival window: no removal (the hit did NOT kill).
    steps(b, 60).await;
    let surv = a.events_since(m);
    assert!(
        !removed_ids(&surv).contains(&id),
        "vanilla: the protected creaking survives the hit (no damage applied):\n{}",
        fmt_events(&surv)
    );

    // Phase B: the BYPASSES leg — out_of_world kills the 1-health protector.
    // r4 FIX (the stock round-2 refutation): `by @s` credits the kill to the
    // player → the kill_a_mob advancement broadcasts a chat.task message
    // BEFORE `commands.damage.success` (stock dump: both messages arrive —
    // the draft's first-message assertion matched the advancement). The
    // parity claim is the SUCCESS REPLY'S DELIVERY (DamageCommand.java:
    // 36-41 — hurtServer true → sendSuccess), not its position relative to
    // the orthogonal advancement broadcast: scan the settled reply window
    // (reply() quiesces trailing packets) for the key. The advancement
    // message itself is incidental (its presence proves the kill credit but
    // is outside this slice's parity surface — noted, not asserted).
    let m2 = a.mark();
    let (texts_b, _evb) = reply(
        b,
        &a,
        &format!("damage @e[type=minecraft:creaking,limit=1] 1 minecraft:out_of_world by @s"),
    )
    .await;
    let success_b: Vec<&Text> = texts_b
        .iter()
        .filter(|t| key_of(t).as_deref() == Some("commands.damage.success"))
        .collect();
    assert!(
        !success_b.is_empty(),
        "vanilla: the bypassed /damage replies `commands.damage.success` (DamageCommand.java:36-41 — hurtServer returned true: the out_of_world leg of bypasses_invulnerability applied the killing blow); got:\n  {}",
        texts_b
            .iter()
            .map(|t| format!("  {}", t.plain()))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let gone = await_event(
        b,
        &a,
        0,
        35,
        "the bypassed creaking's removal (deathTime ≥ 20 — LivingEntity.java:579-586)",
        |ev| removed_ids(ev).contains(&id),
    )
    .await;
    let all2 = a.events_since(m2);
    assert!(
        has_event(&all2, id, 60),
        "vanilla: the dying creaking broadcasts EntityEvent 60 before removal (LivingEntity.java:581-583):\n{}",
        fmt_events(&gone)
    );
    let sixtysix_b = all2
        .iter()
        .filter(|e| matches!(&e.pkt, crate::vanilla_likeness::harness::packets::Cb::EntityEvent { id: i, event } if *i == id && *event == 66))
        .count();
    assert_eq!(
        sixtysix_b,
        0,
        "vanilla: the BYPASSES path runs super.hurtServer (Creaking.java:184-186) — NO invulnerability animation event 66 in phase B:\n{}",
        fmt_events(&all2)
    );
    assert_heart_trails(&all);
    a.assert_healthy();
}

/// VANILLA: world/level/block/entity/CreakingHeartBlockEntity.java:
/// 250-275 emits 20 inward. At emitter 100..51, serverTick:84-103 sends
/// one outward then one inward before the first hurt sound. emitParticles
/// :330-351 sets both flags, count 1, zero spread/speeds and duration
/// 10+nextInt(40). ServerLevel.java:1392-1393 selects DEFAULT (id 0).
/// EXPECT: the first 22 packets in order, with the heart endpoint in its
/// unit cell. The other endpoint is sampled in a moving mob's bounding box.
/// DETECTS: inverted colours or direction, wrong count, missing initial
/// burst, bad duration and corrupt option framing.
fn assert_heart_trails(ev: &[crate::vanilla_likeness::harness::Event]) {
    let mut n = 0;
    for e in ev {
        let packets::Cb::Particles {
            particle,
            long_distance,
            always,
            pos,
            dist,
            speed,
            count,
            randomization,
        } = &e.pkt
        else {
            continue;
        };
        if particle.name() != "trail" {
            continue;
        }
        let mut r = Rd::new(&particle.data);
        let (target, color, duration) = packets::read_trail(&mut r).expect("trail options");
        r.finish().expect("trail consumed exactly");
        let outward = n >= 20 && n % 2 == 0;
        assert_eq!(
            color,
            if outward { 16545810 } else { 6250335 },
            "trail {n} direction"
        );
        assert_eq!(
            (*long_distance, *always, *count, *randomization),
            (true, true, 1, 0),
            "trail {n} flags"
        );
        assert_eq!(
            (*dist, *speed),
            ([0.0; 3], [0.0; 3]),
            "trail {n} spread and speed"
        );
        assert!(
            (10..=49).contains(&duration),
            "trail {n} duration {duration}"
        );
        let heart_end = if outward { *pos } else { target };
        for (coord, cell) in heart_end.into_iter().zip(HEART) {
            assert!(
                (cell as f64..(cell + 1) as f64).contains(&coord),
                "trail {n} expected heart cell {HEART:?}, got {heart_end:?}"
            );
        }
        n += 1;
    }
    assert!(
        n >= 22 && n <= 120 && n % 2 == 0,
        "expected 20 initial trails and 1..=50 emitter pairs, got {n}"
    );
}

/// VANILLA: core/particles/TrailParticleOption.java:16 (Vec3, INT, VarInt).
/// EXPECT: a multi-byte duration ends precisely before the packet flags.
/// DETECTS: compressed coordinates, truncated options, fixed-width duration.
/// LIMITS: synthetic wire fixture, independent of the live heart scenario.
#[test]
fn trail_option_boundaries() {
    let mut w = Wr::default();
    w.varint(vanilla::particle("trail"))
        .f64(-1.25)
        .f64(65.5)
        .f64(8.75)
        .i32(6250335)
        .varint(128);
    let bytes = w.u8(1).finish();
    let mut r = Rd::new(&bytes);
    let p = packets::read_particle(&mut r).unwrap();
    let mut options = Rd::new(&p.data);
    assert_eq!(
        packets::read_trail(&mut options).unwrap(),
        ([-1.25, 65.5, 8.75], 6250335, 128)
    );
    options.finish().unwrap();
    assert!(r.bool().unwrap());
    r.finish().unwrap();
    for cut in 0..bytes.len() - 1 {
        assert!(
            packets::read_particle(&mut Rd::new(&bytes[..cut])).is_err(),
            "accepted truncated trail at {cut}"
        );
    }
}

/// VANILLA: the teardown ordering contrast — the damage-source branch vs
/// the null branch of `removeProtector`
/// (`CreakingHeartBlockEntity.java:362-379`). NON-null (player break /
/// explosion — `playerWillDestroy` `CreakingHeartBlock.java:172-181` /
/// `onExplosionHit` `:148-169` with TNT → DESTROY interaction —
/// `ServerLevel.java:1291-1292` + `Explosion.java:76-89`):
/// `creakingDeathEffects` (die + CREAKING_TWITCH 1.0/(0.8,1.2) —
/// `Creaking.java:334-338`) + `setTearingDown` (index 18 = true) +
/// `setHealth(0)` → `tickDeath` (bound + tearing — `Creaking.java:290-301`):
/// deathTime++ → **> 45** → `tearDown` (`:316-332`: BLOCK_CRUMBLE ×100 pale
/// oak + ×10 heart-AWAKE + CREAKING_DEATH + remove DISCARDED). NULL
/// (`/setblock air destroy` → `preRemoveSideEffects` `:357-360` ← `LevelChunk.java:
/// 327-336`; also the daytime/distance/stuck gates): **immediate**
/// `tearDown` — no twitch, no death-time, no health row.
/// PATH (phase A): protector + `/summon tnt {fuse:1}` at the heart →
/// explode → onExplosionHit → twitch branch. PATH (phase B): a fresh
/// protector + `/setblock <heart> air` → the null branch.
/// EXPECT: phase A — CREAKING_TWITCH ×1; index-18 true row; index-9 = 0.0
/// row; RemoveEntities NOT before [tear+40] and within [tear+40, tear+65]
/// (the 45-tick strict `>` + packet lag — bounded, disclosed);
/// BLOCK_CRUMBLE ≥ 1; CREAKING_DEATH ×1 (1.0/(0.8,1.2)). Phase B —
/// RemoveEntities within 5 ticks; BLOCK_CRUMBLE ≥ 1; CREAKING_DEATH ×1;
/// ZERO CREAKING_TWITCH; ZERO index-66 rows; ZERO index-9 rows (no
/// setHealth call on the null branch).
/// WHY: 45 = TWITCH_DEATH_DURATION with the strict `>` (`Creaking.java:
/// 294`); the two branches are the literal removeProtector null-check;
/// the health-0 row exists ONLY on the damage-source branch.
/// DETECTS: a swapped branch, a missing twitch, an instant teardown where
/// the twitch belongs, a missing BLOCK_CRUMBLE/death sound, a health row
/// on the null branch.
/// LIMITS: phase A's TNT may ALSO damage the creaking directly IF it
/// spawned within the 4-block blast (hurtEntities runs BEFORE
/// interactWithBlocks — `ServerExplosion.java:273-278` → a possible event
/// 66 before the twitch) — the row asserts nothing about 66 in phase A;
/// the exact removal tick carries the deathTime/packet lag → the
/// [tear+40, tear+65] window; the heart/logs destroyed by the TNT are
/// re-planted for phase B.
async fn sc_creacking_twitch_death_vs_instant_teardown(b: &Backend) {
    let a = rig(b, OP_TEAR, OBSERVER).await;
    set_time(b, &a, 13000).await;
    let m0 = a.mark();
    plant_heart(b, &a, m0).await;
    let (id1, _t1, p1) = await_protector(b, &a, m0).await;

    // Phase A: the damage-source branch (TNT — 2 blocks east of the heart,
    // open air; blast radius 4 reaches it; `tnt_explodes` defaults true).
    // r3 FIXES: (1) the twitch/death makeSound emissions are AT THE
    // CREAKING'S POSITION (volume 1.0 → broadcast range 16 — `PlayerList
    // .broadcast` distSq < 256) and the spawn is RNG within XZ-16/Y-8 of the
    // heart → the assertions are range-conditional on the OBSERVED position;
    // (2) the BLOCK_CRUMBLE particles (32-block gate — `ServerLevel
    // .sendParticles`) are counted in a FRESH snapshot after the removal await
    // (tearDown fires AT removal — the draft's pre-removal snapshot could
    // never contain them — the stock refutation); (3) the removal window
    // anchors to the twitch tick when delivered, else to the tearing-down
    // row (same explosion tick).
    let m = a.mark();
    summon(b, &a, "tnt", [12.5, 64.0, 8.5], "{fuse:1}").await;
    let twitch = await_event(
        b,
        &a,
        0,
        20,
        "the twitch death (sound or tearing row — same explosion tick)",
        |ev| {
            !sound_reports(ev, "entity.creaking.twitch").is_empty()
                || meta_rows(ev, id1, IDX_CREAKING_IS_TEARING_DOWN)
                    .iter()
                    .any(|(_, v)| matches!(v, MetaValue::Bool(true)))
        },
    )
    .await;
    let all = a.events_since(m);
    let _ = twitch;
    let dist_sq_a = {
        let dx = p1[0] - OBSERVER[0];
        let dy = p1[1] - OBSERVER[1];
        let dz = p1[2] - OBSERVER[2];
        dx * dx + dy * dy + dz * dz
    };
    let twitches = sound_reports(&all, "entity.creaking.twitch");
    if dist_sq_a < 256.0 {
        assert_eq!(
            twitches.len(),
            1,
            "vanilla: the protector died within broadcast range 16 — CREAKING_TWITCH must arrive (makeSound — Creaking.java:337), dist_sq {dist_sq_a}:\n{}",
            fmt_events(&all)
        );
        assert!(
            (twitches[0].1 - 1.0).abs() < 1e-6 && (0.8..=1.2).contains(&twitches[0].2),
            "vanilla: CREAKING_TWITCH is makeSound → 1.0 volume + voice pitch OPEN (0.8, 1.2), got ({}, {})",
            twitches[0].1,
            twitches[0].2
        );
    } else {
        assert!(
            twitches.is_empty(),
            "vanilla: the protector died OUTSIDE broadcast range 16 (dist_sq {dist_sq_a} ≥ 256) — CREAKING_TWITCH must NOT arrive:\n{}",
            fmt_events(&all)
        );
    }
    // The tearing-down flag + the health-0 row.
    let tearing = meta_rows(&all, id1, IDX_CREAKING_IS_TEARING_DOWN);
    assert!(
        tearing
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Bool(true))),
        "vanilla: setTearingDown must sync index 18 = true (removeProtector non-null branch — CreakingHeartBlockEntity.java:372):\n{}",
        fmt_events(&all)
    );
    let health0 = meta_rows(&all, id1, IDX_HEALTH);
    assert!(
        health0
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Float(f) if (*f - 0.0).abs() < 1e-6)),
        "vanilla: setHealth(0) must sync a 0.0 health row (removeProtector — :373):\n{}",
        fmt_events(&all)
    );
    // The 45-tick twitch window then the teardown.
    let gone = await_event(
        b,
        &a,
        0,
        70,
        "the post-twitch removal (deathTime > 45 — Creaking.java:294)",
        |ev| removed_ids(ev).contains(&id1),
    )
    .await;
    let rem = gone
        .iter()
        .find_map(|e| match &e.pkt {
            crate::vanilla_likeness::harness::packets::Cb::RemoveEntities { ids }
                if ids.contains(&id1) =>
            {
                Some(e.tick)
            }
            _ => None,
        })
        .expect("the await gate proves the removal");
    let anchor_tick = if !twitches.is_empty() {
        twitches[0].0
    } else {
        // Out-of-range leg: anchor to the tearing-down row (the same explosion
        // tick as the twitch — removeProtector runs both together).
        tearing[0].0
    };
    assert!(
        rem >= anchor_tick + 40 && rem <= anchor_tick + 65,
        "vanilla: the twitch death runs deathTime > 45 then tearDown (Creaking.java:292-296) — anchor @{anchor_tick}, removal @{rem} must sit in [anchor+40, anchor+65]"
    );
    // The teardown particles: a FRESH snapshot (tearDown fires AT removal).
    let post = a.events_since(m);
    let crumbles = count_particles(&post, "block_crumble");
    assert!(
        crumbles >= 1,
        "vanilla: tearDown emits BLOCK_CRUMBLE particles (Creaking.java:326-327 — the 32-block gate always admits a protector ≤ 21 blocks from the observer)"
    );
    let deaths = sound_reports(&post, "entity.creaking.death");
    if dist_sq_a < 256.0 {
        assert_eq!(
            deaths.len(),
            1,
            "vanilla: CREAKING_DEATH must arrive within broadcast range 16 (tearDown — Creaking.java:330), dist_sq {dist_sq_a}:\n{}",
            fmt_events(&post)
        );
        assert!(
            (deaths[0].1 - 1.0).abs() < 1e-6 && (0.8..=1.2).contains(&deaths[0].2),
            "vanilla: CREAKING_DEATH is makeSound → 1.0 volume + voice pitch OPEN, got ({}, {})",
            deaths[0].1,
            deaths[0].2
        );
    } else {
        assert!(
            deaths.is_empty(),
            "vanilla: the protector died OUTSIDE broadcast range 16 (dist_sq {dist_sq_a}) — CREAKING_DEATH must NOT arrive:\n{}",
            fmt_events(&post)
        );
    }

    // Phase B: the null branch (setblock air → preRemoveSideEffects).
    // Re-plant the heart column (the TNT destroyed it) + spawn #2 — the
    // search windows are anchored AFTER phase A so no stale row matches.
    let m_re = a.mark();
    plant_heart(b, &a, m_re).await;
    let (id2, _t2, p2) = await_protector(b, &a, m_re).await;
    let m2 = a.mark();
    // r4 FIX (the stock round-2 refutation): the DEFAULT /setblock places
    // with flags `2 | 256` (SetBlockCommand.java:65 — non-strict), and bit
    // 256 SUPPRESSES side effects (LevelChunk.java:327 `sideEffects =
    // (flags & 256) == 0`) → `preRemoveSideEffects` never runs → the heart
    // is never torn down. The `destroy` MODE routes through
    // `LevelWriter.destroyBlock(pos, true)` (SetBlockCommand.java:56-57 →
    // LevelWriter.java:23-28 → Level.java:268-283) which sets the block with
    // flags **3** → side effects ON → `preRemoveSideEffects` →
    // `removeProtector(null)` → `tearDown` (CreakingHeartBlockEntity.java:
    // 357-359,362-379 — the null branch: immediate removal, no twitch, no
    // health row). The heart item drops (dropResources=true) — harmless
    // noise for the negatives below.
    cmd(
        b,
        &a,
        &format!(
            "setblock {} {} {} air destroy",
            HEART[0], HEART[1], HEART[2]
        ),
        "commands.setblock.success",
    )
    .await;
    let gone2 = await_event(
        b,
        &a,
        0,
        10,
        "the INSTANT teardown (null branch — immediate tearDown)",
        |ev| removed_ids(ev).contains(&id2),
    )
    .await;
    let all2 = a.events_since(m2);
    let _rem2 = gone2
        .iter()
        .find_map(|e| match &e.pkt {
            crate::vanilla_likeness::harness::packets::Cb::RemoveEntities { ids }
                if ids.contains(&id2) =>
            {
                Some(e.tick)
            }
            _ => None,
        })
        .expect("the await gate proves the removal");
    // r3 FIX: the draft's `rem2 <= m2 as u64 + 6` compared a TICK against an
    // event INDEX (the mark) — meaningless. The immediacy contract is proven
    // by the await gate itself: the 10-tick window starts when the setblock
    // command returns, and the null branch tears down within 0-2 server ticks
    // (removeProtector(null) → tearDown — CreakingHeartBlockEntity.java:368-369).
    let twitches2 = sound_reports(&all2, "entity.creaking.twitch");
    assert!(
        twitches2.is_empty(),
        "vanilla: the null branch has NO death effects — no CREAKING_TWITCH (removeProtector null path — :368-369):\n{}",
        fmt_events(&all2)
    );
    let sixtysix2 = all2
        .iter()
        .filter(|e| matches!(&e.pkt, crate::vanilla_likeness::harness::packets::Cb::EntityEvent { id: i, event } if *i == id2 && *event == 66))
        .count();
    assert_eq!(
        sixtysix2,
        0,
        "vanilla: no invulnerability event on the null-branch teardown:\n{}",
        fmt_events(&all2)
    );
    let health2 = meta_rows(&all2, id2, IDX_HEALTH);
    assert!(
        health2.is_empty(),
        "vanilla: the null branch never calls setHealth — no health row (contrast phase A):\n{}",
        fmt_events(&all2)
    );
    let crumbles2 = count_particles(&all2, "block_crumble");
    assert!(
        crumbles2 >= 1,
        "vanilla: tearDown still emits BLOCK_CRUMBLE on the null branch (Creaking.java:326-327)"
    );
    // The death sound: range-conditional on the OBSERVED protector position
    // (same broadcast semantics as phase A — PlayerList.broadcast distSq < 256).
    let dist_sq_b = {
        let dx = p2[0] - OBSERVER[0];
        let dy = p2[1] - OBSERVER[1];
        let dz = p2[2] - OBSERVER[2];
        dx * dx + dy * dy + dz * dz
    };
    let deaths2 = sound_reports(&all2, "entity.creaking.death");
    if dist_sq_b < 256.0 {
        assert_eq!(
            deaths2.len(),
            1,
            "vanilla: CREAKING_DEATH must arrive within broadcast range 16 (tearDown — Creaking.java:330), dist_sq {dist_sq_b}:\n{}",
            fmt_events(&all2)
        );
        assert!(
            (deaths2[0].1 - 1.0).abs() < 1e-6 && (0.8..=1.2).contains(&deaths2[0].2),
            "vanilla: CREAKING_DEATH is makeSound → 1.0 volume + voice pitch OPEN, got ({}, {})",
            deaths2[0].1,
            deaths2[0].2
        );
    } else {
        assert!(
            deaths2.is_empty(),
            "vanilla: the protector died OUTSIDE broadcast range 16 (dist_sq {dist_sq_b}) — CREAKING_DEATH must NOT arrive:\n{}",
            fmt_events(&all2)
        );
    }
    a.assert_healthy();
}

/// Put the actual heart-bound protector in an unobstructed lane. Its random
/// spawn can put the log column between it and the observer. The idle brain
/// can also stroll before the first PlayerSensor scan (CreakingAi.java:42-47,
/// Sensor.java:30-42). Hold walk speed at zero only for acquisition, then
/// restore the species default BEFORE either movement observation. See
/// AttributeCommand.java:149-169, AttributeMap.java:143-152, MoveControl.java:105,
/// TeleportCommand.java:43-45,85-106. The freeze itself must be observed on
/// the wire. The speed setup cannot satisfy either metadata condition.
async fn freeze_for_gaze(
    b: &Backend,
    a: &crate::vanilla_likeness::harness::Client,
    name: &str,
    id: i32,
) -> usize {
    b.quiet().await;
    cmd(
        b,
        a,
        "attribute @e[type=minecraft:creaking,limit=1] minecraft:movement_speed base set 0",
        "commands.attribute.base_value.set.success",
    )
    .await;
    cmd(
        b,
        a,
        "tp @e[type=minecraft:creaking,limit=1] 2.5 64 12.5",
        "commands.teleport.success.location.single",
    )
    .await;
    // Mark before tp_rot, which itself advances one world tick.
    let m = a.mark();
    tp_rot(b, a, name, OBSERVER, 90.0, 0.0).await;
    await_event(
        b,
        a,
        m,
        30,
        "activation and freeze in the clear lane",
        |ev| {
            meta_rows(ev, id, IDX_CREAKING_IS_ACTIVE)
                .iter()
                .any(|(_, v)| matches!(v, MetaValue::Bool(true)))
                && meta_rows(ev, id, IDX_CREAKING_CAN_MOVE)
                    .iter()
                    .any(|(_, v)| matches!(v, MetaValue::Bool(false)))
        },
    )
    .await;
    b.quiet().await;
    cmd(
        b,
        a,
        "attribute @e[type=minecraft:creaking,limit=1] minecraft:movement_speed base reset",
        "commands.attribute.base_value.reset.success",
    )
    .await;
    m
}

/// VANILLA: the activation/freeze/unfreeze/deactivate cycle —
/// `checkCanMove` (`Creaking.java:472-510`): NEAREST_PLAYERS (PlayerSensor
/// range = follow_distance 32 — `PlayerSensor.java:28-31`) empty →
/// deactivate + canMove; per player `canAttack && !isAlliedTo` → potential
/// target; `isLookingAtMe(player, 0.5, false, true, [66.3, 64.5, 65.15])`
/// (cone dot > 0.5, VISUAL LOS — `LivingEntity.java:1867-1886`) → active:
/// FREEZE; inactive + `distanceToSqr < 144.0` → `activate` (`:512-517`:
/// ATTACK_TARGET + ENTITY_ACTION + CREAKING_ACTIVATE + IS_ACTIVE) + freeze
/// that tick. `aiStep` (`:221-249`): the canMove transition → ENTITY_ACTION
/// + CREAKING_FREEZE (+stopInPlace) / CREAKING_UNFREEZE (makeSound →
/// 1.0/(0.8,1.2) OPEN). A frozen creaking is `isPushable() == false`
/// (`:194-197`) and its controls are gated (`:539-625`) → no nonzero movement deltas.
/// PATH: protector spawn → tp 8 blocks out facing it (yaw 90, pitch 0 —
/// gaze heights 64.5-66.3 vs player eye 65.62 → dot ≈ 0.99 > 0.5) →
/// activate+freeze → 40-tick frozen window → look away → unfreeze →
/// tp 40 blocks out → deactivate.
/// EXPECT: index 17 = true row + CREAKING_ACTIVATE ×1 + index 16 = false
/// row + CREAKING_FREEZE ×1 (activation tick); frozen window: no index-16
/// true row, ZERO nonzero MoveEntity deltas, no CREAKING_UNFREEZE;
/// look-away: index 16 = true + CREAKING_UNFREEZE ×1; leave: index 17 =
/// false row (awaited, scan-rate bounded window 50) + CREAKING_DEACTIVATE
/// ×0 — r4: the sound is UNDELIVERABLE at the 48-block leave distance
/// (makeSound range 16 — `SoundEvent.java:40-42`), so its absence IS the
/// delivery-gate parity assertion (the ACTIVATE sound's presence at 8 blocks
/// straddles the gate). A TRANSIENT index-16=false row MAY precede the
/// deactivate (stale scan-gated sensor memory + the unchanged gaze —
/// `Sensor.java:8,35,39-40` DEFAULT_SCAN_RATE 20, phase nextInt(20)) —
/// scan-phase dependent, NOT asserted either way.
/// All delivered sounds 1.0/(0.8,1.2) OPEN.
/// WHY: 144 = ACTIVATION_RANGE_SQ (`:70,496`); 0.5 = the cone size
/// (`:491`); the frozen-window rows are the literal control gates; the
/// deactivate fires only when the sensor list empties (follow range 32 —
/// and `canAttack` never fails for a living non-spectator player in range:
/// `canBeSeenByAnyone` = !isSpectator && isAlive, `LivingEntity.java:997-
/// 999` — no LOS check).
/// DETECTS: an activation that ignores the look gate, a freeze that leaks
/// movement, a missing unfreeze, a deactivate that fires while a player
/// is in range, a deactivate sound delivered outside range 16, wrong sound
/// identities.
/// LIMITS: the spawn is random, then the fixture controls both positions.
/// Between unfreeze and the leave-tp the
/// ACTIVE creaking may take a few steps toward the player (FIGHT — no
/// melee at 8 blocks within the 1-2 tick gap); the tp emits no vibration
/// (grep-verified — player teleports do not fire GameEvent.TELEPORT).
async fn sc_creacking_activation_freeze_unfreeze_cycle(b: &Backend) {
    let a = rig(b, OP_LOOK, OBSERVER).await;
    set_time(b, &a, 13000).await;
    let m0 = a.mark();
    plant_heart(b, &a, m0).await;
    let (id, _, _) = await_protector(b, &a, m0).await;
    let view = OBSERVER;
    let m = freeze_for_gaze(b, &a, OP_LOOK, id).await;
    let all = a.events_since(m);
    assert_one_sound_volume_range(
        &all,
        "entity.creaking.activate",
        1.0,
        0.8,
        1.2,
        "CREAKING_ACTIVATE (activate — Creaking.java:515)",
    );
    assert!(
        meta_rows(&all, id, IDX_CREAKING_CAN_MOVE)
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Bool(false))),
        "vanilla: the activation tick freezes (checkCanMove returns false — Creaking.java:496-499) — index 16 = false must sync:\n{}",
        fmt_events(&all)
    );
    assert_one_sound_volume_range(
        &all,
        "entity.creaking.freeze",
        1.0,
        0.8,
        1.2,
        "CREAKING_FREEZE (the aiStep canMove transition — Creaking.java:235-242)",
    );
    // The frozen window: no movement, no unfreeze.
    let m2 = a.mark();
    steps(b, 40).await;
    let frozen = a.events_since(m2);
    assert!(
        !meta_rows(&frozen, id, IDX_CREAKING_CAN_MOVE)
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Bool(true))),
        "vanilla: a frozen creaking's CAN_MOVE stays false while looked at (Creaking.java:491-494):\n{}",
        fmt_events(&frozen)
    );
    // r3 FIX: the draft asserted ZERO delta-carrying rows — the stock run
    // refuted it: a frozen creaking DOES emit MoveEntity rows with delta
    // Some([0, 0, 0]) (periodic zero-delta position-sync broadcasts — the
    // same shape a freshly summoned warden emits, W-2 stock dump). The true
    // freeze contract is POSITION INVARIANCE: every delta must be zero.
    let deltas = move_rows(&frozen, id);
    let nonzero: Vec<_> = deltas
        .iter()
        .filter(|(_, d, _)| !matches!(d, None | Some([0, 0, 0])))
        .collect();
    assert!(
        nonzero.is_empty(),
        "vanilla: a frozen creaking emits NO non-zero-delta movement rows (position invariance — the controls are gated, Creaking.java:539-625; isPushable false — :194-197; zero-delta rows are position-sync broadcasts), got {nonzero:?}:\n{}",
        fmt_events(&frozen)
    );
    let unfreezes = sound_reports(&frozen, "entity.creaking.unfreeze");
    assert!(
        unfreezes.is_empty(),
        "vanilla: no unfreeze while looked at:\n{}",
        fmt_events(&frozen)
    );
    // Look away → unfreeze.
    let m3 = a.mark();
    tp_rot(b, &a, OP_LOOK, view, 270.0, 0.0).await;
    let ev = await_event(
        b,
        &a,
        m3,
        15,
        "the unfreeze (CAN_MOVE index 16 = true)",
        |ev| {
            meta_rows(ev, id, IDX_CREAKING_CAN_MOVE)
                .iter()
                .any(|(_, v)| matches!(v, MetaValue::Bool(true)))
        },
    )
    .await;
    let all3 = a.events_since(m3);
    let _ = ev;
    assert_one_sound_volume_range(
        &all3,
        "entity.creaking.unfreeze",
        1.0,
        0.8,
        1.2,
        "CREAKING_UNFREEZE (the aiStep transition — Creaking.java:237-238)",
    );
    // Leave (40 blocks > follow range 32) → deactivate. The await is anchored
    // to m4 (r3: the stale-row class — a spawn-bundle 17=false row, if any,
    // must not satisfy it).
    let m4 = a.mark();
    tp_rot(b, &a, OP_LOOK, [view[0] + 40.0, 64.0, view[2]], 90.0, 0.0).await;
    let ev = await_event(
        b,
        &a,
        m4,
        50,
        "the deactivate (IS_ACTIVE index 17 = false)",
        |ev| {
            meta_rows(ev, id, IDX_CREAKING_IS_ACTIVE)
                .iter()
                .any(|(_, v)| matches!(v, MetaValue::Bool(false)))
        },
    )
    .await;
    let all4 = a.events_since(m4);
    let _ = ev;
    // r4 FIX (the stock round-2 refutation — the row await PASSED; the sound
    // assertion below it failed): deactivation happens ONLY when the player
    // leaves the NEAREST_PLAYERS sensor range (PlayerSensor range = the
    // follow distance — PlayerSensor.java:16-20 + the Creaking FOLLOW_RANGE
    // attribute 32 — Creaking.java:132): `checkCanMove` deactivates on
    // `players.isEmpty()` (Creaking.java:476-480), and the `canAttack` path
    // can never be false for a living non-spectator player still in range
    // (`canBeSeenByAnyone` = !isSpectator && isAlive — LivingEntity.java:
    // 997-999 — NO line-of-sight check). The state flip is therefore
    // observable as the IS_ACTIVE row, while CREAKING_DEACTIVATE —
    // `makeSound` volume 1.0 → broadcast range 16 (`SoundEvent.java:40-42` +
    // `PlayerList.broadcast` distSq < range²) — is UNDELIVERABLE at the
    // fixture's 48-block leave distance. The sound's absence here is itself
    // the delivery-gate parity assertion (the ACTIVATE sound's presence was
    // asserted at 8 blocks above — the delivery pair straddles the gate).
    let active_rows = meta_rows(&all4, id, IDX_CREAKING_IS_ACTIVE);
    assert!(
        active_rows
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Bool(false))),
        "vanilla: the deactivate row (index 17 = false — setIsActive(false), Creaking.java:527) must be in the window (the await gate proves it):\n{}",
        fmt_events(&all4)
    );
    // NOTE (r4, the stock round-2 dump): a TRANSIENT CAN_MOVE=false row MAY
    // appear in this window and must NOT be asserted against — the sensor
    // memories are SCAN-RATE gated (DEFAULT_SCAN_RATE 20, initial phase
    // nextInt(20) — Sensor.java:8,35,39-40), so right after the tp the
    // stale NEAREST_PLAYERS list (the observer at the old 8-block spot) +
    // the unchanged yaw-90 gaze (the player still looks at the creaking —
    // `isLookingAtMe` — LivingEntity.java:1867-1886) make `checkCanMove`
    // return false for up to one scan interval before the refreshed (empty)
    // list deactivates (stock: freeze row t128 → deactivate+unfreeze row
    // [(16,true),(17,false)] t146). The freeze/unfreeze makeSound emissions
    // are range-16 too — at 48 blocks NEITHER is deliverable, so the window
    // carries ZERO sound packets either way (the stock round-2 dump).
    let deact_sounds = sound_reports(&all4, "entity.creaking.deactivate");
    assert!(
        deact_sounds.is_empty(),
        "vanilla: CREAKING_DEACTIVATE is playSound at range 16 (SoundEvent.java:40-42) — the player 48 blocks out (PlayerPosition is fixed by the fixture tp) is outside the broadcast gate and must NOT receive it:\n{}",
        fmt_events(&all4)
    );
    a.assert_healthy();
}

/// VANILLA: CreakingHeartBlockEntity.java:106-107,136-143,362-379.
/// Daylight without persistence, distance > 34 or a stuck player invokes
/// removeProtector(null) → tearDown (Creaking.java:316-332), with no twitch.
/// Creaking.java:369-393 increments only for eyes inside the bounding box
/// and clears on a miss. Five consecutive positive samples are required.
/// PATH: night spawn → day removal → night respawn → activate and freeze
/// from eight blocks east → teleport inside looking down at the lower
/// gaze point. Entity.java:2123-2131 gives y = −sin(89°). The y + 0.5
/// point lies below the player's eye, so dot > 0.5 (Creaking.java:491,
/// LivingEntity.java:1867-1886). A 0.9 × 2.7 box (EntityTypes.java:198)
/// contains the standing eye at y + 1.62. No melee while frozen
/// (CreakingAi.java:51), no push (Creaking.java:194-203).
/// EXPECT: daylight removal within one heart evaluation. After entry,
/// no early removal, then removal within five evaluations. Both deliver
/// the death sound and crumble particles without twitch, event 66 or
/// health update. No unfreeze or movement while stuck.
/// WHY: the sampled counter is reset to 20..24, then ticker-- < 0
/// tests the old value through 0 and −1, giving 22..26 ticks per interval.
/// With unknown phase, four full intervals after sample one require at
/// least 88 ticks. The fifth sample arrives no later than 5 × 26 = 130.
/// DETECTS: failed daylight or stuck teardown, immediate removal on
/// overlap, push-out, movement or damage on the null-source path.
/// LIMITS: no direct BE counter visibility. The timing band does not
/// distinguish every off-by-one counter mutation. Distance > 34 untested.
async fn sc_creacking_daytime_teardown_and_stuck_gate(b: &Backend) {
    let a = rig(b, OP_DAY, OBSERVER).await;
    set_time(b, &a, 13000).await;
    let m0 = a.mark();
    plant_heart(b, &a, m0).await;
    let (id1, _t1, p1) = await_protector(b, &a, m0).await;
    // r3 FIX: move the player beside the protector BEFORE the daytime
    // teardown — the CREAKING_DEATH makeSound emission is AT THE CREAKING'S
    // POSITION (volume 1.0 → broadcast range 16) and the spawn is RNG within
    // XZ-16/Y-8 of the heart (the OBSERVER-only position could exceed it —
    // the stock C-3 run proved exactly this class of miss). 2.5/2.5 diagonal
    // = 3.54 blocks — outside the 0.9-wide bbox, no stuck-gate interference.
    tp_rot(b, &a, OP_DAY, [p1[0] + 2.5, 64.0, p1[2] + 2.5], 0.0, 0.0).await;

    // Phase A: daytime → immediate environmental teardown.
    let m = a.mark();
    set_time(b, &a, 1000).await;
    let _gone = await_event(
        b,
        &a,
        m,
        26,
        "the daytime teardown (CREAKING_ACTIVE false — CreakingHeartBlockEntity.java:140-141)",
        |ev| removed_ids(ev).contains(&id1),
    )
    .await;
    let all = a.events_since(m);
    assert_one_sound_volume_range(
        &all,
        "entity.creaking.death",
        1.0,
        0.8,
        1.2,
        "CREAKING_DEATH (tearDown — Creaking.java:330)",
    );
    let crumbles = count_particles(&all, "block_crumble");
    assert!(
        crumbles >= 1,
        "vanilla: tearDown emits BLOCK_CRUMBLE (Creaking.java:326-327)"
    );
    let twitches = sound_reports(&all, "entity.creaking.twitch");
    assert!(
        twitches.is_empty(),
        "vanilla: the null branch has NO twitch (removeProtector(null) — CreakingHeartBlockEntity.java:368-369):\n{}",
        fmt_events(&all)
    );
    let sixtysix = all
        .iter()
        .filter(|e| matches!(&e.pkt, crate::vanilla_likeness::harness::packets::Cb::EntityEvent { id: i, event } if *i == id1 && *event == 66))
        .count();
    assert_eq!(
        sixtysix,
        0,
        "vanilla: no invulnerability event on the environmental teardown:\n{}",
        fmt_events(&all)
    );
    let health = meta_rows(&all, id1, IDX_HEALTH);
    assert!(
        health.is_empty(),
        "vanilla: the null branch never calls setHealth — no health row:\n{}",
        fmt_events(&all)
    );

    // Phase B. Capture the spawn before the time command in case it
    // occurs in that tick.
    tp_rot(b, &a, OP_DAY, OBSERVER, 0.0, 0.0).await;
    let m_b = a.mark();
    set_time(b, &a, 13000).await;
    let (id2, _, _) = await_protector(b, &a, m_b).await;
    freeze_for_gaze(b, &a, OP_DAY, id2).await;

    let m2 = a.mark();
    tp_rot(b, &a, OP_DAY, [2.5, 64.0, 12.5], 90.0, 89.0).await;
    // tp_rot already advanced one world tick. Four more full intervals
    // cannot have elapsed by step 87, even if sample one was immediate.
    steps(b, 86).await;
    let early = a.events_since(m2);
    assert!(
        !removed_ids(&early).contains(&id2),
        "vanilla: five stuck samples require at least four full intervals:\n{}",
        fmt_events(&early)
    );
    let all2 = await_event(
        b,
        &a,
        m2,
        43,
        "the stuck-counter teardown (> 4 BE-ticker calls — Creaking.java:390-391)",
        |ev| removed_ids(ev).contains(&id2),
    )
    .await;
    assert!(
        !meta_rows(&all2, id2, IDX_CREAKING_CAN_MOVE)
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Bool(true)))
            && meta_rows(&all2, id2, IDX_HEALTH).is_empty(),
        "vanilla: no unfreeze or health change before stuck removal:\n{}",
        fmt_events(&all2)
    );
    assert_one_sound_volume_range(
        &all2,
        "entity.creaking.death",
        1.0,
        0.8,
        1.2,
        "stuck teardown",
    );
    let crumble_counts: Vec<i32> = all2
        .iter()
        .filter_map(|e| match &e.pkt {
            crate::vanilla_likeness::harness::packets::Cb::Particles {
                particle, count, ..
            } if particle.name() == "block_crumble" => Some(*count),
            _ => None,
        })
        .collect();
    assert_eq!(
        crumble_counts,
        [100, 10],
        "vanilla: wood, then awake heart crumble bursts (Creaking.java:326-327)"
    );
    let twitches2 = sound_reports(&all2, "entity.creaking.twitch");
    assert!(
        twitches2.is_empty(),
        "vanilla: the stuck teardown is the null branch — no twitch:\n{}",
        fmt_events(&all2)
    );
    let sixtysix2 = all2
        .iter()
        .filter(|e| matches!(&e.pkt, crate::vanilla_likeness::harness::packets::Cb::EntityEvent { id: i, event } if *i == id2 && *event == 66))
        .count();
    assert_eq!(
        sixtysix2,
        0,
        "vanilla: no invulnerability event on the stuck teardown:\n{}",
        fmt_events(&all2)
    );
    // r3 FIX: position invariance (zero-delta position-sync rows are the
    // vanilla delivery form — the draft's zero-rows expectation was refuted
    // by the stock run).
    let deltas2 = move_rows(&all2, id2);
    let nonzero2: Vec<_> = deltas2
        .iter()
        .filter(|(_, d, _)| !matches!(d, None | Some([0, 0, 0])))
        .collect();
    assert!(
        nonzero2.is_empty(),
        "vanilla: the looked-at (frozen, pushable=false) creaking emits no NON-ZERO delta rows while the player is stuck inside (position invariance — Creaking.java:194-197,539-625), got {nonzero2:?}:\n{}",
        fmt_events(&all2)
    );
    a.assert_healthy();
}

dual! {
    creaking_heart_state_machine / stock_creacking_heart_state_machine => sc_creacking_heart_state_machine();
    creaking_heart_natural_spawn_link / stock_creacking_heart_natural_spawn_link => sc_creacking_heart_natural_spawn_link();
    creaking_protector_invulnerability_resin_and_bypass / stock_creacking_protector_invulnerability_resin_and_bypass => sc_creacking_protector_invulnerability_resin_and_bypass();
    creaking_twitch_death_vs_instant_teardown / stock_creacking_twitch_death_vs_instant_teardown => sc_creacking_twitch_death_vs_instant_teardown();
    creaking_activation_freeze_unfreeze_cycle / stock_creacking_activation_freeze_unfreeze_cycle => sc_creacking_activation_freeze_unfreeze_cycle();
    creaking_daytime_teardown_and_stuck_gate / stock_creacking_daytime_teardown_and_stuck_gate => sc_creacking_daytime_teardown_and_stuck_gate();
}
