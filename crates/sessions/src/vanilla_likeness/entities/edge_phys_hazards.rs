//! Environmental hazards for non-player entities, end to end (`edge_phys`
//! slice): fire ticks and the on-fire flag, water extinguishing, lava,
//! drowning with the air-supply metadata, powder-snow freezing with the
//! ticks-frozen metadata, suffocation, the void, undead sun burning with
//! helmets, and mob-on-mob cramming. Status: AWAITING INDEPENDENT VALIDATION.
//!
//! TICK MODEL (both backends): a `/summon` AddEntity arrives before the new
//! entity's first tick, and its k-th tick is the k-th server tick after it
//! (stock: console commands run after the level tick of a frozen tick; the
//! next `tick step` is the first entity tick). Packets a tick sends
//! immediately (DamageEvent, EntityEvent, RemoveEntities, Explode) carry
//! that tick; entity data dirtied in tick k is sent by the following
//! `ChunkMap.tick` (stock: a frozen tick before the next step, so it is
//! stamped k as well). Times below are relative to the AddEntity stamp.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/level/ServerLevel.java` `tickNonPassenger` (`++tickCount` before
//!   `tick`), `tick` (entities after `ChunkSource.tick`).
//! - `world/entity/Entity.java` `baseTick` (fire: `remainingFireTicks % 20 ==
//!   0 && !isInLava()` → `hurtServer(onFire(), 1)`, then decrement; the
//!   on-fire shared flag is `remainingFireTicks > 0`; `checkBelowWorld`:
//!   `getY() < minY - 64` → `onBelowWorld`, which discards plain entities),
//!   `lavaIgnite` / `lavaHurt` (`igniteForSeconds(15)`, `hurtServer(lava(),
//!   4)`), "Fire" / "Air" NBT.
//! - `world/entity/LivingEntity.java` `baseTick` (`isInWall()` →
//!   `hurtServer(inWall(), 1)`; eye in water → `decreaseAirSupply` (−1), at
//!   ≤ −20: `setAirSupply(0)`, EntityEvent 67, `hurtServer(drown(), 2)`;
//!   `damageCooldownTime` decrement), `hurtServer` (`damageCooldownTime >
//!   10` and damage ≤ lastHurt → rejected), `aiStep` (`applyEffectsFromBlocks`,
//!   freezing: −2 when not in powder snow, `tickCount % 40 == 0 &&
//!   isFullyFrozen()` → `hurtServer(freeze(), 1)`; `pushEntities`),
//!   `onBelowWorld` (`hurt(fellOutOfWorld(), 4)`), `pushEntities`.
//! - `world/entity/InsideBlockEffectType.java` FREEZE (`ticksFrozen + 1`,
//!   capped at `getTicksRequiredToFreeze()` = 140), EXTINGUISH;
//!   `world/level/material/{LavaFluid,WaterFluid}.java` `entityInside`;
//!   `world/level/block/PowderSnowBlock.java` `entityInside`.
//! - `world/entity/Mob.java` `aiStep` → `burnUndead` (`isSunBurnTick`: a
//!   helmet takes `hurtAndBreak(random.nextInt(2))` instead of the mob
//!   igniting), `world/item/equipment/{ArmorType,ArmorMaterials}.java`
//!   (leather helmet durability 11 × 5 = 55).
//! - `world/entity/item/{ItemEntity,PrimedTnt}.java` `tick` (ItemEntity calls
//!   `super.tick()` → `baseTick`; PrimedTnt does not, so it never checks the
//!   void).
//! - `data/minecraft/tags/damage_type/bypasses_cooldown.json` (empty: every
//!   hazard here respects the 10-tick cooldown).
use super::edge_phys_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Event};

/// `{NoAI:1b}` mob (no travel: it stays exactly where summoned).
const STILL: &str = "{NoAI:1b,OnGround:1b,PersistenceRequired:1b}";

/// Ticks of `hit_ticks` relative to the AddEntity stamp of `id`.
fn rel_hits(w: &Client, ev: &[Event], id: i32, name: &str) -> Vec<u64> {
    let t0 = added_at(ev, id).expect("AddEntity in the window");
    hit_ticks(w, ev, id, name)
        .into_iter()
        .map(|t| t - t0)
        .collect()
}

