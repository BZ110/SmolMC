//! `edge_drops2` D06 completion: the hazard-destruction branches the
//! integrated `edge_drops_life.rs` slice does NOT reach — the
//! `Invulnerable:1b` (`permanentlyInvulnerable`) immunity of a dropped item
//! against fire, soul fire, cactus and explosions, and the `Health` NBT
//! accumulator that scales the destruction tick. Awaiting validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/Entity.java` `TAG_INVULNERABLE` 185, save 2255, load
//!   2345 (`getBooleanOr("Invulnerable", false)` -> `permanentlyInvulnerable`);
//!   `isInvulnerableToBase` 3291-3292:
//!   `isInvulnerable() && !source.is(BYPASSES_INVULNERABILITY) &&
//!   !source.isCreativePlayer()`; the tag
//!   `unz/data/minecraft/tags/damage_type/bypasses_invulnerability.json`
//!   holds ONLY `out_of_world` and `generic_kill` — `in_fire`, `on_fire`,
//!   `cactus` and `explosion` are NOT in it.
//! - `world/entity/item/ItemEntity.java` `hurtServer` 303-321: the first
//!   gate is `isInvulnerableToBase(source)` -> `return false` (no health
//!   change, no discard); `DEFAULT_HEALTH = 5` (51, 65);
//!   `readAdditionalSaveData` 343: `health = getShortOr("Health", 5)`.
//! - `world/level/block/BaseFireBlock.java` `entityInside` 127-133 +
//!   `fireIgnite` 135-148; `FireBlock` fireDamage 1 / `SoulFireBlock` 2;
//!   `world/entity/Entity.java` `baseTick` 582-592 (onFire every tick once
//!   re-ignition keeps `remainingFireTicks % 20 == 0`);
//!   `world/level/block/CactusBlock.java` `entityInside` 127-129 (1/tick,
//!   not fire).
//! - `world/level/ServerLevel.java` `explode` 1291-1293: TNT interaction ->
//!   `getDestroyType(TNT_EXPLOSION_DROP_DECAY)` (rule default FALSE,
//!   `GameRules.java:81` -> `DESTROY`; rule ON -> `DESTROY_WITH_DECAY` —
//!   both affect block-like entities, `Explosion:78`; NOT gated by
//!   `mob_griefing` — only the MOB
//!   interaction at 1288-1290 is); `world/level/ServerExplosion.java`
//!   `shouldAffectBlocklikeEntities` 343-348: with griefing ON the result
//!   is `isNotWindCharge` = true for TNT, so `ItemEntity.ignoreExplosion`
//!   324-326 defers to `super` and the item IS hit — by `hurtServer`, whose
//!   invulnerability gate still refuses the damage.
//!
//! DEDUP (what `edge_drops_life.rs` already pins, cited NOT re-asserted):
//! plain stone destroyed by fire on tick 3, soul fire on tick 2, cactus on
//! tick 5 (with the exact per-tick damage model); netherite ingot/scrap/
//! sword survive fire/soul fire but die to cactus; TNT geometry 7.2/7.25
//! and netherite dying to a close blast; lava destruction and netherite
//! lava immunity (`items/entity.rs`). This slice adds ONLY the
//! `Invulnerable:1b` immunity rows and the `Health` accumulator row; the
//! `mob_griefing`-OFF TNT interaction row lives in `edge_drops2_griefing.rs`
//! (D17) and the Q-drop reachable variant there too.
use super::edge_drops_support::{removed_at, step, summon, wait};
use super::edge_drops2_support::{cactus_destroy_tick, fire_destroy_tick};
use super::edge_spawn_support::{Env, blocks, setup};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;

/// The summon NBT of a one-item stack with the extra tags appended.
fn item(id: &str, extra: &str) -> String {
    format!("{{Item:{{id:\"minecraft:{id}\",count:1}}{extra}}}")
}

