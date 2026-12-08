//! Live mob damage sources the audit left uncovered (`mob_projectile` from
//! a shulker bullet, `spit`, `sting`, `mob_attack_no_aggro`,
//! `sonic_boom`, `dry_out`, `sulfur_cube_hot`). Awaiting independent
//! validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`, data under
//! `unz/data/minecraft/`):
//! - `world/entity/player/Player.java` `hurtServer`: difficulty scaling for
//!   `scalesWithDifficulty()` sources (EASY `min(d/2+1, d)`, NORMAL `d`,
//!   HARD `d*3/2`); `world/damagesource/DamageSource.java`
//!   `scalesWithDifficulty`: `when_caused_by_living_non_player` scales only
//!   with a causing LivingEntity that is not a player; `always` always.
//! - `server/commands/SummonCommand.java`: `/summon <type> <pos> <nbt>`
//!   skips `finalizeSpawn` (no random equipment, no initial brain
//!   memories), which several setups below rely on.
//! - The harness victim (`edge_mobs_support::arena`) is a survival player
//!   at (0.5, 64, 0.5) facing +x, unarmoured unless listed, natural
//!   regeneration off, time 18000, no natural monsters.
use super::edge_audit_support::summon_cmd;
use super::edge_defense_support::give_effect;
use super::edge_mobs_support::{Diff, VICTIM, arena, dual, scaled};
use super::edge_residual_support::*;
use super::pvp_support::{effect_updates, op_command};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// Waits (bounded) for the first DamageEvent on `victim` seen by `obs`
/// since `mark`.
async fn first_hit(
    b: &Backend,
    obs: &Client,
    victim: i32,
    mark: usize,
    max: u64,
    chunk: u64,
    what: &str,
) {
    wait_bulk(b, obs, max, chunk, what, move |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == victim))
    })
    .await;
    b.tick_bulk(2).await;
}

// ------------------------------------------------------- shulker bullet

/// VANILLA: `world/entity/projectile/ShulkerBullet.java`: with a `Target`
///   and no move direction (`Steps` 0, no `Dir`) the bullet only homes:
///   each tick `targetDelta *= 1.025` and the motion moves 20 % toward it.
///   `onHitEntity`: `mobProjectile(this, livingOwner)` (owner null unless
///   a living `Owner`), `hurtOrSimulate(source, 4.0F)`, and on success
///   `addEffect(LEVITATION, 200)` (amplifier 0).
///   `data/damage_type/mob_projectile.json`: scaling
///   `when_caused_by_living_non_player`. Setup: HARD; the bullet is
///   summoned at (2.5, 64.9, 0.5) with `Target` = victim and TXD -0.15
///   (straight at the victim); `owned`: `Owner` = a NoAI shulker at
///   (6.5, 64, 0.5).
/// EXPECT: one DamageEvent `mob_projectile`, direct = the bullet, cause =
///   the shulker (owned) or none; health 20 - 6 (owned, HARD 4·3/2) or
///   20 - 4 (unowned: no living cause, never scaled); the victim gets
///   UpdateMobEffect levitation amplifier 0 duration 200.
/// DETECTS: missing shulker bullets, scaling an owner-less bullet, missing
///   levitation, wrong duration.
async fn bullet(b: &Backend, owned: bool) {
    let v = arena(b, Diff::Hard, &[]).await;
    let mut nbt = format!("{{Target:{},TXD:-0.15d,TYD:0.0d,TZD:0.0d", uuid_nbt(&v));
    let shulker = if owned {
        nbt.push_str(",Owner:[I;1,2,3,4]");
        Some(
            summon_cmd(
                b,
                &v,
                &v,
                "shulker",
                [6.5, 64.0, 0.5],
                Some("{NoAI:1b,PersistenceRequired:1b,UUID:[I;1,2,3,4]}"),
            )
            .await,
        )
    } else {
        None
    };
    nbt.push('}');
    let m = v.mark();
    let id = summon_cmd(b, &v, &v, "shulker_bullet", [2.5, 64.9, 0.5], Some(&nbt)).await;
    first_hit(b, &v, v.entity(), m, 60, 2, "shulker bullet hit").await;
    let ev = v.events_since(m);
    assert_eq!(
        typed(&v, &ev, v.entity()),
        vec![(
            "minecraft:mob_projectile".to_string(),
            shulker.unwrap_or(-1),
            id
        )],
        "bullet hit:\n{}",
        quiet(&ev)
    );
    let want = 20.0f32 - if owned { scaled(4.0, Diff::Hard) } else { 4.0 };
    assert_eq!(
        health_after_first_hit(&ev, v.entity()),
        Some(want),
        "bullet damage (owned {owned})"
    );
    assert_eq!(
        effect_updates(&ev, v.entity()),
        vec![(vanilla::mob_effect("levitation"), 0, 200)],
        "levitation from the bullet"
    );
    v.assert_healthy();
}
async fn bullet_owned(b: &Backend) {
    bullet(b, true).await;
}
async fn bullet_unowned(b: &Backend) {
    bullet(b, false).await;
}

