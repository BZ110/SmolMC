//! Attack packet validation and who may hurt whom.
//!
//! VANILLA: `ServerGamePacketListenerImpl.handleAttack`:
//! `hasClientLoaded() && !isSpectator()`; target = `getEntityOrPart(id)`,
//! null → ignored; `isWithinAttackRange(mainHand, targetBox, 3.0)`:
//! `AttackRange.defaultFor` = (min 0, max ENTITY_INTERACTION_RANGE (3.0;
//! creative +2.0 modifier → 5.0), margin 0): eye-to-box distance must be ≤
//! max + 3.0 → 6.0 survival, 8.0 creative; out of range → silently ignored.
//! Then ItemEntity / ExperienceOrb / the player itself / unattackable arrows
//! → `disconnect(translatable("multiplayer.disconnect.invalid_entity_attacked"))`.
//! `ServerPlayer.hurtServer`: attacker player and `!canHarmPlayer` (PvP off)
//! → false; `Player.hurtServer`: `abilities.invulnerable` (creative) → false;
//! a false result makes `Player.attack` play PLAYER_ATTACK_NODAMAGE.
use super::*;

fn disconnect_key(c: &Client) -> Option<String> {
    c.st().events.iter().find_map(|e| match &e.pkt {
        Cb::Disconnect { reason } => Some(reason.translate_key().unwrap_or("<literal>").to_owned()),
        _ => None,
    })
}

/// VANILLA: attacking oneself → disconnect `multiplayer.disconnect.invalid_entity_attacked`.
/// EXPECT: A receives a Disconnect with that translation key.
/// DETECTS: self-attacks silently ignored (vanilla kicks).
#[tokio::test(start_paused = true)]
async fn attacking_self_disconnects() {
    let f = duel(None, &[]).await;
    f.a.send(out::attack(f.a.entity()));
    f.s.tick(3).await;
    assert_eq!(
        disconnect_key(&f.a).as_deref(),
        Some("multiplayer.disconnect.invalid_entity_attacked"),
        "events:\n{}",
        tail(&f.a, 10)
    );
}

/// VANILLA: attacking oneself deals no damage (handled before `attack`).
/// EXPECT: A's health stays 20.
/// DETECTS: self-damage via attack packets.
#[tokio::test(start_paused = true)]
async fn attacking_self_deals_no_damage() {
    let f = duel(None, &[]).await;
    f.a.send(out::attack(f.a.entity()));
    f.s.tick(3).await;
    assert_health(&f.a, 20.0, "self attack");
}

/// VANILLA: unknown entity id → `target == null` → nothing happens.
/// EXPECT: no disconnect, no sound, no damage anywhere.
/// DETECTS: kicks or errors on stale ids.
#[tokio::test(start_paused = true)]
async fn attacking_unknown_entity_is_ignored() {
    let f = duel(None, &[]).await;
    let m = f.a.mark();
    f.a_hits(987_654_321).await;
    f.s.tick(2).await;
    let ev = f.a.events_since(m);
    assert!(
        sounds(&ev).is_empty(),
        "no sounds for an unknown target: {:?}",
        sound_names(&ev)
    );
    assert_health(&f.b, 20.0, "bystander B");
    f.a.assert_healthy();
}

/// VANILLA: attacking an ItemEntity → disconnect invalid_entity_attacked.
/// EXPECT: after dropping an item (PlayerAction DROP_ITEM) and attacking the
///   spawned item entity, A is disconnected with that key.
/// DETECTS: item entities treated as attackable or silently ignored.
#[tokio::test(start_paused = true)]
async fn attacking_item_entity_disconnects() {
    let f = duel(Some("dirt"), &[]).await;
    let m = f.a.mark();
    f.a.send(out::player_action(out::DROP_ITEM, [0, 0, 0], 0, 0));
    f.s.tick(2).await;
    let item = vanilla::entity_type("item");
    let id = f.a.events_since(m).iter().find_map(|e| match e.pkt {
        Cb::AddEntity { id, kind, .. } if kind == item => Some(id),
        _ => None,
    });
    let id = id.unwrap_or_else(|| {
        panic!(
            "precondition: dropped item entity not spawned:\n{}",
            quiet(&f.a.events_since(m))
        )
    });
    f.a.send(out::attack(id));
    f.s.tick(3).await;
    assert_eq!(
        disconnect_key(&f.a).as_deref(),
        Some("multiplayer.disconnect.invalid_entity_attacked"),
        "events:\n{}",
        tail(&f.a, 10)
    );
}

