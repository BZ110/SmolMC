//! PvP arrow hit, PvP collision bypass, and shield rejection. Awaiting independent validation.
use super::pvp_layers::{equip_enchantment, expect_slot, prepare};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// VANILLA: BowItem.releaseUsing; AbstractArrow.canHitEntity/onHitEntity;
/// ServerPlayer.canHarmPlayer; LivingEntity.applyItemBlocking; GameRules.PVP;
/// ClientboundGameEventPacket.PLAY_ARROW_HIT_SOUND (6); arrow count metadata 12.
/// EXPECT: full draw consumes one arrow and wears bow once. When enabled, an
/// unarmored target receives a typed arrow event with exact cause/direct IDs,
/// one stuck arrow, shooter-only hit feedback and arrow removal. When disabled,
/// the arrow crosses the target to the wall (positive collision-bypass control).
/// Front shield blocks and deflects arrow, with no successful-hit feedback.
/// LIMITS: horizontal stationary players, unenchanted bow, bounded critical RNG,
/// full draw rather than tick-exact player use (stock player ticks not frozen).
async fn arrow(b: &Backend, pvp: bool, shield: bool, offhand: bool) {
    arrow_with_enchantment(b, pvp, shield, offhand, None).await;
}

#[derive(Clone, Copy)]
enum Enchantment {
    Flame,
    Infinity,
}

