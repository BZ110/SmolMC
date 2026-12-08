//! Custom `minecraft:blocks_attacks` on non-shield items (and on a shield
//! with a replaced component): block delay rounding, damage reductions
//! (type sets, partial base/factor, sum and clamp), the horizontal blocking
//! angle (45° and 180°, including position-less sources), the item-damage
//! function, `bypassed_by` and custom sounds. Awaiting independent
//! validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/item/Item.java` `use` (any stack with BLOCKS_ATTACKS starts
//!   using), `getUseDuration` (72000), `getUseAnimation` (BLOCK).
//! - `world/entity/LivingEntity.java` `getItemBlockingWith` (elapsed =
//!   `getUseDuration - useItemRemaining` must be `>= blockDelayTicks()`),
//!   `updateUsingItem` (`--useItemRemaining` once per tick),
//!   `applyItemBlocking` (no blocking for `damage <= 0`; `bypassed_by`;
//!   angle = `acos(dot(horizontal unit vector to the source position,
//!   view vector of yHeadRot))`, or `3.1415927410125732D` without a source
//!   position; `hurtBlockingItem(damageBlocked)`), `hurtServer` (blocked and
//!   BLOCKS_ATTACKS present → `onBlocked` instead of the DamageEvent; return
//!   `!blocked || damage > 0`).
//! - `world/item/component/BlocksAttacks.java`: codec defaults
//!   (`block_delay_seconds` 0, `disable_cooldown_scale` 1, one reduction
//!   `(90°, any type, base 0, factor 1)`, `ItemDamageFunction.DEFAULT
//!   (1, 0, 1)`, no `bypassed_by`, no sounds), `blockDelayTicks`
//!   (`Math.round(seconds * 20.0F)`), `resolveBlockedDamage` (sum of
//!   reductions, clamped to `[0, dealt]`), `DamageReduction.resolve`
//!   (`angle > 0.017453292F * horizontalBlockingAngle` → 0; type set
//!   mismatch → 0; else `clamp(base + factor * dealt, 0, dealt)`),
//!   `ItemDamageFunction.apply` (`dealt < threshold ? 0 : floor(base +
//!   factor * dealt)`), `onBlocked` / `disable` sounds (volume 1.0 / 0.8,
//!   pitch `0.8 + nextFloat() * 0.4`, source = user's sound source).
//! - `world/entity/player/Player.java` `attack` (`hurtOrSimulate` false →
//!   `entity.player.attack.nodamage`, no weapon wear).
//! - `server/commands/DamageCommand.java` (`/damage <t> <n> <type>`: no
//!   entity, no position).
//! - `data/minecraft/tags/damage_type/is_player_attack.json`
//!   (player_attack, spear, mace_smash).
//!
//! WHY the float boundaries: `0.017453292F * 90.0F` = 1.5707963705062866
//! and `* 180.0F` = 3.1415927410125732 (f32 products widened to double),
//! `* 45.0F` = 0.7853981852531433.
use super::edge_components_support::*;
use super::edge_defense_support::wear;
use super::edge_melee_support::{S, arena, atk, dual_cases, exact, p};
use super::pvp_support::living_flags;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Component;

fn blocks(c: &Component) -> bool {
    matches!(c, Component::BlocksAttacks(_))
}

/// Defender holds `item` in the main hand (raised) facing `d_yaw`; the
/// attacker holds `weapon` and hits once.
async fn raised_hit(
    b: &Backend,
    weapon: &str,
    item: &str,
    d_yaw: f32,
) -> (super::edge_melee_support::Arena, Vec<Event>, Vec<Event>) {
    let a_items = [(HOTBAR0, weapon, 1)];
    let d_items = [(HOTBAR0, item, 1)];
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &a_items),
        p(B_POS, d_yaw, &d_items),
        None,
    )
    .await;
    expect_component(b, &f.d, HOTBAR0, "blocks_attacks", blocks).await;
    raise(b, &f.a, &f.d, HOTBAR0, d_yaw).await;
    let (ae, de) = hit(b, &f.a, &f.d).await;
    (f, ae, de)
}

