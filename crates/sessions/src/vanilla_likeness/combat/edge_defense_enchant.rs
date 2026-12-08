//! Protection-family enchantments (EPF per level, damage-type conditions,
//! slot restriction, stacking and the 20 cap) and Thorns invariants.
//! Awaiting independent validation.
//!
//! Enchanted items are created with the vanilla `/item replace` component
//! path (`pvp_support::equip`), which needs operator permission; on SmolMC
//! that gate currently fails (`PRM-01`), so the SmolMC runs stop there and
//! the stock witnesses carry the evidence.
//!
//! VANILLA (paths relative to `unz/net/minecraft/` and `unz/data/minecraft/`):
//! - `world/entity/LivingEntity.java` `getDamageAfterMagicAbsorb`: after
//!   Resistance, unless `BYPASSES_ENCHANTMENTS`,
//!   `EnchantmentHelper.getDamageProtection` → if > 0
//!   `CombatRules.getDamageAfterMagicAbsorb(damage, epf)` =
//!   `damage * (1 - clamp(epf, 0, 20) / 25)`.
//! - `world/item/enchantment/EnchantmentHelper.java` `getDamageProtection`
//!   (`runIterationOnEquipment` over every `EquipmentSlot`, but
//!   `runIterationOnItem` keeps only enchantments whose `matchingSlot(slot)`),
//!   `doPostAttackEffectsWithItemSource` (victim equipment `post_attack`,
//!   called from `Player.attack`; `DamageEntity` only calls `hurtServer`).
//! - `enchantment/protection.json` (`linear(1, 1)`, all but
//!   `#bypasses_invulnerability`, slots `armor`), `fire_protection.json`
//!   (`linear(2, 2)`, `#is_fire`), `blast_protection.json` (`#is_explosion`),
//!   `projectile_protection.json` (`#is_projectile`), `feather_falling.json`
//!   (`linear(3, 3)`, `#is_fall`), `thorns.json` (`post_attack`, enchanted
//!   victim, affected attacker, `random_chance(linear(0.15, 0.15))`,
//!   `damage_entity` `minecraft:thorns` 1..5, `change_item_damage` 2,
//!   slots `any`).
//! - `world/item/enchantment/effects/DamageEntity.java`
//!   (`Mth.randomBetween(random, 1, 5)` → [1, 5), `new DamageSource(thorns,
//!   owner)`), `LivingEntity.playSecondaryHurtSound` (`enchant.thorns.hit`,
//!   PLAYERS, at the hurt entity).
use super::edge_defense_support::*;
use super::formulas::after_armor;
use super::pvp_layers::{hit, prepare};
use super::pvp_support::equip;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// `LevelBasedValue.linear(base, per_level_above_first)` at `level`.
fn linear(base: f32, per: f32, level: i32) -> f32 {
    base + per * (level - 1) as f32
}
/// `CombatRules.getDamageAfterMagicAbsorb`.
fn after_epf(damage: f32, epf: f32) -> f32 {
    let real = epf.clamp(0.0, 20.0);
    damage * (1.0f32 - real / 25.0f32)
}

/// VANILLA: a leather chestplate (3 armor, 0 toughness) with one armor
///   enchantment at `level`; a 7.0 diamond sword hit (`player_attack`: not
///   fire, explosion, projectile or fall, not `bypasses_invulnerability`).
///   Only Protection's condition matches: EPF = `level` (1..4); Fire, Blast
///   and Projectile Protection contribute 0.
/// EXPECT: health `20 - after_epf(after_armor(7, 3, 0), epf)`.
/// DETECTS: wrong EPF per level, tag conditions ignored (any protection
///   enchantment reducing melee), EPF applied before armor.
async fn melee_vs_enchanted_chestplate(b: &Backend, enchantment: &str, level: i32, epf: f32) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "diamond_sword", 1)], &[]).await;
    let spec = format!("leather_chestplate[enchantments={{\"minecraft:{enchantment}\":{level}}}]");
    equip(b, &d, DEFENDER, &[(CHEST, spec.as_str(), 1)]).await;
    b.tick_bulk(CHARGE).await;
    hit(b, &a, &d).await;
    let want = 20.0f32 - after_epf(after_armor(7.0, 3.0, 0.0), epf);
    assert_health(
        &d,
        want,
        &format!("sword vs leather chestplate {enchantment} {level} (EPF {epf})"),
    );
    d.assert_healthy();
}
macro_rules! melee_rows {
    ($($id:ident, $stock:ident: $ench:literal, $lvl:expr, $epf:expr;)*) => {$(
        #[tokio::test(start_paused = true)]
        async fn $id() {
            let b = Backend::smolmc(Spec::survival()).await;
            melee_vs_enchanted_chestplate(&b, $ench, $lvl, $epf).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            melee_vs_enchanted_chestplate(&b, $ench, $lvl, $epf).await;
        }
    )*};
}
melee_rows! {
    protection_i_melee, stock_protection_i_melee: "protection", 1, linear(1.0, 1.0, 1);
    protection_ii_melee, stock_protection_ii_melee: "protection", 2, linear(1.0, 1.0, 2);
    protection_iii_melee, stock_protection_iii_melee: "protection", 3, linear(1.0, 1.0, 3);
    protection_iv_melee, stock_protection_iv_melee: "protection", 4, linear(1.0, 1.0, 4);
    fire_protection_iv_ignored_for_melee, stock_fire_protection_iv_ignored_for_melee: "fire_protection", 4, 0.0;
    blast_protection_iv_ignored_for_melee, stock_blast_protection_iv_ignored_for_melee: "blast_protection", 4, 0.0;
    projectile_protection_iv_ignored_for_melee, stock_projectile_protection_iv_ignored_for_melee: "projectile_protection", 4, 0.0;
}

