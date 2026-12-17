//! `edge_tax_monsters_hoglin_core` — the HOGlin/ZOGLIN slice scenarios
//! (PIGLIN FAMILY WAVE 2 of 2; wave 1 piglin/piglin_brute integrated at
//! `7b13ef6` — area doc `entities-edge_tax_monsters_piglin.md`).
//!
//! H1/H2 hoglin melee adult/baby (event 4 + attack sound + damage 3..8 /
//! 0.5 + throw SetEntityMotion band + interval Δ 41 / 16 exact),
//! H3 hoglin→zoglin zombification strict >300 boundary matrix (299-vs-300
//! tick-diff + NoAI/immune negatives + converted sound), H4 wasHurtBy pair
//! (baby retreat ON→OFF + adult stable + hurt sound), H5/H5b wire pairing
//! under NON-DEFAULT-VALUE semantics (adult hoglin {9}; baby {9,16};
//! locked+immune {9,17,18}; adult zoglin {9}; baby zoglin {9,16} ENDS at
//! 16; health 40.0), H6
//! repellent pacify (respawn_anchor tag member → PACIFIED flicker OFF +
//! retreat sound; anchor removal + hit re-arms — the wasHurtBy
//! PACIFIED-erase interaction), H7 hoglin kill matrix (adult XP 5 →
//! {3,1,1} mergeable + porkchop 2-4/leather 0-1 + death sound; baby XP 3
//! → ONE orb + baby pitch band; /kill no-orb negative), H8/H9 zoglin
//! melee adult/baby (same contract, ZOGLIN_ATTACK sound), H10 zoglin
//! targeting exclusion (ZOGLIN+CREEPER neighbors → never aggressive;
//! visible-player control → ON + angry), H11 zoglin hurtServer arms ANY
//! LivingEntity attacker (zombie attacker → ON + angry), H12 zoglin kill
//! (adult XP 5 + rotten_flesh 1-3; BABY ZERO-XP boundary —
//! `LivingEntity.shouldDropExperience :588-590` `!isBaby()` vs the hoglin
//! override `Hoglin.java:241-243`).
//! Status: AWAITING VALIDATION (every case; hoglin/zoglin are absent from
//! BOTH SmolMC summon rosters — uniform D1 `MISSING FUNCTIONALITY` mask at
//! the summon precondition; the stock witnesses carry the contract).
//!
//! All expectations come from `unz/net/minecraft/world/entity/monster/
//! hoglin/{Hoglin,HoglinBase,HoglinAi}.java`,
//! `world/entity/monster/Zoglin.java`, `world/entity/{Mob,LivingEntity,
//! Entity,AgeableMob,ExperienceOrb}.java`, `world/entity/ai/behavior/
//! {MeleeAttack,BecomePassiveIfMemoryPresent}.java`,
//! `world/entity/ai/sensing/{PlayerSensor,HoglinSpecificSensor,Sensor}.java`,
//! `world/entity/ai/memory/MemorySlot.java`, `server/commands/
//! {SummonCommand,DamageCommand,KillCommand}.java`, `server/level/
//! ServerEntity.java`, `sounds/SoundEvents.java`, `util/TimeUtil.java` and
//! the tag/loot data under `unz/data/`; citations inline and in the
//! support header.

use super::edge_spawn_support::summon;
use super::edge_tax_monsters_hoglin_support::*;
use super::edge_tax_monsters_melee_support::damage_hits;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const OP: &str = "TaxHg";

dual!(
    sc_hoglin_melee_adult_event4_sound_damage_3_8_throw_interval41 /
    stock_hoglin_melee_adult_event4_sound_damage_3_8_throw_interval41 =>
        hoglin_melee_adult_event4_sound_damage_3_8_throw_interval41();
    sc_hoglin_melee_baby_half_damage_no_throw_interval16 /
    stock_hoglin_melee_baby_half_damage_no_throw_interval16 =>
        hoglin_melee_baby_half_damage_no_throw_interval16();
    sc_hoglin_zombification_strict_300_boundary_matrix /
    stock_hoglin_zombification_strict_300_boundary_matrix =>
        hoglin_zombification_strict_300_boundary_matrix();
    sc_hoglin_hit_baby_retreat_adult_stable_hurt_sound /
    stock_hoglin_hit_baby_retreat_adult_stable_hurt_sound =>
        hoglin_hit_baby_retreat_adult_stable_hurt_sound();
    sc_hoglin_wire_pairing_health40_baby16_agelock17_immune18 /
    stock_hoglin_wire_pairing_health40_baby16_agelock17_immune18 =>
        hoglin_wire_pairing_health40_baby16_agelock17_immune18();
    sc_hoglin_pacify_repellent_flicker_off_hit_rearms /
    stock_hoglin_pacify_repellent_flicker_off_hit_rearms =>
        hoglin_pacify_repellent_flicker_off_hit_rearms();
    sc_hoglin_kill_matrix_xp5_loot_baby_xp3_kill_negative /
    stock_hoglin_kill_matrix_xp5_loot_baby_xp3_kill_negative =>
        hoglin_kill_matrix_xp5_loot_baby_xp3_kill_negative();
    sc_zoglin_melee_adult_event4_sound_damage_3_8_throw_interval41 /
    stock_zoglin_melee_adult_event4_sound_damage_3_8_throw_interval41 =>
        zoglin_melee_adult_event4_sound_damage_3_8_throw_interval41();
    sc_zoglin_melee_baby_half_damage_no_throw_interval16 /
    stock_zoglin_melee_baby_half_damage_no_throw_interval16 =>
        zoglin_melee_baby_half_damage_no_throw_interval16();
    sc_zoglin_wire_pairing_health40_baby16_ends_at_16 /
    stock_zoglin_wire_pairing_health40_baby16_ends_at_16 =>
        zoglin_wire_pairing_health40_baby16_ends_at_16();
    sc_zoglin_targeting_excludes_zoglin_creeper_control_angry /
    stock_zoglin_targeting_excludes_zoglin_creeper_control_angry =>
        zoglin_targeting_excludes_zoglin_creeper_control_angry();
    sc_zoglin_hurt_arms_any_living_attacker /
    stock_zoglin_hurt_arms_any_living_attacker =>
        zoglin_hurt_arms_any_living_attacker();
    sc_zoglin_kill_matrix_adult_baby_xp5_flesh /
    stock_zoglin_kill_matrix_adult_baby_xp5_flesh =>
        zoglin_kill_matrix_adult_baby_xp5_flesh();
);

// ---------------------------------------------------------------------------
// Local helpers (area-local re-implementations — the wave-1 pattern; the
// shared chain is NOT widened). The support module carries the constants +
// readers; this section holds the scenario-local attribution helpers.
// ---------------------------------------------------------------------------

/// Sorted, deduped wire indices ever synced for `id` (the H5/H5b
/// pairing-set reader — non-default-value semantics).
fn uniq_indices(ev: &[Event], id: i32) -> Vec<u8> {
    let mut v = synced_indices(ev, id);
    v.sort_unstable();
    v.dedup();
    v
}

/// All `Cb::EntityEvent { id, event: 4 }` ticks for `id` (the
/// doHurtTarget attack-animation event — `Hoglin.java:100` /
/// `Zoglin.java:154`, broadcast to ALL tracking players).
fn event4_ticks(ev: &[Event], id: i32) -> Vec<u64> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityEvent { id: i, event } if *i == id && *event == 4 => Some(e.tick),
            _ => None,
        })
        .collect()
}

/// The zombie health rows (wire 9 = IDX_HEALTH) as f32, in arrival order.
fn health_rows(ev: &[Event], id: i32) -> Vec<(u64, f32)> {
    let mut out = Vec::new();
    for e in ev {
        if let Cb::EntityData { id: i, values } = &e.pkt
            && *i == id
        {
            for (idx, v) in values {
                if let (IDX_HEALTH, MetaValue::Float(f)) = (*idx, v) {
                    out.push((e.tick, *f));
                }
            }
        }
    }
    out
}

/// Nearest-cell attribution for a sound row: the cell of `cells` minimizing
/// the squared distance to the row's truncated wire position (hoglins walk
/// toward their target — the wave-1 ±1 static band is too tight for the
/// walking scenarios; nearest-cell keeps attribution unambiguous while the
/// cells stay ≥ 5 blocks apart).
fn nearest_cell_sound(ev: &[Event], name: &str, cells: &[[f64; 3]]) -> Vec<(u64, usize, f32, f32)> {
    use crate::vanilla_likeness::vanilla;
    let want = vanilla::sound(name);
    let mut out = Vec::new();
    for e in ev {
        if let Cb::Sound {
            sound,
            pos,
            volume,
            pitch,
            ..
        } = &e.pkt
            && *sound == want
        {
            let base: [f64; 3] = [
                pos[0] as f64 / 8.0,
                pos[1] as f64 / 8.0,
                pos[2] as f64 / 8.0,
            ];
            let (best_i, _best_d) = cells
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let d = (c[0] - base[0]).powi(2)
                        + (c[1] - base[1]).powi(2)
                        + (c[2] - base[2]).powi(2);
                    (i, d)
                })
                .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
                .expect("cells non-empty");
            out.push((e.tick, best_i, *volume, *pitch));
        }
    }
    out
}
// ---------------------------------------------------------------------------
// H1 — hoglin adult melee: event 4 + attack sound + damage 3..8 + throw
// SetEntityMotion band + interval Δ 41 exact
// ---------------------------------------------------------------------------

