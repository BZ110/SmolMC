//! Spawn eggs end to end: placement on block faces, slabs and replaceable
//! plants, use at a water source, non-liquid and empty targets, same-type
//! offspring, other-type and non-baby mobs, survival vs creative
//! consumption, and eggs on spawners (Awaiting validation).
//!
//! The operator holds two cow eggs in hotbar slot 0 (menu slot 36) unless a
//! row says otherwise. Faces are `Direction` 3D data values: DOWN 0, UP 1,
//! NORTH 2, SOUTH 3, WEST 4, EAST 5.
use super::edge_spawn_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Nbt;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use std::sync::atomic::{AtomicI32, Ordering};

static SEQ: AtomicI32 = AtomicI32::new(1);
fn seq() -> i32 {
    SEQ.fetch_add(1, Ordering::Relaxed)
}

/// Clicks `face` of block `pos` with the main hand, cursor `cursor`
/// (relative to the block), and lets 3 ticks pass. Returns the events.
async fn use_on(
    b: &Backend,
    c: &crate::vanilla_likeness::harness::Client,
    pos: [i32; 3],
    face: i32,
    cursor: [f32; 3],
) -> Vec<crate::vanilla_likeness::harness::Event> {
    let m = c.mark();
    c.send_all(vec![
        out::use_item_on(0, pos, face, cursor, false, seq()),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick(3).await;
    c.events_since(m)
}

/// VANILLA: `world/item/SpawnEggItem.java` `useOn`: a clicked block with an
///   empty collision shape is the spawn position, otherwise
///   `pos.relative(face)`; `spawnMob(..., tryMoveDown = true, movedUp =
///   pos != spawnPos && face == UP)` → `EntityType.create`:
///   `snapTo(x + 0.5, y + getYOffset(...), z + 0.5)` with
///   `getYOffset = 1 + Shapes.collide(Y, box at y + 1, collisions in the
///   spawn block (expanded down 1 when movedUp), movedUp ? -2 : -1)`;
///   then `itemStack.consume(1, user)` (`ItemStack.consume` skips players
///   with infinite materials).
///   Rows (each consumes one egg in survival):
///   - top face of the grass at (0, 63, 3) → spawn block (0, 64, 3),
///     moved up, grass top at 64 → (0.5, 64.0, 3.5);
///   - east face of stone at (2, 64, 2) → (3, 64, 2), empty block → y + 0
///     → (3.5, 64.0, 2.5);
///   - top of a bottom oak slab at (-2, 64, 2) → (-2, 65, 2), moved up,
///     slab top 64.5 → offset 1 - 1.5 → (-1.5, 64.5, 2.5);
///   - short grass at (0, 64, -2) (no collision) → spawned in the clicked
///     block itself → (0.5, 64.0, -1.5).
///   Every block is within `blockInteractionRange` 4.5 + 1 of the eye
///   (`ServerGamePacketListenerImpl.handleUseItemOn`).
/// EXPECT: one cow AddEntity per click at those positions, pitch 0; the
///   held stack goes 4 → 0 over the four clicks.
/// DETECTS: wrong face/offset handling, slab heights ignored, replaceable
///   plants treated as solid, eggs not consumed in survival.
/// LIMITS: the spawn yaw is random (`nextFloat() * 360`) and not asserted.
async fn egg_placement_positions_survival(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    b.set_block([2, 64, 2], "stone", &[]).await;
    b.set_block([-2, 64, 2], "oak_slab", &[("type", "bottom")])
        .await;
    b.set_block([0, 64, -2], "short_grass", &[]).await;
    hold(b, &c, "cow_spawn_egg", 4).await;
    let rows: [([i32; 3], i32, [f32; 3], [f64; 3]); 4] = [
        ([0, 63, 3], 1, [0.5, 1.0, 0.5], [0.5, 64.0, 3.5]),
        ([2, 64, 2], 5, [1.0, 0.5, 0.5], [3.5, 64.0, 2.5]),
        ([-2, 64, 2], 1, [0.5, 0.5, 0.5], [-1.5, 64.5, 2.5]),
        ([0, 64, -2], 1, [0.5, 0.5, 0.5], [0.5, 64.0, -1.5]),
    ];
    let mut wrong = Vec::new();
    for (pos, face, cursor, want) in rows {
        let ev = use_on(b, &c, pos, face, cursor).await;
        let cows: Vec<([f64; 3], i8)> = ev
            .iter()
            .filter_map(|e| match e.pkt {
                Cb::AddEntity {
                    kind, pos, pitch, ..
                } if kind == crate::vanilla_likeness::vanilla::entity_type("cow") => {
                    Some((pos, pitch))
                }
                _ => None,
            })
            .collect();
        if cows != vec![(want, 0)] {
            wrong.push(format!(
                "click {pos:?} face {face}: one cow at {want:?}, pitch 0; got {cows:?}"
            ));
        }
    }
    let held = slot36(b, &c).await;
    assert!(
        wrong.is_empty() && held.1 == 0,
        "egg placement rows:\n{}\nheld after four uses: 0 eggs; got {held:?}",
        wrong.join("\n")
    );
    c.assert_healthy();
}

/// VANILLA: `server/level/ServerPlayerGameMode.java` `useItemOn`: for a
///   player with infinite materials the stack count is restored after
///   `useOn`; `ItemStack.consume` also skips them.
/// EXPECT: in creative the click on the grass top spawns the cow at
///   (0.5, 64.0, 3.5) and the slot still holds 2 eggs.
/// DETECTS: creative players losing eggs, creative use not spawning.
async fn egg_creative_does_not_consume(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    hold(b, &c, "cow_spawn_egg", 2).await;
    let ev = use_on(b, &c, [0, 63, 3], 1, [0.5, 1.0, 0.5]).await;
    let cows: Vec<[f64; 3]> = adds_of(&ev, "cow").into_iter().map(|a| a.2).collect();
    let held = slot36(b, &c).await;
    assert_eq!(
        (cows, held),
        (vec![[0.5, 64.0, 3.5]], ("cow_spawn_egg".to_string(), 2)),
        "creative egg use: cow at (0.5, 64.0, 3.5), 2 eggs left\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `SpawnEggItem.use` (air use): `getPlayerPOVHitResult(level,
///   player, ClipContext.Fluid.SOURCE_ONLY)`; a BLOCK hit whose block is a
///   `LiquidBlock` spawns at that position with `tryMoveDown = false`
///   (`snapTo(x + 0.5, y, z + 0.5)`) and consumes one egg; a non-liquid
///   block or a miss returns PASS. `ServerGamePacketListenerImpl
///   .handleUseItem` applies the packet's yaw/pitch first. Geometry: eye
///   at y 65.62 (standing eye height 1.62), yaw 0 (+z), pitch 45: the ray
///   passes 0.12 above the grass at (0, 63, 1) and meets the water source
///   surface (8/9 high) at (0, 63, 2) at z ≈ 2.23, within the 4.5
///   interaction range.
/// EXPECT: water at (0, 63, 2): one cow at (0.5, 63.0, 2.5), eggs 2 → 1.
///   The same aim at plain grass, and a straight-up aim (pitch -90): no
///   entity, eggs unchanged.
/// DETECTS: eggs spawning on solid blocks through the air-use path, water
///   use ignored, misses spawning.
async fn egg_use_at_water_source(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    hold(b, &c, "cow_spawn_egg", 2).await;
    let m = c.mark();
    for pitch in [45.0f32, -90.0] {
        c.send_all(vec![
            out::use_item(0, seq(), 0.0, pitch),
            out::client_tick_end(),
        ]);
        b.quiet().await;
        b.tick(3).await;
    }
    let ev = c.events_since(m);
    let dry = (adds(&ev).len(), slot36(b, &c).await);
    b.set_block([0, 63, 2], "water", &[]).await;
    b.tick(2).await;
    let m = c.mark();
    c.send_all(vec![
        out::use_item(0, seq(), 0.0, 45.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick(3).await;
    let ev = c.events_since(m);
    let cows: Vec<[f64; 3]> = adds_of(&ev, "cow").into_iter().map(|a| a.2).collect();
    let held = slot36(b, &c).await;
    assert_eq!(
        dry,
        (0, ("cow_spawn_egg".to_string(), 2)),
        "air use at grass / at the sky: PASS, nothing spawned, eggs kept"
    );
    assert_eq!(
        (cows, held),
        (vec![[0.5, 63.0, 2.5]], ("cow_spawn_egg".to_string(), 1)),
        "air use at the water source: cow at (0.5, 63.0, 2.5), one egg used\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `world/entity/Mob.java` `checkAndHandleImportantInteractions`
///   → `SpawnEggItem.spawnOffspringFromSpawnEgg(player, this, getType(),
///   level, position(), stack)`: only when the egg spawns the mob's own
///   type; an `AgeableMob` parent makes `getBreedOffspring`, others
///   `type.create`; then `setBaby(true)` and, only if `isBaby()`,
///   `snapTo(parent position, 0, 0)`, add, `consume(1)`. Otherwise PASS
///   (no spawn, no consumption). `Mob.setBaby` does nothing for a
///   skeleton, so it never gets an offspring.
/// EXPECT: cow egg on a NoAI cow → baby cow (data 16 true) at exactly the
///   parent's position, yaw/pitch 0, eggs 2 → 1; zombie egg on a zombie →
///   baby zombie (16 true) at its position, 2 → 1; skeleton egg on a
///   skeleton and pig egg on a cow → nothing, eggs kept.
/// DETECTS: offspring of the wrong type, adult offspring, offset or random
///   offspring rotation, eggs consumed without a spawn.
async fn egg_on_mobs(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    // The zombie row is last: its AI baby targets the survival player.
    let rows: [(&str, &str, [f64; 3], bool); 4] = [
        ("cow", "cow_spawn_egg", [0.5, 64.0, 2.5], true),
        ("skeleton", "skeleton_spawn_egg", [-1.5, 64.0, 1.5], false),
        ("cow", "pig_spawn_egg", [0.5, 64.0, -1.5], false),
        ("zombie", "zombie_spawn_egg", [2.5, 64.0, 1.5], true),
    ];
    let mut wrong = Vec::new();
    for (kind, egg, pos, baby) in rows {
        let parent = summon(b, &c, kind, pos, "{NoAI:1b}").await;
        hold(b, &c, egg, 2).await;
        let m = c.mark();
        c.send_all(vec![
            out::interact(parent.id, 0, [0.0, 0.5, 0.0], false),
            out::client_tick_end(),
        ]);
        b.quiet().await;
        b.tick(3).await;
        let ev = c.events_since(m);
        let added: Vec<(i32, i32, [f64; 3], i8, i8)> = ev
            .iter()
            .filter_map(|e| match e.pkt {
                Cb::AddEntity {
                    id,
                    kind,
                    pos,
                    yaw,
                    pitch,
                    ..
                } => Some((id, kind, pos, yaw, pitch)),
                _ => None,
            })
            .collect();
        let held = slot36(b, &c).await;
        if baby {
            let want_kind = crate::vanilla_likeness::vanilla::entity_type(kind);
            let ok_add = added.len() == 1
                && added[0].1 == want_kind
                && added[0].2 == pos
                && added[0].3 == 0
                && added[0].4 == 0;
            let flag = added.first().and_then(|a| pairing_value(&ev, a.0, 16));
            if !ok_add || flag != Some(MetaValue::Bool(true)) || held.1 != 1 {
                wrong.push(format!(
                    "{egg} on {kind}: one baby {kind} at {pos:?} yaw/pitch 0, egg 2 → 1; got {added:?}, baby {flag:?}, held {held:?}"
                ));
            }
        } else if !added.is_empty() || held.1 != 2 {
            wrong.push(format!(
                "{egg} on {kind}: no spawn, eggs kept; got {added:?}, held {held:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "egg-on-mob rows:\n{}", wrong.join("\n"));
    c.assert_healthy();
}

/// VANILLA: `SpawnEggItem.useOn` on a block entity implementing `Spawner`
///   (spawner_blocks_work true): an operator gets `setEntityData(egg
///   ENTITY_DATA)` (= `{id: "minecraft:cow"}` for the cow egg), then
///   `level.sendBlockUpdated` (→ `SpawnerBlockEntity.getUpdatePacket`:
///   `ClientboundBlockEntityDataPacket` with `getUpdateTag` = saved data
///   minus `SpawnPotentials`) and `itemStack.shrink(1)` (survival).
/// EXPECT: BlockEntityData for (0, 64, 3) whose `SpawnData.entity.id` is
///   `minecraft:cow`, no cow spawned by the click, eggs 2 → 1.
/// DETECTS: eggs spawning a mob on top of the spawner instead, spawner not
///   updated, egg not consumed.
async fn egg_on_spawner_sets_spawn_data(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    ok(
        b,
        &c,
        "setblock 0 64 3 minecraft:spawner",
        "commands.setblock.success",
    )
    .await;
    hold(b, &c, "cow_spawn_egg", 2).await;
    let m = c.mark();
    c.send_all(vec![
        out::use_item_on(0, [0, 64, 3], 1, [0.5, 1.0, 0.5], false, seq()),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick(1).await;
    let ev = c.events_since(m);
    let ids: Vec<Option<String>> = block_entity_data(&ev, [0, 64, 3])
        .into_iter()
        .map(|(_, n)| {
            n.get("SpawnData")
                .and_then(|d| d.get("entity"))
                .and_then(|e| e.get("id"))
                .and_then(Nbt::as_str)
                .map(String::from)
        })
        .collect();
    let cows = adds_of(&ev, "cow").len();
    let held = slot36(b, &c).await;
    assert!(
        ids.last() == Some(&Some("minecraft:cow".to_string())) && cows == 0 && held.1 == 1,
        "egg on spawner: BlockEntityData SpawnData.entity.id minecraft:cow, no cow spawned by the click, 1 egg left; got ids {ids:?}, cows {cows}, held {held:?}\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

dual! {
    egg_on_block_faces_slab_and_plant_spawns_at_vanilla_offsets => egg_placement_positions_survival();
    egg_in_creative_spawns_without_consuming => egg_creative_does_not_consume();
    egg_air_use_spawns_only_at_a_water_source => egg_use_at_water_source();
    egg_on_same_type_mob_spawns_baby_others_pass => egg_on_mobs();
    egg_on_spawner_sets_its_spawn_data_and_is_consumed => egg_on_spawner_sets_spawn_data();
}
