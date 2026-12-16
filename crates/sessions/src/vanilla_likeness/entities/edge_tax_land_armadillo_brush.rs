//! `edge_tax_land_armadillo` BRUSH rows — the brush scute contract, the
//! baby rejection and the empty death-loot table. Status: AWAITING
//! VALIDATION.
//!
//! The full loot-table inventory and the SmolMC mask class live in
//! `edge_tax_land_armadillo_support` and are repeated per test in the
//! VANILLA blocks below.

use super::edge_spawn_support::summon;
use super::edge_tax_land_armadillo_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;

const OP_BRUSH: &str = "TaxLaBrBrush";
const OP_BABY: &str = "TaxLaBrBaby";
const OP_DEATH: &str = "TaxLaBrDeath";

/// VANILLA: brushing an adult armadillo drops exactly one scute per use,
/// with the brush sound. `Armadillo.mobInteract` (`Armadillo.java:319-328`):
/// main/off-hand BRUSH && `brushOffScute` → `dropFromEntityInteractLootTable`
/// `ARMADILLO_BRUSH` (`BuiltInLootTables.java:117` =
/// `unz/data/minecraft/loot_table/brush/armadillo.json`: entity_interact,
/// one pool, rolls 1, `minecraft:armadillo_scute`) → one ItemEntity;
/// `ARMADILLO_BRUSH` via `playSound(SoundEvent)` default 1.0/1.0
/// (`Entity.java:1611-1614`; `Armadillo.java:340`) + ENTITY_INTERACT game
/// event (`:341`); caller `hurtAndBreak(16, ...)` (`:323`). There is NO
/// cooldown — a second interaction drops a second scute. The brush branch
/// runs BEFORE the `isScared() ? FAIL` fall-through (`:322,326`).
/// PATH: op player with 1 brush in the hotbar; summon an adult 1 block
/// away; two interaction packets (main hand); bounded window each.
/// EXPECT: after each poke EXACTLY ONE new `armadillo_scute` ItemEntity
/// (count 1) and EXACTLY ONE `entity.armadillo.brush` (1.0/1.0) — two of
/// each over the two pokes.
/// WHY: the loot table is deterministic (rolls 1, no conditions) and the
/// sound shape is the call-site literal.
/// DETECTS: the brush scute never dropping, the sound missing, the
/// interaction being gated by something it should not be, a per-use
/// cooldown that does not exist.
/// LIMITS: the brush durability loss (16/use of 64 — `Items.java:1915`)
/// is not wire-observable in this harness (the item stack rows carry
/// name/count only); the ItemEntity spawn offset is RNG.
async fn sc_armadillo_brush_drops_scute_with_sound(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_BRUSH, [8.5, 64.0, 8.5]).await;
    let item_ty = crate::vanilla_likeness::vanilla::entity_type("item");
    inventory(b, &a, OP_BRUSH, &[(0, "brush", 1)]).await;
    let s = summon(b, &a, "armadillo", [9.5, 64.0, 8.5], "").await;

    for use_no in 1..=2u32 {
        let m = a.mark();
        poke(b, &a, s.id).await;
        let ev = await_event(
            b,
            &a,
            m,
            4,
            &format!("the scute of brush use {use_no}"),
            |ev| added(ev, item_ty).len() > 0,
        )
        .await;
        let items = added(&ev, item_ty);
        assert_eq!(
            items.len(),
            1,
            "vanilla: brush use {use_no} spawns EXACTLY ONE scute ItemEntity \
             (brush/armadillo.json rolls 1 — Armadillo.java:339), got {:?}:\n{}",
            items,
            fmt_events(&ev)
        );
        assert_eq!(
            item_data(&ev, items[0].1),
            Some(("armadillo_scute".to_string(), 1)),
            "vanilla: brush use {use_no} drops ONE armadillo_scute, got {:?}",
            item_data(&ev, items[0].1)
        );
        let sounds = sound_reports(&ev, "entity.armadillo.brush");
        assert_eq!(
            sounds.len(),
            1,
            "vanilla: brush use {use_no} plays EXACTLY ONE brush sound \
             (Armadillo.java:340), got {sounds:?}"
        );
        assert!(
            (sounds[0].1 - 1.0).abs() < 1e-6 && (sounds[0].2 - 1.0).abs() < 1e-6,
            "vanilla: the brush sound is playSound(event) default 1.0/1.0 \
             (Entity.java:1611-1614), got {}/{}",
            sounds[0].1,
            sounds[0].2
        );
    }
    a.assert_healthy();
}

