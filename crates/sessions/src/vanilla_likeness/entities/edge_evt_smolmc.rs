//! SmolMC-reachable EntityEvent rows (`edge_evt`), scout A7 + §3 recommendation #2.
//! Status: awaiting independent validation.
//!
//! These are the catalog rows whose trigger is reachable with SmolMC's
//! spawnable surface (6 mobs + 6 summonables + player actions), asserted on
//! BOTH backends with the `dual!` pattern. Codes already asserted by other
//! slices (3 mob death, 6/7 wolf taming, 9 eating, 10 grazing, 18 love,
//! 20 spawner poof, 22/23 debug-info, 24..28 permissions, 31 reel-in, 35
//! totem, 47/49 equipment break, 55 hand swap, 60 poof, 67 drowning) are
//! cross-referenced in `entities-edge_evt.md`, not re-asserted here.
//!
//! All vanilla paths are relative to `unz/net/minecraft/`.

use super::edge_evt_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, out};

/// VANILLA: `world/entity/projectile/throwableitemprojectile/Snowball.java`
///   `onHit` (lines 66-73): on the server side, any snowball impact runs
///   `super.onHit`, then `level.broadcastEntityEvent(this, (byte) 3)` and
///   `this.discard()`. The broadcast reaches tracking players via
///   `server/level/ServerLevel.java:1263 broadcastEntityEvent` ->
///   `sendToTrackingPlayersAndSelf`. (`ThrownEgg.onHit:92` does the same —
///   that row is covered by `entities/projectiles_deep.rs`; the snowball
///   trigger is a separate emission site and is not asserted anywhere yet.)
/// PATH: `/summon minecraft:snowball` with downward Motion -> fall -> ground
///   collision -> `Projectile.onHit` -> broadcast 3 + discard -> RemoveEntities.
/// EXPECT: exactly one EntityEvent(snowball, 3), then a RemoveEntities for
///   the same id; no other EntityEvent code for the snowball in the window.
/// WHY: 3 = EntityEvent.DEATH (`EntityEvent.java:12`); the discard inside
///   `onHit` is the only server-side removal path for a snowball, so the
///   RemoveEntities is positive evidence the impact handler ran.
/// DETECTS: a missing impact event, an impact without discard, extra event
///   codes for the projectile, and (negative side) codes 4/5 firing for a
///   projectile impact.
/// LIMITS: the snowball is summoned 2 blocks above the ground with pure
///   downward motion; no entity is in the path, so `onHitEntity` (0 damage
///   except vs Blaze, `Snowball.java:58-64`) is not involved.
async fn snowball_impact(b: &Backend) {
    let w = watcher(b).await;
    let mark = w.mark();
    let sb = summon(
        b,
        &w,
        "snowball",
        [SITE_X, GROUND + 2.0, SITE_Z],
        "{Motion:[0.0d,-1.0d,0.0d]}",
    )
    .await;
    until_bulk(b, &w, 10, 2, "snowball impact event 3", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::EntityEvent { id: i, event: 3 } if i == sb))
    })
    .await;
    b.tick_bulk(6).await;
    b.quiet().await;
    let ev = w.events_since(mark);
    let codes = evt_codes(&ev, sb);
    assert_eq!(
        codes,
        vec![3],
        "a snowball impact must emit exactly EntityEvent 3 and nothing else:\n{}",
        quiet(&ev)
    );
    assert!(
        removed(&ev, sb),
        "Snowball.onHit discards after the event; the client must see RemoveEntities:\n{}",
        quiet(&ev)
    );
    w.assert_healthy();
}