/// VANILLA: BowItem.releaseUsing, ProjectileWeaponItem.useAmmo,
/// AbstractArrow.onHitEntity and Projectile.spawnProjectile.
/// Data sources: enchantment/flame.json and enchantment/infinity.json.
/// EXPECT: Flame changes a plain arrow's on-fire bit. A successful hit
/// ignites the target; a block or PvP exclusion leaves it unlit.
/// Infinity retains a plain arrow while still launching and wearing the bow.
/// DETECTS: losing an arrow with Infinity, adding Flame to rejected hits,
/// suppressing ignition on a real hit, or applying Flame only to the victim.
async fn arrow_with_enchantment(
    b: &Backend,
    pvp: bool,
    shield: bool,
    offhand: bool,
    enchantment: Option<Enchantment>,
) {
    let hand = if offhand { 45 } else { 36 };
    let defender = if shield {
        vec![(hand, "shield", 1)]
    } else {
        vec![]
    };
    let (a, d) = prepare(b, YAW_NEG_X, &[(36, "bow", 1), (45, "arrow", 1)], &defender).await;
    if let Some(enchantment) = enchantment {
        let name = match enchantment {
            Enchantment::Flame => "flame",
            Enchantment::Infinity => "infinity",
        };
        equip_enchantment(b, &a, name, 1).await;
    }
    if let Backend::Stock(s) = b {
        s.run(&format!("gamerule pvp {pvp}"), "pvp").await;
    }
    let target = [5.5, 64.0, 0.5];
    b.move_player(&d, "PvpDefender", target, Some((YAW_NEG_X, 0.0)))
        .await;
    d.send_all(vec![
        out::move_pos_rot(target, YAW_NEG_X, 0.0, true),
        out::client_tick_end(),
    ]);
    for y in [64, 65] {
        b.set_block([8, y, 0], "stone", &[]).await;
    }
    b.tick_bulk(2).await;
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
    assert_eq!(
        a.st().block([8, 65, 0]),
        Some(vanilla::default_state("stone")),
        "PRECONDITION arrow catch wall"
    );
    if shield {
        d.send_all(vec![
            out::use_item(if offhand { 1 } else { 0 }, 1, YAW_NEG_X, 0.0),
            out::client_tick_end(),
        ]);
    }
    a.send_all(vec![
        out::use_item(0, 1, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(30).await;
    assert!(
        matches!(d.st().entities.get(&a.entity()).and_then(|e|e.meta.get(&8)),Some(MetaValue::Byte(v)) if v&3==1),
        "PRECONDITION bow held in active use"
    );
    if shield {
        assert!(
            matches!(a.st().entities.get(&d.entity()).and_then(|e|e.meta.get(&8)),Some(MetaValue::Byte(v)) if v&3==if offhand{3}else{1}),
            "PRECONDITION shield active"
        );
    }
    let am = a.mark();
    let dm = d.mark();
    a.send_all(vec![
        out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(10).await;
    let ae = a.events_since(am);
    let de = d.events_since(dm);
    let spawned: Vec<_> = ae
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity {
                id,
                kind,
                data,
                vel,
                ..
            } if kind == vanilla::entity_type("arrow") => Some((id, data, vel)),
            _ => None,
        })
        .collect();
    assert_eq!(
        spawned.len(),
        1,
        "PRECONDITION one projectile launch: {}",
        quiet(&ae)
    );
    let (id, owner, vel) = spawned[0];
    assert_eq!(owner, a.entity(), "arrow owner");
    assert!(
        (2.94..=3.06).contains(&vel[0]) && vel[1].abs() < 0.06 && vel[2].abs() < 0.06,
        "full draw velocity {vel:?}"
    );
    b.refresh_inventory(&a).await;
    expect_slot(&a, 36, "bow", 1, "bow wear");
    if matches!(enchantment, Some(Enchantment::Infinity)) {
        expect_slot(&a, OFFHAND, "arrow", 0, "Infinity retains the plain arrow");
    } else {
        assert!(a.st().inventory[45].is_empty(), "one arrow consumed");
    }
    if matches!(enchantment, Some(Enchantment::Flame)) {
        let is_burning = |events: &[Event], entity| {
            events.iter().any(|event|
            matches!(&event.pkt, Cb::EntityData { id, values } if *id == entity &&
                values.iter().any(|value| matches!(value, (0, MetaValue::Byte(flags)) if flags & 1 != 0)))
        )
        };
        assert!(
            is_burning(&ae, id),
            "Flame arrow burns on launch:\n{}",
            quiet(&ae)
        );
        let defender_id = d.entity();
        assert_eq!(
            is_burning(&ae, defender_id),
            pvp && !shield,
            "Flame ignition observed by the shooter"
        );
        assert_eq!(
            is_burning(&de, defender_id),
            pvp && !shield,
            "Flame ignition observed by the defender"
        );
    }
    let marker = |ev: &[Event]| {
        ev.iter()
            .filter(|e| {
                matches!(
                    e.pkt,
                    Cb::GameEvent {
                        event: 6,
                        param: 0.0
                    }
                )
            })
            .count()
    };
    let arrow_count = |c: &Client| match c.st().self_meta.get(&12) {
        Some(MetaValue::Int(n)) => *n,
        None => 0,
        v => panic!("wrong arrow count type {v:?}"),
    };
    if pvp && !shield {
        let hp = health(&d);
        assert!(
            (9.0..=14.0).contains(&hp) && hp.fract() == 0.0,
            "critical arrow damage must be integral 6..11, hp={hp}"
        );
        let ty = d
            .st()
            .registry_index("minecraft:damage_type", "minecraft:arrow")
            .expect("PRECONDITION arrow damage registry");
        assert_eq!(
            damage_events(&de, d.entity()),
            vec![(ty, a.entity(), id, None)],
            "arrow damage cause/direct"
        );
        assert_eq!(
            damage_events(&ae, d.entity()),
            vec![(ty, a.entity(), id, None)],
            "observer arrow damage cause/direct"
        );
        assert_eq!(arrow_count(&d), 1, "one arrow lodged in target");
        assert_eq!(marker(&ae), 1, "shooter hit feedback");
        assert_eq!(marker(&de), 0, "no hit marker to target");
        assert!(
            ae.iter()
                .any(|e| matches!(&e.pkt,Cb::RemoveEntities{ids} if ids.contains(&id))),
            "successful nonpiercing arrow removed"
        );
    } else {
        assert_health(&d, 20.0, "no player damage");
        assert!(
            damage_events(&de, d.entity()).is_empty(),
            "no typed damage on rejected hit"
        );
        assert_eq!(arrow_count(&d), 0, "no stuck arrow");
        assert_eq!(marker(&ae), 0, "no successful hit marker");
        assert_eq!(marker(&de), 0, "no victim hit marker");
        if !pvp {
            let pos = a
                .st()
                .entities
                .get(&id)
                .expect("unblocked arrow remains at catch wall")
                .pos;
            assert!(
                pos[0] > target[0] + 0.5 && pos[0] <= 8.1,
                "arrow must pass through protected player to wall, got {pos:?}"
            );
        } else {
            assert!(
                has_sound(&ae, "item.shield.block"),
                "positive shield block feedback"
            );
            b.refresh_inventory(&d).await;
            let wear = slot_damage(&d, hand).expect("shield remains equipped");
            assert!(
                (7..=12).contains(&wear),
                "shield wear = 1 + actual arrow damage, got {wear}"
            );
        }
    }
    a.assert_healthy();
    d.assert_healthy();
}
macro_rules! cases{($($id:ident,$pvp:expr,$shield:expr,$off:expr;)+)=>{$(
#[tokio::test(start_paused=true)]async fn $id(){let b=Backend::smolmc(Spec{pvp:$pvp,..Spec::survival()}).await;arrow(&b,$pvp,$shield,$off).await;}
)*};}
cases! {enabled,true,false,false;disabled,false,false,false;shield_main,true,true,false;shield_off,true,true,true;disabled_shield,false,true,true;}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_enabled() {
    let b = Backend::stock("smolmc-flat").await;
    arrow(&b, true, false, false).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_disabled() {
    let b = Backend::stock("smolmc-flat").await;
    arrow(&b, false, false, false).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_shield() {
    let b = Backend::stock("smolmc-flat").await;
    arrow(&b, true, true, true).await;
}

macro_rules! enchanted_cases {
    ($(($test:ident, $stock:ident, $pvp:literal, $shield:literal, $enchantment:ident)),* $(,)?) => {$(
        #[tokio::test(start_paused=true)]
        async fn $test() {
            let b = Backend::smolmc(Spec { pvp: $pvp, ..Spec::survival() }).await;
            arrow_with_enchantment(&b, $pvp, $shield, true, Some(Enchantment::$enchantment)).await;
        }
        #[tokio::test]
        #[ignore="requires stock vanilla 26.3"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            arrow_with_enchantment(&b, $pvp, $shield, true, Some(Enchantment::$enchantment)).await;
        }
    )*};
}
enchanted_cases! {
    (flame_ignites_player_on_hit, stock_flame_ignites_player_on_hit, true, false, Flame),
    (flame_ignition_reverted_on_shield_block, stock_flame_ignition_reverted_on_shield_block, true, true, Flame),
    (flame_skips_player_when_pvp_disabled, stock_flame_skips_player_when_pvp_disabled, false, false, Flame),
    (infinity_retains_plain_arrow, stock_infinity_retains_plain_arrow, true, false, Infinity),
}
