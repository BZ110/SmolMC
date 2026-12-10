//! Per-type accessors (baby, variants, sheep wool, creeper state, saddle),
//! `ClientboundSetEquipmentPacket` order and change detection, and
//! `ClientboundUpdateAttributesPacket` for mobs (`edge_sync`).
//! Status: awaiting independent validation.
//!
//! Indices: `AgeableMob` 16 baby, 17 age locked; `Sheep` 18 wool byte (low
//! nibble colour, 0x10 sheared); `Cow` 18 variant, 19 sound variant; `Pig` 18
//! boost time, 19 variant, 20 sound variant; `Chicken` 18 variant; `Zombie`
//! 16 baby; `Creeper` 16 swell dir (default -1), 17 powered, 18 ignited.
//! Equipment slot ordinals (`world/entity/EquipmentSlot.java`): MAINHAND 0,
//! OFFHAND 1, FEET 2, LEGS 3, CHEST 4, HEAD 5, BODY 6, SADDLE 7.
use super::edge_sync_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{AttributeSnapshot, Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Event, Spec};
use crate::vanilla_likeness::vanilla;

fn f(v: f32) -> MetaValue {
    MetaValue::Float(v)
}
fn byte(v: i8) -> MetaValue {
    MetaValue::Byte(v)
}
fn yes() -> MetaValue {
    MetaValue::Bool(true)
}

/// VANILLA: `AgeableMob.readAdditionalSaveData` → `setAge(Age)` sets
///   `DATA_BABY_ID` = age < 0; `Zombie.readAdditionalSaveData` →
///   `setBaby(IsBaby)` (index 16); `Cow/Pig/Chicken.readAdditionalSaveData`
///   → `VariantUtils.readVariant("variant")`, defaults
///   `getDefaultOrAny(..., TEMPERATE)`; `Sheep` `Color`
///   (`DyeColor.LEGACY_ID_CODEC`) and `Sheared` pack into one byte;
///   `Creeper` `powered` and `ignited` (`ignite()`). Variant serializers write
///   the synchronised registry id. Only non-default values pair.
/// EXPECT (pairing metadata, all summoned with NoAI):
///   cow Age -1 → [(9,10),(15,1),(16,true)]; cow Age 0 / Age 1 → no 16;
///   zombie IsBaby → [(9,20),(15,1),(16,true)]; cow variant cold → (18,
///   holder cold), temperate → no 18; pig variant warm → (19, holder warm);
///   chicken variant cold → (18, holder cold); sheep Color 14 + Sheared →
///   (18, 30); Color 15 → (18, 15); Sheared only → (18, 16); {} → no 18;
///   creeper powered → (17, true); ignited → (18, true); no row sends 16 for
///   a creeper (swell dir stays at its default -1 until a tick).
/// DETECTS: per-type accessors missing or on wrong indices, variants as
///   names or wrong registries, baby boundary at Age 0, sheared bit lost.
async fn type_accessors(bk: &Backend) {
    let op = op_join(bk, OP).await;
    let cold_cow = MetaValue::Holder(holder(&op, "cow_variant", "cold"));
    let warm_pig = MetaValue::Holder(holder(&op, "pig_variant", "warm"));
    let cold_chicken = MetaValue::Holder(holder(&op, "chicken_variant", "cold"));
    let base10 = vec![(9u8, f(10.0)), (15, byte(1))];
    let with = |base: &Vec<(u8, MetaValue)>, extra: &[(u8, MetaValue)]| {
        let mut v = base.clone();
        v.extend_from_slice(extra);
        v.sort_by_key(|(k, _)| *k);
        v
    };
    let sheep = vec![(9u8, f(8.0)), (15, byte(1))];
    let mob20 = vec![(9u8, f(20.0)), (15, byte(1))];
    let rows: Vec<(&str, &str, Vec<(u8, MetaValue)>)> = vec![
        ("cow", "Age:-1", with(&base10, &[(16, yes())])),
        ("cow", "Age:0", base10.clone()),
        ("cow", "Age:1", base10.clone()),
        ("zombie", "IsBaby:1b", with(&mob20, &[(16, yes())])),
        (
            "cow",
            "variant:\"minecraft:cold\"",
            with(&base10, &[(18, cold_cow)]),
        ),
        ("cow", "variant:\"minecraft:temperate\"", base10.clone()),
        (
            "pig",
            "variant:\"minecraft:warm\"",
            with(&base10, &[(19, warm_pig)]),
        ),
        (
            "chicken",
            "variant:\"minecraft:cold\"",
            with(&vec![(9u8, f(4.0)), (15, byte(1))], &[(18, cold_chicken)]),
        ),
        (
            "sheep",
            "Color:14b,Sheared:1b",
            with(&sheep, &[(18, byte(30))]),
        ),
        ("sheep", "Color:15b", with(&sheep, &[(18, byte(15))])),
        ("sheep", "Sheared:1b", with(&sheep, &[(18, byte(16))])),
        ("sheep", "Color:0b", sheep.clone()),
        ("creeper", "powered:1b", with(&mob20, &[(17, yes())])),
        ("creeper", "ignited:1b", with(&mob20, &[(18, yes())])),
    ];
    let mut failures = Vec::new();
    for (i, (kind, nbt, want)) in rows.iter().enumerate() {
        let pos = [
            3.5 + 3.0 * (i % 5) as f64,
            64.0,
            -6.5 + 4.0 * (i / 5) as f64,
        ];
        let mark = op.mark();
        let id = summon(bk, &op, &op, kind, pos, &format!("{{NoAI:1b,{nbt}}}")).await;
        let ev = op.events_since(mark);
        let got = pairing_data(&ev, id);
        if got.as_ref() != Some(want) {
            failures.push(format!("{kind} {{{nbt}}}: expected {want:?}, got {got:?}"));
        }
    }
    assert!(
        failures.is_empty(),
        "pairing metadata rows:\n{}",
        failures.join("\n")
    );
    op.assert_healthy();
}