/// VANILLA: code 4 (START_ATTACKING, `EntityEvent.java:13`) is broadcast by
///   exactly seven 26.3 sites — `projectile/EvokerFangs.java:106`,
///   `animal/golem/IronGolem.java:183`, `monster/Zoglin.java:154`,
///   `monster/creaking/Creaking.java:145`, `monster/Ravager.java:331`,
///   `monster/hoglin/Hoglin.java:100`, `monster/warden/Warden.java:215` —
///   all `doHurtTarget`/spike paths; `monster/Zombie.java` has NO such
///   broadcast (its `doHurtTarget` inherits `MeleeAttackGoal`'s damage-only
///   path). Code 5 (STOP_ATTACKING) has NO broadcast site anywhere in 26.3.
/// PATH: a survival victim next to a summoned zombie -> `MeleeAttackGoal`
///   melee -> `Zombie.doHurtTarget` (no event) -> `LivingEntity.hurtServer`
///   -> DamageEvent/HurtAnimation on the victim.
/// EXPECT: the victim's damage feedback fires (positive evidence the melee
///   exchange happened), while NO EntityEvent 4 or 5 appears for ANY entity
///   in the window.
/// WHY: catalog negative — the attack trigger that would emit 4 for other
///   mobs demonstrably ran (damage landed), yet vanilla emits no event for a
///   zombie; 5 is dead code (derive matrix: zero sites).
/// DETECTS: an implementation emitting START/STOP_ATTACKING for zombie
///   melee, or emitting the dead code 5 at all.
/// LIMITS: the victim is a plain survival player (zombies ignore creative
///   players, `EntitySelector.NO_CREATIVE_OR_SPECTATOR`); 80 ticks covers
///   approach + the 20-tick attack cadence; the victim survives (zombie
///   damage ~3 per hit).
async fn zombie_melee_no_attacking_events(b: &Backend) {
    let w = watcher(b).await;
    let victim = b.join("Victim").await;
    b.move_player(&victim, "Victim", [2.5, GROUND, 0.5], Some((-90.0, 0.0)))
        .await;
    b.tick(2).await;
    let z = summon(b, &w, "zombie", [4.5, GROUND, 0.5], "{}").await;
    let mark = w.mark();
    // Bounded: approach + melee within 80 ticks. The watcher tracks the
    // victim, so the victim's DamageEvent/HurtAnimation also reaches the
    // watcher (broadcastDamageEvent -> sendToTrackingPlayersAndSelf).
    until_bulk(
        b,
        &w,
        8,
        10,
        "zombie melee damage on the victim",
        |st| {
            st.events[mark..].iter().any(|e| {
                matches!(e.pkt, Cb::DamageEvent { id, .. } | Cb::HurtAnimation { id, .. } if id == victim.entity())
            })
        },
    )
    .await;
    b.tick_bulk(4).await;
    b.quiet().await;
    let ev = w.events_since(mark);
    assert!(
        damaged(&ev, victim.entity()) || hurt_anim(&ev, victim.entity()),
        "PRECONDITION: the zombie's melee must land (DamageEvent/HurtAnimation \
         for the victim, seen by the tracking watcher) before the negative can \
         mean anything:\n{}",
        quiet(&ev)
    );
    for &(t, id, code) in all_evt(&ev).iter() {
        assert!(
            code != 4 && code != 5,
            "zombie melee emitted EntityEvent {code} for entity {id} at tick {t}; \
             vanilla emits 4 only from the seven doHurtTarget/spike sites and 5 \
             nowhere:\n{}",
            quiet(&ev)
        );
    }
    let _ = z;
    victim.assert_healthy();
    w.assert_healthy();
}

/// VANILLA: code 2 (KINETIC_HIT, `EntityEvent.java:11`) is broadcast by
///   exactly one 26.3 site: `world/item/component/KineticWeapon.java:111`,
///   on the ATTACKER after a spear stab contact dealt dismount/knockback/
///   damage. A plain melee weapon hit (no KineticWeapon component) emits no
///   EntityEvent. (The positive spear row is covered by
///   `combat/pvp_kinetic.rs`; this is the catalog negative complement.)
/// PATH: creative operator with an iron sword adjacent to a summoned cow ->
///   `Player.attack` -> `cow.hurtOrSimulate` -> DamageEvent(cow); no
///   `KineticWeapon.damageEntities` involvement.
/// EXPECT: DamageEvent for the cow (positive evidence the attack landed) and
///   no EntityEvent 2 for any entity in the window.
/// WHY: catalog negative — the attack trigger ran (damage landed) but the
///   only 26.3 emitter of code 2 is the spear component.
/// DETECTS: an implementation emitting KINETIC_HIT for ordinary weapon hits.
/// LIMITS: one attack only (no cooldown/sweep questions); the cow panics
///   after the hit but the first DamageEvent already landed.
async fn plain_sword_hit_no_kinetic_event(b: &Backend) {
    let w = watcher(b).await;
    b.set_hotbar_slots(&w, "Watcher", &[(0, "iron_sword", 1)])
        .await;
    let cow = summon(b, &w, "cow", [2.5, GROUND, 0.5], "{}").await;
    let mark = w.mark();
    w.send(out::attack(cow));
    b.tick(3).await;
    b.quiet().await;
    let ev = w.events_since(mark);
    assert!(
        damaged(&ev, cow) || hurt_anim(&ev, cow),
        "PRECONDITION: the sword hit must land (DamageEvent/HurtAnimation on the \
         cow) before the negative can mean anything:\n{}",
        quiet(&ev)
    );
    for &(t, id, code) in all_evt(&ev).iter() {
        assert!(
            code != 2,
            "a plain sword hit emitted EntityEvent {code} for entity {id} at tick \
             {t}; only KineticWeapon.java:111 emits 2 in 26.3:\n{}",
            quiet(&ev)
        );
    }
    w.assert_healthy();
}