/// Summons `kind` with `nbt`, then advances `bulk` ticks in one contiguous
/// run and `exact` more ticks one at a time; returns (id, events).
async fn run(
    b: &Backend,
    w: &Client,
    kind: &str,
    pos: [f64; 3],
    nbt: &str,
    bulk: u64,
    exact: u64,
) -> (i32, Vec<Event>) {
    let mark = w.mark();
    let id = summon(b, w, kind, pos, nbt).await;
    if bulk > 0 {
        b.tick_bulk(bulk).await;
    }
    b.tick(exact).await;
    b.quiet().await;
    (id, w.events_since(mark))
}

// ----------------------------------------------------------- fire ticks

/// VANILLA: Entity.baseTick fire branch (module docs). A NoAI pig (10
///   health) summoned with `Fire:41s` on dry grass: tick 1 sees 41 (no hit)
///   → 40 and sets the on-fire flag; tick 2 sees 40 → `on_fire` 1.0; tick 22
///   sees 20 → hit; tick 41 sees 1 → 0 and clears the flag.
/// EXPECT: `on_fire` DamageEvents exactly at +2 and +22 (health 9.0 then
///   8.0); the shared-flags value with FLAG_ONFIRE first arrives at +1 and
///   the value clearing it at +41; no other fire hit within 45 ticks.
/// DETECTS: fire damage on the wrong cadence (every tick, every 10), a fire
///   flag that is not synced or not cleared, burn time off by one.
async fn fire_ticks(b: &Backend) {
    let w = watcher(b).await;
    let (id, ev) = run(
        b,
        &w,
        "pig",
        [SITE_X, GROUND, SITE_Z],
        "{NoAI:1b,OnGround:1b,PersistenceRequired:1b,Fire:41s}",
        0,
        45,
    )
    .await;
    let t0 = added_at(&ev, id).unwrap();
    assert_eq!(
        rel_hits(&w, &ev, id, "on_fire"),
        vec![2, 22],
        "on_fire hits of a pig with Fire:41s:\n{}",
        quiet(&ev)
    );
    let hs: Vec<f32> = healths(&ev, id).iter().map(|h| h.1).collect();
    assert_eq!(hs, vec![9.0, 8.0], "pig health after two fire hits");
    let flags: Vec<(u64, bool)> = meta_bytes(&ev, id, META_FLAGS)
        .into_iter()
        .map(|(t, f)| (t - t0, f & FLAG_ON_FIRE != 0))
        .collect();
    assert_eq!(
        flags,
        vec![(1, true), (41, false)],
        "on-fire shared flag transitions (relative tick, on fire):\n{}",
        quiet(&ev)
    );
    w.assert_healthy();
}

/// VANILLA: WaterFluid.entityInside → EXTINGUISH (`clearFire`) during
///   `aiStep`; Entity.baseTick sets the flag from `remainingFireTicks` before
///   that. A NoAI pig with `Fire:41s` summoned in a one-deep water pit
///   (6, 63, 3): tick 1: 41 → 40 (no hit, 41 % 20 ≠ 0), flag on, then
///   extinguished; tick 2: flag off.
/// EXPECT: no `on_fire` DamageEvent within 45 ticks, health never changes,
///   and the last shared-flags value (no later than +2) has FLAG_ONFIRE clear.
/// DETECTS: water not extinguishing mobs, burning continuing underwater.
async fn fire_in_water(b: &Backend) {
    let w = watcher(b).await;
    setblock(b, &w, [SITE[0], 63, SITE[2]], "water").await;
    b.tick_bulk(1).await;
    let (id, ev) = run(
        b,
        &w,
        "pig",
        [SITE_X, 63.0, SITE_Z],
        "{NoAI:1b,OnGround:1b,PersistenceRequired:1b,Fire:41s}",
        0,
        45,
    )
    .await;
    let t0 = added_at(&ev, id).unwrap();
    assert!(
        rel_hits(&w, &ev, id, "on_fire").is_empty(),
        "a pig in water must not take fire damage:\n{}",
        quiet(&ev)
    );
    assert!(
        healths(&ev, id).is_empty(),
        "pig health must not change: {:?}",
        healths(&ev, id)
    );
    let flags = meta_bytes(&ev, id, META_FLAGS);
    let last = flags.last().copied();
    assert!(
        last.is_some_and(|(t, f)| t - t0 <= 2 && f & FLAG_ON_FIRE == 0),
        "the on-fire flag must end clear by +2: {flags:?} (AddEntity at {t0})"
    );
    w.assert_healthy();
}

