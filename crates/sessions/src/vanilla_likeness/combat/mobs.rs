//! Player versus mob melee.
//!
//! VANILLA: the same `Player.attack` → `LivingEntity.hurtServer` pipeline as
//! PvP, without `ServerPlayer.hurtServer`. Mob values:
//! `Sheep.createAttributes` MAX_HEALTH 8, hurt/death sounds SHEEP_HURT /
//! SHEEP_DEATH, sound source NEUTRAL (`Entity.getSoundSource` default for
//! animals), volume 1.0 (`LivingEntity.getSoundVolume`), pitch
//! `(r1 - r2)·0.2 + 1.0` ∈ (0.8, 1.2) for adults; `AbstractCow` / `Pig` MAX_HEALTH 10.
//! Mob health reaches observers as entity data index 9 (`DATA_HEALTH_ID`).
//! Mobs decrement damageCooldownTime in `LivingEntity.baseTick` (once per tick).
//! Death: `LivingEntity.die` → `dropAllDeathLoot` (`loot_table/entities/sheep.json`:
//! 1-2 mutton; `dropExperience`: lastHurtByPlayerMemoryTime > 0 →
//! `Animal.getBaseExperienceReward` 1 + nextInt(3) ≥ 1 → ExperienceOrb),
//! `broadcastEntityEvent(3)`; `tickDeath`: removal after 20 ticks.
//! Summoned animals are adults (`AgeableMob.finalizeSpawn`: the first of a
//! group never spawns as a baby).
//! LIMITS: mobs wander (AI); tests attack within 2 ticks of spawning so the
//! target stays in reach. Mob knockback motion is not asserted (it is
//! integrated by the mob's own tick before being sent).
use super::crit::jump_and_fall;
use super::*;

const MOB_POS: [f64; 3] = [2.5, 64.0, 0.5];

/// Duel setup without B in the way: B stands far behind A.
async fn hunter(weapon: Option<&str>) -> Fight {
    let w: Vec<(usize, &str, i32)> = weapon.map(|w| vec![(HOTBAR0, w, 1)]).unwrap_or_default();
    fight_with(
        Spec::survival(),
        at(A_POS, YAW_POS_X, &w),
        at([-4.5, 64.0, 0.5], YAW_POS_X, &[]),
        None,
    )
    .await
}
async fn spawn(f: &Fight, kind: &str, pos: [f64; 3]) -> i32 {
    let id = f.s.fixture_mob(kind, pos).await;
    f.s.tick(2).await;
    id
}

macro_rules! mob_damage {
    ($($n:ident: $kind:literal, $weapon:expr, $want:expr;)*) => {$(
        /// VANILLA: full-strength hit on an unarmoured animal: health − damage.
        /// EXPECT: the observer sees the mob's health metadata at the value.
        /// DETECTS: wrong mob max health, damage not applied to mobs.
        #[tokio::test(start_paused = true)]
        async fn $n() {
            let f = hunter($weapon).await;
            let mob = spawn(&f, $kind, MOB_POS).await;
            f.a_hits(mob).await;
            assert_eq!(tracked_health(&f.a, mob), Some($want), "{} health after hit:\n{}", $kind, tail(&f.a, 20));
        }
    )*};
}
mob_damage! {
    sheep_diamond_sword: "sheep", Some("diamond_sword"), 1.0;
    pig_wooden_sword: "pig", Some("wooden_sword"), 6.0;
    cow_fist: "cow", None, 9.0;
    cow_iron_axe: "cow", Some("iron_axe"), 1.0;
}

/// VANILLA: SHEEP_HURT via `LivingEntity.makeSound` → `Entity.playSound` →
///   `level.playSound(null, ...)`: NEUTRAL, volume 1.0, pitch ∈ (0.8, 1.2).
/// EXPECT: A hears one entity.sheep.hurt with those properties.
/// DETECTS: missing mob hurt sound, wrong category or volume.
#[tokio::test(start_paused = true)]
async fn sheep_hurt_sound() {
    let f = hunter(None).await;
    let mob = spawn(&f, "sheep", MOB_POS).await;
    let m = f.a.mark();
    f.a_hits(mob).await;
    let s: Vec<_> = sounds(&f.a.events_since(m))
        .into_iter()
        .filter(|s| s.name == "entity.sheep.hurt")
        .collect();
    assert_eq!(
        s.len(),
        1,
        "one sheep hurt sound; sounds {:?}",
        sound_names(&f.a.events_since(m))
    );
    assert_eq!((s[0].source, s[0].volume), (SRC_NEUTRAL, 1.0));
    assert!(s[0].pitch > 0.8 && s[0].pitch < 1.2, "pitch {}", s[0].pitch);
}

