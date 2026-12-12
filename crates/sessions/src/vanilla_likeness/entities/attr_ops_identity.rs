//! H3 attribute-system slice D: modifier id uniqueness, removal, and
//! transient vs permanent semantics. Status: Awaiting validation.
//!
//! Source trace (`unz/net/minecraft/`):
//! - `world/entity/ai/attributes/AttributeInstance.java:77-86`
//!   `addModifier`: `modifierById.putIfAbsent` — a second modifier with the
//!   same id THROWS `IllegalArgumentException("Modifier is already applied on
//!   this attribute!")`; the map is PER INSTANCE (:26), so the same id on two
//!   different attributes is fine.
//! - `server/commands/AttributeCommand.java:172-185` `addModifier`: the
//!   command pre-checks `hasModifier(id)` and fails with
//!   `commands.attribute.failed.modifier_already_present` (lang "Modifier %s
//!   is already present on attribute %s for entity %s"; args reordered by the
//!   lambda at :41-44 to (modifier, attribute, target)); success adds a
//!   PERMANENT modifier (`addPermanentModifier`, :107-110) and reports lang
//!   `commands.attribute.modifier.add.success` = "Added modifier %s to
//!   attribute %s for entity %s".
//! - `AttributeCommand.java:187-198` `removeModifier`: missing id fails with
//!   `commands.attribute.failed.no_modifier` (lang "Attribute %s for entity
//!   %s has no modifier %s"; lambda :38-40 reorders to (attribute, target,
//!   modifier)); `removeModifier(id)` (AttributeInstance.java:132-143) drops
//!   the id from `modifierById`, the operation map AND `permanentModifiers`,
//!   so re-adding the same id afterwards is allowed.
//! - `AttributeInstance.java:88-99` transient vs permanent:
//!   `addOrUpdateTransientModifier` REPLACES by id (put), `addTransientModifier`
//!   goes through the throwing `addModifier` but is NOT recorded in
//!   `permanentModifiers`; `pack()` (:207-209) serializes ONLY
//!   `permanentModifiers`, and `apply()` (:211-224) records every packed
//!   modifier as permanent. The saved `attributes` tag
//!   (`LivingEntity.addAdditionalSaveData`, LivingEntity.java:767) therefore
//!   shows permanent modifiers only — while the WIRE
//!   (`ClientboundUpdateAttributesPacket.java:34` -> `getModifiers()` =
//!   `modifierById.values()`) shows transient modifiers too (e.g. the zombie
//!   baby modifier, `Zombie.setBaby` :188-199 via `addTransientModifier`).
//! - NBT shape of one packed instance (`AttributeInstance.Packed.CODEC`,
//!   AttributeInstance.java:226-232): `{id: <attribute holder string>, base:
//!   double (always present), modifiers: [{id, amount, operation}...]}`
//!   (field order irrelevant for the substring assertions; `operation` is the
//!   enum name `add_value`/`add_multiplied_base`/`add_multiplied_total`,
//!   AttributeModifier.java:26-32,43-48).
//!
//! SmolMC has no `/attribute` and no attribute map, so the mutation commands
//! are red there (known MISSING family); the dual wire halves stay red until
//! the pairing UpdateAttributes exists (attr_base_matrix). Stock witnesses
//! carry the executable contract.
use super::attr_base_support::*;
use super::edge_phys_support::*;
use crate::vanilla_likeness::harness::Client;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::vanilla;

const SMOL_KEY: &str = "commands.attribute.";

async fn attr_cmd(b: &Backend, w: &Client, command: &str, stock_line: &str) {
    cmd(b, w, command, stock_line, SMOL_KEY).await;
}

