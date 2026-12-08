//! Enchantment damage stacked with crits, Strength / Weakness, attack charge
//! and sweeps, plus Sweeping Edge at every level. Awaiting validation.
//!
//! VANILLA: `world/entity/player/Player.java` `attack` (919-980):
//!   `magicBoost = s * (getEnchantedDamage(target, attr) - attr)` with
//!   `s = getAttackStrengthScale(0.5F)` taken before `onAttack`;
//!   `baseDamage = attr * (0.2F + s*s*0.8F)`; crit (`fullStrength &&
//!   canCriticalAttack`) multiplies only `baseDamage` by 1.5F; `totalDamage
//!   = baseDamage + magicBoost`; nothing happens unless `baseDamage > 0 ||
//!   magicBoost > 0` (the charge is still reset by `onAttack` first).
//!   `doSweepAttack` (1118-1153): `sweepDamage = 1.0F + (float)
//!   SWEEPING_DAMAGE_RATIO * baseDamage` (baseDamage after charge scaling),
//!   then for each bystander `getEnchantedDamage(bystander, sweepDamage) *
//!   s` (the bystander's own Smite/Bane/Sharpness bonus, scaled by s, no
//!   magic-crit animation) and `EnchantmentHelper.doPostAttackEffects`.
//! - `data/minecraft/enchantment/sweeping_edge.json`: attribute
//!   `sweeping_damage_ratio` add `fraction(linear(1,1), linear(2,1))` =
//!   L/(L+1) as a float (`LevelBasedValue.Fraction`), widened to double
//!   (`EnchantmentAttributeEffect.getModifier`) and read back as float.
//! - `world/effect/MobEffects.java`: STRENGTH +3.0 and WEAKNESS -4.0
//!   ATTACK_DAMAGE ADD_VALUE per amplifier level
//!   (`MobEffect.AttributeTemplate.create`: amount * (amp + 1));
//!   `Attributes.ATTACK_DAMAGE` is clamped to [0, 2048].
//! - Charge: `Player.getAttackStrengthScale`; `handlePunch` resets the
//!   ticker, so an attack k ticks after a punch sees ticker k (diamond
//!   sword delay `(float)(1/(4 - 2.4F) * 20)` = 12.500001).
use super::edge_enchant_support::*;
use super::formulas::*;
use super::pvp_support::{begin_exact, end_exact, send_exact, settle_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

fn s_of(k: i32) -> f32 {
    strength_scale(k, strength_delay(attack_speed(-2.4)))
}

/// A rises 1 block and falls 0.5 (not on ground; one position packet per
/// tick), so `fallDistance = 0.5 > 0` (`Entity.checkFallDamage`) at the
/// attack. The upward move resets the fall distance and the downward move
/// adds 0.5 (as `crit::jump_and_fall`).
async fn airborne(b: &Backend, a: &Client) {
    for y in [65.0, 64.5] {
        a.st().position = Some([0.5, y, 0.5]);
        a.send_all(vec![
            out::move_pos_rot([0.5, y, 0.5], YAW_POS_X, 0.0, false),
            out::client_tick_end(),
        ]);
        b.quiet().await;
        b.tick(1).await;
    }
}
async fn land(b: &Backend, a: &Client) {
    a.st().position = Some(A_POS);
    a.send_all(vec![
        out::move_pos_rot(A_POS, YAW_POS_X, 0.0, true),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(2).await;
}

/// Attack `k` ticks after a punch (ticker k), on the exact-tick driver.
async fn charged_attack(b: &Backend, a: &Client, target: i32, k: u64) -> Vec<Event> {
    let m = a.mark();
    begin_exact(b).await;
    if k == 0 {
        send_exact(b, a, vec![out::punch(), out::attack(target)]).await;
    } else {
        send_exact(b, a, vec![out::punch()]).await;
        ticks_exact(b, k).await;
        send_exact(b, a, vec![out::attack(target)]).await;
    }
    ticks_exact(b, 2).await;
    settle_exact(b).await;
    end_exact(b).await;
    b.tick_bulk(2).await;
    a.events_since(m)
}

fn check(
    ar: &Arena,
    t: Tgt,
    id: i32,
    ev: &[Event],
    total: f32,
    magic: bool,
    crit: bool,
    what: &str,
) {
    let want = (t.max_health() - after_armor(total, t.armor(), 0.0)).max(0.0);
    let got = target_health(ar, t, id);
    assert!(
        got == want,
        "{what}: vanilla total {total}, health {want} ({:#x}), got {got} ({:#x})\n{}",
        want.to_bits(),
        got.to_bits(),
        quiet(ev)
    );
    assert_eq!(
        animations(ev, id, 2),
        usize::from(magic),
        "{what}: Animate(target, 2) iff magicBoost > 0\n{}",
        quiet(ev)
    );
    assert_eq!(
        animations(ev, id, 1),
        usize::from(crit),
        "{what}: Animate(target, 1) iff crit\n{}",
        quiet(ev)
    );
    ar.a.assert_healthy();
}

// ---- crits ------------------------------------------------------------------

/// VANILLA: crit multiplies only `baseDamage`; `magicBoost` is added after.
/// EXPECT: Sharpness III crit on a player 7 * 1.5 + 2 = 12.5; Smite I crit
///   on a zombie `after_armor(7 * 1.5 + 2.5, 2)`; Bane V crit on a player
///   10.5 with Animate 1 only. Both Animate 1 and 2 when both apply.
/// DETECTS: bonus multiplied by 1.5, crit animation missing next to the
///   magic one, target-blind Bane on crits.
async fn crit_row(b: &Backend, ar: &Arena, ench: &'static [(&'static str, i32)], t: Tgt) {
    arm(b, ar, kit("diamond_sword", ench), &[]).await;
    let id = target_id(b, ar, t).await;
    airborne(b, &ar.a).await;
    let ev = strike(b, &ar.a, id).await;
    land(b, &ar.a).await;
    let add = damage_bonus(7.0, ench, t);
    check(
        ar,
        t,
        id,
        &ev,
        melee_ench(7.0, add, 1.0, true),
        add > 0.0,
        true,
        &format!("crit {ench:?} vs {t:?}"),
    );
}

#[tokio::test(start_paused = true)]
async fn crit_sharpness_3_vs_player() {
    let b = Backend::smolmc(Spec::survival()).await;
    let ar = arena(&b, true, false).await;
    crit_row(&b, &ar, &[("sharpness", 3)], Tgt::Player).await;
}
#[tokio::test(start_paused = true)]
async fn crit_bane_5_vs_player_has_no_magic_crit() {
    let b = Backend::smolmc(Spec::survival()).await;
    let ar = arena(&b, true, false).await;
    crit_row(&b, &ar, &[("bane_of_arthropods", 5)], Tgt::Player).await;
}
#[tokio::test(start_paused = true)]
async fn crit_smite_1_vs_zombie() {
    let b = Backend::smolmc(Spec::survival()).await;
    let ar = arena(&b, false, false).await;
    crit_row(&b, &ar, &[("smite", 1)], Tgt::Mob(ZOMBIE)).await;
}

// ---- Strength / Weakness ------------------------------------------------------

/// VANILLA: Strength raises the ATTACK_DAMAGE attribute (`attr`), which is
///   charge-scaled and crit-multiplied; the enchantment bonus is added on
///   top. Weakness II drives the attribute to `max(0, 7 - 8) = 0`
///   (`RangedAttribute` clamp), so `baseDamage = 0` but `magicBoost = 3`
///   still passes the `baseDamage > 0 || magicBoost > 0` gate.
/// EXPECT: Strength II + Sharpness V: 13 + 3 = 16 (health 4). Strength I +
///   crit + Sharpness V: 10 * 1.5 + 3 = 18 (health 2). Weakness II +
///   Sharpness V: exactly 3 (health 17), with a DamageEvent, magic-crit
///   animation and 1 point of sword wear.
/// DETECTS: Strength added after the bonus, the bonus multiplied by the
///   crit, a weakened attack discarded although its enchantment bonus is
///   positive.
async fn effect_row(b: &Backend, ar: &Arena, strength: i32, weakness: i32, crit: bool) {
    arm(b, ar, kit("diamond_sword", &[("sharpness", 5)]), &[]).await;
    super::pvp_layers::effect(b, &ar.a, ATK, "strength", strength).await;
    super::pvp_layers::effect(b, &ar.a, ATK, "weakness", weakness).await;
    let id = ar.d().entity();
    if crit {
        airborne(b, &ar.a).await;
    }
    let ev = strike(b, &ar.a, id).await;
    if crit {
        land(b, &ar.a).await;
    }
    let attr = (BASE_ATTACK_DAMAGE
        + 6.0
        + if strength < 0 {
            0.0
        } else {
            3.0 * f64::from(strength + 1)
        }
        - if weakness < 0 {
            0.0
        } else {
            4.0 * f64::from(weakness + 1)
        })
    .clamp(0.0, 2048.0) as f32;
    let total = melee_ench(attr, 3.0, 1.0, crit);
    check(
        ar,
        Tgt::Player,
        id,
        &ev,
        total,
        true,
        crit,
        &format!("strength {strength} weakness {weakness} crit {crit}: attr {attr}"),
    );
    let attack =
        ar.a.st()
            .registry_index("minecraft:damage_type", "minecraft:player_attack")
            .expect("player_attack");
    assert_eq!(
        damage_events(&ev, id)
            .iter()
            .map(|e| e.0)
            .collect::<Vec<_>>(),
        vec![attack],
        "one player_attack DamageEvent"
    );
    b.refresh_inventory(&ar.a).await;
    assert_eq!(
        slot_damage(&ar.a, HOTBAR0),
        Some(1),
        "a successful hit wears the sword once: {}",
        slot_show(&ar.a, HOTBAR0)
    );
}

#[tokio::test(start_paused = true)]
async fn strength_2_plus_sharpness_5() {
    let b = Backend::smolmc(Spec::survival()).await;
    let ar = arena(&b, true, false).await;
    effect_row(&b, &ar, 1, -1, false).await;
}
#[tokio::test(start_paused = true)]
async fn strength_1_crit_plus_sharpness_5() {
    let b = Backend::smolmc(Spec::survival()).await;
    let ar = arena(&b, true, false).await;
    effect_row(&b, &ar, 0, -1, true).await;
}
#[tokio::test(start_paused = true)]
async fn weakness_2_zero_base_still_deals_sharpness_bonus() {
    let b = Backend::smolmc(Spec::survival()).await;
    let ar = arena(&b, true, false).await;
    effect_row(&b, &ar, -1, 1, false).await;
}

/// VANILLA: with Weakness II the attribute is 0, and Smite gives no bonus
///   against a player, so `baseDamage == 0 && magicBoost == 0`: `attack`
///   skips everything after `onAttack` (no hurt, no sound, not even
///   PLAYER_ATTACK_NODAMAGE, no item wear, no visual effects).
/// EXPECT: B stays at 20, no DamageEvent, no `entity.player.attack.*`
///   sound, no Animate, sword damage 0.
/// DETECTS: zero-damage attacks that still hurt, play sounds or wear the
///   weapon.
async fn weakness_smite_case(b: &Backend, ar: &Arena) {
    arm(b, ar, kit("diamond_sword", &[("smite", 5)]), &[]).await;
    super::pvp_layers::effect(b, &ar.a, ATK, "weakness", 1).await;
    let id = ar.d().entity();
    let ev = strike(b, &ar.a, id).await;
    assert_health(ar.d(), 20.0, "Weakness II + Smite V vs player: no attack");
    assert!(
        damage_events(&ev, id).is_empty(),
        "no DamageEvent\n{}",
        quiet(&ev)
    );
    let attack_sounds: Vec<String> = sound_names(&ev)
        .into_iter()
        .filter(|n| n.starts_with("entity.player.attack"))
        .collect();
    assert!(
        attack_sounds.is_empty(),
        "no attack sound of any kind: {attack_sounds:?}"
    );
    assert_eq!(
        animations(&ev, id, 1) + animations(&ev, id, 2),
        0,
        "no crit or magic-crit animation"
    );
    b.refresh_inventory(&ar.a).await;
    assert_eq!(
        slot_damage(&ar.a, HOTBAR0),
        Some(0),
        "no wear: {}",
        slot_show(&ar.a, HOTBAR0)
    );
    ar.a.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn weakness_2_smite_5_vs_player_is_no_attack() {
    let b = Backend::smolmc(Spec::survival()).await;
    let ar = arena(&b, true, false).await;
    weakness_smite_case(&b, &ar).await;
}

// ---- attack charge ----------------------------------------------------------------

/// VANILLA: the bonus scales linearly with s, the base with
///   `0.2 + 0.8 s²`. At ticker 0 s = 0.5/12.500001 and magicBoost is still
///   positive, so the magic-crit animation is sent even for a spam click.
///   Ticker 12 gives s = 12.5/12.500001 < 1 (not quite full).
/// EXPECT: health `20 - (7 f(s) + 3 s)` (player, Sharpness V) and
///   `20 - after_armor(7 f(s) + 12.5 s, 2)` (zombie, Smite V) exactly, with
///   Animate(target, 2) once in every case.
/// DETECTS: unscaled enchantment bonus, bonus scaled quadratically like the
///   base, missing magic crit on weak hits.
async fn charge_row(b: &Backend, ar: &Arena, ench: &'static [(&'static str, i32)], t: Tgt, k: u64) {
    arm(b, ar, kit("diamond_sword", ench), &[]).await;
    let id = target_id(b, ar, t).await;
    let ev = charged_attack(b, &ar.a, id, k).await;
    let s = s_of(k as i32);
    let add = damage_bonus(7.0, ench, t);
    check(
        ar,
        t,
        id,
        &ev,
        melee_ench(7.0, add, s, false),
        add > 0.0,
        false,
        &format!("{ench:?} vs {t:?} at ticker {k} (s = {s})"),
    );
}
macro_rules! charge {
    ($($name:ident: $ench:literal, $lvl:literal, $tgt:expr, $k:literal;)*) => {$(
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let b = Backend::smolmc(Spec::survival()).await;
            let ar = arena(&b, matches!($tgt, Tgt::Player), false).await;
            charge_row(&b, &ar, &[($ench, $lvl)], $tgt, $k).await;
        }
    )*};
}
charge! {
    charge_ticker_0_sharpness_5: "sharpness", 5, Tgt::Player, 0;
    charge_ticker_5_sharpness_5: "sharpness", 5, Tgt::Player, 5;
    charge_ticker_11_sharpness_5: "sharpness", 5, Tgt::Player, 11;
    charge_ticker_12_sharpness_5: "sharpness", 5, Tgt::Player, 12;
    charge_ticker_5_smite_5_vs_zombie: "smite", 5, Tgt::Mob(ZOMBIE), 5;
    charge_ticker_5_smite_5_vs_player_adds_nothing: "smite", 5, Tgt::Player, 5;
}

