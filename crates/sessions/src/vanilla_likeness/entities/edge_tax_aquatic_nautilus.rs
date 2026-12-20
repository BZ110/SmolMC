//! 26.3 Nautilus & ZombieNautilus taxonomy witnesses:
//! NOTE (re-inventory R8): `zombie_nautilus` is ABSENT from the current
//! `MobKind::from_name` roster, so every zombie_nautilus leg below is
//! kind-masked (Ruling C); the stock witnesses carry the vanilla contract.
//! - Taming (1/3 probability with `#nautilus_taming_items`, `pufferfish_bucket` -> `water_bucket`),
//!   healing (`2.0F * nutrition`), and breeding (`Nautilus` inherits owner vs `ZombieNautilus`
//!   `canBeABaby=false` + `getBreedOffspring=null`)
//! - Equipment gates (untamed/baby reject), underwater vs land saddle sounds, 5 nautilus armor attrs,
//!   shearing precedence (`BODY` before `SADDLE`), `Cb::MountScreenOpen (0x2a)`
//! - Underwater riding (`BREATH_OF_THE_NAUTILUS` dur 60 / mod-40 refresh, pauses player air drain
//!   without refilling!), dash (`DASH` idx 20 clears tick+7, `dash_ready` tick+40 / exact 33t delta)
//! - Dry-out (`Nautilus` `!NoAI` -> `dry_out` 2.0F) vs `ZombieNautilus` dry immunity + daylight burn
//!   + `BODY` armor sun protection + `DATA_VARIANT_ID` (idx 21) + Poison immunity + `ChargeAttack`
//!
//! VANILLA (`unz/net/minecraft/world/entity/animal/nautilus/`):
//! - `AbstractNautilus.java:75-115,145-147,261-273,300-479,522-524`
//! - `Nautilus.java:27,47-151`
//! - `ZombieNautilus.java:42-183`