/// VANILLA: duplicate-id rejection with the value unchanged.
/// PATH: `modifier add custom:dup 1 add_value` (success, permanent) -> second
///   `modifier add custom:dup ...` -> `AttributeCommand.java:176-177`
///   `hasModifier` pre-check fails -> lang
///   `commands.attribute.failed.modifier_already_present`; the throw site
///   `AttributeInstance.addModifier:77-86` is unreachable through the command
///   (the pre-check fires first) — the observable contract is the failure
///   line + unchanged state.
/// EXPECT: dual — after the successful add, an UpdateAttributes row
///   (max_health, 10.0, [(custom:dup, 1.0, 0)]) arrives; the duplicate fails
///   with "Modifier custom:dup is already present on attribute Max Health for
///   entity AttrDup"; `modifier value get custom:dup` still reports 1.0;
///   `get` max_health still reports 11.0 (10 + 1, applied exactly once); and
///   NO packet for the cow ever carries custom:dup twice.
/// WHY: `addPermanentModifier` records one entry; a second application would
///   double the ADD_VALUE sum (AttributeInstance.java:170-172).
/// DETECTS: duplicate silently accepted (double value), duplicate wrongly
///   rejected the first time, removal of the first by the second.
/// LIMITS: stock-only command channel in practice (SmolMC lacks
///   `/attribute` -> red MISSING).
async fn modifier_duplicate_id_rejected(b: &Backend) {
    let w = watcher(b).await;
    let mark = w.mark();
    let cow = summon(
        b,
        &w,
        "cow",
        [SITE_X, GROUND, SITE_Z],
        "{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"AttrDup\"}",
    )
    .await;
    let sel = "@e[name=AttrDup,limit=1]";
    let mh = vanilla::attribute("max_health");
    attr_cmd(
        b,
        &w,
        &format!("attribute {sel} minecraft:max_health modifier add custom:dup 1 add_value"),
        "Added modifier custom:dup to attribute Max Health for entity AttrDup",
    )
    .await;
    b.until(
        &w,
        8,
        "UpdateAttributes cow max_health [(custom:dup, 1.0, 0)]",
        |st| {
            st.events[mark..].iter().any(|e| match &e.pkt {
                Cb::UpdateAttributes { id, values } if *id == cow => values.iter().any(|v| {
                    v.attribute == mh
                        && (v.base - 10.0).abs() < 1e-12
                        && v.modifiers == vec![("custom:dup".to_string(), 1.0_f64, 0_i32)]
                }),
                _ => false,
            })
        },
    )
    .await;
    // The duplicate: exact failure line (lambda arg order modifier, attribute,
    // target — AttributeCommand.java:41-44 + lang).
    attr_cmd(
        b,
        &w,
        &format!("attribute {sel} minecraft:max_health modifier add custom:dup 1 add_value"),
        "Modifier custom:dup is already present on attribute Max Health for entity AttrDup",
    )
    .await;
    // State unchanged: modifier value still 1.0, computed value still 11.0.
    attr_cmd(
        b,
        &w,
        &format!("attribute {sel} minecraft:max_health modifier value get custom:dup"),
        "The value of modifier custom:dup on attribute Max Health for entity AttrDup is 1.0",
    )
    .await;
    attr_cmd(
        b,
        &w,
        &format!("attribute {sel} minecraft:max_health get"),
        "The value of attribute Max Health for entity AttrDup is 11.0",
    )
    .await;
    b.tick(2).await;
    b.quiet().await;
    // No packet for the cow ever applied custom:dup twice.
    let ev = w.events_since(mark);
    for (_, rows) in attr_packets(&ev, cow) {
        if let Some((_, mods)) = row_for(rows, "max_health") {
            let n = mods.iter().filter(|(id, _, _)| id == "custom:dup").count();
            assert!(
                n <= 1,
                "duplicate custom:dup applied {} times:\n{}",
                n,
                quiet(&ev)
            );
        }
    }
    w.assert_healthy();
}

dual! {
    modifier_duplicate_id_rejected_value_unchanged / stock_witness_modifier_duplicate_id_rejected_value_unchanged => modifier_duplicate_id_rejected();
}

