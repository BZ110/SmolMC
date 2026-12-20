//! `entities::edge_tax_boss_wither_combat` — the Wither damage surface:
//! the charge invulnerability gate and end-of-charge explosion, the skull
//! volley (damage + Wither effect), unconditional effect immunity and the
//! hurt-triggered block destruction. Status: **Awaiting validation**.
//! Full source map in `edge_tax_boss_wither_support.rs` (module header).
//!
//! SmolMC (U10, 2026-12-20): the roster premise is STALE — WitherBoss IS
//! rostered (mobs.rs:145/:191), `/summon minecraft:wither` succeeds, and
//! the summon-based rows EXECUTE (their reds are genuine defect reports);
//! the two ritual rows are SETUP-masked via `require_ritual_surface` (the
//! ritual spawn surface is absent — U2 ruling); the stock witnesses carry
//! the contract.

use super::edge_drops_support::cmd;
use super::edge_phys_support::dual;
use super::edge_spawn_support::step_until;
use super::edge_tax_boss_wither_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::vanilla;

/// VANILLA: the charge invulnerability gate (`WitherBoss.hurtServer`
/// :458-464): while `invulnerableTicks > 0`, any damage whose type is NOT
/// in `bypasses_invulnerability` (= out_of_world, generic_kill only) is
/// rejected — `/damage <w> 10` uses `generic` (`DamageCommand.java`) →
/// `hurtServer` false → the command throws `commands.damage.invulnerable`.
/// At the end of the 220-tick charge (`i <= 0`, :260-265) the Wither
/// explodes with power 7.0F, `ExplosionInteraction.MOB` → block destruction
/// iff `mob_griefing` (default true) → `DESTROY_WITH_DECAY`
/// (`ServerLevel.java:1288-1292`): the ritual base soul sand and placed
/// skulls DROP as ItemEntities (the decode-independent observable — the
/// harness's server-side BlockUpdate gap is recorded in the area doc).
/// After the charge, `invulnerableTicks = 0` → the same `/damage` succeeds
/// (`commands.damage.success`), health 300 → 290, and the next server
/// tick's `setProgress(290/300)` emits UPDATE_PROGRESS `290.0f32/300.0f32`
/// bit-exact (:354, equality-suppressed otherwise).
/// PATH: placement ritual fixture (creative observer) → mid-charge
/// `/damage` (expect invulnerable reply) → step to charge end → assert
/// Explode (radius 7.0) + ≥3 destruction drops → post-charge `/damage`
/// (success) → expect the 290/300 progress row.
/// EXPECT: as derived; the invulnerable reply IS the positive trigger
/// evidence that the command reached a real charge-phase Wither.
/// WHY: gate, reply keys, gamerule chain and the progress formula are
/// literal source values (support module header); f32 division bit-exact.
/// DETECTS: a charge that can be damaged early, a missing end-of-charge
/// explosion, a wrong explosion radius, a post-charge gate that stays
/// closed, a progress row off the health grid.
/// LIMITS: the creative observer is immune to the explosion (the survival
/// DamageEvent leg is `sc_wither_charge_end_explosion_damages_a_nearby_player`);
/// the exact destroyed-set is RNG/geometry-bound (≥3 drops asserted, not
/// the full set); the BlockUpdate leg is NOT asserted (INFRA observation,
/// area doc).
async fn sc_wither_charge_invulnerable_then_explodes(b: &Backend) {
    require_ritual_surface(b, "wither_charge_invulnerable_then_explodes");
    let c = wither_setup(b, super::edge_spawn_support::Env::NIGHT_CREATIVE).await;
    let (w, _mark) = ritual_wither_placed(b, &c).await;
    // Mid-charge: the gate must reject generic damage.
    let dm = c.mark();
    // The invulnerable reply is a SimpleCommandExceptionType — observed on
    // the wire as a BARE STRING component (gate-3 v9), so the reply key is
    // matched in either form (cmd_reply_either).
    cmd_reply_either(
        b,
        &c,
        &format!("damage {} 10 minecraft:generic by @s", wither_sel()),
        "commands.damage.invulnerable",
    )
    .await;
    // The rejection must be prompt (the reply is a command reply, not a
    // world event) — and the Wither must still be charging (no explosion
    // yet): assert no Explode packet up to here.
    let ev = c.events_since(dm);
    assert!(
        explodes(&ev).is_empty(),
        "PRECONDITION: no explosion before the charge ends:\n{}",
        fmt_events(&ev)
    );
    // Step to the charge end (the 1.0 progress row), then verify the
    // explosion observables.
    step_until(b, &c, dm, 240, "charge-end progress 1.0 row", |ev| {
        boss_hits(ev)
            .iter()
            .any(|h| h.op == 2 && h.progress == Some(1.0))
    })
    .await;
    let ev = c.events_since(dm);
    let ex = explodes(&ev);
    assert!(
        !ex.is_empty(),
        "PRECONDITION: an Explode packet at the charge end:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        ex[0].2, 7.0,
        "charge-end explosion radius 7.0 (WitherBoss.java:261)"
    );
    let dxc = (ex[0].1[0] - w.pos[0]).abs();
    let dzc = (ex[0].1[2] - w.pos[2]).abs();
    assert!(
        dxc < 2.5 && dzc < 2.5,
        "explosion centre {:?} not within 2.5 of the Wither {:?}",
        ex[0].1,
        w.pos
    );
    // The destruction drops (soul sand / skulls) — decode-independent leg.
    let drops = added(&ev, "item");
    assert!(
        drops.len() >= 3,
        "PRECONDITION: ≥3 destruction drops (soul sand/skull ItemEntities) \
         from the charge-end explosion (got {}):\n{}",
        drops.len(),
        fmt_events(&ev)
    );
    // Post-charge: the gate is open and the health-path progress resumes.
    let dm2 = c.mark();
    damage_wither_by_player(b, &c, 10.0, "commands.damage.success").await;
    step_until(b, &c, dm2, 10, "progress row 290/300", |ev| {
        boss_hits(ev)
            .iter()
            .any(|h| h.op == 2 && h.progress == Some(290.0f32 / 300.0f32))
    })
    .await;
    kill_wither(b, &c, w.uuid).await;
    c.assert_healthy();
}