// ------------------------------------------------------------ llama spit

/// VANILLA: `world/entity/projectile/LlamaSpit.java` `onHitEntity`: only
///   when the owner is a LivingEntity, `hurtServer(spit(this, owner),
///   1.0F)`; an owner-less spit hurts nobody. `tick`: hit test along the
///   motion, then drag 0.99 and gravity 0.06. `data/damage_type/spit.json`
///   scaling `when_caused_by_living_non_player`. Setup: HARD; spit
///   summoned at (2.5, 65.0, 0.5) with Motion (-0.5, 0, 0) (reaches the
///   victim's box within 4 ticks at y > 64.5); `owned`: `Owner` = a NoAI
///   llama at (6.5, 64, 0.5).
/// EXPECT: owned: one DamageEvent `spit` (cause the llama, direct the
///   spit) and health 20 - 1.5 (HARD 1·3/2); unowned: no DamageEvent and
///   health 20 after 20 ticks.
/// DETECTS: a missing spit source, an owner-less spit that still hurts,
///   unscaled spit.
async fn spit(b: &Backend, owned: bool) {
    let v = arena(b, Diff::Hard, &[]).await;
    let mut nbt = "{Motion:[-0.5d,0.0d,0.0d]".to_string();
    let llama = if owned {
        nbt.push_str(",Owner:[I;5,6,7,8]");
        Some(
            summon_cmd(
                b,
                &v,
                &v,
                "llama",
                [6.5, 64.0, 0.5],
                Some("{NoAI:1b,PersistenceRequired:1b,UUID:[I;5,6,7,8]}"),
            )
            .await,
        )
    } else {
        None
    };
    nbt.push('}');
    let m = v.mark();
    let id = summon_cmd(b, &v, &v, "llama_spit", [2.5, 65.0, 0.5], Some(&nbt)).await;
    if let Some(llama) = llama {
        first_hit(b, &v, v.entity(), m, 20, 2, "llama spit hit").await;
        let ev = v.events_since(m);
        assert_eq!(
            typed(&v, &ev, v.entity())
                .into_iter()
                .take(1)
                .collect::<Vec<_>>(),
            vec![("minecraft:spit".to_string(), llama, id)],
            "spit hit:\n{}",
            quiet(&ev)
        );
        assert_eq!(
            health_after_first_hit(&ev, v.entity()),
            Some(20.0 - scaled(1.0, Diff::Hard)),
            "spit damage"
        );
    } else {
        b.tick_bulk(20).await;
        let ev = v.events_since(m);
        assert_eq!(
            typed(&v, &ev, v.entity()),
            vec![],
            "an owner-less spit hurts nobody:\n{}",
            quiet(&ev)
        );
        assert_health(&v, 20.0, "owner-less spit");
    }
    v.assert_healthy();
}
async fn spit_owned(b: &Backend) {
    spit(b, true).await;
}
async fn spit_unowned(b: &Backend) {
    spit(b, false).await;
}

// ------------------------------------------------------------------- bee