async fn at_distance(bx: f64, creative: bool) -> Fight {
    let f = fight_with(
        Spec::survival(),
        at(A_POS, YAW_POS_X, &[]),
        at([bx, 64.0, 0.5], YAW_NEG_X, &[]),
        None,
    )
    .await;
    if creative {
        f.s.fixture_game_mode(&f.a, 1).await;
        f.s.tick(2).await;
    }
    f
}

/// VANILLA: eye (0.5, 65.62, 0.5) to B's box at x 6.7 (min x 6.4): 5.9 ≤ 6.0.
/// EXPECT: hit lands (B at 19).
/// DETECTS: survival reach shorter than vanilla's 6.0 server limit.
#[tokio::test(start_paused = true)]
async fn survival_reach_5_9_hits() {
    let f = at_distance(6.7, false).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 19.0, "target 5.9 blocks from the eye");
}

/// VANILLA: 6.1 > 6.0 → ignored silently (no nodamage sound).
/// EXPECT: B at 20, A hears no attack sounds.
/// DETECTS: reach hacks accepted.
#[tokio::test(start_paused = true)]
async fn survival_reach_6_1_ignored() {
    let f = at_distance(6.9, false).await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 20.0, "target 6.1 blocks from the eye");
    let n: Vec<String> = sound_names(&f.a.events_since(m))
        .into_iter()
        .filter(|n| n.starts_with("entity.player.attack"))
        .collect();
    assert!(
        n.is_empty(),
        "out-of-range attacks are dropped before Player.attack: {n:?}"
    );
}

/// VANILLA: creative ENTITY_INTERACTION_RANGE 5.0 → limit 8.0: 7.5 hits.
/// EXPECT: B at 19.
/// DETECTS: creative reach not extended.
#[tokio::test(start_paused = true)]
async fn creative_reach_7_5_hits() {
    let f = at_distance(8.3, true).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 19.0, "creative attacker, target 7.5 blocks away");
}

/// VANILLA: creative limit 8.0: 8.1 is ignored.
/// EXPECT: B at 20.
/// DETECTS: unlimited creative reach.
#[tokio::test(start_paused = true)]
async fn creative_reach_8_1_ignored() {
    let f = at_distance(8.9, true).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 20.0, "creative attacker, target 8.1 blocks away");
}

/// VANILLA: creative attacker deals the same damage (no bonus).
/// EXPECT: diamond sword from creative → B at 13.
/// DETECTS: creative instant-kill or zero damage.
#[tokio::test(start_paused = true)]
async fn creative_attacker_normal_damage() {
    let f = duel(Some("diamond_sword"), &[]).await;
    f.s.fixture_game_mode(&f.a, 1).await;
    f.s.tick(2).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 13.0, "creative attacker");
}

/// VANILLA: creative attackers do not wear weapons (`hurtAndBreak` skips
///   players with infinite materials).
/// EXPECT: the sword in A's hotbar stays at damage 0.
/// DETECTS: creative durability loss.
#[tokio::test(start_paused = true)]
async fn creative_attacker_no_weapon_wear() {
    let f = duel(Some("diamond_sword"), &[]).await;
    f.s.fixture_game_mode(&f.a, 1).await;
    f.s.tick(2).await;
    f.a_hits(f.b.entity()).await;
    f.s.tick(1).await;
    assert_eq!(
        slot_damage(&f.a, HOTBAR0),
        Some(0),
        "sword: {}",
        slot_show(&f.a, HOTBAR0)
    );
}