/// VANILLA: `Creeper.tick`: `if (isIgnited()) setSwellDir(1)` (index 16,
///   default -1); `Sheep` `/data merge` → `setColor` changes only the colour
///   nibble of the wool byte.
/// EXPECT: ignited creeper: one tick → SetEntityData exactly [(16, 1)]; a
///   sheared red sheep merged to {Color:1b} → exactly [(18, 0x11)].
/// DETECTS: swell direction not synced, colour change clearing the sheared
///   bit, extra fields resent.
async fn creeper_swell_and_sheep_merge(bk: &Backend) {
    let op = op_join(bk, OP).await;
    let creeper = summon(
        bk,
        &op,
        &op,
        "creeper",
        [4.5, 64.0, 3.5],
        "{NoAI:1b,ignited:1b}",
    )
    .await;
    let sheep = summon(
        bk,
        &op,
        &op,
        "sheep",
        [4.5, 64.0, -3.5],
        "{NoAI:1b,Color:14b,Sheared:1b}",
    )
    .await;
    let mark = op.mark();
    bk.tick(1).await;
    bk.quiet().await;
    let ev = op.events_since(mark);
    assert_eq!(
        data_packets(&ev, creeper),
        vec![vec![(16, MetaValue::Int(1))]],
        "ignited creeper's first tick:\n{}",
        quiet(&ev)
    );
    let ev = cmd(
        bk,
        &op,
        "data merge entity @e[type=minecraft:sheep,limit=1] {Color:1b}",
        "commands.data.entity.modified",
    )
    .await;
    assert_eq!(
        data_packets(&ev, sheep),
        vec![vec![(18, byte(0x11))]],
        "sheared sheep recoloured orange:\n{}",
        quiet(&ev)
    );
    op.assert_healthy();
}

