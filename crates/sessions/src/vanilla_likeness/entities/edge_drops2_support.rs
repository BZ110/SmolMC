//! Shared support for the `edge_drops2` slice: the D-family completion rows
//! (D06 hazard destruction of dropped items, D14 equipment drops, D15
//! fire-smelting drops, D17 `mob_griefing` gates, D18 mob item pickup).
//! Awaiting validation — expectations come only from `unz/net/minecraft/**`
//! and `unz/data/minecraft/**`.
//!
//! This module holds ONLY the source-derived formulas and the self-checks
//! that recompute them (independent recomputation, no SmolMC value is ever
//! an input). The scenario bodies live in the sibling `edge_drops2_*`
//! modules and reuse the established drivers:
//!
//! - `edge_spawn_support`: `setup`/`Env` (frozen rig, clean stock world,
//!   operator, time), `hold`, `ok`, `equipment`, `dropped_items`,
//!   `entity_events`, `dual!` (one SmolMC test + one ignored stock witness
//!   per scenario; the witness is `stock::<name>`);
//! - `edge_loot2_support`: `equip_enchanted` (the portable enchanted-give
//!   path), `sword_kill` (charged-strike kill loop);
//! - `edge_drops_support`: `summon`, `wait`, `step`, `removed_at`, `added`,
//!   `takes_of`, `view_pos`, `data_get`, `place`, `clear`.
//!
//! # Formulas (all re-derived in `edge_drops2_support_self_check`)
//!
//! ## Hazard destruction of an `ItemEntity` (D06)
//!
//! `ItemEntity` health: `DEFAULT_HEALTH = 5` (`ItemEntity.java:51,65`);
//! `hurtServer` (`ItemEntity.java:303-321`) applies
//! `health = (int)((float)health - damage)` and discards at `health <= 0`.
//!
//! - FIRE (`BaseFireBlock.entityInside:127-133`): every tick inside,
//!   `fireIgnite` (`BaseFireBlock.java:135-148`: for a non-player with
//!   `remainingFireTicks >= 0`, `igniteForSeconds(8.0F)` -> 160 ticks) then
//!   `hurt(inFire, 1)` (`FireBlock` fireDamage 1). `Entity.baseTick`
//!   (`Entity.java:582-592`) adds `hurt(onFire, 1)` whenever
//!   `remainingFireTicks % 20 == 0`. Tick 1: `baseTick` runs BEFORE the
//!   first `entityInside`, so `remainingFireTicks` is still 0 -> only the
//!   inFire hit (1). Every later tick: the previous tick's `entityInside`
//!   reset the counter to 160 (`160 % 20 == 0`), so `baseTick` lands an
//!   onFire hit EVERY tick plus the inFire hit = 2/tick. Established
//!   stock-verified anchor (`edge_drops_life::fire_destroys_item_on_tick_3`):
//!   health 5 -> 1+2+2 = 5 at tick 3.
//! - SOUL FIRE: same with `fireDamage = 2` (`SoulFireBlock` — the
//!   `edge_drops_life` anchor: health 5 -> tick 2: 2+3 = 5).
//! - CACTUS (`CactusBlock.entityInside:127-129`): `hurt(cactus, 1)` every
//!   tick, NOT fire (no ignition, no onFire component): 1/tick
//!   (anchor: health 5 -> tick 5).
//! - `Invulnerable:1b` (`Entity.java:185,2255,2345`: `permanentlyInvulnerable`;
//!   `isInvulnerableToBase` `Entity.java:3291-3292`): damage refused unless
//!   the type is in `#minecraft:bypasses_invulnerability`
//!   (`unz/data/minecraft/tags/damage_type/bypasses_invulnerability.json` =
//!   `out_of_world`, `generic_kill` ONLY) or from a creative player.
//!   `in_fire`/`on_fire`/`cactus`/`explosion` are NOT in that tag -> an
//!   invulnerable item takes ZERO hazard damage of any kind.
//! - `Health` NBT (`ItemEntity.readAdditionalSaveData:343`:
//!   `getShortOr("Health", 5)`): the accumulator starts at the saved value,
//!   so the destruction tick scales with it.
//!
//! ## Equipment drop damage (`Mob.dropCustomDeathLoot:993-996`)
//!
//! ## Equipment damage rolls (D14)
//!
//! A non-preserved damageable drop gets
//! `setDamageValue(max - nextInt(1 + nextInt(max(max-3, 1))))`
//! (`Mob.java:994-996`). `RandomSource.nextInt(bound)` is uniform
//! `[0, bound-1]` (the operative semantics, as used at `Mob.java:995`;
//! `Mth.java:140-141` is the 3-arg variant): inner in `[0, max-4]`, outer
//! in `[0, inner]` per
//! draw, worst case `max-4`, so the damage range is `[4, max]` for every
//! `max >= 4` (iron sword max 250 -> `[4,250]`, the
//! `edge_spawn_nbt::drop_chances_under_player_kill` anchor; shield max
//! 336). The armor maxima come from the item registry chain
//! `Items.java:1355` `humanoidArmor(ArmorMaterials.IRON, ...)` ->
//! `Item.Properties.humanoidArmor` (`Item.java:550-551`:
//! `durability(type.getDurability(material.durability()))`) ->
//! `ArmorType.getDurability` (`ArmorType.java:22-24`:
//! `unitDurability * multiplier`) with `ArmorMaterials.IRON` multiplier 15
//! (`ArmorMaterials.java:13`) and unit durabilities HELMET 11 / BOOTS 13
//! (`ArmorType.java:8`): iron helmet 11x15 = **165**, iron boots 13x15 =
//! **195** (65 is LEATHER boots, 13x5 — the wrong-material trap that the
//! first stock run of this slice caught; revision trail in the area doc).
//!
//! ## Fire-smelting loot (D15)
//!
//! `SmeltItemFunction.run` (`SmeltItemFunction.java`): with
//! `use_input_count` (default TRUE — no loot table in 26.3 sets it false),
//! `newCount = input.count * result.count`, capped at the result's max stack
//! size. The `minecraft:furnace_smelt` modifier in `cow/pig/sheep/...json`
//! is gated on `any_of[entity_properties(this, flags.is_on_fire),
//! entity_properties(direct_attacker, equipment.mainhand has
//! #minecraft:smelts_loot)]`; the tag holds `minecraft:fire_aspect` ONLY
//! (`unz/data/minecraft/tags/enchantment/smelts_loot.json`).
//!
//! ## Default equipment drop chance (D14)
//!
//! `DropChances.DEFAULT_EQUIPMENT_DROP_CHANCE = 0.085F`
//! (`DropChances.java:11`), `isPreserved` = chance > 1.0
//! (`DropChances.java:52-54`); the drop roll is
//! `random.nextFloat() < dropChance` (`Mob.java:993`) with
//! `nextFloat in [0,1)` -> chance 1.0 always drops, 0.0 never
//! (`dropChance != 0.0F` guard, `Mob.java:978`).
//!
//! ## Mob pickup (D18)
//!
//! `Mob.aiStep:517-530`: gate `canPickUpLoot()` (NBT `CanPickUpLoot`,
//! default FALSE — `Mob.java:140,152,447`) AND alive AND
//! `GameRules.MOB_GRIEFING` (`GameRules.java:56`, default true); per item:
//! `!isRemoved && !item.isEmpty && !hasPickUpDelay() && wantsToPickUp`.
//! Reach: bounding box inflated by `ITEM_PICKUP_REACH = (1,0,1)`
//! (`Mob.java:108,519-520,570-572`). `pickUpItem:574-587` equips via
//! `equipItemIfPossible` and `take` sends `ClientboundTakeItemEntityPacket`
//! (`LivingEntity.java:3549-3551`). `Piglin.wantsToPickUp:364-365` ANDs
//! `MOB_GRIEFING && canPickUpLoot && PiglinAi.wantsToPickup`; a LOVED item
//! (`#minecraft:piglin_loved` tag — `golden_sword` IS in it) goes to the
//! OFF HAND with a guaranteed drop (`PiglinAi.pickUpItem:256-282` ->
//! `Piglin.holdInOffHand:355-361` — class-prefixed; `PiglinAi.holdInOffhand`
//! is :284-290 — -> `setItemSlotAndDropWhenKilled`).