// ---- sweeps -----------------------------------------------------------------------

/// `SWEEPING_DAMAGE_RATIO` with Sweeping Edge `level` (0 = none), as the
/// float `Player.doSweepAttack` reads.
fn ratio(level: i32) -> f32 {
    if level == 0 {
        return 0.0;
    }
    let r = linear(1.0, 1.0, level) / linear(2.0, 1.0, level);
    (0.0f64 + f64::from(r)).clamp(0.0, 1.0) as f32
}

/// VANILLA: see module header (`doSweepAttack`).
/// EXPECT: B (primary) takes `7 f(s) + bonus_B s`; the bystander C takes
///   `(1 + ratio * 7 f(s) + bonus_C) * s`; Sweeping Edge never raises the
///   primary hit; the bystander gets no Animate 2; a crit disables the
///   sweep entirely. Values: SE I 4.5, SE II 1 + 0.6666667f * 7, SE III
///   6.25, SE III + Sharpness V 9.25 on C.
/// DETECTS: Sweeping Edge on the primary target, ratio not L/(L+1),
///   Sharpness missing from the sweep, sweep damage not charge-scaled,
///   magic-crit sent for bystanders.
async fn sweep_row(
    b: &Backend,
    ar: &Arena,
    ench: &'static [(&'static str, i32)],
    k: Option<u64>,
    crit: bool,
) {
    arm(b, ar, kit("diamond_sword", ench), &[]).await;
    let (d, c) = (ar.d(), ar.c());
    let id = d.entity();
    let ev = match (k, crit) {
        (Some(k), _) => charged_attack(b, &ar.a, id, k).await,
        (None, true) => {
            airborne(b, &ar.a).await;
            let ev = strike(b, &ar.a, id).await;
            land(b, &ar.a).await;
            ev
        }
        (None, false) => strike(b, &ar.a, id).await,
    };
    let s = k.map_or(1.0, |k| s_of(k as i32));
    let add = damage_bonus(7.0, ench, Tgt::Player);
    let se = ench
        .iter()
        .find(|(n, _)| *n == "sweeping_edge")
        .map_or(0, |e| e.1);
    let what = format!("sweep {ench:?} ticker {k:?} crit {crit}");
    let primary = melee_ench(7.0, add, s, crit);
    assert_health(d, 20.0 - primary, &format!("{what}: primary"));
    let base = 7.0f32 * damage_factor(s);
    let sweep = if crit {
        0.0
    } else {
        ((1.0f32 + ratio(se) * base) + add) * s
    };
    assert_health(
        c,
        20.0 - sweep,
        &format!("{what}: bystander (ratio {})", ratio(se)),
    );
    assert_eq!(
        animations(&ev, id, 2),
        usize::from(add > 0.0),
        "{what}: primary magic crit"
    );
    assert_eq!(
        animations(&ev, c.entity(), 2),
        0,
        "{what}: no magic crit for the bystander"
    );
    ar.a.assert_healthy();
    c.assert_healthy();
}
macro_rules! sweep {
    ($($name:ident: $ench:expr, $k:expr, $crit:expr;)*) => {$(
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let b = Backend::smolmc(Spec::survival()).await;
            let ar = arena(&b, true, true).await;
            sweep_row(&b, &ar, $ench, $k, $crit).await;
        }
    )*};
}
sweep! {
    sweep_sharpness_5_reaches_bystander: &[("sharpness", 5)], None, false;
    sweep_smite_5_adds_nothing_to_player_bystander: &[("smite", 5)], None, false;
    sweeping_edge_1: &[("sweeping_edge", 1)], None, false;
    sweeping_edge_2: &[("sweeping_edge", 2)], None, false;
    sweeping_edge_3: &[("sweeping_edge", 3)], None, false;
    sweeping_edge_3_plus_sharpness_5: &[("sweeping_edge", 3), ("sharpness", 5)], None, false;
    sweeping_edge_3_at_ticker_11_scales: &[("sweeping_edge", 3)], Some(11), false;
    sweeping_edge_3_crit_disables_sweep: &[("sweeping_edge", 3)], None, true;
}

