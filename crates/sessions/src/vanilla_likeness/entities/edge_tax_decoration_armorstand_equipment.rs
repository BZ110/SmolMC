//! `entities::edge_tax_decoration_armorstand_equipment` — armor-stand slot
//! equipment via `/item replace` and the equipment-drop variants of the two
//! break paths (survival punch, explosion). Status: **Awaiting validation**.
//! Feasibility trace, exclusions and dedup in
//! `edge_tax_decoration_armorstand_support.rs`.
//!
//! SmolMC note (UNMASK U1, 2026-12-20): the uniform `commands.summon.failed`
//! setup mask is RETIRED — `armor_stand` is rostered (mobs.rs:157/:210) and
//! `/summon` succeeds; all three legs below stay RED on the command-layer
//! entity-selector gap (`@e[type=minecraft:armor_stand]` →
//! `argument.entity.notfound.entity`; defect AS-01, area doc); stock
//! witnesses re-verified exact first.

use super::edge_drops_support::{added, dual};
use super::edge_spawn_support::{Env, NOON, exec_fail, ok, setup, summon};
use super::edge_sync_support::{entity_events, equipment_packets, quiet, wait};
use super::edge_tax_decoration_armorstand_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, Component, out};
use crate::vanilla_likeness::vanilla;

/// The popResource toss contract: `ItemEntity.java:70-75` — the constructor
/// sets `setDeltaMovement(random.nextDouble() * 0.2 - 0.1, 0.2,
/// random.nextDouble() * 0.2 - 0.1)`: y is exactly 0.2 (LpVec3 scale-1
/// quantisation error <= 1/32766 < 1e-4; observed 0.2000244155527071),
/// x/z within [-0.1, 0.1).
fn assert_toss(vel: [f64; 3], what: &str) {
    assert!(
        (vel[1] - 0.2).abs() <= 1e-4,
        "{what}: popResource toss y must be 0.2 (ItemEntity.java:74), got {}\n",
        vel[1]
    );
    assert!(
        vel[0].abs() <= 0.1 + 1e-4 && vel[2].abs() <= 0.1 + 1e-4,
        "{what}: popResource toss x/z must be within [-0.1, 0.1] \
         (ItemEntity.java:74), got {vel:?}\n"
    );
}