/// VANILLA: `server/level/ServerEntity.java` `sendPairingData`: one
///   SetEquipment with every NON-EMPTY slot in `EquipmentSlot.VALUES` order;
///   `ClientboundSetEquipmentPacket.write` writes `slot.ordinal()` with the
///   0x80 continue bit. `LivingEntity.lastEquipmentItems` starts as all
///   `ItemStack.EMPTY`, so the mob's first tick (`detectEquipmentUpdates` →
///   `collectEquipmentChanges` over `VALUES`) re-sends every loaded slot and
///   applies item modifiers (`ArmorMaterial.createAttributes`: ARMOR +defense
///   `minecraft:armor.<type>` ADD_VALUE; iron boots 2, diamond helmet 3).
/// EXPECT: zombie summoned with equipment given in NBT order head, mainhand,
///   feet, offhand → pairing SetEquipment [(0 iron_sword), (1 shield), (2
///   iron_boots), (5 diamond_helmet)]; after one tick exactly one more
///   SetEquipment with the same four slots, and an UpdateAttributes whose
///   armor entry has base 2.0 and modifiers [(armor.boots, 2, 0),
///   (armor.helmet, 3, 0)].
/// DETECTS: NBT order instead of slot order, empty slots sent, armour
///   modifiers not synced, no first-tick resend.
async fn equipment_pairing_order(bk: &Backend) {
    let op = op_join(bk, OP).await;
    let mark = op.mark();
    let id = summon(
        bk,
        &op,
        &op,
        "zombie",
        [4.5, 64.0, 0.5],
        "{NoAI:1b,equipment:{head:{id:\"minecraft:diamond_helmet\"},mainhand:{id:\"minecraft:iron_sword\"},feet:{id:\"minecraft:iron_boots\"},offhand:{id:\"minecraft:shield\"}}}",
    )
    .await;
    let ev = op.events_since(mark);
    let slots = vec![
        (0u8, "iron_sword".to_string(), 1),
        (1, "shield".into(), 1),
        (2, "iron_boots".into(), 1),
        (5, "diamond_helmet".into(), 1),
    ];
    let pair = pairing(&ev, id);
    assert_eq!(
        equipment_packets(&pair, id),
        vec![slots.clone()],
        "pairing SetEquipment:\n{}",
        quiet(&ev)
    );
    let mark = op.mark();
    bk.tick(1).await;
    bk.quiet().await;
    let ev = op.events_since(mark);
    assert_eq!(
        equipment_packets(&ev, id),
        vec![slots],
        "first tick re-sends every loaded slot (lastEquipmentItems starts empty):\n{}",
        quiet(&ev)
    );
    let armor = attribute_updates(&ev, id, "armor");
    assert_eq!(
        armor,
        vec![(
            2.0,
            vec![
                ("minecraft:armor.boots".to_string(), 2.0, 0),
                ("minecraft:armor.helmet".to_string(), 3.0, 0)
            ]
        )],
        "armor attribute sync after the equipment tick:\n{}",
        quiet(&ev)
    );
    op.assert_healthy();
}