/// The destruction tick of an item with `health` inside ordinary FIRE:
/// tick 1 deals 1 (inFire only — `baseTick` runs before the first
/// `entityInside`), every later tick deals 2 (onFire + inFire, re-ignition
/// keeps `remainingFireTicks % 20 == 0`). Derived above; anchors: health 5
/// -> tick 3 (`edge_drops_life::fire_destroys_item_on_tick_3`).
/// Formula: `1 + ceil((health - 1) / 2)`.
pub(super) fn fire_destroy_tick(health: i32) -> u64 {
    if health <= 0 {
        return 1;
    }
    let rem = health - 1;
    (1 + (rem + 1) / 2) as u64 // ceil(rem / 2) for rem >= 0
}

/// SOUL FIRE destruction tick: tick 1 deals 2 (inFire, `fireDamage = 2`),
/// later ticks 3 (onFire 1 + inFire 2). Anchor: health 5 -> tick 2
/// (`edge_drops_life::soul_fire_destroys_item_on_tick_2`).
pub(super) fn soul_fire_destroy_tick(health: i32) -> u64 {
    if health <= 0 {
        return 1;
    }
    // t1: 2; then 3/tick: 1 + ceil(max(h-2, 0) / 3)
    let rem = (health - 2).max(0);
    (1 + (rem + 2) / 3) as u64
}