use super::edge_tax_aquatic_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// VANILLA (`AbstractNautilus.java:99-111,392-439`, `Nautilus.java:50-53`, `ZombieNautilus.java:53-55,181-183`):
/// - `pufferfish_bucket` returns `water_bucket` and rolls `random.nextInt(3) == 0` (1/3 tame).
/// - Feeding tamed nautilus `cod` (nutrition 2) heals `4.0` (`2.0F * nutrition`), `cooked_cod` (5) caps at `15.0`.
/// - Breeding two tamed `Nautilus` produces a baby `Nautilus` with `TAME (0x04)` AND parent `Owner`;
///   `ZombieNautilus` refuses baby age (`canBeABaby() = false`) and returns `null` from `getBreedOffspring`.
/// EXPECT: bucket converts to `water_bucket`, nautilus tames within 40 tries (1/3 roll), exact heal
///   `5->9->15`, tamed offspring inherits owner; ZombieNautilus ignores `Age:-24000`.
/// DETECTS: wrong 1/10 vs 1/3 tame loop, bucket loss instead of `water_bucket`, wrong heal multiplier,
///   baby nautilus lacking inherited owner, or ZombieNautilus wrongly spawning babies/being a baby.
async fn sc_nautilus_tame_heal_breed_and_zombie_no_baby(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 0.5]).await;
    setup_aqua_world(b, &a).await;
    fill_pen(
        b,
        &a,
        [1, 1],
        [6, 6],
        Some("minecraft:stone"),
        "minecraft:water",
        false,
    )
    .await;

    let (_, n1, _, _) = summon_wait_trim(b, &a, "nautilus", [3.5, 64.0, 3.0], "{NoAI:1b}").await;
    let n1_uuid = a.st().entities.get(&n1).unwrap().uuid;

    // 1) First attempt with `pufferfish_bucket` -> returns `water_bucket`.
    inventory(b, &a, OP, &[(0, "pufferfish_bucket", 1)]).await;
    let mb = a.mark();
    poke(b, &a, n1).await;
    steps(b, 3).await;
    let ev_b = a.events_since(mb);
    assert_sound_range(
        &ev_b,
        "entity.nautilus.eat",
        SRC_NEUTRAL,
        1.0,
        (0.8, 1.2),
        "nautilus eat bucket",
    );
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(
        slot(&a, 36).name(),
        "water_bucket",
        "pufferfish_bucket must return water_bucket"
    );

    // Finish taming with `pufferfish` if not already tamed on try 1 (1/3 chance per try).
    if (meta_byte(&a, n1, IDX_TAMED_FLAGS).unwrap_or(0) & 0x04) == 0 {
        inventory(b, &a, OP, &[(0, "pufferfish", 40)]).await;
        let mut tamed = false;
        for _ in 0..40 {
            let m = a.mark();
            poke(b, &a, n1).await;
            steps(b, 2).await;
            let ev = a.events_since(m);
            if has_event(&ev, n1, EVT_TAMING_SUCCEEDED) {
                tamed = true;
                break;
            }
            assert!(
                has_event(&ev, n1, EVT_TAMING_FAILED),
                "untamed nautilus feed must emit TAMING_FAILED (6) or SUCCEEDED (7)"
            );
        }
        assert!(tamed, "1/3 tame roll must succeed within 40 pufferfish");
    }
    assert_eq!(meta_byte(&a, n1, IDX_TAMED_FLAGS).unwrap_or(0) & 0x04, 0x04);

    // 2) Healing: /damage 10 -> 5.0 HP, cod (+4.0) -> 9.0, cooked_cod (+10 -> cap 15.0).
    cmd(
        b,
        &a,
        &format!("damage {} 10 minecraft:generic", uuid_str(n1_uuid)),
        "commands.damage.success",
    )
    .await;
    steps(b, 1).await;
    assert_eq!(meta_float(&a, n1, IDX_HEALTH), Some(5.0));

    inventory(b, &a, OP, &[(0, "cod", 2), (1, "cooked_cod", 1)]).await;
    let mh1 = a.mark();
    poke(b, &a, n1).await;
    await_event(b, &a, mh1, 5, "cod heals nautilus +4.0 -> 9.0", |ev| {
        matches!(paired_meta(ev, n1, IDX_HEALTH), Some(MetaValue::Float(h)) if (h - 9.0).abs() < 1e-4)
    })
    .await;
    cmd(
        b,
        &a,
        "item replace entity @s weapon.mainhand with minecraft:cooked_cod 1",
        "commands.item.entity.replace.success.single.known_item",
    )
    .await;
    let mh2 = a.mark();
    poke(b, &a, n1).await;
    await_event(b, &a, mh2, 5, "cooked_cod caps heal at 15.0", |ev| {
        matches!(paired_meta(ev, n1, IDX_HEALTH), Some(MetaValue::Float(h)) if (h - 15.0).abs() < 1e-4)
    })
    .await;

    // 3) Breeding two AI-ON tamed nautili -> baby inherits owner & TAME bit.
    kill_entity_quiet(b, &a, &uuid_str(n1_uuid), n1).await;
    let me_snbt = uuid_nbt(a.uuid());
    let (_, p1, _, _) = summon_wait_trim(
        b,
        &a,
        "nautilus",
        [3.0, 64.0, 3.0],
        &format!("{{Owner:{me_snbt}}}"),
    )
    .await;
    let (_, p2, _, _) = summon_wait_trim(
        b,
        &a,
        "nautilus",
        [3.8, 64.0, 3.0],
        &format!("{{Owner:{me_snbt}}}"),
    )
    .await;
    inventory(b, &a, OP, &[(0, "cod", 4)]).await;
    let nau_ty = vanilla::entity_type("nautilus");
    let m_br = a.mark();
    poke(b, &a, p1).await;
    poke(b, &a, p2).await;
    let ev_br = await_event(
        b,
        &a,
        m_br,
        100,
        "tamed nautili breed owner-inheriting baby",
        |ev| {
            added(ev, nau_ty)
                .iter()
                .any(|(_, id, _, _)| meta_bool(&a, *id, IDX_BABY) == Some(true))
        },
    )
    .await;
    let baby_id = added(&ev_br, nau_ty)[0].1;
    assert_eq!(
        meta_byte(&a, baby_id, IDX_TAMED_FLAGS).unwrap_or(0) & 0x04,
        0x04
    );
    assert_eq!(
        meta(&a, baby_id, IDX_OWNER),
        Some(MetaValue::OptUuid(Some(a.uuid())))
    );

    // 4) ZombieNautilus canBeABaby() = false (ignores Age:-24000) + warm/temperate variant idx 21.
    let (_, zn_warm, _, _) = summon_wait_trim(
        b,
        &a,
        "zombie_nautilus",
        [8.5, 64.0, 3.5],
        "{NoAI:1b,Age:-24000,variant:\"minecraft:warm\"}",
    )
    .await;
    let (_, zn_def, _, _) = summon_wait_trim(
        b,
        &a,
        "zombie_nautilus",
        [9.5, 64.0, 3.5],
        "{NoAI:1b,variant:\"minecraft:temperate\"}",
    )
    .await;
    assert_ne!(
        meta_bool(&a, zn_warm, IDX_BABY),
        Some(true),
        "ZombieNautilus cannot be baby"
    );
    assert!(
        matches!(
            meta(&a, zn_warm, IDX_ZOMBIE_NAUTILUS_VARIANT),
            Some(MetaValue::Holder(_))
        ),
        "non-default warm variant must serialize Holder on idx 21"
    );
    assert_eq!(
        meta(&a, zn_def, IDX_ZOMBIE_NAUTILUS_VARIANT),
        None,
        "default temperate omitted"
    );
    a.assert_healthy();
}

