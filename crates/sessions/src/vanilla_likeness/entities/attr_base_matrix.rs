//! H3 attribute-system slice A: the per-species base-attribute matrix.
//! Status: Awaiting validation.
//!
//! Every expectation here is traced from `unz/net/minecraft/**` (supplier
//! chains resolved by `scripts/vanilla_likeness/attr_base_derive.py` into
//! `attr_base_rows.rs`, anchored by the hand-read test below) plus the two
//! observation channels:
//! - the pairing `ClientboundUpdateAttributesPacket`
//!   (`server/level/ServerEntity.java:347-350`: `sendPairingData` sends
//!   `AttributeMap.getSyncableAttributes()` — the CREATED, client-syncable
//!   instances);
//! - `/data get entity ... attributes` console readback of the saved `attributes`
//!   tag (`world/entity/LivingEntity.java:767` -> `AttributeMap.pack()`,
//!   `AttributeInstance.pack()` :207-209 — base + PERMANENT modifiers of every
//!   created instance, syncable or not).
//!
//! Materialisation trace (which instances exist for a `/summon ... {NoAI:1b,...}`
//! mob, `SummonCommand.java:50-83` -> `EntityType.loadEntityRecursive` ->
//! constructor + `Entity.load` -> `readAdditionalSaveData`, finalizeSpawn
//! SKIPPED because an NBT argument is present). An `AttributeInstance` exists
//! only after `AttributeMap.getInstance` (AttributeMap.java:50-54,
//! computeIfAbsent) runs; READS through `getValue`/`getBaseValue`
//! (AttributeMap.java:66-76) fall back to the supplier WITHOUT creating one.
//! Every materialisation dirties its instance: `AttributeSupplier.createInstance`
//! (AttributeSupplier.java:47-58) copies the template via
//! `AttributeInstance.replaceFrom` (AttributeInstance.java:194-205), which ends
//! in `setDirty()` (:204) -> `onAttributeModified` (AttributeMap.java:28-34)
//! adds the instance to `attributesToSync` when syncable.
//! - NO species materialises MAX_HEALTH at CONSTRUCTION: `LivingEntity.<init>`
//!   (:292) calls `setHealth(getMaxHealth())`; `getMaxHealth` (:2120-2122) ->
//!   `getAttributeValue` (:2331-2333) -> `AttributeMap.getValue` (:66-70) ->
//!   supplier fallback, NO instance. So `max_health` never reaches the wire
//!   through the constructor (the only load-time exceptions are the cube mobs
//!   and the wolf, below — both via explicit `setBaseValue` paths).
//! - Zombie family (zombie, husk, drowned, zombie_villager):
//!   `Zombie.readAdditionalSaveData` (:378-383) -> `setBaby(false)`
//!   (:188-199) calls `getAttribute(Attributes.MOVEMENT_SPEED)` (:191)
//!   unconditionally server-side -> MOVEMENT_SPEED materialised AT LOAD, even
//!   for adults. Piglin family (piglin, zombified_piglin):
//!   `Piglin.readAdditionalSaveData` -> `setBaby(false)` ->
//!   `Piglin.setBaby` (:235-243) `getAttribute(MOVEMENT_SPEED)` (:238)
//!   unconditionally -> same. **piglin_brute is NOT in this class**: it
//!   extends AbstractPiglin directly (PiglinBrute.java:32) and
//!   AbstractPiglin.readAdditionalSaveData has no `setBaby` (observed: 1
//!   packet). Enderman is the third load-time member:
//!   `Enderman.readAdditionalSaveData` -> `NeutralMob.readPersistentAngerSaveData`
//!   (:42-61) -> `setTarget(null)` -> **`Enderman.setTarget` (:121-138)
//!   `getAttribute(MOVEMENT_SPEED)` (:123)** — the override materialises even
//!   for the null target (observed: 2 identical packets). These 7 species
//!   (zombie, husk, drowned, zombie_villager, piglin, zombified_piglin,
//!   enderman) have a NON-EMPTY pairing bundle: `sendPairingData`
//!   (ServerEntity.java:345-352) sends `getSyncableAttributes()` =
//!   [movement_speed, supplier base, template permanent modifiers = none];
//!   `attributesToSync` still holds the instance (pairing does NOT clear it;
//!   only `sendDirtyEntityData` :427 does), so the first `sendChanges` sends
//!   the SAME row again -> exactly TWO packets.
//!   (Zoglin.setBaby :230-236 is gated on `baby` -> adults do NOT materialise;
//!   Zoglin is in the one-packet class.)
//! - Cube mobs (slime, magma_cube, sulfur_cube):
//!   `AbstractCubeMob.readAdditionalSaveData` (:110-114) ->
//!   `setSize(Size+1 = 1, false)` (:80-92) -> `setCubeMobHealth(1)`
//!   (:95-97): MAX_HEALTH base := 1.0 — **but sulfur_cube OVERRIDES
//!   `setCubeMobHealth` (SulfurCube.java:973): := 4 * size = 4.0 (observed)**;
//!   MOVEMENT_SPEED base := `(double)(0.2F + 0.1F * 1.0F)` =
//!   0.30000001192092896 (:87); the `updateHealth=false` flag skips
//!   `setHealth`, so the EntityData health stays the constructor value
//!   (supplier max_health, 20.0). Species overrides: `Slime.setSize`
//!   (:120-126) ATTACK_DAMAGE base := 1.0 and `MagmaCube.setSize` (:60-68)
//!   ATTACK_DAMAGE := 1.0, ARMOR := 3.0 (attack_damage is NOT syncable,
//!   Attributes.java:14 — never on the wire, but present in `pack()`/data-get).
//!   Both packets carry the syncable set.
//! - Wolf (the 3-packet exception): `TamableAnimal.readAdditionalSaveData`
//!   (:67-85) — a fresh summon has no Owner tag -> `setTame(false, true)`
//!   (:80) -> `applyTamingSideEffects()` (:135) -> `Wolf.applyTamingSideEffects`
//!   (:420-428) -> `getAttribute(MAX_HEALTH).setBaseValue(8.0)` (:425,
//!   untamed branch; 8.0 == supplier base, so the DIRTY comes from the
//!   materialisation's replaceFrom) -> MAX_HEALTH materialised AT LOAD ->
//!   packets [max_health 8.0] (pairing), [max_health 8.0] (resend), then the
//!   first aiStep's removeFrost adds [movement_speed]. (Cat/parrot/nautilus
//!   share the TamableAnimal load path but no `applyTamingSideEffects`
//!   override -> no-op, one-packet class — observed.)
//! - Ender dragon is the ONE zero-packet species: `EnderDragon.aiStep`
//!   (:153-355, a full override) NEVER calls `super.aiStep()`, so the
//!   ungated freezing block below never runs and MOVEMENT_SPEED is never
//!   materialised; its `readAdditionalSaveData` (phaseManager.setPhase)
//!   touches no attribute either. Empty pairing bundle (ServerEntity:348
//!   skip) + never dirty -> ZERO UpdateAttributes forever (observed run #3:
//!   the 10-tick precondition budget elapsed with none). Verified the ONLY
//!   aiStep-without-super override among the 90 rows by scanning every
//!   species' class (WitherBoss.aiStep:162 DOES call super :192; MushroomCow
//!   has no override).
//! - ALL OTHER species (78 of the 90): nothing materialises before pairing,
//!   `getSyncableAttributes()` is empty and `sendPairingData` sends NOTHING
//!   (ServerEntity.java:348 `if (!attributes.isEmpty())`). The FIRST server
//!   aiStep then materialises MOVEMENT_SPEED for everyone:
//!   `LivingEntity.aiStep` (:3333-3346) runs the freezing block whenever the
//!   level is a ServerLevel — NOT gated by `isEffectiveAi()`/NoAI — calling
//!   `removeFrost()` (:523-531) -> `getAttribute(MOVEMENT_SPEED)`
//!   (:2327-2329) -> materialise+dirty (chain above) -> `attributesToSync`.
//!   The next `sendChanges` -> `sendDirtyEntityData` (ServerEntity.java:409-429)
//!   sends exactly ONE packet `[movement_speed, supplier base, []]` and clears
//!   the set (:427); `removeFrost` on later ticks finds the instance
//!   (computeIfAbsent hit — no replaceFrom, no dirty), so the count stays 1.
//!   `tryAddFrost` (:534-551) stays inert: `getTicksFrozen()` is 0.
//! Net packet counts for an idle `{NoAI:1b,...}` summon observed by a joined
//! player, after settling: 2 (the 7 load-time movement_speed species + the 3
//! cube mobs), 3 (wolf: load-time max_health pair + first-tick
//! movement_speed), 0 (ender_dragon, above), or 1 (the other 78). SmolMC
//! sends NO UpdateAttributes at all -> the dual half of every pairing test
//! here is a parity MISSING red, never a setup mask.
//!
//! The 84 species SmolMC cannot summon (only 6 `MobKind`s exist) are carried
//! by STOCK-ONLY witnesses here; the 6 summonable species run dual. SmolMC is
//! expected RED on the dual pairing tests until it implements the pairing
//! UpdateAttributes (documented setup mask family ENT-edge_sync-04 aside, the
//! missing packet itself is a parity failure).
use super::attr_base_rows::{PLAYER_ATTRS, SPECIES_ATTRS, attr_meta, species_attrs};
use super::attr_base_support::*;
use super::edge_phys_support::*;
use super::edge_sync2_support::STILL;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};

// ------------------------------------------------------------------ anchor

