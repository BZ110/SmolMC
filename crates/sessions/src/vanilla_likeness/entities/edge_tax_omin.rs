//! `edge_tax_omin` — OminousItemSpawner laws (REMAINDER cluster). Every row
//! is a stock-only witness under the uniform ENT-edge_remn-01 mask
//! (`edge_tax_remn_support::require_remn_surface`). Status: AWAITING VALIDATION.
//!
//! Wire-index inventory, D-ledger (R-D1..R-D4) and exclusion mechanism wording
//! live in `edge_tax_remn_support.rs`. The index chain here: OminousItemSpawner
//! extends Entity DIRECTLY (`OminousItemSpawner.java:25`) → DATA_ITEM = **8**
//! (`:31`), probe-gated (gate-3 stock rows are the probe).

use super::edge_ai_goals2_support::level_events_full;
use super::edge_breed_support::steps;
use super::edge_drops_support::added;
use super::edge_drops_support::dual;
use super::edge_phys_support::GROUND;
use super::edge_tame2_support::{rig, summon_wait_trim};
use super::edge_tax_remn_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::vanilla;

/// The `Cb::DamageEvent` rows of victim `id` as (tick, source_type, cause,
/// direct).
fn damage_rows(
    ev: &[crate::vanilla_likeness::harness::Event],
    id: i32,
) -> Vec<(u64, i32, i32, i32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::DamageEvent {
                id: d,
                source_type,
                cause,
                direct,
                ..
            } if *d == id => Some((e.tick, *source_type, *cause, *direct)),
            _ => None,
        })
        .collect()
}

