//! A non-player entity across a same-world server restart: UUID, exact
//! position, rotation and saved NBT visible on the wire. Stock witness for
//! `edge_dims_level::cow_persists_with_uuid_across_restart`. Status:
//! awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/level/chunk/storage/EntityStorage.java`: entities are saved
//!   per chunk (`stop` → `saveAllChunks`) through `Entity.saveWithoutId`
//!   (`UUID`, `Pos`, `Rotation`, `CustomName`, `CustomNameVisible`,
//!   `NoAI` via `Mob`), and loaded with `EntityType.loadEntitiesRecursive`
//!   → `Entity.load`.
//! - `server/commands/SummonCommand.java`: with an NBT argument the entity
//!   is created from that tag and `finalizeSpawn` is not called, so the
//!   given `Rotation` and `UUID` stand.
//! - `world/entity/Mob.java` `NoAI`: no AI step and no travel, so the cow
//!   stays exactly where it was summoned on the flat floor.
//! - `server/level/ServerEntity.java` pairing: `ClientboundAddEntityPacket`
//!   (uuid, type, position, `Mth.packDegrees(yRot)`), then
//!   `SetEntityData` with the non-default values: `Entity.DATA_CUSTOM_NAME`
//!   (index 2, optional component) and `DATA_CUSTOM_NAME_VISIBLE` (3).
use super::edge_env_support::{feedback, run};
use super::edge_wres_rst_support::*;
use crate::vanilla_likeness::harness::packets::MetaValue;
use crate::vanilla_likeness::harness::{Client, ClientState, fmt_events};
use crate::vanilla_likeness::vanilla;

const P: &str = "WresEnt";
/// `UUIDUtil` int-array form `[I;11,22,33,44]` → bytes, big-endian ints.
const UUID: [u8; 16] = [0, 0, 0, 11, 0, 0, 0, 22, 0, 0, 0, 33, 0, 0, 0, 44];

/// (position, packed yaw, custom name plain text, name visible) of the cow
/// with [`UUID`] as tracked by `c`, if it is tracked.
fn seen(st: &ClientState) -> Vec<([f64; 3], Option<String>, Option<bool>)> {
    let cow = vanilla::entity_type("cow");
    st.entities
        .values()
        .filter(|e| e.kind == cow && e.uuid == UUID)
        .map(|e| {
            let name = match e.meta.get(&2) {
                Some(MetaValue::OptText(Some(t))) => Some(t.plain()),
                _ => None,
            };
            let visible = match e.meta.get(&3) {
                Some(MetaValue::Bool(v)) => Some(*v),
                _ => None,
            };
            (e.pos, name, visible)
        })
        .collect()
}

/// Packed yaw of the cow's `AddEntity` in `c`'s events.
fn add_yaw(c: &Client) -> Vec<i8> {
    c.events_since(0)
        .iter()
        .filter_map(|e| match e.pkt {
            crate::vanilla_likeness::harness::packets::Cb::AddEntity { uuid, yaw, .. }
                if uuid == UUID =>
            {
                Some(yaw)
            }
            _ => None,
        })
        .collect()
}

/// VANILLA: module docs.
/// EXPECT: the cow summoned with `{NoAI:1b, UUID:[I;11,22,33,44],
///   CustomName:"Bessie", CustomNameVisible:1b, Rotation:[90f,0f]}` at
///   (3.5, 64, 2.5) is added for the rejoining player after a restart
///   exactly once, with that UUID, at exactly (3.5, 64.0, 2.5), packed yaw
///   64 (`Mth.packDegrees(90)` = floor(90 * 256 / 360)), custom name
///   "Bessie" and name visible true.
/// DETECTS: entities lost, regenerated with new UUIDs, moved, or loaded
///   without their saved NBT.
async fn cow(r: &mut Rr) {
    let c = r.join(P).await;
    {
        let b = r.b();
        op(b, &c).await;
        let ev = run(
            b,
            &c,
            "summon minecraft:cow 3.5 64 2.5 {NoAI:1b,UUID:[I;11,22,33,44],CustomName:\"Bessie\",CustomNameVisible:1b,Rotation:[90f,0f]}",
        )
        .await;
        assert_eq!(
            feedback(&ev).first().map(|t| t.key.as_str()),
            Some("commands.summon.success"),
            "PRECONDITION: summon"
        );
        wait(b, &c, 40, "summoned cow tracked", |st| !seen(st).is_empty()).await;
    }
    let c = r.restart(vec![c], &[P]).await.remove(0);
    let b = r.b();
    wait(b, &c, 200, "cow with its UUID after the restart", |st| {
        seen(st).iter().any(|s| s.1.is_some())
    })
    .await;
    let got = seen(&c.st());
    assert_eq!(
        got,
        vec![([3.5, 64.0, 2.5], Some("Bessie".to_owned()), Some(true))],
        "cow after the restart (position, CustomName, CustomNameVisible):\n{}",
        fmt_events(&c.events_since(0))
    );
    assert_eq!(
        add_yaw(&c),
        vec![64],
        "AddEntity packed yaw after the restart"
    );
    c.assert_healthy();
}

dual_rst! {
    /// Witnesses `edge_dims_level::cow_persists_with_uuid_across_restart`.
    named_cow_persists_with_uuid_position_and_nbt_across_restart => cow;
}
