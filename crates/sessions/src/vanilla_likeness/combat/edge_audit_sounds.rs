//! Player hurt-sound selection by damage-type `effects` (audit slice).
//! Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/` and `unz/data/minecraft/`):
//! - `world/entity/player/Player.java` `getHurtSound`:
//!   `source.type().effects().sound()`; `getDeathSound` = `PLAYER_DEATH`;
//!   `getVoicePitch` = 1.0F; `playSound` → `Level.playSound(this, ...)`,
//!   which excludes the player itself; `getSoundSource` = PLAYERS (7).
//! - `world/damagesource/DamageEffects.java`: HURT → `entity.player.hurt`,
//!   THORNS → `entity.player.hurt`, DROWNING → `entity.player.hurt_drown`,
//!   BURNING → `entity.player.hurt_on_fire`, POKING →
//!   `entity.player.hurt_sweet_berry_bush`, FREEZING →
//!   `entity.player.hurt_freeze`.
//! - `damage_type/*.json` `effects`: `in_fire`, `lava`, `hot_floor`,
//!   `on_fire`, `campfire` burning; `drown` drowning; `freeze` freezing;
//!   `sweet_berry_bush` poking; `thorns` thorns; `generic` and `cactus` have
//!   no `effects` field (default HURT, `DamageType` codec).
//! - `world/entity/LivingEntity.java` `hurtServer`: only a full hit
//!   (`tookFullDamage`) plays sounds; a lethal full hit plays the death sound
//!   (`makeSound(getDeathSound())`) instead of the hurt sound; both branches
//!   call `playSecondaryHurtSound`, which plays `THORNS_HIT` for the `thorns`
//!   type with a null `except` entity (`Level.playSound(null, x, y, z, ...)`,
//!   volume 1, pitch 1), so the victim hears it too; `makeSound` uses
//!   `getSoundVolume()` 1.0F.
//! - `server/commands/DamageCommand.java`: `/damage <t> <n> <type>` →
//!   `hurtServer(new DamageSource(type))` (no entity, no position).
use super::edge_audit_support::*;
use super::edge_death_common::{DEFENDER, damage, duelists, weaken};
use super::edge_defense_support::{dtype, health_after_first};
use super::edge_defense_tags::{lava_one_tick, magma_one_tick};
use super::edge_mobs_support::dual;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// VANILLA: see module docs. `/damage PvpDefender 1 minecraft:<ty>` on a
///   full-health defender is a full hit (no cooldown), not lethal.
/// EXPECT: the defender's SetHealth after the DamageEvent of `ty` is 19.0;
///   the attacker (2 blocks away) receives exactly the sounds `want`, each
///   at the defender's feet (`(int)(x * 8)`: (20, 512, 4)), source PLAYERS,
///   volume 1.0, pitch 1.0; the defender receives only the sounds in
///   `victim_hears` (it never hears its own hurt sound).
/// DETECTS: one generic hurt sound for every damage type, the wrong
///   `DamageEffects` sound, a random voice pitch, the victim hearing its own
///   hurt sound, a missing or self-excluded thorns secondary sound.
async fn hurt_sound(b: &Backend, ty: &str, want: &[&str], victim_hears: &[&str]) {
    let (a, d) = duelists(b, &[], &[]).await;
    let (am, dm) = (a.mark(), d.mark());
    damage(b, &a, DEFENDER, 1.0, ty, None).await;
    b.tick_bulk(2).await;
    let (aev, dev) = (a.events_since(am), d.events_since(dm));
    assert_eq!(
        health_after_first(&dev, d.entity(), dtype(&d, ty)),
        Some(19.0),
        "health after /damage 1 {ty}: {}",
        quiet(&dev)
    );
    let at = sound_pos(B_POS);
    let expect: Vec<_> = want
        .iter()
        .map(|n| (n.to_string(), SRC_PLAYERS, at, 1.0f32, 1.0f32))
        .collect();
    assert_eq!(
        sound_rows(&hurt_family(&aev)),
        expect,
        "sounds heard by the attacker for {ty}: {}",
        quiet(&aev)
    );
    let expect_victim: Vec<_> = victim_hears
        .iter()
        .map(|n| (n.to_string(), SRC_PLAYERS, at, 1.0f32, 1.0f32))
        .collect();
    assert_eq!(
        sound_rows(&hurt_family(&dev)),
        expect_victim,
        "sounds heard by the victim for {ty}: {}",
        quiet(&dev)
    );
    a.assert_healthy();
    d.assert_healthy();
}
async fn generic_plays_hurt(b: &Backend) {
    hurt_sound(b, "generic", &["entity.player.hurt"], &[]).await;
}
async fn in_fire_plays_hurt_on_fire(b: &Backend) {
    hurt_sound(b, "in_fire", &["entity.player.hurt_on_fire"], &[]).await;
}
async fn on_fire_plays_hurt_on_fire(b: &Backend) {
    hurt_sound(b, "on_fire", &["entity.player.hurt_on_fire"], &[]).await;
}
async fn drown_plays_hurt_drown(b: &Backend) {
    hurt_sound(b, "drown", &["entity.player.hurt_drown"], &[]).await;
}
async fn freeze_plays_hurt_freeze(b: &Backend) {
    hurt_sound(b, "freeze", &["entity.player.hurt_freeze"], &[]).await;
}
async fn sweet_berry_plays_hurt_sweet_berry_bush(b: &Backend) {
    hurt_sound(
        b,
        "sweet_berry_bush",
        &["entity.player.hurt_sweet_berry_bush"],
        &[],
    )
    .await;
}
async fn cactus_plays_plain_hurt(b: &Backend) {
    hurt_sound(b, "cactus", &["entity.player.hurt"], &[]).await;
}
async fn thorns_plays_hurt_and_thorns_hit_to_both(b: &Backend) {
    hurt_sound(
        b,
        "thorns",
        &["entity.player.hurt", "enchant.thorns.hit"],
        &["enchant.thorns.hit"],
    )
    .await;
}