/// VANILLA: `OminousItemSpawner.java:61-71` `tickServer` — `tickCount >= N`
/// fires `spawnItem` + `kill`; a BARE summon has N=0 (`:127`
/// `getLongOr("spawn_item_after_ticks", 0L)`), so on the FIRST server tick
/// (tickCount=1 — `Entity.commonTick:552` `++tickCount` before `tick`; an
/// entity added between ticks first ticks the NEXT tick, bat B-D3) the
/// `>=` branch fires immediately. `spawnItem` (`:80-104`) with the default
/// EMPTY item (`:121`) is a no-op (`:86`), then `kill` (`:68`) removes the
/// entity. The about-to-spawn sound (`:62`, equality `tickCount == N-36`) can
/// NEVER fire for N=0 (target −36 < first tickCount 1).
/// PATH: `/summon minecraft:ominous_item_spawner <pos>` (no NBT) at T; window
///   2 ticks.
/// EXPECT: AddEntity at T; RemoveEntities names the spawner at T+1; ZERO
///   sounds, ZERO ItemEntity, ZERO level events, ZERO idx-8 meta rows window-
///   wide (pairing omits the default EMPTY — `ServerEntity.java:97`; the
///   `setItem(EMPTY)` is reference-equal → not dirty).
/// WHY: R-D4 — N=0 default + tickCount>=1 makes the first tick the kill tick;
///   the −36 sound target is unreachable.
/// DETECTS: a spawner that survives its first tick, a bare summon that drops
///   an item / emits the about-to-spawn sound, a wrong DATA_ITEM index.
/// LIMITS: single-entity scene (global sound capture — zero sounds is exact);
///   the trial-spawner BLOCK producer (`TrialSpawnerState.java:157-177`) is a
///   separate family, cited not exercised.
async fn sc_omin_bare_first_tick_kill(b: &Backend) {
    require_remn_surface(b, "bare first-tick kill");
    let c = rig(b, "OminBare", [10.5, GROUND, 10.5]).await;
    let m = c.mark();
    let (t, id, _, _) = summon_wait_trim(
        b,
        &c,
        "ominous_item_spawner",
        [10.5, GROUND + 0.5, 10.5],
        "",
    )
    .await;
    steps(b, 2).await;
    b.quiet().await;
    let ev = c.events_since(m);
    // The kill: RemoveEntities names the spawner at T+1.
    let removed: Vec<u64> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::RemoveEntities { ids } if ids.contains(&id) => Some(e.tick),
            _ => None,
        })
        .collect();
    assert_eq!(
        removed,
        vec![t + 1],
        "vanilla: a bare ominous_item_spawner (N=0) is killed on its FIRST \
         server tick (tickCount=1 >= 0 — OminousItemSpawner.java:66-68): \
         RemoveEntities at T+1, got {removed:?} (T={t}):\n{}",
        fmt_events(&ev)
    );
    // Zero drops, zero sounds, zero level events, zero idx-8 rows.
    let item_ty = vanilla::entity_type("item");
    assert!(
        added(&ev, item_ty).is_empty(),
        "vanilla: the EMPTY-item spawnItem is a no-op (OminousItemSpawner.\
         java:86) — ZERO ItemEntity:\n{}",
        fmt_events(&ev)
    );
    assert!(
        sounds_named(&ev, SND_OMINOUSABOUT).is_empty(),
        "vanilla: N=0 makes the about-to-spawn sound unreachable (target \
         -36 < tickCount 1 — :62):\n{}",
        fmt_events(&ev)
    );
    assert!(
        level_events_full(&ev, EV_TRIAL_SPAWN).is_empty(),
        "vanilla: no spawn → no 3021 level event (OminousItemSpawner.java:99):\n{}",
        fmt_events(&ev)
    );
    assert!(
        meta_rows(&ev, id, OM_ITEM).is_empty(),
        "vanilla: the default EMPTY item never pairs (ServerEntity.java:97; \
         setItem(EMPTY) is reference-equal → not dirty):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `OminousItemSpawner.java:61-71` — with N=100 the about-to-spawn
/// sound fires on EXACT equality `tickCount == N-36 = 64` (`:62`,
/// `level.playSound(null, blockPosition, TRIAL_SPAWNER_ABOUT_TO_SPAWN_ITEM,
/// NEUTRAL)` — `SoundEvents.java:810`), and at `tickCount >= N = 100`
/// `spawnItem` (`:80-104`) adds an ItemEntity of the NBT item, fires
/// `levelEvent(3021, blockPosition, 1)` (`:99` — `LevelEvent.java:101`
/// PARTICLES_TRIAL_SPAWNER_SPAWN_ITEM) and `kill` removes the spawner. The
/// NBT item is applied via `readAdditionalSaveData` (`:125-128`: `item`
/// ItemStack.CODEC + `spawn_item_after_ticks` long) and pairs at AddEntity
/// (DATA_ITEM=8 non-default → dirty).
/// PATH: `/summon minecraft:ominous_item_spawner <pos>
///   {item:{id:"minecraft:golden_apple"},spawn_item_after_ticks:100L}` at T;
///   window 101 ticks.
/// EXPECT: idx-8 pairs Stack(golden_apple) on the spawner at T; EXACTLY ONE
///   about-to-spawn sound at T+64 at the spawner block pos (NEUTRAL); at T+100
///   an ItemEntity(golden_apple) + level event 3021 data 1 at the block pos +
///   RemoveEntities(spawner).
/// WHY: R-D4 — tickCount=k rides absolute tick T+k; the sound is a single-tick
///   equality, the spawn is `>=` (first true at exactly 100).
/// DETECTS: an off-by-one on the −36 lead, a spawn that fires early/late, a
///   missing 3021, a wrong item.
/// LIMITS: single-entity scene (sound attribution by position); the dispense
///   power/uncertainty of a ProjectileItem (OQ-3) is not exercised (golden
///   apple is a plain ItemEntity); the trial-spawner block flow is a separate
///   family.
async fn sc_omin_nbt_timing_law(b: &Backend) {
    require_remn_surface(b, "NBT timing law");
    let c = rig(b, "OminNbt", [20.5, GROUND, 20.5]).await;
    let m = c.mark();
    let (t, id, _, _) = summon_wait_trim(
        b,
        &c,
        "ominous_item_spawner",
        [20.5, GROUND + 0.5, 20.5],
        "{item:{id:\"minecraft:golden_apple\"},spawn_item_after_ticks:100L}",
    )
    .await;
    steps(b, 101).await;
    b.quiet().await;
    let ev = c.events_since(m);
    let block = [20, 64, 20];
    // The spawner pairs its non-default item at AddEntity.
    assert!(
        meta_rows(&ev, id, OM_ITEM)
            .iter()
            .any(|(tk, v)| *tk == t
                && matches!(v, MetaValue::Stack(s) if s.name() == "golden_apple")),
        "vanilla: the NBT item pairs at DATA_ITEM=8 on the spawner at T \
         (OminousItemSpawner.java:31/:126):\n{}",
        fmt_events(&ev)
    );
    // Exactly one about-to-spawn sound at T+64, at the spawner block pos.
    // R-D5: the BlockPos sound path converts to the block CENTER
    // (Level.java:364-365) and the packet writes `(int)(center * 8.0)`
    // (ClientboundSoundPacket.java:27-29, LOCATION_ACCURACY 8.0) — the
    // wire pos of a block sound is `block*8+4` per axis.
    let snd = sounds_named(&ev, SND_OMINOUSABOUT);
    assert_eq!(
        snd.len(),
        1,
        "vanilla: EXACTLY ONE about-to-spawn sound (equality tickCount==64 — \
         :62), got {}:\n{}",
        snd.len(),
        fmt_events(&ev)
    );
    assert!(
        matches!(&snd[0].1, Cb::Sound { pos, .. } if *pos == [block[0] * 8 + 4, block[1] * 8 + 4, block[2] * 8 + 4]),
        "vanilla: the sound rides the spawner block pos — wire = \
         (block+0.5)*8 (R-D5 — ClientboundSoundPacket.java:27-29):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        snd[0].0,
        t + 64,
        "vanilla: the sound fires at tickCount 64 = T+64 (R-D4):\n{}",
        fmt_events(&ev)
    );
    // At T+100: ItemEntity(golden_apple) + 3021 + RemoveEntities.
    let item_ty = vanilla::entity_type("item");
    let items = added(&ev, item_ty);
    assert_eq!(
        items.len(),
        1,
        "vanilla: exactly one ItemEntity at tickCount>=100 (:66/:95):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        items[0].0,
        t + 100,
        "vanilla: the item spawns at tickCount 100 = T+100 (R-D4):\n{}",
        fmt_events(&ev)
    );
    let ev3021 = level_events_full(&ev, EV_TRIAL_SPAWN);
    assert_eq!(
        ev3021.len(),
        1,
        "vanilla: exactly one 3021 level event (:99):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        (ev3021[0].0, ev3021[0].2, ev3021[0].3),
        (t + 100, block, 1),
        "vanilla: 3021 data 1 at the block pos at T+100:\n{}",
        fmt_events(&ev)
    );
    let removed: Vec<u64> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::RemoveEntities { ids } if ids.contains(&id) => Some(e.tick),
            _ => None,
        })
        .collect();
    assert_eq!(
        removed,
        vec![t + 100],
        "vanilla: the spawner is killed at tickCount>=100 (:68):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `OminousItemSpawner.java:61-71` boundary matrix — the sound is an
/// EXACT equality `tickCount == N-36` (`:62`) and the spawn is `tickCount >= N`
/// (`:66`), with tickCount starting at 1 (R-D4). N=37 → sound at tickCount 1;
/// N=36 → target 0 UNREACHABLE (tickCount>=1), spawn at 36; N=1 → spawn at
/// tickCount 1, no sound (target −35).
/// PATH: three bare spawners (only `spawn_item_after_ticks`) ≥8 blocks apart at
///   T; window 40 ticks.
/// EXPECT: exactly ONE about-to-spawn sound, at A's block pos, at T+1; ZERO
///   sounds at B/C; RemoveEntities: C at T+1, B at T+36, A at T+37.
/// WHY: the below/at/above boundary pins the equality-vs->= split and the
///   unreachable-target negative (B).
/// DETECTS: a sound that fires on the wrong tick, a spawn at the wrong tick, a
///   sound for an unreachable target.
/// LIMITS: three-entity scene — sounds attributed strictly by block pos (global
///   capture); positions ≥8 apart so the 3021/sound blocks are distinct.
async fn sc_omin_boundary_matrix(b: &Backend) {
    require_remn_surface(b, "boundary matrix");
    // The rig sits 2 blocks from A: the sound broadcast only reaches the
    // player within the event range (~16, PlayerList.broadcast) — probe-red
    // 1 of this family (the first stock run had the rig 16.5 blocks out and
    // A's T+1 sound never arrived).
    let c = rig(b, "OminBnd", [30.5, GROUND, 32.5]).await;
    let m = c.mark();
    let (t, id_a, _, _) = summon_wait_trim(
        b,
        &c,
        "ominous_item_spawner",
        [30.5, GROUND + 0.5, 30.5],
        "{spawn_item_after_ticks:37L}",
    )
    .await;
    let (_, id_b, _, _) = summon_wait_trim(
        b,
        &c,
        "ominous_item_spawner",
        [38.5, GROUND + 0.5, 38.5],
        "{spawn_item_after_ticks:36L}",
    )
    .await;
    let (_, id_c, _, _) = summon_wait_trim(
        b,
        &c,
        "ominous_item_spawner",
        [46.5, GROUND + 0.5, 46.5],
        "{spawn_item_after_ticks:1L}",
    )
    .await;
    steps(b, 40).await;
    b.quiet().await;
    let ev = c.events_since(m);
    // Exactly one sound, at A's block, at T+1.
    let snd = sounds_named(&ev, SND_OMINOUSABOUT);
    assert_eq!(
        snd.len(),
        1,
        "vanilla: only A (N=37, target tickCount 1) emits the sound; B (N=36, \
         target 0) and C (N=1, target -35) never do (:62):\n{}",
        fmt_events(&ev)
    );
    assert!(
        matches!(&snd[0].1, Cb::Sound { pos, .. } if *pos == [30 * 8 + 4, 64 * 8 + 4, 30 * 8 + 4])
            && snd[0].0 == t + 1,
        "vanilla: the one sound is A's at T+1, block [30,64,30] (wire \
         (block+0.5)*8 — R-D5):\n{}",
        fmt_events(&ev)
    );
    // RemoveEntities per spawner at the right tick.
    for (id, want_tick, label) in [
        (id_c, t + 1, "C (N=1)"),
        (id_b, t + 36, "B (N=36)"),
        (id_a, t + 37, "A (N=37)"),
    ] {
        let removed: Vec<u64> = ev
            .iter()
            .filter_map(|e| match &e.pkt {
                Cb::RemoveEntities { ids } if ids.contains(&id) => Some(e.tick),
                _ => None,
            })
            .collect();
        assert_eq!(
            removed,
            vec![want_tick],
            "vanilla: {label} is killed at tickCount>=N (R-D4):\n{}",
            fmt_events(&ev)
        );
    }
    c.assert_healthy();
}

/// VANILLA: `OminousItemSpawner.java:187-189` `hurtServer` is `final return
/// false` — the spawner NEVER takes damage and is never removed by an attack.
/// A LivingEntity twin (mannequin — `DefaultAttributes.java:100` MANNEQUIN →
/// createLivingAttributes, MAX_HEALTH 20) DOES take the same attack
/// (`LivingEntity.hurt` → `broadcastDamageEvent` `:1317`), proving the attack
/// mechanism fired in-scene.
/// PATH: summon a spawner (N=100000 — no spawn in-window) at [12.5,64.5,12.5]
///   + a mannequin twin at [16.5,64,16.5], player at [14.5,64,14.5] (2.83
///   from both — inside the 3.0 range); `b.tick(2)` (same-tick punch
///   targeting trap) then `out::attack` each.
/// EXPECT: the spawner gets ZERO DamageEvents, ZERO RemoveEntities; the
///   mannequin gets a DamageEvent (positive control).
/// WHY: the invulnerability negative carries a positive in-scenario control
///   (AUTHORING §6): the mannequin's DamageEvent proves the attack path works.
/// DETECTS: an attack that damages/removes the spawner, a missing invulnerability
///   override.
/// LIMITS: the mannequin is the twin because it is in this cluster (a Mob twin
///   would also work); reach/LOS is the flat open air between player and twins.
async fn sc_omin_attack_invulnerable(b: &Backend) {
    require_remn_surface(b, "attack invulnerability");
    // Geometry: the player is 2.83 blocks from BOTH twins (inside the 3.0
    // interaction range) — probe-red #2 of this family (the first stock run
    // had the mannequin twin 8 blocks out, so the positive control never
    // fired). The twins are 5.66 apart — no interference.
    let c = rig(b, "OminInv", [14.5, GROUND, 14.5]).await;
    let m = c.mark();
    let (_, id_spawn, _, _) = summon_wait_trim(
        b,
        &c,
        "ominous_item_spawner",
        [12.5, GROUND + 0.5, 12.5],
        "{spawn_item_after_ticks:100000L}",
    )
    .await;
    let (_, id_mann, _, _) = summon_wait_trim(b, &c, "mannequin", [16.5, GROUND, 16.5], "").await;
    steps(b, 2).await; // settle the summons (same-tick punch targeting trap)
    c.send(out::attack(id_spawn));
    c.send(out::attack(id_mann));
    steps(b, 2).await;
    b.quiet().await;
    let ev = c.events_since(m);
    // Negative: the spawner is untouched.
    assert!(
        damage_rows(&ev, id_spawn).is_empty(),
        "vanilla: hurtServer is final false (OminousItemSpawner.java:187-189) \
         — the punch deals ZERO damage:\n{}",
        fmt_events(&ev)
    );
    let removed_spawn: Vec<_> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::RemoveEntities { ids } if ids.contains(&id_spawn) => Some(e.tick),
            _ => None,
        })
        .collect();
    assert!(
        removed_spawn.is_empty(),
        "vanilla: the attack never removes the spawner:\n{}",
        fmt_events(&ev)
    );
    // Positive control: the mannequin twin IS damaged by the same attack path.
    assert!(
        !damage_rows(&ev, id_mann).is_empty(),
        "vanilla: the mannequin twin takes the punch (LivingEntity.hurt → \
         broadcastDamageEvent :1317) — proves the attack mechanism fired:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

dual! {
    omin_bare_first_tick_kill / stock_omin_bare_first_tick_kill => sc_omin_bare_first_tick_kill();
    omin_nbt_timing_law / stock_omin_nbt_timing_law => sc_omin_nbt_timing_law();
    omin_boundary_matrix / stock_omin_boundary_matrix => sc_omin_boundary_matrix();
    omin_attack_invulnerable / stock_omin_attack_invulnerable => sc_omin_attack_invulnerable();
}