/// CACTUS destruction tick: 1/tick, no fire component
/// (`CactusBlock.entityInside:127-129`). Anchor: health 5 -> tick 5.
pub(super) fn cactus_destroy_tick(health: i32) -> u64 {
    health.max(1) as u64
}

/// `Mob.dropCustomDeathLoot:994-996` damage range `[lo, hi]` for a
/// damageable item with `max_damage >= 4`.
pub(super) fn equip_damage_range(max_damage: i32) -> (i32, i32) {
    // inner = nextInt(max(max-3, 1)) in [0, max(max-3,1)-1];
    // outer = nextInt(1 + inner) in [0, inner]; worst outer = max - 4.
    let inner_max = (max_damage - 3).max(1);
    let worst_outer = inner_max - 1;
    (max_damage - worst_outer, max_damage)
}

/// `SmeltItemFunction.run` count with `use_input_count = true` (the 26.3
/// default — `SmeltItemFunction.MAP_CODEC` optionalFieldOf default true; no
/// entity loot table in `unz/data/minecraft/loot_table/` sets the field).
pub(super) fn smelted_count(input_count: i32, result_count: i32, max_stack: i32) -> i32 {
    (input_count * result_count).min(max_stack)
}

/// Exact tail `P(X >= k)` for `X ~ Binomial(n, p)` (f64; the disclosed
/// failure probabilities of the statistical rows).
pub(super) fn binom_tail_geq(n: usize, p: f64, k: usize) -> f64 {
    let mut term = (1.0 - p).powi(n as i32); // P(X = 0)
    let mut tail = 0.0;
    for i in 0..=n {
        if i >= k {
            tail += term;
        }
        // P(X = i+1) = P(X = i) * (n - i) / (i + 1) * p / (1 - p)
        term *= (n - i) as f64 / (i + 1) as f64 * p / (1.0 - p);
    }
    tail
}

/// Death EntityEvent (byte 3) present for `id` in `ev`.
pub(super) fn died(ev: &[crate::vanilla_likeness::harness::Event], id: i32) -> bool {
    use crate::vanilla_likeness::harness::packets::Cb;
    ev.iter().any(|e| match &e.pkt {
        Cb::EntityEvent { id: i, event } if *i == id => *event == 3,
        _ => false,
    })
}

/// The item stacks of `ev` named `name`: total count.
pub(super) fn total_of(ev: &[crate::vanilla_likeness::harness::Event], name: &str) -> i32 {
    super::edge_spawn_support::dropped_items(ev)
        .into_iter()
        .filter(|(_, _, s)| s.name() == name)
        .map(|(_, _, s)| s.count)
        .sum()
}

