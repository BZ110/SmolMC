//! Shared setup for the `edge_defense_*` modules (defensive damage pipeline
//! edge cases). Awaiting independent validation.
//!
//! Every scenario runs through `harness::backend::Backend`, so the same body
//! executes against SmolMC and against unmodified vanilla 26.3. Setup reuses
//! `pvp_layers::prepare` (two players: `PvpAttacker` at `A_POS` facing +x and
//! `PvpDefender` at `B_POS`), `pvp_support::equip` (component items through
//! the vanilla `/item replace` path) and `pvp_layers::effect`.
//!
//! Helpers here only set preconditions or read packets. None computes an
//! expected value; expectations live in each test's documentation block and
//! come from `unz/`.
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

pub(super) const ATTACKER: &str = "PvpAttacker";
pub(super) const DEFENDER: &str = "PvpDefender";

/// `ArmorMaterials.DIAMOND`: 3/6/8/3 armor, toughness 2 per piece (20, 8).
pub(super) const DIAMOND_SET: [(usize, &str, i32); 4] = [
    (HEAD, "diamond_helmet", 1),
    (CHEST, "diamond_chestplate", 1),
    (LEGS, "diamond_leggings", 1),
    (FEET, "diamond_boots", 1),
];
/// `ArmorMaterials.NETHERITE`: 3/6/8/3 armor, toughness 3 per piece (20, 12);
/// every piece is `Item.Properties.fireResistant()`.
pub(super) const NETHERITE_SET: [(usize, &str, i32); 4] = [
    (HEAD, "netherite_helmet", 1),
    (CHEST, "netherite_chestplate", 1),
    (LEGS, "netherite_leggings", 1),
    (FEET, "netherite_boots", 1),
];
/// `ArmorMaterials.IRON`: 2/5/6/2 armor, toughness 0 (15, 0).
pub(super) const IRON_SET: [(usize, &str, i32); 4] = [
    (HEAD, "iron_helmet", 1),
    (CHEST, "iron_chestplate", 1),
    (LEGS, "iron_leggings", 1),
    (FEET, "iron_boots", 1),
];
pub(super) const ARMOR_SLOTS: [usize; 4] = [HEAD, CHEST, LEGS, FEET];

/// Synced `minecraft:damage_type` index of `name` (without namespace).
pub(super) fn dtype(c: &Client, name: &str) -> i32 {
    c.st()
        .registry_index("minecraft:damage_type", &format!("minecraft:{name}"))
        .unwrap_or_else(|| panic!("damage_type registry lacks minecraft:{name}"))
}
/// Damage type names of every DamageEvent for `victim` in `ev`.
pub(super) fn dtype_names(c: &Client, ev: &[Event], victim: i32) -> Vec<String> {
    let table = c
        .st()
        .registries
        .get("minecraft:damage_type")
        .cloned()
        .unwrap_or_default();
    damage_events(ev, victim)
        .into_iter()
        .map(|(t, ..)| {
            table
                .get(t as usize)
                .cloned()
                .unwrap_or_else(|| format!("<unknown {t}>"))
        })
        .collect()
}
/// Every SetHealth health value in `ev`, in order.
pub(super) fn health_values(ev: &[Event]) -> Vec<f32> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::Health { health, .. } => Some(health),
            _ => None,
        })
        .collect()
}
/// `Player.DATA_PLAYER_ABSORPTION_ID` of the client's own entity. Entity
/// defines 8 fields (0-7), LivingEntity 7 (8-14), Avatar 2 (15-16), so the
/// Player absorption float is index 17 (`world/entity/{Entity,LivingEntity,
/// Avatar,player/Player}.java` `defineId` order).
pub(super) fn own_absorption(c: &Client) -> Option<f32> {
    match c.st().self_meta.get(&17) {
        Some(MetaValue::Float(v)) => Some(*v),
        _ => None,
    }
}
/// `RemoveMobEffect` packets for (`id`, `effect`) in `ev`.
pub(super) fn removed(ev: &[Event], id: i32, effect: &str) -> usize {
    let want = vanilla::mob_effect(effect);
    ev.iter()
        .filter(
            |e| matches!(e.pkt, Cb::RemoveMobEffect { id: i, effect: x } if i == id && x == want),
        )
        .count()
}

