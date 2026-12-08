//! Spear contact with exact windup and expiry ticks, moving targets, a
//! mounted wielder and a mounted target. Awaiting independent validation.

use super::formulas::{DEFAULT_KNOCKBACK, knockback, lp_vec3_roundtrip, mth_cos, mth_sin, yaw_rad};
use super::pvp_layers::{expect_slot, prepare};
use super::pvp_support::{
    begin_exact, end_exact, living_flags, op_command, send_exact, settle_exact, ticks_exact,
};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Rd, Wr};

const WOOD_SPEAR: &str = "wooden_spear";
const TARGET: [f64; 3] = [4.5, 64.0, 0.5];
const YAW_POS_Z: f32 = 0.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Case {
    /// Contact on the player tick where `ticksUsed` equals this value.
    Windup(u64),
    Onrush,
    Retreat,
    PartialRetreat,
    Dismount {
        fast: bool,
    },
    Mounted {
        fast: bool,
    },
}

/// Per-tick steps are multiples of 1/4096 so the server stores them exactly.
struct Plan {
    attacker_step: f64,
    target_step: f64,
    damage: Option<f32>,
    knockback: bool,
    dismount: bool,
}

/// `KineticWeapon.damageEntities` for a wooden spear
/// (`Items.WOODEN_SPEAR`: delay 0.75 s = 15 ticks, dismount 100 ticks at
/// 14 b/s, knockback 200 ticks at 5.1 b/s, damage 300 ticks at relative
/// 4.6 b/s, damage multiplier 0.7). The look vector is +x and speeds are
/// known movement * 20. Every product used here is at least 0.07 away from
/// a threshold or integer, so the look vector's table rounding cannot
/// change an outcome.
fn plan(case: Case) -> Plan {
    let (a, t) = match case {
        Case::Windup(_) => (960.0, 0.0),
        Case::Onrush => (0.0, -960.0),
        Case::Retreat => (1440.0, 1440.0),
        Case::PartialRetreat => (1440.0, 480.0),
        Case::Dismount { fast } => (if fast { 2900.0 } else { 2840.0 }, 0.0),
        Case::Mounted { fast } => (if fast { 1440.0 } else { 900.0 }, 0.0),
    };
    let (a, t): (f64, f64) = (a / 4096.0, t / 4096.0);
    let used = match case {
        Case::Windup(n) => n as i64 - 15,
        _ => 22 - 15,
    };
    let attacker_speed = a * 20.0;
    let relative = (attacker_speed - t * 20.0).max(0.0);
    let active = used >= 0;
    let dismount = active && used <= 100 && attacker_speed >= 14.0;
    let knockback = active && used <= 200 && attacker_speed >= 5.1f32 as f64;
    let damage = active && used <= 300 && relative >= 4.6f32 as f64;
    Plan {
        attacker_step: a,
        target_step: t,
        damage: damage.then(|| 1.0 + (relative * 0.7f32 as f64).floor() as f32),
        knockback,
        dismount,
    }
}

/// `ServerboundMoveVehiclePacket`: PositionAndRotation (Vec3 doubles, yRot,
/// xRot floats) then onGround.
fn move_vehicle(pos: [f64; 3], yaw: f32, pitch: f32, on_ground: bool) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::MOVE_VEHICLE);
    w.f64(pos[0])
        .f64(pos[1])
        .f64(pos[2])
        .f32(yaw)
        .f32(pitch)
        .bool(on_ground);
    w.finish()
}

/// `ClientboundSetPassengersPacket` payloads for `vehicle`, in order.
fn passengers(events: &[Event], vehicle: i32) -> Vec<Vec<i32>> {
    events
        .iter()
        .filter(|e| e.id == vanilla::play_cb::SET_PASSENGERS)
        .filter_map(|e| {
            let mut r = Rd::new(&e.raw);
            if r.varint().unwrap() != vehicle {
                return None;
            }
            let n = r.varint().unwrap();
            let ids = (0..n).map(|_| r.varint().unwrap()).collect();
            r.finish().unwrap();
            Some(ids)
        })
        .collect()
}

fn boat_id(observer: &Client) -> i32 {
    let kind = vanilla::entity_type("oak_boat");
    let st = observer.st();
    let ids: Vec<i32> = st
        .entities
        .iter()
        .filter(|(_, e)| e.kind == kind)
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(ids.len(), 1, "PRECONDITION exactly one tracked boat");
    ids[0]
}

