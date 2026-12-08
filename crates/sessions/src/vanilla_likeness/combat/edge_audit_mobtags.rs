//! Mob-specific damage-type tags (audit slice): `witch_resistant_to`,
//! `wither_immune_to`, `always_hurts_ender_dragons`,
//! `avoids_guardian_thorns`, `bypasses_wolf_armor` (+ `WOLF_ARMOR`) and
//! `sulfur_cube_with_block_immune_to`, each with a positive and a negative
//! row, applied by `/damage` to a `NoAI` mob; plus the body-armor items for
//! horses and nautiluses. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/` and
//! `unz/data/minecraft/tags/damage_type/`):
//! - `world/entity/monster/Witch.java` `getDamageAfterMagicAbsorb`:
//!   `if (source.is(WITCH_RESISTANT_TO)) damage *= 0.15F`;
//!   `witch_resistant_to.json`: magic, indirect_magic, sonic_boom, thorns.
//!   Witch max health 26 (`Witch.createAttributes`).
//! - `world/entity/boss/wither/WitherBoss.java` `hurtServer`: `WITHER_IMMUNE_TO`
//!   (`wither_immune_to.json`: drown) → `return false`; a `/summon`ed wither
//!   with NBT has `Invul` 0 (no `finalizeSpawn`, `SummonCommand.createEntity`),
//!   max health 300.
//! - `world/entity/boss/enderdragon/EnderDragon.java` `hurtServer` →
//!   `hurt(level, body, ...)`: body damage `d / 4 + min(d, 1)`; only a
//!   player cause or `ALWAYS_HURTS_ENDER_DRAGONS`
//!   (`always_hurts_ender_dragons.json`: `#is_explosion`) reaches
//!   `reallyHurt`; otherwise it still returns true. Max health 200.
//! - `world/entity/monster/Guardian.java` `hurtServer`: not moving and the
//!   source neither `AVOIDS_GUARDIAN_THORNS` (`avoids_guardian_thorns.json`:
//!   magic, thorns, `#is_explosion`) nor `thorns` → the direct LivingEntity
//!   takes `thorns(guardian)` 2.0; `thorns.json` scales with a living
//!   non-player cause (the guardian): EASY `min(2/2 + 1, 2) = 2`.
//! - `world/entity/animal/wolf/Wolf.java` `actuallyHurt`: `canArmorAbsorb`
//!   (body item is `WOLF_ARMOR` and source not `BYPASSES_WOLF_ARMOR`) → the
//!   armor takes `hurtAndBreak(ceil(damage))` and the wolf no damage;
//!   otherwise `super.actuallyHurt`. `bypasses_wolf_armor.json` includes
//!   magic, not generic; `magic` is in `bypasses_armor`. Untamed wolf max
//!   health 8 (`applyTamingSideEffects`).
//! - `world/entity/monster/cubemob/SulfurCube.java` `hurtServer`: with a body
//!   item, a source in `SULFUR_CUBE_WITH_BLOCK_IMMUNE_TO` (cactus, ...; not
//!   magic) returns true without `super.hurtServer` (cactus is
//!   `no_knockback`); `minecraft:dirt` is in the `regular` archetype (no
//!   explosion data, so the priming branch is skipped).
//! - `world/item/Item.java` `Properties.horseArmor` / `nautilusArmor`:
//!   `ArmorMaterial.createAttributes(ArmorType.BODY)` (ARMOR = body defense,
//!   ARMOR_TOUGHNESS = material toughness, slot group BODY),
//!   `setDamageOnHurt(false)`; `world/item/equipment/ArmorMaterials.java`
//!   DIAMOND: body defense 11, toughness 2.0. `LivingEntity.collectEquipmentChanges`
//!   applies the modifiers on the first tick for any entity (no slot gate).
//!   `mob_attack` is not in `bypasses_armor`; with no causing entity it is
//!   not scaled (the victim is not a player anyway).
//! - `server/commands/DamageCommand.java`: `hurtServer` false →
//!   `commands.damage.invulnerable`; true → `commands.damage.success`.
//! - `world/entity/LivingEntity.java` `hurtServer` → `broadcastDamageEvent`
//!   (only reached through `super.hurtServer`); health is
//!   `DATA_HEALTH_ID` (entity data index 9).
use super::edge_audit_support::*;
use super::edge_death_common::{ATTACKER, damage, duelists};
use super::edge_defense_support::{dtype, health_after_first};
use super::edge_mobs_support::dual;
use super::formulas::after_armor;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const MOB_POS: [f64; 3] = [6.5, 64.0, 0.5];