/// Gives a status effect without asserting it stays visible (instant
/// effects are removed on their first tick). `amount` is seconds for normal
/// effects and ticks for instantaneous ones, exactly as `/effect give` reads
/// it (`EffectCommands.computeDurationInTicks`).
pub(super) async fn give_effect(
    b: &Backend,
    c: &Client,
    name: &str,
    kind: &str,
    amp: u8,
    amount: i32,
    instant: bool,
) {
    match b {
        Backend::SmolMc(s) => {
            s.fixture_effect(c, kind, amp, if instant { amount } else { amount * 20 })
                .await
        }
        Backend::Stock(s) => {
            s.run(
                &format!("effect give {name} minecraft:{kind} {amount} {amp}"),
                "Applied effect",
            )
            .await;
        }
    }
}

/// Sets the precondition health `h` (SmolMC fixture; stock: console
/// `/damage <name> <20-h> minecraft:generic`, `DamageCommand`), then waits
/// 25 ticks so a stock damage cooldown has expired (`damageCooldownTime`
/// 20) and natural regeneration stays off (`prepare` disables it on stock,
/// food 17 on SmolMC).
pub(super) async fn set_health(b: &Backend, c: &Client, name: &str, h: f32) {
    match b {
        Backend::SmolMc(s) => s.fixture_vitals(c, h, 17, 0.0, 0.0).await,
        Backend::Stock(s) => {
            s.run(
                &format!("damage {name} {} minecraft:generic", 20.0 - h),
                "Applied ",
            )
            .await;
        }
    }
    b.tick_bulk(25).await;
    b.until(c, 10, "PRECONDITION: health fixture synced", |st| {
        st.health.is_some_and(|(x, ..)| x == h)
    })
    .await;
}

/// One client tick: a position packet then `ClientTickEnd`, then one tick.
pub(super) async fn step(b: &Backend, c: &Client, pos: [f64; 3], on_ground: bool) {
    c.st().position = Some(pos);
    c.send_all(vec![out::move_pos(pos, on_ground), out::client_tick_end()]);
    b.quiet().await;
    b.tick(1).await;
}

/// A 7-block fall at (x, z) on the flat surface (feet y 64): climb to 71 in
/// two airborne moves, descend one block per tick, land on the ground.
/// `LivingEntity.calculateFallDamage`: `floor(7 + 1e-6 - 3) = 4` (safe fall
/// distance 3, multiplier 1). Returns the events from the landing packet on,
/// after two more ticks.
pub(super) async fn fall_seven(b: &Backend, c: &Client, x: f64, z: f64) -> Vec<Event> {
    step(b, c, [x, 64.0, z], true).await;
    for y in [67.0, 71.0, 70.0, 69.0, 68.0, 67.0, 66.0, 65.0] {
        step(b, c, [x, y, z], false).await;
    }
    let m = c.mark();
    step(b, c, [x, 64.0, z], true).await;
    b.tick(2).await;
    c.events_since(m)
}

/// Durability damage (`minecraft:damage`, 0 when absent) of each slot after
/// an authoritative inventory refresh.
pub(super) async fn wear(b: &Backend, c: &Client, slots: &[usize]) -> Vec<Option<i32>> {
    b.refresh_inventory(c).await;
    slots.iter().map(|s| slot_damage(c, *s)).collect()
}

