//! H3 attribute-system slice B: non-syncable negatives.
//! Status: Awaiting validation.
//!
//! `Attributes.java` registers 40 attributes; exactly 8 lack
//! `setSyncable(true)`: attack_damage (:14), attack_knockback (:15),
//! follow_range (:27), knockback_resistance (:31), spawn_reinforcements (:43),
//! tempt_range (:47), waypoint_transmit_range (:49), waypoint_receive_range
//! (:50). The sync path is filtered twice:
//! - `AttributeMap.onAttributeModified` (AttributeMap.java:28-34) adds an
//!   instance to `attributesToSync` ONLY when `isClientSyncable()`;
//! - `ServerEntity.sendPairingData` (ServerEntity.java:347-350) sends
//!   `getSyncableAttributes()` (AttributeMap.java:44-48 — filtered by
//!   `isClientSyncable`), and `ServerEntity.sendDirtyEntityData`
//!   (ServerEntity.java:420-427) sends `getAttributesToSync()`.
//! So a non-syncable attribute may NEVER appear in any
//! `ClientboundUpdateAttributesPacket` — even after it was created and its
//! base mutated. Each negative below carries its positive trigger IN THE SAME
//! scenario: the mutating `/attribute ... base set/get` console feedback (the
//! instance exists and the mutation happened server-side) plus a syncable
//! control change whose UpdateAttributes row must arrive in the same window.
//!
//! SmolMC has no `/attribute` command (known reds:
//! `world::commands_matrix::attribute_base_get_and_set_syncs_max_health`,
//! `attribute_modifier_add_and_remove_syncs_modifiers`), so the mutation
//! scenarios are red on SmolMC until it exists — classified MISSING, never
//! skipped. The pairing-window negative runs on both backends.
use super::attr_base_support::*;
use super::edge_phys_support::*;
use super::edge_sync2_support::STILL;
use crate::vanilla_likeness::harness::Client;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::vanilla;

/// Generic SmolMC feedback key prefix: any faithful implementation reports
/// `commands.attribute.*` translation keys (the suite's convention — e.g.
/// `commands.summon.success[...]`). Today SmolMC reports an unknown-command
/// chat instead, so these dual tests are red on SmolMC by design.
const SMOL_KEY: &str = "commands.attribute.";

/// Run an `/attribute` command on both backends: stock console (exact English
/// feedback line) vs SmolMC operator chat command.
async fn attr_cmd(b: &Backend, w: &Client, command: &str, stock_line: &str) {
    cmd(b, w, command, stock_line, SMOL_KEY).await;
}

/// VANILLA: see module doc — `Attributes.java` setSyncable filter.
/// PATH: /summon -> (pairing bundle iff load-time materialised) -> first
///   server aiStep materialises MOVEMENT_SPEED (`removeFrost`,
///   LivingEntity.java:3333-3346 -> :523-531, ungated by NoAI) ->
///   `sendDirtyEntityData` (ServerEntity.java:409-429) ->
///   `ClientboundUpdateAttributesPacket(attributesToSync)`.
/// EXPECT: for each of the 6 SmolMC-summonable species, the settled window
///   contains at least one UpdateAttributes for the mob (positive carrier:
///   the `movement_speed` row with the exact supplier base — the first-tick
///   `removeFrost` materialisation; module-doc trace in attr_base_matrix)
///   and NO packet row with any of the 8 non-syncable ids.
/// WHY: `sendDirtyEntityData` sends `attributesToSync`, which
///   `onAttributeModified` (AttributeMap.java:28-34) only fills for
///   `isClientSyncable()` attributes; the 8 ids belong to attributes
///   registered without `setSyncable(true)`.
/// DETECTS: non-syncable leakage on the dirty sync (e.g. a cube-mob-style
///   path materialising attack_damage alongside syncable attrs —
///   AbstractCubeMob setSize), missing attribute sync (SmolMC today —
///   parity failure, not a mask).
/// LIMITS: stock honours the `NoAI` NBT; SmolMC's `/summon` ignores mob NBT
///   (ENT-edge_sync-04 mask family) — the SmolMC half is red on the missing
///   UpdateAttributes packet itself.
async fn pairing_negative_six_species(b: &Backend) {
    let w = watcher(b).await;
    // (species, movement_speed supplier base) — hand-anchored rows in
    // attr_base_matrix (attr_base_derive.py output).
    let species: &[(&str, f64)] = &[
        ("cow", 0.20000000298023224),
        ("pig", 0.25),
        ("sheep", 0.23000000417232513),
        ("zombie", 0.23000000417232513),
        ("skeleton", 0.25),
        ("creeper", 0.25),
    ];
    for (i, (id, want_ms)) in species.iter().enumerate() {
        let pos = [
            SITE_X + (i as f64 % 3.0) * 5.0,
            GROUND,
            SITE_Z + (i as f64 / 3.0).floor() * 5.0,
        ];
        let mark = w.mark();
        let mob = summon(b, &w, id, pos, STILL).await;
        // Positive carrier: some UpdateAttributes must arrive (the zombie's
        // pairing bundle immediately; everyone else on the first dirty sync
        // after the materialising tick).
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
        b.tick(2).await;
        b.quiet().await;
        let ev = w.events_since(mark);
        let (base, _) = attr_packets(&ev, mob)
            .last()
            .and_then(|(_, rows)| row_for(rows, "movement_speed"))
            .unwrap_or_else(|| {
                panic!(
                    "{id}: settled packets lack the movement_speed row:\n{}",
                    quiet(&ev)
                )
            });
        assert!(
            (base - want_ms).abs() < 1e-12,
            "{id}: movement_speed base {base} != {want_ms}"
        );
        // The negative: no non-syncable id on ANY packet for this mob, and
        // every row id is one of the 32 syncable attributes.
        assert_no_nonsyncable_rows(&format!("{id} attr sync"), &ev, mob);
        assert_only_syncable_rows(&format!("{id} attr sync"), &ev, mob);
    }
    w.assert_healthy();
}