/// VANILLA: `LivingEntity.hurtServer` death branch: `if (tookFullDamage)
///   { makeSound(getDeathSound()); playSecondaryHurtSound(source); }` and no
///   `playHurtSound`. The defender is weakened to 1 HP first (stock:
///   `/damage generic` and 120 ticks, `edge_death_common::weaken`).
/// EXPECT: `/damage PvpDefender 2 <ty>` kills (health 0); the attacker hears
///   exactly `want` at the defender's feet (PLAYERS, 1.0, 1.0): only
///   `entity.player.death` for `in_fire` (no `hurt_on_fire`), death then
///   `enchant.thorns.hit` for `thorns`; the defender hears only the thorns
///   secondary sound.
/// DETECTS: hurt and death sounds both played on a kill, the
///   type-specific hurt sound replacing the death sound, the thorns secondary
///   sound dropped on a lethal hit.
async fn lethal_sound(b: &Backend, ty: &str, want: &[&str], victim_hears: &[&str]) {
    let (a, d) = duelists(b, &[], &[]).await;
    weaken(b, &a, &d, DEFENDER, 1.0).await;
    let (am, dm) = (a.mark(), d.mark());
    damage(b, &a, DEFENDER, 2.0, ty, None).await;
    b.tick_bulk(2).await;
    let (aev, dev) = (a.events_since(am), d.events_since(dm));
    assert_health(&d, 0.0, &format!("lethal /damage 2 {ty}"));
    let at = sound_pos(B_POS);
    let expect: Vec<_> = want
        .iter()
        .map(|n| (n.to_string(), SRC_PLAYERS, at, 1.0f32, 1.0f32))
        .collect();
    assert_eq!(
        sound_rows(&hurt_family(&aev)),
        expect,
        "sounds heard by the attacker for a lethal {ty}: {}",
        quiet(&aev)
    );
    let expect_victim: Vec<_> = victim_hears
        .iter()
        .map(|n| (n.to_string(), SRC_PLAYERS, at, 1.0f32, 1.0f32))
        .collect();
    assert_eq!(
        sound_rows(&hurt_family(&dev)),
        expect_victim,
        "sounds heard by the dying victim for {ty}: {}",
        quiet(&dev)
    );
    a.assert_healthy();
}
async fn lethal_in_fire_plays_only_death(b: &Backend) {
    lethal_sound(b, "in_fire", &["entity.player.death"], &[]).await;
}
async fn lethal_thorns_scenario(b: &Backend) {
    lethal_sound(
        b,
        "thorns",
        &["entity.player.death", "enchant.thorns.hit"],
        &["enchant.thorns.hit"],
    )
    .await;
}

