//! Melee-core edges of `handleAttack` validation and attack targets
//! (Awaiting independent validation).
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/network/ServerGamePacketListenerImpl.java` `handleAttack`:
//!   `hasClientLoaded() && !isSpectator()`; `target = getEntityOrPart(id)`;
//!   `target != null && getWorldBorder().isWithinBounds(target.blockPosition())`;
//!   `isWithinAttackRange(mainHand, targetBox, 3.0D)`; no PIERCING_WEAPON;
//!   then `ItemEntity`, `ExperienceOrb`, the player itself, or an
//!   `AbstractArrow` with `!isAttackable()` → disconnect
//!   `multiplayer.disconnect.invalid_entity_attacked`; otherwise
//!   `player.attack(target)`. Every failed check before that returns silently.
//! - `world/item/component/AttackRange.java` `defaultFor` (max reach =
//!   `(float)` ENTITY_INTERACTION_RANGE, margin 0) and `isInRange`:
//!   `sqrt(box.distanceToSqr(eye)) <= max + margin + buffer` (inclusive).
//! - `world/level/border/WorldBorder.java` `isWithinBounds(BlockPos)` →
//!   `x >= minX && x < maxX && z >= minZ && z < maxZ` on the block corner.
//! - `world/entity/player/Player.java` `attack`: `cannotAttack` =
//!   `!isAttackable() || skipAttackInteraction(this)`; a false
//!   `hurtOrSimulate` plays PLAYER_ATTACK_NODAMAGE.
//! - `world/entity/Interaction.java` `skipAttackInteraction` returns
//!   `!getResponse()`; `hurtServer` always returns false.
//! - `world/entity/projectile/arrow/AbstractArrow.java` `isAttackable` =
//!   `#minecraft:redirectable_projectile` (fireball and wind charges only).
//! - `world/level/GameType.java` `updatePlayerAbilities`: spectators are
//!   `invulnerable`; `Player.hurtServer` returns false for them.
//! - `world/entity/player/Player.java` `updatePlayerPose`: shift held →
//!   CROUCHING, eye height 1.27F (`Avatar.POSES`).
use super::edge_melee_support::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

fn disconnect_key(c: &Client) -> Option<String> {
    c.st().events.iter().find_map(|e| match &e.pkt {
        Cb::Disconnect { reason } => Some(reason.translate_key().unwrap_or("<literal>").to_owned()),
        _ => None,
    })
}
fn assert_ignored(f: &Arena, ev: &[Event], what: &str) {
    assert_health(&f.d, 20.0, what);
    assert!(
        attack_sounds(ev).is_empty(),
        "{what}: the attack is dropped before Player.attack, got {:?}",
        attack_sounds(ev)
    );
    assert_eq!(disconnect_key(&f.a), None, "{what}: no disconnect");
    f.a.assert_healthy();
}
async fn hit(b: &Backend, f: &Arena, target: i32) -> Vec<Event> {
    let m = f.a.mark();
    f.a.send_all(atk(target));
    b.quiet().await;
    b.tick_bulk(3).await;
    f.a.events_since(m)
}

/// The smallest D x on the +x axis whose eye-to-box distance from A is
/// exactly 6.0 (`over = false`) or the next representable x after it
/// (`over = true`), found with the ported `AttackRange` arithmetic.
fn reach_x(limit: f64, over: bool) -> f64 {
    let mut x = A_POS[0] + f64::from(0.6f32 / 2.0) + limit;
    let dist = |x: f64| eye_to_box(A_POS, EYE_STANDING, [x, 64.0, 0.5], HEIGHT_STANDING);
    for _ in 0..8 {
        if dist(x) > limit {
            x = f64::from_bits(x.to_bits() - 1);
        }
    }
    for _ in 0..8 {
        if dist(f64::from_bits(x.to_bits() + 1)) <= limit {
            x = f64::from_bits(x.to_bits() + 1);
        }
    }
    assert!(
        dist(x) <= limit && dist(f64::from_bits(x.to_bits() + 1)) > limit,
        "boundary search failed at {x}"
    );
    if over {
        f64::from_bits(x.to_bits() + 1)
    } else {
        x
    }
}