/// VANILLA: removing an id that does not exist fails with the exact line
///   (lang `commands.attribute.failed.no_modifier` = "Attribute %s for entity
///   %s has no modifier %s", lambda order attribute, target, modifier —
///   AttributeCommand.java:38-40, 187-198); removal of an existing id
///   restores the base value; re-adding the SAME id afterwards succeeds
///   (`removeModifier` cleared `modifierById`, AttributeInstance.java:132-143,
///   so `putIfAbsent` in `addModifier`:78 no longer sees a collision).
/// EXPECT: stock — "Attribute Max Health for entity AttrRem has no modifier
///   custom:gone" for the missing remove; add custom:x 2 -> `get` 12.0;
///   remove custom:x -> "Removed modifier custom:x from attribute Max Health
///   for entity AttrRem" -> `get` 10.0; add custom:x 5 -> `get` 15.0.
/// WHY: cow max_health base 10.0 (AbstractCow.java:60); ADD_VALUE sums.
/// DETECTS: missing-id remove succeeding, stale value after removal,
///   re-add rejected (id remembered after removal), wrong lang arg order.
/// LIMITS: stock-only; fresh named cow; console source.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_witness_modifier_remove_missing_and_readd() {
    let b = Backend::stock("smolmc-flat").await;
    // watcher() joins an observer (which loads the chunks the @e[name=...]
    // selectors scan), disables natural spawning, FREEZES the tick loop and
    // parks the observer at W_POS (edge_phys_support.rs:96-121) — the explicit
    // freeze of the first revision is replaced by this proven setup.
    let _w = watcher(&b).await;
    let Backend::Stock(s) = &b else {
        unreachable!()
    };
    s.summon(
        "minecraft:cow",
        [SITE_X, GROUND, SITE_Z],
        Some("{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"AttrRem\"}"),
    )
    .await;
    let sel = "@e[name=AttrRem,limit=1]";
    // Missing id: exact failure line (lang order attribute, target, modifier).
    s.run(
        &format!("attribute {sel} minecraft:max_health modifier remove custom:gone"),
        "Attribute Max Health for entity AttrRem has no modifier custom:gone",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:max_health modifier add custom:x 2 add_value"),
        "Added modifier custom:x to attribute Max Health for entity AttrRem",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:max_health get"),
        "The value of attribute Max Health for entity AttrRem is 12.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:max_health modifier remove custom:x"),
        "Removed modifier custom:x from attribute Max Health for entity AttrRem",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:max_health get"),
        "The value of attribute Max Health for entity AttrRem is 10.0",
    )
    .await;
    // Re-adding the SAME id after removal must succeed (uniqueness is
    // against the current state, AttributeInstance.java:77-86, 132-143).
    s.run(
        &format!("attribute {sel} minecraft:max_health modifier add custom:x 5 add_value"),
        "Added modifier custom:x to attribute Max Health for entity AttrRem",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:max_health get"),
        "The value of attribute Max Health for entity AttrRem is 15.0",
    )
    .await;
}

/// VANILLA: modifier ids are unique PER ATTRIBUTE INSTANCE
///   (`AttributeInstance.modifierById`, AttributeInstance.java:26,77-86) —
///   the same id on two attributes is not a collision.
/// EXPECT: stock — cow "AttrShared": `max_health modifier add custom:shared 1
///   add_value` succeeds (value 11.0) AND `armor modifier add custom:shared 2
///   add_value` succeeds (value 2.0); neither fails with
///   modifier_already_present.
/// WHY: uniqueness lives in the per-instance map; a global id registry would
///   wrongly reject the second add.
/// DETECTS: globally-unique id enforcement, cross-attribute modifier bleed
///   (max_health value would become 13.0 or 12.0 if the modifiers crossed).
/// LIMITS: stock-only; fresh named cow.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_witness_same_modifier_id_on_two_attributes() {
    let b = Backend::stock("smolmc-flat").await;
    // watcher() joins an observer (which loads the chunks the @e[name=...]
    // selectors scan), disables natural spawning, FREEZES the tick loop and
    // parks the observer at W_POS (edge_phys_support.rs:96-121) — the explicit
    // freeze of the first revision is replaced by this proven setup.
    let _w = watcher(&b).await;
    let Backend::Stock(s) = &b else {
        unreachable!()
    };
    s.summon(
        "minecraft:cow",
        [SITE_X, GROUND, SITE_Z],
        Some("{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"AttrShared\"}"),
    )
    .await;
    let sel = "@e[name=AttrShared,limit=1]";
    s.run(
        &format!("attribute {sel} minecraft:max_health modifier add custom:shared 1 add_value"),
        "Added modifier custom:shared to attribute Max Health for entity AttrShared",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:armor modifier add custom:shared 2 add_value"),
        "Added modifier custom:shared to attribute Armor for entity AttrShared",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:max_health get"),
        "The value of attribute Max Health for entity AttrShared is 11.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:armor get"),
        "The value of attribute Armor for entity AttrShared is 2.0",
    )
    .await;
}