/// VANILLA: the end-of-charge explosion damages entities regardless of the
/// MOB interaction's BLOCK gating (the interaction only switches block
/// destruction — `ServerLevel.explode` :1288-1292; entity damage comes from
/// `ServerExplosion.explode` with the `explosion` damage type, scaling
/// always — `unz/data/minecraft/damage_type/explosion.json`). A survival
/// player ~3 blocks from the charge centre takes a DamageEvent of type
/// `explosion` at the charge-end tick.
/// PATH: placement ritual fixture (SURVIVAL observer at HOME, ~3 blocks
/// away; V resistance as a survival precondition — the raw explosion IS
/// fatal at this range, gate-3 v9) → step to the charge end → collect
/// DamageEvents for the player.
/// EXPECT: ≥1 DamageEvent (player, cause/direct = the Wither entity ids)
/// within ±2 ticks of the charge-end tick, co-occurring with the Explode
/// (radius 7.0) packet; the player survives (resistance).
/// WHY: the explosion centre is the Wither's eye position (:261); the
/// damage-type id comes from the client's synced registry.
/// DETECTS: an explosion that damages blocks but no entities, damage not
/// attributed to the Wither, an explosion off the charge-end tick.
/// LIMITS2: the wire damage-type id (35) disagrees with the synced-registry
/// lookup of "explosion" (9) — attribution uses entity ids; the discrepancy
/// is an open question for the suite owner (area doc).
/// LIMITS: the exact damage amount is RNG/geometry-bound (not asserted); a
/// skull hit during the charge is impossible by source (the side-head volley
/// branch lives in the NON-charge branch of `customServerAiStep`,
/// :272-355); the wither effect DoT is not relevant at this window.
async fn sc_wither_charge_end_explosion_damages_a_nearby_player(b: &Backend) {
    require_ritual_surface(b, "wither_charge_end_explosion_damages_a_nearby_player");
    let c = wither_setup(b, super::edge_spawn_support::Env::NIGHT_SURVIVAL).await;
    // Survival precondition: a 7.0 explosion at ~3 blocks is FATAL to a
    // 20-HP player (gate-3 v9: Health 0.0 at the charge-end tick) — the
    // observable under test is the DamageEvent, not the amount, so V
    // resistance (80% reduction — `minecraft:resistance`, the explosion
    // type is not in `bypasses_resistance`) keeps the player alive WITHOUT
    // removing the event.
    cmd(
        b,
        &c,
        "effect give @s minecraft:resistance 999999 4",
        "commands.effect.give.success.single",
    )
    .await;
    let (w, mark) = ritual_wither_placed(b, &c).await;
    let me = c.entity();
    step_until(b, &c, mark, 240, "charge-end progress 1.0 row", |ev| {
        boss_hits(ev)
            .iter()
            .any(|h| h.op == 2 && h.progress == Some(1.0))
    })
    .await;
    let ev = c.events_since(mark);
    let end_tick = boss_hits(&ev)
        .iter()
        .find(|h| h.op == 2 && h.progress == Some(1.0))
        .expect("charge-end row")
        .tick;
    // Attribution via the wither's ENTITY ids (cause/direct — exact, from
    // the AddEntity), NOT via the damage-type registry id: gate-3 v9
    // observed wire source_type 35 while the synced-registry lookup of
    // "explosion" yields 9 — a type-id mapping discrepancy recorded as an
    // open question for the suite owner (the combat slice indexes its own
    // generated table; the mapping needs verification there).
    let all_dmg = damage_events(&ev, me);
    let hits: Vec<&(u64, i32, i32, i32)> = all_dmg
        .iter()
        .filter(|(_, _, cause, direct)| *cause == w.id && *direct == w.id)
        .collect();
    assert!(
        !hits.is_empty(),
        "PRECONDITION: a DamageEvent for the player attributed to the \
         Wither (cause/direct = {}) at the charge end:\n{}",
        w.id,
        fmt_events(&ev)
    );
    assert!(
        hits.iter()
            .any(|(t, ..)| *t >= end_tick.saturating_sub(2) && *t <= end_tick + 2),
        "explosion DamageEvent ticks {:?} not within ±2 of the charge-end \
         tick {}",
        hits.iter().map(|(t, ..)| *t).collect::<Vec<_>>(),
        end_tick
    );
    kill_wither(b, &c, w.uuid).await;
    c.assert_healthy();
}

