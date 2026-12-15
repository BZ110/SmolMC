//! Stock 26.3 witnesses for persistence extras (`edge_persist2_*`, G8: M65/M93/M99):
//! - `PersistenceRequired` & `requiresCustomPersistence()` across server restart + >128 despawn check
//! - Non-mob entities (`item_frame`, `glow_item_frame`, `painting`, `armor_stand`, `oak_boat`,
//!   `oak_chest_boat`, `minecart`, `chest_minecart`, `furnace_minecart`, `block_display`,
//!   `text_display`, `item_display`, `interaction`, `cushion`, `area_effect_cloud`)
//! - Leash persistence (`BlockPos` fence knot `.noSave()` recreate & entity `UUID` restore on tick 1)
//!
//! DEDUP BOUNDARY:
//! - Basic cow/sheep/wolf/passengers/effects/fire restart witnesses remain in `edge_persist_stock.rs`.
//! - Pre-restart only >128 despawn tests remain in `edge_spawn_despawn.rs`.

use super::edge_persist2_support::*;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::vanilla;

/// VANILLA:
/// - `world/entity/Mob.java:419` (`addAdditionalSaveData`): saves `PersistenceRequired` bool.
/// - `world/entity/Mob.java:749-781` (`checkDespawn`): `isPersistent = isPersistenceRequired() || requiresCustomPersistence()`,
///   where `requiresCustomPersistence()` is `this.isPassenger() || this.isLeashed()`; instant despawn
///   fires when `!isPersistent && distSqr > 128 * 128 && removeWhenFarAway(distSqr)` (non-Peaceful).
/// - `world/entity/monster/hoglin/Hoglin.java:88` allows leashing; fence knot `BlockPos` saves in
///   `hoglin.leash` (`world/entity/Leashable.java:74-86,403-436`).
/// EXPECT: across `Rig::restart` + post-restart move 132 blocks away (`> 128`, `< simulation_distance*16`) +
///   return: non-persistent `z_ctrl` disappears, while `z_persist` (`PersistenceRequired:1b`), `z_pass`
///   (passenger in `oak_boat`), and leashed `hoglin` ALL survive with their original UUIDs.
/// DETECTS: dropping `PersistenceRequired`, passenger persistence, or leash custom-persistence on save/load.
#[tokio::test(start_paused = true)]
#[ignore = "requires stock vanilla 26.3"]
async fn persist_mob_persistence_required_and_leash_custom_persistence_across_restart() {
    let mut r = Rig::stock().await;
    r.stock_ref().difficulty("normal").await;
    let c = r.join("PersistP").await;

    r.stock_ref()
        .setblock([6, 64, 4], "minecraft:oak_fence")
        .await;
    // Summon persistent, control (non-persistent), boat-passenger zombie, and leashed hoglin.
    r.stock_ref()
        .summon(
            "minecraft:zombie",
            [2.5, 64.0, 2.5],
            Some("{NoAI:1b,PersistenceRequired:1b,CustomName:'\"ZPersist\"'}"),
        )
        .await;
    r.stock_ref()
        .summon(
            "minecraft:zombie",
            [4.5, 64.0, 2.5],
            Some("{NoAI:1b,CustomName:'\"ZControl\"'}"),
        )
        .await;
    r.stock_ref()
        .summon(
            "minecraft:oak_boat",
            [6.5, 64.0, 2.5],
            Some("{Passengers:[{id:\"minecraft:zombie\",NoAI:1b,CustomName:'\"ZPass\"'}]}"),
        )
        .await;
    r.stock_ref()
        .summon(
            "minecraft:hoglin",
            [6.5, 64.0, 5.5],
            Some("{NoAI:1b,IsImmuneToZombification:1b,leash:[I;6,64,4]}"),
        )
        .await;

    let z_ty = vanilla::entity_type("zombie");
    let hog_ty = vanilla::entity_type("hoglin");
    r.b().tick(2).await;
    wait(r.b(), &c, 200, "all 4 pre-restart entities tracked", |st| {
        st.entities.values().filter(|e| e.kind == z_ty).count() == 3
            && st.entities.values().filter(|e| e.kind == hog_ty).count() == 1
    })
    .await;

    let mut persist_uuid = None;
    let mut ctrl_uuid = None;
    let mut pass_uuid = None;
    for added in added_of_kind(&c.events_since(0), z_ty) {
        let label = meta_opt_text(&c, &added.uuid, 2)
            .flatten()
            .map(|t| t.plain())
            .unwrap_or_default();
        if label.contains("ZPersist") {
            persist_uuid = Some(added.uuid);
        } else if label.contains("ZControl") {
            ctrl_uuid = Some(added.uuid);
        } else if label.contains("ZPass") {
            pass_uuid = Some(added.uuid);
        }
    }
    let persist_uuid = persist_uuid.expect("ZPersist UUID");
    let ctrl_uuid = ctrl_uuid.expect("ZControl UUID");
    let pass_uuid = pass_uuid.expect("ZPass UUID");
    let hog_uuid = added_of_kind(&c.events_since(0), hog_ty)[0].uuid;

    // Restart on same work dir.
    let mut clients = r.restart(vec![c], &["PersistP"]).await.clients;
    let c = clients.remove(0);
    r.b().tick(2).await;
    wait(
        r.b(),
        &c,
        200,
        "reloaded entities tracked before distance check",
        |st| {
            tracked(st, &persist_uuid).is_some()
                && tracked(st, &ctrl_uuid).is_some()
                && tracked(st, &pass_uuid).is_some()
                && tracked(st, &hog_uuid).is_some()
        },
    )
    .await;

    // Move player 132 blocks away (> 128 despawn radius, < 160 simulation radius) and tick 4 ticks.
    r.stock_ref().tp("PersistP", [136.5, 64.0, 2.5], None).await;
    r.b().tick(4).await;
    r.b().quiet().await;

    // Teleport back and wait boundedly for surviving entities to re-pair, then verify ZControl despawned.
    let m_ret = c.events_since(0).len();
    r.stock_ref().tp("PersistP", [0.5, 64.0, 0.5], None).await;
    r.b().tick(2).await;
    wait(
        r.b(),
        &c,
        200,
        "surviving entities re-paired after return",
        |st| {
            tracked(st, &persist_uuid).is_some()
                && tracked(st, &pass_uuid).is_some()
                && tracked(st, &hog_uuid).is_some()
        },
    )
    .await;
    let ctrl_missing = tracked(&c.st(), &ctrl_uuid).is_none();
    assert!(
        ctrl_missing,
        "control zombie without PersistenceRequired must despawn > 128 blocks post-restart:\n{}",
        fmt_events(&c.events_since(m_ret))
    );
    c.assert_healthy();
}