// ------------------------------------------------------------------- lava

/// VANILLA: LavaFluid.entityInside → `lavaIgnite` then `lavaHurt` (4.0
///   `lava`) during `aiStep`; the 20-tick `damageCooldownTime` (decremented
///   in `baseTick` before `aiStep`) rejects equal damage while > 10, so hits
///   land every 10 ticks; fire damage is skipped while in lava. A NoAI cow
///   (10 health) summoned in a one-deep lava pit (6, 63, 3).
/// EXPECT: `lava` DamageEvents at exactly +1, +11, +21 with health 6.0, 2.0,
///   0.0; no `on_fire` hit; the on-fire flag is set (by +2).
/// DETECTS: lava damage per tick or per 20 ticks, wrong lava damage, fire
///   ticks hurting inside lava, mobs immune to lava.
async fn lava(b: &Backend) {
    let w = watcher(b).await;
    setblock(b, &w, [SITE[0], 63, SITE[2]], "lava").await;
    b.tick_bulk(1).await;
    let (id, ev) = run(b, &w, "cow", [SITE_X, 63.0, SITE_Z], STILL, 0, 25).await;
    let t0 = added_at(&ev, id).unwrap();
    assert_eq!(
        rel_hits(&w, &ev, id, "lava"),
        vec![1, 11, 21],
        "lava hits on a cow standing in lava:\n{}",
        quiet(&ev)
    );
    assert!(
        rel_hits(&w, &ev, id, "on_fire").is_empty(),
        "no fire-tick damage inside lava:\n{}",
        quiet(&ev)
    );
    let hs: Vec<f32> = healths(&ev, id).iter().map(|h| h.1).collect();
    assert_eq!(hs, vec![6.0, 2.0, 0.0], "cow health under lava hits");
    let lit = meta_bytes(&ev, id, META_FLAGS)
        .into_iter()
        .find(|(_, f)| f & FLAG_ON_FIRE != 0)
        .map(|(t, _)| t - t0);
    assert!(
        lit.is_some_and(|t| t <= 2),
        "lava must set the on-fire flag by +2 (first set at {lit:?})"
    );
    w.assert_healthy();
}

// --------------------------------------------------------------- drowning

/// VANILLA: LivingEntity.baseTick air supply (module docs): max air 300;
///   −1 per tick with the eye in water; at −20 the supply is set to 0,
///   EntityEvent 67 is broadcast and `drown` 2.0 is dealt. A NoAI cow (eye
///   1.3) in a two-deep water pit (6, 62..63, 3) standing at y 62: eye 63.3
///   below the surface 63 + 8/9.
/// EXPECT: the cow's air-supply values (entity data 1) are exactly 299, 298,
///   …, −19, 0, −1, …, −19, 0 (one per tick through tick 340); `drown`
///   DamageEvents at exactly +320 and +340 (health 8.0, 6.0), each with an
///   EntityEvent 67 in the same tick.
/// DETECTS: no air-supply metadata for mobs, wrong drowning threshold or
///   cadence, wrong drowning damage, missing drowning particles event.
async fn drowning(b: &Backend) {
    let w = watcher(b).await;
    fill(
        b,
        &w,
        [SITE[0], 62, SITE[2]],
        [SITE[0], 63, SITE[2]],
        "water",
    )
    .await;
    b.tick_bulk(1).await;
    let (id, ev) = run(b, &w, "cow", [SITE_X, 62.0, SITE_Z], STILL, 310, 32).await;
    let t0 = added_at(&ev, id).unwrap();
    let mut want = Vec::new();
    let mut air = 300;
    for _ in 1..=340 {
        air -= 1;
        if air <= -20 {
            air = 0;
        }
        want.push(air);
    }
    let got: Vec<i32> = meta_ints(&ev, id, META_AIR).iter().map(|a| a.1).collect();
    assert_eq!(
        &got[..got.len().min(340)],
        &want[..],
        "cow air-supply values while submerged (entity data 1)"
    );
    assert_eq!(
        rel_hits(&w, &ev, id, "drown"),
        vec![320, 340],
        "drowning hits:\n{}",
        quiet(&ev[ev.len().saturating_sub(80)..])
    );
    let e67: Vec<u64> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::EntityEvent { id: i, event: 67 } if i == id => Some(e.tick - t0),
            _ => None,
        })
        .collect();
    assert_eq!(e67, vec![320, 340], "EntityEvent 67 with each drowning hit");
    let hs: Vec<f32> = healths(&ev, id).iter().map(|h| h.1).collect();
    assert_eq!(hs, vec![8.0, 6.0], "cow health after two drowning hits");
    w.assert_healthy();
}