/// `Bee.DATA_FLAGS_ID`: Entity 0-7, LivingEntity 8-14, Mob 15, AgeableMob
/// 16-17 (baby, age locked), Animal none, so Bee flags are index 18;
/// `FLAG_HAS_STUNG` = 4.
const BEE_FLAGS: u8 = 18;
/// `LivingEntity.DATA_STINGER_COUNT_ID` (index 13).
const STINGERS: u8 = 13;

/// VANILLA: `world/entity/animal/bee/Bee.java` `doHurtTarget`:
///   `sting(this)` for `(float) (int) ATTACK_DAMAGE` (2.0) → on success
///   `setStingerCount(+1)`, poison 0 s (EASY) / 10 s (NORMAL) / 18 s (HARD)
///   ×20 ticks amplifier 0, `setHasStung(true)` (flag 4). `customServerAiStep`:
///   after stinging, `timeSinceSting` counts up and when `% 5 == 0`,
///   `nextInt(clamp(1200 - t, 1, 1200)) == 0` kills it with
///   `generic` = its health; at t = 1200 the bound is `nextInt(1)`, so it
///   always dies within 1200 ticks (`LivingEntity.die` broadcasts entity
///   event 3). `world/entity/NeutralMob.java` `readPersistentAngerSaveData`:
///   `AngerTime` + `angry_at` make it angry at the victim and target it.
///   `data/damage_type/sting.json`: `when_caused_by_living_non_player`.
/// EXPECT: one `sting` DamageEvent (cause = direct = the bee), health
///   20 - scaled(2), poison (amplifier 0, 200 / 360 ticks; none on EASY),
///   the victim's own stinger count 1, the bee's flags show has-stung;
///   `dies`: the bee's death event (3) within 1205 ticks of the sting.
/// DETECTS: missing bee stings, wrong poison per difficulty, a bee that
///   keeps its stinger or never dies.
async fn bee(b: &Backend, diff: Diff, dies: bool) {
    let v = arena(b, diff, &[]).await;
    let nbt = format!(
        "{{AngerTime:1200,angry_at:{},PersistenceRequired:1b}}",
        uuid_nbt(&v)
    );
    let bee = summon_cmd(b, &v, &v, "bee", [3.5, 65.0, 0.5], Some(&nbt)).await;
    let m = v.mark();
    first_hit(b, &v, v.entity(), m, 400, 5, "bee sting").await;
    let ev = v.events_since(m);
    // Later DamageEvents are the poison's own `magic` ticks.
    let stings: Vec<_> = typed(&v, &ev, v.entity())
        .into_iter()
        .filter(|h| h.0 != "minecraft:magic")
        .collect();
    assert_eq!(
        stings,
        vec![("minecraft:sting".to_string(), bee, bee)],
        "one sting:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        health_after_first_hit(&ev, v.entity()),
        Some(20.0 - scaled(2.0, diff)),
        "sting damage on {diff:?}"
    );
    let poison: Vec<(i32, i32, i32)> = match diff {
        Diff::Normal => vec![(vanilla::mob_effect("poison"), 0, 200)],
        Diff::Hard => vec![(vanilla::mob_effect("poison"), 0, 360)],
        _ => vec![],
    };
    assert_eq!(
        effect_updates(&ev, v.entity()),
        poison,
        "sting poison on {diff:?}"
    );
    assert_eq!(
        v.st().self_meta.get(&STINGERS).cloned(),
        Some(MetaValue::Int(1)),
        "victim's stinger count"
    );
    let flags = match super::edge_audit_support::meta_of(&v, bee, BEE_FLAGS) {
        Some(MetaValue::Byte(f)) => f,
        other => panic!("bee flags not synced: {other:?}"),
    };
    assert_eq!(
        flags & 4,
        4,
        "bee lost its stinger (HAS_STUNG flag), flags {flags:#x}"
    );
    if dies {
        let dm = v.mark();
        b.tick_bulk(1205).await;
        let dev = v.events_since(dm);
        assert!(
            entity_events(&dev, bee).contains(&3),
            "the stung bee dies within 1200 ticks: {:?}",
            entity_events(&dev, bee)
        );
    }
    v.assert_healthy();
}
async fn bee_easy(b: &Backend) {
    bee(b, Diff::Easy, false).await;
}
async fn bee_normal(b: &Backend) {
    bee(b, Diff::Normal, false).await;
}
async fn bee_hard(b: &Backend) {
    bee(b, Diff::Hard, true).await;
}

