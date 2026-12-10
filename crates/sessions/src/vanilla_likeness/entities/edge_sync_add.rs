//! `ClientboundAddEntityPacket` fields per entity type: the `data` field
//! (falling block state, hanging-entity facing, projectile owner), rotation
//! and head-yaw quantisation, and velocity quantisation (`edge_sync`).
//! Status: awaiting independent validation.
use super::edge_sync_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Event, Spec};
use crate::vanilla_likeness::vanilla;

/// (kind, pos, vel, pitch, yaw, head_yaw, data) of the AddEntity for `id`.
type Add = (i32, [f64; 3], [f64; 3], i8, i8, i8, i32);
fn add_of(ev: &[Event], id: i32) -> Add {
    ev.iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity {
                id: i,
                kind,
                pos,
                vel,
                pitch,
                yaw,
                head_yaw,
                data,
                ..
            } if i == id => Some((kind, pos, vel, pitch, yaw, head_yaw, data)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no AddEntity for #{id}:\n{}", quiet(ev)))
}

/// VANILLA: `world/entity/item/FallingBlockEntity.java` `getAddEntityPacket`
///   writes `Block.getId(getBlockState())` as `data`; `readAdditionalSaveData`
///   reads `BlockState` with `BlockState.CODEC` (`world/level/block/state/
///   BlockState.java`: either a bare block id, or `StateHolder.codec`'s
///   dispatch on `id` with a lenient optional `properties` map; the legacy
///   `Name`/`Properties` keys do not parse) and defaults
///   to `DEFAULT_BLOCK_STATE = Blocks.SAND.defaultBlockState()`. The position
///   is `ServerEntity.getPositionBase` = `trackingPosition()` = the summon
///   position (`SummonCommand.createEntity` → `snapTo`).
/// EXPECT: row oak_log[axis=x] → data = state id of oak_log[axis=x]; row
///   without BlockState → data = default sand state; row red_sand (bare-id form) → red_sand default; each at
///   its exact summon position with zero velocity.
/// DETECTS: data 0, the block's default state instead of the requested
///   property state, a block-registry id instead of a state id, missing type.
async fn falling_block_data(b: &Backend) {
    let op = op_join(b, OP).await;
    let rows: [(&str, [f64; 3], i32); 3] = [
        (
            "{BlockState:{id:\"minecraft:oak_log\",properties:{axis:\"x\"}},NoGravity:1b}",
            [3.5, 66.0, 0.5],
            vanilla::state("oak_log", &[("axis", "x")]),
        ),
        (
            "{NoGravity:1b}",
            [5.5, 66.0, 0.5],
            vanilla::default_state("sand"),
        ),
        (
            "{BlockState:\"minecraft:red_sand\",NoGravity:1b}",
            [7.5, 66.0, 0.5],
            vanilla::default_state("red_sand"),
        ),
    ];
    for (nbt, pos, want) in rows {
        let mark = op.mark();
        let id = summon(b, &op, &op, "falling_block", pos, nbt).await;
        let ev = op.events_since(mark);
        let (kind, p, vel, _, _, _, data) = add_of(&ev, id);
        assert_eq!(
            (kind, p, vel, data),
            (vanilla::entity_type("falling_block"), pos, [0.0; 3], want),
            "falling_block {nbt}: vanilla data = Block.getId(state) = {want} ({})\n{}",
            vanilla::describe_state(want),
            quiet(&ev)
        );
    }
    op.assert_healthy();
}

/// VANILLA: `world/entity/decoration/ItemFrame.java` `getAddEntityPacket`:
///   `new ClientboundAddEntityPacket(this, getDirection().get3DDataValue(),
///   getPos())` — the block position as doubles, `entity.getXRot/getYRot`,
///   `getYHeadRot()` = 0 (`Entity` default) and `getDeltaMovement()` (zero).
///   `readAdditionalSaveData` reads `Facing` with `Direction.LEGACY_ID_CODEC`
///   (3D id); `setDirection`: horizontal → xRot 0, yRot = 2D id * 90; vertical
///   → xRot = -90 * axisStep, yRot 0. `BlockAttachedEntity.setPos` stores
///   `BlockPos.containing(x, y, z)`.
/// EXPECT: per Facing f in 0..=5 (down, up, north, south, west, east) at
///   block (3+2f, 65, 4): data f; pos (3+2f, 65, 4); (pitch, yaw) packed:
///   down (64, 0), up (-64, 0), north (0, -128), south (0, 0), west (0, 64),
///   east (0, -64); head yaw 0; velocity zero. Glow item frame row: same rule.
/// DETECTS: 2D instead of 3D data, entity position instead of block position,
///   rotation not derived from the facing, head yaw copied from yaw.
async fn item_frame_facing_data(b: &Backend) {
    let op = op_join(b, OP).await;
    let rot = [(64i8, 0i8), (-64, 0), (0, -128), (0, 0), (0, 64), (0, -64)];
    for f in 0..6i32 {
        let block = [3 + 2 * f, 65, 4];
        let pos = [block[0] as f64 + 0.5, 65.5, 4.5];
        let kind = if f == 5 {
            "glow_item_frame"
        } else {
            "item_frame"
        };
        let mark = op.mark();
        let id = summon(b, &op, &op, kind, pos, &format!("{{Facing:{f}b}}")).await;
        let ev = op.events_since(mark);
        let got = add_of(&ev, id);
        let want: Add = (
            vanilla::entity_type(kind),
            block.map(f64::from),
            [0.0; 3],
            rot[f as usize].0,
            rot[f as usize].1,
            0,
            f,
        );
        assert_eq!(got, want, "{kind} Facing {f}:\n{}", quiet(&ev));
    }
    op.assert_healthy();
}

/// VANILLA: `world/entity/decoration/painting/Painting.java`:
///   `getAddEntityPacket` = (direction 3D id, block position, yRot);
///   `readAdditionalSaveData` reads `facing` (`LEGACY_ID_CODEC_2D`) and
///   `variant` (`VariantUtils.readVariant`). `HangingEntity.setDirection`:
///   yRot = 2D id * 90, xRot stays 0. Synched data: `HangingEntity
///   .DATA_DIRECTION` (index 8, DIRECTION, default SOUTH) and
///   `DATA_PAINTING_VARIANT_ID` (index 9, default `VariantUtils.getAny` =
///   `MappedRegistry.getAny` = the first registered entry = synchronised
///   index 0). Its serializer is `PaintingVariant.STREAM_CODEC` =
///   `ByteBufCodecs.holder(PAINTING_VARIANT, DIRECT_STREAM_CODEC)`, which
///   writes a registered holder as `id + 1` (0 introduces a direct value),
///   unlike `holderRegistry` (raw id) used by the mob variants. `ServerEntity.sendPairingData` sends only
///   `getNonDefaultValues()`.
/// EXPECT: painting facing north (2D id 2) with the variant at synchronised
///   index 1 → AddEntity data 2, yaw -128, pitch 0, head 0, block position;
///   pairing metadata exactly [(8, Direction 2), (9, holder varint 2)]. Painting
///   facing south with the index-0 variant → data 3, yaw 0 and NO pairing
///   SetEntityData (both values are the defaults).
/// DETECTS: variant sent in AddEntity data, default variant/direction sent
///   anyway, 2D direction in data, wrong holder ids.
async fn painting_facing_and_variant(b: &Backend) {
    let op = op_join(b, OP).await;
    let v1 = registry_entry(&op, "painting_variant", 1);
    let v0 = registry_entry(&op, "painting_variant", 0);
    let mark = op.mark();
    let north = summon(
        b,
        &op,
        &op,
        "painting",
        [4.5, 66.5, 6.5],
        &format!("{{facing:2b,variant:\"minecraft:{v1}\"}}"),
    )
    .await;
    let ev = op.events_since(mark);
    assert_eq!(
        add_of(&ev, north),
        (
            vanilla::entity_type("painting"),
            [4.0, 66.0, 6.0],
            [0.0; 3],
            0,
            -128,
            0,
            2
        ),
        "north painting AddEntity:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        pairing_data(&ev, north),
        Some(vec![
            (8, MetaValue::Direction(2)),
            (9, MetaValue::Holder(2))
        ]),
        "north painting ({v1}) pairing metadata:\n{}",
        quiet(&ev)
    );
    let mark = op.mark();
    let south = summon(
        b,
        &op,
        &op,
        "painting",
        [8.5, 66.5, 6.5],
        &format!("{{facing:0b,variant:\"minecraft:{v0}\"}}"),
    )
    .await;
    let ev = op.events_since(mark);
    assert_eq!(
        add_of(&ev, south),
        (
            vanilla::entity_type("painting"),
            [8.0, 66.0, 6.0],
            [0.0; 3],
            0,
            0,
            0,
            3
        ),
        "south painting AddEntity:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        pairing_data(&ev, south),
        None,
        "south painting with the default variant {v0}: no non-default values:\n{}",
        quiet(&ev)
    );
    op.assert_healthy();
}

/// VANILLA: `world/entity/projectile/Projectile.java` `getAddEntityPacket`:
///   `data = owner == null ? 0 : owner.getId()`; `readAdditionalSaveData`
///   reads `Owner` through `EntityReference.read` (`UUIDUtil.CODEC` int
///   array); `getOwner()` resolves the UUID in the level.
/// EXPECT: arrow and snowball summoned with `Owner` = the operator's UUID →
///   data = the operator's entity id; the same types without `Owner` → 0.
/// DETECTS: owner ignored on summon, UUID-less owner encoding, non-zero data
///   for ownerless projectiles.
async fn projectile_owner_data(b: &Backend) {
    let op = op_join(b, OP).await;
    let me = op.entity();
    let owner = uuid_snbt(op.uuid());
    let rows = [
        ("arrow", format!("{{NoGravity:1b,Owner:{owner}}}"), me),
        ("arrow", "{NoGravity:1b}".to_string(), 0),
        ("snowball", format!("{{NoGravity:1b,Owner:{owner}}}"), me),
        ("snowball", "{NoGravity:1b}".to_string(), 0),
    ];
    for (i, (kind, nbt, want)) in rows.iter().enumerate() {
        let mark = op.mark();
        let id = summon(b, &op, &op, kind, [3.5, 66.0, 2.5 + 2.0 * i as f64], nbt).await;
        let ev = op.events_since(mark);
        assert_eq!(
            add_of(&ev, id).6,
            *want,
            "{kind} {nbt}: AddEntity data must be the owner's id ({me}) or 0:\n{}",
            quiet(&ev)
        );
    }
    op.assert_healthy();
}

/// VANILLA: `world/entity/Entity.java` `load`: a `Motion` component with
///   `|v| > 10.0` is replaced by 0, the rest kept. `ClientboundAddEntityPacket`
///   writes `serverEntity.getLastSentMovement()` (the motion at tracking
///   start) with `Vec3.LP_STREAM_CODEC` = `network/LpVec3.java`.
/// EXPECT: every snowball's AddEntity velocity equals `lp_roundtrip` of its
///   post-load motion: scale 1, 3 and partial scales 5 and 10 (continuation
///   VarInt), exactly 10.0 kept vs 10.000001 zeroed (load clamp boundary),
///   3.0e-5 → zero vector vs 3.1e-5 → non-zero (ABS_MIN boundary).
/// WHY: the harness decodes LpVec3 as `LpVec3.read`; the expectation is the
///   bit-faithful write→read port, so equality is exact.
/// DETECTS: full-precision or 1/8000 velocity encoding, missing continuation
///   scale, load clamp at the wrong bound, tiny motion not zeroed.
async fn velocity_quantisation(b: &Backend) {
    let op = op_join(b, OP).await;
    let rows: [([f64; 3], [f64; 3]); 8] = [
        ([0.1, 0.2, -0.3], [0.1, 0.2, -0.3]),
        ([2.5, -0.75, 1.0], [2.5, -0.75, 1.0]),
        ([5.0, 0.0, -4.2], [5.0, 0.0, -4.2]),
        ([10.0, 0.0, -1.0], [10.0, 0.0, -1.0]),
        ([10.000001, 0.5, 0.0], [0.0, 0.5, 0.0]),
        ([3.0e-5, 0.0, 0.0], [3.0e-5, 0.0, 0.0]),
        ([3.1e-5, 0.0, 0.0], [3.1e-5, 0.0, 0.0]),
        ([-0.0625, 1.5, 0.03125], [-0.0625, 1.5, 0.03125]),
    ];
    for (i, (motion, loaded)) in rows.iter().enumerate() {
        let nbt = format!(
            "{{NoGravity:1b,Motion:[{}d,{}d,{}d]}}",
            motion[0], motion[1], motion[2]
        );
        let mark = op.mark();
        let id = summon(
            b,
            &op,
            &op,
            "snowball",
            [3.5, 66.0, -8.5 + 2.0 * i as f64],
            &nbt,
        )
        .await;
        let ev = op.events_since(mark);
        let want = lp_roundtrip(*loaded);
        assert_eq!(
            add_of(&ev, id).2,
            want,
            "Motion {motion:?} (loaded {loaded:?}): vanilla LpVec3 round trip {want:?}:\n{}",
            quiet(&ev)
        );
    }
    op.assert_healthy();
}

/// VANILLA: `Entity.load` sets yRot/xRot from `Rotation`, then
///   `setYHeadRot(getYRot())` (before `setRot(y % 360, x % 360)`; `setXRot`
///   clamps to [-90, 90]); `SummonCommand` `snapTo` keeps the rotation.
///   `ServerEntity` packs `Mth.packDegrees` (floor of angle*256/360, byte
///   narrowing) for yaw, pitch and `getYHeadRot()`; `Entity.getYHeadRot` is
///   0 for non-living entities.
/// EXPECT (pitch, yaw, head): pig [-10, -30] → (-22, -8, -8); pig [190,
///   45.5] → (32, -121, -121); pig [370, 100] → (64, 7, 7) (head packs 370
///   → 263 → byte 7, same as yaw 10); snowball [90, 0] → (0, 64, 0).
/// DETECTS: truncation instead of floor, missing head yaw, head yaw on
///   non-living entities, unclamped pitch.
async fn rotation_and_head_yaw(b: &Backend) {
    let op = op_join(b, OP).await;
    let rows: [(&str, &str, (i8, i8, i8)); 4] = [
        ("pig", "[-10f,-30f]", (-22, -8, -8)),
        ("pig", "[190f,45.5f]", (32, -121, -121)),
        ("pig", "[370f,100f]", (64, 7, 7)),
        ("snowball", "[90f,0f]", (0, 64, 0)),
    ];
    for (i, (kind, rotation, want)) in rows.iter().enumerate() {
        let nbt = format!("{{NoAI:1b,NoGravity:1b,Rotation:{rotation}}}");
        let mark = op.mark();
        let id = summon(b, &op, &op, kind, [5.5, 64.0, -6.5 + 3.0 * i as f64], &nbt).await;
        let ev = op.events_since(mark);
        let (_, _, _, pitch, yaw, head, _) = add_of(&ev, id);
        assert_eq!(
            (pitch, yaw, head),
            *want,
            "{kind} Rotation {rotation}: (pitch, yaw, head yaw):\n{}",
            quiet(&ev)
        );
        assert_eq!(
            pack_degrees(-10.0),
            -8,
            "self-check of the packDegrees port"
        );
    }
    op.assert_healthy();
}

sync_cases! {
    falling_block_add_entity_data_is_block_state_id: falling_block_data();
    item_frame_add_entity_data_is_3d_facing_with_block_position: item_frame_facing_data();
    painting_add_entity_facing_and_variant_metadata_skip_defaults: painting_facing_and_variant();
    projectile_add_entity_data_is_owner_id_or_zero: projectile_owner_data();
    add_entity_velocity_uses_lp_vec3_quantisation_and_load_clamp: velocity_quantisation();
    add_entity_rotation_and_head_yaw_use_floor_packing: rotation_and_head_yaw();
}