/// VANILLA: with a survival player inside the 20-block combat range the
/// Wither acquires a target (`NearestAttackableTargetGoal` :112 +
/// `TARGETING_CONDITIONS` :83) and fires WITHER_SKULL projectiles
/// (`performRangedAttack` :425-455: skull spawns AT a head position —
/// head 0 `(x, y+3.0, z)`, heads 1/2 `(x ∓ 1.3, y+2.2, z)` for
/// yBodyRot 0, :383-409). On hitting the player: `witherSkull` damage
/// 8.0F (`WitherSkull.java:70`) → DamageEvent of type `wither_skull`; a
/// successful hit applies WITHER amplifier 1 for 200 ticks on NORMAL
/// (:82-94; 3-arg MobEffectInstance → wire flags 14 — visible+showIcon
/// +blend per `ServerPlayer.java:1853` onEffectAdded, validator U10 F2
/// fold; `MobEffectInstance.java:52-59`).
/// PATH: setup(NIGHT_SURVIVAL) → summon wither ~6 blocks from the player →
/// wait the first skull AddEntity → wait the player DamageEvent (wither_
/// skull) → wait the WITHER UpdateMobEffect → clear the effect → kill the
/// Wither.
/// EXPECT: ≥1 WITHER_SKULL AddEntity whose position matches one of the
/// nine rotation-agnostic head positions around the WITHER POSITION
/// RECONSTRUCTED at the skull's spawn tick from the cumulative MoveEntity
/// deltas (VecDeltaCodec scale 4096) within 2.5 blocks; ≥1 player
/// DamageEvent of type wither_skull; UpdateMobEffect (wither, amp 1, dur
/// 200, flags 14); RemoveMobEffect after the clear; the Wither removed.
/// WHY: head geometry, damage value, effect parameters and flags are
/// literal source values; the tolerance covers the Wither's hover drift
/// between spawn and shot (positions are exact doubles otherwise).
/// DETECTS: skulls that are not WITHER_SKULL, skull spawn points detached
/// from the head geometry, a hit without the witherSkull damage type, a
/// missing/wrong WITHER effect row, an effect that stays after clear.
/// LIMITS: the volley cadence (40-tick centre / 10-20-tick side heads) is
/// windowed, not tick-pinned (target acquisition + LOS + RNG idle draws);
/// the 0.1% `dangerous` roll (:426) is never asserted; at most the first
/// hit is observed before the kill (multiple hits could stack — the kill
/// bounds the exposure).
async fn sc_wither_skull_volley_hits_player_with_wither_effect(b: &Backend) {
    let c = wither_setup(b, super::edge_spawn_support::Env::NIGHT_SURVIVAL).await;
    let w = summon_wither(b, &c, [4.5, 66.0, 4.5]).await;
    let me = c.entity();
    let mark = c.mark();
    let skull_type = vanilla::entity_type("wither_skull");
    step_until(b, &c, mark, 150, "first WITHER_SKULL AddEntity", |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind: k, .. } if k == skull_type))
    })
    .await;
    let ev = c.events_since(mark);
    let skulls = added(&ev, "wither_skull");
    assert!(
        !skulls.is_empty(),
        "PRECONDITION: at least one WITHER_SKULL AddEntity:\n{}",
        fmt_events(&ev)
    );
    // Head-geometry check on the FIRST skull: the Wither flies (hover +
    // target approach, `WitherBoss.aiStep` :163-190), so reconstruct its
    // position at the skull's spawn tick from the cumulative MoveEntity
    // deltas (VecDeltaCodec scale 4096) and match against the nine
    // rotation-agnostic head positions within 2.5 (ring discretisation
    // ≤0.51 + reconstruction slack).
    let s = &skulls[0];
    let wp = wither_pos_at(&ev, &w, s.0);
    let candidates = head_candidates(wp);
    let near = candidates.iter().any(|(cx, cy, cz)| {
        (s.3[0] - cx).abs() < 2.5 && (s.3[1] - cy).abs() < 2.5 && (s.3[2] - cz).abs() < 2.5
    });
    assert!(
        near,
        "first skull at {:?} matches no head position around the \
         reconstructed Wither position {:?} (centre y+3.0, side ring r1.3 \
         at y+2.2) within 2.5:\n{}",
        s.3,
        wp,
        fmt_events(&ev)
    );
    // The hit: DamageEvent of type wither_skull for the player.
    let skull_damage = damage_type_id(&c, "wither_skull");
    step_until(
        b,
        &c,
        mark,
        150,
        "player DamageEvent (wither_skull)",
        |ev| {
            damage_events(ev, me)
                .iter()
                .any(|(_, st, _, _)| *st == skull_damage)
        },
    )
    .await;
    let ev = c.events_since(mark);
    assert!(
        damage_events(&ev, me)
            .iter()
            .any(|(_, st, _, _)| *st == skull_damage),
        "PRECONDITION: wither_skull DamageEvent present:\n{}",
        fmt_events(&ev)
    );
    // The WITHER effect row: amp 1, dur 200 (NORMAL), flags 14.
    let wither_fx = vanilla::mob_effect("wither");
    step_until(
        b,
        &c,
        mark,
        20,
        "WITHER UpdateMobEffect on the player",
        |ev| !effect_updates(ev, me, wither_fx).is_empty(),
    )
    .await;
    let ev = c.events_since(mark);
    let rows = effect_updates(&ev, me, wither_fx);
    assert!(
        rows.iter()
            .any(|(_, amp, dur, flags)| *amp == 1 && *dur == 200 && *flags == 14),
        "WITHER effect rows {:?} lack (amp 1, dur 200, flags 14) (NORMAL \
         10 s, 3-arg constructor):\n{}",
        rows,
        fmt_events(&ev)
    );
    // Positive cleanup + proof the effect was really attached: clear it.
    cmd(
        b,
        &c,
        "effect clear @s minecraft:wither",
        "commands.effect.clear.specific.success.single",
    )
    .await;
    step_until(b, &c, mark, 10, "RemoveMobEffect (wither)", |ev| {
        !effect_removals(ev, me, wither_fx).is_empty()
    })
    .await;
    assert!(
        !effect_removals(&c.events_since(mark), me, wither_fx).is_empty(),
        "PRECONDITION: the Wither effect was removable (it was attached)"
    );
    kill_wither(b, &c, w.uuid).await;
    c.assert_healthy();
}