/// VANILLA: `distance <= maxReach` is inclusive: survival maximum 6.0.
/// EXPECT: D placed so that the eye-to-box distance is exactly 6.0 is hit
///   (D 19); one ulp further it is ignored silently (D 20, no sound).
/// WHY: positions travel as doubles (move packets, `tp`), so the boundary
///   is exact; the distance is computed with the ported formula as a
///   precondition.
/// DETECTS: strict `<`, float rounding of the reach, extra margins.
async fn reach_boundary(b: &Backend, over: bool) {
    let x = reach_x(REACH, over);
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[]),
        p([x, 64.0, 0.5], YAW_NEG_X, &[]),
        None,
    )
    .await;
    let ev = hit(b, &f, f.d.entity()).await;
    if over {
        assert_ignored(
            &f,
            &ev,
            &format!(
                "target at {}",
                eye_to_box(A_POS, EYE_STANDING, [x, 64.0, 0.5], HEIGHT_STANDING)
            ),
        );
    } else {
        assert_health(&f.d, 19.0, "target at exactly 6.0");
        f.a.assert_healthy();
    }
}

/// VANILLA: the reach is a Euclidean eye-to-box distance. D offset by `off`
///   on both x and z from A's eye beyond the box edge: 4.2 → 5.94 (hit),
///   4.25 → 6.01 (ignored), although each axis alone is below 6.
/// EXPECT: D 19 / D 20 with no sound.
/// DETECTS: per-axis (Chebyshev) reach checks.
async fn reach_diagonal(b: &Backend, off: f64) {
    let w = f64::from(0.6f32 / 2.0);
    let pos = [A_POS[0] + w + off, 64.0, A_POS[2] + w + off];
    let dist = eye_to_box(A_POS, EYE_STANDING, pos, HEIGHT_STANDING);
    let f = arena(b, p(A_POS, YAW_POS_X, &[]), p(pos, YAW_NEG_X, &[]), None).await;
    let ev = hit(b, &f, f.d.entity()).await;
    if dist <= REACH {
        assert_health(&f.d, 19.0, &format!("diagonal target at {dist}"));
        f.a.assert_healthy();
    } else {
        assert_ignored(&f, &ev, &format!("diagonal target at {dist}"));
    }
}

/// VANILLA: the reach is measured from the current eye height. D stands on a
///   2-block stone platform at y 71 (box from 71), 2.2 blocks ahead of A's
///   eye: standing eye 64 + 1.62F → 5.81 (hit); crouching (shift input, pose
///   updated by the next `Player.tick`) eye 64 + 1.27F → 6.14 (ignored).
/// EXPECT: standing D 19; crouching D 20, no sound.
/// DETECTS: a fixed eye height, reach measured from the feet.
async fn crouch_reach(b: &Backend, crouch: bool) {
    let f = arena(b, p(A_POS, YAW_POS_X, &[]), p(B_POS, YAW_NEG_X, &[]), None).await;
    let top = [3.0, 71.0, 0.5];
    b.set_block([2, 70, 0], "stone", &[]).await;
    b.set_block([3, 70, 0], "stone", &[]).await;
    match b {
        Backend::Stock(_) => b.move_player(&f.d, ND, top, Some((YAW_NEG_X, 0.0))).await,
        Backend::SmolMc(_) => {
            for (q, g) in [([4.5, 64.0, 0.5], true), ([4.5, 71.5, 0.5], false)] {
                f.d.send_all(mv(&f.d, q, YAW_NEG_X, g));
                b.tick_bulk(1).await;
            }
        }
    }
    f.d.send_all(mv(&f.d, top, YAW_NEG_X, true));
    b.quiet().await;
    b.tick_bulk(2).await;
    let seen = f.a.st().entities.get(&f.d.entity()).map(|e| e.pos);
    assert!(
        seen.is_some_and(|q| (q[1] - top[1]).abs() < 0.01 && (q[0] - top[0]).abs() < 0.01),
        "PRECONDITION: D on the platform, seen {seen:?}"
    );
    let eye = if crouch { EYE_CROUCHING } else { EYE_STANDING };
    let dist = eye_to_box(A_POS, eye, top, HEIGHT_STANDING);
    assert_eq!(dist <= REACH, !crouch, "ROW SELF-CHECK: distance {dist}");
    exact(
        b,
        vec![
            S::Send(
                &f.a,
                vec![
                    out::player_input(if crouch { 32 } else { 0 }),
                    out::client_tick_end(),
                ],
            ),
            S::Ticks(2),
        ],
    )
    .await;
    let ev = hit(b, &f, f.d.entity()).await;
    if crouch {
        assert_ignored(&f, &ev, &format!("crouching attacker, distance {dist}"));
    } else {
        assert_health(&f.d, 19.0, &format!("standing attacker, distance {dist}"));
        f.a.assert_healthy();
    }
}

