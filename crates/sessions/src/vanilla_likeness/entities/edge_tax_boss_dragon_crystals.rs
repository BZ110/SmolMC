//! `entities::edge_tax_boss_dragon_crystals` — EndCrystal interactions
//! reachable in the flat overworld: the heal link (`checkCrystals` +1 HP
//! per 10 ticks while a crystal is the nearest within
//! `bbox.inflate(32)`), the out-of-range negative, and crystal destruction
//! (removal + 6.0-F power BLOCK explosion whose damage type is in
//! `ALWAYS_HURTS_ENDER_DRAGONS`, so the dragon takes body-scaled damage).
//! Status: **Awaiting validation**. Full feasibility trace, exclusions and
//! dedup in `edge_tax_boss_dragon_support.rs`.
//!
//! SmolMC note (UNMASK U11, base `0e4e320`): the dragon IS in the current
//! 39-kind `MobKind` roster (`replication/mobs.rs:123-126/:203`) and
//! `end_crystal` summons via `summoned()` (`commands/handlers.rs:1361-1363`),
//! so the old uniform `commands.summon.failed` setup mask is RETIRED: the
//! heal row runs its real assertions and stays DEFECT RED (the
//! `checkCrystals` heal mechanic is absent from SmolMC — grep-verified);
//! the out-of-range row is a U2 re-mask (CRYSTAL_FAR beyond the 48-block
//! harness tracking window) and the destruction row a U2 re-mask (the
//! EN_CRYSTAL `/damage`-targeting gap — `selector_mob` resolves MobKind
//! only). Both re-masks are stock no-ops; the stock witnesses carry the
//! contract for all three rows.

use super::edge_drops_support::{cmd, dual};
use super::edge_tax_boss_dragon_support::*;
use crate::vanilla_likeness::entities::edge_spawn_support::step_until;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Spec, fmt_events};

/// Crystal cell adjacent to CELL (2 blocks from the dragon centre — well
/// inside `getBoundingBox().inflate(32)` for the 16x8 dragon body,
/// `EntityTypes.java:215`).
const CRYSTAL_NEAR: [f64; 3] = [14.5, 64.0, 0.5];
/// Crystal cell 48 blocks from CELL: outside the scan AABB
/// (12.5 ± (8 + 32) = [-27.5, 52.5]) but inside the client view distance
/// (chunk loaded) so its AddEntity is observable.
const CRYSTAL_FAR: [f64; 3] = [60.5, 64.0, 0.5];