/// VANILLA: `/item replace entity <sel> <slot> with <item> <n>` resolves the
/// slot names through `world/inventory/SlotRanges.java:33-52` (weapon.mainhand
/// = 98, armor.feet = 100, armor.legs = 101, armor.chest = 102, armor.head =
/// 103, armor.body = 105) and `commands/arguments/SlotSourceArgument.java`
/// (literal range or registry holder). `LivingEntity.getSlot`
/// (`LivingEntity.java:4257-4260` + `getEquipmentSlot:4258-4259`) maps those
/// ints to EquipmentSlots; `createEquipmentSlotAccess`(:4251-4256) gives
/// HEAD/MAINHAND/OFFHAND an always-true validator (`SlotAccess.java:42-47`)
/// while CHEST/LEGS/FEET/BODY/SADDLE validate
/// `stack.isEmpty() || getEquipmentSlotForItem(stack) == slot`
/// (`SlotAccess.java:28-40`). The command path never consults
/// `ArmorStand.canUseSlot`(:154-157) for the TARGET slot, so hand slots
/// equip even without ShowArms; but `getEquipmentSlotForItem`
/// (`LivingEntity.java:4239-4242`) DOES consult it for the ITEM's slot: for
/// wolf armor (Equippable slot BODY) on a stand, `canUseSlot(BODY)` is false
/// → the item maps to MAINHAND ≠ BODY → the validator rejects → 0 changed
/// slots → `ERROR_TARGET_NO_CHANGES_KNOWN_ITEM`
/// = `commands.item.target.failed.known_item` (`ItemCommands.java:60-62`,
/// `EntityItemAccessor.java:76-79`). Success key
/// `commands.item.entity.replace.success.single.known_item`
/// (`EntityItemAccessor.java:85-91`). Sync: `setItemSlot`
/// (`LivingEntity.java:2415-2417`) stores immediately; the wire update comes
/// from the ENTITY tick: `LivingEntity.tick` → `detectEquipmentUpdates`
/// (:2943,3093-3103) → `collectEquipmentChanges` (:3105-3160, diff vs
/// `lastEquipmentItems`, EnumMap = VALUES order) → `handleEquipmentChanges`
/// (:3181-3190) → SetEquipment(slot id, stack) to tracking players
/// (:3192-3194). Wire slot byte = `EquipmentSlot.ordinal()`
/// (`ClientboundSetEquipmentPacket.java:49` write / :30-33 read; VALUES
/// order MAINHAND, OFFHAND, FEET, LEGS, CHEST, HEAD, BODY, SADDLE →
/// 0,1,2,3,4,5,6,7 — not the `id` field, which differs for most slots).
/// PATH: op operator `/item replace entity <sel> <slot> with <item> 1` →
/// success reply → `tick step 1` (entity tick) → SetEquipment(id,
/// [(slotId, stack)]).
/// EXPECT: one SetEquipment per row carrying ONLY that slot, with the
/// EquipmentSlot wire id (enum ORDINAL — see WHY): head→(5,
/// diamond_helmet), chest→(4, diamond_chestplate), legs→(3,
/// diamond_leggings), feet→(2, leather_boots), mainhand→(0, diamond_sword)
/// WITHOUT ShowArms; `armor.body` + wolf_armor fails with exactly one red
/// `commands.item.target.failed.known_item` and sends no SetEquipment.
/// WHY: the always-true HEAD/HAND validators (command path) vs the item-slot
/// validator (BODY rejection) are two different source branches; the wire
/// byte is `EquipmentSlot.ordinal()` — `ClientboundSetEquipmentPacket.java:49`
/// writes `slotType.ordinal()` and :30-33 reads `VALUES.get(slotId & 127)`
/// (VALUES = declaration order MAINHAND, OFFHAND, FEET, LEGS, CHEST, HEAD,
/// BODY, SADDLE → 0,1,2,3,4,5,6,7; NOT the `id` field, which differs for
/// OFFHAND/FEET/LEGS/CHEST/HEAD). Order-independent because each row syncs
/// on its own tick.
/// DETECTS: equipping rejected for hand slots without arms, BODY accepted,
/// wrong slot byte, accumulated/resent slots, a packet without an entity
/// tick (command-cadence sync).
/// LIMITS: frozen stock — the entity tick (and thus the sync) needs the
/// explicit `tick step`; the negative asserts absence over one stepped tick
/// after the failure reply.
async fn sc_item_replace_equips_stand_slots_and_rejects_body(b: &Backend) {
    let c = setup(
        b,
        Env {
            natural: false,
            time: NOON,
            creative: false,
        },
    )
    .await;
    let s = summon(b, &c, "armor_stand", STAND, "{}").await;

    let rows: [(&str, &str, u8); 5] = [
        ("armor.head", "diamond_helmet", 5),
        ("armor.chest", "diamond_chestplate", 4),
        ("armor.legs", "diamond_leggings", 3),
        ("armor.feet", "leather_boots", 2),
        ("weapon.mainhand", "diamond_sword", 0),
    ];
    for (slot, item, wire) in rows {
        let mark = c.mark();
        ok(
            b,
            &c,
            &format!("item replace entity {SEL} {slot} with minecraft:{item} 1"),
            REPLACE_OK,
        )
        .await;
        b.tick(1).await;
        let ev = wait(b, &c, mark, 10, &format!("SetEquipment for {slot}"), |ev| {
            equipment_packets(ev, s.id).len() == 1
        })
        .await;
        assert_eq!(
            equipment_packets(&ev, s.id),
            vec![vec![(wire, item.to_string(), 1)]],
            "replace {slot}: expected one SetEquipment with only slot id \
             {wire} ({item} x1):\n{}",
            quiet(&ev)
        );
    }

    // BODY: canUseSlot(BODY) is false, so the wolf-armor validator rejects.
    let mark = c.mark();
    exec_fail(
        b,
        &c,
        &format!("item replace entity {SEL} armor.body with minecraft:wolf_armor 1"),
        REPLACE_NO_CHANGE,
    )
    .await;
    b.tick(1).await;
    b.quiet().await;
    let ev = c.events_since(mark);
    assert!(
        equipment_packets(&ev, s.id).is_empty(),
        "armor.body must change nothing (canUseSlot(BODY) false):\n{}",
        quiet(&ev)
    );
    c.assert_healthy();
}

