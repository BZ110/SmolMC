//! Player commands (sprint, fall flying) and pose forced by space. Awaiting
//! independent validation.
//!
//! VANILLA:
//! - `server/network/ServerGamePacketListenerImpl.java` `handlePlayerCommand`:
//!   START_SPRINTING → `setSprinting(true)` with no food check (the food
//!   rule lives in the client; the server only clears sprinting in
//!   `Player.causeExtraKnockback`); START_FALL_FLYING →
//!   `Player.tryToStartFallFlying` (`!isFallFlying() && canGlide() &&
//!   !isInLiquid()` → shared flag 7) or `stopFallFlying`.
//!   `LivingEntity.canGlide`: `!onGround() && !isPassenger() &&
//!   !hasEffect(LEVITATION)` and an equipment slot holding a `GLIDER` item
//!   whose `EQUIPPABLE` slot matches and `!nextDamageWillBreak()`
//!   (`ItemStack`: damage >= max damage - 1; elytra durability 432).
//! - `world/entity/player/Player.java` `updatePlayerPose`: if the SWIMMING
//!   box fits, the desired pose (sleeping, swimming, fall flying, spin
//!   attack, crouching while shifting and not flying, else standing) is used
//!   when it fits, or for spectators and passengers; otherwise CROUCHING if
//!   it fits, else SWIMMING. If not even SWIMMING fits, the pose is left
//!   unchanged. Box heights: standing 1.8, crouching 1.5, swimming 0.6
//!   (`Avatar.POSES`), checked deflated by 1.0E-7.

use super::edge_move_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::out;

const MOVER: &str = "Mover";
const WATCHER: &str = "Watcher";
const WATCH_POS: [f64; 3] = [X0, Y0, Z0 - 4.0];