// -------------------------------------------------------------- freezing

/// VANILLA: InsideBlockEffectType.FREEZE (+1 per tick in powder snow, capped
///   at 140) and LivingEntity.aiStep (`tickCount % 40 == 0 &&
///   isFullyFrozen()` → `freeze` 1.0; tick k runs with `tickCount` k). A NoAI
///   pig (10 health) summoned inside powder snow at (6, 64, 3).
/// EXPECT: ticks-frozen values (entity data 7) exactly 1, 2, …, 140 and no
///   further value through +205; `freeze` DamageEvents at exactly +160 and
///   +200 (health 9.0, 8.0).
/// DETECTS: freezing faster/slower than one per tick, no cap at 140, freeze
///   damage before full freeze or on the wrong cadence.
async fn freezing(b: &Backend) {
    let w = watcher(b).await;
    setblock(b, &w, SITE, "powder_snow").await;
    b.tick_bulk(1).await;
    let (id, ev) = run(b, &w, "pig", [SITE_X, GROUND, SITE_Z], STILL, 155, 50).await;
    let got: Vec<i32> = meta_ints(&ev, id, META_FROZEN)
        .iter()
        .map(|a| a.1)
        .collect();
    let want: Vec<i32> = (1..=140).collect();
    assert_eq!(got, want, "pig ticks-frozen values in powder snow");
    assert_eq!(
        rel_hits(&w, &ev, id, "freeze"),
        vec![160, 200],
        "freeze hits:\n{}",
        quiet(&ev[ev.len().saturating_sub(60)..])
    );
    let hs: Vec<f32> = healths(&ev, id).iter().map(|h| h.1).collect();
    assert_eq!(hs, vec![9.0, 8.0], "pig health after two freeze hits");
    w.assert_healthy();
}

/// VANILLA: LivingEntity.aiStep: outside powder snow `ticksFrozen =
///   max(0, ticksFrozen − 2)` every tick. The pig of `freezing` after 150
///   ticks in powder snow (ticks frozen 140); `/setblock` replaces the snow
///   with air.
/// EXPECT: the ticks-frozen values after the removal are exactly 138, 136,
///   …, 2, 0 and no freeze hit follows.
/// DETECTS: no thawing, thawing at 1 per tick, thawing below 0.
async fn thawing(b: &Backend) {
    let w = watcher(b).await;
    setblock(b, &w, SITE, "powder_snow").await;
    b.tick_bulk(1).await;
    let (id, _) = run(b, &w, "pig", [SITE_X, GROUND, SITE_Z], STILL, 150, 0).await;
    let mark = w.mark();
    setblock(b, &w, SITE, "air").await;
    b.tick_bulk(80).await;
    b.quiet().await;
    let ev = w.events_since(mark);
    let got: Vec<i32> = meta_ints(&ev, id, META_FROZEN)
        .iter()
        .map(|a| a.1)
        .collect();
    let want: Vec<i32> = (0..=69).rev().map(|k| 2 * k).collect();
    assert_eq!(
        got, want,
        "pig ticks-frozen values after leaving powder snow"
    );
    assert!(
        hit_ticks(&w, &ev, id, "freeze").is_empty(),
        "no freeze hit after thawing starts:\n{}",
        quiet(&ev)
    );
    w.assert_healthy();
}