/// One dropped stack of `name` in `ev`: (pos, damage).
pub(super) fn first_drop(
    ev: &[crate::vanilla_likeness::harness::Event],
    name: &str,
) -> Option<([f64; 3], Option<i32>)> {
    super::edge_spawn_support::dropped_items(ev)
        .into_iter()
        .find(|(_, _, s)| s.name() == name)
        .map(|(_, p, s)| (p, s.damage()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edge_drops2_support_self_check() {
        // ---- hazard destruction anchors (established stock-verified rows) ----
        // edge_drops_life: health 5 in fire -> tick 3; soul fire -> tick 2;
        // cactus -> tick 5.
        assert_eq!(fire_destroy_tick(5), 3);
        assert_eq!(soul_fire_destroy_tick(5), 2);
        assert_eq!(cactus_destroy_tick(5), 5);
        // The new row: Health:12 in fire -> 1 + ceil(11/2) = 7.
        assert_eq!(fire_destroy_tick(12), 7);
        // Cross-check the two formulas agree on the anchor domain and the
        // per-tick damage model reproduces the anchor sequence exactly:
        // fire damage per tick = [1, 2, 2, 2, ...]; cumulative <= health.
        for h in 1..=20 {
            let mut hp = h;
            let mut tick = 0;
            loop {
                tick += 1;
                hp -= if tick == 1 { 1 } else { 2 };
                if hp <= 0 {
                    break;
                }
            }
            assert_eq!(tick as u64, fire_destroy_tick(h), "fire h={h}");
            let mut hp = h;
            let mut tick = 0;
            loop {
                tick += 1;
                hp -= if tick == 1 { 2 } else { 3 };
                if hp <= 0 {
                    break;
                }
            }
            assert_eq!(tick as u64, soul_fire_destroy_tick(h), "soul h={h}");
        }

        // ---- equipment damage ranges (edge_spawn_nbt anchor: [4,250]) ----
        assert_eq!(equip_damage_range(250), (4, 250)); // iron sword
        assert_eq!(equip_damage_range(195), (4, 195)); // iron boots 13x15
        assert_eq!(equip_damage_range(165), (4, 165)); // iron helmet 11x15
        assert_eq!(equip_damage_range(336), (4, 336)); // shield

        // ---- smelting counts ----
        // cow.json pool1: beef uniform [1,3]; SmeltItemFunction: 1:1, cap 64.
        for n in 1..=3 {
            assert_eq!(smelted_count(n, 1, 64), n);
        }
        assert_eq!(smelted_count(3, 1, 2), 2); // cap branch

        // ---- E2 band disclosure: Binomial(48, 0.085), band <= 12 ----
        // P(fail) = P(X >= 13); the row fails the vanilla side only with
        // this probability. Also show the band is sensitive upward: a
        // hypothetical "default = 1.0" backend drops 48/48 (> 12), and
        // "default = 0.5" drops ~24 (> 12 with overwhelming probability).
        let p13 = binom_tail_geq(48, 0.085, 13);
        assert!(p13 < 0.0002, "P(X>=13) = {p13} must stay < 0.02%");
        assert!(binom_tail_geq(48, 0.085, 48) < 1e-9);
        assert!(binom_tail_geq(48, 0.5, 13) > 0.999, "sensitivity");

        // ---- explosion geometry cross-checks (independent recompute) ----
        // `ServerExplosion.hurtEntities:184-194`: the damage distance is
        // `entity.distanceToSqr(center)` (POSITION, not eye); the falloff is
        // `ExplosionDamageCalculator.getEntityDamageAmount:30-37`:
        //   dist = d / (2 * power); p = 1 - dist (exposure 1, clear LOS);
        //   damage = ((p*p + p) / 2 * 7 * 2 * power + 1)  (float);
        //   ItemEntity health (int)(5 - damage) <= 0 destroys it.
        // G1: TNT power 4 (doubleRadius 8); PrimedTnt.explode centre
        //   y + 0.0625*0.98 = y + 0.06125 (`PrimedTnt.java:130-138`); item
        //   resting at the same y, 1.0 block away horizontally:
        //   d = sqrt(1 + 0.06125^2); health (int)(5 - 46.9) < 0.
        let d = (1.0f64 + 0.06125f64.powi(2)).sqrt();
        let p = 1.0 - d / 8.0;
        let dmg = ((p * p + p) / 2.0 * 7.0 * 8.0 + 1.0) as f32;
        assert!((5.0f32 - dmg) as i32 <= 0, "G1 geometry: damage {dmg}");
        // G2/G3: creeper power 3 (doubleRadius 6); the creeper blast centre
        // is its exact position (Creeper.explodeCreeper:237-244 passes
        // getX/getY/getZ, no offset); the NoGravity item floats 1.0 above
        // and 2.0 away horizontally: d = sqrt(1 + 4).
        let d = (1.0f64 + 4.0f64).sqrt();
        let p = 1.0 - d / 6.0;
        let dmg = ((p * p + p) / 2.0 * 7.0 * 6.0 + 1.0) as f32;
        assert!((5.0f32 - dmg) as i32 <= 0, "G2/G3 geometry: damage {dmg}");
        // G2/G3 scene fact: the rig player stands at HOME (0.5, 64, 0.5),
        // 3.0 blocks from the blast centre (3.5, 64, 0.5) — INSIDE the
        // blast (dist 0.5 <= 1). The CREATIVE rig absorbs it:
        // `Player.hurtServer:681-682` refuses damage while
        // `abilities.invulnerable` unless the type is in
        // `#bypasses_invulnerability` — which lists only out_of_world and
        // generic_kill, NOT explosion. (Knockback still applies — harmless
        // for packet observation.)
        let d_player = 3.0f64;
        assert!(
            d_player / 6.0 <= 1.0,
            "the G2/G3 player is inside the blast"
        );
    }
}