/// VANILLA: no 26.3 source broadcasts an EntityEvent from a creeper
///   explosion: `monster/Creeper`'s swell/explosion path emits the
///   `ClientboundExplodePacket` (via `Level.explosionWithInteraction` /
///   `explode`) and DamageEvents only — the derive matrix lists no code with
///   a `Creeper` emission site.
/// PATH: a survival victim 6.5 blocks from a summoned creeper -> creeper
///   pursues (`SwellGoal`-adjacent approach) -> swells 30 ticks -> explodes
///   -> Explode packet (+ DamageEvent if in radius).
/// EXPECT: an Explode packet for the creeper's blast (positive evidence the
///   explosion happened) and no EntityEvent 4 or 5 anywhere in the window.
/// WHY: catalog negative — explosions are the loudest event in the game yet
///   emit no EntityEvent code in 26.3.
/// DETECTS: an implementation mapping explosions to a fake EntityEvent, or
///   emitting START/STOP_ATTACKING from the blast.
/// LIMITS: 100 ticks covers approach + 30-tick swell + fuse; the victim may
///   take blast damage (codes 3/60 on victim death are tolerated by the
///   assertion, which only forbids 4/5).
async fn creeper_explosion_no_entity_event(b: &Backend) {
    let w = watcher(b).await;
    let victim = b.join("Bystander").await;
    b.move_player(&victim, "Bystander", [2.5, GROUND, 0.5], Some((-90.0, 0.0)))
        .await;
    b.tick(2).await;
    let creeper = summon(b, &w, "creeper", [9.0, GROUND, 0.5], "{}").await;
    let mark = w.mark();
    until_bulk(b, &w, 10, 10, "creeper explosion packet", |st| {
        !explosions(&st.events[mark..]).is_empty()
    })
    .await;
    b.tick_bulk(4).await;
    b.quiet().await;
    let ev = w.events_since(mark);
    let blasts = explosions(&ev);
    assert!(
        !blasts.is_empty(),
        "PRECONDITION: the creeper must actually explode (Explode packet) \
         before the negative can mean anything:\n{}",
        quiet(&ev)
    );
    for &(t, id, code) in all_evt(&ev).iter() {
        assert!(
            code != 4 && code != 5,
            "creeper explosion emitted EntityEvent {code} for entity {id} at tick \
             {t}; no 26.3 site maps explosions to EntityEvents:\n{}",
            quiet(&ev)
        );
    }
    let _ = creeper;
    w.assert_healthy();
}

dual! {
    snowball_impact_emits_event_3_then_discards / stock_snowball_impact_emits_event_3_then_discards => snowball_impact();
    zombie_melee_emits_no_start_or_stop_attacking / stock_zombie_melee_emits_no_start_or_stop_attacking => zombie_melee_no_attacking_events();
    plain_sword_hit_emits_no_kinetic_hit / stock_plain_sword_hit_emits_no_kinetic_hit => plain_sword_hit_no_kinetic_event();
    creeper_explosion_emits_no_entity_event / stock_creeper_explosion_emits_no_entity_event => creeper_explosion_no_entity_event();
}