/// Health values (entity data index 9) synced for `id` in `ev`, in order.
fn health_meta(ev: &[Event], id: i32) -> Vec<f32> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == id => values
                .iter()
                .find(|(k, _)| *k == 9)
                .and_then(|(_, v)| match v {
                    MetaValue::Float(f) => Some(*f),
                    _ => None,
                }),
            _ => None,
        })
        .collect()
}
fn selector(kind: &str) -> String {
    format!("@e[type=minecraft:{kind},limit=1]")
}
/// Spawns `kind` with `nbt` through `/summon` (console on stock, operator
/// gate on SmolMC) and lets it settle; returns its id and synced health.
async fn mob(b: &Backend, a: &Client, kind: &str, pos: [f64; 3], nbt: &str) -> (i32, f32) {
    let id = summon_cmd(b, a, a, kind, pos, Some(nbt)).await;
    b.tick_bulk(3).await;
    let h = match meta_of(a, id, 9) {
        Some(MetaValue::Float(h)) => h,
        other => panic!("PRECONDITION: {kind} health synced at pairing: {other:?}"),
    };
    (id, h)
}

/// Applies `/damage <kind> <amount> minecraft:<ty>` and returns the events
/// the attacker saw over `settle` ticks.
async fn hit_mob(
    b: &Backend,
    a: &Client,
    kind: &str,
    amount: f32,
    ty: &str,
    by: Option<&str>,
    settle: u64,
) -> Vec<Event> {
    let m = a.mark();
    damage(b, a, &selector(kind), amount, ty, by).await;
    b.tick_bulk(settle).await;
    a.events_since(m)
}

// --------------------------------------------------------------- witch

/// VANILLA: module docs (Witch). `/damage` 10.0 with no entity.
/// EXPECT: `magic`: one DamageEvent and the first health after it is
///   `26 - 10 * 0.15F` (f32); `generic`: 16.0.
/// DETECTS: the witch's 85 % magic resistance missing or applied to every
///   type.
async fn witch(b: &Backend, ty: &str, resisted: bool) {
    let (a, _d) = duelists(b, &[], &[]).await;
    let (w, h0) = mob(b, &a, "witch", MOB_POS, "{NoAI:1b,PersistenceRequired:1b}").await;
    assert_eq!(h0, 26.0, "PRECONDITION: witch max health");
    let ev = hit_mob(b, &a, "witch", 10.0, ty, None, 2).await;
    assert_eq!(
        count_hits(&a, &ev, w, ty),
        1,
        "one {ty} hit on the witch: {}",
        quiet(&ev)
    );
    let dealt = if resisted { 10.0f32 * 0.15f32 } else { 10.0 };
    assert_eq!(
        health_meta(&ev, w).first().copied(),
        Some(26.0f32 - dealt),
        "witch health after {ty}: {}",
        quiet(&ev)
    );
    a.assert_healthy();
}
async fn witch_magic(b: &Backend) {
    witch(b, "magic", true).await;
}
async fn witch_generic(b: &Backend) {
    witch(b, "generic", false).await;
}

// --------------------------------------------------------------- wither

/// VANILLA: module docs (WitherBoss). `/damage <wither> 5 minecraft:<ty>`.
/// EXPECT: `drown`: the command fails with `commands.damage.invulnerable`,
///   no DamageEvent and no health change over 5 ticks; `generic`: one
///   DamageEvent and health 295.0.
/// DETECTS: withers drowning, or the immunity applied to other types.
async fn wither(b: &Backend, immune: bool) {
    let (a, _d) = duelists(b, &[], &[]).await;
    let (w, h0) = mob(
        b,
        &a,
        "wither",
        [8.5, 66.0, 0.5],
        "{NoAI:1b,PersistenceRequired:1b}",
    )
    .await;
    assert_eq!(h0, 300.0, "PRECONDITION: wither max health");
    let m = a.mark();
    if immune {
        damage_rejected(b, &a, &selector("wither"), 5.0, "drown").await;
        b.tick_bulk(5).await;
        let ev = a.events_since(m);
        assert!(
            damage_events(&ev, w).is_empty(),
            "no DamageEvent for drown on a wither: {}",
            quiet(&ev)
        );
        assert!(
            health_meta(&ev, w).is_empty(),
            "wither health unchanged: {}",
            quiet(&ev)
        );
    } else {
        damage(b, &a, &selector("wither"), 5.0, "generic", None).await;
        b.tick_bulk(2).await;
        let ev = a.events_since(m);
        assert_eq!(
            count_hits(&a, &ev, w, "generic"),
            1,
            "one generic hit on the wither: {}",
            quiet(&ev)
        );
        assert_eq!(
            health_meta(&ev, w).first().copied(),
            Some(295.0),
            "wither health: {}",
            quiet(&ev)
        );
    }
    a.assert_healthy();
}
async fn wither_drown(b: &Backend) {
    wither(b, true).await;
}
async fn wither_generic(b: &Backend) {
    wither(b, false).await;
}

