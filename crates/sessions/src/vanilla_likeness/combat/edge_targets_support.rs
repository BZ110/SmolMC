//! Shared setup for the `edge_targets_*` slice: attacks on non-player and
//! special targets, and mounted combat (Awaiting independent validation).
//!
//! Every scenario is one `async fn(&Backend, ...)`; `dual_cases!`
//! (`edge_melee_support.rs`) generates a SmolMC test and a stock witness with
//! the same body. Expected values come only from `unz/net/minecraft` and
//! `unz/data/minecraft` and are written in the scenario bodies.
//!
//! Setup: targets that SmolMC cannot spawn are created with vanilla
//! `/summon <type> <pos> <nbt>` (`server/commands/SummonCommand.java`
//! `createEntity`: `EntityType.loadEntityRecursive` then `snapTo(pos)`, no
//! `finalizeSpawn`). Stock runs it on the console; SmolMC needs the operator
//! gate (`harness::Server::grant_operator`) and fails there with MISSING
//! FUNCTIONALITY until it has one. Positions are always written with a
//! decimal point (`Vec3Argument` centres integer x/z).
use super::edge_melee_support::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// Where D (`PvpDefender`) waits when a scenario needs only A: behind A,
/// out of reach of every sweep and projectile in this slice.
pub(super) const PARKED: [f64; 3] = [-4.5, 64.0, 0.5];

/// A at `A_POS` facing +x with `items`, D parked behind A, both at full
/// health and fully charged (`edge_melee_support::arena`).
pub(super) async fn solo(b: &Backend, items: &[(usize, &str, i32)]) -> Arena {
    arena(
        b,
        p(A_POS, YAW_POS_X, items),
        p(PARKED, YAW_POS_X, &[]),
        None,
    )
    .await
}

fn num(v: f64) -> String {
    // `{:?}` always prints a decimal point for f64 (2.0 -> "2.0").
    format!("{v:?}")
}

/// `/summon minecraft:<kind> x y z <nbt>` (operator `op`), then one tick.
/// Returns the entity id from the AddEntity `obs` received and every event
/// since the command was sent.
pub(super) async fn summon(
    b: &Backend,
    op_client: &Client,
    kind: &str,
    pos: [f64; 3],
    nbt: &str,
) -> (i32, Vec<Event>) {
    let m = op_client.mark();
    let cmd = format!(
        "summon minecraft:{kind} {} {} {} {nbt}",
        num(pos[0]),
        num(pos[1]),
        num(pos[2])
    );
    op(
        b,
        op_client,
        &cmd,
        "Summoned new",
        "commands.summon.success[",
    )
    .await;
    b.tick_bulk(1).await;
    let ev = op_client.events_since(m);
    let want = vanilla::entity_type(kind);
    let id = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind: k, .. } if k == want => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| panic!("PRECONDITION: summoned {kind} was added:\n{}", quiet(&ev)));
    (id, ev)
}

/// Sets `c`'s game mode: console `gamemode` on stock, `fixture_game_mode`
/// on SmolMC (0 survival, 1 creative, 2 adventure).
pub(super) async fn mode(b: &Backend, c: &Client, name: &str, mode: &str) {
    match b {
        Backend::Stock(s) => s.gamemode(mode, name).await,
        Backend::SmolMc(s) => {
            let id = match mode {
                "survival" => 0,
                "creative" => 1,
                "adventure" => 2,
                other => panic!("unsupported mode {other}"),
            };
            s.fixture_game_mode(c, id).await;
        }
    }
    b.tick_bulk(2).await;
}

/// Sends one attack (plus ClientTickEnd), lets 3 ticks pass and returns the
/// events since the attack was sent.
pub(super) async fn hit(b: &Backend, a: &Client, target: i32) -> Vec<Event> {
    let m = a.mark();
    a.send_all(atk(target));
    b.quiet().await;
    b.tick_bulk(3).await;
    a.events_since(m)
}

/// Whether a RemoveEntities in `ev` lists `id`.
pub(super) fn removed(ev: &[Event], id: i32) -> bool {
    ev.iter()
        .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&id)))
}

/// Items carried by ItemEntities added in `ev`, in spawn order:
/// `ItemEntity.DATA_ITEM` (index 8: Entity 0-7, then ItemEntity) from the
/// SetEntityData that `ServerEntity.sendPairingData` bundles with AddEntity.
pub(super) fn dropped(ev: &[Event]) -> Vec<String> {
    let item = vanilla::entity_type("item");
    let ids: Vec<i32> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == item => Some(id),
            _ => None,
        })
        .collect();
    ids.iter()
        .map(|want| {
            ev.iter()
                .find_map(|e| match &e.pkt {
                    Cb::EntityData { id, values } if id == want => {
                        values.iter().find_map(|(k, v)| match (k, v) {
                            (8, MetaValue::Stack(s)) => Some(format!("{} x{}", s.name(), s.count)),
                            _ => None,
                        })
                    }
                    _ => None,
                })
                .unwrap_or_else(|| "<item entity without DATA_ITEM>".into())
        })
        .collect()
}