/// Hand-read anchors for the generated supplier matrix. Every value below was
/// read directly from the cited `unz/net/minecraft/` line, independently of
/// `attr_base_derive.py`, so a generator parsing error fails here instead of
/// silently corrupting the chunk witnesses.
#[test]
fn supplier_matrix_anchor_matches_hand_read_unz_values() {
    attr_meta_guard();
    assert_eq!(
        nonsyncable_attr_names(),
        vec![
            "attack_damage",
            "attack_knockback",
            "follow_range",
            "knockback_resistance",
            "spawn_reinforcements",
            "tempt_range",
            "waypoint_receive_range",
            "waypoint_transmit_range",
        ],
        "Attributes.java registers exactly these 8 attributes WITHOUT setSyncable(true)"
    );
    assert_eq!(
        syncable_ids().len(),
        32,
        "32 of the 40 registrations carry setSyncable(true)"
    );

    // meta spot checks (Attributes.java line per row).
    let mh = attr_meta("max_health"); // :34
    assert!(
        (mh.default - 20.0).abs() < f64::EPSILON
            && (mh.min - 1.0).abs() < f64::EPSILON
            && (mh.max - 1024.0).abs() < f64::EPSILON
            && mh.syncable
    );
    let ar = attr_meta("armor"); // :12
    assert!(
        (ar.default).abs() < f64::EPSILON
            && (ar.min).abs() < f64::EPSILON
            && (ar.max - 30.0).abs() < f64::EPSILON
            && ar.syncable
    );
    let ms = attr_meta("movement_speed"); // :37
    assert!(
        (ms.default - 0.7).abs() < f64::EPSILON
            && (ms.min).abs() < f64::EPSILON
            && (ms.max - 1024.0).abs() < f64::EPSILON
            && ms.syncable
    );
    let ad = attr_meta("attack_damage"); // :14 — NOT syncable
    assert!(
        (ad.default - 2.0).abs() < f64::EPSILON
            && (ad.min).abs() < f64::EPSILON
            && (ad.max - 2048.0).abs() < f64::EPSILON
            && !ad.syncable
    );
    let kr = attr_meta("knockback_resistance"); // :31 — min -2, NOT syncable
    assert!(
        (kr.min + 2.0).abs() < f64::EPSILON && (kr.max - 1.0).abs() < f64::EPSILON && !kr.syncable
    );
    let fr = attr_meta("follow_range"); // :27 — NOT syncable
    assert!(
        (fr.default - 32.0).abs() < f64::EPSILON
            && (fr.max - 2048.0).abs() < f64::EPSILON
            && !fr.syncable
    );
    let sr = attr_meta("spawn_reinforcements"); // :43 — NOT syncable
    assert!((sr.max - 1.0).abs() < f64::EPSILON && !sr.syncable);
    let tr = attr_meta("tempt_range"); // :47 — NOT syncable
    assert!(
        (tr.default - 10.0).abs() < f64::EPSILON
            && (tr.max - 2048.0).abs() < f64::EPSILON
            && !tr.syncable
    );
    for wp in ["waypoint_transmit_range", "waypoint_receive_range"] {
        // :49-50 — max 6.0E7, NOT syncable
        let m = attr_meta(wp);
        assert!(
            (m.max - 6.0e7).abs() < 1.0 && !m.syncable,
            "{wp}: max 6.0E7, not syncable"
        );
    }
    let ak = attr_meta("attack_knockback"); // :15 — NOT syncable
    assert!((ak.max - 5.0).abs() < f64::EPSILON && !ak.syncable);

    // Per-species anchors (file:line per value).
    let cow = species_attrs("cow");
    assert_eq!(cow.chain_root, "Cow.createAttributes");
    assert_row(cow, "max_health", 10.0); // AbstractCow.java:60
    assert_row(cow, "movement_speed", 0.20000000298023224); // AbstractCow.java:60 ((double)0.2F widened)
    assert_row(cow, "armor", 0.0); // LivingEntity.createLivingAttributes default (:336)
    assert_row(cow, "tempt_range", 10.0); // Animal.java:58-60
    assert_row(cow, "follow_range", 16.0); // Mob.java:174-176
    assert_absent(cow, "attack_damage"); // animal chain never adds it
    assert_absent(cow, "spawn_reinforcements");

    let pig = species_attrs("pig");
    assert_row(pig, "max_health", 10.0); // Pig.java:97-99
    assert_row(pig, "movement_speed", 0.25); // Pig.java:98
    assert_absent(pig, "attack_damage");

    let sheep = species_attrs("sheep");
    assert_row(sheep, "max_health", 8.0); // Sheep.java:110-112
    assert_row(sheep, "movement_speed", 0.23000000417232513); // Sheep.java:111

    let zombie = species_attrs("zombie");
    assert_row(zombie, "max_health", 20.0); // LivingEntity default (:336)
    assert_row(zombie, "movement_speed", 0.23000000417232513); // Zombie.java:135-137
    assert_row(zombie, "armor", 2.0); // Zombie.java:136
    assert_row(zombie, "attack_damage", 3.0); // Zombie.java:136
    assert_row(zombie, "follow_range", 35.0); // Zombie.java:136
    assert_row(zombie, "spawn_reinforcements", 0.0); // Zombie.java:136 (attribute default)

    let skeleton = species_attrs("skeleton");
    assert_row(skeleton, "max_health", 20.0);
    assert_row(skeleton, "movement_speed", 0.25); // AbstractSkeleton.java:96-98
    assert_row(skeleton, "attack_damage", 2.0); // Monster.java:116-118 default

    let creeper = species_attrs("creeper");
    assert_row(creeper, "max_health", 20.0);
    assert_row(creeper, "movement_speed", 0.25); // Creeper.java:79-81
    assert_row(creeper, "attack_damage", 2.0); // Monster default

    let wither = species_attrs("wither");
    assert_row(wither, "max_health", 300.0); // WitherBoss.java:519-521
    assert_row(wither, "movement_speed", 0.6000000238418579); // WitherBoss.java:520
    assert_row(wither, "armor", 4.0); // WitherBoss.java:520
    assert_row(wither, "follow_range", 40.0); // WitherBoss.java:520

    let giant = species_attrs("giant");
    assert_row(giant, "max_health", 100.0); // Giant.java:16-18
    assert_row(giant, "movement_speed", 0.5); // Giant.java:17
    assert_row(giant, "attack_damage", 50.0); // Giant.java:17

    let horse = species_attrs("horse");
    assert_row(horse, "max_health", 53.0); // AbstractHorse.java:405-407
    assert_row(horse, "movement_speed", 0.22499999403953552); // AbstractHorse.java:406

    let sulfur = species_attrs("sulfur_cube");
    assert_row(sulfur, "movement_speed", 0.7); // no override: LivingEntity default
    assert_row(sulfur, "tempt_range", 8.0); // SulfurCube.java:669-671

    let dragon = species_attrs("ender_dragon");
    assert_row(dragon, "max_health", 200.0); // EnderDragon.java:126-128
    assert_absent(dragon, "attack_damage");

    // Player.createAttributes (Player.java:209-211).
    let p = |n: &str| PLAYER_ATTRS.iter().find(|a| a.attr == n);
    assert_eq!(p("attack_damage").unwrap().base, 1.0);
    assert_eq!(p("movement_speed").unwrap().base, 0.10000000149011612);
    assert_eq!(p("max_health").unwrap().base, 20.0);
    assert_eq!(p("waypoint_transmit_range").unwrap().base, 6.0e7);
    assert_eq!(p("waypoint_receive_range").unwrap().base, 6.0e7);
    assert!(
        p("follow_range").is_none(),
        "player is not a Mob: no FOLLOW_RANGE"
    );
    assert!(p("tempt_range").is_none());
    assert!(p("spawn_reinforcements").is_none());

    // Global invariants: every species carries the createLivingAttributes
    // trio, and every supplier base sits inside its attribute's [min, max]
    // (the RangedAttribute constructor, RangedAttribute.java:13-21, rejects
    // out-of-range DEFAULTS; chains staying in range is the same invariant).
    for sp in SPECIES_ATTRS {
        for name in ["max_health", "movement_speed", "armor"] {
            assert!(
                sp.attrs.iter().any(|a| a.attr == name),
                "{}: supplier lacks {name}",
                sp.id
            );
        }
        for a in sp.attrs {
            let m = attr_meta(a.attr);
            assert!(
                a.base >= m.min && a.base <= m.max,
                "{}: {} base {} outside [{}, {}]",
                sp.id,
                a.attr,
                a.base,
                m.min,
                m.max
            );
            assert!(a.base.is_finite());
        }
    }
    for a in PLAYER_ATTRS {
        let m = attr_meta(a.attr);
        assert!(
            a.base >= m.min && a.base <= m.max,
            "player {} out of range",
            a.attr
        );
    }
}

fn assert_row(sp: &super::attr_base_rows::SpeciesAttrs, name: &str, base: f64) {
    let a = sp
        .attrs
        .iter()
        .find(|a| a.attr == name)
        .unwrap_or_else(|| panic!("{}: supplier lacks {name}", sp.id));
    assert!(
        (a.base - base).abs() <= f64::EPSILON * base.abs().max(1.0),
        "{}: {name} base {} != hand-read {base}",
        sp.id,
        a.base
    );
    assert!(
        !a.base_console.is_empty(),
        "{}: {name} missing console rendering",
        sp.id
    );
}

fn assert_absent(sp: &super::attr_base_rows::SpeciesAttrs, name: &str) {
    assert!(
        sp.attrs.iter().all(|a| a.attr != name),
        "{}: supplier unexpectedly contains {name}",
        sp.id
    );
}

