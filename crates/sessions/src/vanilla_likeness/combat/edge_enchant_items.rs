//! Item-side offensive enchantment effects: Fire Aspect smelting loot,
//! Looting bounds, Mending repair, Unbreaking wear bounds and melee
//! Channeling. Awaiting validation.
//!
//! VANILLA (paths relative to `unz/`):
//! - `data/minecraft/loot_table/entities/{cow,pig}.json`: beef / porkchop
//!   `set_count` uniform [1, 3], `furnace_smelt` when the victim
//!   `is_on_fire` OR the `direct_attacker`'s main hand has an enchantment in
//!   `#minecraft:smelts_loot` (= fire_aspect), then
//!   `enchanted_count_increase` looting uniform [0, 1] per level; cow
//!   leather [0, 2] plus the same Looting increase.
//!   `EnchantedCountIncreaseFunction.run`: `grow(round(level * u))`, level
//!   from `EnchantmentHelper.getEnchantmentLevel` over the enchantment's
//!   slots (`mainhand` for looting) of the killer.
//! - `net/minecraft/world/entity/ExperienceOrb.java` `playerTouch` /
//!   `repairPlayerItems` (300-341): picks a damaged item with a
//!   `repair_with_xp` enchantment from the player's equipment
//!   (`EnchantmentHelper.getRandomItemWith`; mending `slots: any`), repairs
//!   `min(value * 2, damage)` (`mending.json` multiply 2), and gives
//!   `value - repair * value / (value * 2)` points back (integer
//!   arithmetic) after recursing over other damaged items.
//! - `net/minecraft/world/item/ItemStack.java` `hurtAndBreak` /
//!   `processDurabilityChange`; `unbreaking.json` `remove_binomial` with
//!   chance L/(L+1) for non-armour (`RemoveBinomial.process`: each of the
//!   `n` points is removed independently for n <= 128).
//! - `data/minecraft/enchantment/channeling.json` post_attack requires
//!   `direct_attacker` of type `minecraft:trident`; a melee hit's direct
//!   attacker is the player.
use super::edge_enchant_support::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// Total item count per item name over item entities added in `ev`.
fn drops(ev: &[Event], viewer: &Client) -> std::collections::BTreeMap<String, i32> {
    let item = vanilla::entity_type("item");
    let ids: Vec<i32> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == item => Some(id),
            _ => None,
        })
        .collect();
    let st = viewer.st();
    let mut out = std::collections::BTreeMap::new();
    for id in ids {
        if let Some(MetaValue::Stack(s)) = st.entities.get(&id).and_then(|e| e.meta.get(&8)) {
            *out.entry(s.name().to_string()).or_insert(0) += s.count;
        }
    }
    out
}

/// One lethal hit on a fresh mob with `main` (plus `extra` slots).
async fn kill(
    b: &Backend,
    ar: &Arena,
    mob: Mob,
    main: Kit,
    extra: &[(usize, Kit)],
) -> std::collections::BTreeMap<String, i32> {
    arm(b, ar, main, extra).await;
    let id = target_id(b, ar, Tgt::Mob(mob)).await;
    let m = ar.a.mark();
    strike(b, &ar.a, id).await;
    b.tick_bulk(3).await;
    let ev = ar.a.events_since(m);
    assert!(
        entity_events(&ev, id).contains(&3),
        "PRECONDITION: one hit kills the {}\n{}",
        mob.kind,
        quiet(&ev)
    );
    drops(&ev, &ar.a)
}

/// Netherite sword (8) + Sharpness V (3) = 11 >= 10: one hit kills a cow
/// or pig.
const KILLER: &[(&str, i32)] = &[("sharpness", 5)];

