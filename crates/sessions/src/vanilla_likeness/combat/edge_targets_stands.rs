//! Attacks on armor stands (Awaiting independent validation).
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/decoration/ArmorStand.java` `hurtServer`: removed → false;
//!   BYPASSES_INVULNERABILITY → kill, false; then only when
//!   `!isInvulnerableTo(source) && !invisible && !isMarker()`:
//!   IS_EXPLOSION → `brokenByAnything` + kill (no armor-stand item), false;
//!   IGNITES/BURNS tags (fire); otherwise the source must be in
//!   `#can_break_armor_stand` (player_attack via `#is_player_attack`,
//!   player_explosion) or `#always_kills_armor_stands` (arrow, trident,
//!   fireball, wither_skull, wind_charge). A player source needs
//!   `abilities.mayBuild` (adventure → false). `isCreativePlayer()` →
//!   `playBrokenSound` + `showBreakingParticles` + kill, true (no item).
//!   Otherwise `if (gameTime - lastHit > 5 && !shouldKill)`:
//!   `broadcastEntityEvent(32)` and `lastHit = gameTime`, true; else
//!   `brokenByPlayer` (pops an `armor_stand` item via `Block.popResource`,
//!   then `brokenByAnything`: `entity.armor_stand.break` 1.0/1.0, death loot
//!   (empty loot table `loot_table/entities/armor_stand.json`), equipment) +
//!   `showBreakingParticles` (BLOCK oak_planks, count 10) + kill, true.
//!   Every other path returns false. `lastHit` starts at 0.
//! - `ArmorStand.handleEntityEvent(32)`: the hit sound is played by the
//!   client only (`playLocalSound`); the server sends no sound for a wobble.
//! - `ArmorStand.skipAttackInteraction`: `!level.mayInteract(player, pos)`
//!   (spawn protection is 0 in the stock profile).
//! - `world/entity/player/Player.java` `attack`: a true `hurtOrSimulate`
//!   gives the normal visual effects (strong/weak/sweep/crit sounds) and
//!   `itemAttackInteraction` → `hurtEnemy` on the stand (a LivingEntity), so
//!   a sword wears; false gives PLAYER_ATTACK_NODAMAGE. `canCriticalAttack`
//!   accepts the stand (`instanceof LivingEntity`) and `crit` sends
//!   `ClientboundAnimatePacket(stand, CRITICAL_HIT = 1)` (`ServerPlayer.crit`).
//! - `world/entity/Entity.java` `isInvulnerableToBase`: `Invulnerable` is
//!   ignored for a creative player's source (`isCreativePlayer`).
//! TIMING: `lastHit` uses the level game time, which advances only while the
//!   level runs normally (`ServerLevel.tick` → `tickTime` under
//!   `runsNormally()`), so the timed rows unfreeze stock and use the exact
//!   driver: `S::Ticks(k)` between two attacks is a game-time difference of k.
use super::edge_melee_support::*;
use super::edge_targets_support::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const STAND: [f64; 3] = [2.5, 64.0, 0.5];
const STRONG: &str = "entity.player.attack.strong";
const WEAK: &str = "entity.player.attack.weak";
const NODAMAGE: &str = "entity.player.attack.nodamage";
const BREAK: &str = "entity.armor_stand.break";

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}
fn assert_broken(ev: &[Event], stand: i32, drop: bool, what: &str) {
    assert!(
        removed(ev, stand),
        "{what}: RemoveEntities(stand) expected:\n{}",
        quiet(ev)
    );
    assert_eq!(sound_count(ev, BREAK), 1, "{what}: exactly one {BREAK}");
    let planks = vanilla::default_state("oak_planks");
    assert_eq!(
        particles(ev, "block"),
        vec![(10, Some(planks))],
        "{what}: showBreakingParticles = BLOCK(oak_planks) × 10"
    );
    let want: Vec<String> = if drop {
        vec!["armor_stand x1".to_string()]
    } else {
        vec![]
    };
    assert_eq!(dropped(ev), want, "{what}: dropped items");
}
fn assert_intact(ev: &[Event], stand: i32, what: &str) {
    assert!(
        !removed(ev, stand),
        "{what}: stand must stay:\n{}",
        quiet(ev)
    );
    assert_eq!(sound_count(ev, BREAK), 0, "{what}: no break sound");
    assert!(
        dropped(ev).is_empty(),
        "{what}: no drops, got {:?}",
        dropped(ev)
    );
}