// ---- stock witnesses -------------------------------------------------------------

macro_rules! stock {
    ($($name:ident: $body:expr;)*) => {$(
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $name() {
            $body.await;
        }
    )*};
}
stock! {
    stock_crits_and_effects: run_stock_crits_and_effects();
    stock_crit_zombie_and_charge_zombie: run_stock_zombie_rows();
    stock_charge_rows: run_stock_charge_rows();
    stock_sweep_rows: run_stock_sweep_rows();
}

async fn run_stock_crits_and_effects() {
    let b = Backend::stock("smolmc-flat").await;
    let ar = arena(&b, true, false).await;
    crit_row(&b, &ar, &[("sharpness", 3)], Tgt::Player).await;
    heal(&b, ar.d(), DEF).await;
    crit_row(&b, &ar, &[("bane_of_arthropods", 5)], Tgt::Player).await;
    heal(&b, ar.d(), DEF).await;
    for (st, wk, crit) in [(1, -1, false), (0, -1, true), (-1, 1, false)] {
        effect_row(&b, &ar, st, wk, crit).await;
        if let Backend::Stock(s) = &b {
            s.run(&format!("effect clear {ATK}"), "Removed").await;
        }
        heal(&b, ar.d(), DEF).await;
    }
    weakness_smite_case(&b, &ar).await;
}

