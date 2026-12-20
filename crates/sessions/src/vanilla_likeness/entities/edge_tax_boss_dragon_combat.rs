//! `entities::edge_tax_boss_dragon_combat` — T1 fight mechanics of the
//! Ender Dragon reachable from the flat overworld: pairing (phase 10 +
//! health 200), the player/explosion-only damage gate with body-part
//! scaling, the zero-damage rejection, the sitting-damage threshold
//! (strict `> 50.0`) with its TAKEOFF transition, the lethal-while-sitting
//! death sequence (EntityEvent 3 + LevelEvent 1028 + exactly 500 XP in
//! orbs + RemoveEntities), the DYING-phase damage immunity, `/kill`'s
//! immediate removal without a death sequence, the absent boss bar and the
//! unconditional `addEffect` false. Status: **Awaiting validation**.
//!
//! Every scenario group carries its VANILLA/PATH/EXPECT/WHY/DETECTS/LIMITS
//! block; the full feasibility trace, exclusions and dedup list live in
//! `edge_tax_boss_dragon_support.rs` (module doc).
//!
//! SmolMC note (UNMASK U11, base `0e4e320`): the dragon IS in the current
//! 39-kind `MobKind` roster (`replication/mobs.rs:123-126/:203`), so the
//! old uniform `commands.summon.failed` setup mask is RETIRED and the
//! SmolMC legs run their real assertions: five rows are GREEN parity
//! (pairing, non-player gate, body scaling, zero-damage refusal, no boss
//! bar), four stay DEFECT RED with the contract carried (sitting threshold,
//! death sequence, `/kill` response, `/effect` mob-target surface — see
//! the area doc), and `dragon_dying_phase_gates_damage` is a U2 re-mask
//! (CELL_FAR beyond the 48-block harness tracking window —
//! `require_dragon_far_tracking_window`, stock no-op). The stock witness
//! carries the contract for every row.

use super::edge_drops_support::{cmd, dual};
use super::edge_spawn_support::{OP, exec_fail};
use super::edge_tax_boss_dragon_support::*;
use crate::vanilla_likeness::entities::edge_spawn_support::step_until;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Event, Spec, fmt_events};

// ---------------------------------------------------------------------------