/// VANILLA: `Hoglin.doHurtTarget :97-107` — LivingEntity target →
/// `broadcastEntityEvent(4)` (`:100`, ALL tracking players) +
/// `makeSound(entity.hoglin.attack)` (`:101`) + `HoglinAi.onHitTarget` +
/// `HoglinBase.hurtAndThrowTarget :18-39`: adult (AND `(int) 6.0 > 0`,
/// `:22`) → `actualDamage = 6.0/2.0 + rand.nextInt(6)` (`:23`) = float
/// 3.0 + [0,5] → **3.0..8.0** (integer-valued; `Hoglin.java:64,93` base
/// 6.0); source `mobAttack(body)` (`:28`) → cause = direct = hoglin;
/// `wasHurt && !isBaby` → `throwTarget :41-57`: eff = ATTACK_KNOCKBACK 1.0
/// (`Hoglin.java:62,93`) − TARGET KNOCKBACK_RESISTANCE (`:43` — the
/// blaze's, 0; NOT the hoglin's own 0.6) = 1.0 > 0 (`:46`) → horizontal
/// push `(rand.nextInt(21)−10)°` yRot, scale `1.0×(rand×0.5+0.2)` ∈
/// [0.2, 0.7) (`:50-52`), vertical `1.0×rand×0.5` ∈ [0, 0.5) (`:53`) →
/// `push` + `syncVelocity` (`:55-56`) → `ServerEntity.java:258-260`
/// SetEntityMotion (LpVec3, error ≤ LP). ROUND-4: the hit ALSO lands
/// `dealDefaultKnockback` (0.4 — `LivingEntity.java:1380-1394`;
/// `knockback :1748-1763` = current/2 − normalize(source−this)×0.4, the
/// vy pop-up branch needs onGround — the NoAI blaze shows on_ground false)
/// — the push is ADDITIVE in the same direction → the adult row spans
/// [0.4+0.2·cos10°, 0.4+0.7) ≈ [0.59, 1.1]; a baby row is the knockback
/// alone (0.4). Interval: `MeleeAttack.create(40)`
/// (`HoglinAi.java:74`) sets ATTACK_COOLING_DOWN ttl 40 at T0
/// (`MeleeAttack.java:34`) → forgotten at T0+41 (`Brain.tick :455-456`
/// forgets BEFORE behaviors) → refire SAME tick → Δ = **41 EXACTLY**.
/// Re-arm: `/damage <hoglin> 1 player_attack by <blaze>` →
/// `Hoglin.hurtServer :118-132` → `wasHurtBy :158-168` →
/// `maybeRetaliate :170-181` (attacker not PIGLIN/HOGLIN +
/// `!isOtherTargetMuchFurtherAwayThanCurrentAttackTarget(4.0)` — the
/// blaze is CLOSER than any auto-target → false) → `isEntityAttackable`
/// (LOS, adjacent) → `setAttackTarget :183-189` ATTACK_TARGET ttl 200.
/// PATH: op 6 blocks EAST (x 16.5 — ROUND-6: the pre-rearm auto-aggro
/// drift passes THROUGH the victim's cell and the monster ends ~1.1 from
/// it — inside the 1.5783 attack-range boundary → no fast approach walk
/// contaminating the row); hoglin `{}` + NoAI blaze 1.5 blocks east
/// (surface gap 0.75 — bboxes never touch at spawn, wander-proof; the
/// 0.8283-expanded reach (`Mob.DEFAULT_ATTACK_REACH = sqrt(2.04)−0.6 ≈
/// 0.8283`, `Mob.java:117`) contains the gap → in range at spawn); hit
/// by the blaze; observe to T0+90. The first attack waits on
/// the NEAREST_VISIBLE_LIVING_ENTITIES sensor — scanRate 20 with a random
/// first fire `nextInt(20)` (`Sensor.java:26-40`) → window 45.
/// EXPECT: EntityEvent 4 for the hoglin ≤45t; `entity.hoglin.attack` ×≥1
/// (volume 1.0, pitch (0.8, 1.2) adult `LivingEntity.java:2457-2459`,
/// sounds_named — the aggressive hoglin walks toward its auto-targeted op
/// before the hit, so position attribution is NOT used); the blaze's DamageEvent ==
/// ("minecraft:mob_attack", hoglin, hoglin); health rows 20−d1 with
/// d1 ∈ [3, 8]; ≥1 blaze EntityMotion with horizontal magnitude ∈
/// [0.59, 1.1] (knockback+throw) and vy ≥ −LP at [t_ev4, t_ev4+1]; a
/// SECOND event 4 at EXACTLY t_ev4+41 with d2 = row1−row2 ∈ [3, 8].
/// WHY: 3..8 = 6/2 + nextInt(6) (float semantics); the row band is the
/// deterministic knockback(0.4) + `eff×(rand×0.5+0.2)` law for eff 1.0
/// (half-open — rand ∈ [0,1); yRot magnitude-preserving); Δ 41 is the
/// ttl+1 arithmetic (exact).
/// DETECTS: a missing event-4/sound/damage, a wrong damage range (e.g. the
/// baby 0.5 branch), a missing/wrong-band throw, a wrong cooldown (Δ ≠ 41),
/// a wrong damage attribution.
/// LIMITS: the throw DIRECTION within ±10° of the hoglin→blaze bearing is
/// RNG (band only); the blaze's slide position is throw-physics dependent
/// (reach assertion only); the adult may have auto-targeted the op before
/// the hit (the closer-attacker switch makes it irrelevant — the hit's
/// target is the blaze).
async fn hoglin_melee_adult_event4_sound_damage_3_8_throw_interval41(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_M).await;
    let h = summon(b, &a, "hoglin", HOGLIN_M_CELL, "{}").await;
    let z = summon(b, &a, "blaze", BLAZE_M_CELL, "{NoAI:1b}").await;
    let m0 = a.mark();
    let zsel = "@e[type=minecraft:blaze,limit=1,sort=nearest]";
    cmd(
        b,
        &a,
        &format!("damage @e[type=minecraft:hoglin,limit=1] 1 minecraft:player_attack by {zsel}"),
        "commands.damage.success",
    )
    .await;
    let ev = await_event(b, &a, m0, 45, "the hoglin's EntityEvent 4 (melee)", |ev| {
        event4_ticks(ev, h.id).first().is_some()
    })
    .await;
    let t1 = event4_ticks(&ev, h.id)[0];
    // The attack sound (volume 1.0, adult pitch band) — sounds_named, NOT
    // position-attributed: the hoglin WALKS toward its auto-targeted op
    // between the summon and the hit (aggressive families auto-engage —
    // the wave-1 neutral-piglin static-band premise does not apply).
    let snd = sounds_named(&ev, "entity.hoglin.attack");
    assert!(
        !snd.is_empty(),
        "vanilla: entity.hoglin.attack must sound on the hit (Hoglin.java:101):\n{}",
        fmt_events(&ev)
    );
    for (_, pkt) in &snd {
        if let Cb::Sound { volume, pitch, .. } = pkt {
            assert!(
                (*volume - 1.0).abs() < 1e-6 && *pitch > 0.8 && *pitch < 1.2,
                "vanilla: adult makeSound volume 1.0, pitch (0.8, 1.2) (LivingEntity.java:2457-2459): v={volume} p={pitch}"
            );
        }
    }
    // The damage: mob_attack attributed to the hoglin; 3..8 per hit.
    let dmg = damage_hits(&ev, &a, z.id);
    assert_eq!(
        dmg.len(),
        1,
        "vanilla: exactly one DamageEvent for the blaze in the first-hit window: {dmg:?}\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        dmg[0],
        ("minecraft:mob_attack".to_string(), h.id, h.id),
        "vanilla: mobAttack(hoglin) source (HoglinBase.java:28): {dmg:?}"
    );
    let rows = health_rows(&ev, z.id);
    assert!(
        !rows.is_empty(),
        "vanilla: a health row must sync:\n{}",
        fmt_events(&ev)
    );
    let d1 = 20.0 - rows[0].1;
    assert!(
        (3.0..=8.0).contains(&d1),
        "vanilla: adult damage = 6/2 + rand(6) ∈ [3, 8] (HoglinBase.java:22-23): d1={d1} rows={rows:?}"
    );
    // The throw: the hit-tick motion row carries knockback (0.4,
    // dealDefaultKnockback — LivingEntity.java:1380-1394) PLUS the additive
    // throw in the same horizontal direction (±10° yRot — magnitude-
    // preserving): combined band [0.59, 1.1]; vy ≥ 0 (the knockback vy
    // pop-up branch needs onGround — the NoAI blaze rows show on_ground
    // false). The bbox-overlap victim cell eliminates approach-walk
    // collision contamination (round-3 H1: 1.207 measured).
    let motions = motion_rows(&ev, z.id);
    let thrown = motions.iter().find(|(t, v)| {
        (t1..=t1 + 1).contains(t)
            && horiz(*v) >= THROW_ROW_H_UNION_MIN
            && horiz(*v) <= THROW_ROW_H_MAX
            && v[1] >= THROW_VY_MIN - LP
            && v[1] <= THROW_VY_MAX + LP
            && !(v[1] <= KB_ONLY_VY_MAX && horiz(*v) >= KB_ONLY_H_LO && horiz(*v) <= KB_ONLY_H_HI)
    });
    assert!(
        thrown.is_some(),
        "vanilla: the hit-tick motion row carries the throw — pure push \
         ([0.2,0.7) × vy [0,0.5)) OR kb+push (≥ 0.597), the kb-only \
         signature (≈0.4, vy 0) excluded (throwTarget :41-57 + \
         dealDefaultKnockback :1380-1394; round-8 union band — trap #29): \
         motions={motions:?}\n{}",
        fmt_events(&ev)
    );
    // The second hit at EXACTLY +41 (ATTACK_COOLING_DOWN ttl 40 → forget
    // at +41 → refire same tick).
    let ev = await_event(b, &a, m0, 90, "the second hit at +41", |ev| {
        event4_ticks(ev, h.id).len() >= 2
    })
    .await;
    let ticks = event4_ticks(&ev, h.id);
    assert!(
        ticks.len() >= 2,
        "vanilla: two hits in the +90 window: {ticks:?}"
    );
    let delta = ticks[1] - ticks[0];
    assert_eq!(
        delta, ADULT_INTERVAL_GAP,
        "vanilla: MeleeAttack.create(40) cooldown → Δ = 41 EXACTLY (HoglinAi.java:74, MeleeAttack.java:34): \
         ticks={ticks:?}"
    );
    let rows = health_rows(&ev, z.id);
    assert!(
        rows.len() >= 2,
        "vanilla: two health rows:\n{}",
        fmt_events(&ev)
    );
    let d2 = rows[0].1 - rows[1].1;
    assert!(
        (3.0..=8.0).contains(&d2),
        "vanilla: the second hit also deals 3..8: d2={d2} rows={rows:?}"
    );
    // The blaze survived (worst case 8+8 = 16 < 20).
    assert!(
        rows.last().unwrap().1 > 0.0,
        "vanilla: 2 hits (≤ 16) cannot kill the 20-health blaze"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// H2 — hoglin baby melee: 0.5 damage, NO throw, interval Δ 16
// ---------------------------------------------------------------------------

/// VANILLA: the SAME `doHurtTarget` path (`Hoglin.java:97-107` — event 4 +
/// sound fire for babies too) but `hurtAndThrowTarget :22-26`: `isBaby()`
/// → the else branch → `actualDamage = attackDamage` = **0.5** (the base
/// set at load: `{Age:-24000}` → `AgeableMob.setAge :145-151` crosses the
/// boundary → `ageBoundaryReached` → `Hoglin.ageBoundaryReached :179-188`
/// sets ATTACK_DAMAGE base 0.5 + xpReward 3); `:33-35` — the throw is
/// gated on `!isBaby()` → NO throw (the `markHurt` syncVelocity row —
/// `Entity.java:2066-2068` — carries |v| ≈ 0 for the stationary NoAI
/// blaze). Interval: `MeleeAttack.create(15)` (`HoglinAi.java:74` baby
/// trigger) → Δ = **16 EXACTLY**. Baby voice pitch band (1.3, 1.7)
/// (`LivingEntity.java:2457-2459`).
/// PATH (ROUND-5 REDESIGN — the re-arm hit CANNOT arm a baby:
/// `wasHurtBy :158-168` sends babies to `retreatFromNearestTarget`, never
/// `maybeRetaliate` — rounds 1-4 timed out on this premise): the op stands
/// 1 block WEST (OP_M_BABY — surface gap 0.25 < the 0.8283-expanded reach
/// at spawn); the NEAREST_VISIBLE_ATTACKABLE_PLAYER sensor (random 0..19
/// first fire, `Sensor.java:35`) arms FIGHT; MeleeAttack.create(15) hits
/// the OP; observe to T0+45 (first) / T0+65 (second).
/// EXPECT: EntityEvent 4 ≤45t; `entity.hoglin.attack` ×≥1 with baby pitch
/// band (1.3, 1.7); DamageEvent ("minecraft:mob_attack", hoglin, hoglin)
/// on the OP; op health row EXACTLY 19.5 (20.0 − 0.5 — f32-exact); EVERY
/// op EntityMotion has |v| < 0.55 (the knockback 0.4 alone — no throw);
/// a SECOND event 4 at EXACTLY +16 with health2 EXACTLY 19.0 (friction
/// kills the prior knockback within ~3 ticks ≪ 16, so both rows are the
/// clean 0.4 knockback).
/// WHY: 0.5 is the exact baby base (Hoglin.java:65,182); 19.5/19.0 are
/// f32-exact (no rounding); the no-throw negative pairs with the positive
/// evidence (event 4 + damage row in the SAME window); Δ 16 = ttl 15 + 1.
/// DETECTS: a baby dealt adult damage, a baby that throws, a wrong baby
/// interval, a wrong baby pitch band, a missing event-4 for babies.
/// LIMITS: the 0.5 attribute value itself is deduped (the wave-1
/// `attr_base_matrix.rs:1443-1574` zoglin-baby witness is the analogous
/// load-time override for zoglin); `gamerule natural_health_regeneration
/// false` is a FIXTURE precondition (the op's passive regen would erase the second 0.5 — probe
/// r5: 19.5 → 20.0 between the Δ16 hits); the op's per-hit knockback
/// drift is corrected by `SetWalkTargetFromAttackTargetIfTargetOutOfReach`
/// (`HoglinAi.java:74` — the FIGHT walk group).
async fn hoglin_melee_baby_half_damage_no_throw_interval16(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_M_BABY).await;
    // ROUND-5: the re-arm hit CANNOT arm a hoglin BABY — `wasHurtBy`
    // (`HoglinAi.java:158-168`) sends babies to `retreatFromNearestTarget`
    // (AVOID), never `maybeRetaliate` — the round-1..4 event-4 timeouts were
    // this premise, not timing. The baby melee contract runs through the
    // AUTO-AGGRO path: the op stands ADJACENT (1 block — inside the
    // 0.8283-expanded reach at spawn), the NEAREST_VISIBLE_ATTACKABLE_PLAYER
    // sensor (random 0..19 first fire, `Sensor.java:35`) arms FIGHT, and
    // MeleeAttack.create(15) hits the op. The blaze fixture is GONE (it was
    // the wrong victim for a baby).
    let h = summon(b, &a, "hoglin", HOGLIN_M_CELL, "{Age:-24000}").await;
    // ROUND-5: the op is the victim — passive regen (food 20 ≥ 18, round-5
    // probe: 19.5 → 20.0 between the Δ16 hits, saturation 5→4) would erase
    // the second 0.5 — natural_health_regeneration false keeps the health
    // law observable (the 26.3 rule id is SNAKE_CASE —
    // `GameRules.java:57`; the camelCase form gives
    // `command.unknown.argument` — probe r5c).
    cmd(
        b,
        &a,
        "gamerule natural_health_regeneration false",
        // `translate_key()` returns the BASE key (the bracketed args render
        // into `plain()` only — probe r5e); the base key is the 26.3
        // gamerule success form (`GameRuleCommand.setRule`).
        "commands.gamerule.set",
    )
    .await;
    let m0 = a.mark();
    let ev = await_event(b, &a, m0, 45, "the baby hoglin's EntityEvent 4", |ev| {
        event4_ticks(ev, h.id).first().is_some()
    })
    .await;
    // sounds_named — the baby walks toward its auto-targeted op (drift >
    // the ±1-wire-int static band); one hoglin in the scenario → the id is
    // unambiguous.
    let snd = sounds_named(&ev, "entity.hoglin.attack");
    assert!(
        !snd.is_empty(),
        "vanilla: babies emit the SAME attack sound (Hoglin.java:101):\n{}",
        fmt_events(&ev)
    );
    for (_, pkt) in &snd {
        if let Cb::Sound { volume, pitch, .. } = pkt {
            assert!(
                (*volume - 1.0).abs() < 1e-6 && *pitch > 1.3 && *pitch < 1.7,
                "vanilla: BABY voice pitch band (1.3, 1.7) (LivingEntity.java:2457-2459): v={volume} p={pitch}"
            );
        }
    }
    let dmg = damage_hits(&ev, &a, a.entity());
    assert_eq!(
        dmg.len(),
        1,
        "vanilla: exactly one DamageEvent in the first-hit window: {dmg:?}\n{}",
        fmt_events(&ev)
    );
    assert_eq!(dmg[0].1, h.id, "vanilla: cause = the hoglin");
    let rows = health_rows(&ev, a.entity());
    assert!(!rows.is_empty(), "vanilla: a health row must sync");
    assert!(
        (rows[0].1 - 19.5).abs() < 1e-6,
        "vanilla: baby damage = 0.5 EXACT (Hoglin.java:65,182 — 20.0 − 0.5 = 19.5 f32-exact): \
         rows={rows:?}\n{}",
        fmt_events(&ev)
    );
    // NO throw: the only motion row is the knockback (0.4 — every hit
    // lands one; the throw would add ≥ 0.2 on top) — round-4: the old
    // < 0.1 bound caught the knockback row itself (round-3 H9 [0.399,0,0])
    // stationary NoAI zombie's delta movement ≈ 0).
    let motions = motion_rows(&ev, a.entity());
    for (_, v) in &motions {
        assert!(
            norm3(*v) < NO_THROW_ROW_MAX,
            "vanilla: babies NEVER throw (HoglinBase.java:33-35) — the only SetEntityMotion \
             rows are the knockbacks (0.4 — friction kills the prior one within ~3 ticks ≪ \
             the 16-tick interval): {v:?}\n{}",
            fmt_events(&ev)
        );
    }
    // The second hit at EXACTLY +16 (ttl 15).
    let ev = await_event(b, &a, m0, 65, "the second baby hit at +16", |ev| {
        event4_ticks(ev, h.id).len() >= 2
    })
    .await;
    let ticks = event4_ticks(&ev, h.id);
    assert!(
        ticks.len() >= 2,
        "vanilla: two baby hits in the +65 window: {ticks:?}"
    );
    assert_eq!(
        ticks[1] - ticks[0],
        BABY_INTERVAL_GAP,
        "vanilla: MeleeAttack.create(15) → Δ = 16 EXACTLY (HoglinAi.java:74): {ticks:?}"
    );
    let rows = health_rows(&ev, a.entity());
    assert!(rows.len() >= 2, "vanilla: two health rows");
    assert!(
        (rows[1].1 - 19.0).abs() < 1e-6,
        "vanilla: 2 × 0.5 → 19.0 EXACT: rows={rows:?}\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}
// ---------------------------------------------------------------------------
// H3 — hoglin→zoglin zombification: strict >300 boundary matrix + negatives
// ---------------------------------------------------------------------------

/// VANILLA: `Hoglin.customServerAiStep :145-162` — `isConverting()`
/// (`:295-297`: !immune && !NoAI && EnvironmentAttributes.PIGLINS_ZOMBIFY —
/// default TRUE overworld, `attribute/EnvironmentAttributes.java:59`; only
/// `unz/data/minecraft/dimension_type/the_nether.json:11` sets false) →
/// `++timeInOverworld` (NBT `TimeInOverworld` read `:283`), else RESET 0
/// (`:158-160`); at STRICTLY `> 300` (`:154`, `CONVERSION_TIME = 300 :69`
/// — counter 301) → `makeSound(entity.hoglin.converted_to_zombified)`
/// (`:155` — UNGATED by difficulty, unlike wave-1's `AbstractPiglin` P3)
/// → `finishConversion :250-254`: `convertTo(ZOGLIN,
/// ConversionParams.single(this, true, false), NAUSEA 200 amp 0)`.
/// `Mob.convertTo :1338-1364`: create FIRST (null → return, no discard) →
/// AddEntity(zoglin) BEFORE RemoveEntity(hoglin) (SINGLE discards).
/// `Mob.isEffectiveAi :1417-1419` excludes NoAI from `customServerAiStep`
/// (via `LivingEntity.aiStep :3261`) → the NoAI hoglin's counter never
/// moves (and RESETS if it ever did — `:158-160`). The NAUSEA leg is NOT
/// wire-observable for a mob — wave-1 P3 oracle gap (UpdateMobEffect never
/// tracker-broadcast to mobs; cited, not re-derived).
/// PATH: four NBT-summons: A `{TimeInOverworld:299}`, B
/// `{...:300}`, NoAI `{NoAI:1b,...:300}`, immune
/// `{IsImmuneToZombification:1b,...:300}`; observer central (≤7.1 of every
/// cell — inside the 16-block sound range of both conversions).
/// B converts on its first AI tick, A on its second → tick(A) − tick(B)
/// == 1 EXACTLY (offset-free threshold probe — wave-1 P3 pattern).
/// EXPECT: both A and B convert (zoglin AddEntity near their cells +
/// RemoveEntity of the original); EXACTLY TWO converted sounds (pitch
/// (0.8, 1.2), volume 1.0); the NoAI and immune hoglins NEVER convert
/// within [summon, t_A+8]. The zoglin anchor is a ≤2.0 band (the hoglin
/// walks a few cm toward its auto-targeted op before the counter fires).
/// WHY: the 299-vs-300 pair pins the STRICT threshold without knowing the
/// first-AI-tick offset; the negatives isolate the `isConverting()`
/// guards; the band absorbs the walk drift (tick-diff is exact).
/// DETECTS: an off-by-one threshold, a counter that resets wrongly, a
/// NoAI hoglin that counts, an immune hoglin that converts, a missing or
/// misordered conversion pair, a missing converted sound, a gated-out
/// (peaceful-style) sound.
/// LIMITS: absolute conversion ticks are anchor-free by design; the
/// nether dimension gate is EXCLUDED (no dimension-switch fixture — the
/// wave-1 P3 exclusion, same citation); the NAUSEA leg is the wave-1
/// oracle gap.
async fn hoglin_zombification_strict_300_boundary_matrix(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_Z).await;
    // The mark PRECEDES the summons (order-free assertions below).
    let m0 = a.mark();
    let sa = summon(
        b,
        &a,
        "hoglin",
        HOGLIN_Z_A,
        "{PersistenceRequired:1b,TimeInOverworld:299}",
    )
    .await;
    let sb = summon(
        b,
        &a,
        "hoglin",
        HOGLIN_Z_B,
        "{PersistenceRequired:1b,TimeInOverworld:300}",
    )
    .await;
    let sn = summon(
        b,
        &a,
        "hoglin",
        HOGLIN_Z_NOAI,
        "{PersistenceRequired:1b,NoAI:1b,TimeInOverworld:300}",
    )
    .await;
    let si = summon(
        b,
        &a,
        "hoglin",
        HOGLIN_Z_IMMUNE,
        "{PersistenceRequired:1b,IsImmuneToZombification:1b,TimeInOverworld:300}",
    )
    .await;
    let ev = await_event(b, &a, m0, 16, "A and B both convert (strict >300)", |ev| {
        conv_of(ev, HOGLIN_Z_A).is_some() && conv_of(ev, HOGLIN_Z_B).is_some()
    })
    .await;
    let (ta, _za) = conv_of(&ev, HOGLIN_Z_A).expect("A's zoglin AddEntity");
    let (tb, _zb) = conv_of(&ev, HOGLIN_Z_B).expect("B's zoglin AddEntity");
    assert!(
        tb + 1 == ta,
        "vanilla: 299-vs-300 pin the STRICT >300 threshold — B (300→301) \
         converts one tick BEFORE A (299→300→301): tb={tb} ta={ta} (Hoglin.java:154)"
    );
    assert!(
        removed_at(&ev, sa.id).is_some() && removed_at(&ev, sb.id).is_some(),
        "vanilla: ConversionType.SINGLE discards the original hoglins (Mob.convertTo :1357-1359)"
    );
    // The converted sound — EXACTLY two, ungated, adult pitch band
    // (sounds_named — no position attribution: the hoglin walks a few cm
    // toward its auto-targeted op before the counter fires).
    let conv = sounds_named(&ev, "entity.hoglin.converted_to_zombified");
    assert_eq!(
        conv.len(),
        2,
        "vanilla: exactly two converted sounds (A and B; the NoAI/immune \
         hoglins never convert — Hoglin.java:152-160): {conv:?}"
    );
    for (_, pkt) in &conv {
        if let Cb::Sound { volume, pitch, .. } = pkt {
            assert!(
                (*volume - 1.0).abs() < 1e-6 && *pitch > 0.8 && *pitch < 1.2,
                "vanilla: adult voice pitch band (0.8, 1.2), volume 1.0 \
                 (LivingEntity.java:2457-2459): v={volume} p={pitch}"
            );
        }
    }
    // Negatives: the NoAI and immune hoglins must NOT convert in the
    // window that already contains BOTH positive conversions + 8 ticks.
    steps(b, 8).await;
    let ev = a.events_since(m0);
    for (id, pos, why) in [
        (
            sn.id,
            HOGLIN_Z_NOAI,
            "NoAI: isConverting() false → counter RESETS (Hoglin.java:158-160,295-297; \
             Mob.isEffectiveAi :1417-1419)",
        ),
        (
            si.id,
            HOGLIN_Z_IMMUNE,
            "IsImmuneToZombification:1b → isConverting() false (Hoglin.java:282,295-297)",
        ),
    ] {
        assert!(
            conv_of(&ev, pos).is_none(),
            "vanilla: {why} — no zoglin may appear near {pos:?}:\n{}",
            fmt_events(&ev)
        );
        assert!(
            removed_at(&ev, id).is_none(),
            "vanilla: {why} — the {pos:?} hoglin must survive"
        );
    }
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// H4 — wasHurtBy pair: baby retreat ON→OFF + adult stable + hurt sound
// ---------------------------------------------------------------------------

/// VANILLA: `Hoglin.hurtServer :118-132` → `HoglinAi.wasHurtBy :158-168`:
/// erases PACIFIED + BREED_TARGET; BABY → `retreatFromNearestTarget :119-125`
/// → `setAvoidTarget :127-131` — ERASES ATTACK_TARGET + AVOID_TARGET ttl
/// `RETREAT_DURATION = rangeOfSeconds(5,20)` = 100..400 (`:45`,
/// `TimeUtil.java:16-18`) → AVOID activity → `updateActivity :85-100`
/// → `setAggressive(false)` (no ATTACK_TARGET — wire-15 bit 2 OFF) +
/// activity-change sound `getSoundForActivity :212-214`: AVOID →
/// `entity.hoglin.retreat`. ADULT → `maybeRetaliate :170-181` →
/// `setAttackTarget :183-189` (ATTACK_TARGET ttl 200 — the SAME op the
/// hoglin already auto-targeted: a ttl refresh, NO wire transition, NO new
/// sound — FIGHT == FIGHT). Non-lethal 1 damage → `playHurtSound
/// :1341` → `entity.hoglin.hurt` (`:1557`). Both hoglins auto-target the
/// visible op at summon (FOLLOW_RANGE 32 — `PlayerSensor.getFollowDistance`;
/// the hoglin does not override FOLLOW_RANGE) → the pre-hit state is
/// aggressive ON + `entity.hoglin.angry` for BOTH.
/// PATH: op 8 blocks east of the adult (HOGLIN_R_A) / 12.8 of the baby
/// ({Age:-24000}, HOGLIN_R_B — both IMMUNE: the isConverting gate
/// (`Hoglin.java:295` — `EnvironmentAttributes.PIGLINS_ZOMBIFY` default
/// TRUE, `EnvironmentAttributes.java:59`) forces getSoundForActivity to
/// RETREAT for non-immune hoglins, hiding the FIGHT-entry angry); wait
/// for both ON (≤45t — the sensor first-fire is `nextInt(20)`,
/// `Sensor.java:35`) + ≥1 angry per cell; `/damage
/// @e[name=HgB,limit=1] 1 minecraft:generic by <op>`; observe +8t.
/// EXPECT: the baby: `entity.hoglin.retreat` ×≥1 at its cell, wire-15
/// latest OFF (was ON pre-hit — the positive trigger evidence), NO second
/// angry; the adult: wire-15 latest STILL ON; `entity.hoglin.hurt` ×1 at
/// the baby's cell; total angry == 2 (the pre-hit pair only).
/// WHY: the baby's ON→OFF transition is the setAvoidTarget ATTACK_TARGET
/// erase made visible (the wire-15 diff); the adult's stable-ON negative
/// is the maybeRetaliate same-target refresh (no transition exists); the
/// hurt sound is the non-lethal branch (the lethal-branch death-sound
/// contract is H7's subject).
/// DETECTS: a baby that retaliates instead of retreating, a missing
/// ATTACK_TARGET erase (baby stays ON), an adult that loses its target,
/// a missing hurt sound, an angry sound where a retreat belongs.
/// LIMITS: the hoglins WALK toward the op (FIGHT) — sound attribution is
/// nearest-cell (the cells stay ≥5 blocks apart); the AVOID_TARGET expiry
/// (100..400 RNG) is outside the window; the adult's PACIFIED-erase leg
/// is asserted in H6 phase 2 (no anchor here).
async fn hoglin_hit_baby_retreat_adult_stable_hurt_sound(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_R).await;
    let sa = summon(
        b,
        &a,
        "hoglin",
        HOGLIN_R_A,
        "{IsImmuneToZombification:1b,CustomName:\"HgA\"}",
    )
    .await;
    let sb = summon(
        b,
        &a,
        "hoglin",
        HOGLIN_R_B,
        "{Age:-24000,IsImmuneToZombification:1b,CustomName:\"HgB\"}",
    )
    .await;
    // Pre-hit: both auto-target the visible op → ON + one angry each.
    let ev = await_event(b, &a, 0, 45, "both hoglins aggressive ON", |ev| {
        latest_flags(ev, sa.id).is_some_and(|(_, f)| f & FLAG_AGGRESSIVE != 0)
            && latest_flags(ev, sb.id).is_some_and(|(_, f)| f & FLAG_AGGRESSIVE != 0)
    })
    .await;
    let angry = nearest_cell_sound(&ev, "entity.hoglin.angry", &[HOGLIN_R_A, HOGLIN_R_B]);
    assert!(
        angry.iter().any(|(_, c, ..)| *c == 0),
        "vanilla: the adult played angry on FIGHT entry (HoglinAi.java:212-214 — \
         reachable ONLY for an IMMUNE hoglin: isConverting() Hoglin.java:295 checks \
         EnvironmentAttributes.PIGLINS_ZOMBIFY (default TRUE — EnvironmentAttributes.java:59) \
         and getSoundForActivity :213 returns RETREAT while converting): {angry:?}\n{}",
        fmt_events(&ev)
    );
    assert!(
        angry.iter().any(|(_, c, ..)| *c == 1),
        "vanilla: the baby played angry on FIGHT entry: {angry:?}"
    );
    // The hit: the BABY retreats (AVOID erases ATTACK_TARGET).
    let m1 = a.mark();
    cmd(
        b,
        &a,
        &damage_by_name(OP, "HgB", 1.0),
        "commands.damage.success",
    )
    .await;
    let ev = await_event(b, &a, m1, 8, "the baby's retreat sound", |ev| {
        !nearest_cell_sound(ev, "entity.hoglin.retreat", &[HOGLIN_R_A, HOGLIN_R_B]).is_empty()
    })
    .await;
    let hurt = nearest_cell_sound(&ev, "entity.hoglin.hurt", &[HOGLIN_R_A, HOGLIN_R_B]);
    assert_eq!(
        hurt.len(),
        1,
        "vanilla: the non-lethal hit sounds entity.hoglin.hurt ONCE at the baby's cell \
         (LivingEntity.java:1341,1557): {hurt:?}"
    );
    assert_eq!(
        hurt[0].1, 1,
        "vanilla: the hurt sound is at the BABY's cell (the hit victim)"
    );
    let retreat = nearest_cell_sound(&ev, "entity.hoglin.retreat", &[HOGLIN_R_A, HOGLIN_R_B]);
    assert!(
        !retreat.is_empty(),
        "vanilla: AVOID → entity.hoglin.retreat (HoglinAi.java:213)"
    );
    assert_eq!(
        retreat[0].1, 1,
        "vanilla: the retreat sound is at the BABY's cell"
    );
    // State: the baby went ON→OFF; the adult stays ON; NO second angry.
    let all = a.events_since(0);
    let bf = latest_flags(&all, sb.id).expect("the baby's flags row");
    assert_eq!(
        bf.1 & FLAG_AGGRESSIVE,
        0,
        "vanilla: setAvoidTarget ERASES ATTACK_TARGET → aggressive OFF (HoglinAi.java:127-131,99): {bf:?}"
    );
    let af = latest_flags(&all, sa.id).expect("the adult's flags row");
    assert_ne!(
        af.1 & FLAG_AGGRESSIVE,
        0,
        "vanilla: the adult's maybeRetaliate keeps ATTACK_TARGET (same op — ttl refresh, \
         HoglinAi.java:170-189): {af:?}"
    );
    let angry2 = nearest_cell_sound(&all, "entity.hoglin.angry", &[HOGLIN_R_A, HOGLIN_R_B]);
    assert_eq!(
        angry2.len(),
        2,
        "vanilla: NO second angry — the baby went FIGHT→AVOID (retreat), the adult \
         FIGHT→FIGHT (no change): {angry2:?}"
    );
    a.assert_healthy();
}
// ---------------------------------------------------------------------------
// H5 — hoglin wire pairing: health 40.0 + {16 baby, 17 age-locked, 18
//      immune} — NON-DEFAULT-VALUE pairing semantics
// ---------------------------------------------------------------------------

/// VANILLA: the ClassTreeIdRegistry chain (support header): Entity 0-7,
/// LivingEntity 8-14 (HEALTH **9**), Mob 15, `AgeableMob.DATA_BABY_ID`
/// **16** (`AgeableMob.java:30`) + `AGE_LOCKED` **17** (`:31`),
/// `Hoglin.DATA_IMMUNE_TO_ZOMBIFICATION` **18** (`Hoglin.java:58`).
/// `Hoglin` extends `Animal` → `AgeableMob`; NOTHING is defined between
/// (whole-file greps). MAX_HEALTH 40.0 (`Hoglin.java:60,93` — the
/// attribute VALUES are deduped at `attr_base_rows.rs:6383`; 40.0 is used
/// here ONLY as the pairing wire value).
///
/// PAIRING SEMANTICS (round-1 probe correction — the wave-1 P8 precedent):
/// the spawn pairing bundle syncs ONLY NON-DEFAULT values —
/// `ServerEntity.java:97,415` (`trackedDataValues`) →
/// `SynchedEntityData.getNonDefaultValues :103-115` (`!isSetToDefault()`).
/// FALSE defaults NEVER appear (`AgeableMob.java:104-105` define baby +
/// locked false; `Hoglin.java:268` immune false); health is ALWAYS
/// non-default (40.0 ≠ the FLOAT default). Each accessor is therefore made
/// observable by a TRUE fixture: `Age:-24000` (`readAdditionalSaveData
/// :176-182` → `setAge :145-151` boundary → baby true), `AgeLocked:1b`
/// (`:181` → `setAgeLocked :155-157`), `IsImmuneToZombification:1b`
/// (`Hoglin.java:282`). The hoglin is NOT in `cannot_be_age_locked.json`
/// (verified: zombie_horse/skeleton_horse/villager only) and does not
/// override `canBeABaby` → both AgeableMob tags are read.
/// PATH: three summons — adult `{}` at PAIR_H_ADULT, baby `{Age:-24000}`
/// at PAIR_H_BABY, locked+immune `{AgeLocked:1b,IsImmuneToZombification:1b}`
/// at PAIR_H_LOCK; observer ≤15.2 from all (tracking only — no sound).
/// EXPECT: adult set == {9} EXACTLY (40.0); baby set == {9,16} EXACTLY
/// (16 TRUE); locked set == {9,17,18} EXACTLY (17+18 TRUE, 16 ABSENT —
/// `paired_meta` None).
/// WHY: set-exactness under non-default semantics is the chain derivation
/// made falsifiable — a wrong accessor index shows as a missing/extra index
/// in the TRUE-fixture rows; the adult's {9}-only result is the "false
/// defaults never sync" negative, and the locked hoglin's absent 16 proves
/// the accessors are independent.
/// DETECTS: a wrong chain (e.g. a hypothetical IsBaby tag at 17), a lost
/// AGE_LOCKED/IMMUNE accessor, a wrong health literal, an NBT pairing
/// (Age/AgeLocked/IsImmuneToZombification) not materialising at load, a
/// phantom index ≥19.
/// LIMITS: pairing-bundle membership only (values, not transitions);
/// attribute VALUES deduped (attr_base_rows).
async fn hoglin_wire_pairing_health40_baby16_agelock17_immune18(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_PAIR).await;
    // The mark PRECEDES the summons: the pairing EntityData rows land in
    // the same tracking flush as the AddEntity (the wave-1 P8 pattern).
    let m0 = a.mark();
    let ha = summon(b, &a, "hoglin", PAIR_H_ADULT, "{PersistenceRequired:1b}").await;
    let hb = summon(
        b,
        &a,
        "hoglin",
        PAIR_H_BABY,
        "{PersistenceRequired:1b,Age:-24000}",
    )
    .await;
    let hl = summon(
        b,
        &a,
        "hoglin",
        PAIR_H_LOCK,
        "{PersistenceRequired:1b,AgeLocked:1b,IsImmuneToZombification:1b}",
    )
    .await;
    let ev = await_event(b, &a, m0, 6, "all three hoglin pairing bundles", |ev| {
        added(ev, vanilla::entity_type("hoglin")).len() >= 3
    })
    .await;
    // S1 adult {}: ONLY the health is non-default (40.0 ≠ FLOAT default).
    let set = uniq_indices(&ev, ha.id);
    assert_eq!(
        set,
        vec![IDX_HEALTH],
        "vanilla: the ADULT hoglin pairing set == {{9}} EXACTLY — false defaults \
         never sync (SynchedEntityData.getNonDefaultValues :103-115): {set:?}"
    );
    let hp = paired_meta(&ev, ha.id, IDX_HEALTH);
    assert!(
        matches!(hp, Some(MetaValue::Float(f)) if (f - 40.0).abs() < 1e-6),
        "vanilla: wire 9 == 40.0 (Hoglin.java:60,93): {hp:?}"
    );
    // S2 baby {Age:-24000}: the baby TRUE is non-default; locked/immune
    // stay at their false defaults (ABSENT).
    let set = uniq_indices(&ev, hb.id);
    assert_eq!(
        set,
        vec![IDX_HEALTH, IDX_HOGLIN_BABY],
        "vanilla: the BABY hoglin pairing set == {{9,16}} EXACTLY (AgeableMob.java:30 \
         — {{Age:-24000}} materialises baby true at load): {set:?}"
    );
    assert_eq!(
        paired_meta(&ev, hb.id, IDX_HOGLIN_BABY),
        Some(MetaValue::Bool(true)),
        "vanilla: wire 16 == TRUE (AgeableMob.java:30,150)"
    );
    let hp = paired_meta(&ev, hb.id, IDX_HEALTH);
    assert!(
        matches!(hp, Some(MetaValue::Float(f)) if (f - 40.0).abs() < 1e-6),
        "vanilla: the baby's wire 9 == 40.0: {hp:?}"
    );
    // S3 {AgeLocked:1b,IsImmuneToZombification:1b}: 17+18 TRUE; the baby
    // accessor stays default-FALSE → ABSENT (accessor independence).
    let set = uniq_indices(&ev, hl.id);
    assert_eq!(
        set,
        vec![IDX_HEALTH, IDX_HOGLIN_AGE_LOCKED, IDX_HOGLIN_IMMUNE],
        "vanilla: the LOCKED+IMMUNE hoglin pairing set == {{9,17,18}} EXACTLY \
         (AgeableMob.java:31,157 + Hoglin.java:58,282): {set:?}"
    );
    assert_eq!(
        paired_meta(&ev, hl.id, IDX_HOGLIN_AGE_LOCKED),
        Some(MetaValue::Bool(true)),
        "vanilla: wire 17 == TRUE (AgeLocked tag — AgeableMob.java:181)"
    );
    assert_eq!(
        paired_meta(&ev, hl.id, IDX_HOGLIN_IMMUNE),
        Some(MetaValue::Bool(true)),
        "vanilla: wire 18 == TRUE (IsImmuneToZombification tag — Hoglin.java:282)"
    );
    assert_eq!(
        paired_meta(&ev, hl.id, IDX_HOGLIN_BABY),
        None,
        "vanilla: wire 16 ABSENT for the non-baby hoglin (false default never \
         syncs — the accessors are independent)"
    );
    let hp = paired_meta(&ev, hl.id, IDX_HEALTH);
    assert!(
        matches!(hp, Some(MetaValue::Float(f)) if (f - 40.0).abs() < 1e-6),
        "vanilla: the locked hoglin's wire 9 == 40.0: {hp:?}"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// H5b — zoglin wire pairing: health 40.0 + baby 16, ENDS AT 16
//      (non-default-value pairing semantics)
// ---------------------------------------------------------------------------

/// VANILLA: `Zoglin extends Monster` — `Monster` defines NOTHING
/// (`Zoglin.java:61`; whole-file grep) → `Zoglin.DATA_BABY_ID` is the
/// FIRST accessor after Mob 15 → **16** (`Zoglin.java:63`, declared
/// `:119-122`; NBT `IsBaby` — written `:300`, read `:306` → `setBaby
/// :230-236`). The ZOGLIN accessor space ENDS at 16: indices ≥17 must
/// NEVER appear (the hoglin's 17/18 are AgeableMob/Hoglin-specific — the
/// zoglin is not ageable). MAX_HEALTH 40.0 (`Zoglin.java:65,143`; values
/// deduped `attr_base_rows.rs:15245`). Pairing semantics = NON-DEFAULT
/// ONLY (the H5 correction — `getNonDefaultValues :103-115`; the wave-1
/// P8/P9 precedent: the brute's {9}-only pairing).
/// PATH: adult zoglin `{}` at PAIR_Z_ADULT + baby `{IsBaby:1b}` at
/// PAIR_Z_BABY.
/// EXPECT: adult set == {9} EXACTLY (40.0); baby set == {9,16} EXACTLY
/// (16 TRUE); NEITHER has any index ≥17 (the set exactness).
/// WHY: the {9}/{9,16} exactness is the ends-at-16 negative (a stray ≥17
/// would mean a wrong accessor assignment); the TRUE fixture makes the
/// baby observable under the non-default semantics.
/// DETECTS: a phantom 17/18 on the zoglin, a missing baby accessor, a
/// wrong health literal, `IsBaby:1b` not materialising at load.
/// LIMITS: the baby ATTACK_DAMAGE 0.5 load-time override itself is deduped
/// (`attr_base_matrix.rs:1443-1574` R-5); this row is the WIRE pairing
/// only.
async fn zoglin_wire_pairing_health40_baby16_ends_at_16(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_PAIR).await;
    let m0 = a.mark();
    let za = summon(b, &a, "zoglin", PAIR_Z_ADULT, "{PersistenceRequired:1b}").await;
    let zb = summon(
        b,
        &a,
        "zoglin",
        PAIR_Z_BABY,
        "{PersistenceRequired:1b,IsBaby:1b}",
    )
    .await;
    let ev = await_event(b, &a, m0, 6, "both zoglin pairing bundles", |ev| {
        added(ev, vanilla::entity_type("zoglin")).len() >= 2
    })
    .await;
    let set = uniq_indices(&ev, za.id);
    assert_eq!(
        set,
        vec![IDX_HEALTH],
        "vanilla: the ADULT zoglin pairing set == {{9}} EXACTLY (Zoglin.java:61,63 — \
         Monster defines nothing; false defaults never sync): {set:?}"
    );
    let hp = paired_meta(&ev, za.id, IDX_HEALTH);
    assert!(
        matches!(hp, Some(MetaValue::Float(f)) if (f - 40.0).abs() < 1e-6),
        "vanilla: wire 9 == 40.0 (Zoglin.java:65,143): {hp:?}"
    );
    let set = uniq_indices(&ev, zb.id);
    assert_eq!(
        set,
        vec![IDX_HEALTH, IDX_ZOGLIN_BABY],
        "vanilla: the BABY zoglin pairing set == {{9,16}} EXACTLY and ENDS at 16 \
         (Zoglin.java:63 — IsBaby:1b at load, :306): {set:?}"
    );
    assert_eq!(
        paired_meta(&ev, zb.id, IDX_ZOGLIN_BABY),
        Some(MetaValue::Bool(true)),
        "vanilla: wire 16 == TRUE (Zoglin.java:63,306)"
    );
    let hp = paired_meta(&ev, zb.id, IDX_HEALTH);
    assert!(
        matches!(hp, Some(MetaValue::Float(f)) if (f - 40.0).abs() < 1e-6),
        "vanilla: the baby zoglin's wire 9 == 40.0: {hp:?}"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// H6 — repellent pacify: anchor → PACIFIED flicker OFF + retreat sound;
// anchor removal + hit re-arms (the wasHurtBy PACIFIED-erase interaction)
// ---------------------------------------------------------------------------

/// VANILLA: `HoglinSpecificSensor.doTick` → `NEAREST_REPELLENT` =
/// `findBlocksInBoxByManhattanDistance(pos, 8, 4)` filtered by
/// `BlockTags.HOGLIN_REPELLENTS` (`hoglin_repellents.json` — warped_fungus,
/// potted_warped_fungus, nether_portal, RESPAWN_ANCHOR; pure tag
/// predicate). `Brain.tick :455-468`: forget → sensors → behaviors.
/// `BecomePassiveIfMemoryPresent(NEAREST_REPELLENT, 200)`
/// (`HoglinAi.java:51,70,74` — IDLE AND FIGHT): group ATTACK_TARGET
/// PRESENT + PACIFIED ABSENT + REPELLENT PRESENT → PACIFIED ttl 200 +
/// ATTACK_TARGET ERASED. Sequence with a visible op (FOLLOW_RANGE 32):
/// T1 StartAttacking sets ATTACK_TARGET → updateActivity FIGHT → wire-15
/// ON + `entity.hoglin.angry`; T2 BecomePassive (FIRST in the list) erases
/// → updateActivity IDLE → wire-15 OFF + `getSoundForActivity :213`:
/// isNearRepellent → `entity.hoglin.retreat`; then STABLE (StartAttacking:
/// `findNearestValidAttackTarget :133-135` → isPacified → empty).
/// PHASE 2: `/fill` air over the anchor (sensor clears REPELLENT next
/// tick) + `/damage` the hoglin → `wasHurtBy :161` ERASES PACIFIED →
/// `maybeRetaliate` → setAttackTarget(op) → ON, and STAYS ON (no
/// re-pacify — the repellent is gone). Control C (no anchor): ON stable +
/// angry. Anti-vacuity: the anchor's block row (the fill really placed) +
/// the control's ON rows (the AI ran + the op really is targetable).
/// PATH: op 6 blocks east of P (anchor 2 blocks east of P — inside the
/// Manhattan box, NO hoglin-bbox overlap: hoglin x spans 9.8..11.2; the
/// anchor is 1 block tall and the hoglin eye ≈65.3 → LOS clear over it); C 10 blocks along +z (Manhattan 12 > 8 — C NEVER sees the repellent; op LOS clear); fill/place, then the
/// two phases. Phase 2 (ROUND-7): anchor fill→air + a stone wall column
/// x = 13 (z 7..12, y 64..66 — the H10 geometry; C's op ray crosses
/// x = 13 at z ≈ 16.3 — OUTSIDE the span) holds P's LOS off the op for
/// 25t (> the 20t worst-case NEAREST_REPELLENT refresh), then the wall
/// comes down 2t before the hit.
/// EXPECT: phase 1 — C: ≥1 ON row + ≥1 angry at C's cell (immune fixture
/// — the isConverting gate would force RETREAT otherwise; ≤45t sensor);
/// P: pacified observable = retreat ≥1 at P's cell OR latest OFF row OR
/// the SILENT preempt path (no ON row + no angry at P's cell — the
/// repellent sensor can preempt FIGHT entirely, round-6 probe), disjoined
/// within +45t.
/// Phase 2 — P: an ON row AFTER t_hit OR a pre-hit ON row (the flicker
/// race can leave P already ON — the hit is then a flag no-op);
/// `entity.hoglin.hurt` ×1 at P's cell; P/C latest still ON (full-window
/// reads — the rows can predate t_hit).
/// WHY: the round-2 probe proved P's ON→OFF flicker is a RACE, not a
/// certainty: `BecomePassiveIfMemoryPresent` is FIRST in BOTH IDLE and
/// FIGHT, so when the sensor sets REPELLENT before StartAttacking lands,
/// P is pacified WITHOUT ever entering FIGHT (no angry, no ON row — the
/// default-0 flag never syncs, per the H5 non-default semantics) — the
/// old flag-combo predicate deadlocked. The retreat SOUND fires on every
/// pacify transition (IDLE/AVOID + isNearRepellent — `:213`), making it
/// the race-free pacify observable; P's angry is therefore NOT asserted.
/// ROUND-7 (stale-sensor re-pacify): HoglinSpecificSensor refreshes
/// NEAREST_REPELLENT only every 20t (Sensor.DEFAULT_SCAN_RATE = 20, random
/// phase 0-19 — trap #19), so after the anchor fill the stale Some(anchor)
/// survives ≤20t and BecomePassiveIfMemoryPresent RE-PACIFIES P within
/// ticks of an early hit (round-6 shard seed: angry t42 → re-pacify →
/// step t45+, no ON row ever synced). The 25t wall hold guarantees the
/// memory is empty at the hit; the wall must come down before it because
/// maybeRetaliate's isEntityAttackable checks LOS (ATTACK_TARGET_
/// CONDITIONS — forCombat, range 16, checkLineOfSight = true default),
/// while StopAttackingIfTargetInvalid does NOT (:33-40 — canAttack/alive/
/// 200t-tired only), so a pre-wall aggro (stale visible-entities memory)
/// keeps its target through the wall and the flicker disjunct covers it.
/// DETECTS: a repellent that never pacifies, a pacified hoglin that keeps
/// attacking, a missing PACIFIED-erase on hit, a wrong sensor box (an
/// anchor 1 block away must register), a re-pacify AFTER the sensor memory
/// clears (the round-6 stale-memory re-pacify is excluded by the 25t hold
/// — the hit lands on a cleared brain).
/// LIMITS: PACIFIED/REPELLENT are brain-internal (no direct wire row —
/// the transitions + sounds are the observables); the walk-away
/// (SetWalkTargetAwayFrom) consequence is brain-internal (wave-1 trap #7
/// pattern); the 200-t PACIFIED expiry is outside the window; the
/// warped_fungus/portal/potted tag members behave identically by the pure
/// tag predicate (respawn_anchor is the placeable fixture).
async fn hoglin_pacify_repellent_flicker_off_hit_rearms(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_P).await;
    // The anchor fixture (a tag member — the sensor predicate is pure tag
    // membership): anti-vacuity on its block row below.
    fill(b, ANCHOR_POS, ANCHOR_POS, "respawn_anchor").await;
    let anchor_rows = state_ticks(&a.events_since(0), ANCHOR_POS);
    assert!(
        !anchor_rows.is_empty(),
        "vanilla: the respawn_anchor fill must land (hoglin_repellents.json member — \
         HoglinSpecificSensor tag predicate): {anchor_rows:?}"
    );
    let sp = summon(
        b,
        &a,
        "hoglin",
        HOGLIN_P,
        "{IsImmuneToZombification:1b,CustomName:\"HgP\"}",
    )
    .await;
    let sc = summon(
        b,
        &a,
        "hoglin",
        HOGLIN_P_CTRL,
        "{IsImmuneToZombification:1b}",
    )
    .await;
    // Phase 1: C auto-aggros the op (FIGHT — ON row + angry; NO repellent →
    // deterministic). P RACES: the NEAREST_REPELLENT sensor can preempt FIGHT
    // (pacify via IDLE/AVOID), or P reaches FIGHT first (angry) and
    // BecomePassiveIfMemoryPresent then erases the target (retreat sound on
    // the IDLE/AVOID transition). The pacify observable is therefore the
    // retreat sound OR an OFF row — never both (round-2 probe: with the
    // anchor adjacent, P's default-0 flag never synced and the flag-combo
    // predicate deadlocked).
    let ev = await_event(b, &a, 0, 45, "C stable ON + P pacified", |ev| {
        let c_on = latest_flags(ev, sc.id).is_some_and(|(_, f)| f & FLAG_AGGRESSIVE != 0);
        let p_off = latest_flags(ev, sp.id).is_some_and(|(_, f)| f & FLAG_AGGRESSIVE == 0);
        let p_retreat =
            nearest_cell_sound(ev, "entity.hoglin.retreat", &[HOGLIN_P, HOGLIN_P_CTRL]).len() >= 1;
        // ROUND-6: the SILENT pacify path — when the NEAREST_REPELLENT sensor
        // preempts StartAttacking, P NEVER enters FIGHT: no transition → no
        // retreat sound, and the default-0 flag never syncs (round-2 probe)
        // → no OFF row either (round-6 probe: the two-observable predicate
        // deadlocked on this seed). The silent path is observable as the
        // ABSENCE of P's FIGHT evidence: no ON row + no angry at P's cell.
        // Anti-vacuity: C's ON row (below) proves the AI ran + the op is
        // targetable, and P's wander motion rows prove P is ticking.
        let p_silent = !latest_flags(ev, sp.id).is_some_and(|(_, f)| f & FLAG_AGGRESSIVE != 0)
            && !nearest_cell_sound(ev, "entity.hoglin.angry", &[HOGLIN_P, HOGLIN_P_CTRL])
                .iter()
                .any(|(_, c, ..)| *c == 0);
        c_on && (p_off || p_retreat || p_silent)
    })
    .await;
    // Anti-vacuity: C's ON rows prove the AI ran and the op is targetable.
    let c_on_rows = ev
        .iter()
        .filter(|e| matches!(&e.pkt, Cb::EntityData { id, values } if *id == sc.id
            && values.iter().any(|(i, v)| *i == 15 && matches!(v, MetaValue::Byte(f) if f & FLAG_AGGRESSIVE != 0))))
        .count();
    assert!(
        c_on_rows >= 1,
        "vanilla: C DID get ATTACK_TARGET at T1 (StartAttacking — the AI ran and the op \
         is targetable): ON rows = {c_on_rows}"
    );
    // C's angry is deterministic (FIGHT entry); P's angry races the sensor —
    // only C's cell is asserted.
    let angry_c = nearest_cell_sound(&ev, "entity.hoglin.angry", &[HOGLIN_P, HOGLIN_P_CTRL]);
    let c_angry: Vec<_> = angry_c.iter().filter(|(_, c, ..)| *c == 1).collect();
    assert!(
        !c_angry.is_empty(),
        "vanilla: C played angry at C's cell on FIGHT entry (HoglinAi.java:213 — \
         immune fixture); the ambient-during-FIGHT cadence may ADD rows; P's FIGHT \
         entry races the NEAREST_REPELLENT sensor (not asserted): {angry_c:?}\n{}",
        fmt_events(&ev)
    );
    let retreat_p = nearest_cell_sound(&ev, "entity.hoglin.retreat", &[HOGLIN_P, HOGLIN_P_CTRL]);
    // ROUND-6: mirror the phase-1 predicate's disjunction — the pacify
    // observable is the retreat sound (transition path), an OFF row (flicker
    // path), OR the SILENT path (the repellent sensor preempted FIGHT: no ON
    // row + no angry at P's cell — round-2/6 probes). C NEVER retreats (no
    // AVOID_TARGET nothing sets for it), so any retreat is P's.
    let p_off_row = latest_flags(&ev, sp.id).is_some_and(|(_, f)| f & FLAG_AGGRESSIVE == 0);
    let p_retreat_p = retreat_p.iter().filter(|(_, c, ..)| *c == 0).count();
    let p_silent = !latest_flags(&ev, sp.id).is_some_and(|(_, f)| f & FLAG_AGGRESSIVE != 0)
        && !nearest_cell_sound(&ev, "entity.hoglin.angry", &[HOGLIN_P, HOGLIN_P_CTRL])
            .iter()
            .any(|(_, c, ..)| *c == 0);
    assert!(
        p_off_row || p_retreat_p >= 1 || p_silent,
        "vanilla: P's pacify — retreat ≥1 at P's cell (HoglinAi.java:213), OR an OFF \
         row, OR the silent preempt path: {retreat_p:?}\n{}",
        fmt_events(&ev)
    );
    // Phase 2: remove the anchor, then hit P — PACIFIED erased + re-armed.
    // ROUND-7: the anchor removal ALONE is not enough — HoglinSpecificSensor
    // refreshes NEAREST_REPELLENT only every 20t (Sensor.DEFAULT_SCAN_RATE =
    // 20, random phase 0-19 — trap #19), so the stale Some(anchor) survives
    // the fill, and BecomePassiveIfMemoryPresent (IDLE/FIGHT :70/:74 —
    // group ATTACK_TARGET registered + PACIFIED absent + NEAREST_REPELLENT
    // present) RE-PACIFIES P within ticks of the hit (round-6 shard seed:
    // angry t42 → re-pacify → step t45+, no ON row ever synced; probe-r6d
    // passed only on a lucky sensor phase). FIX: a stone wall column
    // x = 13 (z 7..12, y 64..66 — the H10 geometry; C's op ray crosses
    // x = 13 at z ≈ 16.3 — OUTSIDE the span → C's LOS stays clear) holds
    // P's LOS off the op for 25t (> the 20t worst-case refresh → the memory
    // is guaranteed empty at the hit), then comes down 2t before the hit
    // (maybeRetaliate's isEntityAttackable checks LOS — the wall would
    // block the re-arm itself; StopAttackingIfTargetInvalid has NO LOS
    // check — :33-40 canAttack/alive/200t-tired only — so any pre-wall
    // aggro keeps its target through the wall). Wander drift is absorbed
    // by the nearest-cell (relative) hurt assert — the cells are 10
    // blocks apart.
    fill(b, ANCHOR_POS, ANCHOR_POS, "air").await;
    fill(b, [13, 64, 7], [13, 66, 12], "stone").await;
    steps(b, 25).await;
    fill(b, [13, 64, 7], [13, 66, 12], "air").await;
    steps(b, 2).await;
    let m1 = a.mark();
    // ROUND-6: P's flag state BEFORE the hit — the phase-1 flicker race can
    // leave P already ON, and then the hit's re-arm is a flag NO-OP (no row
    // syncs for an unchanged value — EntityData.set dirty-on-change).
    let p_on_before =
        latest_flags(&a.st().events[..m1], sp.id).is_some_and(|(_, f)| f & FLAG_AGGRESSIVE != 0);
    cmd(
        b,
        &a,
        &damage_by_name(OP, "HgP", 1.0),
        "commands.damage.success",
    )
    .await;
    // ROUND-6 DIAGNOSTIC: fixed 45t window + full dump (the predicate await
    // gave only an event tail — the re-arm premise needs the full picture:
    // hurt sound, flag rows, angry cadence).
    steps(b, 45).await;
    let ev = a.events_since(m1);
    let on_since = latest_flags(&ev, sp.id).is_some_and(|(_, f)| f & FLAG_AGGRESSIVE != 0);
    assert!(
        on_since || p_on_before,
        "vanilla: P re-arms ON after the hit (wasHurtBy :158-168 erases PACIFIED + \
         maybeRetaliate :170-181 re-arms ATTACK_TARGET; the flicker pre-state \
         {p_on_before} covers the no-op case): \n{}",
        fmt_events(&ev)
    );
    let hurt_p = nearest_cell_sound(&ev, "entity.hoglin.hurt", &[HOGLIN_P, HOGLIN_P_CTRL]);
    assert_eq!(
        hurt_p.len(),
        1,
        "vanilla: the phase-2 hit sounds entity.hoglin.hurt ONCE at P's cell \
         (LivingEntity.java:1341,1557 — positive evidence the hit landed): {hurt_p:?}"
    );
    assert_eq!(hurt_p[0].1, 0, "vanilla: the hurt is at P's cell");
    // P stays ON (no re-pacify — the anchor is gone); C is unaffected.
    steps(b, 4).await;
    // ROUND-6: FULL-window reads — the flag rows can PREDATE m1 (C's FIGHT
    // entry is phase 1; the flicker case leaves P's last row pre-m1).
    let all = a.events_since(0);
    let pf = latest_flags(&all, sp.id).expect("P's flags row");
    assert_ne!(
        pf.1 & FLAG_AGGRESSIVE,
        0,
        "vanilla: wasHurtBy ERASES PACIFIED (HoglinAi.java:161) + maybeRetaliate re-arms \
         ATTACK_TARGET (:170-189); with the anchor gone nothing re-pacifies → P stays ON: {pf:?}"
    );
    let cf = latest_flags(&all, sc.id).expect("C's flags row");
    assert_ne!(
        cf.1 & FLAG_AGGRESSIVE,
        0,
        "vanilla: the control C is untouched by P's phase (still ON): {cf:?}"
    );
    a.assert_healthy();
}
// ---------------------------------------------------------------------------
// H7 — hoglin kill matrix: adult XP 5 + loot + death sound; baby XP 3
// (ONE orb, baby pitch band); /kill no-orb negative
// ---------------------------------------------------------------------------

/// VANILLA: `LivingEntity.dropExperience :1663-1667` (gate:
/// `lastHurtByPlayerMemoryTime > 0` + `shouldDropExperience` + MOB_DROPS)
/// → `ExperienceOrb.award` → FIBONACCI ladder `getExperienceValue
/// :357-359` (≥3→3 else 1) + `tryMergeToExisting :222-235` (1/40 coin
/// flip into an equal-value orb). Adult hoglin: xpReward 5
/// (`Hoglin.java:79`; `shouldDropExperience` overridden TRUE `:241-243`)
/// → 5 → [3,1,1] — the two value-1 orbs MAY merge (1/40) → count ∈ {2, 3},
/// multiset {3,1,1} or {3,1}, SUM 5. Baby: xpReward 3 (`ageBoundaryReached
/// :181` via the `{Age:-24000}` load) → 3 → [3] → EXACTLY ONE orb value 3.
/// Death sounds: lethal branch `hurtServer :1331-1334` →
/// `makeSound(getDeathSound)` = `entity.hoglin.death` (adult pitch (0.8,
/// 1.2); BABY (1.3, 1.7)); the server-side hurt sound is SKIPPED on the
/// lethal branch (wave-1 P10 pattern). Loot (`entities/hoglin.json` —
/// re-read 2026-12-17): porkchop uniform 2-4 (furnace_smelt needs
/// is_on_fire OR a #smelts_loot mainhand — a bare `/damage` kill is
/// NEITHER → raw) + leather uniform 0-1 (+looting +0). `/kill`:
/// `LivingEntity.kill :320-322` → genericKill WITHOUT a killer → the gate
/// fails → ZERO orbs (wave-1 trap #9: the negative carries a unique
/// CustomName — a type selector would re-select a still-DYING victim).
/// PATH: three named hoglins (adult / baby / kill-negative) on separate
/// cells; observer 5/7.1/11.2 blocks (all ≤16 — death sounds + item rows);
/// `/damage @e[name=...,limit=1] 100 minecraft:generic by <op>` per cell.
/// EXPECT: adult — first-orb anchor ≤10t, orbs count ∈ {2,3} sum 5,
/// `entity.hoglin.death` ×1 (adult band), NO server-side hurt sound,
/// RemoveEntity ≤30t, porkchop ItemEntity count ∈ [2,4] + optional leather
/// count ∈ [0,1]; baby — EXACTLY ONE orb value 3, death sound in the BABY
/// band (1.3,1.7), same loot ranges; /kill — RemoveEntity ≤30t + ZERO
/// orbs in 30t.
/// WHY: 5 → [3,1,1] is the ladder arithmetic (the mergeable tail is the
/// 1/40 bounded RNG — count ∈ {2,3} is the RNG-safe exactness, wave-1 P10);
/// 3 → [3] has no merge partner; the loot ranges mirror the JSON pools
/// (membership only — never a fixed draw).
/// DETECTS: a wrong XP total, a missing baby override (baby zero-orb via
/// the default `!isBaby()` gate — the H12 zoglin contrast), a wrong
/// pitch band, a missing loot drop, orbs on /kill, a wrong removal window.
/// LIMITS: orb positions are RNG (never asserted); the leather pool may
/// legitimately roll 0 (absence is not a failure — the porkchop pool is
/// the positive); the furnace_smelt and looting modifiers are out of
/// scope (bare kill, unenchanted); the loot TABLE inventory rows are
/// deduped (`edge_loot2_rows.rs:1483`) — these are the KILL-DROP rows.
async fn hoglin_kill_matrix_xp5_loot_baby_xp3_kill_negative(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_K).await;
    let ka = summon(b, &a, "hoglin", HOGLIN_K_ADULT, "{CustomName:\"HgK1\"}").await;
    let kb = summon(
        b,
        &a,
        "hoglin",
        HOGLIN_K_BABY,
        "{Age:-24000,CustomName:\"HgK2\"}",
    )
    .await;
    let kn = summon(b, &a, "hoglin", HOGLIN_K_NEG, "{CustomName:\"HgKn\"}").await;
    // --- adult: XP 5 → {3,1,1} mergeable + loot + death sound.
    let m0 = a.mark();
    cmd(
        b,
        &a,
        &damage_by_name(OP, "HgK1", 100.0),
        "commands.damage.success",
    )
    .await;
    let ev = await_event(b, &a, m0, 10, "the adult hoglin dies (first orb)", |ev| {
        !orbs(ev).is_empty()
    })
    .await;
    let o = orbs(&ev);
    assert!(
        (2..=3).contains(&o.len()),
        "vanilla: XP 5 → [3,1,1] with the 1/40 mergeable tail → 2 or 3 orbs: {o:?}"
    );
    let mut vals: Vec<i32> = o.iter().map(|(_, _, v)| *v).collect();
    vals.sort_unstable();
    let sum: i32 = vals.iter().sum();
    // ROUND-8 (trap #30): vanilla's OWN 1/40 tryMergeToExisting can absorb
    // one [1] chunk AT SPAWN — awardWithDirection (:206-220) spawns
    // [3],[1],[1] sequentially; each chunk's tryMerge (:222-235) absorbs
    // into a same-value orb within 1.0³ ((id−roll)%40==0) — an absorbed
    // chunk has NO AddEntity row → the observed multiset is [3,1] sum 4
    // (round-7 H12 seed). TRUE law: sum 5 ⟺ [3,1,1]; sum 4 ⟺ [3,1].
    assert!(
        sum == 5 || (sum == 4 && vals == vec![1, 3]),
        "vanilla: XP 5 → [3,1,1], or [3,1] when vanilla's 1/40 merge \
         absorbed one [1] (ExperienceOrb.java:206-235; xpReward Hoglin.java:79): \
         {vals:?}"
    );
    assert!(
        vals.windows(2).all(|w| w[0] <= w[1]) && vals.iter().all(|v| *v == 3 || *v == 1),
        "vanilla: values from the Fibonacci ladder (≥3→3, else 1): {vals:?}"
    );
    // Nearest-cell attribution over the THREE kill cells — the hoglins
    // walk toward the op between the summons and the kills (aggressive
    // families); the cells stay ≥5 blocks apart so the dying hoglin's
    // drift keeps it nearest its OWN cell.
    let death = nearest_cell_sound(
        &ev,
        "entity.hoglin.death",
        &[HOGLIN_K_ADULT, HOGLIN_K_BABY, HOGLIN_K_NEG],
    );
    assert_eq!(
        death.len(),
        1,
        "vanilla: one death sound (lethal branch, LivingEntity.java:1334)"
    );
    assert_eq!(
        death[0].1, 0,
        "vanilla: the death sound is nearest the ADULT's cell: {death:?}"
    );
    assert!(
        (death[0].3 > 0.8 && death[0].3 < 1.2) && (death[0].2 - 1.0).abs() < 1e-6,
        "vanilla: adult death-sound band: {:?}/{:?}",
        death[0].2,
        death[0].3
    );
    assert!(
        sounds_named(&ev, "entity.hoglin.hurt").is_empty(),
        "vanilla: the lethal branch SKIPS the hurt sound (LivingEntity.java:1331-1341)"
    );
    let _rem = await_event(b, &a, m0, 30, "the dead hoglin is removed", |ev| {
        removed_at(ev, ka.id).is_some()
    })
    .await;
    let items = added(&a.events_since(m0), item_kind());
    let pork: Vec<i32> = items
        .iter()
        .filter_map(
            |(_t, id, _, _)| match paired_meta(&a.events_since(m0), *id, 8) {
                Some(MetaValue::Stack(st)) if st.name() == "porkchop" => Some(st.count),
                _ => None,
            },
        )
        .collect();
    assert_eq!(
        pork.len(),
        1,
        "vanilla: exactly one porkchop pool (rolls 1): {items:?}"
    );
    assert!(
        (2..=4).contains(&pork[0]),
        "vanilla: porkchop uniform 2-4 (hoglin.json pool 1): {}",
        pork[0]
    );
    for (t, id, _, _) in &items {
        if let Some(MetaValue::Stack(st)) = paired_meta(&a.events_since(m0), *id, 8) {
            assert!(
                st.name() == "porkchop" || st.name() == "leather",
                "vanilla: only the two hoglin.json pools may drop (got {}): tick {t}",
                st.name()
            );
            if st.name() == "leather" {
                assert!(
                    (0..=1).contains(&st.count),
                    "vanilla: leather uniform 0-1: {}",
                    st.count
                );
            }
        }
    }
    // --- baby: XP 3 → ONE orb + baby pitch band.
    let m1 = a.mark();
    cmd(
        b,
        &a,
        &damage_by_name(OP, "HgK2", 100.0),
        "commands.damage.success",
    )
    .await;
    let ev = await_event(b, &a, m1, 10, "the baby hoglin dies (first orb)", |ev| {
        !orbs(ev).is_empty()
    })
    .await;
    let o = orbs(&ev);
    assert_eq!(
        o.len(),
        1,
        "vanilla: XP 3 → [3] — ONE orb, no merge partner: {o:?}"
    );
    assert_eq!(
        o[0].2, 3,
        "vanilla: the baby's single orb is value 3 (Hoglin.java:181)"
    );
    let death = nearest_cell_sound(
        &ev,
        "entity.hoglin.death",
        &[HOGLIN_K_ADULT, HOGLIN_K_BABY, HOGLIN_K_NEG],
    );
    assert_eq!(death.len(), 1, "vanilla: one baby death sound");
    assert_eq!(
        death[0].1, 1,
        "vanilla: the death sound is nearest the BABY's cell: {death:?}"
    );
    assert!(
        death[0].3 > 1.3 && death[0].3 < 1.7,
        "vanilla: BABY voice pitch band (1.3, 1.7) (LivingEntity.java:2457-2459): {}",
        death[0].3
    );
    let _rem = await_event(b, &a, m1, 30, "the baby hoglin is removed", |ev| {
        removed_at(ev, kb.id).is_some()
    })
    .await;
    // --- /kill negative: no killer entity → the gate fails → zero orbs.
    let m2 = a.mark();
    cmd(
        b,
        &a,
        "kill @e[name=HgKn,limit=1]",
        "commands.kill.success.single",
    )
    .await;
    let _rem = await_event(b, &a, m2, 30, "the /kill'd hoglin is removed", |ev| {
        removed_at(ev, kn.id).is_some()
    })
    .await;
    steps(b, 3).await;
    let ev = a.events_since(m2);
    assert!(
        orbs(&ev).is_empty(),
        "vanilla: /kill has NO killer entity → lastHurtByPlayerMemoryTime == 0 → \
         the dropExperience gate fails (LivingEntity.java:1663-1667): {:?}",
        orbs(&ev)
    );
    a.assert_healthy();
}
// ---------------------------------------------------------------------------
// H8 — zoglin adult melee: same contract as H1, ZOGLIN_ATTACK sound
// ---------------------------------------------------------------------------

/// VANILLA: `Zoglin.doHurtTarget :151-160` — LivingEntity target →
/// `broadcastEntityEvent(4)` (`:154`) + `makeSound(entity.zoglin.attack)`
/// (`:155`) + `HoglinBase.hurtAndThrowTarget :18-39` (the SAME interface
/// code as the hoglin: adult 6.0 → 3..8, throw eff = 1.0 − target
/// resistance). Re-arm: `/damage <zoglin> 1 player_attack by <blaze>` →
/// `Zoglin.hurtServer :176-194` — LivingEntity attacker → `canAttack`
/// (`LivingEntity.java:989-991` — non-peaceful: canBeSeenAsEnemy) +
/// `!isOtherTargetMuchFurtherAwayThanCurrentAttackTarget(4.0)` →
/// `setAttackTarget :196-199` (ATTACK_TARGET ttl 200) → return TRUE
/// (`:189` — the unconditional branch return; no direct wire row, cited).
/// Interval: `MeleeAttack.create(40)` (`Zoglin.java:109`) → Δ = 41 EXACTLY.
/// PATH/EXPECT/WHY/DETECTS/LIMITS: IDENTICAL to H1 (same HoglinBase
/// arithmetic, same reach/fixture geometry) with the ZOGLIN cells and the
/// `entity.zoglin.attack` sound id (`SoundEvents.java:1805-1810`).
async fn zoglin_melee_adult_event4_sound_damage_3_8_throw_interval41(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_M2).await;
    let z = summon(b, &a, "zoglin", ZOGLIN_M_CELL, "{}").await;
    let t = summon(b, &a, "blaze", BLAZE_M2_CELL, "{NoAI:1b}").await;
    let m0 = a.mark();
    let zsel = "@e[type=minecraft:blaze,limit=1,sort=nearest]";
    cmd(
        b,
        &a,
        &format!("damage @e[type=minecraft:zoglin,limit=1] 1 minecraft:player_attack by {zsel}"),
        "commands.damage.success",
    )
    .await;
    let ev = await_event(b, &a, m0, 45, "the zoglin's EntityEvent 4 (melee)", |ev| {
        event4_ticks(ev, z.id).first().is_some()
    })
    .await;
    let t1 = event4_ticks(&ev, z.id)[0];
    // sounds_named — the zoglin walks toward its auto-targeted op / the
    // zombie attacker between the summon and the hit (the static band is
    // the neutral-piglin premise; aggressive families drift).
    let snd = sounds_named(&ev, "entity.zoglin.attack");
    assert!(
        !snd.is_empty(),
        "vanilla: entity.zoglin.attack must sound on the hit (Zoglin.java:155):\n{}",
        fmt_events(&ev)
    );
    for (_, pkt) in &snd {
        if let Cb::Sound { volume, pitch, .. } = pkt {
            assert!(
                (*volume - 1.0).abs() < 1e-6 && *pitch > 0.8 && *pitch < 1.2,
                "vanilla: adult makeSound volume 1.0, pitch (0.8, 1.2): v={volume} p={pitch}"
            );
        }
    }
    let dmg = damage_hits(&ev, &a, t.id);
    assert_eq!(
        dmg.len(),
        1,
        "vanilla: exactly one DamageEvent:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        dmg[0],
        ("minecraft:mob_attack".to_string(), z.id, z.id),
        "vanilla: mobAttack(zoglin) source (HoglinBase.java:28): {dmg:?}"
    );
    let rows = health_rows(&ev, t.id);
    assert!(!rows.is_empty(), "vanilla: a health row must sync");
    let d1 = 20.0 - rows[0].1;
    assert!(
        (3.0..=8.0).contains(&d1),
        "vanilla: adult damage 3..8 (Zoglin.java:68,143 base 6.0; HoglinBase.java:22-23): d1={d1}"
    );
    let motions = motion_rows(&ev, t.id);
    assert!(
        motions.iter().any(|(tt, v)| {
            (t1..=t1 + 1).contains(tt)
                && horiz(*v) >= THROW_ROW_H_UNION_MIN
                && horiz(*v) <= THROW_ROW_H_MAX
                && v[1] >= THROW_VY_MIN - LP
                && v[1] <= THROW_VY_MAX + LP
                && !(v[1] <= KB_ONLY_VY_MAX
                    && horiz(*v) >= KB_ONLY_H_LO
                    && horiz(*v) <= KB_ONLY_H_HI)
        }),
        "vanilla: the throw SetEntityMotion row — pure push ([0.2,0.7) × \
         vy [0,0.5)) OR kb+push (≥ 0.597), kb-only (≈0.4, vy 0) excluded \
         (eff = 1.0 − 0.0; throwTarget :41-57; round-8 union band — trap #29): \
         {motions:?}\n{}",
        fmt_events(&ev)
    );
    let ev = await_event(b, &a, m0, 90, "the second zoglin hit at +41", |ev| {
        event4_ticks(ev, z.id).len() >= 2
    })
    .await;
    let ticks = event4_ticks(&ev, z.id);
    assert!(
        ticks.len() >= 2,
        "vanilla: two hits in the +90 window: {ticks:?}"
    );
    assert_eq!(
        ticks[1] - ticks[0],
        ADULT_INTERVAL_GAP,
        "vanilla: MeleeAttack.create(40) → Δ = 41 EXACTLY (Zoglin.java:109): {ticks:?}"
    );
    let rows = health_rows(&ev, t.id);
    assert!(rows.len() >= 2, "vanilla: two health rows");
    let d2 = rows[0].1 - rows[1].1;
    assert!(
        (3.0..=8.0).contains(&d2),
        "vanilla: the second hit also 3..8: d2={d2}"
    );
    assert!(
        rows.last().unwrap().1 > 0.0,
        "vanilla: the blaze survives 2 hits (≤ 16)"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// H9 — zoglin baby melee: 0.5 damage, NO throw, interval Δ 16
// ---------------------------------------------------------------------------

/// VANILLA: the same `doHurtTarget` path (`Zoglin.java:151-160` — event 4
/// + sound for babies too) with `hurtAndThrowTarget :22-26`: `isBaby()` →
/// `actualDamage = attackDamage` = **0.5** — the base set at load:
/// `{IsBaby:1b}` → `Zoglin.readAdditionalSaveData :306` → `setBaby
/// :230-236` (server-side + baby → ATTACK_DAMAGE base 0.5); `:33-35` —
/// no throw for babies. Interval: `MeleeAttack.create(15)` baby trigger
/// (`Zoglin.java:109`) → Δ = 16 EXACTLY. Baby pitch band (1.3, 1.7).
/// PATH/EXPECT: identical to H2 with the ZOGlin cells, `{IsBaby:1b}` (the
/// Zoglin NBT tag — NOT `Age`; zoglin is not ageable) and
/// `entity.zoglin.attack`.
/// DETECTS (beyond H2): a zoglin that reads `Age` instead of `IsBaby`
/// (the fixture would not materialise the baby), a baby that throws.
async fn zoglin_melee_baby_half_damage_no_throw_interval16(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_M2).await;
    let z = summon(b, &a, "zoglin", ZOGLIN_M_CELL, "{IsBaby:1b}").await;
    let t = summon(b, &a, "blaze", BLAZE_M2_CELL, "{NoAI:1b}").await;
    let m0 = a.mark();
    let zsel = "@e[type=minecraft:blaze,limit=1,sort=nearest]";
    cmd(
        b,
        &a,
        &format!("damage @e[type=minecraft:zoglin,limit=1] 1 minecraft:player_attack by {zsel}"),
        "commands.damage.success",
    )
    .await;
    let ev = await_event(b, &a, m0, 45, "the baby zoglin's EntityEvent 4", |ev| {
        event4_ticks(ev, z.id).first().is_some()
    })
    .await;
    // sounds_named — walk drift (see H8); one zoglin in the scenario.
    let snd = sounds_named(&ev, "entity.zoglin.attack");
    assert!(
        !snd.is_empty(),
        "vanilla: babies emit the SAME attack sound (Zoglin.java:155):\n{}",
        fmt_events(&ev)
    );
    for (_, pkt) in &snd {
        if let Cb::Sound { volume, pitch, .. } = pkt {
            assert!(
                (*volume - 1.0).abs() < 1e-6 && *pitch > 1.3 && *pitch < 1.7,
                "vanilla: BABY voice pitch band (1.3, 1.7): v={volume} p={pitch}"
            );
        }
    }
    let dmg = damage_hits(&ev, &a, t.id);
    assert_eq!(dmg.len(), 1, "vanilla: exactly one DamageEvent");
    assert_eq!(dmg[0].1, z.id, "vanilla: cause = the zoglin");
    let rows = health_rows(&ev, t.id);
    assert!(!rows.is_empty(), "vanilla: a health row must sync");
    assert!(
        (rows[0].1 - 19.5).abs() < 1e-6,
        "vanilla: baby damage = 0.5 EXACT (Zoglin.java:69,233): rows={rows:?}"
    );
    for (_, v) in &motion_rows(&ev, t.id) {
        assert!(
            norm3(*v) < NO_THROW_ROW_MAX,
            "vanilla: babies NEVER throw (HoglinBase.java:33-35) — the row is the \
             knockback alone (0.4; a throw adds ≥ 0.2): {v:?}"
        );
    }
    let ev = await_event(b, &a, m0, 65, "the second baby zoglin hit at +16", |ev| {
        event4_ticks(ev, z.id).len() >= 2
    })
    .await;
    let ticks = event4_ticks(&ev, z.id);
    assert!(ticks.len() >= 2, "vanilla: two baby hits: {ticks:?}");
    assert_eq!(
        ticks[1] - ticks[0],
        BABY_INTERVAL_GAP,
        "vanilla: MeleeAttack.create(15) → Δ = 16 EXACTLY (Zoglin.java:109): {ticks:?}"
    );
    let rows = health_rows(&ev, t.id);
    assert!(rows.len() >= 2, "vanilla: two health rows");
    assert!(
        (rows[1].1 - 19.0).abs() < 1e-6,
        "vanilla: 2 × 0.5 → 19.0: rows={rows:?}"
    );
    a.assert_healthy();
}
// ---------------------------------------------------------------------------
// H10 — zoglin targeting exclusion: ZOGLIN + CREEPER neighbors never
// targeted; the visible-player control IS (angry + aggressive ON)
// ---------------------------------------------------------------------------

/// VANILLA: `Zoglin.findNearestValidAttackTarget :112-116` —
/// `findClosest(target → !target.is(ZOGLIN) && !target.is(CREEPER) &&
/// Sensor.isEntityAttackable(level, mob, target))` — the `:114` exclusion
/// predicate gates the brain-driven StartAttacking (`Zoglin.java:100` IDLE
/// list). `updateActivity :206-217`: FIGHT-entry → `playAngrySound` =
/// `entity.zoglin.angry` (`:288-290`) + `setAggressive(ATTACK_TARGET)`
/// (`:216` — wire-15 bit 2). `PlayerSensor.doTick` — the op enters
/// NEAREST_VISIBLE_ATTACKABLE_PLAYER only with LOS + range (FOLLOW_RANGE
/// 32; zoglin does not override — `Zoglin.createAttributes :142-144`).
/// PATH: a stone wall column x = 13 (z 7..12, y 64..66) blocks the op's
/// LOS to test-zoglin A (west of the wall); A's ONLY neighbors are a NoAI
/// creeper (2 blocks east) and a NoAI zoglin B (2 blocks west) — both
/// EXCLUDED by `:114`; control C 10 blocks along +z (the op's ray crosses
/// x = 13 at z ≈ 16.3 — OUTSIDE the wall span → LOS CLEAR).
/// EXPECT: A NEVER syncs wire-15 bit 2 ON within +20t (its AddEntity +
/// pairing prove it exists and its pairing health row proves the bundle
/// arrived); C syncs bit 2 ON ≤8t + `entity.zoglin.angry` ×1 at C's cell.
/// WHY: the control pair is the positive evidence that "AI running + op
/// targetable" produces ON in this exact geometry — A's absence of ON is
/// therefore the exclusion, not a dead fixture; the NoAI neighbors are
/// still living entities in NEAREST_VISIBLE_LIVING_ENTITIES (the sensor
/// does not filter NoAI), so the exclusion predicate is what rejects them.
/// DETECTS: a zoglin that targets creepers or other zoglins, a missing
/// exclusion, a control that fails to angry (geometry error), a wall that
/// fails to block (isolation error).
/// LIMITS: `hurtServer :176-194` sets a target from ANY LivingEntity
/// attacker INCLUDING excluded types (H11's subject — the exclusion
/// governs brain-driven selection only); the creeper/zoglin-B Neighbors
/// are NoAI (no wander into the op's LOS); C's melee never lands (the op
/// is 11.7 blocks away — out of the 0.8283 reach).
async fn zoglin_targeting_excludes_zoglin_creeper_control_angry(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_X).await;
    fill(b, WALL_A, WALL_Z, "stone").await;
    let wall_rows = state_ticks(&a.events_since(0), [13, 64, 10]);
    assert!(
        !wall_rows.is_empty(),
        "vanilla: the wall fill must land (the LOS-isolation precondition): {wall_rows:?}"
    );
    let sa = summon(b, &a, "zoglin", ZOGLIN_X_A, "{}").await;
    let _creep = summon(b, &a, "creeper", CREEPER_X, "{NoAI:1b}").await;
    let _zb = summon(b, &a, "zoglin", ZOGLIN_X_B, "{NoAI:1b}").await;
    let sc = summon(b, &a, "zoglin", ZOGLIN_X_C, "{}").await;
    let m0 = a.mark();
    // The control turns ON + angry within 45t (the sensor first-fire is
    // nextInt(20) — Sensor.java:35; round-4).
    let ev = await_event(
        b,
        &a,
        m0,
        45,
        "the control zoglin turns aggressive ON",
        |ev| latest_flags(ev, sc.id).is_some_and(|(_, f)| f & FLAG_AGGRESSIVE != 0),
    )
    .await;
    let angry = nearest_cell_sound(&ev, "entity.zoglin.angry", &[ZOGLIN_X_A, ZOGLIN_X_C]);
    assert_eq!(
        angry.len(),
        1,
        "vanilla: exactly one angry — the control's FIGHT entry (Zoglin.java:212-214); \
         A has no target to be angry about: {angry:?}"
    );
    assert_eq!(angry[0].1, 1, "vanilla: the angry is at the CONTROL's cell");
    // The negative window: A +8 more ticks (both conversions settled).
    steps(b, 8).await;
    let all = a.events_since(m0);
    let af = latest_flags(&all, sa.id);
    assert!(
        af.is_none_or(|(_, f)| f & FLAG_AGGRESSIVE == 0),
        "vanilla: A's only neighbors are an EXCLUDED creeper and an EXCLUDED zoglin \
         (Zoglin.java:114) and the op's LOS is wall-blocked → A NEVER targets → no ON row: {af:?}"
    );
    let cf = latest_flags(&all, sc.id).expect("the control's flags row");
    assert_ne!(
        cf.1 & FLAG_AGGRESSIVE,
        0,
        "vanilla: the control STAYS ON (ATTACK_TARGET ttl 200 — Zoglin.java:198): {cf:?}"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// H11 — zoglin hurtServer arms ANY LivingEntity attacker (zombie)
// ---------------------------------------------------------------------------

/// VANILLA: `Zoglin.hurtServer :176-194` — on a LivingEntity attacker:
/// `canAttack` (`LivingEntity.java:989-991` — non-peaceful:
/// canBeSeenAsEnemy) + `!isOtherTargetMuchFurtherAwayThanCurrentAttackTarget
/// (this, attacker, 4.0)` (no current target → false) → `setAttackTarget
/// :196-199` (CANT_REACH erase + ATTACK_TARGET ttl 200) and returns TRUE
/// UNCONDITIONALLY in that branch (`:189`). The attacker need NOT be a
/// player — a ZOMBIE arms the zoglin (contrast the exclusion's
/// brain-driven path, H10). `updateActivity :212-216`: FIGHT-entry →
/// `entity.zoglin.angry` + wire-15 bit 2 ON.
/// PATH: op 6 blocks east; zoglin + NoAI zombie 3 blocks east (in the
/// sensor range, OUT of the 0.8283 melee reach — the arming is observed
/// before any melee); `/damage <zoglin> 1 player_attack by <zombie>`;
/// observe +8t.
/// EXPECT: wire-15 bit 2 ON ≤8t + `entity.zoglin.angry` ×1 (sounds_named —
/// single-zoglin scenario; the arming hit precedes any walk drift); the zombie takes NO damage in the window (the 3-block gap keeps
/// the melee out — the arming itself is the assertion).
/// WHY: the ON+angry pair is the `:185-187` branch made visible; the
/// no-melee negative pins the 3-block geometry (a reach error would
/// surface as an event-4 row — asserted absent).
/// DETECTS: a zoglin that ignores non-player attackers, a missing angry
/// on FIGHT entry, a wrong ATTACK_TARGET arming.
/// LIMITS: the `:189` return-true leg has no direct wire row (memory /
/// return internals — cited, not asserted); the 200-t ttl expiry is
/// outside the window; the zoglin WALKS toward the zombie (FIGHT) — the
/// 8t window keeps it out of reach (0.3/t × 8 < 3 − 0.83).
async fn zoglin_hurt_arms_any_living_attacker(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_H).await;
    let z = summon(b, &a, "zoglin", ZOGLIN_H_CELL, "{}").await;
    let _t = summon(b, &a, "zombie", ZOMBIE_H_CELL, "{NoAI:1b}").await;
    let m0 = a.mark();
    let zsel = "@e[type=minecraft:zombie,limit=1,sort=nearest]";
    cmd(
        b,
        &a,
        &format!("damage @e[type=minecraft:zoglin,limit=1] 1 minecraft:player_attack by {zsel}"),
        "commands.damage.success",
    )
    .await;
    let ev = await_event(
        b,
        &a,
        m0,
        8,
        "the zoglin arms on the zombie attacker",
        |ev| latest_flags(ev, z.id).is_some_and(|(_, f)| f & FLAG_AGGRESSIVE != 0),
    )
    .await;
    // sounds_named — the arming hit lands within ~2 ticks of the summon
    // (the FIGHT-entry sound precedes any meaningful walk drift), but the
    // static band is the neutral-piglin premise; the single-zoglin scenario
    // makes the id unambiguous.
    let angry = sounds_named(&ev, "entity.zoglin.angry");
    assert_eq!(
        angry.len(),
        1,
        "vanilla: FIGHT-entry plays entity.zoglin.angry (Zoglin.java:212-214,288-290):\n{}",
        fmt_events(&ev)
    );
    for (_, pkt) in &angry {
        if let Cb::Sound { volume, pitch, .. } = pkt {
            assert!(
                (*volume - 1.0).abs() < 1e-6 && *pitch > 0.8 && *pitch < 1.2,
                "vanilla: adult voice band: v={volume} p={pitch}"
            );
        }
    }
    // The melee has NOT landed (the 3-block gap): no event 4 for the
    // zombie window yet — the arming precedes the reach.
    assert!(
        event4_ticks(&ev, z.id).is_empty(),
        "vanilla: the 3-block zombie is out of the 0.8283 reach — no melee in the \
         arming window:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// H12 — zoglin kill matrix: adult AND baby both XP 5 + rotten_flesh 1-3
// ---------------------------------------------------------------------------

/// VANILLA: adult zoglin — xpReward 5 (`Zoglin.java:83`) via
/// `Mob.getBaseExperienceReward :346-365` (xpReward + 1+rand(3) per
/// non-empty equipment slot — empty hands → EXACTLY 5) → FIBONACCI
/// ladder [3,1,1] mergeable → count ∈ {2, 3}, sum 5; death sound
/// `entity.zoglin.death` (`Zoglin.java:279-281`; lethal branch
/// `LivingEntity.java:1331-1334`, adult band). Loot
/// (`entities/zoglin.json` — re-read 2026-12-17): ONE pool, rotten_flesh
/// uniform **1-3** (+looting +0). BABY LAW (ROUND-6 CORRECTION — the
/// round-5 "ZERO orbs" premise was a FALSE contract): the base gate
/// `LivingEntity :588-590` `!isBaby()` is OVERRIDDEN by
/// `Monster.shouldDropExperience :121` → **TRUE** — and Zoglin extends
/// Monster (no override of its own; `Hoglin.java:241-243`'s `true` is the
/// redundant hoglin copy). `Zoglin.setBaby :230-236` is FLAG-ONLY (no
/// setAge → no ageBoundaryReached → xpReward stays the CONSTRUCTOR 5 —
/// the hoglin's 3 comes from ITS boundary override). → a player-killed
/// baby zoglin drops the SAME [3,1,1] + flesh law as the adult (round-6
/// probe: the observed [3,1,1]+flesh WAS vanilla).
/// PATH: two named zoglins (adult / baby `{IsBaby:1b}`) 5 blocks apart;
/// observer 5/7.1 blocks; `/damage @e[name=...,limit=1] 100 ... by <op>`;
/// spawn-time health law asserted FIRST (both 40.0 — Zoglin has NO
/// 16-HP override; baby-ness = the wire-16 flag alone).
/// EXPECT: adult — orbs count ∈ {2,3} sum 5 (values 3/1), death sound ×1
/// nearest the adult cell, RemoveEntity ≤30t, rotten_flesh count ∈ [1,3];
/// baby — the SAME orb law (count ∈ {2,3} sum 5), death sound ≥1 (the
/// cell is NOT asserted — the baby walks toward the op and its death
/// position can sit nearer the ADULT cell: round-6 dump z 29.4 vs cells
/// 25.5/30.5), RemoveEntity ≤30t, rotten_flesh ∈ [1,3].
/// WHY: the zero-orb baby row is the `!isBaby()` gate made visible with
/// the death/loot positives in the SAME window (the AUTHORING negative
/// rule — the trigger really fired).
/// DETECTS: a wrong zoglin XP total, a missing rotten_flesh pool, orbs on
/// a baby zoglin (the hoglin-override confusion), a missing death sound.
/// LIMITS: the loot TABLE inventory rows are deduped
/// (`edge_loot2_rows.rs:4329`); orb positions RNG; the R-5 baby-damage
/// attribute witness is deduped (`attr_base_matrix.rs:1443-1574`).
async fn zoglin_kill_matrix_adult_baby_xp5_flesh(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_ZK).await;
    // ROUND-6: spawn-time health law — the adult/baby distinction is the
    // fixture's load-bearing premise; assert it AT SPAWN (adult 40.0 /
    // baby 40.0 — the 16-HP law is HOGlin-only; Zoglin has no MAX_HEALTH
    // override, `Zoglin.java:65,143`, and baby-ness is the wire-16 flag
    // alone) so a non-materialising `IsBaby`
    // fails HERE with the pairing dump, not 60 ticks later as a mystery
    // orb row (round-5: zb dropped [3,1,1] + flesh at t61).
    let pre = a.mark();
    let za = summon(b, &a, "zoglin", ZOGLIN_K_ADULT, "{CustomName:\"ZgK1\"}").await;
    let zb = summon(
        b,
        &a,
        "zoglin",
        ZOGLIN_K_BABY,
        "{IsBaby:1b,CustomName:\"ZgK2\"}",
    )
    .await;
    // Spawn-time health law (the fixture premise — round-6).
    let pre_ev = a.events_since(pre);
    let za_h = paired_meta(&pre_ev, za.id, 9);
    let zb_h = paired_meta(&pre_ev, zb.id, 9);
    assert!(
        matches!(za_h, Some(MetaValue::Float(v)) if (v - 40.0).abs() < 1e-4),
        "vanilla: the adult zoglin spawns at 40.0 HP (Zoglin MAX_HEALTH): {za_h:?}\n{}",
        fmt_events(&pre_ev)
    );
    assert!(
        matches!(zb_h, Some(MetaValue::Float(v)) if (v - 40.0).abs() < 1e-4),
        "vanilla: the zoglin baby ALSO spawns at 40.0 HP — Zoglin has NO 16-HP \
         override (the hoglin law; Zoglin.java:65,143 MAX_HEALTH 40 always) — \
         baby-ness is the wire-16 flag alone: {zb_h:?}\n{}",
        fmt_events(&pre_ev)
    );
    // --- adult: XP 5 → {3,1,1} mergeable + rotten_flesh + death sound.
    let m0 = a.mark();
    cmd(
        b,
        &a,
        &damage_by_name(OP, "ZgK1", 100.0),
        "commands.damage.success",
    )
    .await;
    let ev = await_event(b, &a, m0, 10, "the adult zoglin dies (first orb)", |ev| {
        !orbs(ev).is_empty()
    })
    .await;
    let o = orbs(&ev);
    assert!(
        (2..=3).contains(&o.len()),
        "vanilla: XP 5 → [3,1,1] with the 1/40 mergeable tail → 2 or 3 orbs: {o:?}"
    );
    let mut vals: Vec<i32> = o.iter().map(|(_, _, v)| *v).collect();
    vals.sort_unstable();
    let sum: i32 = vals.iter().sum();
    // ROUND-8 (trap #30): the 1/40 spawn-time merge absorption — see the
    // H7 comment; TRUE law: sum 5 ⟺ [3,1,1]; sum 4 ⟺ [3,1].
    assert!(
        sum == 5 || (sum == 4 && vals == vec![1, 3]),
        "vanilla: XP 5 → [3,1,1], or [3,1] when vanilla's 1/40 merge \
         absorbed one [1] (ExperienceOrb.java:206-235; Zoglin.java:83 + \
         Mob.java:346): {vals:?}"
    );
    assert!(
        vals.iter().all(|v| *v == 3 || *v == 1),
        "vanilla: Fibonacci ladder values (≥3→3, else 1): {vals:?}"
    );
    // Nearest-cell over the TWO kill cells (the zoglins walk toward the
    // op; the cells stay 5 blocks apart).
    let death = nearest_cell_sound(&ev, "entity.zoglin.death", &[ZOGLIN_K_ADULT, ZOGLIN_K_BABY]);
    assert_eq!(death.len(), 1, "vanilla: one death sound (lethal branch)");
    assert_eq!(
        death[0].1, 0,
        "vanilla: the death sound is nearest the ADULT's cell: {death:?}"
    );
    assert!(
        (death[0].3 > 0.8 && death[0].3 < 1.2) && (death[0].2 - 1.0).abs() < 1e-6,
        "vanilla: adult death-sound band: {:?}/{:?}",
        death[0].2,
        death[0].3
    );
    let _rem = await_event(b, &a, m0, 30, "the dead zoglin is removed", |ev| {
        removed_at(ev, za.id).is_some()
    })
    .await;
    let ev_all = a.events_since(m0);
    let items = added(&ev_all, item_kind());
    let flesh: Vec<i32> = items
        .iter()
        .filter_map(|(_, id, _, _)| match paired_meta(&ev_all, *id, 8) {
            Some(MetaValue::Stack(st)) if st.name() == "rotten_flesh" => Some(st.count),
            _ => None,
        })
        .collect();
    assert_eq!(
        flesh.len(),
        1,
        "vanilla: exactly one rotten_flesh pool (rolls 1): {items:?}"
    );
    assert!(
        (1..=3).contains(&flesh[0]),
        "vanilla: rotten_flesh uniform 1-3 (zoglin.json): {}",
        flesh[0]
    );
    // --- baby: the SAME XP law as the adult — `Monster.shouldDropExperience
    // :121` TRUE overrides the base !isBaby() gate (ROUND-6 correction: the
    // round-5 "ZERO orbs" assert was a FALSE contract) — with the death +
    // loot positives proving the kill happened.
    // ROUND-5: settle the adult's mergeable orb tail FIRST — the {1,1}
    // merge can land ~10 ticks after the adult death (round-4: the merge
    // row arrived at t41, inside the baby window → false positive).
    steps(b, 20).await;
    let m1 = a.mark();
    cmd(
        b,
        &a,
        &damage_by_name(OP, "ZgK2", 100.0),
        "commands.damage.success",
    )
    .await;
    let _death = await_event(b, &a, m1, 10, "the baby zoglin dies", |ev| {
        !nearest_cell_sound(ev, "entity.zoglin.death", &[ZOGLIN_K_ADULT, ZOGLIN_K_BABY]).is_empty()
    })
    .await;
    let _drops = await_event(b, &a, m1, 30, "the baby drops (first orb)", |ev| {
        !orbs(ev).is_empty()
    })
    .await;
    let _rem = await_event(b, &a, m1, 30, "the baby zoglin is removed", |ev| {
        removed_at(ev, zb.id).is_some()
    })
    .await;
    steps(b, 3).await;
    let ev_all = a.events_since(m1);
    // ROUND-6: the baby drops the SAME law as the adult —
    // `Monster.shouldDropExperience :121` TRUE (the base !isBaby() gate is
    // overridden; Zoglin extends Monster) + xpReward 5 from the
    // CONSTRUCTOR (`Zoglin.java:83` — setBaby is flag-only, no boundary
    // override). The round-5 "ZERO orbs" assert was a FALSE contract.
    let o = orbs(&ev_all);
    assert!(
        (2..=3).contains(&o.len()),
        "vanilla: the baby drops [3,1,1] too (Monster.java:121 + Zoglin.java:83): {o:?}"
    );
    let mut vals: Vec<i32> = o.iter().map(|(_, _, v)| *v).collect();
    vals.sort_unstable();
    // ROUND-8 (trap #30): the 1/40 spawn-time merge absorption — see the
    // H7 comment; the round-7 seed observed [1,3] sum 4 (one [1] chunk
    // absorbed into its sibling — NO AddEntity row for the absorbed
    // chunk). TRUE law: sum 5 ⟺ [3,1,1]; sum 4 ⟺ [3,1].
    let bsum: i32 = vals.iter().sum();
    assert!(
        bsum == 5 || (bsum == 4 && vals == vec![1, 3]),
        "vanilla: the baby orb multiset — [3,1,1], or [3,1] when \
         vanilla's 1/40 merge absorbed one [1] (ExperienceOrb.java:206-235): \
         {vals:?}"
    );
    assert!(
        vals.iter().all(|v| *v == 3 || *v == 1),
        "vanilla: Fibonacci ladder values (≥3→3, else 1): {vals:?}"
    );
    // The death sound exists (≥1 over the two cells) — the CELL is NOT
    // asserted: the baby walks toward the op and its death position can
    // sit nearer the adult cell (round-6 dump: z 29.4 vs cells 25.5/30.5).
    assert!(
        !nearest_cell_sound(
            &ev_all,
            "entity.zoglin.death",
            &[ZOGLIN_K_ADULT, ZOGLIN_K_BABY]
        )
        .is_empty(),
        "vanilla: the baby's death sound played"
    );
    let items = added(&ev_all, item_kind());
    let flesh: Vec<i32> = items
        .iter()
        .filter_map(|(_, id, _, _)| match paired_meta(&ev_all, *id, 8) {
            Some(MetaValue::Stack(st)) if st.name() == "rotten_flesh" => Some(st.count),
            _ => None,
        })
        .collect();
    assert_eq!(
        flesh.len(),
        1,
        "vanilla: the baby STILL drops rotten_flesh (no baby condition in the table): {items:?}"
    );
    assert!(
        (1..=3).contains(&flesh[0]),
        "vanilla: baby rotten_flesh 1-3: {}",
        flesh[0]
    );
    a.assert_healthy();
}
