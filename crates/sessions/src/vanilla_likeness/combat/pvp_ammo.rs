//! Ammunition variants and player-mode eligibility for PvP projectiles.
//! Awaiting independent validation.

use super::pvp_layers::{equip_enchantment, prepare};
use super::pvp_support::{added, effect_updates, equip, living_flags};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const POISON_ARROW: &str = "tipped_arrow[potion_contents={potion:\"minecraft:poison\"}]";
const STAR_ROCKET: &str = "firework_rocket[fireworks={explosions:[{shape:\"small_ball\"}]}]";

#[derive(Clone, Copy, PartialEq)]
enum Case {
    /// Bow, poison tipped arrow, exposed target.
    PoisonHit,
    /// Bow, poison tipped arrow, target raises a shield.
    PoisonShielded,
    /// Bow, spectral arrow, exposed target.
    SpectralHit,
    /// Infinity bow with a tipped arrow.
    InfinityTipped,
    /// Infinity bow with a spectral arrow.
    InfinitySpectral,
    /// Creative shooter with a bow and one plain arrow.
    CreativeShooter,
    /// Spectator target.
    SpectatorTarget,
    /// Creative target.
    CreativeTarget,
    /// Adventure target, positive control for the mode cases.
    AdventureTarget,
    /// Crossbow with a firework rocket that has no explosions.
    PlainRocket,
    /// Crossbow with a one-explosion rocket, exposed target.
    StarRocket,
    /// The same rocket against a raised shield.
    StarRocketShielded,
    /// The same rocket with the PvP rule off.
    StarRocketNoPvp,
}

impl Case {
    fn crossbow(self) -> bool {
        matches!(
            self,
            Case::PlainRocket | Case::StarRocket | Case::StarRocketShielded | Case::StarRocketNoPvp
        )
    }
    fn ammo(self) -> &'static str {
        match self {
            Case::PoisonHit | Case::PoisonShielded | Case::InfinityTipped => POISON_ARROW,
            Case::SpectralHit | Case::InfinitySpectral => "spectral_arrow",
            Case::PlainRocket => "firework_rocket",
            Case::StarRocket | Case::StarRocketShielded | Case::StarRocketNoPvp => STAR_ROCKET,
            _ => "arrow",
        }
    }
    fn projectile(self) -> &'static str {
        match self {
            Case::SpectralHit | Case::InfinitySpectral => "spectral_arrow",
            c if c.crossbow() => "firework_rocket",
            _ => "arrow",
        }
    }
    fn shielded(self) -> bool {
        matches!(self, Case::PoisonShielded | Case::StarRocketShielded)
    }
    fn pvp(self) -> bool {
        !matches!(self, Case::StarRocketNoPvp)
    }
    /// Target x. Rockets need the explosion more than five blocks from the
    /// shooter (`FireworkRocketEntity.dealExplosionDamage` radius 5).
    fn target_x(self) -> f64 {
        if self.crossbow() { 8.7 } else { 5.5 }
    }
    /// Whether the projectile reaches and damages the target.
    fn damages(self) -> bool {
        matches!(
            self,
            Case::PoisonHit
                | Case::SpectralHit
                | Case::InfinityTipped
                | Case::InfinitySpectral
                | Case::CreativeShooter
                | Case::AdventureTarget
                | Case::StarRocket
        )
    }
}

async fn set_mode(b: &Backend, c: &Client, name: &str, mode: &str, id: u8) {
    match b {
        Backend::Stock(s) => {
            s.run(
                &format!("gamemode {mode} {name}"),
                &format!("Set {name}'s game mode to"),
            )
            .await;
            s.step(2).await;
        }
        Backend::SmolMc(s) => {
            s.fixture_game_mode(c, id).await;
            s.tick(2).await;
        }
    }
}

/// `FireworkRocketEntity.dealExplosionDamage` for one explosion at distance
/// `dist` from the target's position: `7 * sqrt((5 - dist) / 5)`.
fn rocket_damage(dist: f64) -> f32 {
    7.0_f32 * ((5.0 - dist) / 5.0).sqrt() as f32
}

