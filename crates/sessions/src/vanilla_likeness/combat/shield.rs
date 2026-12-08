//! Shield blocking.
//!
//! VANILLA: `Items.SHIELD`: durability 336, `BlocksAttacks(blockDelaySeconds
//! 0.25, disableCooldownScale 1.0, [DamageReduction(90°, any type, base 0,
//! factor 1)], ItemDamageFunction(threshold 3, base 1, factor 1), bypassedBy
//! #bypasses_shield, block sound item.shield.block, disable sound
//! item.shield.break)`.
//! - `Item.use`: BLOCKS_ATTACKS → `startUsingItem(hand)` (use duration 72000);
//!   `LivingEntity.getItemBlockingWith`: blocking once
//!   `useDuration - useItemRemaining >= blockDelayTicks()` = round(0.25·20) = 5.
//! - `LivingEntity.applyItemBlocking`: angle = acos(dot(view(yHeadRot),
//!   normalize(horizontal(source - self)))); `DamageReduction.resolve`:
//!   blocked if angle <= 90°·π/180 → min(dealt, 0 + 1·dealt) = everything.
//!   `hurtBlockingItem`: damage ≥ 3 → `floor(1 + dealt)` shield durability.
//!   `blockUsingItem` → `Player.blockUsingItem`: attacker's
//!   `getSecondsToDisableBlocking()` (Weapon.disableBlockingForSeconds: axes 5)
//!   → `BlocksAttacks.disable`: `addCooldown(shield, round(5·1·20) = 100)`
//!   (`ServerItemCooldowns` sends ClientboundCooldownPacket("minecraft:shield", 100)),
//!   `stopUsingItem`, item.shield.break (volume 0.8).
//! - `hurtServer` with `blocked`: `blocksAttacks.onBlocked` (item.shield.block,
//!   user's sound source, volume 1.0, pitch 0.8 + rand·0.4) instead of
//!   `broadcastDamageEvent`; no knockback when fully blocked; returns
//!   `!blocked || damage > 0` = false → attacker plays PLAYER_ATTACK_NODAMAGE.
use super::*;

/// B raises a shield in the off hand (ServerboundUseItem hand 1) facing `yaw`
/// and keeps it up for `ticks` ticks.
async fn raise(f: &Fight, yaw: f32, ticks: u64) {
    if yaw != YAW_NEG_X {
        f.b.send(out::move_rot(yaw, 0.0, true));
        f.s.tick(1).await;
    }
    f.b.send(out::use_item(1, 1, yaw, 0.0));
    f.s.tick(ticks).await;
}
async fn shield_duel(weapon: &str) -> Fight {
    duel(Some(weapon), &[(OFFHAND, "shield", 1)]).await
}

/// VANILLA: shield raised for 5 ticks, attacker in front → fully blocked.
/// EXPECT: B stays at 20.
/// DETECTS: shields not blocking, partial reduction.
#[tokio::test(start_paused = true)]
async fn shield_blocks_frontal_hit_after_delay() {
    let f = shield_duel("diamond_sword").await;
    raise(&f, YAW_NEG_X, 5).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 20.0, "frontal hit on a raised shield");
}

/// VANILLA: 4 ticks of use < blockDelayTicks 5 → not yet blocking.
/// EXPECT: B at 13.
/// DETECTS: instant blocking (pre-1.21.5 behaviour) or a longer delay.
#[tokio::test(start_paused = true)]
async fn shield_does_not_block_before_delay() {
    let f = shield_duel("diamond_sword").await;
    raise(&f, YAW_NEG_X, 4).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 13.0, "hit 4 ticks after raising the shield");
}

/// VANILLA: attacker behind the victim: angle π > 90° → not blocked.
/// EXPECT: B at 13.
/// DETECTS: omnidirectional shields.
#[tokio::test(start_paused = true)]
async fn shield_does_not_block_from_behind() {
    let f = shield_duel("diamond_sword").await;
    raise(&f, YAW_POS_X, 10).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 13.0, "hit from behind a raised shield");
}