/// Drops of a survival-broken stand: `brokenByPlayer`(:414-420) pops one
/// `armor_stand` item carrying the stand's CustomName at blockPosition, then
/// `brokenByAnything`(:422-436) plays the break sound, runs the (empty)
/// death loot (`data/loot_table/entities/armor_stand.json` has no entries)
/// and pops each non-empty equipment slot in `EquipmentSlot.VALUES` order
/// (MAINHAND, OFFHAND, FEET, LEGS, CHEST, HEAD, BODY, SADDLE) at
/// blockPosition.above(); then `kill`(:483-486) removes the stand.
/// `Block.popResource`(:389-399) spawns the ItemEntity at
/// block center ±0.25 (x/z), y = block.y + 0.5 ±0.25 − ITEM half-height
/// 0.125 (`EntityTypes.java:243` sized 0.25×0.25), with no motion
/// (:420-432 factory only constructs; pickup delay 10,
/// `ItemEntity.java:419-421`).
/// Wobble precondition: the first survival hit at game time ~6001 (> 5 over
/// `lastHit` 0) wobbles (event 32, `ArmorStand.java:349-352`); the world is
/// frozen at ~6000 (setup `/time set 6000`), the two driven ticks bring it to
/// ~6003, so the second hit's diff (2) is ≤ 5 and breaks
/// (`ArmorStand.java:353-357`).
/// PATH: equip chest+head → survival attack (wobble) → 2 ticks → attack
/// (break) → RemoveEntities + ItemEntity AddEntities + break sound.
/// EXPECT: stand removed; exactly three ItemEntities in break order
/// [armor_stand (CustomName "Bob"), diamond_chestplate, diamond_helmet] at
/// (x/z 2.5/0.5 ±0.25, y [64.125, 64.625]) / (x/z 2.5/0.5 ±0.25, y [65.125, 65.625]) ×2, each
/// with the constructor toss (y = 0.2, |x|,|z| ≤ 0.1); one
/// `entity.armor_stand.break` sound; the armor_stand stack carries the
/// custom_name component "Bob".
/// WHY: pop order is the source order above; the ±0.25/y bands are the
/// popResource formula with ITEM half-height 0.125; the toss is
/// `ItemEntity.java:74` (`rand*0.2−0.1, 0.2, rand*0.2−0.1`; y quantised by
/// LpVec3 to 0.2000244155527071).
/// DETECTS: missing equipment drops, wrong drop order, the stand item
/// dropping from the wrong height, lost CustomName on the drop, a break
/// without removal, pickup interference (window ≤ ~3 ticks ≪ 10-tick delay).
/// LIMITS: the wobble/break threshold itself is pinned by
/// `combat/edge_targets_stands.rs` (second_punch) and `edge_evt_stock.rs`;
/// this scenario adds the equipment + named-item drops only.
async fn sc_survival_break_drops_equipment_and_named_stand_item(b: &Backend) {
    let c = setup(
        b,
        Env {
            natural: false,
            time: NOON,
            creative: false,
        },
    )
    .await;
    let s = summon(b, &c, "armor_stand", STAND, "{CustomName:\"Bob\"}").await;
    for (slot, item) in [
        ("armor.chest", "diamond_chestplate"),
        ("armor.head", "diamond_helmet"),
    ] {
        ok(
            b,
            &c,
            &format!("item replace entity {SEL} {slot} with minecraft:{item} 1"),
            REPLACE_OK,
        )
        .await;
    }
    b.tick(1).await;
    b.quiet().await;

    // Hit 1: wobble (game time 6000 > lastHit 0 + 5), stand survives.
    let m1 = c.mark();
    c.send(out::attack(s.id));
    let ev1 = wait(b, &c, m1, 5, "first-hit wobble", |ev| {
        entity_events(ev, s.id).contains(&32)
    })
    .await;
    assert!(
        !ev1.iter()
            .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&s.id))),
        "the first hit must wobble, not break (diff > 5):\n{}",
        quiet(&ev1)
    );

    // Hit 2 (the tick(2) advanced game time by 2: diff 2 ≤ 5): break + drops.
    b.tick(2).await;
    let m2 = c.mark();
    c.send(out::attack(s.id));
    let ev2 = wait(b, &c, m2, 5, "stand removal after the second hit", |ev| {
        ev.iter()
            .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&s.id)))
    })
    .await;

    assert!(
        ev2.iter()
            .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&s.id))),
        "the second hit within 5 ticks must break the stand:\n{}",
        quiet(&ev2)
    );
    assert_eq!(
        sound_count(&ev2, "entity.armor_stand.break"),
        1,
        "brokenByAnything plays the break sound once:\n{}",
        quiet(&ev2)
    );

    // Drops: exactly three ItemEntities, in brokenByPlayer → VALUES order.
    let item_kind = vanilla::entity_type("item");
    let items = added(&ev2, item_kind);
    assert_eq!(
        items.len(),
        3,
        "expected 3 ItemEntity drops (stand + chest + head), got {}:\n{}",
        items.len(),
        quiet(&ev2)
    );
    let want_names = ["armor_stand", "diamond_chestplate", "diamond_helmet"];
    for (i, &(t, id, pos, vel)) in items.iter().enumerate() {
        let stack = last_stack(&ev2, id).unwrap_or_else(|| panic!("drop {i} has no DATA_ITEM"));
        assert_eq!(
            stack.name(),
            want_names[i],
            "drop {i} (tick {t}) at {pos:?}: expected {}\n{}",
            want_names[i],
            quiet(&ev2)
        );
        assert_eq!(stack.count, 1, "drop {i} count");
        assert_toss(vel, &format!("drop {i} {}", want_names[i]));
        let (cx, cz, ylo, yhi) = if i == 0 {
            (2.5, 0.5, 64.125, 64.625) // blockPosition (2, 64, 0)
        } else {
            (2.5, 0.5, 65.125, 65.625) // blockPosition.above() (2, 65, 0)
        };
        assert!(
            in_range(pos, cx, cz, 0.25, ylo, yhi),
            "drop {i} {} at {pos:?} outside popResource band \
             (x/z {cx}/{cz} ±0.25, y [{ylo}, {yhi}]):\n{}",
            want_names[i],
            quiet(&ev2)
        );
    }
    // The stand item carries the CustomName component.
    let stand_stack = last_stack(&ev2, items[0].1).unwrap();
    let name = stand_stack
        .components
        .iter()
        .find(|(k, _)| *k == vanilla::component_id("custom_name"))
        .map(|(_, v)| v)
        .unwrap_or_else(|| panic!("armor_stand drop lacks custom_name: {stand_stack:?}"));
    match name {
        Component::Text(t) => assert_eq!(
            t.plain(),
            "Bob",
            "brokenByPlayer copies the stand CustomName onto the drop"
        ),
        other => panic!("custom_name decoded as {other:?}, expected Text"),
    }
    c.assert_healthy();
}