/// VANILLA: `WitherBoss.addEffect` returns false UNCONDITIONALLY
/// (:515-517) — no effect of any kind can attach (and `canBeAffected`
/// :562-564 rejects WITHER on top). `/effect give` tracks the boolean:
/// `tracker.track(livingEntity, livingEntity.addEffect(...))`
/// (`server/commands/EffectCommands.java:86`) → a false result replies
/// `commands.effect.give.failed` (:29, :90) — the reply IS the immunity
/// observable. The client must see NO effect packet for the Wither. A
/// player-side give/clear in the SAME scenario is the positive control
/// proving the commands/decoder work.
/// PATH: setup(NIGHT_CREATIVE — no targeting, clean window) → summon →
/// `/effect give <wither> minecraft:poison 100 0` and
/// `... minecraft:wither 100 0` (both must reply FAILED) → step 20 ticks →
/// no effect packets for the Wither → give/clear poison on the player
/// (SUCCESS replies + packets observed).
/// EXPECT: both wither gives reply `commands.effect.give.failed`; zero
/// UpdateMobEffect/RemoveMobEffect for the Wither id in the window; ≥1
/// UpdateMobEffect (poison) and ≥1 RemoveMobEffect (poison) for the
/// player.
/// WHY: `addEffect` false is unconditional and the command tracks it
/// (EffectCommands.java:29,86,90); the player control uses the same
/// commands/decoder path with the success keys.
/// DETECTS: an effect that attaches to the Wither (packet or success
/// reply), a decoder that silently drops effect packets (the player
/// control would fail too).
/// LIMITS: the 20-tick window is sufficient — `addEffect` is checked at
/// application time, not per tick.
async fn sc_wither_cannot_be_affected_by_any_effect(b: &Backend) {
    let c = wither_setup(b, super::edge_spawn_support::Env::NIGHT_CREATIVE).await;
    let w = summon_wither(b, &c, [4.5, 65.0, 4.5]).await;
    let me = c.entity();
    let mark = c.mark();
    let poison = vanilla::mob_effect("poison");
    let wither_fx = vanilla::mob_effect("wither");
    cmd_reply_either(
        b,
        &c,
        &format!("effect give {} minecraft:poison 100 0", wither_sel()),
        "commands.effect.give.failed",
    )
    .await;
    cmd_reply_either(
        b,
        &c,
        &format!("effect give {} minecraft:wither 100 0", wither_sel()),
        "commands.effect.give.failed",
    )
    .await;
    b.tick(20).await;
    b.quiet().await;
    let ev = c.events_since(mark);
    let wither_rows: Vec<String> = effect_updates(&ev, w.id, poison)
        .iter()
        .chain(effect_updates(&ev, w.id, wither_fx).iter())
        .map(|(t, amp, dur, flags)| format!("update amp {amp} dur {dur} flags {flags} at {t}"))
        .chain(
            effect_removals(&ev, w.id, poison)
                .iter()
                .chain(effect_removals(&ev, w.id, wither_fx).iter())
                .map(|t| format!("removal at {t}")),
        )
        .collect();
    assert!(
        wither_rows.is_empty(),
        "effect packets for the Wither (addEffect is unconditionally \
         false, WitherBoss.java:515-517):\n{}\n{}",
        wither_rows.join(", "),
        fmt_events(&ev)
    );
    // Positive control: the same commands DO produce packets on the player.
    cmd(
        b,
        &c,
        "effect give @s minecraft:poison 5 0",
        "commands.effect.give.success.single",
    )
    .await;
    step_until(
        b,
        &c,
        mark,
        10,
        "player poison UpdateMobEffect (control)",
        |ev| !effect_updates(ev, me, poison).is_empty(),
    )
    .await;
    cmd(
        b,
        &c,
        "effect clear @s minecraft:poison",
        "commands.effect.clear.specific.success.single",
    )
    .await;
    step_until(
        b,
        &c,
        mark,
        10,
        "player poison RemoveMobEffect (control)",
        |ev| !effect_removals(ev, me, poison).is_empty(),
    )
    .await;
    kill_wither(b, &c, w.uuid).await;
    c.assert_healthy();
}