/// VANILLA: DamageEvent(mob, player_attack, A, A, absent) to trackers.
/// EXPECT: exactly one at A.
/// DETECTS: mob hurt animation missing or anonymous.
#[tokio::test(start_paused = true)]
async fn mob_damage_event() {
    let f = hunter(None).await;
    let mob = spawn(&f, "sheep", MOB_POS).await;
    let m = f.a.mark();
    f.a_hits(mob).await;
    let a = f.a.entity();
    assert_eq!(
        damage_events(&f.a.events_since(m), mob),
        vec![(player_attack_type(&f.a), a, a, None)]
    );
}

/// VANILLA: equal punch 5 ticks later is inside the window (15 > 10) → rejected.
/// EXPECT: sheep at 7.0.
/// DETECTS: mobs without the damage cooldown window.
#[tokio::test(start_paused = true)]
async fn mob_window_rejects_equal_hit() {
    let f = hunter(None).await;
    let mob = spawn(&f, "sheep", MOB_POS).await;
    f.a.send(out::attack(mob));
    f.s.tick(5).await;
    f.a_hits(mob).await;
    assert_eq!(tracked_health(&f.a, mob), Some(7.0));
}

/// VANILLA: 10 ticks later the window is over (cooldown 10).
/// EXPECT: sheep at 6.0.
/// DETECTS: mob window longer than vanilla's.
#[tokio::test(start_paused = true)]
async fn mob_window_ends_after_ten_ticks() {
    let f = hunter(None).await;
    let mob = spawn(&f, "sheep", MOB_POS).await;
    f.a.send(out::attack(mob));
    f.s.tick(10).await;
    f.a_hits(mob).await;
    assert_eq!(tracked_health(&f.a, mob), Some(6.0));
}

/// VANILLA: crit vs mob: 4 × 1.5 = 6 → sheep at 2.0.
/// EXPECT: sheep health 2.0.
/// DETECTS: crits only against players.
#[tokio::test(start_paused = true)]
async fn mob_crit() {
    let f = hunter(Some("wooden_sword")).await;
    let mob = spawn(&f, "sheep", MOB_POS).await;
    jump_and_fall(&f).await;
    f.a_hits(mob).await;
    assert_eq!(tracked_health(&f.a, mob), Some(2.0));
}

/// VANILLA: sweep hits a second sheep beside the target for 1.0.
/// EXPECT: target at 1.0, neighbour at 7.0.
/// DETECTS: sweeps only affecting players.
#[tokio::test(start_paused = true)]
async fn mob_sweep() {
    let f = hunter(Some("diamond_sword")).await;
    let mob = spawn(&f, "sheep", MOB_POS).await;
    let other = spawn(&f, "sheep", [2.5, 64.0, 1.5]).await;
    f.a_hits(mob).await;
    assert_eq!(
        (tracked_health(&f.a, mob), tracked_health(&f.a, other)),
        (Some(1.0), Some(7.0))
    );
}

/// VANILLA: weapon wear also applies to mob hits (`postHurtEnemy`).
/// EXPECT: sword damage 1 after hitting a sheep.
/// DETECTS: durability only consumed in PvP.
#[tokio::test(start_paused = true)]
async fn mob_hit_wears_weapon() {
    let f = hunter(Some("diamond_sword")).await;
    let mob = spawn(&f, "sheep", MOB_POS).await;
    f.a_hits(mob).await;
    f.s.tick(1).await;
    assert_eq!(
        slot_damage(&f.a, HOTBAR0),
        Some(1),
        "sword: {}",
        slot_show(&f.a, HOTBAR0)
    );
}

/// Kill a sheep with a diamond axe (9 ≥ 8 health). Returns A's mark.
async fn kill_sheep(f: &Fight) -> (i32, usize) {
    let mob = spawn(f, "sheep", MOB_POS).await;
    let m = f.a.mark();
    f.a_hits(mob).await;
    (mob, m)
}

/// VANILLA: `die` → entity event 3 to trackers; SHEEP_DEATH instead of hurt.
/// EXPECT: A receives EntityEvent(sheep, 3) and hears entity.sheep.death, not hurt.
/// DETECTS: missing death animation / sound.
#[tokio::test(start_paused = true)]
async fn mob_death_event_and_sound() {
    let f = hunter(Some("diamond_axe")).await;
    let (mob, m) = kill_sheep(&f).await;
    let ev = f.a.events_since(m);
    assert_eq!(
        entity_events(&ev, mob).iter().filter(|e| **e == 3).count(),
        1,
        "death event:\n{}",
        quiet(&ev)
    );
    let n = sound_names(&ev);
    assert!(
        n.contains(&"entity.sheep.death".to_string())
            && !n.contains(&"entity.sheep.hurt".to_string()),
        "sounds {n:?}"
    );
}