/// VANILLA: `/item replace entity` (`ItemCommands`) → `Mob.setItemSlot`
///   without a packet; the next `LivingEntity.tick` → `detectEquipmentUpdates`
///   sends ONE SetEquipment with all changed slots in `VALUES` order;
///   unchanged ticks send none; removal sends the slot with an empty stack.
/// EXPECT: settled zombie; replace head (leather_helmet) then mainhand
///   (stone_sword) before one tick → [(0 stone_sword), (5 leather_helmet)];
///   next tick → nothing; mainhand → air, tick → [(0 air)]; pig saddle slot
///   via `saddle` → [(7 saddle)].
/// DETECTS: per-command packets, command order instead of slot order,
///   resending unchanged slots, saddle as metadata instead of slot 7.
async fn equipment_change_detection(bk: &Backend) {
    let op = op_join(bk, OP).await;
    let z = summon(bk, &op, &op, "zombie", [4.5, 64.0, 0.5], "{NoAI:1b}").await;
    let pig = summon(bk, &op, &op, "pig", [4.5, 64.0, 4.5], "{NoAI:1b}").await;
    bk.tick(2).await;
    bk.quiet().await;
    let rep = "commands.item.entity.replace.success.single.known_item";
    let zs = "@e[type=minecraft:zombie,limit=1]";
    let mark = op.mark();
    cmd(
        bk,
        &op,
        &format!("item replace entity {zs} armor.head with minecraft:leather_helmet"),
        rep,
    )
    .await;
    cmd(
        bk,
        &op,
        &format!("item replace entity {zs} weapon.mainhand with minecraft:stone_sword"),
        rep,
    )
    .await;
    cmd(
        bk,
        &op,
        "item replace entity @e[type=minecraft:pig,limit=1] saddle with minecraft:saddle",
        rep,
    )
    .await;
    bk.tick(1).await;
    bk.quiet().await;
    let ev = op.events_since(mark);
    assert_eq!(
        equipment_packets(&ev, z),
        vec![vec![
            (0, "stone_sword".to_string(), 1),
            (5, "leather_helmet".into(), 1)
        ]],
        "one packet in slot order after the tick:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        equipment_packets(&ev, pig),
        vec![vec![(7, "saddle".to_string(), 1)]],
        "saddle slot 7:\n{}",
        quiet(&ev)
    );
    let mark = op.mark();
    bk.tick(1).await;
    bk.quiet().await;
    let ev = op.events_since(mark);
    assert!(
        equipment_packets(&ev, z).is_empty(),
        "unchanged tick sends no SetEquipment:\n{}",
        quiet(&ev)
    );
    let mark = op.mark();
    cmd(
        bk,
        &op,
        &format!("item replace entity {zs} weapon.mainhand with minecraft:air"),
        rep,
    )
    .await;
    bk.tick(1).await;
    bk.quiet().await;
    let ev = op.events_since(mark);
    assert_eq!(
        equipment_packets(&ev, z),
        vec![vec![(0, "air".to_string(), 0)]],
        "cleared main hand:\n{}",
        quiet(&ev)
    );
    op.assert_healthy();
}

/// (base, modifiers) of every UpdateAttributes entry for `attr` on `id`.
fn attribute_updates(ev: &[Event], id: i32, attr: &str) -> Vec<(f64, Vec<(String, f64, i32)>)> {
    let want = vanilla::attribute(attr);
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::UpdateAttributes { id: i, values } if *i == id => Some(values.clone()),
            _ => None,
        })
        .flatten()
        .filter(|a: &AttributeSnapshot| a.attribute == want)
        .map(|a| (a.base, a.modifiers))
        .collect()
}

/// Waits for and returns the attributes of the first UpdateAttributes for
/// `id` after `mark`.
async fn next_attributes(
    bk: &Backend,
    c: &Client,
    mark: usize,
    id: i32,
    what: &str,
) -> Vec<AttributeSnapshot> {
    let ev = wait(bk, c, mark, 10, what, |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::UpdateAttributes { id: i, .. } if i == id))
    })
    .await;
    ev.iter()
        .find_map(|e| match &e.pkt {
            Cb::UpdateAttributes { id: i, values } if *i == id => Some(values.clone()),
            _ => None,
        })
        .unwrap()
}