// --------------------------------------------------------------- ender dragon

/// VANILLA: module docs (EnderDragon). `/damage <dragon> 8 minecraft:<ty>`
///   with no entity hits the body: `8 / 4 + min(8, 1) = 3`.
/// EXPECT: `explosion` (in `#is_explosion`): one DamageEvent, health 197.0;
///   `generic`: the command still succeeds (`hurt` returns true) but there
///   is no DamageEvent and no health change over 5 ticks.
/// DETECTS: non-player, non-explosion damage hurting the dragon, explosions
///   ignored, or explosions bypassing the body reduction.
async fn dragon(b: &Backend, ty: &str, hurts: bool) {
    let (a, _d) = duelists(b, &[], &[]).await;
    let (dr, h0) = mob(b, &a, "ender_dragon", [0.5, 80.0, 40.5], "{NoAI:1b}").await;
    assert_eq!(h0, 200.0, "PRECONDITION: dragon max health");
    let ev = hit_mob(b, &a, "ender_dragon", 8.0, ty, None, 5).await;
    if hurts {
        assert_eq!(
            count_hits(&a, &ev, dr, ty),
            1,
            "one {ty} hit on the dragon: {}",
            quiet(&ev)
        );
        assert_eq!(
            health_meta(&ev, dr).first().copied(),
            Some(197.0),
            "body damage 8/4 + 1: {}",
            quiet(&ev)
        );
    } else {
        assert!(
            damage_events(&ev, dr).is_empty(),
            "entity-less {ty} does not reach reallyHurt: {}",
            quiet(&ev)
        );
        assert!(
            health_meta(&ev, dr).is_empty(),
            "dragon health unchanged: {}",
            quiet(&ev)
        );
    }
    a.assert_healthy();
}
async fn dragon_explosion(b: &Backend) {
    dragon(b, "explosion", true).await;
}
async fn dragon_generic(b: &Backend) {
    dragon(b, "generic", false).await;
}

// --------------------------------------------------------------- guardian

/// VANILLA: module docs (Guardian). `/damage <guardian> 1 minecraft:<ty> by
///   PvpAttacker` (causing and direct entity: the attacker, a LivingEntity).
/// EXPECT: `generic`: the guardian gets one DamageEvent and the attacker one
///   `thorns` DamageEvent, attacker health 18.0; `magic`: the guardian gets
///   one DamageEvent, the attacker none and stays at 20.0 over 5 ticks.
/// DETECTS: guardian spikes reacting to magic, or not reacting to
///   non-melee damage from a living direct entity.
async fn guardian(b: &Backend, ty: &str, spikes: bool) {
    let (a, _d) = duelists(b, &[], &[]).await;
    let (g, _) = mob(
        b,
        &a,
        "guardian",
        MOB_POS,
        "{NoAI:1b,PersistenceRequired:1b}",
    )
    .await;
    let ev = hit_mob(b, &a, "guardian", 1.0, ty, Some(ATTACKER), 5).await;
    assert_eq!(
        count_hits(&a, &ev, g, ty),
        1,
        "one {ty} hit on the guardian: {}",
        quiet(&ev)
    );
    let thorns = count_hits(&a, &ev, a.entity(), "thorns");
    if spikes {
        assert_eq!(thorns, 1, "guardian spikes the attacker: {}", quiet(&ev));
        assert_eq!(
            health_after_first(&ev, a.entity(), dtype(&a, "thorns")),
            Some(18.0),
            "thorns 2.0 (EASY-scaled 2): {}",
            quiet(&ev)
        );
    } else {
        assert_eq!(thorns, 0, "{ty} avoids guardian thorns: {}", quiet(&ev));
        assert_health(&a, 20.0, "no guardian thorns");
    }
    a.assert_healthy();
}
async fn guardian_generic(b: &Backend) {
    guardian(b, "generic", true).await;
}
async fn guardian_magic(b: &Backend) {
    guardian(b, "magic", false).await;
}