/// VANILLA: see module header. The killing hit ignites the victim only in
///   `itemAttackInteraction`, after it died, so the smelting comes from the
///   `smelts_loot` main-hand branch.
/// EXPECT: cow: cooked_beef in [1, 3], no raw beef, leather in [0, 2]; pig:
///   cooked_porkchop in [1, 3], no raw porkchop.
/// DETECTS: Fire Aspect kills dropping raw meat, smelting keyed on the
///   victim's fire state only.
async fn fire_aspect_loot(b: &Backend, ar: &Arena, mob: Mob) {
    let d = kill(
        b,
        ar,
        mob,
        kit("netherite_sword", &[("sharpness", 5), ("fire_aspect", 1)]),
        &[],
    )
    .await;
    let (cooked, raw) = if mob.kind == "cow" {
        ("cooked_beef", "beef")
    } else {
        ("cooked_porkchop", "porkchop")
    };
    let n = d.get(cooked).copied().unwrap_or(0);
    assert!(
        (1..=3).contains(&n),
        "{cooked} count {n} outside [1, 3]: {d:?}"
    );
    assert!(
        !d.contains_key(raw),
        "no raw {raw} from a Fire Aspect kill: {d:?}"
    );
    if mob.kind == "cow" {
        assert!(
            (0..=2).contains(&d.get("leather").copied().unwrap_or(0)),
            "leather in [0, 2]: {d:?}"
        );
    }
    let allowed = [cooked, "leather"];
    assert!(
        d.keys().all(|k| allowed.contains(&k.as_str())),
        "only {allowed:?} drop: {d:?}"
    );
}
#[tokio::test(start_paused = true)]
async fn fire_aspect_kill_cow_drops_cooked_beef() {
    let b = Backend::smolmc(Spec::survival()).await;
    let ar = arena(&b, false, false).await;
    fire_aspect_loot(&b, &ar, COW).await;
}
#[tokio::test(start_paused = true)]
async fn fire_aspect_kill_pig_drops_cooked_porkchop() {
    let b = Backend::smolmc(Spec::survival()).await;
    let ar = arena(&b, false, false).await;
    fire_aspect_loot(&b, &ar, PIG).await;
}

/// EXPECT: main-hand Looting L cow kill: beef in [1, 3 + L], leather in
///   [0, 2 + L], no cooked beef. Looting III in the off hand only: beef in
///   [1, 3], leather in [0, 2].
/// DETECTS: counts outside the vanilla range for every seed (Looting
///   applied twice, applied from the off hand, or added to the minimum).
/// LIMITS: Looting is random (`uniform` [0, 1] per level); only the
///   bounds are guaranteed, so a missing Looting bonus passes these rows.
async fn looting_loot(b: &Backend, ar: &Arena, level: i32, offhand: bool) {
    static LV: [&[(&str, i32)]; 3] = [&[("looting", 1)], &[("looting", 2)], &[("looting", 3)]];
    static MAIN: [&[(&str, i32)]; 3] = [
        &[("sharpness", 5), ("looting", 1)],
        &[("sharpness", 5), ("looting", 2)],
        &[("sharpness", 5), ("looting", 3)],
    ];
    let d = if offhand {
        kill(
            b,
            ar,
            COW,
            kit("netherite_sword", KILLER),
            &[(OFFHAND, kit("diamond_sword", LV[level as usize - 1]))],
        )
        .await
    } else {
        kill(
            b,
            ar,
            COW,
            kit("netherite_sword", MAIN[level as usize - 1]),
            &[],
        )
        .await
    };
    let eff = if offhand { 0 } else { level };
    let beef = d.get("beef").copied().unwrap_or(0);
    let leather = d.get("leather").copied().unwrap_or(0);
    assert!(
        (1..=3 + eff).contains(&beef),
        "Looting {level} (offhand {offhand}): beef {beef} outside [1, {}]: {d:?}",
        3 + eff
    );
    assert!(
        (0..=2 + eff).contains(&leather),
        "Looting {level} (offhand {offhand}): leather {leather} outside [0, {}]: {d:?}",
        2 + eff
    );
    assert!(
        !d.contains_key("cooked_beef"),
        "no smelting without Fire Aspect: {d:?}"
    );
}
macro_rules! looting {
    ($($name:ident: $lvl:literal, $off:literal;)*) => {$(
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let b = Backend::smolmc(Spec::survival()).await;
            let ar = arena(&b, false, false).await;
            looting_loot(&b, &ar, $lvl, $off).await;
        }
    )*};
}
looting! {
    looting_1_cow_bounds: 1, false;
    looting_2_cow_bounds: 2, false;
    looting_3_cow_bounds: 3, false;
    looting_3_offhand_does_not_raise_bounds: 3, true;
}