// ------------------------------------------------- dual pairing matrix (6)

/// Species whose `readAdditionalSaveData` chain materialises MOVEMENT_SPEED
/// at LOAD time (so their pairing bundle is non-empty and they receive TWO
/// identical packets after settling — pairing bundle + dirty resend; the
/// resend exists because pairing does NOT clear `attributesToSync`, only
/// `sendDirtyEntityData` does, ServerEntity.java:427):
/// - zombie, husk, drowned, zombie_villager: `Zombie.readAdditionalSaveData`
///   (:378-383) -> `setBaby(false)` (:188-199, `getAttribute(MOVEMENT_SPEED)`
///   :191, unconditional server-side). Husk/Drowned add no override;
///   ZombieVillager's calls super.
/// - piglin, zombified_piglin: `Piglin.readAdditionalSaveData` ->
///   `setBaby(false)` -> `Piglin.setBaby` (:235-243, `getAttribute` :238,
///   unconditional). ZombifiedPiglin extends Piglin and calls super.
///   **piglin_brute is NOT here**: it extends AbstractPiglin directly
///   (PiglinBrute.java:32), whose `readAdditionalSaveData` has no `setBaby`
///   — brute is in the one-packet class (observed: 1 packet).
/// - enderman: `Enderman.readAdditionalSaveData` ->
///   `NeutralMob.readPersistentAngerSaveData` (:42-61) -> `setTarget(null)`
///   -> **`Enderman.setTarget` (:121-138) `getAttribute(MOVEMENT_SPEED)`
///   (:123)** — the override materialises even for the null target (the null
///   branch skips only ADDING the attacking modifier; the `removeModifier`
///   pre-call needs the instance). Observed: 2 identical
///   `[movement_speed 0.30000001192092896]` packets.
/// Zoglin is NOT here either: its `setBaby` (:230-236) gates the attribute
/// call on `baby` — an adult summon skips it.
fn materialises_movement_speed_at_load(id: &str) -> bool {
    matches!(
        id,
        "zombie"
            | "husk"
            | "drowned"
            | "zombie_villager"
            | "piglin"
            | "zombified_piglin"
            | "enderman"
    )
}

/// The per-packet expected row sequence for an idle `{NoAI:1b,...}` summon
/// observed by a joined player, after settling (module-doc trace). Element
/// `i` = the `(attribute, base, modifiers)` rows of packet `i` IN ARRIVAL
/// ORDER (rows within a packet are compared sorted; the sequence order is
/// part of the contract). Bases come from the hand-anchored supplier rows
/// (`attr_base_rows.rs`) except the load-time overrides cited inline.
fn expected_pairing_packets(id: &str) -> Vec<Vec<(&'static str, f64, Vec<(String, f64, i32)>)>> {
    let sp = species_attrs(id);
    let supplier = |name: &str| {
        sp.attrs
            .iter()
            .find(|a| a.attr == name)
            .unwrap_or_else(|| panic!("{id}: supplier lacks {name}"))
            .base
    };
    let ms_row = ("movement_speed", supplier("movement_speed"), vec![]);
    match id {
        // Cube mobs: AbstractCubeMob.readAdditionalSaveData (:110-114) ->
        // setSize(Size+1 = 1, false) (:80-92): setCubeMobHealth(1) +
        // MOVEMENT_SPEED := (double)(0.2F + 0.1F * 1.0F) =
        // 0.30000001192092896 (:87). updateHealth=false skips setHealth, so
        // the EntityData health stays the constructor (supplier) value.
        // Slime.setSize (:120-126) adds ATTACK_DAMAGE := 1.0 — NOT syncable
        // (Attributes.java:14) — wire-excluded (but present in pack()).
        // MagmaCube.setSize (:60-68) adds ATTACK_DAMAGE := 1.0 (excluded) +
        // ARMOR := (double)(1 * 3) = 3.0 (syncable, on the wire).
        // SulfurCube OVERRIDES setCubeMobHealth (:973): MAX_HEALTH :=
        // 4 * actualSize = 4.0 (NOT the size^2 base formula) — observed.
        "slime" | "sulfur_cube" | "magma_cube" => {
            let mut rows: Vec<(&'static str, f64, Vec<(String, f64, i32)>)> = vec![
                (
                    "max_health",
                    if id == "sulfur_cube" { 4.0 } else { 1.0 },
                    vec![],
                ),
                ("movement_speed", 0.30000001192092896, vec![]),
            ];
            if id == "magma_cube" {
                rows.insert(0, ("armor", 3.0, vec![]));
            }
            // Two identical packets: pairing bundle (all load-materialised
            // syncable instances) + dirty resend (the same instances, all
            // dirty via replaceFrom/setBaseValue at load).
            vec![rows.clone(), rows]
        }
        // Wolf: TamableAnimal.readAdditionalSaveData (:67-85) — no Owner tag
        // -> `setTame(false, true)` (:80) -> `applyTamingSideEffects()`
        // (:135) -> Wolf.applyTamingSideEffects (:420-428) ->
        // `getAttribute(MAX_HEALTH).setBaseValue(8.0)` (:425, untamed
        // branch; 8.0 == supplier base so setBaseValue itself is a no-op —
        // the DIRTY comes from the materialisation's replaceFrom) ->
        // MAX_HEALTH materialised AT LOAD. Sequence (observed): [max_health
        // 8.0] pairing bundle, [max_health 8.0] dirty resend, then the first
        // aiStep's removeFrost materialises MOVEMENT_SPEED -> [movement_speed
        // supplier base]. The three packets do NOT share one row set.
        "wolf" => vec![
            vec![("max_health", 8.0, vec![])],
            vec![("max_health", 8.0, vec![])],
            vec![("movement_speed", supplier("movement_speed"), vec![])],
        ],
        // Ender dragon: the ONLY zero-packet species. `EnderDragon.aiStep`
        // (:153-355, a full override) NEVER calls `super.aiStep()` — the
        // ungated freezing block (LivingEntity.aiStep:3333-3346 ->
        // removeFrost:523-531) never runs, so MOVEMENT_SPEED is never
        // materialised; its `readAdditionalSaveData` (phaseManager.setPhase)
        // touches no attribute either. Empty pairing bundle (ServerEntity:348
        // skip) + never dirty -> ZERO UpdateAttributes, forever (observed
        // run #3: the 10-tick precondition budget elapsed with none; the
        // ONLY aiStep-without-super override among the 90 rows — verified
        // by scanning all 90 species' classes; WitherBoss.aiStep:162 DOES
        // call super :192, MushroomCow has no override).
        "ender_dragon" => vec![],
        // Everyone else: the only instance that ever exists (or is load-time
        // materialised) is MOVEMENT_SPEED, at the supplier base; the template
        // carries no permanent modifiers (vanilla chains add none), so the
        // modifier list is empty. Two packets iff load-time materialised
        // (pairing bundle + dirty resend), else ONE (first-aiStep removeFrost
        // dirty sync only — the pairing bundle is skipped while empty,
        // ServerEntity.java:348).
        _ => {
            let packet = vec![ms_row];
            if materialises_movement_speed_at_load(id) {
                vec![packet.clone(), packet]
            } else {
                vec![packet]
            }
        }
    }
}

/// The supplier MAX_HEALTH base — the value the constructor's
/// `setHealth(getMaxHealth())` (LivingEntity.java:292, via getValue
/// :2120-2122/:2331-2333, no materialisation) writes into EntityData health.
/// For cube mobs the load-time `setSize(_, false)` changes the ATTRIBUTE base
/// (1.0) but not the health field (updateHealth=false skips setHealth,
/// AbstractCubeMob.java:89-91), so the EntityData cross-check always uses the
/// supplier value.
fn supplier_max_health(id: &str) -> f64 {
    species_attrs(id)
        .attrs
        .iter()
        .find(|a| a.attr == "max_health")
        .unwrap_or_else(|| panic!("{id}: supplier lacks max_health"))
        .base
}