/// VANILLA: protection.json `slots: ["armor"]`; `runIterationOnItem` skips
///   an enchantment whose `matchingSlot(MAINHAND)` is false, and a held
///   chestplate gives no ARMOR modifier.
/// EXPECT: a Protection IV leather chestplate held in the main hand: the
///   7.0 hit deals 7.0 (13.0).
/// DETECTS: protection counted from hand-held items.
async fn held_protection(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "diamond_sword", 1)], &[]).await;
    equip(
        b,
        &d,
        DEFENDER,
        &[(
            HOTBAR0,
            "leather_chestplate[enchantments={\"minecraft:protection\":4}]",
            1,
        )],
    )
    .await;
    b.tick_bulk(CHARGE).await;
    hit(b, &a, &d).await;
    assert_health(&d, 13.0, "held Protection IV chestplate is ignored");
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn protection_on_held_chestplate_is_ignored() {
    let b = Backend::smolmc(Spec::survival()).await;
    held_protection(&b).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_protection_on_held_chestplate_is_ignored() {
    let b = Backend::stock("smolmc-flat").await;
    held_protection(&b).await;
}

/// VANILLA: 7-block fall, 4.0 `fall` damage (bypasses armor, in `#is_fall`,
///   not `bypasses_invulnerability`). Feather Falling `linear(3, 3)` and
///   Protection `linear(1, 1)` both match and add up per piece and across
///   pieces; `CombatRules.getDamageAfterMagicAbsorb` clamps the sum to 20.
/// EXPECT: health `20 - 4 * (1 - min(epf, 20) / 25)` for the rows: FF I-III
///   (3, 6, 9); Prot IV helmet + Prot III chest + FF IV boots (19 → 0.96);
///   Prot IV helmet + chest + FF IV boots (20 → 0.8); Prot IV on all four
///   pieces + FF IV boots (28 → capped 20 → 0.8).
/// DETECTS: FF level scaling, missing cross-piece or cross-enchantment
///   stacking, a missing cap (28 would give 4 * -0.12), a cap below 20.
async fn fall_epf(b: &Backend, items: &[(usize, &str, i32)], epf: f32) {
    let (_a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    equip(b, &d, DEFENDER, items).await;
    let ev = fall_seven(b, &d, B_POS[0], B_POS[2]).await;
    assert_eq!(
        dtype_names(&d, &ev, d.entity()),
        vec!["minecraft:fall".to_string()],
        "one fall hit: {}",
        quiet(&ev)
    );
    assert_health(
        &d,
        20.0f32 - after_epf(4.0, epf),
        &format!("7-block fall with EPF {epf}"),
    );
    d.assert_healthy();
}
const FF_I: [(usize, &str, i32); 1] = [(
    FEET,
    "leather_boots[enchantments={\"minecraft:feather_falling\":1}]",
    1,
)];
const FF_II: [(usize, &str, i32); 1] = [(
    FEET,
    "leather_boots[enchantments={\"minecraft:feather_falling\":2}]",
    1,
)];
const FF_III: [(usize, &str, i32); 1] = [(
    FEET,
    "leather_boots[enchantments={\"minecraft:feather_falling\":3}]",
    1,
)];
const EPF_19: [(usize, &str, i32); 3] = [
    (
        HEAD,
        "leather_helmet[enchantments={\"minecraft:protection\":4}]",
        1,
    ),
    (
        CHEST,
        "leather_chestplate[enchantments={\"minecraft:protection\":3}]",
        1,
    ),
    (
        FEET,
        "leather_boots[enchantments={\"minecraft:feather_falling\":4}]",
        1,
    ),
];
const EPF_20: [(usize, &str, i32); 3] = [
    (
        HEAD,
        "leather_helmet[enchantments={\"minecraft:protection\":4}]",
        1,
    ),
    (
        CHEST,
        "leather_chestplate[enchantments={\"minecraft:protection\":4}]",
        1,
    ),
    (
        FEET,
        "leather_boots[enchantments={\"minecraft:feather_falling\":4}]",
        1,
    ),
];
const EPF_28: [(usize, &str, i32); 4] = [
    (
        HEAD,
        "leather_helmet[enchantments={\"minecraft:protection\":4}]",
        1,
    ),
    (
        CHEST,
        "leather_chestplate[enchantments={\"minecraft:protection\":4}]",
        1,
    ),
    (
        LEGS,
        "leather_leggings[enchantments={\"minecraft:protection\":4}]",
        1,
    ),
    (
        FEET,
        "leather_boots[enchantments={\"minecraft:protection\":4,\"minecraft:feather_falling\":4}]",
        1,
    ),
];
macro_rules! fall_rows {
    ($($id:ident: $items:expr, $epf:expr;)*) => {$(
        #[tokio::test(start_paused = true)]
        async fn $id() {
            let b = Backend::smolmc(Spec::survival()).await;
            fall_epf(&b, &$items, $epf).await;
        }
    )*};
}
fall_rows! {
    feather_falling_i_fall: FF_I, linear(3.0, 3.0, 1);
    feather_falling_ii_fall: FF_II, linear(3.0, 3.0, 2);
    feather_falling_iii_fall: FF_III, linear(3.0, 3.0, 3);
    epf_19_just_below_cap_fall: EPF_19, 4.0 + 3.0 + 12.0;
    epf_20_at_cap_fall: EPF_20, 4.0 + 4.0 + 12.0;
    epf_28_capped_at_20_fall: EPF_28, 4.0 * 4.0 + 12.0;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_feather_falling_ii_fall() {
    let b = Backend::stock("smolmc-flat").await;
    fall_epf(&b, &FF_II, linear(3.0, 3.0, 2)).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_epf_19_just_below_cap_fall() {
    let b = Backend::stock("smolmc-flat").await;
    fall_epf(&b, &EPF_19, 19.0).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_epf_28_capped_at_20_fall() {
    let b = Backend::stock("smolmc-flat").await;
    fall_epf(&b, &EPF_28, 28.0).await;
}

/// VANILLA: Entity.lavaHurt 4.0 `lava` (in `#is_fire`, not bypasses_armor).
///   Leather boots (1 armor) with Fire Protection IV: armor first
///   (after_armor(4, 1, 0)), then EPF `linear(2, 2)` at IV = 8.
/// EXPECT: first lava hit leaves `20 - after_epf(after_armor(4, 1, 0), 8)`.
/// DETECTS: Fire Protection not matching lava, EPF before armor.
async fn fire_protection_lava(b: &Backend) {
    let (_a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    equip(
        b,
        &d,
        DEFENDER,
        &[(
            FEET,
            "leather_boots[enchantments={\"minecraft:fire_protection\":4}]",
            1,
        )],
    )
    .await;
    let lava = dtype(&d, "lava");
    let m = d.mark();
    super::edge_defense_tags::lava_one_tick(b, &d).await;
    let ev = d.events_since(m);
    let want = 20.0f32 - after_epf(after_armor(4.0, 1.0, 0.0), linear(2.0, 2.0, 4));
    assert_eq!(
        health_after_first(&ev, d.entity(), lava),
        Some(want),
        "lava vs leather boots with Fire Protection IV: {}",
        quiet(&ev)
    );
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn fire_protection_iv_reduces_lava_after_armor() {
    let b = Backend::smolmc(Spec::survival()).await;
    fire_protection_lava(&b).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_fire_protection_iv_reduces_lava_after_armor() {
    let b = Backend::stock("smolmc-flat").await;
    fire_protection_lava(&b).await;
}

/// Punches `a` → `d` `n` times, 12 ticks apart (beyond both damage windows),
/// healing the attacker to full before each punch when `heal` is set
/// (SmolMC fixture; stock `instant_health` IV). Returns, per punch, the
/// attacker's events and the attacker health right before it.
async fn punches(
    b: &Backend,
    a: &Client,
    d: &Client,
    n: usize,
    heal: bool,
) -> Vec<(f32, Vec<Event>)> {
    let mut out = Vec::new();
    for _ in 0..n {
        if heal {
            match b {
                Backend::SmolMc(s) => s.fixture_vitals(a, 20.0, 17, 0.0, 0.0).await,
                Backend::Stock(_) => {
                    give_effect(b, a, ATTACKER, "instant_health", 4, 1, true).await
                }
            }
            b.tick_bulk(2).await;
        }
        let before = health(a);
        let am = a.mark();
        hit(b, a, d).await;
        b.tick_bulk(10).await;
        out.push((before, a.events_since(am)));
    }
    out
}

/// VANILLA: thorns.json `post_attack` runs only from `Player.attack` (via
///   `EnchantmentHelper.doPostAttackEffectsWithItemSource`); the thorns hit
///   itself is `DamageEntity` → `hurtServer`, which never runs post-attack
///   effects. So with Thorns III on both chestplates, the defender's thorns
///   can hurt the attacker but the attacker's thorns never answer it. Each
///   proc adds `change_item_damage` 2 to the defender's chestplate, on top
///   of `(int) max(1, 1/4) = 1` per punch; the attacker's thorns chestplate
///   only takes the 1 per thorns hit it receives, never +2.
/// EXPECT: over 20 punches: the defender gets no `minecraft:thorns`
///   DamageEvent; every thorns DamageEvent on the attacker has cause and
///   direct = defender; defender chestplate damage = 20 + 2 × procs;
///   attacker chestplate damage = procs.
/// WHY: the procs count is observed, not predicted. PRECONDITION: at least
///   one proc (miss probability 0.55^20 ≈ 6.4e-6).
/// DETECTS: thorns triggering thorns, thorns not wearing its item by 2,
///   thorns attributed to the wrong entity.
async fn thorns_vs_thorns(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    let thorny = |item: &'static str| -> [(usize, &'static str, i32); 4] {
        [
            (HEAD, "diamond_helmet", 1),
            (CHEST, item, 1),
            (LEGS, "diamond_leggings", 1),
            (FEET, "diamond_boots", 1),
        ]
    };
    let set = thorny("diamond_chestplate[enchantments={\"minecraft:thorns\":3}]");
    equip(b, &a, ATTACKER, &set).await;
    equip(b, &d, DEFENDER, &set).await;
    let dm = d.mark();
    let rounds = punches(b, &a, &d, 20, false).await;
    let thorns = dtype(&a, "thorns");
    let mut procs = 0;
    for (_, ev) in &rounds {
        for (t, cause, direct, _) in damage_events(ev, a.entity()) {
            if t == thorns {
                procs += 1;
                assert_eq!(
                    (cause, direct),
                    (d.entity(), d.entity()),
                    "thorns source is the defender"
                );
            }
        }
    }
    assert!(
        procs > 0,
        "PRECONDITION: Thorns III proced at least once in 20 punches"
    );
    let dev = d.events_since(dm);
    assert!(
        !damage_events(&dev, d.entity())
            .iter()
            .any(|(t, ..)| *t == thorns),
        "defender never takes thorns damage: {}",
        quiet(&dev)
    );
    let dw = wear(b, &d, &[CHEST]).await[0];
    let aw = wear(b, &a, &[CHEST]).await[0];
    assert_eq!(
        dw,
        Some(20 + 2 * procs),
        "defender chestplate: 1 per punch + 2 per proc ({procs} procs)"
    );
    assert_eq!(
        aw,
        Some(procs),
        "attacker chestplate: 1 per thorns hit taken, no own +2 ({procs} procs)"
    );
    a.assert_healthy();
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn thorns_never_reflects_thorns() {
    let b = Backend::smolmc(Spec::survival()).await;
    thorns_vs_thorns(&b).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_thorns_never_reflects_thorns() {
    let b = Backend::stock("smolmc-flat").await;
    thorns_vs_thorns(&b).await;
}

/// VANILLA: thorns.json `slots: ["any"]` matches MAINHAND, and
///   `runIterationOnEquipment` visits every equipment slot, so a Thorns III
///   chestplate held in the defender's main hand still procs. The held item
///   is not an armor slot, so it only takes the `change_item_damage` 2 per
///   proc. Each proc plays `enchant.thorns.hit` (PLAYERS) at the attacker;
///   the unarmored attacker loses `[1, 5)` per proc (healed before each
///   punch).
/// EXPECT: over 20 punches: per proc, attacker health loss in [1.0, 5.0) and
///   one `enchant.thorns.hit` sound; held chestplate damage = 2 × procs.
/// WHY: PRECONDITION at least one proc (miss probability ≈ 6.4e-6).
/// DETECTS: thorns limited to armor slots, damage outside the vanilla range,
///   missing thorns sound, hit wear applied to a held item.
async fn thorns_held(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    equip(
        b,
        &d,
        DEFENDER,
        &[
            (
                HOTBAR0,
                "diamond_chestplate[enchantments={\"minecraft:thorns\":3}]",
                1,
            ),
            (HEAD, "diamond_helmet", 1),
            (LEGS, "diamond_leggings", 1),
            (FEET, "diamond_boots", 1),
        ],
    )
    .await;
    let rounds = punches(b, &a, &d, 20, true).await;
    let thorns = dtype(&a, "thorns");
    let mut procs = 0;
    for (before, ev) in &rounds {
        let n = damage_events(ev, a.entity())
            .iter()
            .filter(|(t, ..)| *t == thorns)
            .count();
        if n == 0 {
            continue;
        }
        procs += n as i32;
        let after = health_values(ev).last().copied().unwrap_or(*before);
        let lost = before - after;
        assert!(
            (1.0..5.0).contains(&lost),
            "thorns damage in [1, 5): lost {lost}"
        );
        let snd: Vec<Snd> = sounds(ev)
            .into_iter()
            .filter(|s| s.name == "enchant.thorns.hit")
            .collect();
        assert_eq!(snd.len(), 1, "one thorns sound per proc: {snd:?}");
        assert_eq!(snd[0].source, SRC_PLAYERS, "thorns sound source PLAYERS");
    }
    assert!(
        procs > 0,
        "PRECONDITION: held Thorns III proced at least once in 20 punches"
    );
    assert_eq!(
        wear(b, &d, &[HOTBAR0]).await[0],
        Some(2 * procs),
        "held thorns item: 2 per proc only ({procs} procs)"
    );
    a.assert_healthy();
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn thorns_on_held_item_procs_and_wears_two_per_proc() {
    let b = Backend::smolmc(Spec::survival()).await;
    thorns_held(&b).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_thorns_on_held_item_procs_and_wears_two_per_proc() {
    let b = Backend::stock("smolmc-flat").await;
    thorns_held(&b).await;
}

/// VANILLA: protection.json requires the source NOT to be in
///   `#bypasses_invulnerability`; `out_of_world` is (and bypasses armor and
///   resistance). `LivingEntity.onBelowWorld` → `hurt(outOfWorld(), 4.0F)`.
/// EXPECT: with Protection IV on four diamond pieces (16 EPF), below y -128
///   the first `out_of_world` hit leaves exactly 16.0.
/// DETECTS: Protection applied to void damage.
/// LIMITS: moves the defender with `Backend::move_player` (stock `/tp`);
///   the health checked is the SetHealth that follows the first void hit.
async fn void_ignores_protection(b: &Backend) {
    let (_a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    let set: Vec<(usize, String, i32)> = DIAMOND_SET
        .iter()
        .map(|(s, n, c)| {
            (
                *s,
                format!("{n}[enchantments={{\"minecraft:protection\":4}}]"),
                *c,
            )
        })
        .collect();
    let slots: Vec<(usize, &str, i32)> = set.iter().map(|(s, n, c)| (*s, n.as_str(), *c)).collect();
    equip(b, &d, DEFENDER, &slots).await;
    let oow = dtype(&d, "out_of_world");
    let m = d.mark();
    b.move_player(&d, DEFENDER, [2.5, -130.0, 0.5], None).await;
    b.until(&d, 20, "first out_of_world DamageEvent", |st| {
        st.events[m..].iter().any(|e| matches!(e.pkt, Cb::DamageEvent { id, source_type, .. } if id == st.entity && source_type == oow))
    })
    .await;
    b.tick(1).await;
    let ev = d.events_since(m);
    assert_eq!(
        health_after_first(&ev, d.entity(), oow),
        Some(16.0),
        "void damage ignores Protection IV x4: {}",
        quiet(&ev)
    );
}
#[tokio::test(start_paused = true)]
async fn protection_does_not_reduce_out_of_world() {
    let b = Backend::smolmc(Spec::void()).await;
    void_ignores_protection(&b).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_protection_does_not_reduce_out_of_world() {
    let b = Backend::stock("smolmc-flat").await;
    void_ignores_protection(&b).await;
}