// ------------------------------------------------------------- goat ram

/// VANILLA: `world/entity/ai/behavior/RamTarget.java` `tick`: on contact,
///   `hurtServer(noAggroMobAttack(goat), ATTACK_DAMAGE)` (2.0,
///   `Goat.createAttributes`); `data/damage_type/mob_attack_no_aggro.json`
///   scaling `when_caused_by_living_non_player`. `GoatAi`: a summoned goat
///   has no `RAM_COOLDOWN_TICKS` (`initMemories` runs only in
///   `finalizeSpawn`), so `PrepareRamNearestTarget` picks the nearest
///   visible living entity at once; a failed preparation sets a 600-tick
///   cooldown, so 1200 ticks bound two attempts. (The audit's "panda" for
///   this type is a misattribution: `noAggroMobAttack` has one caller,
///   `RamTarget`.) Setup: NORMAL, goat at (6.5, 64, 0.5).
/// EXPECT: the first DamageEvent on the victim is `mob_attack_no_aggro`
///   (cause = direct = the goat), health 18.
/// DETECTS: missing goat rams, rams typed `mob_attack`.
async fn goat(b: &Backend) {
    let v = arena(b, Diff::Normal, &[]).await;
    let goat = summon_cmd(
        b,
        &v,
        &v,
        "goat",
        [6.5, 64.0, 0.5],
        Some("{PersistenceRequired:1b}"),
    )
    .await;
    let m = v.mark();
    first_hit(b, &v, v.entity(), m, 1200, 20, "goat ram").await;
    let ev = v.events_since(m);
    assert_eq!(
        typed(&v, &ev, v.entity())
            .into_iter()
            .take(1)
            .collect::<Vec<_>>(),
        vec![("minecraft:mob_attack_no_aggro".to_string(), goat, goat)],
        "ram:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        health_after_first_hit(&ev, v.entity()),
        Some(20.0 - scaled(2.0, Diff::Normal)),
        "ram damage"
    );
    v.assert_healthy();
}

// ----------------------------------------------------------- sonic boom