/// VANILLA:
/// - `ItemFrame` / `GlowItemFrame` (`ItemFrame.java:350-381`, `GlowItemFrame.java`):
///   `Facing` 3D byte (`NORTH=2`), `Item`, `ItemRotation`, `Invisible` (idx 0 bit `0x20`),
///   `Fixed` (non-synched: suppresses interact rotation `389-390`). `HangingEntity` idx 8 = dir,
///   `ItemFrame` idx 9 = `ITEM_STACK`, idx 10 = `ItemRotation`.
/// - `Painting` (`Painting.java:145-158,216-218`): lowercase 2D `facing:2b` (`NORTH`),
///   idx 9 = `PAINTING_VARIANT` (`MetaValue::Holder(reg_id + 1)`).
/// - `ArmorStand` (`ArmorStand.java:74-84,160-185`): idx 0 `0x20` (`Invisible`),
///   idx 15 (`0x01 Small | 0x04 ShowArms | 0x08 NoBasePlate = 0x0D`), idx 16..21 (`Rotations`),
///   26.3 `equipment` key -> `Cb::Equipment` (`HEAD=5`, `MAINHAND=0`).
/// EXPECT: all 5 entities reload with matching UUIDs, `AddEntity.data`, metadata, equipment,
///   and behavioral `Fixed:1b` lock (right-clicking `item_frame` keeps rot 5; `glow_item_frame` rotates 3->4).
/// DETECTS: 2D vs 3D facing mixup, legacy vs 26.3 equipment keys, variant ID shift, or lost `Fixed`.
#[tokio::test(start_paused = true)]
#[ignore = "requires stock vanilla 26.3"]
async fn persist_decorations_item_frame_glow_frame_painting_and_armor_stand() {
    let mut r = Rig::stock().await;
    let c = r.join("PersistD").await;
    r.stock_ref().op("PersistD").await;

    // Backing wall at z=4 from x=1..12, y=64..68 for NORTH-facing hanging entities at z=3.
    r.stock_ref()
        .fill([1, 64, 4], [12, 68, 4], "minecraft:stone")
        .await;
    r.stock_ref()
        .summon(
            "minecraft:item_frame",
            [2.0, 65.0, 3.0],
            Some("{Facing:2b,Item:{id:\"minecraft:diamond\",count:1},ItemRotation:5b,Invisible:1b,Fixed:1b}"),
        )
        .await;
    r.stock_ref()
        .summon(
            "minecraft:glow_item_frame",
            [3.0, 65.0, 3.0],
            Some("{Facing:2b,Item:{id:\"minecraft:emerald\",count:1},ItemRotation:3b}"),
        )
        .await;
    r.stock_ref()
        .summon(
            "minecraft:painting",
            [5.0, 65.0, 3.0],
            Some("{facing:2b,variant:\"minecraft:kebab\"}"),
        )
        .await;
    r.stock_ref()
        .summon(
            "minecraft:painting",
            [8.0, 65.0, 3.0],
            Some("{facing:2b,variant:\"minecraft:pool\"}"),
        )
        .await;
    r.stock_ref()
        .summon(
            "minecraft:armor_stand",
            [1.5, 64.0, 2.0],
            Some("{NoGravity:1b,Small:1b,ShowArms:1b,NoBasePlate:1b,Invisible:1b,Pose:{Head:[15.0f,30.0f,45.0f],LeftArm:[-45.0f,10.0f,20.0f]},equipment:{head:{id:\"minecraft:diamond_helmet\",count:1},mainhand:{id:\"minecraft:iron_sword\",count:1}}}"),
        )
        .await;

    let if_ty = vanilla::entity_type("item_frame");
    let gf_ty = vanilla::entity_type("glow_item_frame");
    let pt_ty = vanilla::entity_type("painting");
    let as_ty = vanilla::entity_type("armor_stand");
    wait(r.b(), &c, 200, "all 5 decor entities paired", |st| {
        st.entities.values().filter(|e| e.kind == if_ty).count() == 1
            && st.entities.values().filter(|e| e.kind == gf_ty).count() == 1
            && st.entities.values().filter(|e| e.kind == pt_ty).count() == 2
            && st.entities.values().filter(|e| e.kind == as_ty).count() == 1
    })
    .await;

    let ev0 = c.events_since(0);
    let if_u = added_of_kind(&ev0, if_ty)[0].uuid;
    let gf_u = added_of_kind(&ev0, gf_ty)[0].uuid;
    let pt_added = added_of_kind(&ev0, pt_ty);
    let p1_u = pt_added[0].uuid;
    let p2_u = pt_added[1].uuid;
    let v1_pre = meta_holder(&c, &p1_u, 9).expect("painting 1 variant");
    let v2_pre = meta_holder(&c, &p2_u, 9).expect("painting 2 variant");
    assert_ne!(
        v1_pre, v2_pre,
        "kebab vs pool painting variants must differ"
    );
    let as_u = added_of_kind(&ev0, as_ty)[0].uuid;

    // Restart on same work dir.
    let mut clients = r.restart(vec![c], &["PersistD"]).await.clients;
    let c = clients.remove(0);
    wait(r.b(), &c, 200, "all 5 decor entities reloaded", |st| {
        tracked(st, &if_u).is_some()
            && tracked(st, &gf_u).is_some()
            && tracked(st, &p1_u).is_some()
            && tracked(st, &p2_u).is_some()
            && tracked(st, &as_u).is_some()
    })
    .await;

    let ev1 = c.events_since(0);
    // ItemFrame assertions
    assert_eq!(added_data(&ev1, &if_u), Some(2));
    assert_eq!(meta_byte(&c, &if_u, 0).unwrap_or(0) & 0x20, 0x20);
    assert_eq!(meta_dir(&c, &if_u, 8), Some(2));
    assert_eq!(
        meta_stack(&c, &if_u, 9).map(|s| (s.name(), s.count)),
        Some(("diamond", 1))
    );
    assert_eq!(meta_int(&c, &if_u, 10), Some(5));

    // GlowItemFrame assertions
    assert_eq!(added_data(&ev1, &gf_u), Some(2));
    assert_eq!(
        meta_stack(&c, &gf_u, 9).map(|s| (s.name(), s.count)),
        Some(("emerald", 1))
    );
    assert_eq!(meta_int(&c, &gf_u, 10), Some(3));

    // Painting assertions
    assert_eq!(added_data(&ev1, &p1_u), Some(2));
    assert_eq!(meta_dir(&c, &p1_u, 8), Some(2));
    assert_eq!(meta_holder(&c, &p1_u, 9), Some(v1_pre));
    assert_eq!(added_data(&ev1, &p2_u), Some(2));
    assert_eq!(meta_dir(&c, &p2_u, 8), Some(2));
    assert_eq!(meta_holder(&c, &p2_u, 9), Some(v2_pre));

    // ArmorStand assertions
    assert_eq!(meta_byte(&c, &as_u, 0).unwrap_or(0) & 0x20, 0x20);
    assert_eq!(meta_byte(&c, &as_u, 15), Some(0x01 | 0x04 | 0x08));
    assert_eq!(meta_rot(&c, &as_u, 16), Some([15.0, 30.0, 45.0]));
    assert_eq!(meta_rot(&c, &as_u, 18), Some([-45.0, 10.0, 20.0]));
    let as_id = tracked_id(&c, &as_u).unwrap();
    let eq = equipment_for(&ev1, as_id);
    assert!(
        eq.iter()
            .any(|(slot, s)| *slot == 5 && s.name() == "diamond_helmet"),
        "ArmorStand HEAD slot (ordinal 5) must hold diamond_helmet: {eq:?}"
    );
    assert!(
        eq.iter()
            .any(|(slot, s)| *slot == 0 && s.name() == "iron_sword"),
        "ArmorStand MAINHAND slot (ordinal 0) must hold iron_sword: {eq:?}"
    );

    // Behavioral `Fixed:1b` proof post-restart: interact fixed frame (rot stays 5) vs glow frame (3 -> 4).
    r.stock_ref().tp("PersistD", [2.5, 64.0, 1.5], None).await;
    r.stock_ref().clear("PersistD").await;
    let if_id = tracked_id(&c, &if_u).unwrap();
    let gf_id = tracked_id(&c, &gf_u).unwrap();
    c.send(out::interact(if_id, 0, [0.0, 0.0, 0.0], false));
    c.send(out::interact(gf_id, 0, [0.0, 0.0, 0.0], false));
    await_ev(r.b(), &c, 0, 10, "glow_item_frame rotates to 4", |_| {
        meta_int(&c, &gf_u, 10) == Some(4)
    })
    .await;
    assert_eq!(
        meta_int(&c, &if_u, 10),
        Some(5),
        "Fixed:1b item_frame must ignore right-click rotation post-restart"
    );
    c.assert_healthy();
}