/// VANILLA: START_SPRINTING (see module docs).
/// EXPECT: with food at most 6 (below the client's sprint threshold), the
///   watcher still sees the sprinting flag 0x08.
/// LIMITS: stock sets the food with `/effect give hunger 255` until the
///   SetHealth food is at most 6; SmolMC with `fixture_vitals` (food 6).
/// DETECTS: a server-side food gate on sprinting.
async fn sprint_low_food(b: &Backend) {
    let m = joined_at(b, MOVER, BASE).await;
    let w = watcher(b, WATCHER, WATCH_POS, &m).await;
    match b {
        Backend::SmolMc(s) => {
            // INFRA workaround (combat/edge_effects_stock): toggle the food
            // so the fixture is followed by a SetHealth. Setup only.
            s.fixture_vitals(&m, 20.0, 7, 0.0, 0.0).await;
            s.fixture_vitals(&m, 20.0, 6, 0.0, 0.0).await;
        }
        Backend::Stock(s) => {
            s.run(
                &format!("effect give {MOVER} minecraft:hunger 60 255 true"),
                "Applied effect",
            )
            .await;
            b.until(&m, 400, "food at most 6", |st| {
                st.health.is_some_and(|h| h.1 <= 6)
            })
            .await;
            s.run(&format!("effect clear {MOVER}"), "Removed every effect")
                .await;
        }
    }
    b.tick(2).await;
    let food = m.st().health.map(|h| h.1);
    assert!(
        food.is_some_and(|f| f <= 6),
        "PRECONDITION: food <= 6, got {food:?}"
    );
    m.send(out::player_command(m.entity(), out::START_SPRINTING, 0));
    b.quiet().await;
    b.tick(3).await;
    let flags = flags_of(&w, m.entity());
    assert_eq!(
        flags & FLAG_SPRINT,
        FLAG_SPRINT,
        "sprinting at food {food:?} (flags {flags:#04x})"
    );
    m.assert_healthy();
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Glide {
    NoElytra,
    OnGround,
    InAir,
    Levitation,
    Worn430,
    Broken431,
    InWater,
    Passenger,
}

/// VANILLA: START_FALL_FLYING (see module docs).
/// EXPECT: the watcher sees shared flag 0x80 and pose FALL_FLYING (1) only
///   for an elytra in the air (also at damage 430); never without an elytra,
///   on the ground, with levitation, at damage 431, in water or riding.
/// DETECTS: each missing or extra `canGlide` / `isInLiquid` condition, an
///   off-by-one durability limit.
async fn start_glide(b: &Backend, case: Glide) {
    let m = joined_at(b, MOVER, BASE).await;
    let w = watcher(b, WATCHER, WATCH_POS, &m).await;
    let spec = match case {
        Glide::NoElytra => None,
        Glide::Worn430 => Some("elytra[damage=430]"),
        Glide::Broken431 => Some("elytra[damage=431]"),
        _ => Some("elytra"),
    };
    if let Some(spec) = spec {
        equip_chest(b, &m, MOVER, spec).await;
    }
    if case == Glide::Levitation {
        give_effect(b, &m, MOVER, "levitation", 0, 60).await;
    }
    if case == Glide::InWater {
        for (x, z) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            block(b, [x, 64, z], "stone", &[]).await;
            block(b, [x, 65, z], "stone", &[]).await;
        }
        block(b, [0, 64, 0], "water", &[]).await;
        block(b, [0, 65, 0], "water", &[]).await;
    }
    if case == Glide::Passenger {
        let boat = summon(b, &m, &w, "oak_boat", [X0, Y0, Z0 + 2.0], "").await;
        b.tick(3).await;
        mount(b, &m, boat).await;
    } else {
        place(b, &m, MOVER, BASE).await;
    }
    let lift = match case {
        Glide::OnGround | Glide::Passenger => None,
        Glide::InWater => Some(Y0 + 0.5),
        _ => Some(Y0 + 3.0),
    };
    begin_exact(b).await;
    if let Some(y) = lift {
        send_exact(b, &m, mv([X0, y, Z0], false)).await;
        ticks_exact(b, 1).await;
    }
    send_exact(
        b,
        &m,
        vec![out::player_command(m.entity(), START_FALL_FLYING, 0)],
    )
    .await;
    ticks_exact(b, 3).await;
    settle_exact(b).await;
    end_exact(b).await;
    let flags = flags_of(&w, m.entity());
    let pose = pose_of(&w, m.entity());
    let glides = matches!(case, Glide::InAir | Glide::Worn430);
    assert_eq!(
        (flags & FLAG_FALL_FLYING != 0, pose == POSE_FALL_FLYING),
        (glides, glides),
        "{case:?}: flags {flags:#04x}, pose {pose}"
    );
    m.assert_healthy();
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Space {
    /// Top slab at y 65: 1.5 blocks of room.
    Slab,
    /// Stone at y 65: 1 block of room.
    Block,
    /// Stone at y 65, spectator.
    SpectatorBlock,
    /// Stone at y 64 (the feet): not even SWIMMING fits.
    Feet,
}

/// VANILLA: `Player.updatePlayerPose` (see module docs).
/// EXPECT: without shifting, the watcher sees CROUCHING (5) under a top slab
///   and SWIMMING (3) under a full block; a spectator stays STANDING (0);
///   with a block at the feet nothing fits and the pose stays STANDING.
///   The shift flag 0x02 is never set.
/// DETECTS: pose derived only from input, missing forced crouch/crawl,
///   forcing spectators.
async fn forced_pose(b: &Backend, space: Space) {
    let m = joined_at(b, MOVER, BASE).await;
    let w = watcher(b, WATCHER, WATCH_POS, &m).await;
    if space == Space::SpectatorBlock {
        set_mode(b, &m, MOVER, "spectator").await;
        spectator_watcher(b, &w, WATCHER, &m).await;
        place(b, &m, MOVER, BASE).await;
    }
    match space {
        Space::Slab => block(b, [0, 65, 0], "stone_slab", &[("type", "top")]).await,
        Space::Block | Space::SpectatorBlock => block(b, [0, 65, 0], "stone", &[]).await,
        Space::Feet => block(b, [0, 64, 0], "stone", &[]).await,
    }
    b.tick(4).await;
    seen_pos(&w, m.entity());
    let pose = pose_of(&w, m.entity());
    let flags = flags_of(&w, m.entity());
    let want = match space {
        Space::Slab => POSE_CROUCHING,
        Space::Block => POSE_SWIMMING,
        Space::SpectatorBlock | Space::Feet => POSE_STANDING,
    };
    assert_eq!(pose, want, "{space:?}: pose");
    assert_eq!(
        flags & FLAG_SHIFT,
        0,
        "{space:?}: no shift flag without input"
    );
    m.assert_healthy();
}

dual! {
    sprint_starts_with_food_at_most_six / stock_sprint_starts_with_food_at_most_six => sprint_low_food();
    fall_flying_without_elytra_does_not_start / stock_fall_flying_without_elytra_does_not_start => start_glide(Glide::NoElytra);
    fall_flying_on_ground_does_not_start / stock_fall_flying_on_ground_does_not_start => start_glide(Glide::OnGround);
    fall_flying_in_air_with_elytra_starts / stock_fall_flying_in_air_with_elytra_starts => start_glide(Glide::InAir);
    fall_flying_with_levitation_does_not_start / stock_fall_flying_with_levitation_does_not_start => start_glide(Glide::Levitation);
    fall_flying_with_elytra_damage_430_starts / stock_fall_flying_with_elytra_damage_430_starts => start_glide(Glide::Worn430);
    fall_flying_with_elytra_damage_431_does_not_start / stock_fall_flying_with_elytra_damage_431_does_not_start => start_glide(Glide::Broken431);
    fall_flying_in_water_does_not_start / stock_fall_flying_in_water_does_not_start => start_glide(Glide::InWater);
    fall_flying_as_passenger_does_not_start / stock_fall_flying_as_passenger_does_not_start => start_glide(Glide::Passenger);
    top_slab_overhead_forces_crouching_pose / stock_top_slab_overhead_forces_crouching_pose => forced_pose(Space::Slab);
    block_overhead_forces_swimming_pose / stock_block_overhead_forces_swimming_pose => forced_pose(Space::Block);
    spectator_under_block_keeps_standing_pose / stock_spectator_under_block_keeps_standing_pose => forced_pose(Space::SpectatorBlock);
    block_at_feet_leaves_pose_unchanged / stock_block_at_feet_leaves_pose_unchanged => forced_pose(Space::Feet);
}