/// VANILLA: `world/entity/ai/behavior/warden/SonicBoom.java`: in the FIGHT
///   activity, starts when the cooldown is absent and the target is within
///   15 (horizontal) / 20 (vertical); 34 ticks later `hurtServer(
///   sonicBoom(warden), 10.0F)` and on success `push(n.x·2.5·(1-kbr),
///   n.y·0.5·(1-kbr), n.z·2.5·(1-kbr))` with `n` the unit vector from the
///   warden's chest (attachment (0, 1.6, 0)) to the target's eye; no line
///   of sight. `world/entity/monster/warden/Warden.java` `hurtServer`: a
///   direct hit raises anger by 100 and `setAttackTarget` (sonic boom
///   cooldown 200); `finalizeSpawn` (skipped by /summon) sets
///   `dig_cooldown`, so the summon NBT sets that memory to stop an
///   immediate DIG. `data/damage_type/sonic_boom.json`: scaling `always`;
///   tags `bypasses_armor`, `bypasses_enchantments`, `bypasses_shield`
///   (via `bypasses_armor`). `LivingEntity.dealDefaultKnockback`: 0.4
///   away from the warden (`knockback`, on ground). Setup: NORMAL; the
///   victim wears full diamond armour with Protection IV on the
///   chestplate; the warden is walled into a 1x1 obsidian cell at
///   (8.5, 64, 0.5) (no path, no melee), angered by `/damage <warden> 1
///   minecraft:player_attack by Victim`.
/// EXPECT: no DamageEvent for 200 ticks (cooldown); then one `sonic_boom`
///   DamageEvent (cause = direct = the warden), health 20 - 10 (armour
///   and Protection ignored), and the victim's first SetEntityMotion pushed
///   away from the warden: x in [-2.91, -2.85] · 0.6F·0.91F (0.4 + 2.5·n.x
///   with n.x > 0.9999 for a 0.02 eye/chest offset over 8 blocks, then one
///   ground travel step before `ServerEntity.sendChanges`; stock observed
///   -1.58335), |z| < 0.01.
/// LIMITS: the warden may shift inside its cell, hence the motion bound.
/// DETECTS: missing sonic boom, armour/enchantment reduction, missing push.
async fn sonic_boom(b: &Backend) {
    let armor = [
        (HEAD, "diamond_helmet", 1),
        (
            CHEST,
            "diamond_chestplate[enchantments={\"minecraft:protection\":4}]",
            1,
        ),
        (LEGS, "diamond_leggings", 1),
        (FEET, "diamond_boots", 1),
    ];
    let v = arena(b, Diff::Normal, &armor).await;
    fill(b, [7, 64, -1], [9, 67, 1], "obsidian").await;
    fill(b, [8, 64, 0], [8, 66, 0], "air").await;
    let w = summon_cmd(b, &v, &v, "warden", [8.5, 64.0, 0.5], Some("{PersistenceRequired:1b,Brain:{memories:{\"minecraft:dig_cooldown\":{value:{},ttl:2400L}}}}")).await;
    op_command(
        b,
        &v,
        &format!("damage @e[type=minecraft:warden,limit=1] 1 minecraft:player_attack by {VICTIM}"),
        "Applied ",
        "commands.damage.success[",
    )
    .await;
    let m = v.mark();
    b.tick_bulk(190).await;
    assert_eq!(
        typed(&v, &v.events_since(m), v.entity()),
        vec![],
        "no sonic boom inside the 200-tick cooldown"
    );
    first_hit(b, &v, v.entity(), m, 120, 2, "sonic boom").await;
    op_command(
        b,
        &v,
        "kill @e[type=minecraft:warden]",
        "Killed ",
        "commands.kill.success",
    )
    .await;
    let ev = v.events_since(m);
    assert_eq!(
        typed(&v, &ev, v.entity())
            .into_iter()
            .take(1)
            .collect::<Vec<_>>(),
        vec![("minecraft:sonic_boom".to_string(), w, w)],
        "boom:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        health_after_first_hit(&ev, v.entity()),
        Some(20.0 - scaled(10.0, Diff::Normal)),
        "sonic boom ignores armour and Protection"
    );
    let i = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == v.entity()))
        .unwrap();
    let push = motions(&ev[i.saturating_sub(4)..], v.entity())
        .first()
        .copied()
        .unwrap_or_else(|| panic!("no SetEntityMotion after the boom:\n{}", quiet(&ev)));
    // The motion is sent by the next `ServerEntity.sendChanges`, after the
    // victim's own ground travel step (`travelInAir`: horizontal ×
    // 0.6F·0.91F; see combat-edge_proj2 traps), so the bound is scaled.
    let friction = (0.6f32 * 0.91f32) as f64;
    assert!(
        (-2.91 * friction..=-2.85 * friction).contains(&push[0]) && push[2].abs() < 0.01,
        "sonic boom push away from the warden after one ground travel step: {push:?}"
    );
    // The warden's vibration listener sends `minecraft:vibration` particles,
    // which the shared decoder cannot read (harness gap also noted by
    // combat-edge_audit); every other decode error still fails.
    let st = v.st();
    let other: Vec<&String> = st
        .decode_errors
        .iter()
        .filter(|e| !e.contains("no codec for particle options vibration"))
        .collect();
    assert!(
        other.is_empty() && st.closed.is_none(),
        "victim decode errors {other:#?}, closed {:?}",
        st.closed
    );
}

// ----------------------------------------------------------------- dry out