/// VANILLA: `LivingEntity.hurtServer` cooldown branch: while
///   `damageCooldownTime > 10` a larger hit applies only `damage - lastHurt`
///   with `tookFullDamage = false`, so neither `broadcastDamageEvent` nor
///   `playHurtSound` runs. Two console `/damage` commands are handled within
///   the same or the next player tick (well inside the 10-tick window).
/// EXPECT: `/damage 1 in_fire` then `/damage 3 in_fire`: final health 17.0
///   (20 - 1 - (3 - 1)); exactly one `in_fire` DamageEvent for the defender;
///   the attacker hears exactly one `entity.player.hurt_on_fire`.
/// DETECTS: a second DamageEvent or hurt sound for a difference hit, the
///   difference hit applying the full 3, the larger hit being rejected.
async fn difference_hit_is_silent(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    let (am, dm) = (a.mark(), d.mark());
    damage(b, &a, DEFENDER, 1.0, "in_fire", None).await;
    damage(b, &a, DEFENDER, 3.0, "in_fire", None).await;
    b.tick_bulk(3).await;
    let (aev, dev) = (a.events_since(am), d.events_since(dm));
    assert_health(&d, 17.0, "1 then 3 in_fire inside the damage cooldown");
    assert_eq!(
        count_hits(&d, &dev, d.entity(), "in_fire"),
        1,
        "DamageEvents for the defender: {}",
        quiet(&dev)
    );
    let heard: Vec<String> = hurt_family(&aev).into_iter().map(|s| s.name).collect();
    assert_eq!(
        heard,
        vec!["entity.player.hurt_on_fire".to_string()],
        "attacker sounds: {}",
        quiet(&aev)
    );
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: environmental BURNING sources reach the same `getHurtSound`:
///   `Entity.lavaHurt` (`lava`, 4.0) and `MagmaBlock.stepOn` (`hot_floor`,
///   1.0). The defender is exposed for one player tick with the wave-1
///   `edge_defense_tags` helpers.
/// EXPECT: the first player hurt/death sound the attacker receives at or
///   after the defender's first `lava` / `hot_floor` DamageEvent is
///   `entity.player.hurt_on_fire` (PLAYERS, 1.0, 1.0; position not compared,
///   the defender is inside the hazard); the defender receives no player
///   hurt/death sound at all.
/// DETECTS: environmental damage played with the generic hurt sound,
///   environmental hurt sounds sent to the victim.
async fn environment_burning_sound(b: &Backend, lava: bool) {
    let (a, d) = duelists(b, &[], &[]).await;
    let ty = if lava { "lava" } else { "hot_floor" };
    let tid = dtype(&d, ty);
    let (am, dm) = (a.mark(), d.mark());
    if lava {
        lava_one_tick(b, &d).await;
    } else {
        magma_one_tick(b, &d).await;
    }
    b.tick_bulk(2).await;
    let (aev, dev) = (a.events_since(am), d.events_since(dm));
    let did = d.entity();
    let first = aev
        .iter()
        .position(|e| matches!(e.pkt, Cb::DamageEvent { id, source_type, .. } if id == did && source_type == tid))
        .unwrap_or_else(|| panic!("PRECONDITION: attacker saw a {ty} DamageEvent for the defender: {}", quiet(&aev)));
    let after = hurt_family(&aev[first..]);
    assert_eq!(
        sound_rows_unplaced(&after[..after.len().min(1)]),
        vec![(
            "entity.player.hurt_on_fire".to_string(),
            SRC_PLAYERS,
            1.0f32,
            1.0f32
        )],
        "first hurt sound after the {ty} hit: {}",
        quiet(&aev[first..])
    );
    assert!(
        hurt_family(&dev).is_empty(),
        "the defender must not hear its own hurt sound: {:?}",
        sound_rows(&hurt_family(&dev))
    );
    a.assert_healthy();
    d.assert_healthy();
}
async fn lava_plays_hurt_on_fire(b: &Backend) {
    environment_burning_sound(b, true).await;
}
async fn magma_plays_hurt_on_fire(b: &Backend) {
    environment_burning_sound(b, false).await;
}

dual! {
    generic_damage_plays_player_hurt / stock_generic_damage_plays_player_hurt => generic_plays_hurt();
    in_fire_damage_plays_hurt_on_fire / stock_in_fire_damage_plays_hurt_on_fire => in_fire_plays_hurt_on_fire();
    on_fire_damage_plays_hurt_on_fire / stock_on_fire_damage_plays_hurt_on_fire => on_fire_plays_hurt_on_fire();
    drown_damage_plays_hurt_drown / stock_drown_damage_plays_hurt_drown => drown_plays_hurt_drown();
    freeze_damage_plays_hurt_freeze / stock_freeze_damage_plays_hurt_freeze => freeze_plays_hurt_freeze();
    sweet_berry_damage_plays_hurt_sweet_berry_bush / stock_sweet_berry_damage_plays_hurt_sweet_berry_bush => sweet_berry_plays_hurt_sweet_berry_bush();
    cactus_damage_plays_plain_hurt / stock_cactus_damage_plays_plain_hurt => cactus_plays_plain_hurt();
    thorns_damage_plays_hurt_and_thorns_hit_heard_by_victim / stock_thorns_damage_plays_hurt_and_thorns_hit_heard_by_victim => thorns_plays_hurt_and_thorns_hit_to_both();
    lethal_in_fire_plays_only_death_sound / stock_lethal_in_fire_plays_only_death_sound => lethal_in_fire_plays_only_death();
    lethal_thorns_plays_death_and_thorns_hit / stock_lethal_thorns_plays_death_and_thorns_hit => lethal_thorns_scenario();
    difference_hit_in_cooldown_sends_no_event_or_sound / stock_difference_hit_in_cooldown_sends_no_event_or_sound => difference_hit_is_silent();
    lava_contact_plays_hurt_on_fire_to_observer / stock_lava_contact_plays_hurt_on_fire_to_observer => lava_plays_hurt_on_fire();
    magma_contact_plays_hurt_on_fire_to_observer / stock_magma_contact_plays_hurt_on_fire_to_observer => magma_plays_hurt_on_fire();
}