/// VANILLA: every successful hurt sets `destroyBlocksTick = 20`
/// (`WitherBoss.hurtServer` :478-480); 20 ticks later (:326-348) with
/// `MOB_GRIEFING` true (default) the Wither destroys every `canDestroy`
/// block (`!isAir && !WITHER_IMMUNE` — `wither_immune.json` = 15 blocks;
/// validator U10 F1 fold) in
/// the box `[x±(floor(bbWidth/2)+1), y..y+floor(bbHeight), z±same]` =
/// x±1, y..y+3, z±1 for the 0.9×3.5 Wither, via `level.destroyBlock`
/// (instant, no resistance check; `dropExtras = true` → one loot stack per
/// block — a stone block drops COBBLESTONE without silk touch,
/// `loot_table/blocks/stone.json`).
/// PATH: setup(NIGHT_CREATIVE) → summon at (4.5, 65, 4.5) → pin
/// `gamerule mob_griefing true` (explicit precondition) → place a
/// 12-stone cluster within radius ≤2.6 of the summon point (the Wither
/// may drift; the cluster covers the ±1 box at any drift ≤ ~2) →
/// `/damage <w> 50` (success) → step 45.
/// EXPECT: ≥3 ItemEntity drop AddEntities whose DATA_ITEM stack is
/// `cobblestone` (the stone-block loot without silk touch —
/// `loot_table/blocks/stone.json`).
/// The block-changed-packet leg is NOT asserted — INFRA observation: the
/// harness event log carried zero BlockUpdate packets for the 12
/// server-side destructions (drops in the same window decode fine);
/// recorded for the suite owner.
/// WHY: the box geometry, the 20-tick delay and the griefing gate are
/// literal source values; `destroyBlock(pos, true, ...)` drops and updates
/// each block unconditionally (canDestroy already passed).
/// DETECTS: missing hurt-triggered destruction, destruction without a
/// prior hurt, blocks outside the cluster being the only ones destroyed.
/// LIMITS: the exact destroyed-set is drift-bound (the Wither's box moves
/// with it) — only the count lower bound of 3 over a 12-stone cluster is
/// asserted; the `mob_griefing false` negative leg is not covered here
/// (the rule's semantics are pinned by the edge_goals2 slice); NoAI is NOT
/// usable to pin the Wither (it would skip `customServerAiStep`, the very
/// countdown under test — `Mob.java:813` runs it from `aiStep`).
async fn sc_wither_hurt_triggers_block_destruction(b: &Backend) {
    let c = wither_setup(b, super::edge_spawn_support::Env::NIGHT_CREATIVE).await;
    let w = summon_wither(b, &c, [4.5, 65.0, 4.5]).await;
    let stones: [[i32; 3]; 12] = [
        [3, 64, 4],
        [5, 64, 4],
        [4, 64, 3],
        [4, 64, 5],
        [3, 65, 3],
        [5, 65, 3],
        [3, 65, 5],
        [5, 65, 5],
        [4, 66, 3],
        [4, 66, 5],
        [3, 66, 4],
        [5, 66, 4],
    ];
    for pos in stones {
        cmd(
            b,
            &c,
            &format!("setblock {} {} {} minecraft:stone", pos[0], pos[1], pos[2]),
            "commands.setblock.success",
        )
        .await;
    }
    // Explicit griefing precondition (the destruction branch is gated on
    // it — `WitherBoss.java:328`; `GameRules.java:56` default true, pinned
    // explicitly so the world state cannot drift the result). The console
    // success line carries the SNAKE_CASE rule name ("Gamerule
    // mob_griefing is now: true") — multi-needle wait (gate-3 v3 ENV
    // lesson: the camelCase needle never matched).
    if let Backend::Stock(s) = b {
        let m = s.mark();
        s.command("gamerule mob_griefing true");
        s.wait_line(
            m,
            |l| l.contains("mob_griefing") || l.contains("amerule"),
            std::time::Duration::from_secs(30),
            "gamerule mob_griefing true",
        )
        .await;
    }
    let mark = c.mark();
    damage_wither_by_player(b, &c, 50.0, "commands.damage.success").await;
    b.tick(45).await;
    b.quiet().await;
    let ev = c.events_since(mark);
    // Primary observable (decode-independent): `destroyBlock(pos, true,
    // ...)` (`WitherBoss.java:340`) DROPS one stack per destroyed block →
    // ≥3 ItemEntity AddEntities whose DATA_ITEM stack is `stone`.
    // INFRA observation (gate-3 v4/v5, recorded for the suite owner): the
    // client event log carried ZERO BlockUpdate packets for the 12
    // server-side destructions in the window (while the same window shows
    // the 12 drops and command-path setblock BlockUpdates decode fine
    // elsewhere) — the block-changed leg is therefore NOT asserted; the
    // drops carry the contract.
    let items = added(&ev, "item");
    assert!(
        items.len() >= 3,
        "PRECONDITION: ≥3 stone drop ItemEntities from the hurt-triggered \
         destruction (got {}):\n{}",
        items.len(),
        fmt_events(&ev)
    );
    let stone_items: Vec<(u64, i32)> = items
        .iter()
        .map(|(t, id, _, _)| {
            let stacks = item_stacks(&ev, *id);
            // A STONE block drops COBBLESTONE without silk touch
            // (`unz/data/minecraft/loot_table/blocks/stone.json`:
            // alternatives — can_silk_touch → stone, else
            // survives_explosion → cobblestone; the Wither holds no tool,
            // and destroyBlock is not an explosion, so the second branch
            // lands).
            let is_stone = stacks
                .iter()
                .any(|(_, s)| s.name() == "cobblestone" && s.count >= 1);
            (*t, if is_stone { 1 } else { 0 })
        })
        .filter(|(_, is_stone)| *is_stone == 1)
        .collect();
    assert!(
        stone_items.len() >= 3,
        "PRECONDITION: ≥3 of the drops are cobblestone stacks (stone-block \
         loot without silk touch; got {} of {}):\n{}",
        stone_items.len(),
        items.len(),
        fmt_events(&ev)
    );
    // All air rows come from `events_since(mark)` — the mark taken AFTER
    // the stone placement and the hurt command, so every row is
    // post-hurt by construction (the 20-tick destroyBlocksTick phase is
    // inside the stepped window).
    kill_wither(b, &c, w.uuid).await;
    c.assert_healthy();
}