async fn run_stock_zombie_rows() {
    let b = Backend::stock("smolmc-flat").await;
    let ar = arena(&b, false, false).await;
    crit_row(&b, &ar, &[("smite", 1)], Tgt::Mob(ZOMBIE)).await;
    clear_mobs(&b).await;
    charge_row(&b, &ar, &[("smite", 5)], Tgt::Mob(ZOMBIE), 5).await;
}

async fn run_stock_charge_rows() {
    let b = Backend::stock("smolmc-flat").await;
    let ar = arena(&b, true, false).await;
    for k in [0, 5, 11, 12] {
        charge_row(&b, &ar, &[("sharpness", 5)], Tgt::Player, k).await;
        heal(&b, ar.d(), DEF).await;
    }
    charge_row(&b, &ar, &[("smite", 5)], Tgt::Player, 5).await;
}

async fn run_stock_sweep_rows() {
    let b = Backend::stock("smolmc-flat").await;
    let ar = arena(&b, true, true).await;
    let rows: [(&'static [(&'static str, i32)], Option<u64>, bool); 8] = [
        (&[("sharpness", 5)], None, false),
        (&[("smite", 5)], None, false),
        (&[("sweeping_edge", 1)], None, false),
        (&[("sweeping_edge", 2)], None, false),
        (&[("sweeping_edge", 3)], None, false),
        (&[("sweeping_edge", 3), ("sharpness", 5)], None, false),
        (&[("sweeping_edge", 3)], Some(11), false),
        (&[("sweeping_edge", 3)], None, true),
    ];
    for (ench, k, crit) in rows {
        sweep_row(&b, &ar, ench, k, crit).await;
        heal(&b, ar.d(), DEF).await;
        heal(&b, ar.c(), BYS).await;
    }
}