/// VANILLA: `onBlocked`: item.shield.block at B (PLAYERS for a player user),
///   volume 1.0, pitch in [0.8, 1.2).
/// EXPECT: A hears exactly one shield block sound with those properties.
/// DETECTS: missing/wrong block feedback.
#[tokio::test(start_paused = true)]
async fn shield_block_sound() {
    let f = shield_duel("diamond_sword").await;
    raise(&f, YAW_NEG_X, 5).await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    let s: Vec<_> = sounds(&f.a.events_since(m))
        .into_iter()
        .filter(|s| s.name == "item.shield.block")
        .collect();
    assert_eq!(s.len(), 1, "one shield block sound; got {s:?}");
    assert_eq!(
        (s[0].source, s[0].pos, s[0].volume),
        (SRC_PLAYERS, sound_pos(B_POS), 1.0),
        "block sound properties {s:?}"
    );
    assert!(
        (0.8..1.2).contains(&s[0].pitch),
        "pitch 0.8 + nextFloat()*0.4: {}",
        s[0].pitch
    );
}

/// VANILLA: a fully blocked hit replaces `broadcastDamageEvent` with the block
///   sound and skips knockback.
/// EXPECT: no DamageEvent and no SetEntityMotion for B.
/// DETECTS: hurt animation/knockback through a shield.
#[tokio::test(start_paused = true)]
async fn shield_block_has_no_damage_event_or_knockback() {
    let f = shield_duel("diamond_sword").await;
    raise(&f, YAW_NEG_X, 5).await;
    let m = f.b.mark();
    f.a_hits(f.b.entity()).await;
    let ev = f.b.events_since(m);
    assert!(
        damage_events(&ev, f.b.entity()).is_empty(),
        "no DamageEvent when blocked:\n{}",
        quiet(&ev)
    );
    assert!(
        motions(&ev, f.b.entity()).is_empty(),
        "no knockback when fully blocked:\n{}",
        quiet(&ev)
    );
}

/// VANILLA: `hurtServer` returns false for a fully blocked hit, so
///   `Player.attack` plays PLAYER_ATTACK_NODAMAGE.
/// EXPECT: A hears `entity.player.attack.nodamage`.
/// DETECTS: strong/sweep feedback on blocked hits.
#[tokio::test(start_paused = true)]
async fn shield_block_attacker_hears_nodamage() {
    let f = shield_duel("diamond_sword").await;
    raise(&f, YAW_NEG_X, 5).await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    let n = sound_names(&f.a.events_since(m));
    assert!(
        n.contains(&"entity.player.attack.nodamage".to_string()),
        "sounds {n:?}"
    );
}

/// VANILLA: `ItemDamageFunction(3, 1, 1).apply(7)` = floor(1 + 7) = 8.
/// EXPECT: the off-hand shield carries damage 8.
/// DETECTS: no shield wear, 1 per block.
#[tokio::test(start_paused = true)]
async fn shield_durability_from_blocked_damage() {
    let f = shield_duel("diamond_sword").await;
    raise(&f, YAW_NEG_X, 5).await;
    f.a_hits(f.b.entity()).await;
    f.s.tick(1).await;
    assert_eq!(
        slot_damage(&f.b, OFFHAND),
        Some(8),
        "shield after blocking 7 damage: {}",
        slot_show(&f.b, OFFHAND)
    );
}

/// VANILLA: blocked damage 1.0 < threshold 3 → no shield wear.
/// EXPECT: the shield stays undamaged after blocking a punch.
/// DETECTS: wear below the threshold.
#[tokio::test(start_paused = true)]
async fn shield_no_durability_below_threshold() {
    let f = duel(None, &[(OFFHAND, "shield", 1)]).await;
    raise(&f, YAW_NEG_X, 5).await;
    f.a_hits(f.b.entity()).await;
    f.s.tick(1).await;
    assert_eq!(
        slot_damage(&f.b, OFFHAND),
        Some(0),
        "shield after blocking 1 damage: {}",
        slot_show(&f.b, OFFHAND)
    );
}

/// VANILLA: axe (Weapon disable 5 s) → ClientboundCooldownPacket
///   ("minecraft:shield", 100) to the blocker.
/// EXPECT: B receives exactly that cooldown.
/// DETECTS: missing shield disabling, wrong duration or group.
#[tokio::test(start_paused = true)]
async fn axe_disables_shield_for_100_ticks() {
    let f = shield_duel("diamond_axe").await;
    raise(&f, YAW_NEG_X, 5).await;
    let m = f.b.mark();
    f.a_hits(f.b.entity()).await;
    let cd: Vec<_> =
        f.b.events_since(m)
            .iter()
            .filter_map(|e| match &e.pkt {
                Cb::Cooldown { group, ticks } => Some((group.clone(), *ticks)),
                _ => None,
            })
            .collect();
    assert_eq!(
        cd,
        vec![("minecraft:shield".to_string(), 100)],
        "shield cooldown after an axe hit"
    );
}