dual! {
    pairing_carries_no_nonsyncable_attributes / stock_witness_pairing_carries_no_nonsyncable_attributes => pairing_negative_six_species();
}

/// VANILLA: module doc — a non-syncable instance that was CREATED and MUTATED
///   still never reaches the wire, while a syncable control change in the
///   same window does.
/// PATH: console `/attribute <t> <attr> base set N` -> `setAttributeBase`
///   (AttributeCommand.java:149-155) -> `AttributeInstance.setBaseValue`
///   (:47-52) -> `setDirty` -> `AttributeMap.onAttributeModified` (:28-34:
///   syncable-only into `attributesToSync`) -> `ServerEntity.sendDirtyEntityData`
///   (:420-427) inside the `sendChanges` sync gate.
/// EXPECT: zombie: attack_damage 5.0, follow_range 40.0,
///   knockback_resistance -1.0, spawn_reinforcements 0.5, attack_knockback
///   1.5, waypoint_transmit_range 2.0 — each set succeeds (exact feedback
///   line) and each `base get` reports the new value (mutation proven), yet
///   NO UpdateAttributes packet for the zombie carries any of those ids;
///   the control `max_health base set 21` DOES arrive as an UpdateAttributes
///   row (base 21.0). Cow: tempt_range 12.0 set+get proven, never synced;
///   control max_health 11.0 arrives.
/// WHY: `isClientSyncable()` is false for exactly the 8 ids above; the
///   feedback/base-get lines are lang
///   `commands.attribute.base_value.{set,get}.success` + `Double.toString`.
/// DETECTS: a server that syncs on dirty regardless of syncable, or that
///   drops the syncable control as well (vacuous negative).
/// LIMITS: stock-only command channel in practice (SmolMC lacks `/attribute`
///   -> red MISSING, see module doc); the mobs are fresh summons, so no
///   pre-existing modifiers interfere.
async fn changed_nonsyncable_never_sync(b: &Backend) {
    let w = watcher(b).await;

    // ---- zombie: five non-syncable mutations + the waypoint pair member.
    let zmark = w.mark();
    let z = summon(
        b,
        &w,
        "zombie",
        [SITE_X, GROUND, SITE_Z],
        "{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"AttrNZ\"}",
    )
    .await;
    let zsel = "@e[name=AttrNZ,limit=1]";
    let mutations: &[(&str, &str, f64, &str)] = &[
        ("attack_damage", "Attack Damage", 5.0, "5.0"),
        ("follow_range", "Mob Follow Range", 40.0, "40.0"),
        ("knockback_resistance", "Knockback Resistance", -1.0, "-1.0"),
        ("spawn_reinforcements", "Zombie Reinforcements", 0.5, "0.5"),
        ("attack_knockback", "Attack Knockback", 1.5, "1.5"),
        (
            "waypoint_transmit_range",
            "Waypoint Transmit Range",
            2.0,
            "2.0",
        ),
    ];
    for (attr, display, _v, rendered) in mutations {
        attr_cmd(
            b,
            &w,
            &format!("attribute {zsel} minecraft:{attr} base set {rendered}"),
            &format!("The base value for attribute {display} for entity AttrNZ set to {rendered}"),
        )
        .await;
        attr_cmd(
            b,
            &w,
            &format!("attribute {zsel} minecraft:{attr} base get"),
            &format!("The base value of attribute {display} for entity AttrNZ is {rendered}"),
        )
        .await;
    }
    // ---- cow: tempt_range (the Animal-chain non-syncable).
    let cmark = w.mark();
    let c = summon(
        b,
        &w,
        "cow",
        [SITE_X, GROUND, SITE_Z + 6.0],
        "{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"AttrNC\"}",
    )
    .await;
    let csel = "@e[name=AttrNC,limit=1]";
    attr_cmd(
        b,
        &w,
        &format!("attribute {csel} minecraft:tempt_range base set 12"),
        "The base value for attribute Mob Tempt Range for entity AttrNC set to 12.0",
    )
    .await;
    attr_cmd(
        b,
        &w,
        &format!("attribute {csel} minecraft:tempt_range base get"),
        "The base value of attribute Mob Tempt Range for entity AttrNC is 12.0",
    )
    .await;

    // ---- positive controls: syncable mutations MUST sync in this window.
    attr_cmd(
        b,
        &w,
        &format!("attribute {zsel} minecraft:max_health base set 21"),
        "The base value for attribute Max Health for entity AttrNZ set to 21.0",
    )
    .await;
    b.until(
        &w,
        8,
        "control UpdateAttributes: zombie max_health base 21",
        |st| {
            st.events[zmark..].iter().any(|e| match &e.pkt {
                Cb::UpdateAttributes { id, values } if *id == z => values.iter().any(|v| {
                    v.attribute == vanilla::attribute("max_health") && (v.base - 21.0).abs() < 1e-12
                }),
                _ => false,
            })
        },
    )
    .await;
    attr_cmd(
        b,
        &w,
        &format!("attribute {csel} minecraft:max_health base set 11"),
        "The base value for attribute Max Health for entity AttrNC set to 11.0",
    )
    .await;
    b.until(
        &w,
        8,
        "control UpdateAttributes: cow max_health base 11",
        |st| {
            st.events[cmark..].iter().any(|e| match &e.pkt {
                Cb::UpdateAttributes { id, values } if *id == c => values.iter().any(|v| {
                    v.attribute == vanilla::attribute("max_health") && (v.base - 11.0).abs() < 1e-12
                }),
                _ => false,
            })
        },
    )
    .await;
    // Settle past the sync gate so any (forbidden) late sync would arrive.
    b.tick(4).await;
    b.quiet().await;

    // ---- negatives over the whole window.
    let ev_z = w.events_since(zmark);
    let ev_c = w.events_since(cmark);
    let zn = nonsyncable_ids();
    for (_, rows) in attr_packets(&ev_z, z) {
        for r in rows {
            assert!(
                !zn.contains(&r.attribute),
                "zombie: non-syncable attribute {} synced after its base was mutated:\nrows: {rows:?}",
                vanilla::ATTRIBUTES
                    .get(usize::try_from(r.attribute).unwrap_or(usize::MAX))
                    .copied()
                    .unwrap_or("<invalid>"),
            );
        }
    }
    for (_, rows) in attr_packets(&ev_c, c) {
        for r in rows {
            assert!(
                !zn.contains(&r.attribute),
                "cow: non-syncable attribute {} synced after tempt_range was mutated",
                vanilla::ATTRIBUTES
                    .get(usize::try_from(r.attribute).unwrap_or(usize::MAX))
                    .copied()
                    .unwrap_or("<invalid>"),
            );
        }
    }
    w.assert_healthy();
}