/// VANILLA: idle `{NoAI:1b,...}` summon attribute sync, module-doc trace:
///   `sendPairingData` (ServerEntity.java:345-352) sends
///   `ClientboundUpdateAttributesPacket` from `getSyncableAttributes()`
///   (AttributeMap.java:44-48) ONLY when non-empty (:348); the first
///   `sendChanges` -> `sendDirtyEntityData` (ServerEntity.java:409-429) sends
///   `attributesToSync` and clears it (:427). Load-time materialisation
///   (`Zombie.setBaby`:188-199 / `Piglin.setBaby`:235-243 / cube-mob
///   `setSize`:80-92) gives the 7+3 species a pairing bundle; every other
///   species' only instance appears via the ungated `removeFrost` freezing
///   block (LivingEntity.java:3333-3346 -> :523-531) on the FIRST server
///   aiStep — NoAI does not gate it — dirtying it through
///   `createInstance` -> `replaceFrom` -> `setDirty` (AttributeSupplier.java:47-58,
///   AttributeInstance.java:194-205,204) -> `onAttributeModified`
///   (AttributeMap.java:28-34).
/// PATH: /summon -> loadEntityRecursive (ctor + load [+ setBaby/setSize]) ->
///   ChunkMap tracker -> addPairing -> sendPairingData -> (bundle or nothing)
///   -> first tick: aiStep freezing block materialises MOVEMENT_SPEED ->
///   next sendChanges: dirty packet -> settle.
/// EXPECT: after settling, exactly `expected_pairing_packets(id).len()`
///   UpdateAttributes packets IN ARRIVAL ORDER, packet `i` carrying exactly
///   the traced (attr, base, modifiers) rows (sorted within the packet);
///   no non-syncable attribute id on any packet. The sequence length is 2
///   for the load-time materialisers (pairing bundle + dirty resend), 3 for
///   the wolf (max_health at load + movement_speed at the first aiStep), and
///   1 for everyone else (first-tick removeFrost dirty sync only).
/// WHY: bases are the exact supplier literals (hand-anchored above) except
///   the cited load-time overrides (cube-mob setSize/setCubeMobHealth, wolf
///   applyTamingSideEffects); modifiers are empty because the templates
///   carry no permanent modifiers and no transient one applies on this path.
/// DETECTS: missing attribute sync (SmolMC today sends none), wrong bases,
///   wrong packet counts/order (pairing-vs-dirty confusion), non-syncable
///   leakage, spurious extra packets from a non-idle mob.
/// LIMITS: stock honours `NoAI`/NBT; SmolMC's `/summon` ignores mob NBT
///   (ENT-edge_sync-04 mask family) — the SmolMC half is red on the missing
///   UpdateAttributes, which is a parity failure, not a mask.
async fn pairing_rows(b: &Backend, id: &str) {
    let w = watcher(b).await;
    let want_seq = expected_pairing_packets(id);
    let mark = w.mark();
    let mob = summon(b, &w, id, [SITE_X, GROUND, SITE_Z], STILL).await;

    // Bounded wait for the first UpdateAttributes (positive trigger: the
    // AddEntity itself was already proven by `summon`). The 1-packet class
    // needs ~1-2 ticks (first aiStep materialises, next ChunkMap pass sends);
    // the 2-packet class matches immediately (pairing bundle).
    b.until(
        &w,
        10,
        &format!("PRECONDITION: first UpdateAttributes for {id} #{mob}"),
        |st| {
            st.events[mark..]
                .iter()
                .any(|e| matches!(e.pkt, Cb::UpdateAttributes { id: i, .. } if i == mob))
        },
    )
    .await;
    // Settle: prove no FURTHER attribute packets follow while the mob is idle.
    b.tick(4).await;
    b.quiet().await;
    let ev = w.events_since(mark);

    // Positive cross-check: the mob is paired and its health metadata equals
    // the SUPPLIER max_health base the constructor wrote (DATA_HEALTH_ID
    // index 9; LivingEntity.java:292 via getValue — no materialisation; for
    // cube mobs the load-time setSize(_, false) changes the attribute base
    // but not the health field — AbstractCubeMob.java:89-91).
    let add = ev.iter().find_map(|e| match e.pkt {
        Cb::AddEntity { id: i, .. } if i == mob => Some(()),
        _ => None,
    });
    assert!(
        add.is_some(),
        "{id}: PRECONDITION AddEntity missing:\n{}",
        quiet(&ev)
    );
    let health = ev.iter().find_map(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == mob => values.iter().find_map(|(k, v)| {
            if *k == 9 {
                match v {
                    MetaValue::Float(h) => Some(*h),
                    _ => None,
                }
            } else {
                None
            }
        }),
        _ => None,
    });
    assert_eq!(
        health,
        Some(supplier_max_health(id) as f32),
        "{id}: PRECONDITION DATA_HEALTH_ID must equal the supplier max_health base"
    );

    let packets = attr_packets(&ev, mob);
    assert_eq!(
        packets.len(),
        want_seq.len(),
        "{id}: an idle NoAI mob must receive exactly {} \
         UpdateAttributes packet(s) after settling, got {}:\n{}",
        want_seq.len(),
        packets.len(),
        quiet(&ev)
    );
    for (pi, (_tick, rows)) in packets.iter().enumerate() {
        let mut got: Vec<(&str, f64, Vec<(String, f64, i32)>)> = Vec::new();
        for r in rows.iter() {
            let name = vanilla_attr_name(r.attribute);
            got.push((name, r.base, r.modifiers.clone()));
        }
        got.sort_by_key(|(n, _, _)| *n);
        let mut want = want_seq[pi].clone();
        want.sort_by_key(|(n, _, _)| *n);
        assert_eq!(
            got.len(),
            want.len(),
            "{id}: packet {pi} rows {:?} != traced {:?}",
            got,
            want
        );
        for (g, wd) in got.iter().zip(want.iter()) {
            assert_eq!(g.0, wd.0, "{id}: packet {pi} attribute mismatch");
            assert!(
                (g.1 - wd.1).abs() < 1e-12,
                "{id}: packet {pi} {} base {} != vanilla {}",
                g.0,
                g.1,
                wd.1
            );
            assert_eq!(g.2, wd.2, "{id}: packet {pi} {} modifiers mismatch", g.0);
        }
    }
    // Positive evidence: the scan above saw at least one packet (the exact
    // count is already asserted); none may carry a non-syncable id.
    assert!(
        assert_no_nonsyncable_rows(&format!("{id} attr sync"), &ev, mob) >= 1,
        "{id}: attr sync must contain no non-syncable attribute"
    );
    w.assert_healthy();
}

fn vanilla_attr_name(id: i32) -> &'static str {
    crate::vanilla_likeness::vanilla::ATTRIBUTES
        .get(usize::try_from(id).unwrap_or(usize::MAX))
        .copied()
        .unwrap_or("<invalid attribute id>")
}

dual! {
    pairing_update_attributes_cow / stock_witness_pairing_update_attributes_cow => pairing_rows("cow");
    pairing_update_attributes_pig / stock_witness_pairing_update_attributes_pig => pairing_rows("pig");
    pairing_update_attributes_sheep / stock_witness_pairing_update_attributes_sheep => pairing_rows("sheep");
    pairing_update_attributes_zombie / stock_witness_pairing_update_attributes_zombie => pairing_rows("zombie");
    pairing_update_attributes_skeleton / stock_witness_pairing_update_attributes_skeleton => pairing_rows("skeleton");
    pairing_update_attributes_creeper / stock_witness_pairing_update_attributes_creeper => pairing_rows("creeper");
}

// ------------------------------------- 84 setup-masked species (stock only)

/// The `k`-th deterministic chunk of 15 species ids (generated order, which
/// the derive script emits sorted by id).
fn chunk_species(k: usize) -> Vec<&'static str> {
    SPECIES_ATTRS
        .iter()
        .skip(k * 15)
        .take(15)
        .map(|s| s.id)
        .collect()
}

/// Spread positions for chunk member `i`, inside every involved tracking
/// range (the smallest is `bat` at 5 chunks = 80 blocks; the spread stays
/// within ~25 blocks of the watcher at `W_POS`).
fn chunk_pos(i: usize) -> [f64; 3] {
    [
        SITE_X + (i as f64 % 5.0) * 4.0,
        GROUND,
        SITE_Z + (i as f64 / 5.0).floor() * 4.0,
    ]
}