// --------------------------------------------------------------- wolf armor

/// Durability damage of entity `id`'s body slot (SetEquipment ordinal 6,
/// `EquipmentSlot.BODY`) as last sent in `ev`.
fn body_damage(ev: &[Event], id: i32) -> Option<Option<i32>> {
    let mut out = None;
    for e in ev {
        if let Cb::Equipment { id: target, slots } = &e.pkt
            && *target == id
        {
            for (slot, stack) in slots {
                if *slot == 6 {
                    out = Some(stack.damage());
                }
            }
        }
    }
    out
}

/// VANILLA: module docs (Wolf). An untamed `NoAI` wolf wearing wolf armor
///   takes `/damage <wolf> 4 minecraft:<ty>` with no entity.
/// EXPECT: `generic` (absorbed): one DamageEvent, no health change over 5
///   ticks, and the body armor is re-sent with durability damage 4;
///   `magic` (in `bypasses_wolf_armor`): one DamageEvent, health 4.0, and
///   no SetEquipment changing the armor's damage.
/// DETECTS: wolf armor not absorbing, absorbing bypassing types, or the
///   armor worn by an amount other than `ceil(damage)`.
async fn wolf(b: &Backend, ty: &str, absorbed: bool) {
    let (a, _d) = duelists(b, &[], &[]).await;
    let (w, h0) = mob(
        b,
        &a,
        "wolf",
        MOB_POS,
        "{NoAI:1b,PersistenceRequired:1b,equipment:{body:{id:\"minecraft:wolf_armor\",count:1}}}",
    )
    .await;
    assert_eq!(h0, 8.0, "PRECONDITION: untamed wolf max health");
    let ev = hit_mob(b, &a, "wolf", 4.0, ty, None, 5).await;
    assert_eq!(
        count_hits(&a, &ev, w, ty),
        1,
        "one {ty} hit on the wolf: {}",
        quiet(&ev)
    );
    if absorbed {
        assert!(
            health_meta(&ev, w).is_empty(),
            "wolf armor absorbs {ty}: {}",
            quiet(&ev)
        );
        assert_eq!(
            body_damage(&ev, w),
            Some(Some(4)),
            "armor worn by ceil(4): {}",
            quiet(&ev)
        );
    } else {
        assert_eq!(
            health_meta(&ev, w).first().copied(),
            Some(4.0),
            "{ty} bypasses wolf armor: {}",
            quiet(&ev)
        );
        assert_eq!(body_damage(&ev, w), None, "armor untouched: {}", quiet(&ev));
    }
    a.assert_healthy();
}
async fn wolf_generic(b: &Backend) {
    wolf(b, "generic", true).await;
}
async fn wolf_magic(b: &Backend) {
    wolf(b, "magic", false).await;
}

// --------------------------------------------------------------- sulfur cube

/// VANILLA: module docs (SulfurCube). `/damage <cube> 2 minecraft:<ty>`
///   with no entity, on a `NoAI` sulfur cube with or without a swallowed
///   dirt block (body slot).
/// EXPECT: block + `cactus`: the command succeeds but there is no
///   DamageEvent and no health change over 5 ticks; block + `magic`, and no
///   block + `cactus`: one DamageEvent and health `h0 - 2`.
/// DETECTS: the block immunity missing, applied without a block, or applied
///   to types outside the tag.
async fn sulfur(b: &Backend, with_block: bool, ty: &str, immune: bool) {
    let (a, _d) = duelists(b, &[], &[]).await;
    let nbt = if with_block {
        "{NoAI:1b,PersistenceRequired:1b,equipment:{body:{id:\"minecraft:dirt\",count:1}}}"
    } else {
        "{NoAI:1b,PersistenceRequired:1b}"
    };
    let (c, h0) = mob(b, &a, "sulfur_cube", MOB_POS, nbt).await;
    let ev = hit_mob(b, &a, "sulfur_cube", 2.0, ty, None, 5).await;
    if immune {
        assert!(
            damage_events(&ev, c).is_empty(),
            "block-carrying cube immune to {ty}: {}",
            quiet(&ev)
        );
        assert!(
            health_meta(&ev, c).is_empty(),
            "cube health unchanged: {}",
            quiet(&ev)
        );
    } else {
        assert_eq!(
            count_hits(&a, &ev, c, ty),
            1,
            "one {ty} hit on the cube: {}",
            quiet(&ev)
        );
        assert_eq!(
            health_meta(&ev, c).first().copied(),
            Some(h0 - 2.0f32),
            "cube health: {}",
            quiet(&ev)
        );
    }
    a.assert_healthy();
}
async fn sulfur_block_cactus(b: &Backend) {
    sulfur(b, true, "cactus", true).await;
}
async fn sulfur_block_magic(b: &Backend) {
    sulfur(b, true, "magic", false).await;
}
async fn sulfur_empty_cactus(b: &Backend) {
    sulfur(b, false, "cactus", false).await;
}

