//! Shield edge cases inside the defensive pipeline: what a full block does to
//! armor wear and to the damage window, breaking the shield while it blocks,
//! explosions, and position-less sources. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/LivingEntity.java` `hurtServer`: `damage -= damageBlocked`
//!   happens before the window check, and the first-hit branch stores
//!   `lastHurt = damage` (the post-block value) and `damageCooldownTime = 20`
//!   before `actuallyHurt(damage)`; `applyItemBlocking` (no source position
//!   → angle π → never blocked; `blocksAttacks.hurtBlockingItem` runs before
//!   the return); `getDamageAfterArmorAbsorb` → `hurtArmor(source, 0)`;
//!   `doHurtEquipment` does nothing for `damage <= 0`; `entityEventForEquipmentBreak`
//!   (MAINHAND 47, OFFHAND 48); `onEquippedItemBroken` broadcasts it.
//! - `world/item/Items.java` SHIELD: durability 336, `BlocksAttacks(0.25F,
//!   1.0F, [DamageReduction(90, any type, 0, 1)], ItemDamageFunction(3, 1, 1),
//!   bypassed_by #bypasses_shield, SHIELD_BLOCK, SHIELD_BREAK)`.
//! - `world/item/component/BlocksAttacks.java` `onBlocked`, `hurtBlockingItem`
//!   (`ItemStack.hurtAndBreak(itemDamage, user, hand.asEquipmentSlot())`).
//! - `world/item/ItemStack.java` `hurtAndBreak`/`applyDamage` (break when
//!   damage >= max: `shrink(1)` then the break callback).
//! - `world/level/ServerExplosion.java` `hurtEntities` → `entity.hurtServer`;
//!   `world/entity/item/PrimedTnt.java` `explode`
//!   (`Explosion.getDefaultDamageSource`), `world/damagesource/DamageSources.java`
//!   `explosion(entity, cause)` (`player_explosion` when both exist);
//!   `DamageSource.getSourcePosition` (direct entity position).
use super::edge_defense_support::*;
use super::pvp_breaks::damaged;
use super::pvp_layers::{hit, prepare};
use super::pvp_support::{
    begin_exact, end_exact, living_flags, send_exact, settle_exact, ticks_exact,
};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// VANILLA: a frontal diamond sword hit on a raised shield is fully blocked
///   (7 blocked, `DamageReduction` factor 1); hurtServer continues with
///   `damage = 0`, so `actuallyHurt(0)` → `getDamageAfterArmorAbsorb` →
///   `Player.hurtArmor(source, 0)` → `doHurtEquipment` returns at
///   `damage > 0.0F` false. The shield wears `floor(1 + 7) = 8`.
/// EXPECT: health 20, every diamond armor piece at durability 0, shield 8,
///   `item.shield.block` heard by the attacker.
/// DETECTS: armor worn from the pre-block damage of a fully blocked hit.
async fn full_block_wears_no_armor(b: &Backend) {
    let mut items = DIAMOND_SET.to_vec();
    items.push((OFFHAND, "shield", 1));
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "diamond_sword", 1)], &items).await;
    raise_shield(b, &a, &d, OFFHAND, YAW_NEG_X).await;
    let (ae, _de) = hit(b, &a, &d).await;
    assert_health(&d, 20.0, "fully blocked sword hit");
    assert!(
        has_sound(&ae, "item.shield.block"),
        "block sound: {}",
        quiet(&ae)
    );
    let w = wear(b, &d, &[HEAD, CHEST, LEGS, FEET, OFFHAND]).await;
    assert_eq!(
        w,
        vec![Some(0), Some(0), Some(0), Some(0), Some(8)],
        "armor untouched, shield wears 8"
    );
    a.assert_healthy();
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn full_shield_block_wears_no_armor() {
    let b = Backend::smolmc(Spec::survival()).await;
    full_block_wears_no_armor(&b).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_full_shield_block_wears_no_armor() {
    let b = Backend::stock("smolmc-flat").await;
    full_block_wears_no_armor(&b).await;
}

/// VANILLA: LivingEntity.hurtServer, first hit (window closed): `lastHurt =
///   damage` AFTER `damage -= damageBlocked`, so a fully blocked punch stores
///   `lastHurt = 0` and `damageCooldownTime = 20`. Six player ticks later
///   (`damageCooldownTime` 14 > 10) the shield is lowered and an unblocked
///   1.0 punch takes the in-window branch: `1.0 > 0` → `actuallyHurt(1.0 - 0)`
///   with `tookFullDamage = false` (no `broadcastDamageEvent`, no knockback,
///   no hurt sound).
/// PATH: handleAttack → Player.attack (fist, delay 5 ticks, full after 6) →
///   ServerPlayer.hurtServer → LivingEntity.hurtServer.
/// EXPECT: after the blocked punch health 20 and a block sound; after the
///   second punch health 19.0, no DamageEvent for the defender, no
///   `entity.player.hurt` sound for the attacker.
/// WHY: the stock run uses the exact player-tick driver (`pvp_support`), so
///   the 6-tick gap is exact on both backends; the window has 3 ticks of
///   margin either way.
/// DETECTS: a fully blocked hit that does not open the damage window, or
///   that stores the pre-block damage as `lastHurt` (the second punch would
///   then be rejected).
async fn blocked_hit_opens_window(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[], &[(OFFHAND, "shield", 1)]).await;
    raise_shield(b, &a, &d, OFFHAND, YAW_NEG_X).await;
    begin_exact(b).await;
    let am = a.mark();
    send_exact(b, &a, vec![out::attack(d.entity()), out::client_tick_end()]).await;
    ticks_exact(b, 1).await;
    send_exact(
        b,
        &d,
        vec![
            out::player_action(out::RELEASE_USE_ITEM, [0, 0, 0], 0, 2),
            out::client_tick_end(),
        ],
    )
    .await;
    ticks_exact(b, 5).await;
    settle_exact(b).await;
    let first = a.events_since(am);
    assert!(
        has_sound(&first, "item.shield.block"),
        "PRECONDITION: first punch blocked: {}",
        quiet(&first)
    );
    assert_health(&d, 20.0, "PRECONDITION: blocked punch deals nothing");
    assert_eq!(
        living_flags(&a, d.entity()) & 1,
        0,
        "PRECONDITION: shield lowered before the second punch"
    );
    let am2 = a.mark();
    let dm2 = d.mark();
    send_exact(b, &a, vec![out::attack(d.entity()), out::client_tick_end()]).await;
    ticks_exact(b, 2).await;
    settle_exact(b).await;
    end_exact(b).await;
    let (ae, de) = (a.events_since(am2), d.events_since(dm2));
    assert_health(
        &d,
        19.0,
        "unblocked punch 6 ticks after a fully blocked one: in-window difference 1.0 - 0",
    );
    assert!(
        damage_events(&de, d.entity()).is_empty(),
        "in-window hit (tookFullDamage false) sends no DamageEvent: {}",
        quiet(&de)
    );
    assert!(
        !has_sound(&ae, "entity.player.hurt"),
        "no hurt sound for an in-window hit: {}",
        quiet(&ae)
    );
    a.assert_healthy();
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn fully_blocked_hit_opens_window_with_zero_last_hurt() {
    let b = Backend::smolmc(Spec::survival()).await;
    blocked_hit_opens_window(&b).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_fully_blocked_hit_opens_window_with_zero_last_hurt() {
    let b = Backend::stock("smolmc-flat").await;
    blocked_hit_opens_window(&b).await;
}

/// VANILLA: applyItemBlocking → `hurtBlockingItem` → `hurtAndBreak(8, user,
///   hand.asEquipmentSlot())`: a shield at damage 335 (max 336) reaches 343
///   and breaks: the stack shrinks to empty, `onEquippedItemBroken` →
///   `broadcastEntityEvent(this, 48 | 47)` (off hand / main hand), sent to
///   trackers and the player itself. The 7 damage was already resolved as
///   blocked, so health stays 20. Trap: hurtServer then reads
///   `itemInUse.get(BLOCKS_ATTACKS)` from the use-item stack captured before
///   blocking, which is now empty; `DataComponentHolder.get` goes through
///   `ItemStack.getComponents()`, which is `DataComponentMap.EMPTY` for an
///   empty stack, so `blocksAttacks` is null: no `onBlocked` (no block
///   sound) and `level.broadcastDamageEvent` runs instead (a
///   `player_attack` DamageEvent at 20 health); `tookFullDamage` → hurt
///   sound for others; no knockback (`fullyBlocked`).
/// EXPECT: slot empty; exactly one entity event 48 (off hand) or 47 (main
///   hand) for the defender at both clients; health 20; one player_attack
///   DamageEvent; no `item.shield.block`; attacker hears `entity.player.hurt`.
/// DETECTS: shield not breaking while blocking, wrong slot event, damage
///   leaking through when the blocking item breaks, block feedback taken
///   from the broken stack.
async fn shield_breaks_while_blocking(b: &Backend, slot: usize, event: i8) {
    let (a, d) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "diamond_sword", 1)],
        &[(slot, "shield", 1)],
    )
    .await;
    damaged(b, &d, DEFENDER, slot, "shield", 335).await;
    raise_shield(b, &a, &d, slot, YAW_NEG_X).await;
    let (ae, de) = hit(b, &a, &d).await;
    assert_health(&d, 20.0, "hit blocked by the breaking shield");
    assert!(
        !has_sound(&ae, "item.shield.block"),
        "no block sound once the used stack is empty: {}",
        quiet(&ae)
    );
    let ty = player_attack_type(&d);
    let evs: Vec<i32> = damage_events(&de, d.entity())
        .into_iter()
        .map(|(t, ..)| t)
        .collect();
    assert_eq!(
        evs,
        vec![ty],
        "one player_attack DamageEvent at full health: {}",
        quiet(&de)
    );
    assert!(
        has_sound(&ae, "entity.player.hurt"),
        "attacker hears the hurt sound: {}",
        quiet(&ae)
    );
    b.refresh_inventory(&d).await;
    assert!(
        d.st().inventory[slot].is_empty(),
        "shield in slot {slot} broke: {}",
        slot_show(&d, slot)
    );
    for (who, ev) in [("defender", &de), ("attacker", &ae)] {
        let n = entity_events(ev, d.entity())
            .iter()
            .filter(|&&e| e == event)
            .count();
        assert_eq!(
            n,
            1,
            "{who} receives equipment break event {event}: {}",
            quiet(ev)
        );
    }
    a.assert_healthy();
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn offhand_shield_breaks_while_blocking_event_48() {
    let b = Backend::smolmc(Spec::survival()).await;
    shield_breaks_while_blocking(&b, OFFHAND, 48).await;
}
#[tokio::test(start_paused = true)]
async fn mainhand_shield_breaks_while_blocking_event_47() {
    let b = Backend::smolmc(Spec::survival()).await;
    shield_breaks_while_blocking(&b, HOTBAR0, 47).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_offhand_shield_breaks_while_blocking_event_48() {
    let b = Backend::stock("smolmc-flat").await;
    shield_breaks_while_blocking(&b, OFFHAND, 48).await;
}

/// VANILLA: PrimedTnt.explode → `Explosion.getDefaultDamageSource` →
///   `DamageSources.explosion(tnt, owner)`; TNT lit with flint and steel by a
///   player is owned by that player → `player_explosion`. ServerExplosion.
///   hurtEntities calls `hurtServer`, so the shield path runs: the source
///   position is the TNT entity (4.5, 64, 0.5), two blocks along +x from the
///   defender. Facing +x (yaw -90) the horizontal angle is 0 → fully blocked
///   (health 20, no DamageEvent, `item.shield.block`, shield wear
///   `floor(1 + blocked) > 0` because any non-peaceful TNT hit at this range
///   exceeds the threshold 3). Facing -x (yaw 90) the angle is π → not
///   blocked: health drops, a `player_explosion` DamageEvent, shield wear 0.
/// EXPECT: as above, for each facing.
/// DETECTS: shields ignoring explosions, blocking explosions from behind,
///   wrong explosion damage type for an owned TNT.
/// LIMITS: the exact explosion damage (exposure, difficulty scaling, the
///   primed TNT's random initial drift) is not asserted, only the blocked /
///   not blocked split and the wear sign. The defender wears full diamond
///   armor so an unblocked hit (about 19.9 at Easy without armor) cannot
///   kill it and drop the shield.
async fn shield_vs_tnt(b: &Backend, yaw: f32, blocked: bool) {
    let mut items = DIAMOND_SET.to_vec();
    items.push((OFFHAND, "shield", 1));
    let (a, d) = prepare(b, yaw, &[(HOTBAR0, "flint_and_steel", 1)], &items).await;
    b.set_block([4, 64, 0], "tnt", &[]).await;
    b.tick_bulk(2).await;
    raise_shield(b, &a, &d, OFFHAND, yaw).await;
    let (am, dm) = (a.mark(), d.mark());
    a.send_all(vec![
        out::use_item_on(0, [4, 64, 0], 4, [0.0, 0.5, 0.5], false, 3),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.until(&d, 100, "TNT explosion packet", |st| {
        st.events[dm..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::Explode { .. }))
    })
    .await;
    b.tick(1).await;
    let de = d.events_since(dm);
    let _ = a.events_since(am);
    let shield_wear = wear(b, &d, &[OFFHAND]).await[0];
    if blocked {
        assert_health(&d, 20.0, "explosion in front of a raised shield");
        assert!(
            damage_events(&de, d.entity()).is_empty(),
            "blocked explosion sends no DamageEvent: {}",
            quiet(&de)
        );
        assert!(
            has_sound(&de, "item.shield.block"),
            "block sound: {}",
            quiet(&de)
        );
        assert!(
            shield_wear.is_some_and(|w| w > 0),
            "shield wears from a blocked explosion: {shield_wear:?}"
        );
        assert_eq!(
            wear(b, &d, &ARMOR_SLOTS).await,
            vec![Some(0); 4],
            "fully blocked explosion wears no armor"
        );
    } else {
        assert!(
            health(&d) < 20.0,
            "explosion behind a raised shield hurts: {}",
            quiet(&de)
        );
        assert_eq!(
            dtype_names(&d, &de, d.entity()),
            vec!["minecraft:player_explosion".to_string()],
            "owned TNT damage type: {}",
            quiet(&de)
        );
        assert!(
            !has_sound(&de, "item.shield.block"),
            "no block sound from behind"
        );
        assert_eq!(shield_wear, Some(0), "no shield wear from behind");
    }
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn raised_shield_blocks_tnt_in_front() {
    let b = Backend::smolmc(Spec::survival()).await;
    shield_vs_tnt(&b, YAW_POS_X, true).await;
}
#[tokio::test(start_paused = true)]
async fn raised_shield_does_not_block_tnt_behind() {
    let b = Backend::smolmc(Spec::survival()).await;
    shield_vs_tnt(&b, YAW_NEG_X, false).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_raised_shield_blocks_tnt_in_front() {
    let b = Backend::stock("smolmc-flat").await;
    shield_vs_tnt(&b, YAW_POS_X, true).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_raised_shield_does_not_block_tnt_behind() {
    let b = Backend::stock("smolmc-flat").await;
    shield_vs_tnt(&b, YAW_NEG_X, false).await;
}

/// VANILLA: `damageSources().hotFloor()` has no entity and no position, so
///   applyItemBlocking uses angle π (> 90°) and blocks nothing; `hot_floor`
///   is also in `#bypasses_shield` (`bypassed_by`). `hurtBlockingItem` is
///   only reached with a position-carrying, non-bypassing source.
/// EXPECT: shield raised, unarmored, on magma: health 19.0, `hot_floor`
///   DamageEvent, shield wear 0, no block sound.
/// DETECTS: a raised shield absorbing environmental damage.
async fn shield_vs_magma(b: &Backend) {
    let (a, d) = prepare(b, YAW_POS_X, &[], &[(OFFHAND, "shield", 1)]).await;
    b.set_block([4, 63, 0], "magma_block", &[]).await;
    b.tick_bulk(2).await;
    raise_shield(b, &a, &d, OFFHAND, YAW_POS_X).await;
    let hot = dtype(&d, "hot_floor");
    let m = d.mark();
    step(b, &d, [3.5, 64.0, 0.5], true).await;
    one_tick_in(b, &d, [4.5, 64.0, 0.5], [3.5, 64.0, 0.5], true).await;
    let ev = d.events_since(m);
    assert_eq!(
        health_after_first(&ev, d.entity(), hot),
        Some(19.0),
        "magma under a raised shield: {}",
        quiet(&ev)
    );
    assert!(
        !has_sound(&ev, "item.shield.block"),
        "no block sound: {}",
        quiet(&ev)
    );
    assert_eq!(
        wear(b, &d, &[OFFHAND]).await,
        vec![Some(0)],
        "shield not worn by position-less damage"
    );
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn raised_shield_does_not_block_magma() {
    let b = Backend::smolmc(Spec::survival()).await;
    shield_vs_magma(&b).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_raised_shield_does_not_block_magma() {
    let b = Backend::stock("smolmc-flat").await;
    shield_vs_magma(&b).await;
}