/// VANILLA: `AttackRange.defaultFor` reads ENTITY_INTERACTION_RANGE; with
///   base 1.0 the limit is 1.0 + 3.0 = 4.0: 3.9 hits, 4.1 is ignored.
/// EXPECT: D 19 / D 20 with no sound.
/// DETECTS: a hard-coded 3.0 reach ignoring the attribute.
async fn interaction_range(b: &Backend, off: f64) {
    let pos = [A_POS[0] + f64::from(0.6f32 / 2.0) + off, 64.0, 0.5];
    let f = arena(b, p(A_POS, YAW_POS_X, &[]), p(pos, YAW_NEG_X, &[]), None).await;
    op(
        b,
        &f.a,
        &format!("attribute {NA} minecraft:entity_interaction_range base set 1"),
        "The base value for attribute",
        "commands.attribute.base_value.set.success[",
    )
    .await;
    b.tick_bulk(2).await;
    let dist = eye_to_box(A_POS, EYE_STANDING, pos, HEIGHT_STANDING);
    let ev = hit(b, &f, f.d.entity()).await;
    if dist <= 4.0 {
        assert_health(&f.d, 19.0, &format!("range 1 + 3, distance {dist}"));
        f.a.assert_healthy();
    } else {
        assert_ignored(&f, &ev, &format!("range 1 + 3, distance {dist}"));
    }
}

/// VANILLA: `isWithinBounds(target.blockPosition())`: D at x 2.5 has block x
///   2. Border at its default centre (0, 0): size 5 → maxX 2.5 → 2 < 2.5 inside (hit);
///   size 4 → maxX 2.0 → outside (ignored), although A is inside.
/// EXPECT: size 5 → D 19; size 4 → D 20, no sound, no disconnect.
/// DETECTS: border check missing, or done on the exact position/box.
async fn world_border(b: &Backend, size: u32) {
    let f = arena(b, p(A_POS, YAW_POS_X, &[]), p(B_POS, YAW_NEG_X, &[]), None).await;
    // The centre is already (0, 0) (`WorldBorder.Settings.DEFAULT`); a
    // `worldborder center 0.0 0.0` would fail with "Nothing changed".
    op(
        b,
        &f.a,
        &format!("worldborder set {size}"),
        "Set the world border to",
        "commands.worldborder.set.immediate[",
    )
    .await;
    b.tick_bulk(2).await;
    let ev = hit(b, &f, f.d.entity()).await;
    if size == 5 {
        assert_health(&f.d, 19.0, "target block inside the border");
        f.a.assert_healthy();
    } else {
        assert_ignored(&f, &ev, "target block outside the border");
    }
}

/// VANILLA: a spectator target is found by `getEntityOrPart` and passes the
///   checks, but `Player.hurtServer` returns false (`abilities.invulnerable`)
///   → NODAMAGE.
/// EXPECT: D 20 and A hears exactly `[nodamage]`.
/// DETECTS: spectators taking melee damage, attacks on spectators dropped
///   before `Player.attack`.
async fn spectator_target(b: &Backend) {
    let f = arena(b, p(A_POS, YAW_POS_X, &[]), p(B_POS, YAW_NEG_X, &[]), None).await;
    match b {
        Backend::Stock(s) => s.gamemode("spectator", ND).await,
        Backend::SmolMc(s) => s.fixture_game_mode(&f.d, 3).await,
    }
    b.tick_bulk(2).await;
    let ev = hit(b, &f, f.d.entity()).await;
    assert_health(&f.d, 20.0, "spectator target");
    assert_eq!(
        attack_sounds(&ev),
        vec!["entity.player.attack.nodamage".to_string()]
    );
    f.a.assert_healthy();
}

/// D stands behind A so it cannot be hit by projectiles or sweeps.
async fn alone(b: &Backend, a_items: &[(usize, &str, i32)]) -> Arena {
    arena(
        b,
        p(A_POS, YAW_POS_X, a_items),
        p([-4.5, 64.0, 0.5], YAW_POS_X, &[]),
        None,
    )
    .await
}
fn added_id(ev: &[Event], kind: &str) -> Option<i32> {
    let want = vanilla::entity_type(kind);
    ev.iter().find_map(|e| match e.pkt {
        Cb::AddEntity { id, kind, .. } if kind == want => Some(id),
        _ => None,
    })
}