/// VANILLA: `stick[blocks_attacks={}]` takes every codec default: no
///   delay, one 90° reduction blocking all of any type, no sounds. A 7.0
///   sword hit from the front is fully blocked: `onBlocked` plays nothing,
///   no DamageEvent, `hurtServer` returns false → the attacker hears
///   `entity.player.attack.nodamage` and the sword is not worn; a stick is
///   not damageable (no MAX_DAMAGE). The blocked hit still takes the
///   first-hit branch (`tookFullDamage`), so `playHurtSound` runs.
/// EXPECT: health 20; no DamageEvent; no `item.shield.block`; the
///   `entity.player.hurt` sound; nodamage sound; sword damage 0; still using.
/// DETECTS: blocking only for shields, shield sounds hard-coded.
async fn default_component_blocks_silently(b: &Backend) {
    let (f, ae, de) = raised_hit(b, "diamond_sword", "stick[blocks_attacks={}]", YAW_NEG_X).await;
    assert_health(
        &f.d,
        20.0,
        "fully blocked by a default blocks_attacks stick",
    );
    assert!(
        damage_events(&de, f.d.entity()).is_empty(),
        "no DamageEvent: {}",
        quiet(&de)
    );
    assert!(
        !has_sound(&ae, "item.shield.block"),
        "no block sound: {:?}",
        sound_names(&ae)
    );
    assert!(
        has_sound(&ae, "entity.player.hurt"),
        "hurt sound still played (first-hit branch): {:?}",
        sound_names(&ae)
    );
    assert!(
        has_sound(&ae, "entity.player.attack.nodamage"),
        "rejected attack sound: {:?}",
        sound_names(&ae)
    );
    b.refresh_inventory(&f.a).await;
    assert_eq!(
        slot_damage(&f.a, HOTBAR0),
        Some(0),
        "no weapon wear on a rejected hit"
    );
    assert_eq!(living_flags(&f.a, f.d.entity()) & 1, 1, "still blocking");
    f.d.assert_healthy();
}

/// VANILLA: `block_delay_seconds` 0.125 → `Math.round(2.5F)` = 3 ticks.
///   The use packet is handled between ticks (elapsed 0); each player tick
///   decrements `useItemRemaining` once, so an attack handled `k` ticks
///   later sees elapsed `k`: blocked iff `k >= 3`.
/// EXPECT: k = 2: health 13 and a `player_attack` DamageEvent; k = 3:
///   health 20 and no DamageEvent.
/// DETECTS: truncation instead of rounding (2 ticks), the shield's 5-tick
///   delay hard-coded, off-by-one in elapsed use time.
async fn delay_boundary(b: &Backend, k: u64) {
    let item = "stick[blocks_attacks={block_delay_seconds:0.125f}]";
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(HOTBAR0, "diamond_sword", 1)]),
        p(B_POS, YAW_NEG_X, &[(HOTBAR0, item, 1)]),
        None,
    )
    .await;
    expect_component(
        b,
        &f.d,
        HOTBAR0,
        "blocks_attacks",
        |c| matches!(c, Component::BlocksAttacks(x) if x.block_delay_seconds == 0.125),
    )
    .await;
    let m = f.d.mark();
    exact(
        b,
        vec![
            S::Send(
                &f.d,
                vec![out::use_item(0, 1, YAW_NEG_X, 0.0), out::client_tick_end()],
            ),
            S::Ticks(k),
            S::Send(&f.a, atk(f.d.entity())),
            S::Ticks(2),
        ],
    )
    .await;
    let de = f.d.events_since(m);
    let blocked = k >= 3;
    assert_health(
        &f.d,
        if blocked { 20.0 } else { 13.0 },
        &format!("attack {k} ticks after raising (delay 3)"),
    );
    assert_eq!(
        damage_events(&de, f.d.entity()).len(),
        usize::from(!blocked),
        "DamageEvent only when not blocked: {}",
        quiet(&de)
    );
    f.d.assert_healthy();
}