/// VANILLA: BowItem.releaseUsing; CrossbowItem.use/createProjectile/
/// getDurabilityUse/performShooting; ProjectileWeaponItem.draw/useAmmo/shoot;
/// ArrowItem/TippedArrowItem/SpectralArrowItem.createArrow;
/// Arrow.doPostHurtEffects and getPotionDurationScale (Items.TIPPED_ARROW
/// potion_duration_scale 0.125); Potions.POISON (900 ticks);
/// MobEffectInstance.withScaledDuration; SpectralArrow.doPostHurtEffects
/// (GLOWING, duration 200); AbstractArrow.onHitEntity; Projectile
/// .canHitEntity and Entity.canBeHitByProjectile; Player.isInvulnerableTo;
/// ItemStack.processDurabilityChange (hasInfiniteMaterials);
/// data/minecraft/enchantment/infinity.json (match_tool minecraft:arrow);
/// FireworkRocketEntity.onHitEntity/explode/dealExplosionDamage;
/// LivingEntity.applyItemBlocking with Items.SHIELD BlocksAttacks and
/// tags/damage_type/bypasses_shield.json; ServerPlayer.hurtServer and
/// canHarmPlayer.
/// PATH: one shot along +x at a stationary target with a stone catch wall.
/// EXPECT: a poison tipped arrow damages and applies poison for
/// floor(900*0.125)=112 ticks, amplifier 0. A shield block applies no
/// effect. A spectral arrow applies glowing for 200 ticks. Infinity keeps
/// only plain arrows, so tipped and spectral arrows are consumed. A
/// creative shooter keeps its arrow and the bow takes no wear. Arrows pass
/// a spectator to the wall, bounce off a creative target without damage,
/// and hit an adventure target. A plain rocket costs the crossbow three
/// durability and explodes on contact (entity event 17) without damage. A
/// one-explosion rocket deals fireworks damage with the shooter as cause
/// and the rocket as direct entity. A front shield fully blocks it and
/// takes floor(1 + damage) wear. The PvP rule prevents it.
/// WHY: arrow damage is ceil(speed*2) plus crit RNG, so 6..10 at full draw.
/// FireworkRocketEntity.tick computes the hit on the move vector, then
/// moves, then explodes, so the explosion is at the end of the move that
/// reaches the target. Spread (Projectile.shoot, 0.0172275 per axis) puts
/// the fifth position at x 8.36..8.64, y 65.47 +- 0.14 (eye height minus
/// 0.15). The hit margin (ProjectileUtil.computeMargin) is at most 0.15 at
/// that tick, so with the target centred at x 8.7 the fifth move always
/// hits, and the explosion is always 0.06..0.34 in front of the target's
/// centre. A shield therefore always faces it (blocking angle 90). The
/// distance to the target's feet is 1.3..1.7, which bounds the damage. Shield wear is
/// ItemDamageFunction(3, 1, 1). Poison ticks are accounted separately.
/// DETECTS: ignoring potion or spectral payloads, unscaled potion
/// durations, effects through a shield, Infinity applied to all arrows,
/// creative ammo or wear, hitting spectators, damaging creative players,
/// treating rockets as arrows, missing rocket damage, shield, or PvP checks.
/// LIMITS: horizontal shots, stationary players, one projectile each.
async fn shot(b: &Backend, case: Case) {
    let (a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    let launcher = if case.crossbow() { "crossbow" } else { "bow" };
    equip(
        b,
        &a,
        "PvpAttacker",
        &[(HOTBAR0, launcher, 1), (OFFHAND, case.ammo(), 1)],
    )
    .await;
    if case.shielded() {
        equip(b, &d, "PvpDefender", &[(OFFHAND, "shield", 1)]).await;
    }
    if matches!(case, Case::InfinityTipped | Case::InfinitySpectral) {
        equip_enchantment(b, &a, "infinity", 1).await;
    }
    if !case.pvp()
        && let Backend::Stock(s) = b
    {
        s.run("gamerule pvp false", "pvp").await;
    }
    match case {
        Case::CreativeShooter => set_mode(b, &a, "PvpAttacker", "creative", 1).await,
        Case::SpectatorTarget => set_mode(b, &d, "PvpDefender", "spectator", 3).await,
        Case::CreativeTarget => set_mode(b, &d, "PvpDefender", "creative", 1).await,
        Case::AdventureTarget => set_mode(b, &d, "PvpDefender", "adventure", 2).await,
        _ => {}
    }
    let target = [case.target_x(), 64.0, 0.5];
    b.move_player(&d, "PvpDefender", target, Some((YAW_NEG_X, 0.0)))
        .await;
    d.send_all(vec![
        out::move_pos_rot(target, YAW_NEG_X, 0.0, true),
        out::client_tick_end(),
    ]);
    let wall = target[0] as i32 + 3;
    for y in [64, 65] {
        b.set_block([wall, y, 0], "stone", &[]).await;
    }
    b.tick_bulk(2).await;
    if case == Case::SpectatorTarget {
        // ServerPlayer.broadcastToPlayer: a spectator is never sent to a
        // non-spectator, so the shooter cannot observe the target.
        assert!(
            !a.st().entities.contains_key(&d.entity()),
            "spectator target is hidden from the shooter"
        );
        let own = d.position();
        assert!(
            (own[0] - target[0]).abs() < 0.1 && (own[2] - target[2]).abs() < 0.1,
            "PRECONDITION target position {own:?}"
        );
    } else {
        let observed = a
            .st()
            .entities
            .get(&d.entity())
            .expect("PRECONDITION target tracked")
            .pos;
        assert!(
            (observed[0] - target[0]).abs() < 0.1 && (observed[2] - target[2]).abs() < 0.1,
            "PRECONDITION target position {observed:?}"
        );
    }

    if case.shielded() {
        d.send_all(vec![
            out::use_item(1, 1, YAW_NEG_X, 0.0),
            out::client_tick_end(),
        ]);
    }
    a.send_all(vec![
        out::use_item(0, 1, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(30).await;
    assert_eq!(
        living_flags(&d, a.entity()) & 3,
        1,
        "PRECONDITION main-hand {launcher} in use"
    );
    if case.shielded() {
        assert_eq!(
            living_flags(&a, d.entity()) & 3,
            3,
            "PRECONDITION offhand shield active"
        );
    }
    let am = a.mark();
    let dm = d.mark();
    a.send_all(vec![
        out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    if case.crossbow() {
        // The release loaded the crossbow. A second use fires it.
        b.tick_bulk(1).await;
        a.send_all(vec![
            out::use_item(0, 2, YAW_POS_X, 0.0),
            out::client_tick_end(),
        ]);
        b.quiet().await;
    }
    b.tick_bulk(12).await;
    let ae = a.events_since(am);
    let de = d.events_since(dm);

    let launched = added(&ae, case.projectile());
    assert_eq!(
        launched.len(),
        1,
        "one {} launch:\n{}",
        case.projectile(),
        quiet(&ae)
    );
    let (projectile, owner, _) = launched[0];
    if !case.crossbow() {
        assert_eq!(owner, a.entity(), "arrow owner data");
    }

    b.refresh_inventory(&a).await;
    let creative = matches!(case, Case::CreativeShooter);
    let wear = if creative {
        0
    } else if case.crossbow() {
        if case == Case::PlainRocket || case.ammo() == STAR_ROCKET {
            3
        } else {
            1
        }
    } else {
        1
    };
    {
        let state = a.st();
        let weapon = &state.inventory[HOTBAR0];
        assert_eq!(
            (weapon.name(), weapon.damage().unwrap_or(0)),
            (launcher, wear),
            "launcher wear: {}",
            weapon.show()
        );
        let ammo = &state.inventory[OFFHAND];
        if creative {
            assert_eq!(
                (ammo.name(), ammo.count),
                ("arrow", 1),
                "creative shooter keeps its ammo: {}",
                ammo.show()
            );
        } else {
            assert!(ammo.is_empty(), "ammo consumed: {}", ammo.show());
        }
    }

    // Poison ticks while duration % 25 == 0 (PoisonMobEffect, tickCount is
    // the remaining duration), first at duration 100, 12 player ticks after
    // the hit. Stock players tick in real time even while frozen, so the
    // window may or may not contain that tick. Each tick is one magic
    // event without cause or direct entity and costs exactly 1 health
    // (PoisonMobEffect.applyEffectTick: 1.0 while health > 1).
    let magic = d
        .st()
        .registry_index("minecraft:damage_type", "minecraft:magic")
        .expect("magic damage type");
    let poison_ticks = |events: &[Event]| {
        damage_events(events, d.entity())
            .into_iter()
            .filter(|e| *e == (magic, -1, -1, None))
            .count()
    };
    let poisoned = poison_ticks(&de);
    if !matches!(case, Case::PoisonHit | Case::InfinityTipped) {
        assert_eq!(poisoned, 0, "no poison damage without a tipped hit");
    }
    let without_poison = |events: &[Event]| {
        damage_events(events, d.entity())
            .into_iter()
            .filter(|e| *e != (magic, -1, -1, None))
            .collect::<Vec<_>>()
    };
    let hits = without_poison(&de);
    let observer_hits = without_poison(&ae);
    let lodged = match d.st().self_meta.get(&12) {
        Some(MetaValue::Int(n)) => *n,
        None => 0,
        v => panic!("arrow count metadata {v:?}"),
    };
    if case.damages() {
        let kind = if case.crossbow() {
            "minecraft:fireworks"
        } else {
            "minecraft:arrow"
        };
        let ty = d
            .st()
            .registry_index("minecraft:damage_type", kind)
            .expect("damage type registry entry");
        assert_eq!(
            hits,
            vec![(ty, a.entity(), projectile, None)],
            "typed projectile damage:\n{}",
            quiet(&de)
        );
        assert_eq!(
            observer_hits, hits,
            "shooter observes the same damage event"
        );
        let hp = health(&d) + poisoned as f32;
        if case.crossbow() {
            let (low, high) = (20.0 - rocket_damage(1.3), 20.0 - rocket_damage(1.7));
            assert!(
                (low..=high).contains(&hp),
                "rocket explosion damage leaves {hp}, expected {low}..={high}"
            );
            assert_eq!(lodged, 0, "rockets never lodge");
            assert!(
                entity_events(&ae, projectile).contains(&17),
                "rocket explodes on contact"
            );
        } else {
            assert!(
                (10.0..=14.0).contains(&hp) && hp.fract() == 0.0,
                "arrow damage 6..10 leaves {hp}"
            );
            assert_eq!(lodged, 1, "one arrow lodges in the target");
        }
    } else {
        assert_health(&d, 20.0, "no damage");
        assert!(hits.is_empty(), "no damage event:\n{}", quiet(&de));
        assert_eq!(lodged, 0, "nothing lodges");
    }

    let poison = vanilla::mob_effect("poison");
    let glowing = vanilla::mob_effect("glowing");
    let effects: Vec<_> = effect_updates(&de, d.entity())
        .into_iter()
        .filter(|(e, _, _)| *e == poison || *e == glowing)
        .collect();
    let expected_effect = match case {
        Case::PoisonHit | Case::InfinityTipped => vec![(poison, 0, 112)],
        Case::SpectralHit | Case::InfinitySpectral => vec![(glowing, 0, 200)],
        _ => vec![],
    };
    assert_eq!(
        effects,
        expected_effect,
        "projectile payload effect on the target:\n{}",
        quiet(&de)
    );

    match case {
        Case::SpectatorTarget => {
            let pos = a
                .st()
                .entities
                .get(&projectile)
                .expect("arrow still exists at the wall")
                .pos;
            assert!(
                pos[0] > target[0] + 0.5 && pos[0] <= wall as f64 + 0.1,
                "arrow passes through the spectator to the wall: {pos:?}"
            );
        }
        Case::CreativeTarget => {
            let pos = a.st().entities.get(&projectile).map(|e| e.pos);
            if let Some(pos) = pos {
                assert!(
                    pos[0] < target[0],
                    "arrow reversed by the creative target, never passing it: {pos:?}"
                );
            }
        }
        Case::PlainRocket => {
            assert!(
                entity_events(&ae, projectile).contains(&17),
                "plain rocket still explodes on contact:\n{}",
                quiet(&ae)
            );
            assert!(
                ae.iter().any(
                    |e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&projectile))
                ),
                "exploded rocket removed"
            );
        }
        Case::StarRocketShielded => {
            assert!(
                has_sound(&de, "item.shield.block"),
                "shield block sound:\n{}",
                quiet(&de)
            );
            b.refresh_inventory(&d).await;
            let worn = slot_damage(&d, OFFHAND).expect("shield still equipped");
            let low = (1.0 + rocket_damage(1.7)).floor() as i32;
            let high = (1.0 + rocket_damage(1.3)).floor() as i32;
            assert!(
                (low..=high).contains(&worn),
                "shield wear {worn}, expected {low}..={high}"
            );
        }
        _ => {}
    }
    assert_health(&a, 20.0, "the shooter is outside every explosion");
    a.assert_healthy();
    d.assert_healthy();
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $case:ident)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            let b = Backend::smolmc(Spec { pvp: Case::$case.pvp(), ..Spec::survival() }).await;
            shot(&b, Case::$case).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            shot(&Backend::stock("smolmc-flat").await, Case::$case).await;
        }
    )*};
}