/// VANILLA: `world/entity/animal/axolotl/Axolotl.java` `baseTick` →
///   `handleAirSupply(preTickAir)` (AI on): out of water the air becomes
///   `pre - 1`; at `<= -20` it is reset to 0 and `hurtServer(dryOut(),
///   2.0F)`. Summoned with `Air:-15` on dry ground at (3.5, 64, 0.5).
///   `data/damage_type/dry_out.json`: no entity, never scaled. Health 14
///   (`Axolotl.createAttributes`). The damage cooldown (20 ticks, full
///   damage once `<= 10`) has expired when the air next reaches -20,
///   exactly 20 ticks later.
/// EXPECT: two `dry_out` DamageEvents (no cause, no direct) exactly 20
///   ticks apart; the axolotl's synced health is 10 after them.
/// DETECTS: no drying out, wrong interval or amount.
async fn axolotl(b: &Backend) {
    let v = arena(b, Diff::Normal, &[]).await;
    let m = v.mark();
    let ax = summon_cmd(
        b,
        &v,
        &v,
        "axolotl",
        [3.5, 64.0, 0.5],
        Some("{Air:-15,PersistenceRequired:1b}"),
    )
    .await;
    b.tick(30).await;
    let ev = v.events_since(m);
    let hits = typed(&v, &ev, ax);
    assert_eq!(
        hits,
        vec![("minecraft:dry_out".to_string(), -1, -1); 2],
        "two dry-out hits:\n{}",
        quiet(&ev)
    );
    let t = hit_ticks(&ev, ax);
    assert_eq!(t[1] - t[0], 20, "air 0 → -20 takes 20 ticks");
    assert_eq!(tracked_health(&v, ax), Some(10.0), "14 - 2 - 2");
    v.assert_healthy();
}

/// VANILLA: `world/entity/animal/dolphin/Dolphin.java` `tick` (AI on):
///   out of water `moistness - 1` per tick and, at `<= 0`,
///   `hurt(dryOut(), 1.0F)` every tick; `LivingEntity.hurtServer` rejects
///   1.0 while `damageCooldownTime > 10` (it is 20 after a hit and drops 1
///   per tick in `baseTick`), so full hits land every 10 ticks. Summoned
///   with `Moistness:3`. Health 10.
/// EXPECT: `dry_out` DamageEvents (no cause) exactly 10 ticks apart; health
///   decreases by 1.0 per event.
/// DETECTS: no drying out, the cooldown window not applied.
async fn dolphin(b: &Backend) {
    let v = arena(b, Diff::Normal, &[]).await;
    let m = v.mark();
    let dol = summon_cmd(
        b,
        &v,
        &v,
        "dolphin",
        [3.5, 64.0, 0.5],
        Some("{Moistness:3,PersistenceRequired:1b}"),
    )
    .await;
    b.tick(26).await;
    let ev = v.events_since(m);
    let hits = typed(&v, &ev, dol);
    assert!(
        hits.len() >= 2
            && hits
                .iter()
                .all(|h| *h == ("minecraft:dry_out".to_string(), -1, -1)),
        "dry-out hits:\n{}",
        quiet(&ev)
    );
    let t = hit_ticks(&ev, dol);
    assert!(
        t.windows(2).all(|w| w[1] - w[0] == 10),
        "one full hit per 10 ticks: {t:?}"
    );
    assert_eq!(
        tracked_health(&v, dol),
        Some(10.0 - hits.len() as f32),
        "1.0 per hit"
    );
    v.assert_healthy();
}

// --------------------------------------------------------- sulfur cube