/// Raises the shield in `slot` (36 main hand, 45 off hand) facing `yaw` and
/// waits until it is past `BlocksAttacks.blockDelayTicks` (0.25 s = 5 ticks).
/// PRECONDITION: an observer sees `DATA_LIVING_ENTITY_FLAGS` using (bit 0)
/// and the off-hand bit (bit 1) matching the hand.
pub(super) async fn raise_shield(
    b: &Backend,
    observer: &Client,
    d: &Client,
    slot: usize,
    yaw: f32,
) {
    let hand = if slot == OFFHAND { 1 } else { 0 };
    d.send_all(vec![
        out::use_item(hand, 1, yaw, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(8).await;
    let want = if slot == OFFHAND { 3 } else { 1 };
    let flags = observer
        .st()
        .entities
        .get(&d.entity())
        .and_then(|e| e.meta.get(&8))
        .cloned();
    assert!(
        matches!(flags, Some(MetaValue::Byte(v)) if v & 3 == want),
        "PRECONDITION: defender actively using the shield in slot {slot}: {flags:?}"
    );
}

/// Health carried by the first SetHealth at or after the first DamageEvent
/// of type `type_id` for `victim` in `ev` (the health right after that hit,
/// independent of later hits; stock players keep ticking in real time).
pub(super) fn health_after_first(ev: &[Event], victim: i32, type_id: i32) -> Option<f32> {
    let i = ev.iter().position(|e| matches!(e.pkt, Cb::DamageEvent { id, source_type, .. } if id == victim && source_type == type_id))?;
    ev[i..].iter().find_map(|e| match e.pkt {
        Cb::Health { health, .. } => Some(health),
        _ => None,
    })
}

/// Enters a hazard and leaves it after exactly one player tick, using the
/// exact player-tick driver (`pvp_support`), so a stock player is exposed
/// for one tick only (equal hazard hits inside the 10-tick window are
/// rejected anyway). `inside` is sent on the ground, `outside` airborne or
/// grounded as given.
pub(super) async fn one_tick_in(
    b: &Backend,
    c: &Client,
    inside: [f64; 3],
    outside: [f64; 3],
    outside_ground: bool,
) {
    use super::pvp_support::{begin_exact, end_exact, send_exact, settle_exact, ticks_exact};
    begin_exact(b).await;
    c.st().position = Some(inside);
    send_exact(
        b,
        c,
        vec![out::move_pos(inside, true), out::client_tick_end()],
    )
    .await;
    ticks_exact(b, 1).await;
    c.st().position = Some(outside);
    send_exact(
        b,
        c,
        vec![
            out::move_pos(outside, outside_ground),
            out::client_tick_end(),
        ],
    )
    .await;
    ticks_exact(b, 2).await;
    settle_exact(b).await;
    end_exact(b).await;
}

/// Armor durability (`minecraft:damage`) of HEAD, CHEST, LEGS, FEET as the
/// client knows it right after the first DamageEvent of `type_id` for
/// `victim`: start from `before` and apply, in arrival order, every
/// inventory update (ContainerSlot or ContainerContent of window 0) stamped
/// with the same tick as that DamageEvent or arriving after it, up to the
/// victim's next DamageEvent. Vanilla sends the DamageEvent during the hit
/// and syncs the worn pieces at the end of the same player tick
/// (`AbstractContainerMenu.broadcastChanges` in `ServerPlayer.doTick`),
/// before any later hit; same-tick updates sent before the DamageEvent are
/// accepted too, because packet order inside one tick is not the behavior
/// under test.
pub(super) fn armor_after_first(
    ev: &[Event],
    victim: i32,
    type_id: i32,
    before: [i32; 4],
) -> Vec<i32> {
    let mut out = before;
    let Some(i) = ev.iter().position(|e| matches!(e.pkt, Cb::DamageEvent { id, source_type, .. } if id == victim && source_type == type_id)) else {
        return out.to_vec();
    };
    let tick = ev[i].tick;
    let mut apply = |e: &Event| match &e.pkt {
        Cb::ContainerSlot {
            window: 0,
            slot,
            item,
            ..
        } if (5..=8).contains(slot) => {
            out[(*slot - 5) as usize] = item.damage().unwrap_or(0);
        }
        Cb::ContainerContent {
            window: 0, items, ..
        } if items.len() > 8 => {
            for k in 0..4 {
                out[k] = items[5 + k].damage().unwrap_or(0);
            }
        }
        _ => {}
    };
    for e in ev[..i].iter().filter(|e| e.tick == tick) {
        apply(e);
    }
    for e in &ev[i + 1..] {
        if matches!(e.pkt, Cb::DamageEvent { id, .. } if id == victim) {
            break;
        }
        apply(e);
    }
    out.to_vec()
}
