//! Difficulty scaling of environment/command damage on players: the
//! `always`-scaled damage types and the negative cases of
//! `when_caused_by_living_non_player` (audit slice). Mob attacks are covered
//! by `edge_mobs_*`. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/` and `unz/data/minecraft/`):
//! - `world/entity/player/Player.java` `hurtServer`: if
//!   `source.scalesWithDifficulty()`: PEACEFUL → 0, EASY →
//!   `Math.min(damage / 2.0F + 1.0F, damage)`, HARD → `damage * 3.0F / 2.0F`;
//!   then `return damage == 0.0F ? false : super.hurtServer(...)`.
//! - `world/damagesource/DamageSource.java` `scalesWithDifficulty`: NEVER →
//!   false; WHEN_CAUSED_BY_LIVING_NON_PLAYER → causing entity is a
//!   LivingEntity and not a Player; ALWAYS → true.
//! - `damage_type/{explosion,player_explosion,bad_respawn_point,sonic_boom}.json`:
//!   `"scaling": "always"` (the only four); `generic.json`:
//!   `when_caused_by_living_non_player`.
//! - `server/commands/DamageCommand.java`: plain form → `new
//!   DamageSource(type)` (no entity); `by <entity>` → causing and direct
//!   entity; `hurtServer` false → `commands.damage.invulnerable`.
//! - `tags/damage_type/bypasses_armor.json`: `sonic_boom` bypasses armor;
//!   the defender wears nothing in every row anyway (`CombatRules` with
//!   armor 0 is the identity), and has no effects.
use super::edge_audit_support::*;
use super::edge_death_common::{ATTACKER, DEFENDER, damage, duelists};
use super::edge_defense_support::{dtype, health_after_first};
use super::edge_mobs_support::{Diff, dual, scaled, set_difficulty};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// VANILLA: module docs. Scaling uses the float port `edge_mobs_support::scaled`
///   (same operations and order as `Player.hurtServer`).
/// EXPECT: at difficulty `diff`, `/damage PvpDefender <amount> minecraft:<ty>
///   [by PvpAttacker]` leaves the defender at `20 - scaled(amount)` when the
///   type scales (`scales == true`), else at `20 - amount`; the SetHealth
///   right after the first DamageEvent of `ty` carries that value.
/// WHY: EASY 4 → min(3, 4) = 3; EASY 2 → min(2, 2) = 2 (boundary where the
///   two terms are equal); EASY 1 → min(1.5, 1) = 1 (the raw value wins);
///   HARD 4 → 6.
/// DETECTS: scaling applied only to mob attacks, `always` types left
///   unscaled, the EASY `min` evaluated the wrong way round, player-caused or
///   entity-less `generic` damage scaled.
async fn scaled_hit(
    b: &Backend,
    diff: Diff,
    ty: &str,
    amount: f32,
    by_attacker: bool,
    scales: bool,
) {
    let (a, d) = duelists(b, &[], &[]).await;
    set_difficulty(b, &a, diff).await;
    let dm = d.mark();
    damage(b, &a, DEFENDER, amount, ty, by_attacker.then_some(ATTACKER)).await;
    b.tick_bulk(2).await;
    let dev = d.events_since(dm);
    let dealt = if scales { scaled(amount, diff) } else { amount };
    let want = 20.0f32 - dealt;
    assert_eq!(
        health_after_first(&dev, d.entity(), dtype(&d, ty)),
        Some(want),
        "{ty} {amount} at {} (scales: {scales}): vanilla health {want}; {}",
        diff.name(),
        quiet(&dev)
    );
    assert_eq!(
        count_hits(&d, &dev, d.entity(), ty),
        1,
        "one DamageEvent: {}",
        quiet(&dev)
    );
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: PEACEFUL scales an `always` type to exactly 0, and
///   `Player.hurtServer` returns false before `LivingEntity.hurtServer`, so
///   no DamageEvent, no hurt sound and no health change; `DamageCommand`
///   then fails with `commands.damage.invulnerable`.
/// EXPECT: the command is rejected with that message; within 5 ticks the
///   defender gets no DamageEvent and its health stays 20.0; the attacker
///   hears no player hurt sound.
/// DETECTS: PEACEFUL ignoring `always` scaling, a zero-damage hit still
///   producing feedback packets.
async fn peaceful_explosion_rejected(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    set_difficulty(b, &a, Diff::Peaceful).await;
    let (am, dm) = (a.mark(), d.mark());
    damage_rejected(b, &a, DEFENDER, 4.0, "explosion").await;
    b.tick_bulk(5).await;
    let (aev, dev) = (a.events_since(am), d.events_since(dm));
    assert!(
        damage_events(&dev, d.entity()).is_empty(),
        "no DamageEvent at PEACEFUL: {}",
        quiet(&dev)
    );
    assert!(
        hurt_family(&aev).is_empty(),
        "no hurt sound at PEACEFUL: {}",
        quiet(&aev)
    );
    assert_health(&d, 20.0, "explosion at PEACEFUL");
    a.assert_healthy();
    d.assert_healthy();
}

async fn explosion_4_easy(b: &Backend) {
    scaled_hit(b, Diff::Easy, "explosion", 4.0, false, true).await;
}
async fn explosion_4_normal(b: &Backend) {
    scaled_hit(b, Diff::Normal, "explosion", 4.0, false, true).await;
}
async fn explosion_4_hard(b: &Backend) {
    scaled_hit(b, Diff::Hard, "explosion", 4.0, false, true).await;
}
async fn explosion_2_easy(b: &Backend) {
    scaled_hit(b, Diff::Easy, "explosion", 2.0, false, true).await;
}
async fn explosion_1_easy(b: &Backend) {
    scaled_hit(b, Diff::Easy, "explosion", 1.0, false, true).await;
}
async fn player_explosion_4_hard(b: &Backend) {
    scaled_hit(b, Diff::Hard, "player_explosion", 4.0, false, true).await;
}
async fn bad_respawn_point_4_easy(b: &Backend) {
    scaled_hit(b, Diff::Easy, "bad_respawn_point", 4.0, false, true).await;
}
async fn sonic_boom_4_hard(b: &Backend) {
    scaled_hit(b, Diff::Hard, "sonic_boom", 4.0, false, true).await;
}
async fn generic_4_hard_without_entity(b: &Backend) {
    scaled_hit(b, Diff::Hard, "generic", 4.0, false, false).await;
}
async fn generic_4_hard_by_player(b: &Backend) {
    scaled_hit(b, Diff::Hard, "generic", 4.0, true, false).await;
}
async fn explosion_4_hard_by_player(b: &Backend) {
    scaled_hit(b, Diff::Hard, "explosion", 4.0, true, true).await;
}

dual! {
    explosion_damage_at_peaceful_is_rejected / stock_explosion_damage_at_peaceful_is_rejected => peaceful_explosion_rejected();
    explosion_4_at_easy_deals_3 / stock_explosion_4_at_easy_deals_3 => explosion_4_easy();
    explosion_4_at_normal_deals_4 / stock_explosion_4_at_normal_deals_4 => explosion_4_normal();
    explosion_4_at_hard_deals_6 / stock_explosion_4_at_hard_deals_6 => explosion_4_hard();
    explosion_2_at_easy_deals_2 / stock_explosion_2_at_easy_deals_2 => explosion_2_easy();
    explosion_1_at_easy_deals_1 / stock_explosion_1_at_easy_deals_1 => explosion_1_easy();
    player_explosion_4_at_hard_deals_6 / stock_player_explosion_4_at_hard_deals_6 => player_explosion_4_hard();
    bad_respawn_point_4_at_easy_deals_3 / stock_bad_respawn_point_4_at_easy_deals_3 => bad_respawn_point_4_easy();
    sonic_boom_4_at_hard_deals_6 / stock_sonic_boom_4_at_hard_deals_6 => sonic_boom_4_hard();
    entityless_generic_4_at_hard_is_unscaled / stock_entityless_generic_4_at_hard_is_unscaled => generic_4_hard_without_entity();
    player_caused_generic_4_at_hard_is_unscaled / stock_player_caused_generic_4_at_hard_is_unscaled => generic_4_hard_by_player();
    player_caused_explosion_4_at_hard_still_scales / stock_player_caused_explosion_4_at_hard_still_scales => explosion_4_hard_by_player();
}

#[test]
fn edge_audit_scaling_anchor_values() {
    // Hand-derived from Player.hurtServer.
    assert_eq!(scaled(4.0, Diff::Easy), 3.0);
    assert_eq!(scaled(2.0, Diff::Easy), 2.0);
    assert_eq!(scaled(1.0, Diff::Easy), 1.0);
    assert_eq!(scaled(4.0, Diff::Hard), 6.0);
    assert_eq!(scaled(4.0, Diff::Peaceful), 0.0);
}