/// VANILLA: Items.WOODEN_SPEAR / Item.Properties.spear, ItemStack.onUseTick,
/// LivingEntity.updateUsingItem (onUseTick before the remaining count drops),
/// KineticWeapon.damageEntities/getMotion/Condition.test,
/// ServerPlayer.getKnownSpeed (the vehicle's speed only when another entity
/// controls it), ServerGamePacketListenerImpl.handleMovePlayer/
/// handleMoveVehicle/handleClientTickEnd/handlePlayerKnownMovement,
/// Player.stabAttack and causeExtraKnockback, LivingEntity.knockback,
/// AbstractBoat.getPassengerAttachmentPoint, Boat.rideHeight,
/// PiercingWeapon.canHitEntity, data/minecraft/tags/damage_type/no_knockback.json.
/// PATH: hold use facing away, turn toward the target one player tick
/// before contact, then report known movement along +x for both players
/// before the contact tick. On stock the exact-tick driver fixes which
/// player tick sees each packet.
/// EXPECT: contact on use tick 14 (ticksUsed 14) does nothing, 15 and 315
/// deal damage, 316 does not. A target running onto a still spear takes
/// damage from relative speed alone, with no knockback. A target retreating
/// at the wielder's speed takes knockback and wear but no damage. A partial
/// retreat leaves 4.6875 relative speed: 4 damage plus the 0.4 extra
/// knockback, sent to the victim before its motion is restored. A seated
/// target is dismounted only at attacker speed >= 14 b/s. A wielder in a
/// boat it controls uses the boat movement it reports.
/// WHY: spear damage is in no_knockback, so the only knockback is
/// causeExtraKnockback(0.4) along the wielder's yaw. Its packet goes to the
/// victim only when damage marked it hurt (syncVelocity), so a
/// knockback-only stab sends the victim no motion. The seated target's
/// boat stands on a bottom slab, so the eye-level ray clears the boat (a
/// spear would break it) but crosses the seated player.
/// DETECTS: off-by-one windup or expiry, using the target's absolute speed
/// instead of the difference, missing knockback-only contact, dismounting
/// below 14 b/s, and ignoring vehicle movement for a mounted wielder.
/// A grounded server player rests at (0, -0.08 * 0.98f, 0): its travel
/// (LivingEntity.travelInAir) moves into the floor, which zeroes y, then
/// subtracts gravity and applies vertical drag. knockback halves that y
/// before adding 0.4.
/// LIMITS: wooden spear only, cardinal aim, unarmored targets, no
/// enchantments.
async fn contact(b: &Backend, case: Case) {
    let p = plan(case);
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, WOOD_SPEAR, 1)], &[]).await;
    let mark = a.mark();
    match case {
        Case::Dismount { .. } => {
            b.set_block(
                [4, 64, 0],
                "stone_slab",
                &[("type", "bottom"), ("waterlogged", "false")],
            )
            .await;
            op_command(
                b,
                &a,
                "summon minecraft:oak_boat 4.5 64.5 0.5",
                "Summoned new",
                "commands.summon.success[",
            )
            .await;
            op_command(
                b,
                &a,
                "ride PvpDefender mount @e[type=minecraft:oak_boat,limit=1]",
                "started riding",
                "commands.ride.mount.success[",
            )
            .await;
        }
        _ => {
            b.move_player(&d, "PvpDefender", TARGET, Some((YAW_NEG_X, 0.0)))
                .await;
            d.send_all(vec![
                out::move_pos_rot(TARGET, YAW_NEG_X, 0.0, true),
                out::client_tick_end(),
            ]);
        }
    }
    if let Case::Mounted { .. } = case {
        op_command(
            b,
            &a,
            "summon minecraft:oak_boat 0.5 64 0.5 {Rotation:[-90f,0f]}",
            "Summoned new",
            "commands.summon.success[",
        )
        .await;
        op_command(
            b,
            &a,
            "ride PvpAttacker mount @e[type=minecraft:oak_boat,limit=1]",
            "started riding",
            "commands.ride.mount.success[",
        )
        .await;
    }
    b.quiet().await;
    b.tick_bulk(4).await;
    let boat = match case {
        Case::Dismount { .. } | Case::Mounted { .. } => {
            let boat = boat_id(&a);
            let rider = if matches!(case, Case::Mounted { .. }) {
                a.entity()
            } else {
                d.entity()
            };
            assert_eq!(
                passengers(&a.events_since(mark), boat).last(),
                Some(&vec![rider]),
                "PRECONDITION seated"
            );
            Some(boat)
        }
        _ => {
            assert_eq!(
                a.st()
                    .entities
                    .get(&d.entity())
                    .expect("tracked target")
                    .pos,
                TARGET,
                "PRECONDITION target position"
            );
            None
        }
    };

    let away = if matches!(case, Case::Mounted { .. }) {
        YAW_POS_Z
    } else {
        YAW_NEG_X
    };
    begin_exact(b).await;
    send_exact(
        b,
        &a,
        vec![out::use_item(0, 1, away, 0.0), out::client_tick_end()],
    )
    .await;
    ticks_exact(
        b,
        match case {
            Case::Windup(n) => n - 1,
            _ => 21,
        },
    )
    .await;
    settle_exact(b).await;
    assert_eq!(
        living_flags(&d, a.entity()) & 1,
        1,
        "PRECONDITION using spear"
    );
    assert_health(&d, 20.0, "no contact while facing away");
    // The ray follows the head yaw, which Player.aiStep copies from the body
    // yaw after the use tick. Turn one tick early, without known movement.
    // During that tick the head still faces away, so nothing is remembered.
    send_exact(
        b,
        &a,
        vec![
            out::move_rot(YAW_POS_X, 0.0, boat.is_none()),
            out::client_tick_end(),
        ],
    )
    .await;
    ticks_exact(b, 1).await;
    settle_exact(b).await;
    assert_health(&d, 20.0, "no contact on the turning tick");

    let am = a.mark();
    let dm = d.mark();
    let attacker_to = [0.5 + p.attacker_step, 64.0, 0.5];
    let mut wielder = vec![];
    if matches!(case, Case::Mounted { .. }) {
        wielder.push(move_vehicle(attacker_to, YAW_POS_X, 0.0, true));
    } else {
        wielder.push(out::move_pos_rot(attacker_to, YAW_POS_X, 0.0, true));
    }
    wielder.push(out::client_tick_end());
    let mut target = vec![];
    if p.target_step != 0.0 {
        target.push(out::move_pos_rot(
            [TARGET[0] + p.target_step, 64.0, 0.5],
            YAW_NEG_X,
            0.0,
            true,
        ));
    }
    target.push(out::client_tick_end());
    send_exact(b, &a, wielder).await;
    send_exact(b, &d, target).await;
    ticks_exact(b, 1).await;
    // Clear both known movements so no later tick can produce contact.
    send_exact(b, &a, vec![out::client_tick_end()]).await;
    send_exact(b, &d, vec![out::client_tick_end()]).await;
    end_exact(b).await;
    b.tick_bulk(3).await;

    let moved = match case {
        Case::Mounted { .. } => boat.unwrap(),
        _ => a.entity(),
    };
    let observed_x = d.st().entities.get(&moved).expect("tracked wielder").pos[0];
    assert!(
        (observed_x - attacker_to[0]).abs() <= 1.0 / 4096.0,
        "PRECONDITION server accepted wielder movement, got {observed_x}"
    );

    let damage = p.damage.unwrap_or(0.0);
    assert_health(&d, 20.0 - damage, "kinetic damage");
    let ty = d
        .st()
        .registry_index("minecraft:damage_type", "minecraft:spear")
        .expect("spear damage type");
    let expected = if p.damage.is_some() {
        vec![(ty, a.entity(), a.entity(), None)]
    } else {
        vec![]
    };
    let incoming = d.events_since(dm);
    let outgoing = a.events_since(am);
    assert_eq!(
        damage_events(&incoming, d.entity()),
        expected,
        "victim damage events:\n{}",
        quiet(&incoming)
    );
    assert_eq!(
        damage_events(&outgoing, d.entity()),
        expected,
        "wielder damage events"
    );
    let affected = p.damage.is_some() || p.knockback || p.dismount;
    let feedback = entity_events(&incoming, a.entity())
        .iter()
        .filter(|&&e| e == 2)
        .count();
    assert_eq!(
        feedback,
        usize::from(affected),
        "contact feedback event on the wielder"
    );

    let own = motions(&incoming, d.entity());
    match case {
        Case::Dismount { .. } => {}
        _ if p.damage.is_some() && p.knockback => {
            let r = yaw_rad(YAW_POS_X);
            let resting = [0.0, -0.08 * f64::from(0.98f32), 0.0];
            let want = knockback(
                resting,
                DEFAULT_KNOCKBACK,
                f64::from(mth_sin(r)),
                -f64::from(mth_cos(r)),
                0.0,
                true,
            );
            assert_eq!(
                own.first().copied(),
                Some(lp_vec3_roundtrip(want)),
                "victim receives the extra knockback first"
            );
        }
        _ if p.damage.is_none() => assert_eq!(
            own,
            Vec::<[f64; 3]>::new(),
            "no motion is sent to an unhurt victim"
        ),
        _ => {}
    }
    if let (Case::Dismount { .. }, Some(boat)) = (case, boat) {
        let after = passengers(&outgoing, boat);
        assert_eq!(
            after.last() == Some(&vec![]),
            p.dismount,
            "dismount at 14 b/s: {after:?}"
        );
    }

    b.refresh_inventory(&a).await;
    expect_slot(
        &a,
        HOTBAR0,
        WOOD_SPEAR,
        i32::from(affected),
        "kinetic contact durability",
    );
    a.assert_healthy();
    d.assert_healthy();
}

