//! Enchantment effects with combat consequences that no wave-1 or wave-2
//! slice covers (audit slice): Frost Walker's `damage_immunity` and Lunge's
//! `post_piercing_attack`, which `Player.attack` runs after every melee
//! attack. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/` and `unz/data/minecraft/`):
//! - `enchantment/frost_walker.json` `minecraft:damage_immunity`: requires a
//!   damage source in `#burn_from_stepping` and not in
//!   `#bypasses_invulnerability`; slots `feet`.
//!   `tags/damage_type/burn_from_stepping.json`: `campfire`, `hot_floor`,
//!   `sulfur_cube_hot`.
//! - `world/entity/LivingEntity.java` `isInvulnerableTo` →
//!   `EnchantmentHelper.isImmuneToDamage` (`runIterationOnEquipment`: only
//!   items in a slot the enchantment lists). `LivingEntity.hurtServer` and
//!   `Player.hurtServer` return false; `DamageCommand` then fails with
//!   `commands.damage.invulnerable`.
//! - `enchantment/lunge.json` `minecraft:post_piercing_attack`:
//!   `change_item_damage` 1, `apply_exhaustion` 4·level, `apply_impulse`,
//!   `play_sound` [`item.spear.lunge_1`, `_2`, `_3`] volume 1 pitch 1;
//!   requirements: not riding, not fall flying, not in water, and (not a
//!   player, or creative, or food >= 7).
//! - `world/entity/player/Player.java` `attack`: `postPiercingAttack()` runs
//!   after the hurt attempt whether or not it hurt;
//!   `EnchantmentHelper.doPostPiercingAttackEffects` iterates only the
//!   MAINHAND weapon (`runIterationOnItem(getWeaponItem(), MAINHAND, ...)`,
//!   no supported-item check). `enchantment/effects/PlaySoundEffect.java`:
//!   sound index `clamp(level - 1, 0, size - 1)` at the user's position,
//!   source `getSoundSource()` (PLAYERS). `ChangeItemDamage` →
//!   `ItemStack.hurtAndBreak(1)`. The attack itself wears a sword by 1
//!   (`component/Weapon.java` `itemDamagePerAttack`, `ItemStack.postHurtEnemy`)
//!   only when it hurt.
use super::edge_audit_support::*;
use super::edge_death_common::{ATTACKER, DEFENDER, damage, duelists};
use super::edge_defense_support::{dtype, health_after_first, wear};
use super::edge_defense_tags::magma_one_tick;
use super::edge_mobs_support::dual;
use super::pvp_layers::hit;
use super::pvp_support::{begin_exact, end_exact, equip, send_exact, settle_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const FW_BOOTS: &str = "leather_boots[enchantments={\"minecraft:frost_walker\":1}]";

// ---------------------------------------------------------------- frost walker

/// VANILLA: module docs (Frost Walker `damage_immunity`).
/// EXPECT: with Frost Walker I boots worn: `/damage 1 hot_floor` and
///   `/damage 1 campfire` are rejected (`commands.damage.invulnerable`), no
///   DamageEvent, health 20.0; `/damage 1 generic` (not burn_from_stepping,
///   bypasses armor) applies: SetHealth 19.0. With the same boots held in the
///   main hand instead, `/damage 1 hot_floor` applies: 19.0 (no armor worn).
/// DETECTS: Frost Walker immunity missing, applied to every fire type, or
///   applied from a non-feet slot.
async fn frost_walker(b: &Backend, worn: bool, ty: &str, immune: bool) {
    let (a, d) = duelists(b, &[], &[]).await;
    let slot = if worn { FEET } else { HOTBAR0 };
    equip(b, &d, DEFENDER, &[(slot, FW_BOOTS, 1)]).await;
    b.tick_bulk(2).await;
    let dm = d.mark();
    if immune {
        damage_rejected(b, &a, DEFENDER, 1.0, ty).await;
        b.tick_bulk(3).await;
        let dev = d.events_since(dm);
        assert!(
            damage_events(&dev, d.entity()).is_empty(),
            "Frost Walker boots make {ty} harmless: {}",
            quiet(&dev)
        );
        assert_health(&d, 20.0, &format!("{ty} with Frost Walker boots"));
    } else {
        damage(b, &a, DEFENDER, 1.0, ty, None).await;
        b.tick_bulk(2).await;
        let dev = d.events_since(dm);
        assert_eq!(
            health_after_first(&dev, d.entity(), dtype(&d, ty)),
            Some(19.0),
            "{ty}, boots worn: {worn}: {}",
            quiet(&dev)
        );
    }
    a.assert_healthy();
    d.assert_healthy();
}
async fn fw_hot_floor(b: &Backend) {
    frost_walker(b, true, "hot_floor", true).await;
}
async fn fw_campfire(b: &Backend) {
    frost_walker(b, true, "campfire", true).await;
}
async fn fw_generic(b: &Backend) {
    frost_walker(b, true, "generic", false).await;
}
async fn fw_in_hand_hot_floor(b: &Backend) {
    frost_walker(b, false, "hot_floor", false).await;
}

/// VANILLA: module docs; `MagmaBlock.stepOn` → `hurt(hotFloor(), 1.0F)` is
///   cancelled by `isInvulnerableTo` for a wearer of Frost Walker boots.
///   The defender stands on magma for one exact player tick
///   (`edge_defense_tags::magma_one_tick`).
/// EXPECT: no `hot_floor` DamageEvent and health 20.0 three ticks later.
/// DETECTS: Frost Walker not protecting against real magma contact.
async fn fw_magma_contact(b: &Backend) {
    let (_a, d) = duelists(b, &[], &[]).await;
    equip(b, &d, DEFENDER, &[(FEET, FW_BOOTS, 1)]).await;
    let dm = d.mark();
    magma_one_tick(b, &d).await;
    b.tick_bulk(3).await;
    let dev = d.events_since(dm);
    assert_eq!(
        count_hits(&d, &dev, d.entity(), "hot_floor"),
        0,
        "Frost Walker on magma: {}",
        quiet(&dev)
    );
    assert_health(&d, 20.0, "Frost Walker on magma");
    d.assert_healthy();
}

// ----------------------------------------------------------------------- lunge

/// VANILLA: module docs (Lunge `post_piercing_attack` from `Player.attack`).
///   The attacker (food 17 on SmolMC, 20 on stock: both >= 7) holds a
///   diamond sword with `lunge` at `level` (or a plain sword with the
///   enchanted one in the off hand) and punches the defender once at full
///   charge.
/// EXPECT: main-hand Lunge `level`: the defender hears
///   `item.spear.lunge_<level>` once, at the attacker's position
///   ((int)(x·8): (4, 512, 4)), source PLAYERS, volume 1.0, pitch 1.0; the
///   main-hand sword's durability damage is 2 (1 for the hit, 1 from
///   `change_item_damage`). Off-hand Lunge: no lunge sound, main hand 1,
///   off hand 0.
/// DETECTS: Lunge ignored on plain melee attacks, applied from the off hand,
///   the wrong sound per level, missing extra durability.
async fn lunge(b: &Backend, level: i32, offhand: bool) {
    let spec = format!("diamond_sword[enchantments={{\"minecraft:lunge\":{level}}}]");
    let items: Vec<(usize, &str, i32)> = if offhand {
        vec![(HOTBAR0, "diamond_sword", 1), (OFFHAND, spec.as_str(), 1)]
    } else {
        vec![(HOTBAR0, spec.as_str(), 1)]
    };
    let (a, d) = duelists(b, &[], &[]).await;
    equip(b, &a, ATTACKER, &items).await;
    b.tick_bulk(CHARGE).await;
    let dm = d.mark();
    hit(b, &a, &d).await;
    let dev = d.events_since(dm);
    assert_health(
        &d,
        13.0,
        "PRECONDITION: full-strength diamond sword hit (7)",
    );
    let lunges: Vec<_> = sounds(&dev)
        .into_iter()
        .filter(|s| s.name.starts_with("item.spear.lunge"))
        .collect();
    if offhand {
        assert!(
            lunges.is_empty(),
            "off-hand Lunge must not fire: {:?}",
            sound_rows(&lunges)
        );
        assert_eq!(
            wear(b, &a, &[HOTBAR0, OFFHAND]).await,
            vec![Some(1), Some(0)],
            "main hand 1, off hand 0"
        );
    } else {
        let want = vec![(
            format!("item.spear.lunge_{level}"),
            SRC_PLAYERS,
            sound_pos(A_POS),
            1.0f32,
            1.0f32,
        )];
        assert_eq!(
            sound_rows(&lunges),
            want,
            "Lunge {level} sound heard by the defender: {}",
            quiet(&dev)
        );
        assert_eq!(
            wear(b, &a, &[HOTBAR0]).await,
            vec![Some(2)],
            "sword wear: hit 1 + Lunge 1"
        );
    }
    a.assert_healthy();
    d.assert_healthy();
}
async fn lunge_one(b: &Backend) {
    lunge(b, 1, false).await;
}
async fn lunge_three(b: &Backend) {
    lunge(b, 3, false).await;
}
async fn lunge_offhand(b: &Backend) {
    lunge(b, 1, true).await;
}

/// VANILLA: `Player.attack` calls `postPiercingAttack()` after the hurt
///   attempt even when `hurtOrSimulate` fails (then it plays
///   `PLAYER_ATTACK_NODAMAGE` and skips `itemAttackInteraction`, so the
///   sword is not worn by the hit). A second attack 2 ticks after the first
///   is weaker (scale (2 + 0.5)/12.5) than the first hit's 7.0, so the
///   defender's damage cooldown rejects it. Both attacks go through the
///   exact player-tick driver (2 player ticks apart).
/// EXPECT: after the second attack the defender is still at 13.0, the
///   defender hears `entity.player.attack.nodamage` and a second
///   `item.spear.lunge_1`, and the sword's durability damage is 3 (2 + 1
///   from Lunge only).
/// DETECTS: Lunge only firing on successful hits, or the rejected hit
///   wearing the weapon.
async fn lunge_on_rejected_hit(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    equip(
        b,
        &a,
        ATTACKER,
        &[(
            HOTBAR0,
            "diamond_sword[enchantments={\"minecraft:lunge\":1}]",
            1,
        )],
    )
    .await;
    b.tick_bulk(CHARGE).await;
    begin_exact(b).await;
    send_exact(b, &a, vec![out::attack(d.entity()), out::client_tick_end()]).await;
    ticks_exact(b, 2).await;
    settle_exact(b).await;
    assert_health(&d, 13.0, "PRECONDITION: first hit 7");
    let dm = d.mark();
    send_exact(b, &a, vec![out::attack(d.entity()), out::client_tick_end()]).await;
    ticks_exact(b, 2).await;
    settle_exact(b).await;
    end_exact(b).await;
    b.tick_bulk(2).await;
    let dev = d.events_since(dm);
    assert_health(&d, 13.0, "second hit inside the damage cooldown");
    let names = sound_names(&dev);
    assert!(
        names.iter().any(|n| n == "entity.player.attack.nodamage"),
        "nodamage for the rejected hit: {names:?}"
    );
    assert_eq!(
        names
            .iter()
            .filter(|n| n.starts_with("item.spear.lunge"))
            .count(),
        1,
        "Lunge fires on the rejected hit too: {names:?}"
    );
    assert_eq!(
        wear(b, &a, &[HOTBAR0]).await,
        vec![Some(3)],
        "sword wear after a hit and a rejected hit"
    );
    a.assert_healthy();
    d.assert_healthy();
}

dual! {
    frost_walker_boots_make_hot_floor_harmless / stock_frost_walker_boots_make_hot_floor_harmless => fw_hot_floor();
    frost_walker_boots_make_campfire_harmless / stock_frost_walker_boots_make_campfire_harmless => fw_campfire();
    frost_walker_boots_do_not_stop_generic_damage / stock_frost_walker_boots_do_not_stop_generic_damage => fw_generic();
    frost_walker_boots_in_hand_do_not_protect / stock_frost_walker_boots_in_hand_do_not_protect => fw_in_hand_hot_floor();
    frost_walker_boots_protect_on_magma / stock_frost_walker_boots_protect_on_magma => fw_magma_contact();
    lunge_one_on_sword_hit_plays_lunge_1_and_wears_twice / stock_lunge_one_on_sword_hit_plays_lunge_1_and_wears_twice => lunge_one();
    lunge_three_on_sword_hit_plays_lunge_3 / stock_lunge_three_on_sword_hit_plays_lunge_3 => lunge_three();
    offhand_lunge_does_nothing / stock_offhand_lunge_does_nothing => lunge_offhand();
    lunge_fires_on_rejected_hit / stock_lunge_fires_on_rejected_hit => lunge_on_rejected_hit();
}