/// VANILLA: module docs (`isInvulnerableToBase` refuses `in_fire`/`on_fire`
///   for an `Invulnerable:1b` item; the bypass tag lists neither).
/// SETUP: fire cells at x 8 (control: plain stone) and x 12 (test: stone
///   with `Invulnerable:1b`), netherrack fuel below each; both items
///   summoned resting inside their cell.
/// EXPECT: the control stone is destroyed exactly `gone_after` ticks after
///   pairing (fire: 3 — the established `edge_drops_life` model); the
///   invulnerable stone is STILL present 40 ticks after the pairing.
/// WHY: the control's destruction is the positive trigger proof inside the
///   same scene — the hazard demonstrably acts on items in these cells; the
///   invulnerable item takes zero damage because every hazard damage source
///   (`in_fire`, `on_fire`) is outside `#bypasses_invulnerability`.
/// DETECTS: an invulnerability gate that fire bypasses, a missing
///   `isInvulnerableToBase` check in `hurtServer`, ignition damage leaking
///   through the gate on later ticks (the counter re-ignites every tick).
/// LIMITS: the SmolMC side cannot construct the scene at all —
///   `/summon minecraft:item` answers `commands.summon.failed`
///   (ENT-edge_drops-01), so it fails at the setup precondition.
async fn sc_hazard_invulnerable(b: &Backend, base: &str, block: &str, gone_after: u64) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    blocks(b, &[[8, 63, 0], [12, 63, 0]], base).await;
    blocks(b, &[[8, 64, 0], [12, 64, 0]], block).await;
    let y = if block == "cactus" { 65.0 } else { 64.0 };
    let m = c.mark();
    let (t0, cid, _, _) = summon(b, &c, "item", [8.5, y, 0.5], &item("stone", "")).await;
    let (_, iid, _, _) = summon(
        b,
        &c,
        "item",
        [12.5, y, 0.5],
        &item("stone", ",Invulnerable:1b"),
    )
    .await;
    // Positive trigger: the control stone dies at the established tick.
    let ev = wait(b, &c, m, gone_after + 5, "control destroyed", |ev| {
        removed_at(ev, cid).is_some()
    })
    .await;
    assert_eq!(
        removed_at(&ev, cid).unwrap() - t0,
        gone_after,
        "ticks until the control stone in {block} is destroyed (the hazard \
         must demonstrably act in this scene):\n{}",
        fmt_events(&ev)
    );
    // The invulnerable stone survives the whole window.
    step(b, 40).await;
    let ev = c.events_since(m);
    assert_eq!(
        removed_at(&ev, iid),
        None,
        "vanilla: a stone with Invulnerable:1b must survive {block} — every \
         hazard damage type is outside #minecraft:bypasses_invulnerability \
         (Entity.java:3291-3292; the tag lists only out_of_world and \
         generic_kill), so ItemEntity.hurtServer refuses it at the first \
         gate (ItemEntity.java:304-305):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: module docs (fire `entityInside` + `baseTick` re-ignition model:
///   tick 1 deals 1, every later tick 2; `Health` loads at 343).
/// SETUP: a stone with `Health:12` resting inside a fire cell.
/// EXPECT: destroyed exactly 7 ticks after pairing (1 + ceil(11/2) = 7:
///   12 - 1 - 2 - 2 - 2 - 2 - 2 - 2 = -1).
/// WHY: `fire_destroy_tick` in the support module re-derives the sequence
///   from `BaseFireBlock.entityInside:127-133` + `Entity.baseTick:582-592`
///   and cross-checks it against the established health-5 anchor (tick 3,
///   `edge_drops_life::fire_destroys_item_on_tick_3`); the Health tag moves
///   the same accumulator's start (`ItemEntity.readAdditionalSaveData:343`,
///   `getShortOr("Health", 5)`).
/// DETECTS: the Health tag ignored at load (then the item dies at tick 3,
///   the default-health answer), per-tick damage miscounted, or the hazard
///   failing to act at all.
/// LIMITS: as above — the SmolMC side fails at the item-summon setup gate
///   (ENT-edge_drops-01).
async fn sc_health_accumulator(b: &Backend) {
    let h = 12;
    let want = fire_destroy_tick(h);
    assert_eq!(want, 7, "the formula itself: 1 + ceil(11/2)");
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    blocks(b, &[[8, 63, 0]], "netherrack").await;
    blocks(b, &[[8, 64, 0]], "fire").await;
    let m = c.mark();
    let (t0, iid, _, _) = summon(
        b,
        &c,
        "item",
        [8.5, 64.0, 0.5],
        &item("stone", &format!(",Health:{h}s")),
    )
    .await;
    let ev = wait(b, &c, m, want + 5, "Health:12 stone destroyed", |ev| {
        removed_at(ev, iid).is_some()
    })
    .await;
    assert_eq!(
        removed_at(&ev, iid).unwrap() - t0,
        want,
        "vanilla: Health:12 survives the fire model 1,2,2,2,2,2 for six \
         ticks and dies on the seventh (ItemEntity.java:303-321 health \
         accumulator starting at the loaded Health short, 343):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: module docs (TNT interaction is `DESTROY_WITH_DECAY` regardless
///   of `mob_griefing`, `ServerLevel.explode:1291-1293`; the item is hit —
///   `shouldAffectBlocklikeEntities:343-348` with griefing ON (default) —
///   but `hurtServer`'s invulnerability gate refuses the explosion damage,
///   which is not in `#bypasses_invulnerability`).
/// SETUP: two NoGravity stones at y 70, 1.0 block either side of a fuse-1
///   TNT at (0.5, 70, 10.5): the control at dx -1.0, the invulnerable one
///   at dx +1.0.
/// EXPECT: the control stone is removed on the explosion tick (damage
///   ~46.9 >> 4, the `edge_drops_life` falloff model); the invulnerable
///   stone is still present 10 ticks after it.
/// WHY: equal distance means equal damage — the ONLY difference between the
///   two items is the `Invulnerable` tag, so the control's death proves the
///   blast reached both and the survivor proves the gate, not geometry.
/// DETECTS: explosion damage bypassing the invulnerability gate, netherite-
///   style confusion (explosion IS lethal to netherite items —
///   `edge_drops_life::tnt_destroys_netherite_item` — but not to
///   `Invulnerable` ones), items ignoring explosions entirely.
/// LIMITS: as above — the SmolMC side fails at the item-summon setup gate
///   (ENT-edge_drops-01); the reachable Q-drop explosion row lives in
///   `edge_drops2_griefing.rs` (G1).
async fn sc_explosion_invulnerable(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let m = c.mark();
    let (_, cid, _, _) = summon(
        b,
        &c,
        "item",
        [0.5 - 1.0, 70.0, 10.5],
        &item("stone", ",NoGravity:1b"),
    )
    .await;
    let (_, iid, _, _) = summon(
        b,
        &c,
        "item",
        [0.5 + 1.0, 70.0, 10.5],
        &item("stone", ",NoGravity:1b,Invulnerable:1b"),
    )
    .await;
    let (_, tnt, _, _) = summon(b, &c, "tnt", [0.5, 70.0, 10.5], "{fuse:1s,NoGravity:1b}").await;
    let ev = wait(b, &c, m, 5, "explosion", |ev| removed_at(ev, tnt).is_some()).await;
    let boom = removed_at(&ev, tnt).unwrap();
    step(b, 10).await;
    let ev = c.events_since(m);
    assert_eq!(
        removed_at(&ev, cid),
        Some(boom),
        "vanilla: the control stone 1.0 block from the TNT is destroyed on \
         the explosion tick (damage ~46.9 vs health 5, power-4 falloff):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        removed_at(&ev, iid),
        None,
        "vanilla: the equally close Invulnerable:1b stone survives — the \
         explosion damage type is outside #bypasses_invulnerability, so \
         hurtServer refuses it at the first gate (ItemEntity.java:304-305):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

use super::edge_spawn_support::dual;
dual! {
    invulnerable_stone_survives_fire => sc_hazard_invulnerable("netherrack", "fire", 3);
    invulnerable_stone_survives_soul_fire => sc_hazard_invulnerable("soul_soil", "soul_fire", 2);
    invulnerable_stone_survives_cactus => sc_hazard_invulnerable("sand", "cactus", cactus_destroy_tick(5));
    invulnerable_stone_survives_explosion => sc_explosion_invulnerable();
    health_12_stone_in_fire_dies_on_tick_7 => sc_health_accumulator();
}