/// VANILLA: `world/entity/boss/enderdragon/EnderDragon.java:109`
/// (`setHealth(getMaxHealth())` = 200.0, `:126-128`), `:147-150` (DATA_PHASE
/// default `EnderDragonPhase.HOVERING.getId()` = 10 — creation order in
/// `phases/EnderDragonPhase.java`), `phases/EnderDragonPhaseManager.java:16-19`
/// (ctor sets HOVERING — the SAME value as the define-time default).
/// `SynchedEntityData.getNonDefaultValues`
/// (`network/syncher/SynchedEntityData.java:103-112`) excludes items still
/// set to their default → the pairing snapshot carries health (200.0 !=
/// default 1.0) but NO DATA_PHASE row (10 == default).
/// Wire indices: health 9, DATA_PHASE 16 (support doc).
/// PATH: `SummonCommand.createEntity` → `tryAddFreshEntityWithPassengers` →
/// `ChunkMap.addEntity` → `ServerEntity.sendPairingData`
/// (`server/level/ServerEntity.java:97,331`).
/// EXPECT: one AddEntity (kind ender_dragon, pos == summoned cell); pairing
/// metadata health 200.0 on EVERY health row (>= 1 row); ZERO DATA_PHASE
/// rows in the window.
/// WHY: constructor sets full health (non-default → sent). The value may
/// ride TWICE: `sendPairingData` sends the non-default snapshot
/// (`ServerEntity.java:97,341`) WITHOUT clearing the dirty flag set by the
/// constructor's `setHealth` (`SynchedEntityData.set` marks dirty on the
/// 1.0 → 200.0 change, `SynchedEntityData.java:65-75`), and the first
/// `sendChanges` re-flushes it via `sendDirtyEntityData`/`packDirty`
/// (`ServerEntity.java:410-417`). Assert value invariance, not row count.
/// DATA_PHASE (10 == define-time default) is never dirty → never sent.
/// DETECTS: wrong initial health, a fabricated phase row at pairing, wrong
/// entity type id.
/// LIMITS: single specimen; the pairing packet must arrive within the
/// 20-tick wait (ChunkMap pairs at once). The HOVERING sitting behaviour is
/// proven by the threshold scenario, not by this snapshot.
async fn sc_dragon_pairing_phase_and_health(b: &Backend) {
    let c = dragon_setup(b).await;
    let d = summon(b, &c, "ender_dragon", CELL).await;
    let ev = c.events_since(0);

    let adds = added_of(&ev, "ender_dragon");
    assert_eq!(
        adds.len(),
        1,
        "exactly one dragon AddEntity:\n{}",
        fmt_events(&ev)
    );
    let (_t, id, uuid, pos) = adds[0];
    assert_eq!(id, d.id);
    assert_eq!(uuid, d.uuid);
    assert_eq!(pos, CELL, "AddEntity position:\n{}", fmt_events(&ev));

    let health: Vec<f32> = health_rows(&ev, id).iter().map(|(_, h)| *h).collect();
    assert!(
        !health.is_empty() && health.iter().all(|h| *h == MAX_HEALTH),
        "every health row must be 200.0 (pairing snapshot + dirty re-flush), got {health:?}:\n{}",
        fmt_events(&ev)
    );
    let phases: Vec<i32> = phase_rows(&ev, id).iter().map(|(_, p)| *p).collect();
    assert!(
        phases.is_empty(),
        "DATA_PHASE must NOT ride the pairing snapshot (HOVERING=10 is the \
         define-time default, excluded by getNonDefaultValues), got {phases:?}:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `EnderDragon.java:484-512` `hurt`: damage applies only when
/// `source.getEntity() instanceof Player` OR the type is in
/// `ALWAYS_HURTS_ENDER_DRAGONS` (= `#minecraft:is_explosion` —
/// `data/minecraft/tags/damage_type/always_hurts_ender_dragons.json`);
/// `/damage <t> <a>` without `by` uses `damageSources().generic()`
/// (`server/commands/DamageCommand.java:26-27`) — no source entity. The
/// method still returns TRUE for dmg >= 0.01 (`:493-509`), so the command
/// reports success.
/// PATH: `/damage` → `EnderDragon.hurtServer` → `hurt(level, body, src, a)`
/// → body scaling `a/4 + min(a,1)` = 26.0 ≥ 0.01 → gate fails → no
/// `reallyHurt` → returns true.
/// EXPECT: `commands.damage.success` AND no health row AND no DamageEvent
/// for the dragon in the reply window.
/// WHY: the player/explosion gate (`:496`) skips `reallyHurt`;
/// `broadcastDamageEvent` lives in `LivingEntity.hurtServer` which is never
/// reached. Positive trigger: the success reply itself.
/// DETECTS: a server that applies non-player generic damage to the dragon,
/// or one that rejects the command (would contradict `:509`).
/// LIMITS: window = the command reply window (bounded by `cmd`).
async fn sc_dragon_non_player_damage_ignored(b: &Backend) {
    let c = dragon_setup(b).await;
    let d = summon(b, &c, "ender_dragon", CELL).await;
    let mark = c.mark();
    damage_no_source(b, &c, &dragon_sel(), 100.0).await;
    let ev = c.events_since(mark);

    let health = health_rows(&ev, d.id);
    assert!(
        health.is_empty(),
        "dragon health changed from non-player generic damage (expected \
         unchanged 200.0, rows {health:?}):\n{}",
        fmt_events(&ev)
    );
    let dmg_events: Vec<_> = ev
        .iter()
        .filter(|e| matches!(&e.pkt, Cb::DamageEvent { id, .. } if *id == d.id))
        .collect();
    assert!(
        dmg_events.is_empty(),
        "DamageEvent for the dragon from non-player generic damage:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `EnderDragon.java:489-491` — non-head/neck parts take
/// `damage / 4.0F + Math.min(damage, 1.0F)`; `hurtServer` routes through
/// the BODY part (`:514-517`). `/damage <t> <a> minecraft:mob_attack by @s`
/// builds `new DamageSource(type, player)` (`DamageCommand.java` `by`
/// branch) → passes the player gate (`:496`) → `reallyHurt` →
/// `LivingEntity.hurtServer` applies it.
/// PATH: `/damage` → `hurt(body)` → 100/4 + min(100,1) = 26.0 →
/// `reallyHurt` → health 200 − 26 = 174.0; `broadcastDamageEvent` fires
/// (`LivingEntity.java:1317`).
/// EXPECT: exactly one health row 174.0 and ≥1 DamageEvent for the dragon.
/// WHY: Java float semantics: 100.0/4.0 = 25.0, +1.0 = 26.0; 200.0−26.0 =
/// 174.0 exact (binary-representable).
/// DETECTS: missing part scaling (would show 100.0), wrong part routing
/// (head/neck would show full damage), missing damage event.
/// LIMITS: single hit; damage-cooldown interactions excluded by design.
async fn sc_dragon_body_part_scaling(b: &Backend) {
    let c = dragon_setup(b).await;
    let d = summon(b, &c, "ender_dragon", CELL).await;
    let mark = c.mark();
    damage_by_player(b, &c, &dragon_sel(), 100.0).await;
    let ev = c.events_since(mark);

    let health = health_rows(&ev, d.id);
    assert_eq!(
        health.iter().map(|(_, h)| *h).collect::<Vec<_>>(),
        vec![174.0f32],
        "body-part scaled damage 100/4+1=26.0 expected:\n{}",
        fmt_events(&ev)
    );
    let dmg_events: Vec<_> = ev
        .iter()
        .filter(|e| matches!(&e.pkt, Cb::DamageEvent { id, .. } if *id == d.id))
        .collect();
    assert!(
        !dmg_events.is_empty(),
        "DamageEvent missing for the player-sourced hit:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `EnderDragon.java:493-494` — after part scaling,
/// `damage < 0.01F` returns FALSE; `DamageCommand.damage` then throws
/// `commands.damage.invulnerable` (`DamageCommand.java:19,48-50`).
/// PATH: `/damage <t> 0 by @s` → body scaling 0/4 + min(0,1) = 0.0 < 0.01
/// → false → error reply.
/// EXPECT: the reply is exactly one red `commands.damage.invulnerable`
/// message (`exec_fail` decodes the `sendFailure` wrapper) and no health
/// row exists. Positive trigger: the command ran against an existing
/// tracked dragon (the summon above).
/// WHY: exact 0.0 < 0.01; no quantisation.
/// DETECTS: a server that accepts 0 damage as success, or applies damage
/// below the threshold.
/// LIMITS: threshold boundary just above (e.g. 0.05 raw → body 0.0275 ≥
/// 0.01 → success) is NOT asserted here — float wire exactness of such a
/// value is out of scope for this slice.
async fn sc_dragon_zero_damage_rejected(b: &Backend) {
    let c = dragon_setup(b).await;
    let d = summon(b, &c, "ender_dragon", CELL).await;
    exec_fail(
        b,
        &c,
        &format!("damage {} 0 minecraft:mob_attack by @s", dragon_sel()),
        "commands.damage.invulnerable",
    )
    .await;
    let ev = c.events_since(0);
    let health = health_rows(&ev, d.id);
    assert!(
        health.iter().all(|(_, h)| *h == MAX_HEALTH),
        "health row despite rejected 0-damage hit:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `EnderDragon.java:500-505` — while sitting, each applied hit
/// adds `healthBefore - health` to `sittingDamageReceived`; when that
/// `> 0.25 * maxHealth` = 50.0 (STRICT, `:63`) the phase becomes TAKEOFF
/// (DATA_PHASE 4). Boundary: exactly 50.0 does NOT transition.
/// PATH: hit1 `/damage 196 by @s` → body 196/4+1 = 50.0 → health 150.0,
/// cumulative 50.0 (not > 50.0) → stays HOVERING; 21 virtual ticks pass
/// (`damageCooldownTime` 20 → 0, `LivingEntity.java:470-474`); hit2
/// `/damage 4 by @s` → body 4/4+1 = 2.0 → health 148.0, cumulative 52.0
/// > 50.0 → TAKEOFF.
/// EXPECT: after hit1 no phase-4 row; after hit2 a phase-4 row; health
/// rows exactly [150.0, 148.0].
/// WHY: `>` strict comparison at exactly the threshold; body scaling exact
/// (196/4 = 49.0 + 1 = 50.0; 4/4 = 1.0 + 1 = 2.0).
/// DETECTS: `>=` instead of `>` at the boundary, wrong threshold constant,
/// missing cooldown gate on the second hit (a smaller repeat hit inside
/// 20 ticks with damage ≤ lastHurt is skipped — `LivingEntity.java:1296-1300`).
/// LIMITS: two hits only; the post-TAKEOFF flight behaviour is out of scope.
async fn sc_dragon_sitting_threshold_takeoff(b: &Backend) {
    let c = dragon_setup(b).await;
    let d = summon(b, &c, "ender_dragon", CELL).await;
    let mark = c.mark();
    damage_by_player(b, &c, &dragon_sel(), 196.0).await;
    let ev1 = c.events_since(mark);
    let health1: Vec<f32> = health_rows(&ev1, d.id).iter().map(|(_, h)| *h).collect();
    assert_eq!(
        health1,
        vec![150.0f32],
        "hit1 body 50.0 expected:\n{}",
        fmt_events(&ev1)
    );
    let phases1: Vec<i32> = phase_rows(&ev1, d.id).iter().map(|(_, p)| *p).collect();
    assert!(
        !phases1.contains(&PHASE_TAKEOFF),
        "TAKEOFF at exactly 50.0 cumulative sitting damage (strict >):\n{}",
        fmt_events(&ev1)
    );

    // Cooldown expiry: damageCooldownTime 20 → 0 over 21 ticks.
    b.tick(21).await;
    let mark2 = c.mark();
    damage_by_player(b, &c, &dragon_sel(), 4.0).await;
    let ev2 = c.events_since(mark2);
    let health2: Vec<f32> = health_rows(&ev2, d.id).iter().map(|(_, h)| *h).collect();
    assert_eq!(
        health2,
        vec![148.0f32],
        "hit2 body 2.0 expected:\n{}",
        fmt_events(&ev2)
    );
    let phases2: Vec<i32> = phase_rows(&ev2, d.id).iter().map(|(_, p)| *p).collect();
    assert_eq!(
        phases2,
        vec![PHASE_TAKEOFF],
        "TAKEOFF after cumulative 52.0 > 50.0:\n{}",
        fmt_events(&ev2)
    );
    c.assert_healthy();
}

/// VANILLA: lethal hit while sitting (HOVERING). `EnderDragon.java:496-507`
/// applies 800/4+1 = 201.0 ≥ 200.0 → `LivingEntity.hurtServer` death branch
/// (`LivingEntity.java:1331-1341`) → `die()` (`:1581-1615`) →
/// `handleKillingBlow` (EnderDragon override `:524-530` — NO-OP while
/// sitting, `dead` flag never set) → `broadcastEntityEvent(3)` (`:1611`) →
/// back in `EnderDragon.hurt`: sittingDamage 200.0 > 50.0 → TAKEOFF (phase
/// 4). Then `tickDeath` (`:551-615`) from `baseTick` (`LivingEntity.java:476-478`):
/// `dragonDeathTime == 1` → `globalLevelEvent(1028, blockPosition, 0)`
/// (`:578-580`, GLOBAL_SOUND_EVENTS default true, `ServerLevel.java:1145-1152`,
/// player within 32 blocks); `dragonFight == null` → `xpCount = 500`
/// (`:565-569`); awards `floor(500*0.08) = 40` at `dragonDeathTime`
/// 155,160,...,200 (`:574-576`) and `floor(500*0.2) = 100` at ≥ 200
/// (`:596-604`), then `remove(KILLED)` (`:610`).
/// PATH: `/damage 800 minecraft:mob_attack by @s` at CELL (12 blocks from
/// the player: outside the 8-block orb attraction radius
/// `ExperienceOrb.java:167`, inside the 32-block level-event radius).
/// EXPECT: health row 0.0, EntityEvent 3, phase row 4 (in that order),
/// LevelEvent 1028 at the dragon's block position, RemoveEntities within
/// 260 ticks, and the player's final `Cb::Experience` total exactly 500
/// (after a Stock-side `tp` to the drop site lets orbs be collected).
/// WHY: orb split 40 → 37+3 (`ExperienceOrb.java:357-359`) and 100 →
/// 73+17+7+3; `tryMergeToExisting`/`scanForMerges` can MERGE orbs
/// (id%40 + value match, `:220-236`) and the merge bumps the PRIVATE
/// `count` field WITHOUT re-syncing `DATA_VALUE` (`:45,232`), so the wire
/// orb sum is NOT deterministic (gate-3 observed 497 after a silent
/// merge of one 3-orb). The authoritative XP contract is what the player
/// GAINS: `playerTouch` → `giveExperiencePoints` per count unit
/// (`:300-318`; `Player.java:1487-1491` totalExperience += i) → the final
/// `Cb::Experience` total is exactly 500 once every orb is collected.
/// Removal at `dragonDeathTime >= 200` (`:596`).
/// DETECTS: missing death sequence, wrong XP total (e.g. the End's 12000),
/// early/late removal, missing level event, orbs never collectable.
/// LIMITS: the SmolMC leg is masked at summon (no dragon MobKind), so the
/// Stock-only collection driver carries the XP contract: re-tp into the
/// orb column (y ≈ 82) every 5 ticks while the award waves spawn, then a
/// bounded ground sweep (0,0),(±5,0),(0,±5) × 150-tick waits — spawn drift
/// is up to 0.2/tick/axis (`ExperienceOrb.java:57`), so landed orbs
/// scatter ~±7 and one fixed point can strand them (documented pattern,
/// cf. `wither_setup`); orb COUNT on the wire is bounded [1, 24]
/// (merge RNG); the second internal `gameEvent(ENTITY_DIE)` at t=200 is a
/// listener event with NO client packet (ClientboundGameEventPacket types
/// are 0-13 only).
async fn sc_dragon_lethal_while_sitting_death_sequence(b: &Backend) {
    let c = dragon_setup(b).await;
    let d = summon(b, &c, "ender_dragon", CELL).await;
    let mark = c.mark();
    damage_by_player(b, &c, &dragon_sel(), 800.0).await;

    // Immediate post-hit window: health 0, EntityEvent 3, phase 4.
    let ev = c.events_since(mark);
    let health: Vec<(u64, f32)> = health_rows(&ev, d.id);
    assert!(
        health.last().map(|(_, h)| *h) == Some(0.0),
        "lethal sitting hit must end at health 0.0, got {health:?}:\n{}",
        fmt_events(&ev)
    );
    let ee = entity_event_rows(&ev, d.id);
    assert!(
        ee.iter().any(|(_, e)| *e == ENTITY_EVENT_DYING as i8),
        "EntityEvent 3 (die broadcast) missing:\n{}",
        fmt_events(&ev)
    );
    let phases: Vec<i32> = phase_rows(&ev, d.id).iter().map(|(_, p)| *p).collect();
    assert!(
        phases.contains(&PHASE_TAKEOFF),
        "sitting-damage 200.0 > 50.0 must switch to TAKEOFF, phases {phases:?}:\n{}",
        fmt_events(&ev)
    );

    // LevelEvent 1028 at dragonDeathTime == 1 (bounded 10 ticks).
    let ev2 = step_until(b, &c, mark, 10, "LevelEvent 1028", |ev| {
        ev.iter().any(
            |e| matches!(&e.pkt, Cb::LevelEvent { kind, .. } if *kind == LEVEL_EVENT_DRAGON_DEATH),
        )
    })
    .await;
    let _ = ev2;
    let all = c.events_since(mark);
    let le: Vec<(u64, [i32; 3])> = all
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::LevelEvent { kind, pos, .. } if *kind == LEVEL_EVENT_DRAGON_DEATH => {
                Some((e.tick, *pos))
            }
            _ => None,
        })
        .collect();
    assert!(
        !le.is_empty(),
        "LevelEvent 1028 (dragon death sound) missing:\n{}",
        fmt_events(&all)
    );
    // Dragon died at CELL → blockPosition (12, 64, 0).
    assert!(
        le.iter().any(|(_, p)| *p == [12, 64, 0]),
        "LevelEvent 1028 position must be the dragon block position \
         (12,64,0), got {le:?}:\n{}",
        fmt_events(&all)
    );

    // Death sequence: removal at dragonDeathTime >= 200 (bounded 260).
    // Collection driver: the orbs spawn in a vertical column at the
    // dragon's rising position (y 79.4-84.0 observed, one wave per award
    // tick 155..200). Spawn drift is up to 0.2/tick/axis
    // (`ExperienceOrb.java:57`) over the ~35-tick fall, so landed orbs
    // scatter up to ~±7. Stock: (1) re-tp the player into the column every
    // 5 ticks while the waves spawn (catches orbs mid-fall), then (2)
    // sweeps the ground points (0,0),(±5,0),(0,±5) around the drop site
    // with bounded 150-tick waits until the total reaches 500.
    step_until(b, &c, mark, 260, "first orb", |ev| {
        !orb_values(ev).is_empty()
    })
    .await;
    for _ in 0..9 {
        b.tick(5).await;
        if let Backend::Stock(s) = b {
            s.tp(OP, [CELL[0], 82.0, CELL[2]], None).await;
        }
    }
    step_until(b, &c, mark, 260, "dragon RemoveEntities", |ev| {
        !remove_ticks(ev, d.id).is_empty()
    })
    .await;
    let fin = c.events_since(mark);
    let orbs = orb_values(&fin);
    assert!(
        !orbs.is_empty() && orbs.len() <= 24,
        "orb count {} outside merge-bounded [1,24]:\n{}",
        orbs.len(),
        fmt_events(&fin)
    );
    assert!(
        !remove_ticks(&fin, d.id).is_empty(),
        "dragon never removed:\n{}",
        fmt_events(&fin)
    );

    // Authoritative XP contract: every orb collected → total exactly 500.
    // (Award-time `tryMergeToExisting` can absorb one orb into an existing
    // same-value orb — gate-3 observed 23 adds for 24 awards' worth — the
    // merged count is still delivered on pickup, so the player total is
    // merge-invariant.)
    fn xp500(ev: &[Event]) -> bool {
        ev.iter()
            .any(|e| matches!(&e.pkt, Cb::Experience { total, .. } if *total == DEATH_XP_TOTAL))
    }
    let mut done = xp500(&c.events_since(mark));
    for (dx, dz) in [(0.0, 0.0), (5.0, 0.0), (-5.0, 0.0), (0.0, 5.0), (0.0, -5.0)] {
        if done {
            break;
        }
        if let Backend::Stock(s) = b {
            s.tp(OP, [CELL[0] + dx, 64.0, CELL[2] + dz], None).await;
        }
        b.tick(150).await;
        done = xp500(&c.events_since(mark));
    }
    assert!(
        done,
        "the player never collected the full 500 XP (orbs stranded \
         beyond the sweep coverage):\n{}",
        fmt_events(&c.events_since(mark))
    );
    c.assert_healthy();
}

/// VANILLA: DYING-phase damage immunity + `handleKillingBlow` non-sitting
/// path. `EnderDragon.java:485-487` — `hurt` returns FALSE during DYING;
/// `:524-530` — a killing blow while NOT sitting sets health 1.0 and phase
/// DYING (9). `phases/DragonDeathPhase.java:37-53` — the DYING server tick
/// keeps health 1.0 while `100 <= distSq(target) <= 22500` (target =
/// heightmap podium at `fightOrigin` = BlockPos.ZERO, overworld).
/// PATH: summon at CELL_FAR (80.5 → distSq ≈ 6401 to the origin podium);
/// hit1 `/damage 300 by @s` → body 76.0 → health 124.0, cumulative 76.0 >
/// 50.0 → TAKEOFF; hit2 `/damage 800 by @s` → body 201.0 > lastHurt 76.0
/// (cooldown gate passes, `LivingEntity.java:1296-1300`) → health 0 →
/// `die()` → `handleKillingBlow` (TAKEOFF is not sitting) → setHealth(1.0)
/// + DYING. Then `/damage 50 by @s` → DYING → false →
/// `commands.damage.invulnerable`.
/// EXPECT: health rows exactly [124.0, 1.0] (the internal 0.0 of the
/// killing blow coalesces with handleKillingBlow's setHealth(1) before the
/// flush — `SynchedEntityData.packDirty` carries the final value,
/// `ServerEntity.java:410-417`), phase row 9, EntityEvent 3, then the
/// 50-damage command fails with exactly one red
/// `commands.damage.invulnerable` message and adds NO health row. Cleanup:
/// `/kill` → RemoveEntities.
/// WHY: `setHealth(1)` in handleKillingBlow is exact; the DYING tick's
/// setHealth(1.0) is a no-change (no row) while distSq stays in range.
/// DETECTS: DYING immunity missing, handleKillingBlow firing while sitting,
/// wrong phase id, death-sequence confusion with the DYING phase.
/// LIMITS: asserts only while distSq stays in [100, 22500] (the dragon
/// flies toward the podium; the window is bounded and short).
async fn sc_dragon_dying_phase_gates_damage(b: &Backend) {
    // U2 re-mask (UNMASK U11): CELL_FAR 80.5 exceeds the 48-block harness
    // tracking window — setup-blocked on SmolMC, never executes; stock
    // (view-distance=10 → 128) carries the contract.
    require_dragon_far_tracking_window(b, "dying-phase gates (CELL_FAR)");
    let c = dragon_setup(b).await;
    let d = summon(b, &c, "ender_dragon", CELL_FAR).await;
    let sel = dragon_sel();
    let mark = c.mark();
    damage_by_player(b, &c, &sel, 300.0).await;
    damage_by_player(b, &c, &sel, 800.0).await;
    let ev = c.events_since(mark);

    let health: Vec<f32> = health_rows(&ev, d.id).iter().map(|(_, h)| *h).collect();
    assert_eq!(
        health,
        vec![124.0f32, 1.0],
        "takeoff-then-lethal health sequence [124, 1] expected (0.0 coalesces \
         with the DYING setHealth(1) before the flush):\n{}",
        fmt_events(&ev)
    );
    let phases: Vec<i32> = phase_rows(&ev, d.id).iter().map(|(_, p)| *p).collect();
    assert!(
        phases.contains(&PHASE_DYING),
        "DYING phase (9) missing after the non-sitting killing blow:\n{}",
        fmt_events(&ev)
    );
    let ee = entity_event_rows(&ev, d.id);
    assert!(
        ee.iter().any(|(_, e)| *e == ENTITY_EVENT_DYING as i8),
        "EntityEvent 3 missing for the killing blow:\n{}",
        fmt_events(&ev)
    );

    // DYING immunity: hurt returns false → commands.damage.invulnerable.
    exec_fail(
        b,
        &c,
        &format!("damage {sel} 50 minecraft:mob_attack by @s"),
        "commands.damage.invulnerable",
    )
    .await;
    let ev2 = c.events_since(0);
    let health2: Vec<f32> = health_rows(&ev2, d.id).iter().map(|(_, h)| *h).collect();
    assert_eq!(
        health2,
        vec![200.0f32, 200.0, 124.0, 1.0],
        "no health row may appear after DYING begins (immunity gate); the \
         full expected sequence is the pairing double-row + [124, 1] \
         (see the pairing scenario's dirty re-flush note):\n{}",
        fmt_events(&ev2)
    );

    // Cleanup: /kill removes immediately (EnderDragon.kill override).
    let mark3 = c.mark();
    cmd(
        b,
        &c,
        &format!("kill {sel}"),
        "commands.kill.success.single",
    )
    .await;
    let ev3 = c.events_since(mark3);
    assert!(
        !remove_ticks(&ev3, d.id).is_empty(),
        "dragon not removed by /kill:\n{}",
        fmt_events(&ev3)
    );
    c.assert_healthy();
}

/// VANILLA: `/kill` → `EnderDragon.kill` override
/// (`world/entity/boss/enderdragon/EnderDragon.java:540-548`): immediate
/// `remove(KILLED)` + `gameEvent(ENTITY_DIE)` (a listener event with NO
/// client packet) — it bypasses `die()`, so there is NO EntityEvent 3, NO
/// `tickDeath` (no LevelEvent 1028, no XP orbs).
/// `KillCommand.java:16-20,34-44` replies `commands.kill.success.single`.
/// PATH: `/kill @e[type=minecraft:ender_dragon,limit=1]` →
/// `entity.kill(level)` → override.
/// EXPECT: success reply, RemoveEntities for the dragon, and ZERO EntityEvent
/// rows, ZERO LevelEvent 1028 and ZERO experience_orb AddEntity in the
/// window. Positive trigger: the success reply proves the command executed
/// against the tracked dragon.
/// WHY: the override never calls `LivingEntity.die`/`tickDeath`;
/// `ExperienceOrb.award` only exists inside `tickDeath` (`:574-604`).
/// DETECTS: a server that runs the full death sequence on /kill, or that
/// awards XP outside `tickDeath`.
/// LIMITS: single kill; the listener-side ENTITY_DIE (vibration) is not
/// client-observable.
async fn sc_dragon_kill_removes_without_death_sequence(b: &Backend) {
    let c = dragon_setup(b).await;
    let d = summon(b, &c, "ender_dragon", CELL).await;
    let mark = c.mark();
    cmd(
        b,
        &c,
        &format!("kill {}", dragon_sel()),
        "commands.kill.success.single",
    )
    .await;
    // Bounded window for any spurious death-sequence traffic.
    b.tick(5).await;
    let ev = c.events_since(mark);

    assert!(
        !remove_ticks(&ev, d.id).is_empty(),
        "dragon not removed by /kill:\n{}",
        fmt_events(&ev)
    );
    let ee = entity_event_rows(&ev, d.id);
    assert!(
        ee.is_empty(),
        "EntityEvent rows despite /kill bypassing die(): {ee:?}\n{}",
        fmt_events(&ev)
    );
    let le: Vec<_> = ev
        .iter()
        .filter(
            |e| matches!(&e.pkt, Cb::LevelEvent { kind, .. } if *kind == LEVEL_EVENT_DRAGON_DEATH),
        )
        .collect();
    assert!(
        le.is_empty(),
        "LevelEvent 1028 despite /kill bypassing tickDeath():\n{}",
        fmt_events(&ev)
    );
    let orbs = added_of(&ev, "experience_orb");
    assert!(
        orbs.is_empty(),
        "XP orbs despite /kill bypassing tickDeath():\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: the Ender Dragon has NO boss bar — no `ServerBossEvent` exists
/// anywhere in `world/entity/boss/enderdragon/EnderDragon.java` (the only
/// dragon bar is `EnderDragonFight.init`'s, End-only —
/// `world/level/dimension/end/EnderDragonFight.java:93-96`). Contrast the
/// Wither (`WitherBoss.java:87-89`, pinned by
/// `edge_tax_boss_wither_bar.rs`).
/// PATH: summon + a player-sourced hit (positive trigger: health row
/// 174.0 + DamageEvent) + a bounded observation window.
/// EXPECT: ZERO `Cb::BossEvent` packets in the window.
/// WHY: absence assertion with a positive in-window trigger (the hit was
/// applied), per AUTHORING negative-assertion rules.
/// DETECTS: a server that fabricates a dragon boss bar.
/// LIMITS: window bounded (~10 ticks); tracking-range edge cases excluded.
async fn sc_dragon_has_no_boss_bar(b: &Backend) {
    let c = dragon_setup(b).await;
    let d = summon(b, &c, "ender_dragon", CELL).await;
    let mark = c.mark();
    damage_by_player(b, &c, &dragon_sel(), 100.0).await;
    b.tick(10).await;
    let ev = c.events_since(mark);

    // Positive trigger: the hit landed.
    let health = health_rows(&ev, d.id);
    assert!(
        !health.is_empty(),
        "no positive trigger (health row) for the boss-bar absence check:\n{}",
        fmt_events(&ev)
    );
    let bars: Vec<_> = ev
        .iter()
        .filter(|e| matches!(&e.pkt, Cb::BossEvent { .. }))
        .collect();
    assert!(
        bars.is_empty(),
        "unexpected BossEvent packets for a barless boss:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `EnderDragon.addEffect` returns false UNCONDITIONALLY
/// (`world/entity/boss/enderdragon/EnderDragon.java:936-938`) →
/// `EffectCommands.giveEffect` tracker records zero non-zero results →
/// `throwIfZero` throws `commands.effect.give.failed`
/// (`server/commands/EffectCommands.java:29,74-91`;
/// `CommandResponseTracker.java:105-110`).
/// PATH: `/effect give @e[type=minecraft:ender_dragon,limit=1]
/// minecraft:speed 10 0` → `addEffect` false → failure reply; no
/// `UpdateMobEffect` packet for the dragon.
/// EXPECT: exactly one red `commands.effect.give.failed` message
/// (`exec_fail`); zero `Cb::UpdateMobEffect` rows for the dragon id.
/// Positive trigger: the reply itself (the command resolved the selector
/// to the tracked dragon).
/// WHY: exact failure key from the tracker's zero-count path
/// (`throwIfZero`).
/// DETECTS: a server that applies effects to the dragon, or that reports
/// success.
/// LIMITS: single effect row; hideParticles variant excluded.
async fn sc_dragon_effect_give_fails(b: &Backend) {
    let c = dragon_setup(b).await;
    let d = summon(b, &c, "ender_dragon", CELL).await;
    exec_fail(
        b,
        &c,
        &format!("effect give {} minecraft:speed 10 0", dragon_sel()),
        "commands.effect.give.failed",
    )
    .await;
    let ev = c.events_since(0);
    let effects: Vec<_> = ev
        .iter()
        .filter(|e| matches!(&e.pkt, Cb::UpdateMobEffect { id, .. } if *id == d.id))
        .collect();
    assert!(
        effects.is_empty(),
        "UpdateMobEffect rows despite addEffect == false:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

dual! {
    dragon_pairing_phase_and_health / stock_dragon_pairing_phase_and_health => sc_dragon_pairing_phase_and_health();
    dragon_non_player_damage_ignored / stock_dragon_non_player_damage_ignored => sc_dragon_non_player_damage_ignored();
    dragon_body_part_scaling / stock_dragon_body_part_scaling => sc_dragon_body_part_scaling();
    dragon_zero_damage_rejected / stock_dragon_zero_damage_rejected => sc_dragon_zero_damage_rejected();
    dragon_sitting_threshold_takeoff / stock_dragon_sitting_threshold_takeoff => sc_dragon_sitting_threshold_takeoff();
    dragon_lethal_while_sitting_death_sequence / stock_dragon_lethal_while_sitting_death_sequence => sc_dragon_lethal_while_sitting_death_sequence();
    dragon_dying_phase_gates_damage / stock_dragon_dying_phase_gates_damage => sc_dragon_dying_phase_gates_damage();
    dragon_kill_removes_without_death_sequence / stock_dragon_kill_removes_without_death_sequence => sc_dragon_kill_removes_without_death_sequence();
    dragon_has_no_boss_bar / stock_dragon_has_no_boss_bar => sc_dragon_has_no_boss_bar();
    dragon_effect_give_fails / stock_dragon_effect_give_fails => sc_dragon_effect_give_fails();
}