#[test]
fn plans_follow_wooden_spear_conditions() {
    let outcome = |c| {
        let p = plan(c);
        (p.damage, p.knockback, p.dismount)
    };
    assert_eq!(outcome(Case::Windup(14)), (None, false, false));
    assert_eq!(outcome(Case::Windup(15)), (Some(4.0), false, false));
    assert_eq!(outcome(Case::Windup(315)), (Some(4.0), false, false));
    assert_eq!(outcome(Case::Windup(316)), (None, false, false));
    assert_eq!(outcome(Case::Onrush), (Some(4.0), false, false));
    assert_eq!(outcome(Case::Retreat), (None, true, false));
    assert_eq!(outcome(Case::PartialRetreat), (Some(4.0), true, false));
    assert_eq!(
        outcome(Case::Dismount { fast: true }),
        (Some(10.0), true, true)
    );
    assert_eq!(
        outcome(Case::Dismount { fast: false }),
        (Some(10.0), true, false)
    );
    assert_eq!(
        outcome(Case::Mounted { fast: true }),
        (Some(5.0), true, false)
    );
    assert_eq!(outcome(Case::Mounted { fast: false }), (None, false, false));
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $case:expr)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            contact(&Backend::smolmc(Spec::survival()).await, $case).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            contact(&Backend::stock("smolmc-flat").await, $case).await;
        }
    )*};
}