/// VANILLA: attribute sync for the 84 species SmolMC cannot summon (its
///   `MobKind` covers 6). Same trace as the dual pairing tests (module doc):
///   the packet sequence after settling is `expected_pairing_packets(id)` —
///   2 identical packets for the load-time materialisers (zombie/piglin
///   families via `setBaby`, enderman via `setTarget`, cube mobs via
///   `setSize`), 3 for the wolf (max_health at load via
///   `applyTamingSideEffects` + movement_speed at the first aiStep), ZERO for
///   ender_dragon (its aiStep override :153-355 never calls
///   `super.aiStep()`, so the first-tick `removeFrost` materialisation never
///   runs — absence proven against AddEntity + health EntityData), 1 packet
///   `[movement_speed, supplier base, []]` for the other 78 (first-aiStep
///   `removeFrost`, LivingEntity.java:3333-3346 -> :523-531, ungated by
///   NoAI), and NO non-syncable / unknown attribute id on any packet.
/// EXPECT: per species: exactly the traced packet sequence (arrival order),
///   every packet's rows equal to the traced (attr, base, modifiers) set
///   (sorted within the packet), syncable-only.
/// WHY: bases are the hand-anchored supplier literals (module doc + anchor
///   test) except the cited load-time overrides (cube-mob
///   setSize/setCubeMobHealth, wolf applyTamingSideEffects); the syncable
///   closure is `Attributes.java` `setSyncable(true)`.
/// DETECTS: missing/wrong attribute sync, wrong packet counts/order,
///   non-syncable leakage, an unknown attribute id on the wire.
/// LIMITS: stock-only by design (SmolMC cannot summon these species — setup
///   mask family ENT-edge_sync-04); the 6 dual species re-run here as extra
///   stock coverage (chunk_species covers all 90 rows).
async fn pairing_attributes_chunk(b: &Backend, k: usize) {
    let w = watcher(b).await;
    for (i, id) in chunk_species(k).iter().enumerate() {
        let want_seq = expected_pairing_packets(id);
        let mark = w.mark();
        let mob = summon(b, &w, id, chunk_pos(i), STILL).await;
        if want_seq.is_empty() {
            // Zero-packet class (ender_dragon ONLY — EnderDragon.aiStep
            // :153-355 never calls super.aiStep(), so the first-tick
            // removeFrost materialisation never runs, and its
            // readAdditionalSaveData touches no attribute: empty pairing
            // bundle (ServerEntity:348) + never dirty). Positive liveness
            // evidence: AddEntity + EntityData health == the supplier
            // max_health the constructor wrote (LivingEntity.<init>:292);
            // then a 10-tick window (same budget as the precondition used
            // for the other classes) in which NO UpdateAttributes may
            // appear — absence proven against a live, paired, syncing mob.
            b.tick(10).await;
            let ev = w.events_since(mark);
            let add = ev.iter().find_map(|e| match e.pkt {
                Cb::AddEntity { id: i2, .. } if i2 == mob => Some(()),
                _ => None,
            });
            assert!(
                add.is_some(),
                "{id}: PRECONDITION AddEntity missing:\n{}",
                quiet(&ev)
            );
            let health = ev.iter().find_map(|e| match &e.pkt {
                Cb::EntityData { id: i2, values } if *i2 == mob => {
                    values.iter().find_map(|(k, v)| {
                        if *k == 9 {
                            match v {
                                MetaValue::Float(h) => Some(*h),
                                _ => None,
                            }
                        } else {
                            None
                        }
                    })
                }
                _ => None,
            });
            let want_h = supplier_max_health(id);
            assert!(
                health.is_some_and(|h| (f64::from(h) - want_h).abs() < 1e-4),
                "{id}: EntityData health {health:?} != supplier max_health {want_h} \
                 (the mob must be alive and pairing-synced for the zero-packet \
                 assertion to mean anything):\n{}",
                quiet(&ev)
            );
            let packets = attr_packets(&ev, mob);
            assert!(
                packets.is_empty(),
                "{id}: zero-packet species must receive NO UpdateAttributes, \
                 got {}:\n{}",
                packets.len(),
                quiet(&ev)
            );
            continue;
        }
        b.until(
            &w,
            10,
            &format!("PRECONDITION: first UpdateAttributes for {id} #{mob}"),
            |st| {
                st.events[mark..]
                    .iter()
                    .any(|e| matches!(e.pkt, Cb::UpdateAttributes { id: i2, .. } if i2 == mob))
            },
        )
        .await;
        // Settle window: the multi-packet classes send their resends on the
        // first ChunkMap pass(es); 4 ticks covers every class without
        // crossing any periodic path that could dirty attributes again (none
        // exists for an idle NoAI mob — module doc).
        b.tick(4).await;
        b.quiet().await;
        let ev = w.events_since(mark);
        let packets = attr_packets(&ev, mob);
        assert!(
            !packets.is_empty(),
            "{id}: no UpdateAttributes at all:\n{}",
            quiet(&ev)
        );
        assert_eq!(
            packets.len(),
            want_seq.len(),
            "{id}: expected {} packet(s), got {}:\n{}",
            want_seq.len(),
            packets.len(),
            quiet(&ev)
        );
        for (pi, (_tick, rows)) in packets.iter().enumerate() {
            let mut got: Vec<(&str, f64, Vec<(String, f64, i32)>)> = Vec::new();
            for r in rows.iter() {
                let name = vanilla_attr_name(r.attribute);
                got.push((name, r.base, r.modifiers.clone()));
            }
            got.sort_by_key(|(n, _, _)| *n);
            let mut want = want_seq[pi].clone();
            want.sort_by_key(|(n, _, _)| *n);
            assert_eq!(
                got.len(),
                want.len(),
                "{id}: packet {pi} rows {:?} != traced {:?}",
                got,
                want
            );
            for (g, wd) in got.iter().zip(want.iter()) {
                assert_eq!(g.0, wd.0, "{id}: packet {pi} attribute mismatch");
                assert!(
                    (g.1 - wd.1).abs() < 1e-12,
                    "{id}: packet {pi} {} base {} != vanilla {}",
                    g.0,
                    g.1,
                    wd.1
                );
                assert_eq!(g.2, wd.2, "{id}: packet {pi} {} modifiers mismatch", g.0);
            }
        }
        assert_only_syncable_rows(&format!("{id} pairing"), &ev, mob);
    }
    w.assert_healthy();
}

macro_rules! chunk_witnesses {
    ($($name:ident => $k:literal);* $(;)?) => {$(
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $name() {
            pairing_attributes_chunk(&Backend::stock("smolmc-flat").await, $k).await;
        }
    )*};
}

chunk_witnesses! {
    stock_witness_pairing_attributes_chunk_1 => 0;
    stock_witness_pairing_attributes_chunk_2 => 1;
    stock_witness_pairing_attributes_chunk_3 => 2;
    stock_witness_pairing_attributes_chunk_4 => 3;
    stock_witness_pairing_attributes_chunk_5 => 4;
    stock_witness_pairing_attributes_chunk_6 => 5;
}

// --------------------------------- per-species supplier base-get matrix

/// The console base rendering `/attribute ... base get` reports for a
/// species/attribute BEFORE any tick runs. For 77 species this is the
/// supplier literal (`attr_base_rows.rs` base_console — no instance exists
/// yet, `getBaseValue` falls back to the supplier, AttributeMap.java:72-76).
/// For the THREE cube mobs the load-time `setSize(1, false)`
/// (AbstractCubeMob.readAdditionalSaveData :110-114 -> :80-92) has already
/// materialised the instances with OVERRIDDEN bases, and `base get` reports
/// the instance base:
/// - movement_speed := (double)(0.2F + 0.1F * 1.0F) = 0.30000001192092896
///   (AbstractCubeMob.java:87);
/// - max_health := slime/magma_cube (double)(1 * 1) = 1.0
///   (setCubeMobHealth AbstractCubeMob.java:95-97) but sulfur_cube
///   OVERRIDES it: (double)(4 * 1) = 4.0 (SulfurCube.java:973 — observed);
/// - armor := magma_cube only, (double)(1 * 3) = 3.0 (MagmaCube.java:65);
/// - attack_damage := slime/magma_cube only, (double)1 = 1.0
///   (Slime.java:124 / MagmaCube.java:64; NOT syncable but `base get` reads
///   the instance regardless). sulfur_cube's supplier lacks attack_damage
///   (Mob.createMobAttributes + TEMPT_RANGE only) -> failure-line branch.
/// Observed run #2 confirmed: slime/magma_cube attack_damage base get timed
/// out against the supplier literal (2.0) while the server answered 1.0.
fn load_time_base_console(id: &str, attr: &str, rows_console: &str) -> String {
    let ms = "0.30000001192092896";
    match id {
        "slime" => match attr {
            "attack_damage" => "1.0".to_string(),
            "max_health" => "1.0".to_string(),
            "movement_speed" => ms.to_string(),
            _ => rows_console.to_string(),
        },
        "magma_cube" => match attr {
            "attack_damage" => "1.0".to_string(),
            "armor" => "3.0".to_string(),
            "max_health" => "1.0".to_string(),
            "movement_speed" => ms.to_string(),
            _ => rows_console.to_string(),
        },
        "sulfur_cube" => match attr {
            "max_health" => "4.0".to_string(),
            "movement_speed" => ms.to_string(),
            _ => rows_console.to_string(),
        },
        _ => rows_console.to_string(),
    }
}

/// VANILLA: `/attribute <target> <attr> base get`
///   (`server/commands/AttributeCommand.java:54-57, 117-125`):
///   `getEntityWithAttribute` checks `AttributeMap.hasAttribute`
///   (instance OR supplier, AttributeMap.java:56-58 — no instance is created,
///   so no packet follows) and reports `getBaseValue`; on success the console
///   shows lang `commands.attribute.base_value.get.success` = "The base value
///   of attribute %s for entity %s is %s" with the `attribute.name.*`
///   rendering and `Double.toString(base)` (`TranslatableContents.getArgument`
///   -> `arg.toString()`). For an attribute ABSENT from the supplier the
///   command fails with lang `commands.attribute.failed.no_attribute` =
///   "Entity %s has no attribute %s" (`AttributeCommand.java:35-37,
///   97-105` via `getEntityWithAttribute` :100-101).
/// EXPECT: per species, `base get` on movement_speed / armor / max_health /
///   attack_damage reports exactly the load-time base (supplier literal, or
///   the cited cube-mob `setSize` override — `load_time_base_console`), or
///   the exact no-attribute failure line for the 35 species whose chain never
///   adds ATTACK_DAMAGE.
/// WHY: bases are the exact Java literals of the resolved `createAttributes`
///   chains (`attr_base_rows.rs`, anchored by the hand-read test above)
///   except the load-time cube-mob overrides; console renderings are
///   `Double.toString`.
/// DETECTS: a wrong supplier value for any species, an attribute wrongly
///   present/absent in a chain, wrong base reporting, a missed load-time
///   override.
/// LIMITS: stock-only (SmolMC has no `/attribute` — the known reds
///   `world::commands_matrix::attribute_base_get_and_set_syncs_max_health` /
///   `attribute_modifier_add_and_remove_syncs_modifiers` pin that gap); an
///   observer is joined (which also keeps the chunks the `@e[name=...]`
///   selectors scan loaded); species are summoned frozen so the readback
///   sees load-time state, and randomised `finalizeSpawn` rolls (horses,
///   pandas, zombie horses) are skipped deterministically (`SummonCommand`
///   NBT path passes `finalize=false`, :45-46 (NBT branch passes finalize=false; the finalizeSpawn gate is :70-74); `AbstractHorse.finalizeSpawn`
///   :1077-1084 -> `randomizeAttributes` never runs).
async fn supplier_base_get_chunk(b: &Backend, k: usize) {
    let w = watcher(b).await;
    let Backend::Stock(s) = b else {
        panic!("supplier_base_get_chunk is stock-only")
    };
    for (i, id) in chunk_species(k).iter().enumerate() {
        let sp = species_attrs(id);
        let name = format!("Attr_{id}");
        let nbt = format!("{{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"{name}\"}}");
        summon(b, &w, id, chunk_pos(i), &nbt).await;
        let sel = format!("@e[name={name},limit=1]");
        // Every ATTR_DISPLAY attribute, per species: supplier-present ->
        // success line with the exact load-time base (supplier literal or
        // the cited cube-mob override); supplier-absent (35 of 90 chains
        // lack attack_damage, e.g. cow/armadillo) -> the hasAttribute-gated
        // failure line (AttributeCommand.java:35-37, 97-105 via
        // AttributeMap.hasAttribute :56-58).
        for (attr, _) in ATTR_DISPLAY {
            match sp.attrs.iter().find(|a| a.attr == *attr) {
                Some(a) => {
                    let line = base_get_line(
                        attr,
                        &name,
                        &load_time_base_console(id, attr, a.base_console),
                    );
                    let got = s
                        .run(&format!("attribute {sel} minecraft:{attr} base get"), &line)
                        .await;
                    assert!(
                        got.contains(&line),
                        "{id}: {attr} base get line mismatch: {got}"
                    );
                }
                None => {
                    let line = no_attribute_line(&name, attr);
                    let got = s
                        .run(&format!("attribute {sel} minecraft:{attr} base get"), &line)
                        .await;
                    assert!(
                        got.contains(&line),
                        "{id}: {attr} no-attribute line mismatch: {got}"
                    );
                }
            }
        }
    }
    w.assert_healthy();
}