/// VANILLA: `tickDeath` removes the mob 20 ticks after death (event 60 first).
/// EXPECT: RemoveEntities for the sheep exactly 20 ticks after event 3.
/// DETECTS: instant removal, lingering corpses.
#[tokio::test(start_paused = true)]
async fn mob_removed_twenty_ticks_after_death() {
    let f = hunter(Some("diamond_axe")).await;
    let (mob, m) = kill_sheep(&f).await;
    f.s.tick(25).await;
    let ev = f.a.events_since(m);
    let died = ev
        .iter()
        .find(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 3 } if id == mob))
        .map(|e| e.tick)
        .expect("death event");
    let poof = ev
        .iter()
        .find(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 60 } if id == mob))
        .map(|e| e.tick);
    let removed = ev
        .iter()
        .find(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&mob)))
        .map(|e| e.tick);
    assert_eq!(
        (poof.map(|t| t - died), removed.map(|t| t - died)),
        (Some(20), Some(20)),
        "ticks after death:\n{}",
        quiet(&ev)
    );
}

/// VANILLA: sheep loot: 1-2 mutton (not on fire).
/// EXPECT: an item entity carrying mutton appears.
/// DETECTS: missing mob loot.
#[tokio::test(start_paused = true)]
async fn mob_drops_mutton() {
    let f = hunter(Some("diamond_axe")).await;
    kill_sheep(&f).await;
    f.s.tick(3).await;
    let item = vanilla::entity_type("item");
    let stacks: Vec<String> =
        f.a.st()
            .entities
            .values()
            .filter(|e| e.kind == item)
            .filter_map(|e| match e.meta.get(&8) {
                Some(MetaValue::Stack(s)) => Some(s.name().to_string()),
                _ => None,
            })
            .collect();
    assert!(
        stacks.iter().any(|n| n == "mutton"),
        "item entities: {stacks:?}"
    );
}

/// VANILLA: killed by a player → experience reward ≥ 1 → experience orb.
/// EXPECT: an experience_orb entity is added.
/// DETECTS: no XP from player kills.
#[tokio::test(start_paused = true)]
async fn mob_drops_experience() {
    let f = hunter(Some("diamond_axe")).await;
    let (_, m) = kill_sheep(&f).await;
    f.s.tick(3).await;
    let orb = vanilla::entity_type("experience_orb");
    let n =
        f.a.events_since(m)
            .iter()
            .filter(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == orb))
            .count();
    assert!(
        n >= 1,
        "no experience orb spawned:\n{}",
        quiet(&f.a.events_since(m))
    );
}

/// VANILLA: hitting a dying mob: `hurtServer` → `isDeadOrDying()` → false →
///   PLAYER_ATTACK_NODAMAGE.
/// EXPECT: A hears nodamage when hitting the corpse 2 ticks later.
/// DETECTS: corpses absorbing hits silently or taking damage.
#[tokio::test(start_paused = true)]
async fn hitting_dying_mob_plays_nodamage() {
    let f = hunter(Some("diamond_axe")).await;
    let (mob, _) = kill_sheep(&f).await;
    let m = f.a.mark();
    f.a_hits(mob).await;
    assert!(
        has_sound(&f.a.events_since(m), "entity.player.attack.nodamage"),
        "sounds {:?}",
        sound_names(&f.a.events_since(m))
    );
}

/// VANILLA: DAMAGE_INDICATOR uses health actually lost
///   (`oldLivingEntityHealth - getHealth()`): a 10.5 critical diamond-sword
///   hit on an 8-health sheep loses 8 → count (int)(4.0) = 4, not
///   (int)(5.25) = 5.
/// EXPECT: one damage_indicator packet with count 4.
/// DETECTS: indicator based on dealt instead of lost health.
#[tokio::test(start_paused = true)]
async fn mob_damage_indicator_capped_by_health() {
    let f = hunter(Some("diamond_sword")).await;
    let mob = spawn(&f, "sheep", MOB_POS).await;
    jump_and_fall(&f).await;
    let m = f.a.mark();
    f.a_hits(mob).await;
    let counts: Vec<i32> =
        f.a.events_since(m)
            .iter()
            .filter_map(|e| match &e.pkt {
                Cb::Particles {
                    particle, count, ..
                } if particle.name() == "damage_indicator" => Some(*count),
                _ => None,
            })
            .collect();
    assert_eq!(counts, vec![4]);
}