/// VANILLA: `DamageReduction.resolve` returns 0 when `type` is present and
///   does not contain the source type. `minecraft:arrow` excludes
///   `player_attack`; `#minecraft:is_player_attack` includes it.
/// EXPECT: arrow-only: health 13, a DamageEvent, hurt; tag: health 20, no
///   DamageEvent.
/// DETECTS: type sets ignored (everything blocked), tags not resolved.
async fn typed_reduction(b: &Backend, types: &str, blocked: bool) {
    let item = format!(
        "stick[blocks_attacks={{damage_reductions:[{{type:\"{types}\",base:0,factor:1}}]}}]"
    );
    let (f, _ae, de) = raised_hit(b, "diamond_sword", &item, YAW_NEG_X).await;
    assert_health(
        &f.d,
        if blocked { 20.0 } else { 13.0 },
        &format!("reduction typed {types}"),
    );
    assert_eq!(
        damage_events(&de, f.d.entity()).len(),
        usize::from(!blocked),
        "DamageEvent only when not blocked: {}",
        quiet(&de)
    );
    f.d.assert_healthy();
}

/// VANILLA: `resolveBlockedDamage` sums every reduction and clamps the sum
///   to `[0, dealt]` (7.0): `{1 + 0.5·7}` = 4.5 → 2.5 taken;
///   `{2}+{3}` = 5 → 2 taken; `{10}` clamps to 7 → fully blocked. A partly
///   blocked hit (`blocked && blocksAttacks != null`) goes through
///   `onBlocked` (no sound here), not `broadcastDamageEvent`, and returns
///   true (the sword wears 1); a full block returns false. Either way the
///   first-hit branch plays the hurt sound (`tookFullDamage`, alive).
/// EXPECT: health 20 - taken; never a DamageEvent; hurt sound; partial:
///   sword damage 1, no nodamage sound; full: nodamage sound, sword 0.
/// DETECTS: only the first reduction used, no clamp, a DamageEvent for a
///   partly blocked hit, partial blocks treated as rejected attacks.
async fn reduction_sum(b: &Backend, reductions: &str, taken: f32) {
    let item = format!("stick[blocks_attacks={{damage_reductions:[{reductions}]}}]");
    let (f, ae, de) = raised_hit(b, "diamond_sword", &item, YAW_NEG_X).await;
    assert_health(&f.d, 20.0f32 - taken, &format!("reductions {reductions}"));
    assert!(
        damage_events(&de, f.d.entity()).is_empty(),
        "a blocked hit never broadcasts a DamageEvent: {}",
        quiet(&de)
    );
    let full = taken == 0.0;
    assert!(
        has_sound(&ae, "entity.player.hurt"),
        "hurt sound in the first-hit branch, blocked or not: {:?}",
        sound_names(&ae)
    );
    assert_eq!(
        has_sound(&ae, "entity.player.attack.nodamage"),
        full,
        "nodamage only for a full block: {:?}",
        sound_names(&ae)
    );
    b.refresh_inventory(&f.a).await;
    assert_eq!(
        slot_damage(&f.a, HOTBAR0),
        Some(if full { 0 } else { 1 }),
        "weapon wear follows hurtServer's result"
    );
    f.d.assert_healthy();
}

/// VANILLA: attacker at -x from the defender; `calculateViewVector(0,
///   yaw)` = (-sin, 0, cos). Yaw 130 → angle 40°, yaw 140 → 50°, yaw -90
///   (facing away) → 180°. Thresholds: 45° → 0.7853981852531433 rad, 180° →
///   3.1415927410125732 rad (≥ `acos` of any dot product, so a 180°
///   reduction blocks from directly behind).
/// EXPECT: (45°, 40°) blocked 20; (45°, 50°) 13 with a DamageEvent; (180°,
///   behind) blocked 20.
/// DETECTS: the angle hard-coded to 90°, degrees compared to radians.
async fn angle(b: &Backend, limit: i32, d_yaw: f32, blocked: bool) {
    let item = format!(
        "stick[blocks_attacks={{damage_reductions:[{{horizontal_blocking_angle:{limit},base:0,factor:1}}]}}]"
    );
    let (f, _ae, de) = raised_hit(b, "diamond_sword", &item, d_yaw).await;
    assert_health(
        &f.d,
        if blocked { 20.0 } else { 13.0 },
        &format!("limit {limit}°, defender yaw {d_yaw}"),
    );
    assert_eq!(
        damage_events(&de, f.d.entity()).len(),
        usize::from(!blocked),
        "DamageEvent only when not blocked: {}",
        quiet(&de)
    );
    f.d.assert_healthy();
}