/// VANILLA (`AbstractNautilus.java:145-147,392-406,477-479,522-524`, `Entity.java:2511-2517`, `Mob.java:631-670`):
/// - Untamed & baby reject saddle/armor equip; tamed adult emits `item.nautilus_saddle_underwater_equip`
///   in water vs `item.nautilus_saddle_equip` on land (requires `steps(1)` so `!firstTick`).
/// - `diamond_nautilus_armor` sets `armor = 11.0`, `armor_toughness = 2.0`, emits `item.armor.equip_nautilus`.
/// - Shearing scans `EquipmentSlot.VALUES`: shears `BODY` (`item.armor.unequip_nautilus`) BEFORE `SADDLE`
///   (`item.saddle.unequip`), dropping each item.
/// - Sneak-interact opens `Cb::MountScreenOpen { columns: 0, entity_id, .. }` (`0x2a`).
/// EXPECT: all sounds, attributes, shearing precedence, and `MountScreenOpen` match exact vanilla values.
/// DETECTS: wrong firstTick/equip sound, wrong underwater saddle sound, or reversed shear order.
async fn sc_nautilus_armor_saddle_shearing_and_screen(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 0.5]).await;
    setup_aqua_world(b, &a).await;
    fill_pen(
        b,
        &a,
        [1, 1],
        [6, 5],
        Some("minecraft:stone"),
        "minecraft:water",
        false,
    )
    .await;

    let me = uuid_nbt(a.uuid());
    let (_, wild, _, _) = summon_wait_trim(b, &a, "nautilus", [2.5, 64.0, 2.5], "{NoAI:1b}").await;
    let (_, baby, _, _) = summon_wait_trim(
        b,
        &a,
        "nautilus",
        [3.5, 64.0, 2.5],
        &format!("{{NoAI:1b,Age:-24000,Owner:{me}}}"),
    )
    .await;
    let (_, adult_w, _, _) = summon_wait_trim(
        b,
        &a,
        "nautilus",
        [4.5, 64.0, 2.5],
        &format!("{{NoAI:1b,Owner:{me}}}"),
    )
    .await;
    let (_, adult_l, _, _) = summon_wait_trim(
        b,
        &a,
        "nautilus",
        [8.5, 64.0, 2.5],
        &format!("{{NoAI:1b,Owner:{me}}}"),
    )
    .await;
    // Step 1 tick so Entity.firstTick clears for onEquipItem sounds!
    steps(b, 1).await;

    // 1) Untamed & baby reject saddle & armor (saddle max stack = 1).
    inventory(b, &a, OP, &[(0, "saddle", 1)]).await;
    for target in [wild, baby] {
        let m = a.mark();
        poke(b, &a, target).await;
        steps(b, 2).await;
        assert!(
            !a.events_since(m)
                .iter()
                .any(|e| matches!(e.pkt, Cb::Equipment { id, .. } if id == target))
        );
    }
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).count, 1);

    // 2) Underwater saddle vs land saddle sounds + diamond armor attributes.
    let m_sw = a.mark();
    poke(b, &a, adult_w).await;
    let ev_sw = await_event(b, &a, m_sw, 5, "underwater nautilus saddle", |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::Equipment { id, .. } if id == adult_w))
    })
    .await;
    assert_sound_range(
        &ev_sw,
        "item.nautilus_saddle_underwater_equip",
        SRC_NEUTRAL,
        1.0,
        (1.0, 1.0),
        "uw saddle",
    );

    let armor_attr = attribute_id("armor");
    let tough_attr = attribute_id("armor_toughness");
    inventory(b, &a, OP, &[(0, "diamond_nautilus_armor", 1)]).await;
    let m_arm = a.mark();
    poke(b, &a, adult_w).await;
    let ev_arm = await_event(b, &a, m_arm, 5, "nautilus diamond armor attrs", |ev| {
        ev.iter().any(|e| match &e.pkt {
            Cb::UpdateAttributes { id, values } if *id == adult_w => {
                values.iter().any(|s| {
                    s.attribute == armor_attr
                        && s.modifiers
                            .iter()
                            .any(|(_, amt, op)| *op == 0 && (*amt - 11.0).abs() < 1e-4)
                }) && values.iter().any(|s| {
                    s.attribute == tough_attr
                        && s.modifiers
                            .iter()
                            .any(|(_, amt, op)| *op == 0 && (*amt - 2.0).abs() < 1e-4)
                })
            }
            _ => false,
        })
    })
    .await;
    assert_sound_range(
        &ev_arm,
        "item.armor.equip_nautilus",
        SRC_NEUTRAL,
        1.0,
        (1.0, 1.0),
        "armor equip",
    );

    // Land saddle sound on adult_l.
    cmd(
        b,
        &a,
        "tp @s 8.5 64.0 0.5",
        "commands.teleport.success.location.single",
    )
    .await;
    inventory(b, &a, OP, &[(0, "saddle", 1)]).await;
    let m_sl = a.mark();
    poke(b, &a, adult_l).await;
    let ev_sl = await_event(b, &a, m_sl, 5, "land nautilus saddle", |ev| {
        !sounds_named(ev, "item.nautilus_saddle_equip").is_empty()
    })
    .await;
    assert_sound_range(
        &ev_sl,
        "item.nautilus_saddle_equip",
        SRC_NEUTRAL,
        1.0,
        (1.0, 1.0),
        "land saddle",
    );

    // 3) Shearing precedence: BODY before SADDLE on adult_w, plus Cb::MountScreenOpen on sneak.
    cmd(
        b,
        &a,
        "tp @s 3.5 64.0 0.5",
        "commands.teleport.success.location.single",
    )
    .await;
    let item_ty = vanilla::entity_type("item");
    inventory(b, &a, OP, &[(0, "shears", 1)]).await;

    let m_sh1 = a.mark();
    poke(b, &a, adult_w).await;
    let ev_sh1 = await_event(b, &a, m_sh1, 5, "1st shear removes BODY armor", |ev| {
        added(ev, item_ty)
            .iter()
            .any(|(_, id, _, _)| matches!(item_data(ev, *id), Some((ref n, 1)) if n == "diamond_nautilus_armor"))
    })
    .await;
    assert_sound_range(
        &ev_sh1,
        "item.armor.unequip_nautilus",
        SRC_NEUTRAL,
        1.0,
        (1.0, 1.0),
        "shear armor",
    );

    let m_sh2 = a.mark();
    poke(b, &a, adult_w).await;
    let ev_sh2 = await_event(b, &a, m_sh2, 5, "2nd shear removes SADDLE", |ev| {
        added(ev, item_ty)
            .iter()
            .any(|(_, id, _, _)| matches!(item_data(ev, *id), Some((ref n, 1)) if n == "saddle"))
    })
    .await;
    assert_sound_range(
        &ev_sh2,
        "item.saddle.unequip",
        SRC_NEUTRAL,
        1.0,
        (1.0, 1.0),
        "shear saddle",
    );

    clear(b, &a, OP).await;
    let m_scr = a.mark();
    a.send(out::interact(adult_w, 0, [0.0, 0.4, 0.0], true));
    let ev_scr = await_event(b, &a, m_scr, 5, "MountScreenOpen on sneak-interact", |ev| {
        ev.iter().any(|e| {
            matches!(
                e.pkt,
                Cb::MountScreenOpen {
                    columns: 0,
                    entity_id,
                    ..
                } if entity_id == adult_w
            )
        })
    })
    .await;
    let _ = ev_scr;
    a.assert_healthy();
}