/// VANILLA: a BABY armadillo rejects the brush. `brushOffScute`
/// (`Armadillo.java:330-333`): `isBaby()` → false BEFORE any loot or
/// sound; the caller then falls through to `isScared() ? FAIL :
/// super.mobInteract` (`:326`) — `Animal.mobInteract` does nothing for a
/// non-food item (`armadillo_food.json` = spider_eye only —
/// `unz/data/minecraft/tags/item/armadillo_food.json`), so NO scute and
/// NO brush sound may appear.
/// PATH: op player with 1 brush; summon `{Age:-24000}` (negative age =
/// baby — `AgeableMob.java:145-151,176-182`); one interaction; 5-tick
/// negative window.
/// EXPECT: zero `armadillo_scute` ItemEntities and zero
/// `entity.armadillo.brush` sounds within 5 ticks.
/// WHY: the baby gate is the first branch of `brushOffScute`.
/// DETECTS: a baby shedding scutes (gate missing), the brush sound
/// firing unconditionally.
/// LIMITS: the fall-through `super.mobInteract` path itself is the generic
/// animal-interaction contract, not re-pinned here.
async fn sc_armadillo_brush_on_baby_is_rejected(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_BABY, [8.5, 64.0, 8.5]).await;
    let item_ty = crate::vanilla_likeness::vanilla::entity_type("item");
    inventory(b, &a, OP_BABY, &[(0, "brush", 1)]).await;
    let s = summon(b, &a, "armadillo", [9.5, 64.0, 8.5], "{Age:-24000}").await;
    let m = a.mark();
    poke(b, &a, s.id).await;
    steps(b, 5).await;
    let ev = a.events_since(m);
    let items = added(&ev, item_ty);
    assert!(
        items.is_empty(),
        "vanilla: a baby armadillo must reject the brush (Armadillo.java:331-333 isBaby \
         gate) — no scute ItemEntity may spawn:\n{}",
        fmt_events(&ev)
    );
    assert!(
        sound_reports(&ev, "entity.armadillo.brush").is_empty(),
        "vanilla: a baby armadillo must not play the brush sound (the gate precedes it — \
         Armadillo.java:331-340):\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: killing an armadillo drops NO items. The entity loot table
/// `unz/data/minecraft/loot_table/entities/armadillo.json` has NO pools
/// (verified: the file is `{"type": "minecraft:entity", "random_sequence":
/// ...}` only) — `dropFromLootTable` finds nothing to drop (adults DO
/// drop experience — `shouldDropExperience` !baby, LivingEntity.java:588-590
/// — but orbs are ExperienceOrb entities, not items). The death sound is
/// ARMADILLO_DEATH (`Armadillo.java:368-370`) played by `die()` at 1.0
/// volume with pitch (rand−rand)·0.2+1.0 (`LivingEntity.java:2201-2205`).
/// PATH: op player; summon an adult; `/damage <id> 100` (generic source —
/// `DamageCommand.java:28`; kills the 12-HP armadillo — MAX_HEALTH 12.0,
/// `Armadillo.java:90`); bounded window.
/// EXPECT: RemoveEntities for the armadillo within a 30-tick window (the
/// corpse keeps ticking physics after `die()` — observed gate3 stock log
/// 2026-12-16, no removal within 5 ticks; `LivingEntity.die` only sets
/// `dead`/DYING — LivingEntity.java:1581-1615), EXACTLY ONE
/// `entity.armadillo.death` (1.0, pitch (0.8, 1.2)), and ZERO ItemEntity
/// AddEntities in the window.
/// WHY: the empty loot table is the whole contract — a scute drop on
/// death would be a data regression.
/// DETECTS: scutes dropping on death, the death sound missing, the kill
/// not landing.
/// LIMITS: the XP orbs (RNG count 1-7 class) are NOT asserted — the
/// negative is item-only; the halved scared damage is the state file's row.
async fn sc_armadillo_death_drops_no_scute(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_DEATH, [8.5, 64.0, 8.5]).await;
    let item_ty = crate::vanilla_likeness::vanilla::entity_type("item");
    let s = summon(b, &a, "armadillo", [9.5, 64.0, 8.5], "").await;
    let m = a.mark();
    cmd(
        b,
        &a,
        &format!("damage {} 100", uuid_str(s.uuid)),
        "commands.damage.success",
    )
    .await;
    // Observed (gate3 stock log 2026-12-16): the kill stamps the DEATH
    // sound + EntityEvent 3 + DYING pose + health 0 immediately, but the
    // RemoveEntities packet lands later (the corpse keeps ticking physics
    // for a few ticks — `LivingEntity.die` only sets `dead` + DYING pose,
    // LivingEntity.java:1581-1615; the removal sweep is not immediate).
    // The window is generous; the load-bearing asserts are the DEATH
    // sound and the ZERO item entities.
    let ev = await_event(b, &a, m, 30, "the removal of the killed armadillo", |ev| {
        removed_at(ev, s.id).is_some()
    })
    .await;
    let deaths = sound_reports(&ev, "entity.armadillo.death");
    assert_eq!(
        deaths.len(),
        1,
        "vanilla: the kill plays EXACTLY ONE armadillo.death \
         (Armadillo.java:368-370 via LivingEntity.die), got {deaths:?}:\n{}",
        fmt_events(&ev)
    );
    assert!(
        (deaths[0].1 - 1.0).abs() < 1e-6 && deaths[0].2 > 0.8 && deaths[0].2 < 1.2,
        "vanilla: the death sound is 1.0 volume with pitch (rand−rand)·0.2+1.0 ∈ (0.8, 1.2) \
         OPEN (LivingEntity.java:2204), got {}/{}",
        deaths[0].1,
        deaths[0].2
    );
    let items = added(&ev, item_ty);
    assert!(
        items.is_empty(),
        "vanilla: the armadillo death loot table is EMPTY (entities/armadillo.json has no \
         pools) — NO ItemEntity may spawn on the kill:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

dual! {
    armadillo_brush_drops_scute_with_sound / stock_armadillo_brush_drops_scute_with_sound => sc_armadillo_brush_drops_scute_with_sound();
    armadillo_brush_on_baby_is_rejected / stock_armadillo_brush_on_baby_is_rejected => sc_armadillo_brush_on_baby_is_rejected();
    armadillo_death_drops_no_scute / stock_armadillo_death_drops_no_scute => sc_armadillo_death_drops_no_scute();
}