/// VANILLA: survival fist, first hit: `gameTime - 0 > 5` → EntityEvent 32,
///   `lastHit = gameTime`, returns true → `[strong]`. No DamageEvent
///   (`LivingEntity.hurtServer` is never reached) and no server hit sound.
/// EXPECT: entity events of the stand exactly [32]; sounds `[strong]`; no
///   `entity.armor_stand.hit` packet; stand kept, no drop, no DamageEvent.
/// DETECTS: armor stands broken by one punch, treated as ordinary mobs
///   (DamageEvent, health loss), or ignored.
async fn first_punch(b: &Backend) {
    let f = solo(b, &[]).await;
    let (stand, _) = summon(b, &f.a, "armor_stand", STAND, "{}").await;
    let ev = hit(b, &f.a, stand).await;
    assert_eq!(entity_events(&ev, stand), vec![32], "wobble event");
    assert_eq!(attack_sounds(&ev), s(&[STRONG]));
    assert_eq!(
        sound_count(&ev, "entity.armor_stand.hit"),
        0,
        "the hit sound is client-local"
    );
    assert!(
        damage_events(&ev, stand).is_empty(),
        "no DamageEvent for an armor stand hit"
    );
    assert_intact(&ev, stand, "first punch");
    f.a.assert_healthy();
}

/// VANILLA: two survival punches `gap` game ticks apart. The second breaks
///   when `gap <= 5` (`gameTime - lastHit > 5` false), otherwise it wobbles
///   again. Fist strength at the second hit: gap 1 → scale
///   clamp((1 + 0.5) / 5) = 0.3 (weak), gap ≥ 5 → 1.0 (strong).
/// EXPECT: gap 1 and 5: one event 32, then removal, one break sound,
///   BLOCK(oak_planks)×10, one `armor_stand` item; sounds [strong, weak] /
///   [strong, strong]. gap 6: events [32, 32], no removal, no drop.
/// DETECTS: off-by-one in the 5-tick window, wall-clock timing, per-hit
///   breaking, missing item/particles.
async fn second_punch(b: &Backend, gap: u64) {
    let f = solo(b, &[]).await;
    let (stand, _) = summon(b, &f.a, "armor_stand", STAND, "{}").await;
    let m = f.a.mark();
    unfreeze(b).await;
    exact(
        b,
        vec![
            S::Send(&f.a, atk(stand)),
            S::Ticks(gap),
            S::Send(&f.a, atk(stand)),
            S::Ticks(3),
        ],
    )
    .await;
    b.freeze().await;
    b.tick_bulk(1).await;
    let ev = f.a.events_since(m);
    let second = if gap >= 5 { STRONG } else { WEAK };
    assert_eq!(
        attack_sounds(&ev),
        s(&[STRONG, second]),
        "attack sounds (gap {gap})"
    );
    if gap <= 5 {
        assert_eq!(
            entity_events(&ev, stand),
            vec![32],
            "one wobble before the break (gap {gap})"
        );
        assert_broken(&ev, stand, true, &format!("second punch {gap} ticks later"));
    } else {
        assert_eq!(
            entity_events(&ev, stand),
            vec![32, 32],
            "second wobble (gap {gap})"
        );
        assert_intact(&ev, stand, &format!("second punch {gap} ticks later"));
    }
    f.a.assert_healthy();
}