cases! {
    (poison_tipped_arrow_applies_scaled_effect, stock_poison_tipped_arrow_applies_scaled_effect, PoisonHit),
    (poison_tipped_arrow_blocked_by_shield, stock_poison_tipped_arrow_blocked_by_shield, PoisonShielded),
    (spectral_arrow_applies_glowing, stock_spectral_arrow_applies_glowing, SpectralHit),
    (infinity_consumes_tipped_arrow, stock_infinity_consumes_tipped_arrow, InfinityTipped),
    (infinity_consumes_spectral_arrow, stock_infinity_consumes_spectral_arrow, InfinitySpectral),
    (creative_shooter_keeps_ammo_and_durability, stock_creative_shooter_keeps_ammo_and_durability, CreativeShooter),
    (arrow_passes_spectator, stock_arrow_passes_spectator, SpectatorTarget),
    (arrow_cannot_damage_creative_player, stock_arrow_cannot_damage_creative_player, CreativeTarget),
    (arrow_hits_adventure_player, stock_arrow_hits_adventure_player, AdventureTarget),
    (plain_rocket_explodes_harmlessly, stock_plain_rocket_explodes_harmlessly, PlainRocket),
    (star_rocket_damages_player, stock_star_rocket_damages_player, StarRocket),
    (star_rocket_blocked_by_shield, stock_star_rocket_blocked_by_shield, StarRocketShielded),
    (star_rocket_respects_pvp_rule, stock_star_rocket_respects_pvp_rule, StarRocketNoPvp),
}