// ------------------------------------------------------------ suffocation

/// VANILLA: LivingEntity.baseTick → `isInWall()` (a 0.8·width square at the
///   eye; the block must be `isSuffocating`, which glass is not:
///   `Blocks.GLASS` `isSuffocating(never)`) → `inWall` 1.0, every 10 ticks
///   under the damage cooldown. A NoAI cow at (6.5, 64, 3.5), eye 65.3, with
///   a block at (6, 65, 3).
/// EXPECT: stone: `in_wall` DamageEvents at exactly +1, +11, +21 (health
///   9.0, 8.0, 7.0). Glass: no `in_wall` DamageEvent within 25 ticks.
/// DETECTS: mobs immune to suffocation, suffocation every tick, glass
///   suffocating.
async fn suffocation(b: &Backend, block: &str, hurts: bool) {
    let w = watcher(b).await;
    setblock(b, &w, [SITE[0], 65, SITE[2]], block).await;
    b.tick_bulk(1).await;
    let (id, ev) = run(b, &w, "cow", [SITE_X, GROUND, SITE_Z], STILL, 0, 25).await;
    let got = rel_hits(&w, &ev, id, "in_wall");
    if hurts {
        assert_eq!(
            got,
            vec![1, 11, 21],
            "in_wall hits with {block} at the eye:\n{}",
            quiet(&ev)
        );
        let hs: Vec<f32> = healths(&ev, id).iter().map(|h| h.1).collect();
        assert_eq!(hs, vec![9.0, 8.0, 7.0], "cow health while suffocating");
    } else {
        assert!(
            got.is_empty(),
            "{block} at the eye must not suffocate: {got:?}:\n{}",
            quiet(&ev)
        );
    }
    w.assert_healthy();
}
async fn suffocation_stone(b: &Backend) {
    suffocation(b, "stone", true).await;
}
async fn suffocation_glass(b: &Backend) {
    suffocation(b, "glass", false).await;
}

// ------------------------------------------------------------------- void

/// VANILLA: Entity.checkBelowWorld (`getY() < minY − 64`, strict) in
///   `baseTick`; LivingEntity.onBelowWorld → `hurt(out_of_world, 4)` (10-tick
///   cooldown); Entity.onBelowWorld → `discard()`; ItemEntity.tick runs
///   `baseTick` before `applyGravity`; PrimedTnt.tick never runs `baseTick`.
///   `minY` is the observer's dimension `min_y` (synchronised
///   `dimension_type`). Entities summoned in the void below the flat world.
/// EXPECT: NoAI cow at `minY − 64.01`: `out_of_world` hits at exactly +1,
///   +11, +21 (health 6.0, 2.0, 0.0). NoAI cow at exactly `minY − 64`: no
///   hit within 25 ticks. Item at `minY − 64.01`: RemoveEntities at exactly
///   +1; item at exactly `minY − 64`: at +2 (it is not yet below on tick 1,
///   then falls 0.04). TNT with `fuse:5s` at `minY − 64.01`: no removal
///   before its fuse ends; RemoveEntities at exactly +5, and no Explode
///   packet (the blast is ~190 blocks below the observer, outside the
///   64-block radius of `ServerLevel.explode`).
/// DETECTS: a `<=` threshold, void damage on the wrong cadence or amount,
///   items surviving below the world, TNT discarded by a void check it does
///   not run.
async fn void(b: &Backend, kind: &str, below: bool) {
    let w = watcher(b).await;
    let min_y = w.st().layout.min_y;
    let y = f64::from(min_y - 64) - if below { 0.01 } else { 0.0 };
    let pos = [SITE_X, y, SITE_Z];
    match kind {
        "cow" => {
            let (id, ev) = run(b, &w, "cow", pos, STILL, 0, 25).await;
            let got = rel_hits(&w, &ev, id, "out_of_world");
            if below {
                assert_eq!(got, vec![1, 11, 21], "void hits at y {y}:\n{}", quiet(&ev));
                let hs: Vec<f32> = healths(&ev, id).iter().map(|h| h.1).collect();
                assert_eq!(hs, vec![6.0, 2.0, 0.0], "cow health in the void");
            } else {
                assert!(
                    got.is_empty(),
                    "no void damage at exactly y {y}: {got:?}:\n{}",
                    quiet(&ev)
                );
            }
        }
        "item" => {
            let (id, ev) = run(
                b,
                &w,
                "item",
                pos,
                "{Item:{id:\"minecraft:stone\",count:1}}",
                0,
                4,
            )
            .await;
            let t0 = added_at(&ev, id).unwrap();
            assert_eq!(
                removed_at(&ev, id).map(|t| t - t0),
                Some(if below { 1 } else { 2 }),
                "item summoned at y {y} (void threshold {}):\n{}",
                min_y - 64,
                quiet(&ev)
            );
        }
        _ => {
            let (id, ev) = run(b, &w, "tnt", pos, "{fuse:5s}", 0, 7).await;
            let t0 = added_at(&ev, id).unwrap();
            assert_eq!(
                removed_at(&ev, id).map(|t| t - t0),
                Some(5),
                "PrimedTnt below the world is not discarded by the void; it explodes at fuse 0:\n{}",
                quiet(&ev)
            );
            assert!(
                explosions(&ev).is_empty(),
                "the void blast is outside the observer's 64-block Explode radius:\n{}",
                quiet(&ev)
            );
        }
    }
    w.assert_healthy();
}
async fn void_cow_below(b: &Backend) {
    void(b, "cow", true).await;
}
async fn void_cow_at(b: &Backend) {
    void(b, "cow", false).await;
}
async fn void_item_below(b: &Backend) {
    void(b, "item", true).await;
}
async fn void_item_at(b: &Backend) {
    void(b, "item", false).await;
}
async fn void_tnt_below(b: &Backend) {
    void(b, "tnt", true).await;
}