/// VANILLA: the `attributes` NBT tag applies as PERMANENT modifiers.
///   `LivingEntity.readAdditionalSaveData` (LivingEntity.java:817-825) reads
///   `attributes` with `AttributeInstance.Packed.LIST_CODEC` and calls
///   `AttributeMap.apply` -> `AttributeInstance.apply` (:211-224): base set,
///   every packed modifier put into `modifierById` + its operation map +
///   `permanentModifiers`, then dirty. Materialisation happens during
///   `/summon` load, BEFORE pairing.
/// PATH: summon NBT `attributes:[{id:"minecraft:movement_speed",base:0.25d,
///   modifiers:[{id:"custom:p1",amount:0.5d,operation:"add_multiplied_base"},
///   {id:"custom:t1",amount:1.0d,operation:"add_multiplied_total"}]}]`.
/// EXPECT: dual — the pairing UpdateAttributes carries a movement_speed row
///   (base 0.25, modifiers [(custom:p1, 0.5, op 1), (custom:t1, 1.0, op 2)])
///   in tag order, and NO other row: max_health is never materialised on this
///   path (module-doc trace in attr_base_matrix — `getValue` reads without
///   creating an instance), so the packet holds exactly the one applied row.
/// WHY: operation ids from AttributeModifier.Operation (:28): add_value 0,
///   add_multiplied_base 1, add_multiplied_total 2; `apply` preserves the
///   packed list order in `modifierById` (Object2ObjectArrayMap).
/// DETECTS: attributes tag ignored, base dropped, modifiers dropped or
///   re-ordered, op ids wrong.
/// LIMITS: stock honours summon NBT; SmolMC's `/summon` ignores mob NBT
///   (ENT-edge_sync-04 mask) and sends no pairing attributes (attr_base
///   reds), so the SmolMC half is red on both counts.
async fn nbt_attributes_tag_applies(b: &Backend) {
    let w = watcher(b).await;
    let mark = w.mark();
    let nbt = concat!(
        "{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"AttrNbt\",",
        "attributes:[{id:\"minecraft:movement_speed\",base:0.25d,modifiers:[",
        "{id:\"custom:p1\",amount:0.5d,operation:\"add_multiplied_base\"},",
        "{id:\"custom:t1\",amount:1.0d,operation:\"add_multiplied_total\"}]}]}",
    );
    let cow = summon(b, &w, "cow", [SITE_X, GROUND, SITE_Z], nbt).await;
    let want: Vec<(String, f64, i32)> = vec![
        ("custom:p1".to_string(), 0.5, 1),
        ("custom:t1".to_string(), 1.0, 2),
    ];
    b.until(
        &w,
        10,
        "pairing UpdateAttributes cow movement_speed NBT-applied row",
        move |st| {
            st.events[mark..].iter().any(|e| match &e.pkt {
                Cb::UpdateAttributes { id, values } if *id == cow => {
                    row_for(values, "movement_speed")
                        .is_some_and(|(base, mods)| (base - 0.25).abs() < 1e-12 && *mods == want)
                }
                _ => false,
            })
        },
    )
    .await;
    w.assert_healthy();
}

dual! {
    nbt_attributes_tag_applies_permanent_modifiers / stock_witness_nbt_attributes_tag_applies_permanent_modifiers => nbt_attributes_tag_applies();
}