/// EXPECT: (a) a main-hand Mending sword at damage 5 touching a value-10
///   orb: damage 0, 10 - 5*10/20 = 8 experience points; (b) at damage 30:
///   damage 10 (repair 20), 0 points; (c) Mending sword at damage 5 in the
///   off hand (`slots: any`): repaired to 0, 8 points; (d) an undamaged
///   Mending sword: unchanged, all 10 points.
/// DETECTS: Mending repairing 1:1, ignoring the off hand, losing or
///   duplicating the leftover experience.
async fn mending(
    b: &Backend,
    ar: &Arena,
    damage: i32,
    slot: usize,
    want_damage: i32,
    want_xp: i32,
) {
    let mk = Kit {
        item: "diamond_sword",
        ench: &[("mending", 1)],
        damage,
    };
    equip(b, &ar.a, ATK, &[(slot, mk)]).await;
    let total_xp = |c: &Client| {
        c.st()
            .events
            .iter()
            .rev()
            .find_map(|e| match e.pkt {
                Cb::Experience { total, .. } => Some(total),
                _ => None,
            })
            .unwrap_or(0)
    };
    let before = total_xp(&ar.a);
    let m = ar.a.mark();
    op(
        b,
        &ar.a,
        "summon minecraft:experience_orb 0.5 64.0 0.5 {Value:10s}",
        "Summoned new ",
        "commands.summon.success",
    )
    .await;
    let orb = vanilla::entity_type("experience_orb");
    b.until(
        &ar.a,
        40,
        "PRECONDITION: the orb appeared and was collected",
        |st| {
            st.events[m..]
                .iter()
                .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == orb))
                && !st.entities.values().any(|e| e.kind == orb)
        },
    )
    .await;
    b.tick_bulk(5).await;
    b.refresh_inventory(&ar.a).await;
    assert_eq!(
        slot_damage(&ar.a, slot),
        Some(want_damage),
        "Mending sword (slot {slot}, damage {damage}) after a 10-point orb: {}",
        slot_show(&ar.a, slot)
    );
    // `Player.giveExperiencePoints` adds to `totalExperience` (SetExperience
    // `total`); compare the increase across the pickup.
    let gained = total_xp(&ar.a) - before;
    assert_eq!(
        gained, want_xp,
        "experience points left after Mending repair (total {before} before the orb)"
    );
    ar.a.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn mending_repairs_two_per_point_and_returns_rest() {
    let b = Backend::smolmc(Spec::survival()).await;
    let ar = arena(&b, false, false).await;
    mending(&b, &ar, 5, HOTBAR0, 0, 8).await;
}
#[tokio::test(start_paused = true)]
async fn mending_consumes_whole_orb_on_heavily_damaged_sword() {
    let b = Backend::smolmc(Spec::survival()).await;
    let ar = arena(&b, false, false).await;
    mending(&b, &ar, 30, HOTBAR0, 10, 0).await;
}
#[tokio::test(start_paused = true)]
async fn mending_repairs_offhand_item() {
    let b = Backend::smolmc(Spec::survival()).await;
    let ar = arena(&b, false, false).await;
    mending(&b, &ar, 5, OFFHAND, 0, 8).await;
}
#[tokio::test(start_paused = true)]
async fn mending_undamaged_sword_gives_all_experience() {
    let b = Backend::smolmc(Spec::survival()).await;
    let ar = arena(&b, false, false).await;
    mending(&b, &ar, 0, HOTBAR0, 0, 10).await;
}