dual! {
    changed_nonsyncable_never_sync_with_syncable_control / stock_witness_changed_nonsyncable_never_sync => changed_nonsyncable_never_sync();
}

/// VANILLA: the same non-syncable filter for the PLAYER supplier
///   (`Player.createAttributes` Player.java:209-211 carries attack_damage
///   1.0, attack_knockback, knockback_resistance and BOTH waypoint ranges
///   6.0E7 — all non-syncable).
/// PATH: console `/attribute AttrP1 ...` mutates the player's instances;
///   `AttributeMap.onAttributeModified` keeps non-syncable instances out of
///   `attributesToSync`; the watcher receives the player's pairing
///   UpdateAttributes and any later dirty syncs — none may carry a
///   non-syncable id; the `max_health base set 25` control must arrive.
/// EXPECT: attack_damage 5.0, waypoint_transmit_range 1.0,
///   knockback_resistance -1.0, attack_knockback 1.5 all set+get proven;
///   none ever appears for the player id; the max_health control row (25.0)
///   arrives.
/// WHY: same `isClientSyncable()` filter as the mob path.
/// DETECTS: player attribute leakage of non-syncable ids; missing control.
/// LIMITS: stock-only command channel in practice (SmolMC lacks
///   `/attribute`); the player stands still in creative-free survival on the
///   flat spawn (no damage sources; `respawn_radius 0`, world spawn 0 64 0).
async fn player_nonsyncable_never_sync(b: &Backend) {
    let w = watcher(b).await;
    let p1 = b.join("AttrP1").await;
    b.move_player(&p1, "AttrP1", [2.5, 64.0, 0.5], None).await;
    b.tick(2).await;
    b.quiet().await;

    // Positive evidence the target exists for the observer: its AddEntity.
    let p1_uuid = {
        let st = p1.st();
        st.uuid
    };
    let all = w.events_since(0);
    let p1_id = all
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, uuid, .. } if uuid == p1_uuid => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| panic!("PRECONDITION: observer never received AddEntity for AttrP1"));

    let mark = w.mark();
    let mutations: &[(&str, &str, &str, &str)] = &[
        ("attack_damage", "Attack Damage", "5", "5.0"),
        (
            "waypoint_transmit_range",
            "Waypoint Transmit Range",
            "1",
            "1.0",
        ),
        ("knockback_resistance", "Knockback Resistance", "-1", "-1.0"),
        ("attack_knockback", "Attack Knockback", "1.5", "1.5"),
    ];
    for (attr, display, value, rendered) in mutations {
        attr_cmd(
            b,
            &w,
            &format!("attribute AttrP1 minecraft:{attr} base set {value}"),
            &format!("The base value for attribute {display} for entity AttrP1 set to {rendered}"),
        )
        .await;
        attr_cmd(
            b,
            &w,
            &format!("attribute AttrP1 minecraft:{attr} base get"),
            &format!("The base value of attribute {display} for entity AttrP1 is {rendered}"),
        )
        .await;
    }
    // Control: syncable max_health must sync.
    attr_cmd(
        b,
        &w,
        "attribute AttrP1 minecraft:max_health base set 25",
        "The base value for attribute Max Health for entity AttrP1 set to 25.0",
    )
    .await;
    b.until(
        &w,
        8,
        "control UpdateAttributes: player max_health base 25",
        |st| {
            st.events[mark..].iter().any(|e| match &e.pkt {
                Cb::UpdateAttributes { id, values } if *id == p1_id => values.iter().any(|v| {
                    v.attribute == vanilla::attribute("max_health") && (v.base - 25.0).abs() < 1e-12
                }),
                _ => false,
            })
        },
    )
    .await;
    b.tick(4).await;
    b.quiet().await;

    // Negatives over the whole observed window (player pairing included).
    let ev = w.events_since(0);
    let zn = nonsyncable_ids();
    let mut scanned = 0usize;
    for (_, rows) in attr_packets(&ev, p1_id) {
        scanned += 1;
        for r in rows {
            assert!(
                !zn.contains(&r.attribute),
                "player: non-syncable attribute {} synced (instance was mutated server-side):\nrows: {rows:?}",
                vanilla::ATTRIBUTES
                    .get(usize::try_from(r.attribute).unwrap_or(usize::MAX))
                    .copied()
                    .unwrap_or("<invalid>"),
            );
        }
    }
    assert!(
        scanned >= 1,
        "PRECONDITION: the player produced no UpdateAttributes at all"
    );
    w.assert_healthy();
    p1.assert_healthy();
}

dual! {
    player_nonsyncable_attributes_never_sync / stock_witness_player_nonsyncable_attributes_never_sync => player_nonsyncable_never_sync();
}