/// VANILLA: a creative player's attack (`isCreativePlayer`) breaks the stand
///   at once: break sound, particles, kill, no `armor_stand` item, no event
///   32; `hurtServer` true → `[strong]`. `Invulnerable:1b` does not protect
///   it (`isInvulnerableToBase` exempts creative sources).
/// EXPECT: removal, one break sound, BLOCK(oak_planks)×10, no drop, no
///   event 32, sounds `[strong]` — for both the plain and the invulnerable
///   stand.
/// DETECTS: creative breaking that drops the item, needs two hits, or is
///   blocked by Invulnerable.
async fn creative_break(b: &Backend, nbt: &str) {
    let f = solo(b, &[]).await;
    mode(b, &f.a, NA, "creative").await;
    let (stand, _) = summon(b, &f.a, "armor_stand", STAND, nbt).await;
    let ev = hit(b, &f.a, stand).await;
    assert_eq!(attack_sounds(&ev), s(&[STRONG]));
    assert!(
        entity_events(&ev, stand).is_empty(),
        "no wobble in creative"
    );
    assert_broken(&ev, stand, false, &format!("creative hit on {nbt}"));
    f.a.assert_healthy();
}

/// VANILLA: every `hurtServer` path that returns false → NODAMAGE:
///   `Invisible:1b` (the `invisible` field), `Marker:1b`, `Invulnerable:1b`
///   against a survival player, and an adventure-mode attacker
///   (`mayBuild` false).
/// EXPECT: sounds exactly `[nodamage]`; no event 32, no removal, no drop.
/// DETECTS: invisible/marker/invulnerable stands broken, adventure players
///   breaking stands, attacks on them dropped before `Player.attack`.
async fn refused(b: &Backend, nbt: &str, adventure: bool) {
    let f = solo(b, &[]).await;
    if adventure {
        mode(b, &f.a, NA, "adventure").await;
    }
    let (stand, _) = summon(b, &f.a, "armor_stand", STAND, nbt).await;
    let ev = hit(b, &f.a, stand).await;
    let what = format!("stand {nbt}, adventure {adventure}");
    assert_eq!(attack_sounds(&ev), s(&[NODAMAGE]), "{what}");
    assert!(entity_events(&ev, stand).is_empty(), "{what}: no wobble");
    assert_intact(&ev, stand, &what);
    f.a.assert_healthy();
}

/// VANILLA: a diamond sword's first hit wobbles the stand (true) → full
///   strength, on ground, no movement → sweep (`[sweep]`), and
///   `itemAttackInteraction` → `ItemStack.hurtEnemy(stand)` → the sword
///   (`Weapon` itemDamagePerAttack 1) takes 1 damage.
/// EXPECT: event [32]; sounds `[sweep]`; sword damage 1.
/// DETECTS: no wear against armor stands (treated as non-living), no sweep.
async fn sword_wobble_wears(b: &Backend) {
    let f = solo(b, &[(HOTBAR0, "diamond_sword", 1)]).await;
    let (stand, _) = summon(b, &f.a, "armor_stand", STAND, "{}").await;
    let ev = hit(b, &f.a, stand).await;
    assert_eq!(entity_events(&ev, stand), vec![32]);
    assert_eq!(attack_sounds(&ev), s(&["entity.player.attack.sweep"]));
    b.refresh_inventory(&f.a).await;
    assert_eq!(
        slot_damage(&f.a, HOTBAR0),
        Some(1),
        "sword wear: {}",
        slot_show(&f.a, HOTBAR0)
    );
    f.a.assert_healthy();
}

/// VANILLA: falling full-strength fist hit (fall distance 0.5 from the
///   move packet, `onGround` false): `canCriticalAttack` holds because the
///   stand is a LivingEntity → PLAYER_ATTACK_CRIT and
///   `Animate(stand, CRITICAL_HIT = 1)`; the stand wobbles (event 32).
/// EXPECT: sounds `[crit]`; one Animate action CRITICAL_HIT (1) for the stand; event [32].
/// DETECTS: armor stands excluded from crits (they are living entities).
async fn crit_on_stand(b: &Backend) {
    let f = solo(b, &[]).await;
    let (stand, _) = summon(b, &f.a, "armor_stand", STAND, "{}").await;
    let m = f.a.mark();
    exact(
        b,
        vec![
            S::Send(&f.a, mv(&f.a, [0.5, 65.0, 0.5], YAW_POS_X, false)),
            S::Ticks(1),
            S::Send(
                &f.a,
                vec![
                    out::move_pos_rot([0.5, 64.5, 0.5], YAW_POS_X, 0.0, false),
                    out::attack(stand),
                    out::client_tick_end(),
                ],
            ),
            S::Ticks(2),
        ],
    )
    .await;
    let ev = f.a.events_since(m);
    assert_eq!(attack_sounds(&ev), s(&["entity.player.attack.crit"]));
    assert_eq!(
        animations(&ev, stand, CRIT_ANIM),
        1,
        "crit animation on the stand:\n{}",
        quiet(&ev)
    );
    assert_eq!(entity_events(&ev, stand), vec![32]);
    f.a.assert_healthy();
}