/// VANILLA: the computed value of the NBT-applied instance and its pack
///   round-trip. ((0.25 + 0.25*0.5) * (1+1.0)) = 0.75 via
///   `calculateValue` (:165-188); `/data get entity ... attributes` renders
///   `AttributeMap.pack()` (permanent-only) through
///   `NbtUtils.toPrettyComponent`.
/// EXPECT: stock — `movement_speed get` -> "The value of attribute Speed for
///   entity AttrNbt2 is 0.75"; `data get entity @e[name=AttrNbt2,limit=1]
///   attributes` contains `id: "custom:p1"` and `id: "custom:t1"` (both
///   permanent, so packed) and `base: 0.25d`.
/// WHY: 0.25+0.125 = 0.375 exact; *2 = 0.75 exact in binary doubles.
/// DETECTS: value computed without the applied modifiers, pack dropping
///   permanent modifiers, base not stored.
/// LIMITS: stock-only; fresh named cow summoned with the attributes tag.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_witness_nbt_attributes_value_and_pack() {
    let b = Backend::stock("smolmc-flat").await;
    // watcher() joins an observer (which loads the chunks the @e[name=...]
    // selectors scan), disables natural spawning, FREEZES the tick loop and
    // parks the observer at W_POS (edge_phys_support.rs:96-121) — the explicit
    // freeze of the first revision is replaced by this proven setup.
    let _w = watcher(&b).await;
    let Backend::Stock(s) = &b else {
        unreachable!()
    };
    let nbt = concat!(
        "{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"AttrNbt2\",",
        "attributes:[{id:\"minecraft:movement_speed\",base:0.25d,modifiers:[",
        "{id:\"custom:p1\",amount:0.5d,operation:\"add_multiplied_base\"},",
        "{id:\"custom:t1\",amount:1.0d,operation:\"add_multiplied_total\"}]}]}",
    );
    s.summon("minecraft:cow", [SITE_X, GROUND, SITE_Z], Some(nbt))
        .await;
    let sel = "@e[name=AttrNbt2,limit=1]";
    s.run(
        &format!("attribute {sel} minecraft:movement_speed get"),
        "The value of attribute Speed for entity AttrNbt2 is 0.75",
    )
    .await;
    let line = s
        .run(
            &format!("data get entity {sel} attributes"),
            "has the following entity data",
        )
        .await;
    assert!(
        line.contains("id: \"custom:p1\"") && line.contains("id: \"custom:t1\""),
        "packed modifiers missing from the data-get line: {line}"
    );
    assert!(
        line.contains("base: 0.25d"),
        "movement_speed base missing from the data-get line: {line}"
    );
}

/// VANILLA: a TRANSIENT modifier syncs on the wire but is NOT packed.
///   `Zombie.setBaby` (:188-199) adds `minecraft:baby` (0.5,
///   ADD_MULTIPLIED_BASE, AttributeModifier record :76-77) via
///   `addTransientModifier` — it lands in `modifierById` (synced by
///   `ClientboundUpdateAttributesPacket.java:34` `getModifiers()`) but not in
///   `permanentModifiers`, so `pack()` (:207-209) and the saved `attributes`
///   tag omit it. A command-added modifier IS permanent
///   (`AttributeCommand.java:179`).
/// EXPECT: dual — baby zombie pairing carries movement_speed
///   (0.23000000417232513, [(minecraft:baby, 0.5, 1)]); after
///   `modifier add custom:perm 1 add_value` the next packet carries both in
///   insertion order [(minecraft:baby, 0.5, 1), (custom:perm, 1.0, 0)].
/// WHY: `addTransientModifier` -> `addModifier` records the id without the
///   permanent bookkeeping; the packet iterates `modifierById.values()`.
/// DETECTS: transient modifier dropped from the wire (client desync),
///   permanent modifier missing, wrong op ids.
/// LIMITS: stock honours `IsBaby:1b`; SmolMC ignores summon NBT (adult zombie,
///   no baby modifier) and lacks the pairing sync — red on both counts, the
///   stock witness carries the contract.
async fn transient_modifier_syncs_not_packed(b: &Backend) {
    let w = watcher(b).await;
    let mark = w.mark();
    let z = summon(
        b,
        &w,
        "zombie",
        [SITE_X, GROUND, SITE_Z],
        "{NoAI:1b,OnGround:1b,PersistenceRequired:1b,IsBaby:1b,CustomName:\"AttrBz\"}",
    )
    .await;
    let baby: Vec<(String, f64, i32)> = vec![("minecraft:baby".to_string(), 0.5, 1)];
    b.until(
        &w,
        10,
        "pairing UpdateAttributes baby zombie movement_speed [(minecraft:baby, 0.5, 1)]",
        |st| {
            st.events[mark..].iter().any(|e| match &e.pkt {
                Cb::UpdateAttributes { id, values } if *id == z => {
                    row_for(values, "movement_speed").is_some_and(|(base, mods)| {
                        (base - 0.23000000417232513).abs() < 1e-12 && *mods == baby
                    })
                }
                _ => false,
            })
        },
    )
    .await;
    let sel = "@e[name=AttrBz,limit=1]";
    attr_cmd(
        b,
        &w,
        &format!("attribute {sel} minecraft:movement_speed modifier add custom:perm 1 add_value"),
        "Added modifier custom:perm to attribute Speed for entity AttrBz",
    )
    .await;
    let both: Vec<(String, f64, i32)> = vec![
        ("minecraft:baby".to_string(), 0.5, 1),
        ("custom:perm".to_string(), 1.0, 0),
    ];
    b.until(
        &w,
        8,
        "UpdateAttributes baby zombie movement_speed [baby, custom:perm] insertion order",
        move |st| {
            st.events[mark..].iter().any(|e| match &e.pkt {
                Cb::UpdateAttributes { id, values } if *id == z => {
                    row_for(values, "movement_speed").is_some_and(|(_, mods)| *mods == both)
                }
                _ => false,
            })
        },
    )
    .await;
    w.assert_healthy();
}