/// VANILLA: `BlocksAttacks.disable` plays item.shield.break at the user,
///   volume 0.8, pitch in [0.8, 1.2).
/// EXPECT: A hears it once with those properties.
/// DETECTS: missing disable feedback.
#[tokio::test(start_paused = true)]
async fn axe_disable_plays_shield_break_sound() {
    let f = shield_duel("diamond_axe").await;
    raise(&f, YAW_NEG_X, 5).await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    let s: Vec<_> = sounds(&f.a.events_since(m))
        .into_iter()
        .filter(|s| s.name == "item.shield.break")
        .collect();
    assert_eq!(s.len(), 1, "one shield break sound; got {s:?}");
    assert_eq!(
        (s[0].source, s[0].pos, s[0].volume),
        (SRC_PLAYERS, sound_pos(B_POS), 0.8)
    );
    assert!((0.8..1.2).contains(&s[0].pitch), "pitch {}", s[0].pitch);
}

/// VANILLA: the axe hit itself is still fully blocked (disabling happens in
///   `blockUsingItem`, after the reduction).
/// EXPECT: B stays at 20.
/// DETECTS: axes piercing shields.
#[tokio::test(start_paused = true)]
async fn axe_hit_on_shield_is_still_blocked() {
    let f = shield_duel("diamond_axe").await;
    raise(&f, YAW_NEG_X, 5).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 20.0, "axe hit on a raised shield");
}

/// VANILLA: swords have `Weapon(1)` (disable 0 s) → no cooldown.
/// EXPECT: no Cooldown packet for B.
/// DETECTS: every weapon disabling shields.
#[tokio::test(start_paused = true)]
async fn sword_does_not_disable_shield() {
    let f = shield_duel("diamond_sword").await;
    raise(&f, YAW_NEG_X, 5).await;
    let m = f.b.mark();
    f.a_hits(f.b.entity()).await;
    let n =
        f.b.events_since(m)
            .iter()
            .filter(|e| matches!(e.pkt, Cb::Cooldown { .. }))
            .count();
    assert_eq!(n, 0, "no cooldown after a sword hit");
}

/// VANILLA: after the axe disables the shield, B is no longer blocking; the
///   blocked hit set lastHurt = 0 (damage after blocking), so a second
///   attacker's sword 2 ticks later (cooldown 18 > 10, 7 > 0) deals 7.
/// EXPECT: B at 13.
/// DETECTS: shield still blocking after disable, or the blocked hit
///   granting a full invulnerability window.
#[tokio::test(start_paused = true)]
async fn hit_after_shield_disabled_deals_damage() {
    let f = fight_with(
        Spec::survival(),
        at(A_POS, YAW_POS_X, &[(HOTBAR0, "diamond_axe", 1)]),
        at(B_POS, YAW_NEG_X, &[(OFFHAND, "shield", 1)]),
        Some(at(
            [4.5, 64.0, 0.5],
            YAW_NEG_X,
            &[(HOTBAR0, "diamond_sword", 1)],
        )),
    )
    .await;
    raise(&f, YAW_NEG_X, 5).await;
    f.a_hits(f.b.entity()).await;
    f.c().send(out::attack(f.b.entity()));
    f.s.tick(2).await;
    assert_health(&f.b, 13.0, "sword hit after an axe disabled the shield");
}

/// VANILLA: `startUsingItem(OFF_HAND)` sets living-entity flags bit 0
///   (using) and bit 1 (off hand): DATA_LIVING_ENTITY_FLAGS (index 8) = 3,
///   broadcast to trackers.
/// EXPECT: A sees B's index-8 byte = 3 after B raises the shield.
/// DETECTS: observers never seeing the raised shield.
#[tokio::test(start_paused = true)]
async fn raised_shield_visible_to_observers() {
    let f = shield_duel("diamond_sword").await;
    raise(&f, YAW_NEG_X, 2).await;
    let meta =
        f.a.st()
            .entities
            .get(&f.b.entity())
            .and_then(|e| e.meta.get(&8).cloned());
    assert_eq!(
        meta,
        Some(MetaValue::Byte(3)),
        "B's living flags as seen by A"
    );
}
