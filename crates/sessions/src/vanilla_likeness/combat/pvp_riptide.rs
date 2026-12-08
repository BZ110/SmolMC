//! Riptide activation, held trident wear, and contact with another player.

use super::pvp_layers::{equip_enchantment, expect_slot, prepare};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

fn flags(observer: &Client, player: i32) -> i8 {
    match observer
        .st()
        .entities
        .get(&player)
        .and_then(|e| e.meta.get(&8))
    {
        Some(MetaValue::Byte(flags)) => *flags,
        None => 0,
        other => panic!("unexpected LivingEntity flags {other:?}"),
    }
}

fn has_trident(events: &[Event]) -> bool {
    events.iter().any(|event|
        matches!(event.pkt, Cb::AddEntity { kind, .. } if kind == vanilla::entity_type("trident")))
}

#[derive(Clone, Copy)]
enum Target {
    Clear,
    Contact { pvp: bool },
}

/// VANILLA: TridentItem.use/releaseUsing, Player.startAutoSpinAttack,
/// LivingEntity.checkAutoSpinAttack, Player.doAutoAttackOnTouch and
/// Player.attack. See also data/minecraft/enchantment/riptide.json.
/// PATH: verify the enchanted stack, then use and release in a dry position
/// or while submerged. In the contact case, use a real move packet to bring
/// the second player's hitbox into the spinning player's hitbox.
/// EXPECT: dry use never activates. Wet release keeps the trident, takes
/// one durability, sets the spin flag, and emits the level's sound without
/// spawning a thrown trident. First contact attacks with base damage eight
/// and ends the spin. A successful contact costs an additional durability.
/// The PvP rule still prevents damage and additional wear.
/// DETECTS: dry activation, dropping Riptide as a projectile, wrong spin
/// metadata or sound, repeated contact damage, and bypassing the PvP rule.
/// LIMITS: no passenger, falling critical, other enchantment, armor, or
/// collision during initial activation. Movement is reported by the client.
async fn riptide(b: &Backend, level: i32, wet: bool, target: Target) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "trident", 1)], &[]).await;
    equip_enchantment(b, &a, "riptide", level).await;
    let clear_position = [5.5, 64.0, 0.5];
    b.move_player(&d, "PvpDefender", clear_position, Some((YAW_NEG_X, 0.0)))
        .await;
    d.send_all(vec![
        out::move_pos_rot(clear_position, YAW_NEG_X, 0.0, true),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    if let Target::Contact { pvp: false } = target
        && let Backend::Stock(s) = b
    {
        s.run("gamerule pvp false", "pvp").await;
    }
    if wet {
        for y in [64, 65] {
            b.set_block([0, y, 0], "water", &[("level", "0")]).await;
        }
        b.tick_bulk(4).await;
        b.until(
            &a,
            12,
            "PRECONDITION attacker oxygen falling underwater",
            |st| matches!(st.self_meta.get(&1), Some(MetaValue::Int(air)) if *air < 300),
        )
        .await;
    }

    let am = a.mark();
    a.send_all(vec![
        out::use_item(0, 1, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(13).await;
    assert_eq!(
        flags(&d, a.entity()) & 1 != 0,
        wet,
        "Riptide can begin use only while wet"
    );
    let release_mark = d.mark();
    a.send_all(vec![
        out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
        out::client_tick_end(),
    ]);
    if !b.is_stock() {
        b.quiet().await;
    }
    b.tick(1).await;
    let spin_marks = d.events_since(release_mark);
    let sound = format!("item.trident.riptide_{level}");
    let sound_id = vanilla::sound(&sound);
    let inline_name = format!("minecraft:{sound}");
    let launches = spin_marks
        .iter()
        .filter(|event| match &event.pkt {
            Cb::SoundEntity {
                sound,
                inline,
                source: SRC_PLAYERS,
                id,
                volume: 1.0,
                pitch: 1.0,
                ..
            } if *id == a.entity() => inline
                .as_deref()
                .map_or(*sound == sound_id, |name| name == inline_name),
            _ => false,
        })
        .count();
    assert_eq!(
        launches,
        usize::from(wet),
        "Riptide launch sound:\n{}",
        quiet(&spin_marks)
    );
    let spun = spin_marks.iter().any(|event| {
        matches!(&event.pkt,
        Cb::EntityData { id, values } if *id == a.entity() && values.iter().any(|entry|
            matches!(entry, (8, MetaValue::Byte(flags)) if flags & 4 != 0)))
    });
    assert_eq!(
        spun,
        wet,
        "Riptide spin update only while wet:\n{}",
        quiet(&spin_marks)
    );
    assert!(
        !has_trident(&a.events_since(am)),
        "Riptide never launches a thrown trident"
    );
    assert_health(&d, 20.0, "target was outside contact on release");

    let wear = if let Target::Contact { pvp } = target {
        assert_ne!(
            flags(&d, a.entity()) & 4,
            0,
            "PRECONDITION contact before the spin expires"
        );
        let spin_pos = d
            .st()
            .entities
            .get(&a.entity())
            .expect("tracked spinning player")
            .pos;
        let mark = d.mark();
        // Both bounding boxes overlap on all axes at this location.
        d.send_all(vec![
            out::move_pos_rot(spin_pos, YAW_NEG_X, 0.0, false),
            out::client_tick_end(),
        ]);
        b.quiet().await;
        b.tick_bulk(3).await;
        assert_health(&d, if pvp { 12.0 } else { 20.0 }, "Riptide player contact");
        let confirm = if pvp {
            vec![(player_attack_type(&d), a.entity(), a.entity(), None)]
        } else {
            vec![]
        };
        let events = d.events_since(mark);
        assert_eq!(
            damage_events(&events, d.entity()),
            confirm,
            "contact damage source:\n{}",
            quiet(&events)
        );
        assert_eq!(
            flags(&d, a.entity()) & 4,
            0,
            "first living target ends the spin"
        );
        if pvp { 2 } else { 1 }
    } else {
        i32::from(wet)
    };
    b.refresh_inventory(&a).await;
    expect_slot(
        &a,
        HOTBAR0,
        "trident",
        wear,
        "Riptide keeps the weapon and exact wear",
    );
    a.assert_healthy();
    d.assert_healthy();
}

macro_rules! case {
    ($name:ident, $stock:ident, $level:literal, $wet:literal, $target:expr, $pvp:literal) => {
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let b = Backend::smolmc(Spec {
                pvp: $pvp,
                ..Spec::survival()
            })
            .await;
            riptide(&b, $level, $wet, $target).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            riptide(&Backend::stock("smolmc-flat").await, $level, $wet, $target).await;
        }
    };
}
case!(
    dry_rejection,
    stock_dry_rejection,
    1,
    false,
    Target::Clear,
    true
);
case!(
    wet_level_one,
    stock_wet_level_one,
    1,
    true,
    Target::Clear,
    true
);
case!(
    wet_level_two,
    stock_wet_level_two,
    2,
    true,
    Target::Clear,
    true
);
case!(
    wet_level_three,
    stock_wet_level_three,
    3,
    true,
    Target::Clear,
    true
);
case!(
    player_contact,
    stock_player_contact,
    1,
    true,
    Target::Contact { pvp: true },
    true
);
case!(
    protected_player_contact,
    stock_protected_player_contact,
    1,
    true,
    Target::Contact { pvp: false },
    false
);