dual! {
    transient_modifier_syncs_but_is_not_packed / stock_witness_transient_modifier_syncs_but_is_not_packed => transient_modifier_syncs_not_packed();
}

/// VANILLA: the pack filter — `AttributeInstance.pack()` (:207-209) copies
///   ONLY `permanentModifiers`, so the saved `attributes` tag of a baby
///   zombie shows the command-added `custom:perm` but NOT the transient
///   `minecraft:baby`, while the WIRE row (dual test above) shows both.
/// EXPECT: stock — after summoning the named baby zombie and adding
///   `custom:perm` (permanent), `data get entity @e[name=AttrBz2,limit=1]
///   attributes` contains `id: "custom:perm"` and `id:
///   "minecraft:movement_speed"` with `base: 0.23000000417232513d`, and does
///   NOT contain `minecraft:baby` anywhere on the line.
/// WHY: positive evidence in the same line (custom:perm present) proves the
///   modifiers list rendered; the absence of minecraft:baby is then the
///   transient filter, not an empty render.
/// DETECTS: pack() leaking transient modifiers, or dropping permanent ones.
/// LIMITS: stock-only; fresh named baby zombie.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_witness_transient_modifier_not_packed() {
    let b = Backend::stock("smolmc-flat").await;
    // watcher() joins an observer (which loads the chunks the @e[name=...]
    // selectors scan), disables natural spawning, FREEZES the tick loop and
    // parks the observer at W_POS (edge_phys_support.rs:96-121) — the explicit
    // freeze of the first revision is replaced by this proven setup.
    let _w = watcher(&b).await;
    let Backend::Stock(s) = &b else {
        unreachable!()
    };
    s.summon(
        "minecraft:zombie",
        [SITE_X, GROUND, SITE_Z],
        Some("{NoAI:1b,OnGround:1b,PersistenceRequired:1b,IsBaby:1b,CustomName:\"AttrBz2\"}"),
    )
    .await;
    let sel = "@e[name=AttrBz2,limit=1]";
    s.run(
        &format!("attribute {sel} minecraft:movement_speed modifier add custom:perm 1 add_value"),
        "Added modifier custom:perm to attribute Speed for entity AttrBz2",
    )
    .await;
    let line = s
        .run(
            &format!("data get entity {sel} attributes"),
            "has the following entity data",
        )
        .await;
    assert!(
        line.contains("id: \"custom:perm\""),
        "permanent modifier missing from the pack: {line}"
    );
    assert!(
        line.contains("id: \"minecraft:movement_speed\"")
            && line.contains("base: 0.23000000417232513d"),
        "movement_speed instance missing from the pack: {line}"
    );
    assert!(
        !line.contains("minecraft:baby"),
        "transient baby modifier leaked into the pack: {line}"
    );
}