// ------------------------------------------------------------- sun burning

/// Sets noon and clear weather on both backends.
async fn noon(b: &Backend, w: &Client) {
    cmd(
        b,
        w,
        "weather clear",
        "weather",
        "commands.weather.set.clear",
    )
    .await;
    b.time_set(6000).await;
    b.tick_bulk(1).await;
}

/// Head-slot (`EquipmentSlot.HEAD` ordinal 5) stacks sent for `id`, in order.
fn head_updates(
    ev: &[Event],
    id: i32,
) -> Vec<(usize, crate::vanilla_likeness::harness::packets::Stack)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Equipment { id: i, slots } if *i == id => slots
                .iter()
                .find(|(s, _)| *s == 5)
                .map(|(_, st)| (e.seq, st.clone())),
            _ => None,
        })
        .collect()
}

/// VANILLA: Mob.aiStep → burnUndead (module docs): on a sun-burn tick
///   (probability (1.0 − 0.4)·2/30 = 0.04 per tick at full daylight, open
///   sky, dry) a non-empty head item takes `hurtAndBreak(nextInt(2))` and the
///   mob does NOT ignite. A NoAI zombie at noon in clear weather wearing a
///   leather helmet (`equipment:{head:{id:"minecraft:leather_helmet",
///   count:1}}`).
/// EXPECT: over 1000 ticks the zombie's shared flags never carry
///   FLAG_ONFIRE, and some head-slot SetEquipment shows the helmet with a
///   damage of at least 1 (and at most 55).
/// WHY: each tick wears the helmet with probability 0.02; P(no wear in 1000
///   ticks) = 0.98^1000 < 2e-9.
/// DETECTS: helmets not protecting undead, helmets that never wear, burning
///   regardless of the head slot.
async fn sun_helmet(b: &Backend) {
    let w = watcher(b).await;
    noon(b, &w).await;
    let (id, ev) = run(
        b,
        &w,
        "zombie",
        [SITE_X, GROUND, SITE_Z],
        "{NoAI:1b,OnGround:1b,PersistenceRequired:1b,equipment:{head:{id:\"minecraft:leather_helmet\",count:1}}}",
        1000,
        0,
    )
    .await;
    let lit: Vec<(u64, i8)> = meta_bytes(&ev, id, META_FLAGS)
        .into_iter()
        .filter(|(_, f)| f & FLAG_ON_FIRE != 0)
        .collect();
    assert!(lit.is_empty(), "a helmeted zombie must not ignite: {lit:?}");
    let worn: Vec<i32> = head_updates(&ev, id)
        .iter()
        .filter_map(|(_, s)| s.damage())
        .collect();
    assert!(
        worn.iter().any(|d| (1..=55).contains(d)),
        "the helmet must wear in the sun (head damage values {worn:?}):\n{}",
        quiet(&ev[ev.len().saturating_sub(40)..])
    );
    w.assert_healthy();
}