cases! {
    (exact_use_tick_14_is_before_windup, stock_exact_use_tick_14_is_before_windup, Case::Windup(14)),
    (exact_use_tick_15_allows_contact, stock_exact_use_tick_15_allows_contact, Case::Windup(15)),
    (exact_use_tick_315_allows_contact, stock_exact_use_tick_315_allows_contact, Case::Windup(315)),
    (exact_use_tick_316_has_expired, stock_exact_use_tick_316_has_expired, Case::Windup(316)),
    (onrushing_target_hits_still_spear, stock_onrushing_target_hits_still_spear, Case::Onrush),
    (equal_retreat_is_knockback_only, stock_equal_retreat_is_knockback_only, Case::Retreat),
    (partial_retreat_damages_and_knocks_back, stock_partial_retreat_damages_and_knocks_back, Case::PartialRetreat),
    (seated_target_dismounted_at_14_bps, stock_seated_target_dismounted_at_14_bps, Case::Dismount { fast: true }),
    (seated_target_stays_below_14_bps, stock_seated_target_stays_below_14_bps, Case::Dismount { fast: false }),
    (mounted_wielder_uses_boat_speed, stock_mounted_wielder_uses_boat_speed, Case::Mounted { fast: true }),
    (mounted_wielder_below_thresholds, stock_mounted_wielder_below_thresholds, Case::Mounted { fast: false }),
}