/// VANILLA: an arrow (`#always_kills_armor_stands`) shot by a survival
///   player: `shouldKill` → the wobble branch is skipped → `brokenByPlayer`
///   at once (armor_stand item, break sound, particles).
/// EXPECT: removal, one break sound, BLOCK(oak_planks)×10, one
///   `armor_stand` item, no event 32.
/// DETECTS: arrows only wobbling stands, or breaking them without the item.
async fn arrow_breaks(b: &Backend) {
    let f = solo(b, &[(HOTBAR0, "bow", 1), (OFFHAND, "arrow", 1)]).await;
    let (stand, _) = summon(b, &f.a, "armor_stand", STAND, "{}").await;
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
    assert!(
        entity_events(&ev, stand).is_empty(),
        "an arrow never wobbles a stand"
    );
    assert_broken(&ev, stand, true, "arrow hit");
    f.a.assert_healthy();
}

/// VANILLA: an `explosion` (owner-less primed TNT, `fuse:0s` → explodes in
///   its first tick, `PrimedTnt.tick`) 2 blocks away: IS_EXPLOSION →
///   `brokenByAnything` (break sound, empty death loot, no equipment) + kill;
///   no `armor_stand` item and no breaking particles. TNT explosions affect
///   block-like entities (`ServerExplosion.shouldAffectBlocklikeEntities`:
///   mob griefing on, source not a wind charge) and a visible stand does
///   not ignore them (`ArmorStand.ignoreExplosion`).
/// EXPECT: removal of the stand, one break sound, no `armor_stand` item.
/// LIMITS: the TNT and stand are 8 blocks from A (outside the radius-8
///   damage sphere of power 4 from A's feet), so A is untouched; block drops
///   from the crater are not checked.
/// DETECTS: explosions dropping the stand item or not breaking stands.
async fn explosion_breaks_without_item(b: &Backend) {
    let f = solo(b, &[]).await;
    let (stand, _) = summon(b, &f.a, "armor_stand", [8.5, 64.0, 0.5], "{}").await;
    let m = f.a.mark();
    summon(b, &f.a, "tnt", [8.5, 64.0, 2.5], "{fuse:0s}").await;
    b.tick_bulk(3).await;
    let ev = f.a.events_since(m);
    assert!(
        removed(&ev, stand),
        "stand removed by the explosion:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        sound_count(&ev, BREAK),
        1,
        "brokenByAnything plays the break sound"
    );
    assert!(
        !dropped(&ev).iter().any(|d| d.starts_with("armor_stand")),
        "no armor_stand item from an explosion: {:?}",
        dropped(&ev)
    );
    f.a.assert_healthy();
}