/// VANILLA: burnUndead / `ItemStack.hurtAndBreak`: a helmet at damage 54 of
///   55 breaks on its next wear (the head slot becomes empty), and from then
///   on a sun-burn tick ignites the zombie (`igniteForSeconds(8)`).
/// EXPECT: within 1000 ticks a head-slot SetEquipment empties the slot, and
///   within 600 ticks after it the on-fire flag is set; no on-fire flag
///   arrives before the slot is emptied.
/// WHY: P(no break in 1000 ticks) = 0.98^1000; P(no ignition in 600) =
///   0.96^600 < 3e-11.
/// DETECTS: burning while still helmeted, broken helmets still protecting.
async fn sun_helmet_breaks(b: &Backend) {
    let w = watcher(b).await;
    noon(b, &w).await;
    let mark = w.mark();
    let id = summon(
        b,
        &w,
        "zombie",
        [SITE_X, GROUND, SITE_Z],
        "{NoAI:1b,OnGround:1b,PersistenceRequired:1b,equipment:{head:{id:\"minecraft:leather_helmet\",count:1,components:{\"minecraft:damage\":54}}}}",
    )
    .await;
    until_bulk(
        b,
        &w,
        50,
        20,
        "the zombie's helmet breaks (head slot emptied)",
        |st| {
            head_updates(&st.events[mark..], id)
                .iter()
                .any(|(_, s)| s.is_empty())
        },
    )
    .await;
    until_bulk(b, &w, 30, 20, "the bare-headed zombie ignites", |st| {
        meta_bytes(&st.events[mark..], id, META_FLAGS)
            .iter()
            .any(|(_, f)| f & FLAG_ON_FIRE != 0)
    })
    .await;
    b.quiet().await;
    let ev = w.events_since(mark);
    let broke = head_updates(&ev, id)
        .iter()
        .find(|(_, s)| s.is_empty())
        .map(|(seq, _)| *seq)
        .unwrap();
    let lit = ev
        .iter()
        .find(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == id => values.iter().any(|(k, v)| {
                *k == META_FLAGS && matches!(v, MetaValue::Byte(f) if f & FLAG_ON_FIRE != 0)
            }),
            _ => false,
        })
        .map(|e| e.seq)
        .unwrap();
    assert!(
        lit > broke,
        "the zombie ignited (seq {lit}) before its helmet broke (seq {broke})"
    );
    w.assert_healthy();
}

// --------------------------------------------------------------- cramming