/// VANILLA: an arrow (`#redirectable_projectile` does not list it) is not
///   attackable → disconnect `invalid_entity_attacked`.
/// EXPECT: A fires an arrow into a wall 4 blocks ahead, attacks the stuck
///   arrow and is disconnected with that key.
/// DETECTS: arrows treated as attackable or silently ignored.
async fn arrow_target(b: &Backend) {
    let f = alone(b, &[(HOTBAR0, "bow", 1), (OFFHAND, "arrow", 1)]).await;
    for y in [64, 65] {
        b.set_block([4, y, 0], "stone", &[]).await;
    }
    b.tick_bulk(1).await;
    let m = f.a.mark();
    f.a.send_all(vec![
        out::use_item(0, 1, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(30).await;
    f.a.send_all(vec![
        out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(10).await;
    let ev = f.a.events_since(m);
    let arrow = added_id(&ev, "arrow")
        .unwrap_or_else(|| panic!("PRECONDITION: arrow fired:\n{}", quiet(&ev)));
    let at = f.a.st().entities.get(&arrow).map(|e| e.pos);
    // Precondition only: the arrow stopped at the wall (x 4) and is within
    // reach (eye-to-box well below 6), wherever exactly it embedded.
    assert!(
        at.is_some_and(|q| q[0] > 3.0 && q[0] < 5.0),
        "PRECONDITION: arrow stopped at the wall, at {at:?}"
    );
    f.a.send_all(atk(arrow));
    b.quiet().await;
    b.tick_bulk(3).await;
    assert_eq!(
        disconnect_key(&f.a).as_deref(),
        Some("multiplayer.disconnect.invalid_entity_attacked"),
        "events:\n{}",
        tail(&f.a, 10)
    );
}

/// VANILLA: attacking an `ExperienceOrb` → disconnect `invalid_entity_attacked`.
/// EXPECT: A is disconnected with that key.
/// DETECTS: orbs treated as attackable or silently ignored.
async fn xp_orb_target(b: &Backend) {
    let f = alone(b, &[]).await;
    let m = f.a.mark();
    op(
        b,
        &f.a,
        "summon minecraft:experience_orb 2.5 64 0.5 {Value:1}",
        "Summoned new",
        "commands.summon.success[",
    )
    .await;
    b.tick_bulk(1).await;
    let ev = f.a.events_since(m);
    let orb = added_id(&ev, "experience_orb")
        .unwrap_or_else(|| panic!("PRECONDITION: orb added:\n{}", quiet(&ev)));
    f.a.send_all(atk(orb));
    b.quiet().await;
    b.tick_bulk(3).await;
    assert_eq!(
        disconnect_key(&f.a).as_deref(),
        Some("multiplayer.disconnect.invalid_entity_attacked"),
        "events:\n{}",
        tail(&f.a, 10)
    );
}

/// VANILLA: `Interaction.skipAttackInteraction` returns `!response`:
///   response false → `cannotAttack` → nothing (no sound); response true →
///   `hurtOrSimulate` → `Interaction.hurtServer` false → NODAMAGE.
/// EXPECT: response 0b: no attack sound, no disconnect; response 1b:
///   exactly `[nodamage]`, no disconnect.
/// DETECTS: interaction entities kicking the player, or the response flag
///   ignored.
async fn interaction_target(b: &Backend, response: bool) {
    let f = alone(b, &[]).await;
    let m = f.a.mark();
    let nbt = if response {
        "{width:1f,height:1f,response:1b}"
    } else {
        "{width:1f,height:1f,response:0b}"
    };
    op(
        b,
        &f.a,
        &format!("summon minecraft:interaction 2.5 64 0.5 {nbt}"),
        "Summoned new",
        "commands.summon.success[",
    )
    .await;
    b.tick_bulk(1).await;
    let ev = f.a.events_since(m);
    let id = added_id(&ev, "interaction")
        .unwrap_or_else(|| panic!("PRECONDITION: interaction added:\n{}", quiet(&ev)));
    let ev = hit(b, &f, id).await;
    let want: Vec<String> = if response {
        vec!["entity.player.attack.nodamage".into()]
    } else {
        vec![]
    };
    assert_eq!(
        attack_sounds(&ev),
        want,
        "attack sounds for response {response}"
    );
    assert_eq!(
        disconnect_key(&f.a),
        None,
        "interaction entities are valid attack targets"
    );
    f.a.assert_healthy();
}

/// VANILLA: `doSweepAttack` skips `ArmorStand.isMarker()`; a normal armor
///   stand bystander is hurt by the sweep: first hit → `broadcastEntityEvent(32)`
///   (`ArmorStand.hurtServer`, CAN_BREAK_ARMOR_STAND damage, survival `mayBuild`).
/// EXPECT: plain stand → A receives EntityEvent(stand, 32); marker stand →
///   none. The sweep happens in both (sweep sound).
/// DETECTS: marker stands swept, armor stands excluded from sweeps.
async fn armor_stand_bystander(b: &Backend, marker: bool) {
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(HOTBAR0, "diamond_sword", 1)]),
        p(B_POS, YAW_NEG_X, &[]),
        None,
    )
    .await;
    let m = f.a.mark();
    let nbt = if marker { "{Marker:1b}" } else { "{}" };
    op(
        b,
        &f.a,
        &format!("summon minecraft:armor_stand 2.5 64 1.5 {nbt}"),
        "Summoned new",
        "commands.summon.success[",
    )
    .await;
    b.tick_bulk(10).await;
    let ev = f.a.events_since(m);
    let stand = added_id(&ev, "armor_stand")
        .unwrap_or_else(|| panic!("PRECONDITION: armor stand added:\n{}", quiet(&ev)));
    let ev = hit(b, &f, f.d.entity()).await;
    assert_health(&f.d, 13.0, "target");
    assert_eq!(
        attack_sounds(&ev),
        vec!["entity.player.attack.sweep".to_string()],
        "PRECONDITION: a real sweep"
    );
    let hits = entity_events(&ev, stand)
        .into_iter()
        .filter(|&e| e == 32)
        .count();
    assert_eq!(
        hits,
        usize::from(!marker),
        "armor stand hit events (marker {marker}):\n{}",
        quiet(&ev)
    );
}

/// VANILLA: a mob removed after death (`LivingEntity.tickDeath`, 20 ticks)
///   is no longer found (`getEntityOrPart` → null) → silently ignored.
/// EXPECT: attacking the removed sheep's id: no sound, no disconnect.
/// DETECTS: stale ids kicking the player or reaching `Player.attack`.
async fn removed_target(b: &Backend) {
    let f = alone(b, &[(HOTBAR0, "diamond_sword", 1)]).await;
    let sheep = b.summon_mob(&f.a, "sheep", [2.5, 64.0, 0.5]).await;
    b.tick_bulk(1).await;
    unfreeze(b).await;
    exact(
        b,
        vec![
            S::Send(&f.a, atk(sheep)),
            S::Ticks(12),
            S::Send(&f.a, atk(sheep)),
            S::Ticks(30),
        ],
    )
    .await;
    b.freeze().await;
    b.tick_bulk(1).await;
    let removed =
        f.a.st()
            .events
            .iter()
            .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&sheep)));
    assert!(
        removed,
        "PRECONDITION: sheep killed and removed:\n{}",
        tail(&f.a, 20)
    );
    let ev = hit(b, &f, sheep).await;
    assert!(
        attack_sounds(&ev).is_empty(),
        "removed entity: no attack sounds, got {:?}",
        attack_sounds(&ev)
    );
    assert_eq!(disconnect_key(&f.a), None, "no disconnect for a removed id");
    f.a.assert_healthy();
}

dual_cases! {
    reach_exactly_6_hits: reach_boundary(false);
    reach_one_ulp_over_6_ignored: reach_boundary(true);
    diagonal_reach_5_94_hits: reach_diagonal(4.2);
    diagonal_reach_6_01_ignored: reach_diagonal(4.25);
    standing_eye_reaches_platform: crouch_reach(false);
    crouching_eye_out_of_reach: crouch_reach(true);
    interaction_range_1_reach_3_9_hits: interaction_range(3.9);
    interaction_range_1_reach_4_1_ignored: interaction_range(4.1);
    border_size_5_target_block_inside_hit: world_border(5);
    border_size_4_target_block_outside_ignored: world_border(4);
    spectator_target_nodamage: spectator_target();
    attacking_stuck_arrow_disconnects: arrow_target();
    attacking_experience_orb_disconnects: xp_orb_target();
    interaction_without_response_is_silent: interaction_target(false);
    interaction_with_response_plays_nodamage: interaction_target(true);
    armor_stand_bystander_is_swept: armor_stand_bystander(false);
    marker_armor_stand_not_swept: armor_stand_bystander(true);
    removed_mob_id_ignored: removed_target();
}