/// VANILLA:
/// - `AbstractBoat` (`Pos`/`Rotation`/`CustomName`), `AbstractChestBoat` (`ContainerEntity`: `"Items"` 27 slots,
///   sneak-interact opens 3-row `ChestMenu`, `AbstractChestBoat.java:89-93`).
/// - `AbstractMinecart` (`DisplayState` idx 11, `DisplayOffset` idx 12), `MinecartChest` (`"Items"`,
///   right-click opens `ChestMenu`, `MinecartChest.java:68-83`), `MinecartFurnace` (`"Fuel"` short,
///   `tick:55-63` decrements `fuel` each tick & syncs `DATA_ID_FUEL` idx 13).
/// EXPECT: `oak_boat` keeps CustomName; `oak_chest_boat` and `chest_minecart` open inventories with exact
///   item counts; `minecart` keeps `DisplayState` + `DisplayOffset=12`; `furnace_minecart` summoned with
///   `Fuel:8s`, ticked 2 pre-restart (`fuel=6`), reloads with `fuel=6` -> true for 5 ticks then flips false on tick 6.
/// DETECTS: vehicle inventory loss, display state/offset loss, or `MinecartFurnace` fuel reset/loss.
#[tokio::test(start_paused = true)]
#[ignore = "requires stock vanilla 26.3"]
async fn persist_vehicles_boats_and_minecarts() {
    let mut r = Rig::stock().await;
    let c = r.join("PersistV").await;

    r.stock_ref()
        .summon(
            "minecraft:oak_boat",
            [2.5, 64.0, 2.5],
            Some("{CustomName:\"Skiff\"}"),
        )
        .await;
    r.stock_ref()
        .summon(
            "minecraft:oak_chest_boat",
            [2.5, 64.0, 4.5],
            Some("{Items:[{Slot:0b,id:\"minecraft:gold_ingot\",count:7},{Slot:13b,id:\"minecraft:apple\",count:3}]}"),
        )
        .await;
    r.stock_ref()
        .summon(
            "minecraft:minecart",
            [4.5, 64.0, 2.5],
            Some("{DisplayState:\"minecraft:gold_block\",DisplayOffset:12}"),
        )
        .await;
    r.stock_ref()
        .summon(
            "minecraft:chest_minecart",
            [4.5, 64.0, 4.5],
            Some("{Items:[{Slot:2b,id:\"minecraft:iron_ingot\",count:5}]}"),
        )
        .await;
    r.stock_ref()
        .summon(
            "minecraft:furnace_minecart",
            [6.5, 64.0, 2.5],
            Some("{Fuel:8s,PushX:0.0d,PushZ:0.0d}"),
        )
        .await;

    let ob_ty = vanilla::entity_type("oak_boat");
    let cb_ty = vanilla::entity_type("oak_chest_boat");
    let mc_ty = vanilla::entity_type("minecart");
    let cmc_ty = vanilla::entity_type("chest_minecart");
    let fmc_ty = vanilla::entity_type("furnace_minecart");

    r.b().tick(2).await; // furnace_minecart fuel 8 -> 6, idx 13 = true
    wait(r.b(), &c, 200, "all 5 vehicles paired", |st| {
        st.entities.values().filter(|e| e.kind == ob_ty).count() == 1
            && st.entities.values().filter(|e| e.kind == cb_ty).count() == 1
            && st.entities.values().filter(|e| e.kind == mc_ty).count() == 1
            && st.entities.values().filter(|e| e.kind == cmc_ty).count() == 1
            && st.entities.values().filter(|e| e.kind == fmc_ty).count() == 1
    })
    .await;

    let ev0 = c.events_since(0);
    let ob_u = added_of_kind(&ev0, ob_ty)[0].uuid;
    let cb_u = added_of_kind(&ev0, cb_ty)[0].uuid;
    let mc_u = added_of_kind(&ev0, mc_ty)[0].uuid;
    let cmc_u = added_of_kind(&ev0, cmc_ty)[0].uuid;
    let fmc_u = added_of_kind(&ev0, fmc_ty)[0].uuid;

    let pre_disp = meta_opt_block_state(&c, &mc_u, 11).expect("minecart DisplayState");
    assert_ne!(pre_disp, 0, "custom DisplayState must be non-empty");
    assert_eq!(
        meta_bool(&c, &fmc_u, 13),
        Some(true),
        "pre-restart fuel > 0"
    );

    let mut clients = r.restart(vec![c], &["PersistV"]).await.clients;
    let c = clients.remove(0);
    wait(r.b(), &c, 200, "all 5 vehicles reloaded", |st| {
        tracked(st, &ob_u).is_some()
            && tracked(st, &cb_u).is_some()
            && tracked(st, &mc_u).is_some()
            && tracked(st, &cmc_u).is_some()
            && tracked(st, &fmc_u).is_some()
    })
    .await;

    assert_eq!(
        meta_opt_text(&c, &ob_u, 2).flatten().map(|t| t.plain()),
        Some("Skiff".to_string())
    );
    assert_eq!(meta_opt_block_state(&c, &mc_u, 11), Some(pre_disp));
    assert_eq!(meta_int(&c, &mc_u, 12), Some(12));

    // `ServerLevel.java:387` calls `ServerChunkCache.tick()` -> `chunkMap.tick()` (`ServerChunkCache.java:335`)
    // even while frozen, so `wait()`'s real-time yield flushes dirty entity data (`sendChanges()`)
    // without advancing `fuel` ticks: tick 1 -> fuel=5 (`true`), tick 5 -> fuel=1 (`true`),
    // tick 6 -> fuel=0 (`false`).
    r.b().tick(1).await;
    wait(
        r.b(),
        &c,
        40,
        "fuel=5 flushes idx 13=true via frozen chunkMap.tick",
        |st| bool_meta(st, &fmc_u, 13) == Some(true),
    )
    .await;
    r.b().tick(4).await;
    wait(r.b(), &c, 40, "fuel=1 still lit", |st| {
        bool_meta(st, &fmc_u, 13) == Some(true)
    })
    .await;
    r.b().tick(1).await;
    wait(r.b(), &c, 40, "fuel=0 extinguishes idx 13", |st| {
        bool_meta(st, &fmc_u, 13) == Some(false)
    })
    .await;

    // Check chest_boat contents via sneak-interact.
    r.stock_ref().tp("PersistV", [3.0, 64.0, 4.5], None).await;
    let cb_id = tracked_id(&c, &cb_u).unwrap();
    let cmc_id = tracked_id(&c, &cmc_u).unwrap();
    let m1 = c.events_since(0).len();
    c.send(out::interact(cb_id, 0, [0.0, 0.5, 0.0], true));
    let ev_cb = await_ev(r.b(), &c, m1, 10, "chest_boat ContainerContent", |ev| {
        ev.iter()
            .any(|e| matches!(&e.pkt, Cb::ContainerContent { window, .. } if *window > 0))
    })
    .await;
    let cb_items = ev_cb
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::ContainerContent { window, items, .. } if *window > 0 => {
                Some((window, items.clone()))
            }
            _ => None,
        })
        .unwrap();
    assert_eq!(
        (cb_items.1[0].name(), cb_items.1[0].count),
        ("gold_ingot", 7)
    );
    assert_eq!((cb_items.1[13].name(), cb_items.1[13].count), ("apple", 3));
    c.send(out::container_close(*cb_items.0));
    r.b().tick(1).await;

    // Check chest_minecart contents via interact.
    let m2 = c.events_since(0).len();
    c.send(out::interact(cmc_id, 0, [0.0, 0.5, 0.0], false));
    let ev_cmc = await_ev(r.b(), &c, m2, 10, "chest_minecart ContainerContent", |ev| {
        ev.iter()
            .any(|e| matches!(&e.pkt, Cb::ContainerContent { window, .. } if *window > 0))
    })
    .await;
    let cmc_items = ev_cmc
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::ContainerContent { window, items, .. } if *window > 0 => Some(items.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!((cmc_items[2].name(), cmc_items[2].count), ("iron_ingot", 5));
    c.assert_healthy();
}