macro_rules! base_get_witnesses {
    ($($name:ident => $k:literal);* $(;)?) => {$(
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $name() {
            supplier_base_get_chunk(&Backend::stock("smolmc-flat").await, $k).await;
        }
    )*};
}

base_get_witnesses! {
    stock_witness_supplier_base_get_chunk_1 => 0;
    stock_witness_supplier_base_get_chunk_2 => 1;
    stock_witness_supplier_base_get_chunk_3 => 2;
    stock_witness_supplier_base_get_chunk_4 => 3;
    stock_witness_supplier_base_get_chunk_5 => 4;
    stock_witness_supplier_base_get_chunk_6 => 5;
}

// ------------------------------ /data get entity attributes readback (6)

/// VANILLA: `/data get entity <t> attributes` reads the saved `attributes`
///   tag (`world/entity/LivingEntity.java:767` stores `AttributeMap.pack()`;
///   `pack()` :156-167 covers EVERY created instance, syncable or not;
///   `DataCommands.getData` + `EntityDataAccessor.getPrintSuccess` render it
///   via `NbtUtils.toPrettyComponent` -> `TextComponentTagVisitor("")`:
///   inline `key: value` pairs, doubles as `Double.toString` + `d`
///   (`TextComponentTagVisitor.visitDouble` DOUBLE_SUFFIX "d"), strings
///   quoted, list elements joined ", ". Per-row field set
///   (`AttributeInstance.Packed.CODEC`, AttributeInstance.java:226-231):
///   `id` (holderByNameCodec), `base` (`optionalAlwaysPresentFieldOf` —
///   ALWAYS written, ExtraCodecs.java:850-858), `modifiers`
///   (`optionalFieldOf("modifiers", List.of())` — the datafixerupper 10.0.21
///   `Codec.lambda$optionalFieldOf$15` bytecode OMITS the field when the
///   value equals the default, so an empty modifier list renders as no
///   `modifiers` key at all). Compound-key order depends on the NBT store,
///   so assertions are order-independent substrings.
/// EXPECT (module-doc trace): a fresh `{NoAI:1b,...}` summon BEFORE any tick
///   has an EMPTY pack for every non-cube species — `has the following
///   entity data: []` — because nothing materialises at construction
///   (`LivingEntity.<init>:292` reads max_health through `getValue`,
///   AttributeMap.java:66-70, supplier fallback, no instance) and the FIVE
///   non-zombie species' `readAdditionalSaveData` chains touch no attributes.
///   The ZOMBIE is the exception among the six:
///   `Zombie.readAdditionalSaveData:378-383` ->
///   `setBaby(false)` -> `getAttribute(MOVEMENT_SPEED)` (:191) materialises
///   it AT LOAD, so the pre-tick pack is exactly the movement_speed row
///   `{base: 0.23000000417232513d, id: "minecraft:movement_speed"}`. AFTER
///   one server tick, every species' pack is that same movement_speed row at
///   its supplier base (first-aiStep `removeFrost`,
///   LivingEntity.java:3333-3346 -> :523-531, ungated by NoAI).
/// WHY: the pre/post-tick contrast pins BOTH ends of the materialisation
///   contract: load-time (zombie setBaby) vs first-tick (removeFrost), and
///   proves max_health is never in the pack for these species.
/// DETECTS: a wrongly materialised max_health (or any other) instance, wrong
///   supplier bases in the pack, a missing setBaby materialisation, a
///   rendering-contract drift (modifiers key, double suffix).
/// LIMITS: stock-only channel assertion (SmolMC's `data get entity` supports
///   players only — `crates/sessions/src/commands/data.rs:15` — and models no
///   attribute map; the SmolMC-side reds are the pairing dual tests above).
///   Fresh mobs: no `/attribute` command ran before the readback.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_witness_data_get_entity_attributes_six_species() {
    let b = Backend::stock("smolmc-flat").await;
    let w = watcher(&b).await;
    let Backend::Stock(s) = &b else {
        unreachable!()
    };
    // (species, name, movement_speed supplier base as Double.toString)
    let cases: &[(&str, &str, &str)] = &[
        ("cow", "AttrDgCow", "0.20000000298023224"),
        ("pig", "AttrDgPig", "0.25"),
        ("sheep", "AttrDgSheep", "0.23000000417232513"),
        ("zombie", "AttrDgZombie", "0.23000000417232513"),
        ("skeleton", "AttrDgSkeleton", "0.25"),
        ("creeper", "AttrDgCreeper", "0.25"),
    ];
    for (i, (id, name, ms_base)) in cases.iter().enumerate() {
        let nbt = format!("{{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"{name}\"}}");
        summon(&b, &w, id, chunk_pos(i), &nbt).await;
        let ms_row = format!("base: {ms_base}d, id: \"minecraft:movement_speed\"");
        // (a) pre-tick readback: zombie has its setBaby movement_speed row,
        //     every other species an EMPTY pack. The row substring above
        //     assumes base-before-id key order; fall back to the reverse
        //     order if the compound renders that way (order is not part of
        //     the traced contract — TextComponentTagVisitor prints the NBT
        //     compound's own iteration order).
        let ms_row_rev = format!("id: \"minecraft:movement_speed\", base: {ms_base}d");
        // The wait substring is the list-opening marker (key order inside the
        // compound is not part of the traced contract); content is asserted
        // below with both orderings.
        let line = s
            .run(
                &format!("data get entity @e[name={name},limit=1] attributes"),
                "has the following entity data: [",
            )
            .await;
        if *id == "zombie" {
            assert!(
                line.contains(&ms_row) || line.contains(&ms_row_rev),
                "zombie: pre-tick pack lacks the setBaby movement_speed row\n{line}"
            );
        } else {
            assert!(
                line.contains("has the following entity data: []"),
                "{id}: pre-tick pack must be EMPTY (nothing materialises at \
                 load; max_health reads through getValue)\n{line}"
            );
        }
        assert!(
            !line.contains("max_health") && !line.contains("modifiers"),
            "{id}: pre-tick pack has unexpected keys\n{line}"
        );
        // (b) one server tick: the ungated aiStep freezing block
        //     (LivingEntity.java:3333-3346 -> removeFrost :523-531)
        //     materialises MOVEMENT_SPEED; the pack is now exactly that row.
        b.tick(1).await;
        let line = s
            .run(
                &format!("data get entity @e[name={name},limit=1] attributes"),
                "has the following entity data: [",
            )
            .await;
        assert!(
            (line.contains(&ms_row) || line.contains(&ms_row_rev))
                && !line.contains("max_health")
                && !line.contains("modifiers"),
            "{id}: post-tick pack must be exactly the movement_speed row \
             (supplier base, no modifiers key, no max_health)\n{line}"
        );
    }
    w.assert_healthy();
}

// ------------------------------------------------- B-1: Size>1 cube contract

/// Assert an exact data-get `attributes` pack: every expected row substring
/// (in EITHER compound key order — the NBT store's iteration order is not
/// part of the traced contract) must be present, the row count must match
/// exactly (the `id: "minecraft:` marker count), and none of the other
/// attribute names nor a `modifiers` key may appear.
fn assert_exact_pack(what: &str, line: &str, rows: &[(&str, &str)]) {
    for (attr, base) in rows.iter() {
        let a = format!("id: \"minecraft:{attr}\", base: {base}d");
        let b = format!("base: {base}d, id: \"minecraft:{attr}\"");
        assert!(
            line.contains(&a) || line.contains(&b),
            "{what}: pack lacks the row {attr}={base}d\n{line}"
        );
    }
    let count = line.matches("id: \"minecraft:").count();
    assert_eq!(
        count,
        rows.len(),
        "{what}: pack row count {count} != expected {}\n{line}",
        rows.len()
    );
    for bad in [
        "attack_damage",
        "armor",
        "max_health",
        "movement_speed",
        "modifiers",
    ] {
        if !rows.iter().any(|(a, _)| *a == bad) {
            assert!(
                !line.contains(bad),
                "{what}: pack must not contain {bad}\n{line}"
            );
        }
    }
}

