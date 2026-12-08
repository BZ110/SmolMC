//! Server-side spear contact during sustained use.

use super::pvp_layers::{expect_slot, prepare};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const WOOD_SPEAR: &str = "wooden_spear";
const BELOW_THRESHOLD: f64 = 936.0 / 4096.0;
const ABOVE_THRESHOLD: f64 = 960.0 / 4096.0;

#[derive(Clone, Copy)]
enum Contact {
    BelowSpeed,
    AboveSpeed,
    BeforeWindup,
    AtWindup,
    LastActiveTick,
    Expired,
    Released,
    PvpDisabled,
}

/// VANILLA: Item.Properties.spear, Items.WOODEN_SPEAR, Item.use,
/// ItemStack.onUseTick, KineticWeapon.damageEntities and Condition.test,
/// ServerPlayer.getKnownSpeed, and Player.stabAttack.
/// PATH: hold use facing away during windup. One real movement packet
/// rotates into range and supplies known movement along the line of sight.
/// EXPECT: wooden spear needs 15 through 315 elapsed use ticks and relative
/// speed >= 4.6 blocks per second while held. Contact above that threshold
/// deals four points of spear damage and wears the spear once. Releasing
/// use or disabling PvP prevents the hit.
/// WHY: the speeds straddle 4.6 and are below the separate 5.1 knockback
/// condition. Damage is the base attack attribute 1 plus floor(speed*0.7).
/// DETECTS: damage before windup, wrong speed test, treating contact as a
/// manual STAB action, and damage after use has been released.
/// LIMITS: dry grounded player, stationary target, no enchantments or
/// mount. Exact windup checks use the virtual clock.
async fn contact(b: &Backend, branch: Contact) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, WOOD_SPEAR, 1)], &[]).await;
    b.move_player(&d, "PvpDefender", [3.5, 64.0, 0.5], Some((YAW_NEG_X, 0.0)))
        .await;
    d.send_all(vec![
        out::move_pos_rot([3.5, 64.0, 0.5], YAW_NEG_X, 0.0, true),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(2).await;
    assert_eq!(
        a.st()
            .entities
            .get(&d.entity())
            .expect("tracked opponent")
            .pos,
        [3.5, 64.0, 0.5]
    );
    if matches!(branch, Contact::PvpDisabled)
        && let Backend::Stock(s) = b
    {
        s.run("gamerule pvp false", "pvp").await;
    }

    let d_mark = d.mark();
    a.send_all(vec![
        out::use_item(0, 1, YAW_NEG_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    let windup = match branch {
        Contact::BeforeWindup => 14,
        Contact::AtWindup => 15,
        Contact::LastActiveTick => 315,
        Contact::Expired => 316,
        _ => 22,
    };
    b.tick_bulk(windup).await;
    let using = |client: &Client, entity: i32| {
        matches!(client.st().entities.get(&entity).and_then(|e| e.meta.get(&8)),
            Some(MetaValue::Byte(flags)) if flags & 1 != 0)
    };
    assert!(using(&d, a.entity()), "PRECONDITION using spear");
    assert!(
        has_sound(&d.events_since(d_mark), "item.spear_wood.use"),
        "observed spear use sound"
    );
    assert_health(&d, 20.0, "no contact while facing away");

    if matches!(branch, Contact::Released) {
        a.send_all(vec![
            out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
            out::client_tick_end(),
        ]);
        b.quiet().await;
        b.tick_bulk(1).await;
        assert!(
            !using(&d, a.entity()),
            "PRECONDITION release cleared use state"
        );
    }

    let step = if matches!(branch, Contact::BelowSpeed) {
        BELOW_THRESHOLD
    } else {
        ABOVE_THRESHOLD
    };
    let am = a.mark();
    let dm = d.mark();
    a.send_all(vec![
        out::move_pos_rot([A_POS[0] + step, A_POS[1], A_POS[2]], YAW_POS_X, 0.0, true),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick(1).await;
    let expected_x = A_POS[0] + step;
    let observed_x = d
        .st()
        .entities
        .get(&a.entity())
        .expect("tracked wielder")
        .pos[0];
    assert!(
        (observed_x - expected_x).abs() <= 1.0 / 4096.0,
        "PRECONDITION server accepted movement, got {observed_x}"
    );
    let attacked = matches!(
        branch,
        Contact::AboveSpeed | Contact::AtWindup | Contact::LastActiveTick
    );
    assert_health(&d, if attacked { 16.0 } else { 20.0 }, "kinetic contact");
    let ty = d
        .st()
        .registry_index("minecraft:damage_type", "minecraft:spear")
        .expect("spear damage registry entry");
    let damage = if attacked {
        vec![(ty, a.entity(), a.entity(), None)]
    } else {
        vec![]
    };
    let incoming = d.events_since(dm);
    assert_eq!(
        damage_events(&incoming, d.entity()),
        damage,
        "kinetic hit source:\n{}",
        quiet(&incoming)
    );
    assert_eq!(
        damage_events(&a.events_since(am), d.entity()),
        damage,
        "attacker sees the same hit"
    );
    let feedback = incoming
        .iter()
        .filter(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 2 } if id == a.entity()))
        .count();
    assert_eq!(
        feedback,
        usize::from(attacked),
        "kinetic contact feedback on attacker's entity"
    );

    // An empty client tick clears the last reported movement. This ensures
    // the inventory refresh cannot create a second contact.
    a.send(out::client_tick_end());
    b.quiet().await;
    b.refresh_inventory(&a).await;
    expect_slot(
        &a,
        HOTBAR0,
        WOOD_SPEAR,
        i32::from(attacked),
        "kinetic contact durability",
    );
    a.assert_healthy();
    d.assert_healthy();
}

macro_rules! cases {
    ($(($test:ident, $branch:ident, $pvp:literal)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            let b = Backend::smolmc(Spec { pvp: $pvp, ..Spec::survival() }).await;
            contact(&b, Contact::$branch).await;
        }
    )*};
}
cases! {
    (below_relative_speed_threshold, BelowSpeed, true),
    (above_relative_speed_threshold, AboveSpeed, true),
    (fourteen_use_ticks_are_below_windup, BeforeWindup, true),
    (fifteen_use_ticks_allow_contact, AtWindup, true),
    (last_kinetic_damage_tick_allows_contact, LastActiveTick, true),
    (expired_kinetic_damage_window_rejects_contact, Expired, true),
    (release_cancels_contact, Released, true),
    (pvp_rule_prevents_contact_damage, PvpDisabled, false),
}

macro_rules! stock {
    ($(($test:ident, $branch:ident)),* $(,)?) => {$(
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $test() {
            contact(&Backend::stock("smolmc-flat").await, Contact::$branch).await;
        }
    )*};
}
stock! {
    (stock_below_relative_speed_threshold, BelowSpeed),
    (stock_above_relative_speed_threshold, AboveSpeed),
    (stock_release_cancels_contact, Released),
    (stock_pvp_rule_prevents_contact_damage, PvpDisabled),
}

/// VANILLA: LivingEntity.wasRecentlyStabbed/rememberStabbedEntity and
/// KineticWeapon.damageEntities remember the same target for ten game ticks.
/// PATH: make a real kinetic contact, then send a faster movement while
/// the ray still intersects that player. Keep the second known movement
/// through the end of the contact cooldown.
/// EXPECT: the faster approach has no effect during the contact cooldown.
/// It then deals the full new damage and charges one more durability.
/// WHY: the first attack deals four. The second can deal seven
/// (1 + floor(8.75*0.7)). Without the contact cooldown, even the ordinary
/// LivingEntity hurt cooldown would accept the stronger difference hit.
/// DETECTS: missing per-target cooldown, forgetting the first contact,
/// or suppressing that target for the entire use.
async fn same_target_contact(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, WOOD_SPEAR, 1)], &[]).await;
    let opponent_pos = [4.5, 64.0, 0.5];
    b.move_player(&d, "PvpDefender", opponent_pos, Some((YAW_NEG_X, 0.0)))
        .await;
    d.send_all(vec![
        out::move_pos_rot(opponent_pos, YAW_NEG_X, 0.0, true),
        out::client_tick_end(),
    ]);
    a.send_all(vec![
        out::use_item(0, 1, YAW_NEG_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(22).await;
    assert_eq!(
        a.st()
            .entities
            .get(&d.entity())
            .expect("tracked opponent")
            .pos,
        opponent_pos
    );
    assert!(
        matches!(d.st().entities.get(&a.entity()).and_then(|e| e.meta.get(&8)),
        Some(MetaValue::Byte(flags)) if flags & 1 != 0),
        "PRECONDITION using spear"
    );
    let first_x = A_POS[0] + ABOVE_THRESHOLD;
    a.send_all(vec![
        out::move_pos_rot([first_x, 64.0, 0.5], YAW_POS_X, 0.0, true),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick(1).await;
    assert_health(&d, 16.0, "first kinetic hit");

    let second = d.mark();
    b.tick_bulk(6).await;
    let second_x = first_x + 0.4375;
    a.send_all(vec![
        out::move_pos_rot([second_x, 64.0, 0.5], YAW_POS_X, 0.0, true),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick(1).await;
    let seen = d
        .st()
        .entities
        .get(&a.entity())
        .expect("tracked wielder")
        .pos;
    assert!(
        (seen[0] - second_x).abs() <= 1.0 / 4096.0,
        "PRECONDITION faster movement accepted: {seen:?}"
    );
    assert_health(
        &d,
        16.0,
        "stronger attack is blocked by the contact cooldown",
    );
    assert!(damage_events(&d.events_since(second), d.entity()).is_empty());

    b.tick_bulk(4).await;
    assert_health(&d, 9.0, "contact resumes after the cooldown");
    let spear = d
        .st()
        .registry_index("minecraft:damage_type", "minecraft:spear")
        .unwrap();
    assert_eq!(
        damage_events(&d.events_since(second), d.entity()),
        [(spear, a.entity(), a.entity(), None)]
    );
    a.send(out::client_tick_end());
    b.quiet().await;
    b.refresh_inventory(&a).await;
    expect_slot(
        &a,
        HOTBAR0,
        WOOD_SPEAR,
        2,
        "two real contacts wear the spear twice",
    );
    a.assert_healthy();
    d.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn stronger_repeat_respects_same_target_cooldown() {
    same_target_contact(&Backend::smolmc(Spec::survival()).await).await;
}

#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_stronger_repeat_respects_same_target_cooldown() {
    same_target_contact(&Backend::stock("smolmc-flat").await).await;
}