// --------------------------------------------------------------- body armor items

/// VANILLA: module docs (horse / nautilus armor). A `NoAI` `kind` wearing
///   `armor` in the body slot takes `/damage <kind> 10 minecraft:mob_attack`
///   (no entity) three ticks after spawning (armor attributes applied).
/// EXPECT: one DamageEvent and the first health after it is
///   `h0 - after_armor(10, 11, 2)` (h0: the synced spawn health; horse max
///   health is randomised, so it is read, not assumed).
/// DETECTS: body armor items giving no armor/toughness, or only to tamed /
///   player-equipped animals.
async fn body_armor(b: &Backend, kind: &str, armor: &str) {
    let (a, _d) = duelists(b, &[], &[]).await;
    let nbt = format!(
        "{{NoAI:1b,PersistenceRequired:1b,equipment:{{body:{{id:\"minecraft:{armor}\",count:1}}}}}}"
    );
    let (m, h0) = mob(b, &a, kind, MOB_POS, &nbt).await;
    let ev = hit_mob(b, &a, kind, 10.0, "mob_attack", None, 2).await;
    assert_eq!(
        count_hits(&a, &ev, m, "mob_attack"),
        1,
        "one mob_attack hit on the {kind}: {}",
        quiet(&ev)
    );
    assert_eq!(
        health_meta(&ev, m).first().copied(),
        Some(h0 - after_armor(10.0, 11.0, 2.0)),
        "{armor}: armor 11, toughness 2: {}",
        quiet(&ev)
    );
    a.assert_healthy();
}
async fn horse_armor(b: &Backend) {
    body_armor(b, "horse", "diamond_horse_armor").await;
}
async fn nautilus_armor(b: &Backend) {
    body_armor(b, "nautilus", "diamond_nautilus_armor").await;
}

dual! {
    diamond_horse_armor_reduces_mob_attack / stock_diamond_horse_armor_reduces_mob_attack => horse_armor();
    diamond_nautilus_armor_reduces_mob_attack / stock_diamond_nautilus_armor_reduces_mob_attack => nautilus_armor();
    witch_takes_15_percent_of_magic / stock_witch_takes_15_percent_of_magic => witch_magic();
    witch_takes_full_generic / stock_witch_takes_full_generic => witch_generic();
    wither_rejects_drown_damage / stock_wither_rejects_drown_damage => wither_drown();
    wither_takes_generic_damage / stock_wither_takes_generic_damage => wither_generic();
    entityless_explosion_hurts_dragon_body / stock_entityless_explosion_hurts_dragon_body => dragon_explosion();
    entityless_generic_does_not_hurt_dragon / stock_entityless_generic_does_not_hurt_dragon => dragon_generic();
    guardian_spikes_living_source_of_generic / stock_guardian_spikes_living_source_of_generic => guardian_generic();
    guardian_does_not_spike_magic / stock_guardian_does_not_spike_magic => guardian_magic();
    wolf_armor_absorbs_generic / stock_wolf_armor_absorbs_generic => wolf_generic();
    magic_bypasses_wolf_armor / stock_magic_bypasses_wolf_armor => wolf_magic();
    sulfur_cube_with_block_ignores_cactus / stock_sulfur_cube_with_block_ignores_cactus => sulfur_block_cactus();
    sulfur_cube_with_block_takes_magic / stock_sulfur_cube_with_block_takes_magic => sulfur_block_magic();
    empty_sulfur_cube_takes_cactus / stock_empty_sulfur_cube_takes_cactus => sulfur_empty_cactus();
}

#[test]
fn edge_audit_mobtags_anchor_values() {
    // Witch: 10 * 0.15F in float, then 26 - that.
    let w = 26.0f32 - 10.0f32 * 0.15f32;
    assert!((w - 24.5).abs() < 1e-6, "{w}");
    // Dragon body: 8 / 4 + min(8, 1).
    assert_eq!(8.0f32 / 4.0 + 8.0f32.min(1.0), 3.0);
}