/// VANILLA: cube mobs summoned with the `Size:1` NBT tag — the in-game size
/// is 2, and the whole contract is deterministic: `AbstractCubeMob.
/// readAdditionalSaveData:110-114` :111 reads the tag (`getIntOr("Size", 0)
/// + 1`) — the same tag `addAdditionalSaveData:103-107` writes (:105
/// `putInt("Size", getSize() - 1)`) — and calls `setSize(2, false)`. No
/// damage, no split, no interaction: a plain `/summon ... {Size:1}` reaches
/// `setSize(2, false)` directly (validator B-1 — the "via damage" framing
/// in the earlier omission note was inaccurate; the tag path is the cheap
/// one). `setSize:80-92` (:82 `Mth.clamp(size, 1, 127)` -> actualSize 2):
/// - `setCubeMobHealth(2)` (:87 -> :94-96): MAX_HEALTH base :=
///   `(double)(actualSize * actualSize)` = 4.0; **sulfur_cube overrides**
///   `setCubeMobHealth` (SulfurCube.java:972-975): `(double)(4 *
///   actualSize)` = 8.0 — the formulas diverge at size>1 (coincide only at
///   actualSize 4: 4² = 4·4 = 16).
/// - MOVEMENT_SPEED base := `(double)(0.2F + 0.1F * (float)2)` (:88) =
///   **(double)0.4F = 0.4000000059604645** — Java FLOAT arithmetic first
///   (0.1F·2.0F = 0.2F exact, 0.2F + 0.2F = 0.4F exact — float32-verified),
///   THEN widen to double.
/// - `Slime.setSize:120-126` :124 ATTACK_DAMAGE := `(double)actualSize` =
///   2.0 — NOT syncable (Attributes.java:14): base-get/pack only, NEVER the
///   wire. `MagmaCube.setSize:60-67` :64 ATTACK_DAMAGE := 2.0; :65 ARMOR :=
///   `(double)(size * 3)` = 6.0 — syncable, on the wire; NOTE :65 uses the
///   UNCLAMPED `size` PARAM (the others use `actualSize` — identical here,
///   they diverge only beyond the clamp bound 127).
/// - **Health at load, NOT a first-tick transition** (corrects the B-1
///   spec's timing model — probe-verified): `updateHealth=false` (:89-91)
///   skips setHealth, BUT `LivingEntity.readAdditionalSaveData:817` :837
///   runs `setHealth(input.getFloatOr("Health", this.getMaxHealth()))` — and
///   `AbstractCubeMob.readAdditionalSaveData` :111-112 calls setSize BEFORE
///   `super`, so the Health default resolves against the NEW max: a fresh
///   `{Size:1}` summon has Health == 4.0f/8.0f AT LOAD (observed: zero
///   ticks elapsed, `data get ... Health` already clamped). The ctor's 20.0
///   (:291-292 via setHealth's own clamp :1241-1243) is overwritten during
///   load. The `setHealth` clamp (`Mth.clamp(h, 0, getMaxHealth())` :1242)
///   is observable ONLY with an explicit oversized Health tag — the control
///   below (`{Health:20.0f,Size:1}` -> 4.0f). The first tick's
///   `refreshDirtyAttributes:1183-1194` -> `onAttributeUpdated:1196-1210`
///   (:1199-1203) is a NO-OP here: getHealth() == getMaxHealth() already.
/// EXPECT: per species: pre-tick Health == the size-2 max (4.0f slime/
///   magma, 8.0f sulfur); pre-tick pack == exactly the load-materialised
///   rows (slime 3: movement_speed/max_health/attack_damage; magma 4: +
///   armor; sulfur 2: no attack_damage — supplier lacks it); base get x4 at
///   the size-2 bases (sulfur attack_damage -> the no-attribute failure
///   line); the clamp control -> 4.0f; wire: the 2-packet class with rows
///   [max_health, movement_speed(, armor)] at the size-2 bases (magma armor
///   PRESENT, slime/sulfur armor ABSENT, attack_damage NEVER on the wire);
///   EntityData health cross-check; post-tick Health stable.
/// WHY: every base is the exact Java literal of the cited line (float
///   arithmetic then widen, float32-verified); the pack/base-get split pins
///   the syncable closure at size>1 exactly as at size 1.
/// DETECTS: a setSize formula that ignores the size argument, a lost
///   sulfur override divergence, a syncable-closure regression at size>1,
///   a health-clamp contract drift, a wrong pack membership.
/// LIMITS: stock-only (SmolMC has no /attribute and no data-get-for-mobs;
///   the SmolMC half is the ATTR-01/02 MISSING family, not a mask). Summon
///   positions sit at SITE_Z+16 — clear of the chunk grid (max Z+12) and
///   the other standalone witnesses (Z+0), within the watcher's tracking
///   range. Size:3 (the formulas' coincidence point, both 16.0) is derived
///   but not summoned — Size:1 is the divergent, load-deterministic case.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_witness_cube_size1_attributes() {
    let b = Backend::stock("smolmc-flat").await;
    let w = watcher(&b).await;
    let Backend::Stock(s) = &b else {
        unreachable!()
    };
    // (species, index, movement_speed base console, max_health console,
    //  magma-only armor flag handled inline)
    let cases: &[(&str, usize, &str, &str)] = &[
        ("slime", 0, "0.4000000059604645", "4.0"),
        ("magma_cube", 1, "0.4000000059604645", "4.0"),
        ("sulfur_cube", 2, "0.4000000059604645", "8.0"),
    ];
    for (id, i, ms_console, mh_console) in cases.iter() {
        let name = format!("AttrSz{i}");
        let nbt =
            format!("{{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"{name}\",Size:1}}");
        let pos = [SITE_X + (*i as f64) * 4.0, GROUND, SITE_Z + 16.0];
        let mark = w.mark();
        let mob = summon(&b, &w, id, pos, &nbt).await;
        // (a) pre-tick Health == the size-2 max (load-time, :837 default
        //     resolves post-setSize; ZERO ticks have run since the summon).
        let sel = format!("@e[name={name},limit=1]");
        let h0 = s
            .run(
                &format!("data get entity {sel} Health"),
                &format!("has the following entity data: {mh_console}f"),
            )
            .await;
        assert!(
            h0.contains(&format!("has the following entity data: {mh_console}f")),
            "{id}: pre-tick Health must be the size-2 max {mh_console}f:\n{h0}"
        );
        // (b) pre-tick pack: exactly the load-materialised rows.
        let pack = s
            .run(
                &format!("data get entity {sel} attributes"),
                "has the following entity data: [",
            )
            .await;
        let mut rows: Vec<(&str, &str)> =
            vec![("movement_speed", ms_console), ("max_health", mh_console)];
        if *id == "magma_cube" {
            rows.push(("armor", "6.0"));
        }
        if *id != "sulfur_cube" {
            rows.push(("attack_damage", "2.0"));
        }
        rows.sort_by_key(|(a, _)| *a);
        assert_exact_pack(&format!("{id} Size:1 pre-tick pack"), &pack, &rows);
        // (c) base get x4 at the size-2 bases.
        let mh_line = base_get_line("max_health", &name, mh_console);
        s.run(
            &format!("attribute {sel} minecraft:max_health base get"),
            &mh_line,
        )
        .await;
        let ms_line = base_get_line("movement_speed", &name, ms_console);
        s.run(
            &format!("attribute {sel} minecraft:movement_speed base get"),
            &ms_line,
        )
        .await;
        match *id {
            "magma_cube" => {
                let ar_line = base_get_line("armor", &name, "6.0");
                s.run(
                    &format!("attribute {sel} minecraft:armor base get"),
                    &ar_line,
                )
                .await;
            }
            _ => {
                // slime: supplier 0.0, no instance (setSize never touches
                // ARMOR); sulfur: supplier 0.0, no instance.
                let ar_line = base_get_line("armor", &name, "0.0");
                s.run(
                    &format!("attribute {sel} minecraft:armor base get"),
                    &ar_line,
                )
                .await;
            }
        }
        match *id {
            "sulfur_cube" => {
                // supplier lacks ATTACK_DAMAGE (SulfurCube.createSulfurCube
                // Attributes:669-671 = Mob.createMobAttributes + TEMPT_RANGE)
                // and setSize never adds it -> hasAttribute false -> the
                // failure line (AttributeCommand.java:35-37, 97-105).
                let nf = no_attribute_line(&name, "attack_damage");
                s.run(
                    &format!("attribute {sel} minecraft:attack_damage base get"),
                    &nf,
                )
                .await;
            }
            _ => {
                // slime/magma: instance materialised at load (Slime:124 /
                // MagmaCube:64) with base (double)2 = 2.0.
                let ad_line = base_get_line("attack_damage", &name, "2.0");
                s.run(
                    &format!("attribute {sel} minecraft:attack_damage base get"),
                    &ad_line,
                )
                .await;
            }
        }
        // (d) the clamp control (slime only): an explicit oversized Health
        //     tag is clamped AT LOAD by setHealth:1242 — the only observable
        //     clamp branch for a fresh summon (:837 default needs no clamp).
        if *id == "slime" {
            let cname = "AttrSzClamp";
            let cnbt = format!(
                "{{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"{cname}\",Health:20.0f,Size:1}}"
            );
            summon(
                &b,
                &w,
                "slime",
                [SITE_X + 12.0, GROUND, SITE_Z + 16.0],
                &cnbt,
            )
            .await;
            let hc = s
                .run(
                    &format!("data get entity @e[name={cname},limit=1] Health"),
                    "has the following entity data: 4.0f",
                )
                .await;
            assert!(
                hc.contains("has the following entity data: 4.0f"),
                "slime clamp control: Health 20.0f must clamp to 4.0f at load \
                 (setHealth:1242 via readAdditionalSaveData:837):\n{hc}"
            );
        }
        // (e) wire: the 2-packet class at the size-2 bases + EntityData
        //     health cross-check + post-tick Health stability.
        b.until(
            &w,
            10,
            &format!("PRECONDITION: first UpdateAttributes for {id} #{mob}"),
            |st| {
                st.events[mark..]
                    .iter()
                    .any(|e| matches!(e.pkt, Cb::UpdateAttributes { id: i2, .. } if i2 == mob))
            },
        )
        .await;
        b.tick(4).await;
        b.quiet().await;
        let ev = w.events_since(mark);
        let packets = attr_packets(&ev, mob);
        assert_eq!(
            packets.len(),
            2,
            "{id}: Size:1 must receive the 2-packet class (pairing bundle + \
             dirty resend), got {}:\n{}",
            packets.len(),
            quiet(&ev)
        );
        let want_h: f32 = mh_console.parse().unwrap_or(f32::NAN);
        for (pi, (_t, prs)) in packets.iter().enumerate() {
            let mut got: Vec<(&str, f64)> = Vec::new();
            for r in prs.iter() {
                got.push((vanilla_attr_name(r.attribute), r.base));
            }
            got.sort_by_key(|(n, _)| *n);
            let mut want: Vec<(&str, f64)> = vec![
                ("max_health", mh_console.parse::<f64>().unwrap_or(f64::NAN)),
                (
                    "movement_speed",
                    ms_console.parse::<f64>().unwrap_or(f64::NAN),
                ),
            ];
            if *id == "magma_cube" {
                want.push(("armor", 6.0));
            }
            want.sort_by_key(|(n, _)| *n);
            assert_eq!(
                got.len(),
                want.len(),
                "{id}: packet {pi} rows {:?} != traced {:?} (attack_damage \
                 is non-syncable and must NEVER appear)",
                got,
                want
            );
            for (g, wd) in got.iter().zip(want.iter()) {
                assert_eq!(g.0, wd.0, "{id}: packet {pi} attribute mismatch");
                assert!(
                    (g.1 - wd.1).abs() < 1e-12,
                    "{id}: packet {pi} {} base {} != vanilla {}",
                    g.0,
                    g.1,
                    wd.1
                );
            }
        }
        // EntityData health: the load-time value (== the size-2 max).
        let health = ev.iter().find_map(|e| match &e.pkt {
            Cb::EntityData { id: i2, values } if *i2 == mob => values.iter().find_map(|(k, v)| {
                if *k == 9 {
                    match v {
                        MetaValue::Float(h) => Some(*h),
                        _ => None,
                    }
                } else {
                    None
                }
            }),
            _ => None,
        });
        assert!(
            health.is_some_and(|h| (f64::from(h) - f64::from(want_h)).abs() < 1e-4),
            "{id}: EntityData health {health:?} != the size-2 max {want_h} \
             (load-time clamp via readAdditionalSaveData:837):\n{}",
            quiet(&ev)
        );
        // (f) post-tick Health: stable (onAttributeUpdated is a no-op when
        //     health == max, :1199-1203).
        let h1 = s
            .run(
                &format!("data get entity {sel} Health"),
                &format!("has the following entity data: {mh_console}f"),
            )
            .await;
        assert!(
            h1.contains(&format!("has the following entity data: {mh_console}f")),
            "{id}: post-tick Health must stay {mh_console}f:\n{h1}"
        );
    }
    w.assert_healthy();
}