/// VANILLA: LivingEntity.pushEntities: `maxCramming > 0 && pushable.size() >
///   maxCramming − 1 && random.nextInt(4) == 0` → `cramming` 6.0 when the
///   non-passenger count also exceeds `maxCramming − 1`. Three NoAI cows (10
///   health) summoned at the same point (each sees two pushable neighbours).
/// EXPECT: `max_entity_cramming 2` (2 > 1): a `cramming` DamageEvent on one
///   of the cows within 200 ticks, its health 4.0 right after.
///   `max_entity_cramming 3` (2 > 2 false): no `cramming` DamageEvent within
///   100 ticks.
/// WHY: three cows each roll 1/4 per tick; P(no hit in 200 ticks) < 1e-70.
/// DETECTS: mob-on-mob cramming missing, the `> max − 1` threshold off by
///   one, the rule ignored.
async fn cramming(b: &Backend, rule: i32, hurts: bool) {
    let w = watcher(b).await;
    gamerule(b, &w, "max_entity_cramming", &rule.to_string()).await;
    let mark = w.mark();
    let mut ids = Vec::new();
    for _ in 0..3 {
        ids.push(summon(b, &w, "cow", [SITE_X, GROUND, SITE_Z], STILL).await);
    }
    let cram = |st: &crate::vanilla_likeness::harness::ClientState| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if ids.contains(&id)))
    };
    if hurts {
        until_bulk(b, &w, 20, 10, "first cramming DamageEvent on a cow", cram).await;
        b.tick_bulk(1).await;
        b.quiet().await;
        let ev = w.events_since(mark);
        let (victim, kind) = ids
            .iter()
            .find_map(|id| hits(&w, &ev, *id).first().map(|h| (*id, h.1.clone())))
            .unwrap();
        assert_eq!(
            kind,
            "cramming",
            "first damage to a crammed cow:\n{}",
            quiet(&ev)
        );
        assert_eq!(
            healths(&ev, victim).first().map(|h| h.1),
            Some(4.0),
            "crammed cow health after one 6.0 hit"
        );
    } else {
        b.tick_bulk(100).await;
        b.quiet().await;
        let ev = w.events_since(mark);
        for id in &ids {
            assert!(
                hit_ticks(&w, &ev, *id, "cramming").is_empty(),
                "rule {rule} with three cows must not cram cow #{id}:\n{}",
                quiet(&ev)
            );
        }
    }
    w.assert_healthy();
}
async fn cramming_rule_2(b: &Backend) {
    cramming(b, 2, true).await;
}
async fn cramming_rule_3(b: &Backend) {
    cramming(b, 3, false).await;
}

dual! {
    burning_pig_takes_fire_damage_every_20_ticks_and_clears_flag / stock_burning_pig_takes_fire_damage_every_20_ticks_and_clears_flag => fire_ticks();
    burning_pig_in_water_is_extinguished_without_damage / stock_burning_pig_in_water_is_extinguished_without_damage => fire_in_water();
    cow_in_lava_takes_four_every_10_ticks / stock_cow_in_lava_takes_four_every_10_ticks => lava();
    submerged_cow_air_supply_and_drowning_at_320_and_340 / stock_submerged_cow_air_supply_and_drowning_at_320_and_340 => drowning();
    pig_in_powder_snow_freezes_to_140_and_hurts_at_160_and_200 / stock_pig_in_powder_snow_freezes_to_140_and_hurts_at_160_and_200 => freezing();
    frozen_pig_thaws_two_per_tick_after_snow_removed / stock_frozen_pig_thaws_two_per_tick_after_snow_removed => thawing();
    cow_with_stone_at_eye_suffocates_every_10_ticks / stock_cow_with_stone_at_eye_suffocates_every_10_ticks => suffocation_stone();
    cow_with_glass_at_eye_does_not_suffocate / stock_cow_with_glass_at_eye_does_not_suffocate => suffocation_glass();
    cow_below_void_threshold_takes_four_every_10_ticks / stock_cow_below_void_threshold_takes_four_every_10_ticks => void_cow_below();
    cow_at_void_threshold_takes_no_damage / stock_cow_at_void_threshold_takes_no_damage => void_cow_at();
    item_below_void_threshold_discarded_on_first_tick / stock_item_below_void_threshold_discarded_on_first_tick => void_item_below();
    item_at_void_threshold_discarded_on_second_tick / stock_item_at_void_threshold_discarded_on_second_tick => void_item_at();
    tnt_below_void_threshold_still_explodes_at_fuse_end / stock_tnt_below_void_threshold_still_explodes_at_fuse_end => void_tnt_below();
    helmeted_zombie_in_sun_wears_helmet_without_burning / stock_helmeted_zombie_in_sun_wears_helmet_without_burning => sun_helmet();
    zombie_helmet_breaks_then_zombie_burns / stock_zombie_helmet_breaks_then_zombie_burns => sun_helmet_breaks();
    three_cows_cram_under_rule_2 / stock_three_cows_cram_under_rule_2 => cramming_rule_2();
    three_cows_do_not_cram_under_rule_3 / stock_three_cows_do_not_cram_under_rule_3 => cramming_rule_3();
}