/// VANILLA: the blue-Wither (powered) projectile immunity
/// (`WitherBoss.hurtServer` :467-472): while `isPowered()` (health ≤
/// maxHealth/2 = 150, :547-549), damage whose DIRECT entity is an
/// `AbstractArrow` or `WindCharge` is rejected. A player-fired arrow IS an
/// AbstractArrow → rejected; a wither SKULL is NOT (it extends `Projectile`
/// directly — `AbstractHurtingProjectile.java:21`), so only arrows/wind
/// charges are covered here. CONTROL: an UNPOWERED Wither takes the arrow
/// (DamageEvent of type `arrow` + a health EntityData row) — the same bow,
/// the same firing sequence, proving the pipeline before the immunity leg.
/// PATH: setup(NIGHT_CREATIVE — the creative player is never targeted, no
/// volley interference) → summon A `{NoAI:1b,NoGravity:1b}` at (4.5, 65,
/// 4.5) and B at (4.5, 65, 9.5) (frozen: static targets, exact aim) →
/// `/damage <A> 250 by @s` (success; A health 50 ≤ 150 → powered) → equip
/// bow+arrows → fire at B (control): expect arrow AddEntity, DamageEvent
/// (arrow) for B, health EntityData row < 300 for B → fire at A: expect
/// arrow AddEntity aimed at A, NO DamageEvent for A and NO health
/// EntityData row for A in the window (health unchanged = no damage
/// applied; hurt events always ride an EntityData health row — gate-3 C4
/// evidence).
/// EXPECT: as derived.
/// WHY: the immunity gate, the powered threshold and the AbstractArrow
/// type check are literal source values; the frozen summon removes aim
/// variance (NoAI/NoGravity NBT via SummonCommand).
/// DETECTS: a powered Wither damaged by arrows, a missing control hit
/// (bow pipeline broken), arrows that never leave the bow.
/// LIMITS: the arrow's exact flight/impact packets are not asserted (the
/// gate rejects the hit BEFORE any impact observable — an immune arrow's
/// stop/discard behaviour is not source-pinned here); the 0.1%-class aim
/// variance is removed by freezing; the control's arrow damage amount is
/// RNG/enchant-bound (only "< 300" is asserted).
async fn sc_wither_powered_ignores_player_arrows(b: &Backend) {
    use super::edge_drops_support::inventory;
    use super::edge_spawn_support::OP;
    use crate::vanilla_likeness::harness::packets::out;
    let c = wither_setup(b, super::edge_spawn_support::Env::NIGHT_CREATIVE).await;
    let frozen = "{NoAI:1b,NoGravity:1b}";
    let a = summon_wither_n(b, &c, [4.5, 65.0, 4.5], frozen).await;
    let bw = summon_wither_n(b, &c, [4.5, 65.0, 9.5], frozen).await;
    // Power A down: 300 − 250 = 50 ≤ 150 → isPowered (WitherBoss:547-549).
    let dm = c.mark();
    cmd(
        b,
        &c,
        &format!(
            "damage {} 250 minecraft:generic by @s",
            format!("@e[type=minecraft:wither,limit=1,sort=nearest]")
        ),
        "commands.damage.success",
    )
    .await;
    let _ = dm;
    // Equip bow (held slot 0) + arrows.
    inventory(b, &c, OP, &[(0, "bow", 1), (1, "arrow", 64)]).await;
    let eye = [0.5, 64.0 + 1.62, 0.5];
    let arrow_type = damage_type_id(&c, "arrow");
    // ---- Control leg: the UNPOWERED Wither B takes the arrow.
    let (yaw, pitch) = aim_deg(eye, [4.5, 66.5, 9.5]);
    let cm = c.mark();
    c.send_all(vec![
        out::use_item(0, 1, yaw, pitch),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(20).await;
    c.send_all(vec![
        out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(40).await;
    let cev = c.events_since(cm);
    assert!(
        added(&cev, "arrow").len() >= 1,
        "PRECONDITION: the control shot spawned an arrow:\n{}",
        fmt_events(&cev)
    );
    assert!(
        damage_events(&cev, bw.id)
            .iter()
            .any(|(_, st, _, _)| *st == arrow_type),
        "PRECONDITION: the control arrow DAMAGED the unpowered Wither B \
         (type {}):\n{}",
        arrow_type,
        fmt_events(&cev)
    );
    // ---- Immunity leg: the POWERED Wither A rejects the arrow.
    let (yaw, pitch) = aim_deg(eye, [4.5, 66.5, 4.5]);
    let am = c.mark();
    c.send_all(vec![
        out::use_item(0, 2, yaw, pitch),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(20).await;
    c.send_all(vec![
        out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(40).await;
    let aev = c.events_since(am);
    assert!(
        added(&aev, "arrow").len() >= 1,
        "PRECONDITION: the immunity shot spawned an arrow aimed at the \
         powered Wither:\n{}",
        fmt_events(&aev)
    );
    let all_a = damage_events(&aev, a.id);
    let dmg_a: Vec<&(u64, i32, i32, i32)> = all_a.iter().collect();
    assert!(
        dmg_a.is_empty(),
        "the powered Wither took {} DamageEvent(s) from a player arrow \
         (WitherBoss.hurtServer:467-472 rejects AbstractArrow direct \
         damage while health ≤ 150):\n{}",
        dmg_a.len(),
        fmt_events(&aev)
    );
    // No health EntityData row for A in the window = no damage applied
    // (health changes always ride an EntityData row — gate-3 C4 evidence).
    let hp_rows: Vec<(u64, crate::vanilla_likeness::harness::packets::MetaValue)> = aev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == a.id => Some(
                values
                    .iter()
                    .map(|(_, v)| (e.tick, v.clone()))
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        })
        .flatten()
        .filter(|(_, v)| {
            matches!(
                v,
                crate::vanilla_likeness::harness::packets::MetaValue::Float(_)
            )
        })
        .collect();
    assert!(
        hp_rows.is_empty(),
        "health EntityData rows for the powered Wither during the arrow \
         window (damage applied despite the gate): {:?}\n{}",
        hp_rows,
        fmt_events(&aev)
    );
    kill_wither(b, &c, a.uuid).await;
    kill_wither(b, &c, bw.uuid).await;
    c.assert_healthy();
}

dual! {
    wither_charge_invulnerable_then_explodes / stock_wither_charge_invulnerable_then_explodes => sc_wither_charge_invulnerable_then_explodes();
    wither_charge_end_explosion_damages_a_nearby_player / stock_wither_charge_end_explosion_damages_a_nearby_player => sc_wither_charge_end_explosion_damages_a_nearby_player();
    wither_skull_volley_hits_player_with_wither_effect / stock_wither_skull_volley_hits_player_with_wither_effect => sc_wither_skull_volley_hits_player_with_wither_effect();
    wither_powered_ignores_player_arrows / stock_wither_powered_ignores_player_arrows => sc_wither_powered_ignores_player_arrows();
    wither_cannot_be_affected_by_any_effect / stock_wither_cannot_be_affected_by_any_effect => sc_wither_cannot_be_affected_by_any_effect();
    wither_hurt_triggers_block_destruction / stock_wither_hurt_triggers_block_destruction => sc_wither_hurt_triggers_block_destruction();
}