/// VANILLA:
/// - `Display` (`Display.java:48-62,191-247`): `interpolation_duration` (9), `teleport_duration` (10),
///   `transformation` `translation` (11 `VECTOR3`), `scale` (12 `VECTOR3`), `left_rotation` (13),
///   `right_rotation` (14 `QUATERNION`), `billboard` (15), `brightness` (16), `view_range` (17),
///   `shadow_radius` (18), `shadow_strength` (19), `width` (20), `height` (21), `glow_color_override` (22);
///   `BlockDisplay` (23 `BLOCK_STATE`); `ItemDisplay` (23 `ITEM_STACK`, 24 `BYTE`); `TextDisplay` (23..27).
/// - `Interaction` (`Interaction.java:25-70`): `width` (8), `height` (9), `response` (10).
/// - `Cushion` (`Cushion.java:47,208-281`): `DATA_COLOR` (8 `DYE_COLOR` 14 = red), survives on grass past 100 ticks.
/// - `AreaEffectCloud` (`AreaEffectCloud.java:36-38,215-237,353-388`): infinite cloud (`Duration:-1`),
///   finite ticking cloud (`Age` + `Duration:40` + `WaitTime:10` + `RadiusPerTick:-0.05f`).
/// EXPECT: all 7 entities preserve UUIDs + wire metadata across restart, red cushion survives > 105 ticks,
///   and finite cloud reloads with shrunk `Radius == 2.70` and discards after remaining 35 ticks.
/// DETECTS: declaration-order metadata drift on Display, missing transform/DyeColor persistence, or AEC timer reset.
#[tokio::test(start_paused = true)]
#[ignore = "requires stock vanilla 26.3"]
async fn persist_displays_interaction_cushion_and_area_effect_cloud() {
    let mut r = Rig::stock().await;
    let c = r.join("PersistM").await;

    r.stock_ref()
        .summon(
            "minecraft:block_display",
            [2.5, 65.0, 2.5],
            Some("{block_state:\"minecraft:diamond_block\",billboard:\"center\",brightness:{block:12,sky:10},view_range:2.5f,shadow_radius:0.75f,shadow_strength:0.5f,width:1.5f,height:2.0f,glow_color_override:16711680,interpolation_duration:10,teleport_duration:5,transformation:{translation:[1.0f,2.0f,0.5f],scale:[2.0f,0.5f,1.5f],left_rotation:[0.0f,0.0f,0.0f,1.0f],right_rotation:[0.0f,0.5f,0.0f,0.8660254f]}}"),
        )
        .await;
    r.stock_ref()
        .summon(
            "minecraft:text_display",
            [4.5, 65.0, 2.5],
            Some("{text:'\"PersistText\"',line_width:120,background:1140850688,text_opacity:-56b,shadow:1b,see_through:1b,alignment:\"right\"}"),
        )
        .await;
    r.stock_ref()
        .summon(
            "minecraft:item_display",
            [6.5, 65.0, 2.5],
            Some("{item:{id:\"minecraft:nether_star\",count:1},item_display:\"fixed\"}"),
        )
        .await;
    r.stock_ref()
        .summon(
            "minecraft:interaction",
            [8.5, 64.0, 2.5],
            Some("{width:2.5f,height:3.25f,response:1b}"),
        )
        .await;
    r.stock_ref()
        .summon(
            "minecraft:cushion",
            [10.5, 64.0, 2.5],
            Some("{color:\"red\",CustomName:'\"Comfy\"'}"),
        )
        .await;
    r.stock_ref()
        .summon(
            "minecraft:area_effect_cloud",
            [12.5, 64.0, 2.5],
            Some("{Duration:-1,Radius:4.5f,custom_particle:{type:\"minecraft:flame\"}}"),
        )
        .await;
    r.stock_ref()
        .summon(
            "minecraft:area_effect_cloud",
            [14.5, 64.0, 2.5],
            Some("{Duration:40,WaitTime:10,Radius:3.0f,RadiusPerTick:-0.05f,potion_contents:{custom_color:65280}}"),
        )
        .await;

    let bd_ty = vanilla::entity_type("block_display");
    let td_ty = vanilla::entity_type("text_display");
    let id_ty = vanilla::entity_type("item_display");
    let in_ty = vanilla::entity_type("interaction");
    let cu_ty = vanilla::entity_type("cushion");
    let aec_ty = vanilla::entity_type("area_effect_cloud");

    // Step 15 ticks so finite AEC reaches tickCount=15: waitTime=10 means ticks 10..=15
    // (6 ticks) call setRadius(radius - 0.05) -> 3.0 - 6*0.05 = 2.70 (AreaEffectCloud.java:220-237).
    r.b().tick(15).await;
    wait(r.b(), &c, 200, "all 7 misc/display entities paired", |st| {
        st.entities.values().filter(|e| e.kind == bd_ty).count() == 1
            && st.entities.values().filter(|e| e.kind == td_ty).count() == 1
            && st.entities.values().filter(|e| e.kind == id_ty).count() == 1
            && st.entities.values().filter(|e| e.kind == in_ty).count() == 1
            && st.entities.values().filter(|e| e.kind == cu_ty).count() == 1
            && st.entities.values().filter(|e| e.kind == aec_ty).count() == 2
    })
    .await;

    let ev0 = c.events_since(0);
    let bd_u = added_of_kind(&ev0, bd_ty)[0].uuid;
    let td_u = added_of_kind(&ev0, td_ty)[0].uuid;
    let id_u = added_of_kind(&ev0, id_ty)[0].uuid;
    let in_u = added_of_kind(&ev0, in_ty)[0].uuid;
    let cu_u = added_of_kind(&ev0, cu_ty)[0].uuid;
    let aecs = added_of_kind(&ev0, aec_ty);
    let (inf_aec_u, fin_aec_u) = if (aecs[0].pos[0] - 12.5).abs() < 0.5 {
        (aecs[0].uuid, aecs[1].uuid)
    } else {
        (aecs[1].uuid, aecs[0].uuid)
    };
    let bd_state_pre = meta_block_state(&c, &bd_u, 23).expect("block_display block_state");
    let flame_kind = meta_particle_kind(&c, &inf_aec_u, 10).expect("infinite AEC particle");
    // `ServerLevel.java:387` + `ServerChunkCache.java:335` run `chunkMap.tick()` (`sendChanges()`)
    // even while frozen, so `wait()` above flushed tick 15's shrunk `Radius == 2.70`.
    assert!(
        (meta_float(&c, &fin_aec_u, 8).unwrap() - 2.70).abs() < 0.02,
        "pre-restart finite AEC radius after 15 ticks must be ~2.70 (got {:?})",
        meta_float(&c, &fin_aec_u, 8)
    );

    let mut clients = r.restart(vec![c], &["PersistM"]).await.clients;
    let c = clients.remove(0);
    wait(
        r.b(),
        &c,
        200,
        "all 7 misc/display entities reloaded",
        |st| {
            tracked(st, &bd_u).is_some()
                && tracked(st, &td_u).is_some()
                && tracked(st, &id_u).is_some()
                && tracked(st, &in_u).is_some()
                && tracked(st, &cu_u).is_some()
                && tracked(st, &inf_aec_u).is_some()
                && tracked(st, &fin_aec_u).is_some()
        },
    )
    .await;

    // BlockDisplay checks (including VECTOR3 & QUATERNION transforms)
    assert_eq!(meta_int(&c, &bd_u, 9), Some(10));
    assert_eq!(meta_int(&c, &bd_u, 10), Some(5));
    assert_eq!(meta_vec3f(&c, &bd_u, 11), Some([1.0, 2.0, 0.5]));
    assert_eq!(meta_vec3f(&c, &bd_u, 12), Some([2.0, 0.5, 1.5]));
    let rq = meta_quat(&c, &bd_u, 14).expect("block_display right_rotation quat");
    assert!(
        rq[0].abs() < 1e-4
            && (rq[1] - 0.5).abs() < 1e-4
            && rq[2].abs() < 1e-4
            && (rq[3] - 0.8660254).abs() < 1e-4,
        "expected [0.0, 0.5, 0.0, 0.8660254] quaternion, got {rq:?}"
    );
    assert_eq!(meta_byte(&c, &bd_u, 15), Some(3));
    assert_eq!(meta_int(&c, &bd_u, 16), Some(10_485_952));
    assert_eq!(meta_float(&c, &bd_u, 17), Some(2.5));
    assert_eq!(meta_float(&c, &bd_u, 18), Some(0.75));
    assert_eq!(meta_float(&c, &bd_u, 19), Some(0.5));
    assert_eq!(meta_float(&c, &bd_u, 20), Some(1.5));
    assert_eq!(meta_float(&c, &bd_u, 21), Some(2.0));
    assert_eq!(meta_int(&c, &bd_u, 22), Some(16_711_680));
    assert_eq!(meta_block_state(&c, &bd_u, 23), Some(bd_state_pre));

    // TextDisplay checks
    assert!(
        meta_text(&c, &td_u, 23)
            .map(|t| t.plain().contains("PersistText"))
            .unwrap_or(false)
    );
    assert_eq!(meta_int(&c, &td_u, 24), Some(120));
    assert_eq!(meta_int(&c, &td_u, 25), Some(1_140_850_688));
    assert_eq!(meta_byte(&c, &td_u, 26), Some(-56)); // 200u8 as i8
    assert_eq!(meta_byte(&c, &td_u, 27), Some(19)); // 1|2|16

    // ItemDisplay checks
    assert_eq!(
        meta_stack(&c, &id_u, 23).map(|s| (s.name(), s.count)),
        Some(("nether_star", 1))
    );
    assert_eq!(meta_byte(&c, &id_u, 24), Some(8));

    // Interaction checks
    assert_eq!(meta_float(&c, &in_u, 8), Some(2.5));
    assert_eq!(meta_float(&c, &in_u, 9), Some(3.25));
    assert_eq!(meta_bool(&c, &in_u, 10), Some(true));

    // Cushion check (DYE_COLOR = 14 RED)
    assert_eq!(meta_int(&c, &cu_u, 8), Some(14));

    // Infinite + Finite AreaEffectCloud checks
    assert_eq!(meta_float(&c, &inf_aec_u, 8), Some(4.5));
    assert_eq!(meta_particle_kind(&c, &inf_aec_u, 10), Some(flame_kind));
    assert!(
        (meta_float(&c, &fin_aec_u, 8).unwrap() - 2.70).abs() < 0.02,
        "post-restart finite AEC radius must resume from ~2.70 (got {:?})",
        meta_float(&c, &fin_aec_u, 8)
    );

    // Step 40 ticks -> finite cloud discards (`tickCount 15+35 = 50 >= WaitTime 10 + Duration 40`),
    // while infinite cloud + red cushion still remain tracked past 105 cushion ticks later.
    r.b().tick(40).await;
    r.b().quiet().await;
    assert!(
        tracked(&c.st(), &fin_aec_u).is_none(),
        "finite AEC must discard on elapsed Duration - WaitTime across restart"
    );
    assert!(tracked(&c.st(), &inf_aec_u).is_some());
    r.b().tick(65).await;
    r.b().quiet().await;
    assert!(
        tracked(&c.st(), &cu_u).is_some(),
        "red cushion on grass must survive > 105 ticks post-restart"
    );
    c.assert_healthy();
}