/// VANILLA: a stand inside soul fire (on soul sand, so the fire never burns
///   out). Per tick, in this order:
///   1. `Entity.baseTick`: if fire ticks > 0 and `fireTicks % 20 == 0` →
///      `hurtServer(on_fire, 1)` → `#burns_armor_stands` and health > 0.5 →
///      `causeDamage(4.0)`; then fire ticks − 1.
///   2. `LivingEntity.aiStep` → `applyEffectsFromBlocks` →
///      `BaseFireBlock.entityInside`: FIRE_IGNITE (`fireIgnite`: ticks ≥ 0 →
///      `igniteForSeconds(8)` = `igniteForTicks(160)`, raising them back to
///      160), then `hurt(in_fire)` → `#ignites_armor_stands`, on fire →
///      `causeDamage(0.15)`.
///   A summoned stand starts at 0 fire ticks (`Entity.load`: `Fire` absent →
///   0), so its first tick in the fire only ignites (→ 160) and takes 0.15;
///   every later tick starts at 160 (160 % 20 == 0) and takes 4.0 + 0.15.
///   `causeDamage`: health − dmg ≤ 0.5 → `brokenByAnything` (break sound,
///   no `armor_stand` item) + kill. None of these paths sends event 32.
///   Health (f32): 20 → 19.85 → 15.7 → 11.55 → 7.4 → 3.25, then the 4.0 of
///   the sixth tick gives −0.75 ≤ 0.5 → broken.
/// EXPECT: within 200 ticks: removal, one break sound, no `armor_stand`
///   item, no event 32; every health update (DATA_HEALTH_ID 9) is one of
///   the post-tick values above (exact f32 arithmetic), in order, and the
///   last one is 3.25 (sent by the break tick's `sendChanges`, which runs
///   before the entity ticks).
/// LIMITS: entity data is sent once per tick, but the first post-summon
///   values can share one update with the next tick, so a value may be
///   skipped; the order and the exact values cannot.
/// DETECTS: stands immune to fire, fire treated as a player hit (wobble /
///   item), a missing per-tick `on_fire` hurt (fire ticks re-raised to a
///   multiple of 20), wrong amounts, breaking at the wrong threshold.
async fn fire_burns(b: &Backend) {
    let f = solo(b, &[]).await;
    b.set_block([2, 63, 0], "soul_sand", &[]).await;
    b.set_block([2, 64, 0], "soul_fire", &[]).await;
    b.tick_bulk(1).await;
    let (stand, _) = summon(b, &f.a, "armor_stand", STAND, "{}").await;
    let m = f.a.mark();
    b.until(&f.a, 200, "stand burnt", move |st| {
        st.events[m..]
            .iter()
            .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&stand)))
    })
    .await;
    b.tick_bulk(2).await;
    let ev = f.a.events_since(m);
    assert!(
        entity_events(&ev, stand).is_empty(),
        "fire never wobbles a stand"
    );
    assert_eq!(sound_count(&ev, BREAK), 1, "brokenByAnything break sound");
    assert!(
        !dropped(&ev).iter().any(|d| d.starts_with("armor_stand")),
        "no armor_stand item from fire: {:?}",
        dropped(&ev)
    );
    let hp = data_floats(&ev, stand, 9);
    assert!(!hp.is_empty(), "health updates while burning");
    let mut want = vec![20.0f32 - 0.15];
    loop {
        let after_burn = *want.last().unwrap() - 4.0;
        if after_burn <= 0.5 {
            break;
        }
        want.push(after_burn - 0.15);
    }
    let mut at = 0;
    for h in &hp {
        let i = want[at..].iter().position(|w| w == h).unwrap_or_else(|| {
            panic!("health {h} is not a later value of {want:?} (updates {hp:?})")
        });
        at += i + 1;
    }
    assert_eq!(
        hp.last(),
        want.last(),
        "last health before the break (updates {hp:?}, per tick {want:?})"
    );
    f.a.assert_healthy();
}

dual_cases! {
    fire_burns_stand_without_item: fire_burns();
    first_punch_wobbles_with_event_32: first_punch();
    second_punch_1_tick_later_breaks: second_punch(1);
    second_punch_5_ticks_later_breaks: second_punch(5);
    second_punch_6_ticks_later_wobbles_again: second_punch(6);
    creative_punch_breaks_without_drop: creative_break("{}");
    creative_punch_breaks_invulnerable_stand: creative_break("{Invulnerable:1b}");
    invisible_stand_nodamage: refused("{Invisible:1b}", false);
    marker_stand_nodamage: refused("{Marker:1b}", false);
    invulnerable_stand_nodamage_in_survival: refused("{Invulnerable:1b}", false);
    adventure_attacker_nodamage: refused("{}", true);
    sword_wobble_sweeps_and_wears_sword: sword_wobble_wears();
    falling_hit_crits_armor_stand: crit_on_stand();
    arrow_breaks_stand_with_item: arrow_breaks();
    explosion_breaks_stand_without_item: explosion_breaks_without_item();
}