/// VANILLA: `EnderDragon.java:373-401` `checkCrystals` — `nearestCrystal`
/// re-scans with `random.nextInt(10) == 0` over
/// `getBoundingBox().inflate(32.0D)`; while `nearestCrystal != null &&
/// !nearestCrystal.isRemoved() && tickCount % 10 == 0 && health <
/// maxHealth` → `setHealth(health + 1.0F)`.
/// `EndCrystal.tick` (`EndCrystal.java:53-67`) places fire ONLY with a
/// non-null `getDragonFight()` (overworld: none — excluded).
/// PATH: summon dragon at CELL; `/damage 40 minecraft:mob_attack by @s` →
/// body 40/4+1 = 11.0 → health 189.0 (< 200, positive precondition);
/// `/summon minecraft:end_crystal` at CRYSTAL_NEAR; bounded ticks until
/// healing is observed.
/// EXPECT: health rows after the damage all differ from the previous by
/// EXACTLY +1.0 (heal step), at least two of them observed.
/// WHY: heal is `+1.0F` on `tickCount % 10 == 0` boundaries; every increase
/// is one heal (no other healing source exists in the overworld slice).
/// The 10%/tick discovery RNG is absorbed by the bounded wait (200 ticks
/// → P(miss) = 0.9^200 ≈ 5e-10) and the +1.0-step invariant is seed-proof.
/// DETECTS: wrong heal step (e.g. continuous regen), heal without a
/// crystal, heal beyond max health, scan radius errors (would show as no
/// heal — covered by the out-of-range negative).
/// LIMITS: discovery latency is RNG-bounded, not tick-exact; the fire-block
/// branch of `EndCrystal.tick` is End-only (excluded, cited above).
async fn sc_dragon_crystal_heals_1_per_10_ticks(b: &Backend) {
    let c = dragon_setup(b).await;
    let d = summon(b, &c, "ender_dragon", CELL).await;
    let mark = c.mark();
    damage_by_player(b, &c, &dragon_sel(), 40.0).await;
    let ev0 = c.events_since(mark);
    let h0 = health_rows(&ev0, d.id);
    assert_eq!(
        h0.iter().map(|(_, h)| *h).collect::<Vec<_>>(),
        vec![189.0f32],
        "precondition: damaged to 189.0 before the crystal:\n{}",
        fmt_events(&ev0)
    );

    let crystal = summon(b, &c, "end_crystal", CRYSTAL_NEAR).await;
    let mark2 = c.mark();
    // Bounded wait: at least two heal rows above the precondition.
    step_until(b, &c, mark2, 200, "crystal heal rows", |ev| {
        health_rows(ev, d.id)
            .iter()
            .filter(|(_, h)| *h > 189.0)
            .count()
            >= 2
    })
    .await;
    let ev = c.events_since(mark2);
    let rows = health_rows(&ev, d.id);
    assert!(
        rows.len() >= 2,
        "expected >= 2 heal rows:\n{}",
        fmt_events(&ev)
    );
    let mut wrong = Vec::new();
    let mut prev = 189.0f32;
    for (t, h) in &rows {
        if (*h - prev) != 1.0 {
            wrong.push(format!("tick {t}: {prev} -> {h}"));
        }
        prev = *h;
    }
    assert!(
        wrong.is_empty(),
        "heal rows must step by exactly +1.0: {wrong:?}\n{}",
        fmt_events(&ev)
    );
    // The crystal must still exist (it was not destroyed).
    assert!(
        remove_ticks(&ev, crystal.id).is_empty(),
        "crystal removed during the heal window:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: same scan radius — `getEntitiesOfClass(EndCrystal.class,
/// bbox.inflate(32.0D))` (`EnderDragon.java:382-383`): a crystal whose AABB
/// does not intersect the inflated dragon bbox is never found, so no heal
/// rows ever appear (deterministic — NOT RNG-dependent: the scan simply
/// cannot see it).
/// PATH: dragon at CELL damaged to 189.0 (positive precondition); crystal
/// summoned at CRYSTAL_FAR (48 blocks — outside [-27.5, 52.5]); 200
/// bounded ticks.
/// EXPECT: zero health rows above 189.0 in the window; the crystal AddEntity
/// proves the trigger (a crystal exists and is tracked).
/// WHY: 12.5 + 8 (half body width) + 32 (inflate) = 52.5 < 60.5 - 1 (crystal
/// half-width) → disjoint AABBs.
/// DETECTS: an unbounded/wrong scan radius (would show as healing), or a
/// heal that ignores the crystal requirement entirely.
/// LIMITS: single crystal; multi-crystal nearest-selection (`:384-398`) is
/// RNG-order dependent and excluded.
async fn sc_dragon_crystal_out_of_range_no_heal(b: &Backend) {
    // U2 re-mask (UNMASK U11): CRYSTAL_FAR 60.5 exceeds the 48-block
    // harness tracking window — the crystal AddEntity (the row's positive
    // trigger) never pairs on SmolMC; setup-blocked, stock carries it.
    require_dragon_far_tracking_window(b, "out-of-range negative (CRYSTAL_FAR)");
    let c = dragon_setup(b).await;
    let d = summon(b, &c, "ender_dragon", CELL).await;
    let mark = c.mark();
    damage_by_player(b, &c, &dragon_sel(), 40.0).await;
    let ev0 = c.events_since(mark);
    assert!(
        health_rows(&ev0, d.id).iter().any(|(_, h)| *h == 189.0),
        "precondition damage missing:\n{}",
        fmt_events(&ev0)
    );

    let crystal = summon(b, &c, "end_crystal", CRYSTAL_FAR).await;
    let ev_add = c.events_since(mark);
    assert!(
        added_of(&ev_add, "end_crystal")
            .iter()
            .any(|(_, id, _, _)| *id == crystal.id),
        "far crystal AddEntity missing (trigger not established):\n{}",
        fmt_events(&ev_add)
    );

    let mark2 = c.mark();
    b.tick(200).await;
    let ev = c.events_since(mark2);
    let healed: Vec<(u64, f32)> = health_rows(&ev, d.id)
        .into_iter()
        .filter(|(_, h)| *h > 189.0)
        .collect();
    assert!(
        healed.is_empty(),
        "out-of-range crystal healed the dragon ({healed:?}) — scan radius \
         must be bbox.inflate(32):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `EndCrystal.hurtServer` (`EndCrystal.java:87-105`): a
/// non-dragon, non-invulnerable source removes the crystal and explodes
/// `(6.0F, false, ExplosionInteraction.BLOCK)` (the source here is
/// `generic()` — not IS_EXPLOSION, so the explosion fires);
/// `onDestroyedBy` (`:126-133`) forwards to the fight ONLY (null in the
/// overworld → `EnderDragon.onCrystalDestroyed` head-damage `:901-916` is
/// End-only, excluded). The explosion's damage type `minecraft:explosion`
/// is in `#minecraft:is_explosion` ⊆ `always_hurts_ender_dragons`
/// (`data/minecraft/tags/damage_type/always_hurts_ender_dragons.json`,
/// `.../is_explosion.json`) → `EnderDragon.hurt:496` gate passes →
/// body-scaled damage (`:489-491`), applied through
/// `LivingEntity.hurtServer` (`tookFullDamage` true on a clean cooldown →
/// `broadcastDamageEvent`, `LivingEntity.java:1311-1318`).
/// PATH: dragon at CELL at FULL health (no prior damage — see WHY);
/// crystal at CRYSTAL_NEAR (2 blocks); `/damage
/// @e[type=minecraft:end_crystal,limit=1] 1` (generic, no `by`) → crystal
/// removed + explosion.
/// EXPECT: crystal RemoveEntities; within a bounded window the dragon's
/// health drops STRICTLY below 200.0 WITH a DamageEvent for the dragon,
/// and NO phase-4 row (blast damage body-scaled is bounded ≈ 17.3 < 50 →
/// stays HOVERING).
/// WHY: an earlier draft damaged the dragon first (/damage 40 →
/// lastHurt 11.0, cooldown 20); the explosion's body-scaled amount
/// (≈ 17.29 at 2 blocks, exposure 1: `(pow²+pow)/2*7*12+1` with
/// `pow = (1-2/12)` ≈ 65.17 raw → 65.17/4+1) then exceeded lastHurt and
/// took the cooldown DIFF branch (`LivingEntity.java:1293-1300`: applies
/// `damage - lastHurt`, `tookFullDamage = false` → NO DamageEvent; gate-3
/// observed exactly 189 − 6.29167 = 182.70833). Removing the prior damage
/// makes the GATE + event contract cleanly observable on a fresh cooldown.
/// The exact explosion float chain (sqrt/pow ray-trace exposure) is not
/// asserted — strict decrease + bounded < 50 are the derivable contract.
/// The player sits 14 blocks from the blast (> the 12-block
/// `size * 2` impact bound) → `assert_healthy` stays valid.
/// DETECTS: crystal surviving damage, missing explosion damage to the
/// dragon (gate bug), a spurious TAKEOFF from the blast.
/// LIMITS: block destruction from the BLOCK interaction is not asserted
/// (terrain noise); the End-only `onCrystalDestroyed` path is excluded;
/// the explosion knockback rides `pushFromExplosion`
/// (`ServerExplosion.java:208-211`), which the `EnderDragon.knockback`
/// override (`:532-537`) does NOT intercept — not asserted here.
async fn sc_dragon_crystal_destruction_explodes_and_hurts_dragon(b: &Backend) {
    // U2 re-mask (UNMASK U11, EN_CRYSTAL gap): SmolMC's `/damage` mob
    // targeting resolves MobKind only — a crystal is not targetable —
    // so the row's action is not issuable; setup-blocked, stock carries it.
    require_crystal_damage_targeting(b, "destruction explosion");
    let c = dragon_setup(b).await;
    let d = summon(b, &c, "ender_dragon", CELL).await;

    let crystal = summon(b, &c, "end_crystal", CRYSTAL_NEAR).await;
    let mark2 = c.mark();
    cmd(
        b,
        &c,
        "damage @e[type=minecraft:end_crystal,limit=1] 1",
        "commands.damage.success",
    )
    .await;
    // Bounded window for the explosion damage + removal.
    step_until(b, &c, mark2, 20, "crystal removal after damage", |ev| {
        !remove_ticks(ev, crystal.id).is_empty()
    })
    .await;
    let ev = c.events_since(mark2);

    assert!(
        !remove_ticks(&ev, crystal.id).is_empty(),
        "crystal survived /damage (hurtServer must remove + explode):\n{}",
        fmt_events(&ev)
    );
    let dmg_events: Vec<(u64, i32)> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::DamageEvent {
                id, source_type, ..
            } if *id == d.id => Some((e.tick, *source_type)),
            _ => None,
        })
        .collect();
    assert!(
        !dmg_events.is_empty(),
        "no DamageEvent for the dragon from the crystal explosion (the \
         explosion type must pass ALWAYS_HURTS_ENDER_DRAGONS):\n{}",
        fmt_events(&ev)
    );
    let health: Vec<(u64, f32)> = health_rows(&ev, d.id);
    assert!(
        health.iter().any(|(_, h)| *h < MAX_HEALTH),
        "dragon health did not drop below {} after the blast (rows \
         {health:?}):\n{}",
        MAX_HEALTH,
        fmt_events(&ev)
    );
    let phases: Vec<i32> = phase_rows(&ev, d.id).iter().map(|(_, p)| *p).collect();
    assert!(
        !phases.contains(&PHASE_TAKEOFF),
        "blast damage (body-scaled <= ~17.3) must not reach the 50.0 \
         sitting threshold, phases {phases:?}:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

dual! {
    dragon_crystal_heals_1_per_10_ticks / stock_dragon_crystal_heals_1_per_10_ticks => sc_dragon_crystal_heals_1_per_10_ticks();
    dragon_crystal_out_of_range_no_heal / stock_dragon_crystal_out_of_range_no_heal => sc_dragon_crystal_out_of_range_no_heal();
    dragon_crystal_destruction_explodes_and_hurts_dragon / stock_dragon_crystal_destruction_explodes_and_hurts_dragon => sc_dragon_crystal_destruction_explodes_and_hurts_dragon();
}
