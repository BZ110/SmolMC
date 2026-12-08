//! Riptide spin attack and the 80-tick float kick (World audit, residual
//! slice). Status: awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/network/ServerGamePacketListenerImpl.java`
//!   `handlePlayerPositionChange` 1346-1348: every accepted position packet
//!   recomputes `clientIsFloating = ... && !isFallFlying &&
//!   !isAutoSpinAttack && noBlocksAround(player)`; `tickPlayer` 336-345:
//!   while floating `++aboveGroundTickCount > getMaximumFlyingTicks` (80 at
//!   gravity 0.08) kicks with `multiplayer.disconnect.flying`, and a tick
//!   that is not floating resets `aboveGroundTickCount = 0`.
//! - `world/item/TridentItem.java` `use` 127-140 (riptide needs
//!   `isInWaterOrRain`), `releaseUsing` 61-110 (held >= 10 ticks,
//!   `THROW_THRESHOLD_TIME`; riptide in water or rain →
//!   `Player.startAutoSpinAttack(20, 8.0F, stack)` 513-521: living-entity
//!   flag 4 set, `isAutoSpinAttack` true for 20 ticks, settled by
//!   `edge_waudit_trk_pose::riptide_spin_attack_pose_and_flag_last_20_ticks`).
//! - `Entity.isInRain` → `Level.isRainingAt` (needs `isRaining`: rain level
//!   > 0.2, ramped by 0.01 per level tick after `/weather rain`; open sky;
//!   plains precipitation RAIN).
//! - PATH of the float state: `edge_move_float` module docs (move 1 lifts,
//!   move 2 at the same position starts floating; with no further packet
//!   the kick lands on the 81st player tick after the last move).
use super::edge_move_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Event, Spec};

const MOVER: &str = "Spinner";
const FLYING: &str = "multiplayer.disconnect.flying";
/// `ServerboundPlayerActionPacket.Action.RELEASE_USE_ITEM`.
const RELEASE_USE_ITEM: i32 = 6;

/// True when `ev` holds an entity-data update of `id` with living-entity
/// flags (index 8, `LivingEntity.DATA_LIVING_ENTITY_FLAGS`) bit 4 set.
fn spin_flag_seen(ev: &[Event], id: i32) -> bool {
    ev.iter().any(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == id => values
            .iter()
            .any(|(k, v)| *k == 8 && matches!(v, MetaValue::Byte(b) if b & 4 != 0)),
        _ => false,
    })
}

/// VANILLA: module docs.
/// SETUP: rain started and stepped 40 level ticks (rain level 0.40 > 0.2);
///   a Riptide I trident in the main hand; the player hovers 3 blocks above
///   the grass (open sky, plains, so `isInRain`).
/// EXPECT (exact player ticks): move 1 lifts; move 2 at the same position
///   starts floating and starts using the trident; 12 ticks later the use
///   is released (>= 10) → the player's own entity data shows flag 4 (spin
///   precondition); one tick later a same-position move (floating false
///   because `isAutoSpinAttack`) resets the counter; 25 ticks later (spin
///   over) a same-position move starts floating again. No Disconnect
///   during the next 80 player ticks; `multiplayer.disconnect.flying` on
///   the 81st. Without the exemption the counter started by move 2 would
///   reach 81 ticks 39 ticks into that window (1 + 12 + 1 + 25 + 81 > 81).
/// DETECTS: no spin-attack exemption from the float check, an exemption
///   that does not reset the counter, a kick counted from the first lift.
/// LIMITS: the spin itself is a precondition; its pose/flag timing is the
///   subject of `edge_waudit_trk_pose`.
async fn spin_resets_float_counter(b: &Backend) {
    let m = joined_at(b, MOVER, BASE).await;
    op_setup(
        b,
        &m,
        "weather rain",
        "Set the weather to rain",
        "commands.weather.set.rain",
    )
    .await;
    op_setup(
        b,
        &m,
        &format!(
            "item replace entity {MOVER} weapon.mainhand with minecraft:trident[enchantments={{\"minecraft:riptide\":1}}]"
        ),
        "Replaced ",
        "commands.item.entity.replace.success.single",
    )
    .await;
    b.tick(40).await;
    let me = m.entity();
    let at = [X0, Y0 + 3.0, Z0];
    begin_exact(b).await;
    send_exact(b, &m, mv(at, false)).await;
    ticks_exact(b, 1).await;
    let mut p = mv(at, false);
    p.push(out::use_item(0, 7, 0.0, -90.0));
    send_exact(b, &m, p).await;
    ticks_exact(b, 12).await;
    let spin_mark = m.mark();
    send_exact(
        b,
        &m,
        vec![
            out::player_action(RELEASE_USE_ITEM, [0, 0, 0], 0, 8),
            out::client_tick_end(),
        ],
    )
    .await;
    ticks_exact(b, 1).await;
    settle_exact(b).await;
    let spun = spin_flag_seen(&m.events_since(spin_mark), me);
    send_exact(b, &m, mv(at, false)).await;
    ticks_exact(b, 25).await;
    send_exact(b, &m, mv(at, false)).await;
    let mark = m.mark();
    ticks_exact(b, 80).await;
    settle_exact(b).await;
    let before = disconnects(&m.events_since(mark));
    ticks_exact(b, 1).await;
    settle_exact(b).await;
    end_exact(b).await;
    let ev = m.events_since(spin_mark);
    assert!(
        spun,
        "PRECONDITION: riptide spin started (own flag 4):\n{}",
        quiet(&ev)
    );
    assert!(
        before.is_empty(),
        "spin resets the float counter: no kick within 80 ticks of the last move, got {before:?}:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        disconnects(&m.events_since(mark)),
        [FLYING],
        "kick on the 81st floating tick after the spin:\n{}",
        quiet(&ev)
    );
}

dual! {
    riptide_spin_resets_float_kick_counter / stock_riptide_spin_resets_float_kick_counter => spin_resets_float_counter();
}