/// VANILLA: creative victim: `abilities.invulnerable` → `Player.hurtServer`
///   false → attacker hears nodamage; no damage.
/// EXPECT: B at 20 and A hears entity.player.attack.nodamage.
/// DETECTS: creative players taking melee damage.
#[tokio::test(start_paused = true)]
async fn creative_victim_takes_no_damage() {
    let f = duel(Some("diamond_sword"), &[]).await;
    f.s.fixture_game_mode(&f.b, 1).await;
    f.s.tick(2).await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 20.0, "creative victim");
    assert!(
        has_sound(&f.a.events_since(m), "entity.player.attack.nodamage"),
        "sounds {:?}",
        sound_names(&f.a.events_since(m))
    );
}

/// VANILLA: spectators' attack packets are ignored (`!isSpectator()`).
/// EXPECT: B at 20.
/// DETECTS: spectators hurting players.
#[tokio::test(start_paused = true)]
async fn spectator_attack_ignored() {
    let f = duel(None, &[]).await;
    f.s.fixture_game_mode(&f.a, 3).await;
    f.s.tick(2).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 20.0, "spectator attacker");
}

/// VANILLA: adventure mode has no attack restriction (only block breaking).
/// EXPECT: B at 19 after an adventure-mode punch.
/// DETECTS: adventure players unable to fight.
#[tokio::test(start_paused = true)]
async fn adventure_attacker_can_hit() {
    let f = duel(None, &[]).await;
    f.s.fixture_game_mode(&f.a, 2).await;
    f.s.tick(2).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 19.0, "adventure attacker");
}

/// VANILLA: server.properties `pvp=false` → `isPvpAllowed` false →
///   `ServerPlayer.hurtServer` returns false → nodamage sound.
/// EXPECT: B at 20 and A hears nodamage.
/// DETECTS: PvP toggle ignored or attacks silently dropped.
#[tokio::test(start_paused = true)]
async fn pvp_disabled_no_damage_nodamage_sound() {
    let spec = Spec {
        pvp: false,
        ..Spec::survival()
    };
    let f = fight_with(
        spec,
        at(A_POS, YAW_POS_X, &[]),
        at(B_POS, YAW_NEG_X, &[]),
        None,
    )
    .await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 20.0, "pvp disabled");
    assert!(
        has_sound(&f.a.events_since(m), "entity.player.attack.nodamage"),
        "sounds {:?}",
        sound_names(&f.a.events_since(m))
    );
}

/// VANILLA: `handleAttack` does not check the attacker's facing; only the
///   distance from the eye to the target box.
/// EXPECT: A facing away (yaw 90, -x) still hits B at +x: B at 19.
/// DETECTS: server-side look-direction checks absent from vanilla.
#[tokio::test(start_paused = true)]
async fn attack_does_not_require_facing_target() {
    let f = fight_with(
        Spec::survival(),
        at(A_POS, YAW_NEG_X, &[]),
        at(B_POS, YAW_NEG_X, &[]),
        None,
    )
    .await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 19.0, "attacker facing away");
}

/// VANILLA: the reach check is the eye-to-box distance in 3D: B standing on
///   a stone block at y 69 (box y 70..71.8), A's eye at y 65.62: 4.38
///   vertical, 1.7 horizontal → 4.70 ≤ 6.0.
/// EXPECT: B at 19.
/// DETECTS: horizontal-only or feet-based reach.
#[tokio::test(start_paused = true)]
async fn reach_measured_from_eye_to_box() {
    let f = duel(None, &[]).await;
    f.s.fixture_block([2, 69, 0], "stone", &[]).await;
    // Step aside, rise beside the pillar, then step onto it (never through it).
    place(&f.b, [4.5, 64.0, 0.5], YAW_NEG_X, true);
    f.s.tick(1).await;
    place(&f.b, [4.5, 71.0, 0.5], YAW_NEG_X, false);
    f.s.tick(1).await;
    place(&f.b, [2.5, 70.0, 0.5], YAW_NEG_X, true);
    f.s.tick(1).await;
    place(&f.b, [2.5, 70.0, 0.5], YAW_NEG_X, true);
    f.s.tick(1).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 19.0, "target standing on a pillar above");
}