/// Values of entity data `index` for entity `id` in `ev`, in arrival order.
pub(super) fn data_values(ev: &[Event], id: i32, index: u8) -> Vec<MetaValue> {
    ev.iter()
        .flat_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == id => values
                .iter()
                .filter(|(k, _)| *k == index)
                .map(|(_, v)| v.clone())
                .collect(),
            _ => Vec::new(),
        })
        .collect()
}
pub(super) fn data_floats(ev: &[Event], id: i32, index: u8) -> Vec<f32> {
    data_values(ev, id, index)
        .into_iter()
        .map(|v| match v {
            MetaValue::Float(f) => f,
            other => panic!("entity data {index} of {id} is not a float: {other:?}"),
        })
        .collect()
}
pub(super) fn data_ints(ev: &[Event], id: i32, index: u8) -> Vec<i32> {
    data_values(ev, id, index)
        .into_iter()
        .map(|v| match v {
            MetaValue::Int(f) => f,
            other => panic!("entity data {index} of {id} is not an int: {other:?}"),
        })
        .collect()
}

/// `VehicleEntity` synched data: Entity defines 0-7, then DATA_ID_HURT (8,
/// int), DATA_ID_HURTDIR (9, int, default 1), DATA_ID_DAMAGE (10, float).
pub(super) const V_HURT: u8 = 8;
pub(super) const V_HURTDIR: u8 = 9;
pub(super) const V_DAMAGE: u8 = 10;

/// Particles named `name` in `ev`: (count, block state).
pub(super) fn particles(ev: &[Event], name: &str) -> Vec<(i32, Option<i32>)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Particles {
                particle, count, ..
            } if particle.name() == name => Some((*count, particle.block_state)),
            _ => None,
        })
        .collect()
}

/// Count of a named `ClientboundSoundPacket` in `ev`.
pub(super) fn sound_count(ev: &[Event], name: &str) -> usize {
    sound_names(ev).iter().filter(|n| *n == name).count()
}

/// `ClientboundAnimatePacket.CRITICAL_HIT` (= 1 in 26.3; WAKE_UP 0,
/// MAGIC_CRITICAL_HIT 2), sent by `ServerPlayer.crit(target)` as
/// `ClientboundAnimatePacket(target, 1)`.
pub(super) const CRIT_ANIM: u8 = 1;

/// `ClientboundAnimatePacket`s with `action` for `id`.
pub(super) fn animations(ev: &[Event], id: i32, action: u8) -> usize {
    ev.iter()
        .filter(|e| matches!(e.pkt, Cb::Animate { id: i, action: a } if i == id && a == action))
        .count()
}

/// `ClientboundSetPassengersPacket` (vehicle, passengers) in `ev`
/// (`network/protocol/game/ClientboundSetPassengersPacket.java`: varint
/// vehicle, varint-prefixed varint array).
pub(super) fn passengers(ev: &[Event]) -> Vec<(i32, Vec<i32>)> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::SET_PASSENGERS)
        .map(|e| {
            let mut r = crate::vanilla_likeness::harness::codec::Rd::new(&e.raw);
            let vehicle = r.varint().expect("SetPassengers vehicle");
            let n = r.varint().expect("SetPassengers count");
            let list = (0..n)
                .map(|_| r.varint().expect("SetPassengers passenger"))
                .collect();
            (vehicle, list)
        })
        .collect()
}

/// `Entity.calculateViewVector(xRot, yRot)` (float arithmetic, `Mth` table
/// sine), i.e. `getLookAngle()` of an entity with that rotation.
pub(super) fn look_angle(x_rot: f32, y_rot: f32) -> [f64; 3] {
    let real_x = x_rot * 0.017453292f32;
    let real_y = -y_rot * 0.017453292f32;
    let y_cos = super::formulas::mth_cos(f64::from(real_y));
    let y_sin = super::formulas::mth_sin(f64::from(real_y));
    let x_cos = super::formulas::mth_cos(f64::from(real_x));
    let x_sin = super::formulas::mth_sin(f64::from(real_x));
    [
        f64::from(y_sin * x_cos),
        f64::from(-x_sin),
        f64::from(y_cos * x_cos),
    ]
}

/// The four ints of a UUID as `UUIDUtil.uuidToIntArray` writes them
/// (most significant first), formatted like the int-array SNBT
/// `[I; a, b, c, d]`.
pub(super) fn uuid_int_array(uuid: [u8; 16]) -> String {
    let ints: Vec<String> = uuid
        .chunks(4)
        .map(|c| i32::from_be_bytes([c[0], c[1], c[2], c[3]]).to_string())
        .collect();
    format!("[I; {}]", ints.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Anchors for the arithmetic above.
    #[test]
    fn edge_targets_support_anchor_values() {
        // yaw -90 (facing +x), pitch 0: x = sin(90 deg) from the table, z ~ cos.
        let v = look_angle(0.0, -90.0);
        assert!(
            (v[0] - 1.0).abs() < 1e-6 && v[1] == 0.0 && v[2].abs() < 1e-6,
            "{v:?}"
        );
        let mut u = [0u8; 16];
        u[3] = 1;
        u[15] = 0xff;
        assert_eq!(uuid_int_array(u), "[I; 1, 0, 0, 255]");
    }
}