// ------------------------------------------------- R-5: Zoglin baby damage

/// VANILLA: the Zoglin BABY attack_damage load-time override.
/// `Zoglin.readAdditionalSaveData:304-307` :306 reads
/// `setBaby(input.getBooleanOr("IsBaby", false))` -> `Zoglin.setBaby:230-236`
/// :232-234 (server-side + baby): `getAttribute(ATTACK_DAMAGE).setBaseValue
/// (0.5D)` — the SUPPLIER base is 6.0 (Zoglin.createAttributes:142-144,
/// Monster.createMonsterAttributes + overrides). ATTACK_DAMAGE is NOT
/// syncable (Attributes.java:14): the override reaches base-get and the
/// data-get pack, NEVER the wire (the pairing bundle stays syncable-only;
/// the baby flag itself is synched DATA, not an attribute).
/// EXPECT: baby summon (IsBaby:1b): pre-tick pack == exactly
/// [attack_damage 0.5d] (one row — nothing else materialises at load);
/// base get attack_damage 0.5 (instance) / max_health 40.0 (supplier — no
/// instance); wire after settle: exactly ONE packet [movement_speed
/// 0.30000001192092896] (the one-packet class — the first aiStep's
/// removeFrost); post-tick pack == [attack_damage 0.5d, movement_speed
/// 0.30000001192092896d] (two rows). Adult control (IsBaby:0b): base get
/// attack_damage 6.0 (supplier — :232 gates on `baby`, no instance) and
/// pre-tick pack EMPTY.
/// WHY: the 0.5 literal is the exact Java constant (Zoglin.java:233); the
/// adult control proves the override is load-time-and-baby-specific, not a
/// supplier value.
/// DETECTS: a lost baby override, a wrong literal, a syncable-closure
/// regression (attack_damage leaking to the wire), an adult misreported as
/// overridden.
/// LIMITS: stock-only (SmolMC: ATTR-01/02 MISSING family + no data-get-for-
/// mobs). Position SITE_Z+16 (clear of the chunk grid, per the B-1
/// witness). The Zoglin baby's synched DATA_BABY_ID wire byte is out of
/// scope here (entity-data family, not attributes).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_witness_zoglin_baby_attack_damage() {
    let b = Backend::stock("smolmc-flat").await;
    let w = watcher(&b).await;
    let Backend::Stock(s) = &b else {
        unreachable!()
    };
    // (name, IsBaby NBT value, position)
    let cases: &[(&str, &str, [f64; 3])] = &[
        ("AttrZogB", "1b", [SITE_X + 2.0, GROUND, SITE_Z + 16.0]),
        ("AttrZogA", "0b", [SITE_X + 6.0, GROUND, SITE_Z + 16.0]),
    ];
    for (name, baby, pos) in cases.iter() {
        let nbt = format!(
            "{{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"{name}\",IsBaby:{baby}}}"
        );
        let mark = w.mark();
        let mob = summon(&b, &w, "zoglin", *pos, &nbt).await;
        let sel = format!("@e[name={name},limit=1]");
        // pre-tick pack: baby == exactly the attack_damage 0.5 row;
        // adult == EMPTY (no instance; setBaby gates on `baby`).
        let pack = s
            .run(
                &format!("data get entity {sel} attributes"),
                "has the following entity data: [",
            )
            .await;
        if *baby == "1b" {
            assert_exact_pack(
                &format!("{name} baby pre-tick pack"),
                &pack,
                &[("attack_damage", "0.5")],
            );
        } else {
            assert!(
                pack.contains("has the following entity data: []"),
                "{name} adult pre-tick pack must be EMPTY (setBaby:232 gates \
                 on `baby`; no instance materialises):\n{pack}"
            );
        }
        // base get: attack_damage (0.5 baby instance / 6.0 adult supplier)
        // and max_health (40.0 supplier — no instance either way).
        let ad_console = if *baby == "1b" { "0.5" } else { "6.0" };
        let ad_line = base_get_line("attack_damage", name, ad_console);
        s.run(
            &format!("attribute {sel} minecraft:attack_damage base get"),
            &ad_line,
        )
        .await;
        let mh_line = base_get_line("max_health", name, "40.0");
        s.run(
            &format!("attribute {sel} minecraft:max_health base get"),
            &mh_line,
        )
        .await;
        if *baby == "1b" {
            // wire: the one-packet class (ATTACK_DAMAGE non-syncable never
            // reaches it) + post-tick pack gains the movement_speed row.
            b.until(
                &w,
                10,
                &format!("PRECONDITION: first UpdateAttributes for baby zoglin #{mob}"),
                |st| {
                    st.events[mark..]
                        .iter()
                        .any(|e| matches!(e.pkt, Cb::UpdateAttributes { id: i2, .. } if i2 == mob))
                },
            )
            .await;
            b.tick(4).await;
            b.quiet().await;
            let ev = w.events_since(mark);
            let packets = attr_packets(&ev, mob);
            assert_eq!(
                packets.len(),
                1,
                "baby zoglin: the wire must stay syncable-only (attack_damage \
                 0.5 NEVER syncs) — exactly 1 packet expected, got {}:\n{}",
                packets.len(),
                quiet(&ev)
            );
            let (_t, prs) = &packets[0];
            assert_eq!(prs.len(), 1, "baby zoglin: packet rows {:?}", prs);
            assert_eq!(
                vanilla_attr_name(prs[0].attribute),
                "movement_speed",
                "baby zoglin: the only wire row must be movement_speed"
            );
            assert!(
                (prs[0].base - 0.30000001192092896).abs() < 1e-12,
                "baby zoglin: movement_speed base {} != 0.30000001192092896",
                prs[0].base
            );
            let pack2 = s
                .run(
                    &format!("data get entity {sel} attributes"),
                    "has the following entity data: [",
                )
                .await;
            assert_exact_pack(
                "baby zoglin post-tick pack",
                &pack2,
                &[
                    ("attack_damage", "0.5"),
                    ("movement_speed", "0.30000001192092896"),
                ],
            );
        }
    }
    w.assert_healthy();
}