/// VANILLA (`AbstractNautilus.java:261-273,300-370`, `MobEffectUtil.java:48-54`, `LivingEntity.java:438-450`):
/// - Underwater riding does NOT dismount, grants `breath_of_the_nautilus` (dur=60, mod-40 refresh),
///   which pauses player underwater air drain WITHOUT refilling air to 300!
/// - `START_RIDING_JUMP` (`3`) sets `DASH` (idx 20) `true`, plays `entity.nautilus.dash[_land]`, clears
///   on tick+7, and plays `entity.nautilus.dash_ready[_land]` at `t_clear + 33` (40t cooldown).
/// EXPECT: player air stays paused (< 300, non-draining) underwater, effect refreshes on `gameTime % 40`,
///   and `DASH` / `dash_ready` match exact tick timing.
/// DETECTS: refilling air instead of pausing, underwater dismount, or wrong dash clear/ready timing.
async fn sc_nautilus_ride_breath_and_dash_lifecycle(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 0.5]).await;
    setup_aqua_world(b, &a).await;
    fill_pen(
        b,
        &a,
        [1, 1],
        [6, 6],
        Some("minecraft:stone"),
        "minecraft:water",
        true,
    )
    .await;

    let me = uuid_nbt(a.uuid());
    let (_, nau, _, _) = summon_wait_trim(
        b,
        &a,
        "nautilus",
        [3.5, 64.0, 3.5],
        &format!("{{NoAI:1b,Owner:{me},equipment:{{saddle:{{id:\"minecraft:saddle\",count:1}}}}}}"),
    )
    .await;
    let breath_id = mob_effect_id("breath_of_the_nautilus");

    // Put player underwater until air drains below 300.
    // (`TickRateManager.java:73` does not freeze `Player`, so step until `air < 300` without burning extra quiet windows.)
    cmd(
        b,
        &a,
        "tp @s 3.5 64.0 2.5",
        "commands.teleport.success.location.single",
    )
    .await;
    let m_air = a.mark();
    await_event(b, &a, m_air, 5, "player underwater air drops < 300", |_| {
        self_meta_int(&a, IDX_AIR).is_some_and(|air| air < 300)
    })
    .await;
    let pre_air = self_meta_int(&a, IDX_AIR).expect("player drained air < 300");
    assert!(
        (10..=299).contains(&pre_air),
        "expected pre-mount underwater air in 10..=299, got {pre_air}"
    );

    // Mount nautilus -> NO dismount, breath_of_the_nautilus dur=60 granted, player air stays paused!
    let m_mnt = a.mark();
    poke(b, &a, nau).await;
    let ev_mnt = await_event(
        b,
        &a,
        m_mnt,
        10,
        "mount underwater + breath_of_the_nautilus",
        |ev| {
            set_passengers_events(ev)
                .iter()
                .any(|(_, v, ps)| *v == nau && *ps == vec![a.entity()])
                && mob_effects_for(ev, a.entity())
                    .iter()
                    .any(|(_, eff, _, dur, _)| *eff == breath_id && *dur == 60)
        },
    )
    .await;
    let _ = ev_mnt;
    let mount_air = self_meta_int(&a, IDX_AIR).unwrap_or(pre_air);

    let m_pause = a.mark();
    steps(b, 15).await;
    let ev_pause = a.events_since(m_pause);
    assert!(
        !set_passengers_events(&ev_pause)
            .iter()
            .any(|(_, v, ps)| *v == nau && ps.is_empty()),
        "nautilus must NOT dismount underwater"
    );
    let cur_air = self_meta_int(&a, IDX_AIR).unwrap_or(mount_air);
    assert!(
        (cur_air - mount_air).abs() <= 2 && cur_air > 0 && cur_air < 299,
        "breath_of_the_nautilus must pause air without refilling (pre={pre_air}, mount={mount_air}, cur={cur_air})"
    );

    // Wait across a mod-40 refresh boundary (<= 45 ticks).
    let m_rf = a.mark();
    await_event(
        b,
        &a,
        m_rf,
        45,
        "breath_of_the_nautilus refreshes mod 40",
        |ev| {
            mob_effects_for(ev, a.entity())
                .iter()
                .any(|(_, eff, _, dur, _)| *eff == breath_id && *dur == 60)
        },
    )
    .await;

    // Dash lifecycle: START_RIDING_JUMP (3).
    // Note `TickRateManager.java:73` does not freeze entities with `countPlayerPassengers() > 0`,
    // so on Stock 26.3 `AbstractNautilus.tick()` runs at 20 Hz wall-clock during `Stock::quiet()` while
    // frozen `game_time` advances only per `tick step 1`.
    let m_dash = a.mark();
    a.send(out::player_command(a.entity(), CMD_START_RIDING_JUMP, 100));
    let mut t_clear: Option<u64> = None;
    let mut t_clear_at: Option<std::time::Instant> = None;
    let mut t_ready: Option<u64> = None;
    let mut t_ready_at: Option<std::time::Instant> = None;
    let mut saw_true = false;
    for _ in 0..45 {
        let m = a.mark();
        steps(b, 1).await;
        let ev = a.events_since(m);
        for e in &ev {
            if let Cb::EntityData { id, values } = &e.pkt
                && *id == nau
            {
                for (k, v) in values {
                    if *k == IDX_NAUTILUS_DASH {
                        match v {
                            MetaValue::Bool(true) => saw_true = true,
                            MetaValue::Bool(false) if saw_true && t_clear.is_none() => {
                                t_clear = Some(e.tick);
                                t_clear_at = Some(std::time::Instant::now());
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        if t_ready.is_none() && !sounds_named(&ev, "entity.nautilus.dash_ready").is_empty() {
            t_ready = Some(sounds_named(&ev, "entity.nautilus.dash_ready")[0].0);
            t_ready_at = Some(std::time::Instant::now());
            break;
        }
    }
    assert!(saw_true, "DASH idx 20 must flip true on START_RIDING_JUMP");
    assert_sound_range(
        &a.events_since(m_dash),
        "entity.nautilus.dash",
        SRC_NEUTRAL,
        1.0,
        (0.8, 1.2),
        "nautilus dash",
    );
    let (tc, tr) = (
        t_clear.expect("DASH clear"),
        t_ready.expect("dash_ready sound"),
    );
    if !b.is_stock() {
        assert_eq!(
            tr - tc,
            33,
            "dash_ready fires exactly 33 ticks after DASH clears (cooldown 40)"
        );
    } else {
        assert!(
            tr > tc,
            "dash_ready game_time {tr} must follow DASH clear {tc}"
        );
        let dt_ms = t_ready_at
            .unwrap()
            .duration_since(t_clear_at.unwrap())
            .as_millis();
        assert!(
            (1100..=3000).contains(&dt_ms),
            "Stock 20Hz wall-clock delta between DASH clear and dash_ready should match ~33t (1650ms), got {dt_ms}ms (game_time tc={tc}, tr={tr})"
        );
    }
    a.assert_healthy();
}

/// VANILLA (`Nautilus.java:114-146`, `ZombieNautilus.java:58-60,170-183`, `AbstractNautilus.java:464-466`, `ChargeAttack.java`):
/// - `Nautilus` dry-land (`!NoAI`) air drains & deals `dry_out` 2.0F (`NoAI` skips it!);
///   `ZombieNautilus` never dries out, burns in noon daylight (`time_set 6000`), and `BODY` armor prevents burn.
/// - Poison immunity (`canBeAffected` returns false for `poison`), positive control `pig` gets Poison.
/// - Wild adult `nautilus` hit by survival player in water acquires `ANGRY_AT=400` and triggers `ChargeAttack`
///   (`entity.nautilus.dash` `1.0F / 1.0F` + `mob_attack` damage).
/// EXPECT: exact `dry_out` vs `ZombieNautilus` immunity, sunburn vs `BODY` protection, Poison rejection, and `ChargeAttack`.
/// DETECTS: wrong dry-out damage type, ZombieNautilus missing `BODY` sun protection, or Poison leak.
async fn sc_nautilus_dryout_zombie_sunburn_poison_and_charge(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 0.5]).await;
    setup_aqua_world(b, &a).await;
    set_difficulty(b, &a, "normal", 2).await;

    // Shaded opaque stone roof for dry-out test (glass allows skylight -> Mob.isSunBurnTick ignites ZombieNautilus).
    fill_pen(
        b,
        &a,
        [1, 1],
        [6, 5],
        Some("minecraft:stone"),
        "minecraft:air",
        true,
    )
    .await;
    cmd(
        b,
        &a,
        "fill 1 67 1 6 67 5 minecraft:stone",
        "commands.fill.success",
    )
    .await;
    let (_, n_ai, _, _) = summon_wait_trim(b, &a, "nautilus", [2.5, 64.0, 3.0], "{Air:5}").await;
    let (_, n_noai, _, _) =
        summon_wait_trim(b, &a, "nautilus", [3.5, 64.0, 3.0], "{NoAI:1b,Air:5}").await;
    let (_, zn_dry, _, _) =
        summon_wait_trim(b, &a, "zombie_nautilus", [4.5, 64.0, 3.0], "{Air:5}").await;

    let dry_ty = damage_type_id(&a, "minecraft:dry_out");
    let m_dry = a.mark();
    steps(b, 27).await;
    let ev_dry = a.events_since(m_dry);
    assert!(
        damage_events_for(&ev_dry, n_ai)
            .iter()
            .any(|(_, st, _, _)| *st == dry_ty),
        "AI nautilus on dry stone must take dry_out damage:\n{}",
        fmt_events(&ev_dry)
    );
    assert!(
        damage_events_for(&ev_dry, n_noai).is_empty(),
        "NoAI nautilus skips baseTick dry-out"
    );
    assert!(
        damage_events_for(&ev_dry, zn_dry).is_empty(),
        "ZombieNautilus never dries out"
    );
    kill_one(b, &a, "@e[type=minecraft:nautilus,sort=nearest,limit=1]").await;
    kill_one(b, &a, "@e[type=minecraft:nautilus,limit=1]").await;
    kill_one(b, &a, "@e[type=minecraft:zombie_nautilus,limit=1]").await;

    // Part 2: Daylight burn on open sky (noon) vs BODY armor sun protection + Poison immunity.
    b.time_set(6000).await;
    cmd(b, &a, "weather clear", "commands.weather.set.clear").await;
    let (_, zn_bare, _, _) =
        summon_wait_trim(b, &a, "zombie_nautilus", [9.5, 64.0, 2.5], "{NoAI:1b}").await;
    let (_, zn_arm, _, _) = summon_wait_trim(
        b,
        &a,
        "zombie_nautilus",
        [11.5, 64.0, 2.5],
        "{NoAI:1b,equipment:{body:{id:\"minecraft:copper_nautilus_armor\",count:1}}}",
    )
    .await;
    let (_, pig_ctl, _, _) = summon_wait_trim(b, &a, "pig", [13.5, 64.0, 2.5], "{NoAI:1b}").await;

    let m_sun = a.mark();
    await_event(
        b,
        &a,
        m_sun,
        250,
        "bare ZombieNautilus ignites in noon sun",
        |ev| {
            any_meta(
                ev,
                zn_bare,
                IDX_SHARED_FLAGS,
                |v| matches!(v, MetaValue::Byte(fl) if (fl & 0x01) != 0),
            )
        },
    )
    .await;
    assert_eq!(
        meta_byte(&a, zn_bare, IDX_SHARED_FLAGS).unwrap_or(0) & 0x01,
        0x01,
        "bare ZombieNautilus must burn in noon sun"
    );
    assert_eq!(
        meta_byte(&a, zn_arm, IDX_SHARED_FLAGS).unwrap_or(0) & 0x01,
        0x00,
        "BODY armor must protect ZombieNautilus from sun"
    );

    // Poison immunity (`effect give` cannot hurt ZombieNautilus, hurts pig_ctl).
    let zn_uuid = a.st().entities.get(&zn_arm).unwrap().uuid;
    let pig_uuid = a.st().entities.get(&pig_ctl).unwrap().uuid;
    let m_pois = a.mark();
    let _ = effect_to(b, &a, &uuid_str(pig_uuid), "poison", 5, 0).await;
    // Direct `/effect give` on poison-immune entity returns failure or applies nothing: check 0 particle updates on zn_arm.
    a.send(
        crate::vanilla_likeness::harness::packets::out::chat_command(&format!(
            "effect give {} minecraft:poison 5 0",
            uuid_str(zn_uuid)
        )),
    );
    steps(b, 10).await;
    assert_eq!(meta_float(&a, zn_arm, IDX_HEALTH).unwrap_or(15.0), 15.0);
    assert!(
        damage_events_for(&a.events_since(m_pois), zn_arm).is_empty(),
        "poison-immune ZombieNautilus must take 0 poison damage"
    );
    assert!(
        meta_float(&a, pig_ctl, IDX_HEALTH).unwrap_or(10.0) < 10.0,
        "positive control pig must take poison damage"
    );

    // Part 3: ChargeAttack combat in water pool after angering wild adult nautilus.
    fill_pen(
        b,
        &a,
        [18, 1],
        [24, 7],
        Some("minecraft:stone"),
        "minecraft:water",
        false,
    )
    .await;
    let (_, wild_n, _, _) = summon_wait_trim(b, &a, "nautilus", [21.5, 64.0, 4.5], "{}").await;
    cmd(
        b,
        &a,
        "tp @s 21.5 64.0 3.0",
        "commands.teleport.success.location.single",
    )
    .await;
    let m_chg = a.mark();
    a.send(out::attack(wild_n));
    let ev_chg = await_event(
        b,
        &a,
        m_chg,
        60,
        "angered nautilus executes ChargeAttack",
        |ev| {
            !damage_events_for(ev, a.entity()).is_empty()
                && !sounds_named(ev, "entity.nautilus.dash").is_empty()
        },
    )
    .await;
    assert_sound_range(
        &ev_chg,
        "entity.nautilus.dash",
        SRC_NEUTRAL,
        1.0,
        (0.99, 1.01),
        "ChargeAttack dash exact 1.0/1.0",
    );
    a.assert_healthy();
}

dual! {
    nautilus_tame_heal_breed / nautilus_tame_heal_breed_stock => sc_nautilus_tame_heal_breed_and_zombie_no_baby();
    nautilus_armor_saddle_shear_screen / nautilus_armor_saddle_shear_screen_stock => sc_nautilus_armor_saddle_shearing_and_screen();
    nautilus_ride_breath_dash / nautilus_ride_breath_dash_stock => sc_nautilus_ride_breath_and_dash_lifecycle();
    nautilus_dry_sun_poison_charge / nautilus_dry_sun_poison_charge_stock => sc_nautilus_dryout_zombie_sunburn_poison_and_charge();
}