/// VANILLA (`world/entity/Leashable.java:74-116,153-168,403-436`, `world/entity/EntityTypes.java:252`):
/// - `LeashFenceKnotEntity` is `.noSave()` -> on rejoin while FROZEN (`tickLeash` not yet run),
///   no `leash_knot` exists yet; on the 1st stepped tick, `restoreLeashFromSave` recreates the knot
///   at `[bx, by, bz]` (`BlockPos` branch) and restores both `pigA -> knot`, `boat -> knot`,
///   and entity-UUID `pigB -> pigC` (`SetEntityLink` `0x66`), and a late joiner receives all 3 links
///   inside its initial pairing bundle (`ServerEntity.sendPairingData:381-386`).
/// EXPECT: pre-step reload shows 0 `leash_knot`s; after 2 stepped ticks `leash_knot` spawns at
///   `[3.0, 64.0, 6.0]`, all 3 `SetEntityLink` packets emit, and `late` sees all 3 links on join.
/// DETECTS: `.noSave()` knot failure to recreate, entity-to-entity UUID leash loss across restart,
///   or missing pairing links for late observers.
#[tokio::test(start_paused = true)]
#[ignore = "requires stock vanilla 26.3"]
async fn persist_leash_knot_and_entity_to_entity_across_restart() {
    let mut r = Rig::stock().await;
    let c = r.join("PersistL").await;
    r.stock_ref().op("PersistL").await;
    r.stock_ref()
        .setblock([3, 64, 6], "minecraft:oak_fence")
        .await;

    r.stock_ref()
        .summon(
            "minecraft:pig",
            [3.5, 64.0, 4.5],
            Some("{NoAI:1b,CustomName:'\"PigA\"'}"),
        )
        .await;
    r.stock_ref()
        .summon(
            "minecraft:pig",
            [2.5, 64.0, 2.5],
            Some("{NoAI:1b,CustomName:'\"PigB\"'}"),
        )
        .await;
    r.stock_ref()
        .summon(
            "minecraft:pig",
            [4.5, 64.0, 2.5],
            Some("{NoAI:1b,CustomName:'\"PigC\"'}"),
        )
        .await;
    r.stock_ref()
        .summon(
            "minecraft:oak_boat",
            [1.5, 64.0, 4.5],
            Some("{NoGravity:1b}"),
        )
        .await;

    let pig_ty = vanilla::entity_type("pig");
    let boat_ty = vanilla::entity_type("oak_boat");
    let knot_ty = vanilla::entity_type("leash_knot");
    wait(r.b(), &c, 200, "pigs + boat tracked", |st| {
        st.entities.values().filter(|e| e.kind == pig_ty).count() == 3
            && st.entities.values().filter(|e| e.kind == boat_ty).count() == 1
    })
    .await;

    let ev0 = c.events_since(0);
    let mut piga = None;
    let mut pigb = None;
    let mut pigc = None;
    for a in added_of_kind(&ev0, pig_ty) {
        let name = meta_opt_text(&c, &a.uuid, 2)
            .flatten()
            .map(|t| t.plain())
            .unwrap_or_default();
        if name.contains("PigA") {
            piga = Some(a);
        } else if name.contains("PigB") {
            pigb = Some(a);
        } else if name.contains("PigC") {
            pigc = Some(a);
        }
    }
    let piga = piga.unwrap();
    let pigb = pigb.unwrap();
    let pigc = pigc.unwrap();
    let boat = added_of_kind(&ev0, boat_ty)[0].clone();

    // Tie PigA + boat -> fence knot at [3,64,6]; tie PigB -> PigC via sneak-interact.
    r.stock_ref().tp("PersistL", [3.0, 64.0, 3.5], None).await;
    r.stock_ref().give("PersistL", "lead", 3).await;
    r.b().tick(1).await;
    let m_tie = c.events_since(0).len();
    c.send(out::interact(piga.id, 0, [0.0, 0.5, 0.0], false));
    c.send(out::interact(boat.id, 0, [0.0, 0.2, 0.0], false));
    c.send(out::use_item_on(
        0,
        [3, 64, 6],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    await_ev(
        r.b(),
        &c,
        m_tie,
        10,
        "pigA + boat tied to fence knot",
        |ev| {
            let knots = added_of_kind(ev, knot_ty);
            knots.len() == 1 && {
                let k = knots[0].id;
                let l = set_entity_link_events(ev);
                l.contains(&(piga.id, k)) && l.contains(&(boat.id, k))
            }
        },
    )
    .await;

    let m_e2e = c.events_since(0).len();
    c.send(out::interact(pigb.id, 0, [0.0, 0.5, 0.0], false));
    c.send(out::interact(pigc.id, 0, [0.0, 0.5, 0.0], true));
    await_ev(r.b(), &c, m_e2e, 10, "pigB sneak-leashed to pigC", |ev| {
        set_entity_link_events(ev).contains(&(pigb.id, pigc.id))
    })
    .await;

    // Restart on same work dir (new runtime IDs; still frozen on rejoin!).
    let mut clients = r.restart(vec![c], &["PersistL"]).await.clients;
    let c = clients.remove(0);
    wait(r.b(), &c, 200, "pigs + boat reloaded", |st| {
        tracked(st, &piga.uuid).is_some()
            && tracked(st, &pigb.uuid).is_some()
            && tracked(st, &pigc.uuid).is_some()
            && tracked(st, &boat.uuid).is_some()
    })
    .await;

    // While frozen, .noSave() LeashFenceKnotEntity must NOT be present yet.
    assert_eq!(
        c.st()
            .entities
            .values()
            .filter(|e| e.kind == knot_ty)
            .count(),
        0,
        "LEASH_KNOT is .noSave() and must not reload before tickLeash runs"
    );

    let piga_new = tracked_id(&c, &piga.uuid).unwrap();
    let pigb_new = tracked_id(&c, &pigb.uuid).unwrap();
    let pigc_new = tracked_id(&c, &pigc.uuid).unwrap();
    let boat_new = tracked_id(&c, &boat.uuid).unwrap();

    // Step 2 ticks -> restoreLeashFromSave creates fresh knot + emits all 3 SetEntityLinks!
    let m_res = c.events_since(0).len();
    let ev_res = await_ev(
        r.b(),
        &c,
        m_res,
        5,
        "post-restart leash links restored",
        |ev| {
            let knots = added_of_kind(ev, knot_ty);
            if knots.len() != 1 {
                return false;
            }
            let k = knots[0].id;
            let l = set_entity_link_events(ev);
            l.contains(&(piga_new, k))
                && l.contains(&(boat_new, k))
                && l.contains(&(pigb_new, pigc_new))
        },
    )
    .await;
    let knot_new = added_of_kind(&ev_res, knot_ty)[0].clone();
    assert_eq!(knot_new.pos, [3.0, 64.0, 6.0]);

    // Late joiner must receive all 3 links in its pairing packets.
    let late = r.join("PersistL2").await;
    wait(
        r.b(),
        &late,
        200,
        "late joiner receives all 3 SetEntityLink packets",
        |st| {
            let l = set_entity_link_events(&st.events);
            l.contains(&(piga_new, knot_new.id))
                && l.contains(&(boat_new, knot_new.id))
                && l.contains(&(pigb_new, pigc_new))
        },
    )
    .await;
    c.assert_healthy();
    late.assert_healthy();
}