/// VANILLA: `Zombie.readAdditionalSaveData` → `setBaby` →
///   `getAttribute(MOVEMENT_SPEED)` (creates the instance) and, for a baby,
///   `SPEED_MODIFIER_BABY` = (`minecraft:baby`, 0.5, ADD_MULTIPLIED_BASE 1);
///   `Zombie.createAttributes` speed 0.23000000417232513. `sendPairingData`
///   sends `getSyncableAttributes()` (created, client-syncable instances);
///   modifiers in insertion order (`Object2ObjectArrayMap`).
///   `MobEffects.SPEED`: (`minecraft:effect.speed`, 0.20000000298023224 *
///   (amp + 1), ADD_MULTIPLIED_TOTAL 2); `SLOWNESS`: (`effect.slowness`,
///   -0.15000000596046448 * (amp + 1), 2). `LivingEntity.onEffectAdded` /
///   `onEffectsRemoved` change the instance → `AttributeMap
///   .onAttributeModified` → `ServerEntity.sendDirtyEntityData` sends exactly
///   the dirty syncable instances.
/// EXPECT: baby zombie pairing has movement_speed (0.23F, [(baby, 0.5, 1)]);
///   adult (0.23F, []); `/effect give <baby> speed 30 1 true` → next
///   UpdateAttributes = [movement_speed (0.23F, [(baby, .5, 1), (effect.speed,
///   0.4000000059604645, 2)])]; slowness 30 0 → [.., (effect.slowness,
///   -0.15000000596046448, 2)] appended; clear speed → [(baby), (slowness)].
/// DETECTS: baby speed not synced, effect modifiers absent or with wrong
///   amplifier scaling/operation, unrelated attributes resent.
async fn speed_modifiers(bk: &Backend) {
    let op = op_join(bk, OP).await;
    let base = 0.23000000417232513;
    let baby_m = ("minecraft:baby".to_string(), 0.5, 1);
    let speed_m = (
        "minecraft:effect.speed".to_string(),
        0.20000000298023224 * 2.0,
        2,
    );
    let slow_m = (
        "minecraft:effect.slowness".to_string(),
        -0.15000000596046448,
        2,
    );
    for (nbt, want) in [
        ("{NoAI:1b,IsBaby:1b}", vec![baby_m.clone()]),
        ("{NoAI:1b}", vec![]),
    ] {
        let mark = op.mark();
        let id = summon(
            bk,
            &op,
            &op,
            "zombie",
            [4.5, 64.0, -2.5 + 5.0 * want.len() as f64],
            nbt,
        )
        .await;
        let ev = op.events_since(mark);
        let pair = pairing(&ev, id);
        assert_eq!(
            attribute_updates(&pair, id, "movement_speed"),
            vec![(base, want)],
            "zombie {nbt} pairing movement_speed:\n{}",
            quiet(&ev)
        );
    }
    let baby = "@e[type=minecraft:zombie,nbt={IsBaby:1b},limit=1]";
    let id = {
        let ev = op.st().events.clone();
        ev.iter()
            .filter_map(|e| match e.pkt {
                Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("zombie") => {
                    Some(id)
                }
                _ => None,
            })
            .next()
            .unwrap()
    };
    let give = "commands.effect.give.success.single";
    let steps = [
        (
            format!("effect give {baby} minecraft:speed 30 1 true"),
            give,
            vec![baby_m.clone(), speed_m.clone()],
        ),
        (
            format!("effect give {baby} minecraft:slowness 30 0 true"),
            give,
            vec![baby_m.clone(), speed_m, slow_m.clone()],
        ),
        (
            format!("effect clear {baby} minecraft:speed"),
            "commands.effect.clear.specific.success.single",
            vec![baby_m, slow_m],
        ),
    ];
    for (command, key, want) in steps {
        let mark = op.mark();
        cmd(bk, &op, &command, key).await;
        let got = next_attributes(bk, &op, mark, id, &command).await;
        let shown: Vec<_> = got
            .iter()
            .map(|a| (attr_name(a.attribute), a.base, a.modifiers.clone()))
            .collect();
        assert_eq!(
            shown,
            vec![("movement_speed", base, want)],
            "UpdateAttributes after `/{command}`"
        );
    }
    op.assert_healthy();
}

sync_cases! {
    per_type_accessors_pair_only_non_default_values: type_accessors();
    creeper_swell_dir_and_sheep_colour_merge_send_single_values: creeper_swell_and_sheep_merge();
    pairing_equipment_is_slot_ordered_and_resent_on_first_tick: equipment_pairing_order();
    mob_equipment_changes_batch_per_tick_in_slot_order: equipment_change_detection();
    baby_and_effect_speed_modifiers_sync_through_update_attributes: speed_modifiers();
}

/// Attribute registry name for a wire id (`BuiltInRegistries.ATTRIBUTE`).
fn attr_name(id: i32) -> &'static str {
    vanilla::ATTRIBUTES
        .get(id as usize)
        .copied()
        .unwrap_or("<invalid attribute>")
}