/// VANILLA: `/damage PvpDefender 4 minecraft:mob_attack` has no entity and
///   no position, so `applyItemBlocking` uses angle `3.1415927410125732D`:
///   not `>` the 180° threshold (same value) → blocked; `>` the default 90°
///   one → not blocked. `mob_attack` scales only when caused by a living
///   non-player (none). Fully blocked → `hurtServer` false → the command
///   fails with `commands.damage.invulnerable`.
/// EXPECT: 180°: health 20, no DamageEvent; 90°: health 16, one
///   `mob_attack` DamageEvent.
/// DETECTS: position-less sources treated as frontal (blocked by 90°) or
///   as unblockable by any angle.
async fn positionless(b: &Backend, limit: i32) {
    let item = format!(
        "stick[blocks_attacks={{damage_reductions:[{{horizontal_blocking_angle:{limit},base:0,factor:1}}]}}]"
    );
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[]),
        p(B_POS, YAW_NEG_X, &[(HOTBAR0, item.as_str(), 1)]),
        None,
    )
    .await;
    expect_component(b, &f.d, HOTBAR0, "blocks_attacks", blocks).await;
    raise(b, &f.a, &f.d, HOTBAR0, YAW_NEG_X).await;
    let m = f.d.mark();
    if limit == 180 {
        damage_cmd_rejected(b, &f.d, &format!("{D_NAME} 4 minecraft:mob_attack")).await;
    } else {
        damage_cmd(b, &f.d, &format!("{D_NAME} 4 minecraft:mob_attack")).await;
    }
    b.tick_bulk(2).await;
    let de = f.d.events_since(m);
    let blocked = limit == 180;
    assert_health(
        &f.d,
        if blocked { 20.0 } else { 16.0 },
        &format!("position-less mob_attack vs {limit}°"),
    );
    let names = super::edge_defense_support::dtype_names(&f.d, &de, f.d.entity());
    assert_eq!(
        names,
        if blocked {
            vec![]
        } else {
            vec!["minecraft:mob_attack".to_string()]
        },
        "DamageEvents: {}",
        quiet(&de)
    );
    f.d.assert_healthy();
}

/// VANILLA: a shield whose `blocks_attacks` sets `item_damage {threshold
///   5, base 2, factor 0.5}`: `hurtBlockingItem(blocked)` wears
///   `floor(2 + 0.5 * 5)` = 4 for a 5.0 stone sword (exactly at the
///   threshold) and 0 for a 4.0 wooden sword (below it).
/// EXPECT: health 20; shield damage 4 / 0.
/// DETECTS: `>` instead of `>=` at the threshold, the vanilla shield's
///   (3, 1, 1) kept, wear from the dealt instead of blocked amount.
async fn item_damage(b: &Backend, weapon: &str, want: i32) {
    let shield = "shield[blocks_attacks={item_damage:{threshold:5,base:2,factor:0.5}}]";
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(HOTBAR0, weapon, 1)]),
        p(B_POS, YAW_NEG_X, &[(OFFHAND, shield, 1)]),
        None,
    )
    .await;
    expect_component(
        b,
        &f.d,
        OFFHAND,
        "blocks_attacks",
        |c| matches!(c, Component::BlocksAttacks(x) if x.item_damage == (5.0, 2.0, 0.5)),
    )
    .await;
    raise(b, &f.a, &f.d, OFFHAND, YAW_NEG_X).await;
    hit(b, &f.a, &f.d).await;
    assert_health(&f.d, 20.0, "blocked");
    assert_eq!(
        wear(b, &f.d, &[OFFHAND]).await,
        vec![Some(want)],
        "{weapon} vs item_damage (5, 2, 0.5)"
    );
    f.d.assert_healthy();
}

/// VANILLA: `bypassed_by` containing the source type makes
///   `applyItemBlocking` return 0 before any angle check.
/// EXPECT: `bypassed_by: "minecraft:player_attack"`: health 13 and a
///   DamageEvent while raised in front.
/// DETECTS: `bypassed_by` ignored on non-shield items.
async fn bypassed(b: &Backend) {
    let (f, _ae, de) = raised_hit(
        b,
        "diamond_sword",
        "stick[blocks_attacks={bypassed_by:\"minecraft:player_attack\"}]",
        YAW_NEG_X,
    )
    .await;
    assert_health(&f.d, 13.0, "melee bypasses the stick");
    assert_eq!(
        damage_events(&de, f.d.entity()).len(),
        1,
        "DamageEvent: {}",
        quiet(&de)
    );
    f.d.assert_healthy();
}