/// EXPECT: over 8 successful hits on B, a diamond sword with Unbreaking III
///   wears 0 or 1 per hit and a diamond axe with Unbreaking III wears 0, 1
///   or 2 per hit (`Weapon.itemDamagePerAttack` 1 / 2, each point removed
///   with probability 3/4); never more than the unenchanted wear.
/// DETECTS: Unbreaking increasing wear, wear applied before the binomial,
///   or the binomial removing more than the requested points.
/// LIMITS: the removal is random; only these per-hit bounds hold for every
///   seed (no distribution is asserted).
async fn unbreaking(b: &Backend, ar: &Arena, item: &'static str, per_hit: i32) {
    static U3: &[(&str, i32)] = &[("unbreaking", 3)];
    arm(b, ar, kit(item, U3), &[]).await;
    let mut last = 0;
    let mut log = Vec::new();
    for _ in 0..8 {
        strike(b, &ar.a, ar.d().entity()).await;
        b.refresh_inventory(&ar.a).await;
        let now = slot_damage(&ar.a, HOTBAR0).expect("weapon still held");
        log.push(now - last);
        assert!(
            (0..=per_hit).contains(&(now - last)),
            "{item} Unbreaking III wear per hit {:?} outside [0, {per_hit}]",
            log
        );
        last = now;
        heal(b, ar.d(), DEF).await;
    }
    ar.a.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn unbreaking_3_sword_wear_per_hit_bounded() {
    let b = Backend::smolmc(Spec::survival()).await;
    let ar = arena(&b, true, false).await;
    unbreaking(&b, &ar, "diamond_sword", 1).await;
}
#[tokio::test(start_paused = true)]
async fn unbreaking_3_axe_wear_per_hit_bounded() {
    let b = Backend::smolmc(Spec::survival()).await;
    let ar = arena(&b, true, false).await;
    unbreaking(&b, &ar, "diamond_axe", 2).await;
}

/// EXPECT: during a thunderstorm (`Level.isThundering`: thunder level *
///   rain level > 0.9, both ramping 0.01 per tick after `/weather
///   thunder`), a melee hit with a Channeling trident on B under open sky
///   deals the plain 9 damage and summons no lightning bolt.
/// DETECTS: Channeling firing on melee hits.
async fn channeling_melee(b: &Backend, ar: &Arena) {
    op(
        b,
        &ar.a,
        "weather thunder",
        "Set the weather to rain and thunder",
        "commands.weather.set.thunder",
    )
    .await;
    b.tick_bulk(120).await;
    let (rain, thunder) = {
        let st = ar.a.st();
        let last = |ev: u8| {
            st.events
                .iter()
                .rev()
                .find_map(|e| match e.pkt {
                    Cb::GameEvent { event, param } if event == ev => Some(param),
                    _ => None,
                })
                .unwrap_or(0.0)
        };
        (last(7), last(8))
    };
    assert!(
        rain * thunder > 0.9,
        "PRECONDITION: thundering (rain {rain}, thunder {thunder})"
    );
    arm(b, ar, kit("trident", &[("channeling", 1)]), &[]).await;
    let ev = strike(b, &ar.a, ar.d().entity()).await;
    b.tick_bulk(5).await;
    let bolt = vanilla::entity_type("lightning_bolt");
    let all = ev;
    assert!(
        !all.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == bolt)),
        "no lightning from a melee Channeling hit"
    );
    assert_health(
        ar.d(),
        20.0 - melee_ench(attr_of("trident"), 0.0, 1.0, false),
        "Channeling melee: plain trident damage",
    );
    ar.a.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn channeling_melee_in_thunder_summons_no_lightning() {
    let b = Backend::smolmc(Spec::survival()).await;
    let ar = arena(&b, true, false).await;
    channeling_melee(&b, &ar).await;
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
    stock_loot_rows: run_stock_loot_rows();
    stock_mending_rows: run_stock_mending_rows();
    stock_unbreaking_rows: run_stock_unbreaking_rows();
    stock_channeling_melee: run_stock_channeling();
}

async fn run_stock_loot_rows() {
    let b = Backend::stock("smolmc-flat").await;
    let ar = arena(&b, false, false).await;
    for mob in [COW, PIG] {
        fire_aspect_loot(&b, &ar, mob).await;
        clear_mobs(&b).await;
    }
    for (level, off) in [(1, false), (2, false), (3, false), (3, true)] {
        looting_loot(&b, &ar, level, off).await;
        clear_mobs(&b).await;
    }
}
async fn run_stock_mending_rows() {
    let b = Backend::stock("smolmc-flat").await;
    let ar = arena(&b, false, false).await;
    for (damage, slot, wd, wx) in [
        (5, HOTBAR0, 0, 8),
        (30, HOTBAR0, 10, 0),
        (5, OFFHAND, 0, 8),
        (0, HOTBAR0, 0, 10),
    ] {
        mending(&b, &ar, damage, slot, wd, wx).await;
    }
}
async fn run_stock_unbreaking_rows() {
    let b = Backend::stock("smolmc-flat").await;
    let ar = arena(&b, true, false).await;
    unbreaking(&b, &ar, "diamond_sword", 1).await;
    unbreaking(&b, &ar, "diamond_axe", 2).await;
}
async fn run_stock_channeling() {
    let b = Backend::stock("smolmc-flat").await;
    let ar = arena(&b, true, false).await;
    channeling_melee(&b, &ar).await;
}