/// VANILLA: `world/entity/monster/cubemob/SulfurCube.java`:
///   `collectEquipmentChanges` applies the archetype of the body item;
///   `data/sulfur_cube_archetype/hot.json` (items `#sulfur_cube_archetype/
///   hot` = magma_block): `contact_damage` `sulfur_cube_hot` 1.0,
///   `attribute_to_source` false. `playerTouch` (from `Player.aiStep`'s
///   touch loop) → `playerPush`: within horizontal 1.3 and vertical
///   overlap → `applyContactDamage`: the source entity is the cube when the
///   victim is a player. `data/damage_type/sulfur_cube_hot.json`: scaling
///   `when_caused_by_living_non_player`; tag `is_fire`
///   (`LivingEntity.hurtServer` rejects it with Fire Resistance). Setup:
///   HARD; a NoAI sulfur cube holding a magma block at (1.5, 64, 0.5).
/// EXPECT: plain: the first DamageEvent is `sulfur_cube_hot` (cause =
///   direct = the cube), health 20 - 1.5; with Fire Resistance: no
///   DamageEvent in 40 ticks, health 20.
/// DETECTS: missing hot-cube contact damage, unscaled or unattributed
///   contact damage, fire resistance not applied.
async fn sulfur(b: &Backend, fire_resistance: bool) {
    let v = arena(b, Diff::Hard, &[]).await;
    if fire_resistance {
        give_effect(b, &v, VICTIM, "fire_resistance", 0, 120, false).await;
        b.tick_bulk(2).await;
    }
    let m = v.mark();
    let cube = summon_cmd(b, &v, &v, "sulfur_cube", [1.5, 64.0, 0.5], Some("{NoAI:1b,PersistenceRequired:1b,equipment:{body:{id:\"minecraft:magma_block\",count:1}}}")).await;
    if fire_resistance {
        b.tick_bulk(40).await;
        let ev = v.events_since(m);
        assert_eq!(
            typed(&v, &ev, v.entity()),
            vec![],
            "fire resistance blocks sulfur_cube_hot:\n{}",
            quiet(&ev)
        );
        assert_health(&v, 20.0, "fire resistant victim");
    } else {
        first_hit(b, &v, v.entity(), m, 40, 2, "hot sulfur cube contact").await;
        let ev = v.events_since(m);
        assert_eq!(
            typed(&v, &ev, v.entity())
                .into_iter()
                .take(1)
                .collect::<Vec<_>>(),
            vec![("minecraft:sulfur_cube_hot".to_string(), cube, cube)],
            "contact:\n{}",
            quiet(&ev)
        );
        assert_eq!(
            health_after_first_hit(&ev, v.entity()),
            Some(20.0 - scaled(1.0, Diff::Hard)),
            "contact damage"
        );
    }
    v.assert_healthy();
}
async fn sulfur_plain(b: &Backend) {
    sulfur(b, false).await;
}
async fn sulfur_fire_resistant(b: &Backend) {
    sulfur(b, true).await;
}

dual! {
    owned_shulker_bullet_scaled_with_levitation / stock_owned_shulker_bullet_scaled_with_levitation => bullet_owned();
    ownerless_shulker_bullet_unscaled_with_levitation / stock_ownerless_shulker_bullet_unscaled_with_levitation => bullet_unowned();
    owned_llama_spit_hurts_scaled / stock_owned_llama_spit_hurts_scaled => spit_owned();
    ownerless_llama_spit_hurts_nobody / stock_ownerless_llama_spit_hurts_nobody => spit_unowned();
    bee_sting_easy_no_poison / stock_bee_sting_easy_no_poison => bee_easy();
    bee_sting_normal_poison_ten_seconds / stock_bee_sting_normal_poison_ten_seconds => bee_normal();
    bee_sting_hard_poison_eighteen_seconds_then_dies / stock_bee_sting_hard_poison_eighteen_seconds_then_dies => bee_hard();
    goat_ram_is_mob_attack_no_aggro / stock_goat_ram_is_mob_attack_no_aggro => goat();
    warden_sonic_boom_bypasses_armor_and_pushes / stock_warden_sonic_boom_bypasses_armor_and_pushes => sonic_boom();
    axolotl_dries_out_every_twenty_ticks / stock_axolotl_dries_out_every_twenty_ticks => axolotl();
    dolphin_dries_out_every_ten_ticks / stock_dolphin_dries_out_every_ten_ticks => dolphin();
    hot_sulfur_cube_contact_burns_player / stock_hot_sulfur_cube_contact_burns_player => sulfur_plain();
    fire_resistance_blocks_hot_sulfur_cube / stock_fire_resistance_blocks_hot_sulfur_cube => sulfur_fire_resistant();
}