/// VANILLA: custom `block_sound` and `disabled_sound` on a stick, hit by a
///   diamond axe (disable 5 s, scale 1 → 100 ticks). `onBlocked` plays the
///   block sound at the user (volume 1.0, pitch `0.8 + nextFloat()*0.4`),
///   `disable` adds the cooldown to the stick's group
///   (`ItemCooldowns.getCooldownGroup`: item id without USE_COOLDOWN) and
///   plays the disabled sound at volume 0.8. Source: the player's sound
///   source PLAYERS (7); position the defender's (2.5, 64, 0.5) × 8.
/// EXPECT: health 20; Cooldown `[("minecraft:stick", 100)]`; exactly one
///   `block.anvil.land` (1.0) and one `entity.generic.explode` (0.8), pitch
///   in [0.8, 1.2), source 7, pos (20, 512, 4); no shield sounds; lowered.
/// DETECTS: hard-coded shield sounds/cooldown group, wrong volumes.
async fn custom_sounds(b: &Backend) {
    let item = "stick[blocks_attacks={block_sound:\"minecraft:block.anvil.land\",disabled_sound:\"minecraft:entity.generic.explode\"}]";
    let (f, ae, de) = raised_hit(b, "diamond_axe", item, YAW_NEG_X).await;
    assert_health(&f.d, 20.0, "axe blocked by the stick");
    assert_eq!(
        cooldowns(&de),
        vec![("minecraft:stick".to_string(), 100)],
        "stick group cooldown"
    );
    for (name, volume) in [
        ("block.anvil.land", 1.0f32),
        ("entity.generic.explode", 0.8f32),
    ] {
        let got = named(&ae, name);
        assert_eq!(got.len(), 1, "{name} once: {:?}", sound_names(&ae));
        let s = &got[0];
        assert!(
            s.volume == volume
                && (0.8..1.2).contains(&s.pitch)
                && s.source == SRC_PLAYERS
                && s.pos == sound_pos(B_POS),
            "{name}: {s:?}"
        );
    }
    assert!(
        !has_sound(&ae, "item.shield.block") && !has_sound(&ae, "item.shield.break"),
        "no shield sounds"
    );
    b.tick(1).await;
    assert_eq!(
        living_flags(&f.a, f.d.entity()) & 1,
        0,
        "stick lowered by the disable"
    );
    f.d.assert_healthy();
}

dual_cases! {
    default_blocks_attacks_stick_blocks_without_sound_or_event: default_component_blocks_silently();
    block_delay_0125_rounds_to_three_ticks_unblocked_at_two: delay_boundary(2);
    block_delay_0125_rounds_to_three_ticks_blocked_at_three: delay_boundary(3);
    reduction_typed_arrow_does_not_reduce_melee: typed_reduction("minecraft:arrow", false);
    reduction_typed_is_player_attack_tag_blocks_melee: typed_reduction("#minecraft:is_player_attack", true);
    reduction_base_one_factor_half_takes_two_and_a_half: reduction_sum("{base:1,factor:0.5}", 2.5);
    reductions_sum_two_and_three_takes_two: reduction_sum("{base:2,factor:0},{base:3,factor:0}", 2.0);
    reduction_base_ten_clamps_to_dealt_damage: reduction_sum("{base:10,factor:0}", 0.0);
    angle_45_blocks_at_40_degrees: angle(45, 130.0, true);
    angle_45_does_not_block_at_50_degrees: angle(45, 140.0, false);
    angle_180_blocks_from_directly_behind: angle(180, YAW_POS_X, true);
    positionless_damage_blocked_by_180_degrees: positionless(180);
    positionless_damage_not_blocked_by_90_degrees: positionless(90);
    item_damage_at_threshold_five_wears_four: item_damage("stone_sword", 4);
    item_damage_below_threshold_wears_nothing: item_damage("wooden_sword", 0);
    bypassed_by_player_attack_lets_melee_through: bypassed();
    custom_block_and_disable_sounds_and_stick_cooldown: custom_sounds();
}