/// VANILLA: an IS_EXPLOSION source on a visible stand takes
/// `ArmorStand.hurtServer:309-312`: `brokenByAnything` (break sound, empty
/// death loot, equipment pops in VALUES order) + `kill` — WITHOUT
/// `brokenByPlayer`, so NO `armor_stand` item drops. The stand is not
/// invisible and not a marker, and a TNT explosion is a blocklike-affecting
/// explosion (`ignoreExplosion:488-491` → false for a visible stand), so it
/// is hit. The `explosion` damage type is in `#minecraft:is_explosion`
/// (`is_explosion.json`) but is NOT in `can_break_armor_stand`
/// (`can_break_armor_stand.json` tag); the no-stand-item contract holds via
/// the IS_EXPLOSION source-check branch ordering (`hurtServer:309` precedes
/// the tag checks), not via the tag relation (validator R3 fold).
/// PATH: equip chest+head on a stand at (8.5, 64, 0.5); owner-less primed
/// TNT `{fuse:0s}` at (8.5, 64, 2.5) explodes on its first tick; 3 bounded
/// ticks.
/// EXPECT: stand removed; one break sound; NO armor_stand item; exactly two
/// equipment drops [diamond_chestplate, diamond_helmet] (by name; the crater
/// block drops are excluded) at (x/z 8.5/0.5 ±0.25, y [65.125, 65.625]), each with the
/// constructor toss (y = 0.2, |x|,|z| ≤ 0.1).
/// WHY: the IS_EXPLOSION branch skips `brokenByPlayer` (source order above);
/// the bands are the popResource formula at blockPosition.above() (8, 65, 0);
/// the toss is `ItemEntity.java:74`.
/// DETECTS: explosions dropping the stand item, dropping no equipment,
/// wrong break order.
/// LIMITS: the explosion break WITHOUT equipment is pinned by
/// `combat/edge_targets_stands.rs::explosion_breaks_without_item`; this
/// adds the equipment-drop variant. The TNT and stand are 8 blocks from the
/// operator home (outside the power-4 damage sphere), so the operator is
/// untouched; the crater's own block drops (670-block blast on the flat
/// terrain) are legitimate ItemEntities and are filtered out by name.
async fn sc_explosion_breaks_dropping_equipment_only(b: &Backend) {
    let c = setup(
        b,
        Env {
            natural: false,
            time: NOON,
            creative: false,
        },
    )
    .await;
    let cell = [8.5, 64.0, 0.5];
    let s = summon(b, &c, "armor_stand", cell, "{}").await;
    for (slot, item) in [
        ("armor.chest", "diamond_chestplate"),
        ("armor.head", "diamond_helmet"),
    ] {
        ok(
            b,
            &c,
            &format!("item replace entity {SEL} {slot} with minecraft:{item} 1"),
            REPLACE_OK,
        )
        .await;
    }
    b.tick(1).await;
    b.quiet().await;

    let mark = c.mark();
    summon(b, &c, "tnt", [8.5, 64.0, 2.5], "{fuse:0s}").await;
    b.tick_bulk(3).await;
    let ev = c.events_since(mark);

    assert!(
        ev.iter()
            .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&s.id))),
        "the explosion must break the stand:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        sound_count(&ev, "entity.armor_stand.break"),
        1,
        "brokenByAnything plays the break sound once:\n{}",
        quiet(&ev)
    );

    let items = added(&ev, vanilla::entity_type("item"));
    let named: Vec<(u64, i32, [f64; 3], [f64; 3], String)> = items
        .iter()
        .filter_map(|&(t, id, pos, vel)| {
            last_stack(&ev, id).map(|s| (t, id, pos, vel, s.name().to_string()))
        })
        .collect();
    assert!(
        !named.iter().any(|(_, _, _, _, n)| n == "armor_stand"),
        "the explosion path must not drop the stand item:\n{}",
        quiet(&ev)
    );
    let want_names = ["diamond_chestplate", "diamond_helmet"];
    let equipment: Vec<_> = named
        .iter()
        .filter(|(_, _, _, _, n)| want_names.contains(&n.as_str()))
        .collect();
    assert_eq!(
        equipment.len(),
        2,
        "expected exactly 2 equipment drops (crater block drops excluded \
         by name), got {}:\n{}",
        equipment.len(),
        quiet(&ev)
    );
    for (i, (t, id, pos, vel, n)) in equipment.iter().enumerate() {
        assert_eq!(
            n,
            &want_names[i],
            "equipment drop {i} (tick {t}) at {pos:?}: expected {}\n{}",
            want_names[i],
            quiet(&ev)
        );
        let stack = last_stack(&ev, *id).unwrap();
        assert_eq!(stack.count, 1, "drop {i} count");
        assert_toss(*vel, &format!("drop {i} {n}"));
        assert!(
            in_range(*pos, 8.5, 0.5, 0.25, 65.125, 65.625),
            "drop {i} {n} at {pos:?} outside the popResource band \
             (x/z 8.5/0.5 ±0.25, y [65.125, 65.625]):\n{}",
            quiet(&ev)
        );
    }
    c.assert_healthy();
}

dual! {
    item_replace_equips_stand_slots_and_rejects_body / stock_item_replace_equips_stand_slots_and_rejects_body => sc_item_replace_equips_stand_slots_and_rejects_body();
    survival_break_drops_equipment_and_named_stand_item / stock_survival_break_drops_equipment_and_named_stand_item => sc_survival_break_drops_equipment_and_named_stand_item();
    explosion_breaks_dropping_equipment_only / stock_explosion_breaks_dropping_equipment_only => sc_explosion_breaks_dropping_equipment_only();
}
