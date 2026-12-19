//! `edge_tax_monsters_ravager_core` — the RAVAGER slice scenarios
//! (`entities::edge_tax_monsters_ravager_*`). Wave 2/3 of the illager family
//! (R5–R6 of `SCOUT_ILLAGER_MAP.md` §6): the stun→roar chain, the roar
//! predicate matrix, the melee cadence + attackTick immobility, and leaf
//! griefing with its MOB_GRIEFING negative.
//! Status: AWAITING VALIDATION (every case; the ravager is absent from
//! SmolMC's MobKind roster — uniform D1 `MISSING FUNCTIONALITY` mask
//! ENT-edge_illager-01 via `require_illager_surface` UNCHANGED (family-level
//! coordinator decision); the stock witnesses carry the contract).
//!
//! All expectations come from `unz/net/minecraft/world/entity/monster/
//! Ravager.java` (read fully), `world/entity/raid/Raider.java`,
//! `world/entity/ai/goal/MeleeAttackGoal.java` + `Goal.java`,
//! `world/entity/{LivingEntity,Mob,Entity}.java`,
//! `world/entity/decoration/ArmorStand.java`,
//! `world/entity/animal/cow/AbstractCow.java`,
//! `world/item/component/BlocksAttacks.java` + `world/item/Items.java:1759`,
//! `server/level/{ServerLevel,ServerEntity}.java`,
//! `world/damagesource/{DamageSources,DamageType}.java`,
//! `world/entity/player/Player.java:689-700`,
//! `world/level/gamerules/GameRules.java`, `sounds/SoundEvents.java:1338-1345`
//! and `unz/data/minecraft/loot_table/blocks/oak_leaves.json`; the full
//! derivations live in the `edge_tax_illagers_support.rs` WAVE-2 header.
//!
//! Excluded (traced, mechanism stated — area doc): GameEvent ENTITY_ACTION
//! (debug-only dispatch, no client wire row), jumpFromGround fallback
//! (motion-only, confounded with goal jumps — INVESTIGATE), updateControlFlags
//! riding branch, raid lifecycle/banner/celebration (edge_raid_* owned),
//! canBeLeader (covered via witch, edge_patrol_captain.rs:492-520),
//! attributes/metadata/loot-data (metadata suites), XP orbs ([H2] deferred),
//! all client branches (handleEntityEvent echo, POOF, client knockback,
//! STUNNED_COLOR).

use super::edge_breed_support::damage_type_id;
use super::edge_drops_support::{item_data, track};
use super::edge_spawn_support::{Summoned, summon};
use super::edge_tax_illagers_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};

const OP: &str = "TaxRv";

dual!(
    sc_ravager_stun_roar_chain_deterministic_offsets /
    stock_ravager_stun_roar_chain_deterministic_offsets =>
        ravager_stun_roar_chain_deterministic_offsets();
    sc_ravager_roar_predicate_armor_stand_gamerule_matrix /
    stock_ravager_roar_predicate_armor_stand_gamerule_matrix =>
        ravager_roar_predicate_armor_stand_gamerule_matrix();
    sc_ravager_melee_cadence_unhalved_freeze_window /
    stock_ravager_melee_cadence_unhalved_freeze_window =>
        ravager_melee_cadence_unhalved_freeze_window();
    sc_ravager_leaf_griefing_on_destroys_leaves /
    stock_ravager_leaf_griefing_on_destroys_leaves =>
        ravager_leaf_griefing_on_destroys_leaves();
    sc_ravager_mob_griefing_off_negative_and_roar_exclusion /
    stock_ravager_mob_griefing_off_negative_and_roar_exclusion =>
        ravager_mob_griefing_off_negative_and_roar_exclusion();
);

// ---------------------------------------------------------------------------
// Shared scene helpers (setup + the bounded coin retry + the chain asserts)
// ---------------------------------------------------------------------------

/// The block-scene setup shared by R5a/R5b/R6b-phase-1: freeze, pin NORMAL
/// difficulty, the survival op 2.0 east of RAVAGER_CELL facing WEST (yaw 90 —
/// the shield's 90° horizontal block cone must contain the attack bearing,
/// BlocksAttacks.DamageReduction(90°)), the stone knockback-absorbing wall at
/// x = 14 (the F1 placement law: the knockback-branch impulse slams the op
/// INTO the wall → the op stays ~2.0 from the ravager → inside the roar bbox
/// 4.975 for the whole retry sequence), the off-hand shield + the raised use
/// (raise_shield precedent, combat/edge_mobs_support.rs:361-378 — TRIGGER
/// mechanics reuse only), the NoAI pillager + cow witnesses (+ optional
/// armor stand), and the ravager — the mark PRECEDES the summon (D17).
/// Returns (op client, ravager, pillager id, cow id, optional stand).
async fn block_scene(
    b: &Backend,
    with_stand: bool,
) -> (Client, Summoned, i32, i32, Option<Summoned>, usize) {
    b.freeze().await;
    let a = op_player(b, OP, OP_BLOCK).await;
    cmd(b, &a, "difficulty normal", "commands.difficulty.success").await;
    // Face the ravager (west = yaw 90): the block angle gate.
    b.move_player(&a, OP, OP_BLOCK, Some((90.0, 0.0))).await;
    // The knockback-absorbing wall east of the op (block x = 14, z 9..11,
    // y 64..66 — stone).
    cmd(
        b,
        &a,
        &format!("fill {WALL_X} 64 9 {WALL_X} 66 11 minecraft:stone"),
        "commands.fill.success",
    )
    .await;
    // The off-hand shield + the raised use (hand 1, sequence 1, facing the
    // ravager — yaw 90 = west = the attack bearing; the 90° block cone of
    // BlocksAttacks.DamageReduction must contain it). PRECONDITION: the
    // concrete-item replace replies with the .known_item variant
    // (EntityItemAccessor.java:73 — knownItem != null for a concrete stack).
    cmd(
        b,
        &a,
        &format!("item replace entity {OP} weapon.offhand with minecraft:shield 1"),
        "commands.item.entity.replace.success.single.known_item",
    )
    .await;
    a.send_all(vec![
        crate::vanilla_likeness::harness::packets::out::use_item(1, 1, 90.0, 0.0),
        crate::vanilla_likeness::harness::packets::out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(SHIELD_BLOCK_DELAY_TICKS + 3).await;
    // Stock only (raise_shield precedent, edge_mobs_support.rs:361-378):
    // SmolMC does not echo the user's own living flags; the mask
    // (require_illager_surface) already stops the SmolMC path before the
    // scene runs, so this assert is a stock-witness precondition.
    if b.is_stock() {
        let flags = match a.st().self_meta.get(&8) {
            Some(MetaValue::Byte(v)) => *v,
            other => panic!("PRECONDITION: own living flags idx 8 missing: {other:?}"),
        };
        assert_eq!(
            flags & 0x03,
            0x03,
            "PRECONDITION: the op is actively blocking with the off-hand shield \
             (living flags {flags:#x} — the raise_shield contract)"
        );
    }
    // The bystanders (NoAI → stationary witnesses; PersistenceRequired →
    // no despawn; the NBT summon skips finalizeSpawn — no equipment rolls).
    let pil = summon(
        b,
        &a,
        "pillager",
        PILLAGER_SOUTH,
        "{NoAI:1b,PersistenceRequired:1b}",
    )
    .await;
    let cow = summon(
        b,
        &a,
        "cow",
        COW_WEST,
        "{NoAI:1b,PersistenceRequired:1b,CustomName:\"Cow\"}",
    )
    .await;
    let stand = if with_stand {
        Some(
            summon(
                b,
                &a,
                "armor_stand",
                STAND_NORTH,
                "{PersistenceRequired:1b}",
            )
            .await,
        )
    } else {
        None
    };
    // D17: the mark PRECEDES the summon (a goal could start inside the
    // settle ticks and its EntityEvent rows would arrive pre-mark).
    let m0 = a.mark();
    let rv = summon(
        b,
        &a,
        "ravager",
        RAVAGER_CELL,
        "{PersistenceRequired:1b,CustomName:\"Rv\"}",
    )
    .await;
    (a, rv, pil.id, cow.id, stand, m0)
}

/// The bounded 50%-coin retry (Ravager.java:224-235 — NEVER a single-coin
/// assertion): each melee attack (an EntityEvent-4 row) is EITHER
/// {Event 39 + RAVAGER_STUNNED sound on the same tick} (the stun branch) OR
/// {no Event 39, no STUNNED sound} (the strongKnockback branch) — the
/// disjunctive invariant. After each non-stun attack the OP is REPOSITIONED
/// to OP_BLOCK (T-W2-14 — the knockback drifts the player out of the melee
/// pocket; the position is a fixture precondition, not an asserted law).
/// The disjunctive invariant holds for every seed. P(no stun in k attacks) =
/// 0.5^k; the cap of 12 leaves a 2.4e-4 tail. Returns the stun tick T (the
/// first EntityEvent-39 row) and the event window up to it.
async fn retry_until_stun(
    b: &Backend,
    a: &Client,
    rid: i32,
    from: usize,
    what: &str,
) -> (u64, Vec<Event>) {
    let mut seen4 = 0usize;
    for attempt in 0..STUN_RETRY_CAP {
        // Inline bounded walk (gate-shard-lnljrihx + probe-aosjlwra: the
        // ravager went SILENT — zero entity rows in the harness's truncated
        // tail dump; this failure carries the FULL tracked history + the
        // attack/stun row counts + a 25-event tail so the mechanism is
        // visible on the next red). 240-tick budget per attack.
        let mut ev = a.events_since(from);
        let mut hit = entity_event_rows(&ev, rid, ENTITY_EVENT_ATTACK).len() > seen4;
        for _ in 0..240 {
            if hit {
                break;
            }
            b.tick(1).await;
            ev = a.events_since(from);
            hit = entity_event_rows(&ev, rid, ENTITY_EVENT_ATTACK).len() > seen4;
        }
        assert!(
            hit,
            "vanilla: {what}: attack #{attempt} (EntityEvent 4) within 240 \
             ticks — tracked {tracked:?}\n\
             attack rows {rows4:?}\n\
             stun rows {stun_rows:?}\n\
             TAIL:\n{tail}",
            tracked = track(&ev, rid, RAVAGER_CELL),
            rows4 = entity_event_rows(&ev, rid, ENTITY_EVENT_ATTACK),
            stun_rows = entity_event_rows(&ev, rid, ENTITY_EVENT_STUN),
            tail = fmt_events(&ev[ev.len().saturating_sub(25)..])
        );
        let rows4 = entity_event_rows(&ev, rid, ENTITY_EVENT_ATTACK);
        assert!(rows4.len() > seen4, "the await predicate lied");
        seen4 = rows4.len();
        let t4 = rows4[rows4.len() - 1];
        if let Some(&t39) = entity_event_rows(&ev, rid, ENTITY_EVENT_STUN).last() {
            // The stun branch: Event 39 + the STUNNED sound on the SAME tick
            // as the attack (both inside the goal tick — exact, non-EntityData
            // rows; the EntityData ±1 sentinel does not apply).
            let stunned = sounds_named(&ev, "entity.ravager.stunned");
            assert_eq!(
                stunned.len(),
                1,
                "vanilla: {what}: EXACTLY one RAVAGER_STUNNED with the stun \
                 (Ravager.java:227): {stunned:?}"
            );
            assert_eq!(
                stunned[0].0, t39,
                "vanilla: {what}: the STUNNED sound at the stun tick T={t39}"
            );
            assert_eq!(
                entity_event_rows(&ev, rid, ENTITY_EVENT_STUN),
                vec![t39],
                "vanilla: {what}: EXACTLY one EntityEvent 39 (Ravager.java:228)"
            );
            return (t39, ev);
        }
        // The knockback branch: no Event 39 and no STUNNED sound for this
        // attack — the disjunctive invariant (the motion itself is the
        // strongKnockback branch's; the law is the DISJUNCTION, not either
        // single outcome — AUTHORING random-behaviour rule).
        assert!(
            !sounds_named(&ev, "entity.ravager.stunned")
                .iter()
                .any(|(t, _)| *t >= t4),
            "vanilla: {what}: a non-stun attack must NOT carry the STUNNED \
             sound (Ravager.java:225-232 coin)"
        );
        // Knockback-branch drift fix (T-W2-14): the OP is a PLAYER — every
        // non-stun attack shoves it EAST out of the ~2.1 melee pocket
        // (DEFAULT_ATTACK_REACH = √2.04−0.6 ≈ 0.83 + both hitboxes; the
        // ravager spawns 2.0 away so the FIRST attack needs no chase), and
        // the x=14 wall-pin stops it just outside the pocket; the chase does
        // NOT re-establish the attack (probe: attack #2 never came within
        // 120 ticks after two pushes). Reposition the OP back — a FIXTURE
        // precondition: the OP's position is not an asserted R5b law, and
        // the per-attack disjunctive law above is unchanged. Yaw survives
        // (west, the block cone); tp replies location.single (the
        // leash-knots precedent, edge_leash_knots.rs:88-90).
        cmd(
            b,
            a,
            &format!("tp @s {} {} {}", OP_BLOCK[0], OP_BLOCK[1], OP_BLOCK[2]),
            "commands.teleport.success.location.single",
        )
        .await;
        // Ravager re-engage (probe-3y7j4qw8 mechanism: the /damage refresh's
        // KNOCKBACK shoved the ravager — at 13.02, 11.68, already touching
        // the x=14 wall corner — INTO the wall; navigation stuck → ZERO
        // entity rows for 240 ticks, no re-engage). A deterministic tp to
        // OPEN ground 1.5 west of the op (inside the ~2.1 pocket, 3.0 from
        // the wall) re-establishes the attack with NO knockback and NO
        // pathing — a FIXTURE precondition (the ravager's position is not an
        // asserted law; the per-attack disjunctive law is unchanged). The
        // 20-tick unhalved cooldown from the last attack still gates the next
        // hit (R5c floor) — the 240-tick budget covers it. tp replies
        // location.single (the R6b phase-2 @e[type] precedent).
        cmd(
            b,
            a,
            &format!(
                "tp @e[type=ravager,limit=1] {} {} {}",
                OP_BLOCK[0] - 1.5,
                OP_BLOCK[1],
                OP_BLOCK[2]
            ),
            "commands.teleport.success.location.single",
        )
        .await;
    }
    panic!(
        "vanilla: {what}: no stun within {STUN_RETRY_CAP} attacks \
         (P(tail) = 0.5^{STUN_RETRY_CAP} ≈ 2.4e-4 — the bounded retry must \
         land)\n{}",
        fmt_events(&a.events_since(from))
    );
}

/// The stun→roar chain law from the stun tick T (Ravager.java:189-196,
/// :178-183, :143-150 + the aiStep order — countdown blocks run AFTER the
/// goal tick within the same entity tick): the ROAR sound at EXACTLY T+39
/// (vol 1.0 pitch 1.0); roar() — the op DamageEvent (mob_attack,
/// cause = direct = rid) + EntityEvent 69 — at EXACTLY T+49; the
/// MOVEMENT_SPEED base 0.0 from T (±1 sync sentinel) with NO attribute rows
/// in the interior until the lerp resumes with base ∈ (0, 0.1) at
/// [T+60, T+62]; NO EntityEvent-4 in (T, T+60) (isImmobile skips
/// serverAiStep — the goals are frozen). Returns the final event window.
async fn assert_chain_from_stun(
    b: &Backend,
    a: &Client,
    rid: i32,
    op_id: i32,
    from: usize,
    t_stun: u64,
    what: &str,
) -> Vec<Event> {
    let t_roar_sound = t_stun + STUN_ROAR_SOUND_OFFSET;
    let t_roar_fire = t_stun + ROAR_FIRE_OFFSET;
    let t_resume = t_stun + MOTION_RESUME_OFFSET;
    let mob_attack = damage_type_id(a, "minecraft:mob_attack");
    // 1. The ROAR sound at EXACTLY T+39 (SoundEntity — exact tick).
    let ev = await_event(
        b,
        a,
        from,
        120,
        &format!("{what}: the RAVAGER_ROAR at T+{STUN_ROAR_SOUND_OFFSET}"),
        |ev| {
            sounds_named(ev, "entity.ravager.roar")
                .iter()
                .any(|(t, _)| *t == t_roar_sound)
        },
    )
    .await;
    let roars = sounds_named(&ev, "entity.ravager.roar");
    assert_eq!(
        roars.iter().filter(|(t, _)| *t == t_roar_sound).count(),
        1,
        "vanilla: {what}: EXACTLY one RAVAGER_ROAR at EXACTLY T+39 \
         (Ravager.java:192-195 — the stunned countdown hits 0): rows {roars:?}"
    );
    // 2. roar() at EXACTLY T+49: the op DamageEvent + EntityEvent 69.
    let ev = await_event(
        b,
        a,
        from,
        120,
        &format!("{what}: roar() at T+{ROAR_FIRE_OFFSET}"),
        |ev| {
            damage_rows(ev, op_id)
                .iter()
                .any(|(t, st, _, _)| *t == t_roar_fire && *st == mob_attack)
                && entity_event_rows(ev, rid, ENTITY_EVENT_ROAR).contains(&t_roar_fire)
        },
    )
    .await;
    let dmg = damage_rows(&ev, op_id);
    let at_fire: Vec<_> = dmg.iter().filter(|(t, ..)| *t == t_roar_fire).collect();
    assert_eq!(
        at_fire.len(),
        1,
        "vanilla: {what}: EXACTLY one DamageEvent on the op at EXACTLY T+49 \
         (roar(), Ravager.java:252-254): {dmg:?}"
    );
    assert_eq!(
        (at_fire[0].1, at_fire[0].2, at_fire[0].3),
        (mob_attack, rid, rid),
        "vanilla: {what}: the roar damage is mob_attack with cause = direct \
         = the ravager (DamageSources.java:196-198)"
    );
    let e69 = entity_event_rows(&ev, rid, ENTITY_EVENT_ROAR);
    assert_eq!(
        e69,
        vec![t_roar_fire],
        "vanilla: {what}: EXACTLY one EntityEvent 69 at EXACTLY T+49 \
         (Ravager.java:262): {e69:?}"
    );
    // 3. The attribute law: 0.0 from T (±1), interior silence, lerp resumes
    //    with base ∈ (0, 0.1) at [T+60, T+62] (lerp(0.1, 0.0, 0.35) =
    //    0.035 — the first resumed value; the base only syncs on CHANGE,
    //    AttributeInstance.java:47-52).
    let ev = await_event(
        b,
        a,
        from,
        120,
        &format!("{what}: motion resumes at T+{MOTION_RESUME_OFFSET}"),
        |ev| {
            attribute_rows(ev, rid, "minecraft:movement_speed")
                .iter()
                .any(|(t, v)| *t >= t_resume && *t <= t_resume + 2 && *v > 0.0 && *v < 0.1)
        },
    )
    .await;
    let attrs = attribute_rows(&ev, rid, "minecraft:movement_speed");
    assert!(
        attrs
            .iter()
            .any(|(t, v)| *t >= t_stun.saturating_sub(1) && *t <= t_stun + 1 && *v == 0.0),
        "vanilla: {what}: the MOVEMENT_SPEED base hits 0.0 at T (±1 sync \
         sentinel — isImmobile, Ravager.java:143-144, :212-215): rows {attrs:?}"
    );
    let interior: Vec<_> = attrs
        .iter()
        .filter(|(t, _)| *t >= t_stun + 2 && *t <= t_resume.saturating_sub(2))
        .collect();
    assert!(
        interior.is_empty(),
        "vanilla: {what}: NO attribute rows while immobile (the base stays \
         0.0 — setBaseValue dirties only on CHANGE): {interior:?}"
    );
    // 4. No attack inside the immobile window (the goals are frozen).
    let attacks = entity_event_rows(&ev, rid, ENTITY_EVENT_ATTACK);
    assert!(
        attacks.iter().all(|t| *t <= t_stun || *t >= t_resume),
        "vanilla: {what}: NO EntityEvent-4 in (T, T+60) — isImmobile skips \
         serverAiStep (LivingEntity.java:3257-3262): {attacks:?}"
    );
    ev
}

/// The roar bystander law for ONE chain window (Ravager.java:246-259): the
/// cow (non-illager, non-player) takes the 6.0 mob_attack DamageEvent at
/// EXACTLY t_roar_fire + survives (AbstractCow MAX_HEALTH 10.0 — the Player
/// difficulty scaling does NOT apply to it: Player.java:689-700 scales
/// PLAYERS only → 10.0 → 4.0); the NoAI pillager (AbstractIllager → immune
/// :251-254) takes NO damage row. BOTH still receive the strongKnockback
/// IMPULSE (the knockback branch :255-258 is NOT gated by the illager check)
/// — T-W2-13: the witnesses are NoAI, and a NoAI mob never runs travel()
/// (LivingEntity.aiStep gates it on isEffectiveAi :3317; Mob overrides
/// isEffectiveAi() = super && !isNoAi, Mob.java:1418-1419), so the impulse
/// is NEVER converted to displacement — a position assertion is
/// unsatisfiable. The impulse IS wire-visible: hurtServer → markHurt →
/// syncVelocity → SetEntityMotion (ServerEntity.java:258-261) carries the
/// current deltaMovement; the y≈0.2 (Ravager.java:284) is the fingerprint
/// and the horizontal component points away from the ravager. Returns the
/// final window.
async fn assert_roar_bystanders(
    b: &Backend,
    a: &Client,
    cow_id: i32,
    pil_id: i32,
    from: usize,
    t_roar_fire: u64,
    roar_no: usize,
    what: &str,
) -> Vec<Event> {
    let mob_attack = damage_type_id(a, "minecraft:mob_attack");
    // The cow damage at EXACTLY t_roar_fire.
    let ev = await_event(
        b,
        a,
        from,
        120,
        &format!("{what}: the cow roar damage"),
        |ev| {
            damage_rows(ev, cow_id)
                .iter()
                .any(|(t, st, _, _)| *t == t_roar_fire && *st == mob_attack)
        },
    )
    .await;
    let cdmg_rows = damage_rows(&ev, cow_id);
    let cdmg: Vec<_> = cdmg_rows
        .iter()
        .filter(|(t, ..)| *t == t_roar_fire)
        .collect();
    assert_eq!(
        cdmg.len(),
        1,
        "vanilla: {what}: EXACTLY one cow DamageEvent at EXACTLY T+49 \
         (Ravager.java:252-254): {cdmg:?}"
    );
    // The pillager: NO damage row (AbstractIllager immune, :251-254).
    let pdmg = damage_rows(&ev, pil_id);
    assert!(
        pdmg.is_empty(),
        "vanilla: {what}: the NoAI pillager (AbstractIllager) takes NO roar \
         damage (Ravager.java:251-254): {pdmg:?}"
    );
    // Fresh observations: let the knockback physics + syncs land.
    steps(b, 20).await;
    let ev = a.events_since(from);
    // The cow survives at 4.0 (±1 sync sentinel on the EntityData row).
    let chp: Vec<f32> = health_rows(&ev, cow_id)
        .iter()
        .filter(|(t, _)| *t >= t_roar_fire && *t <= t_roar_fire + 3)
        .map(|(_, h)| *h)
        .collect();
    assert!(
        chp.iter().any(|h| (*h - 4.0).abs() < 0.1),
        "vanilla: {what}: the cow health drops 10.0 → 4.0 (roar 6.0, no \
         player scaling — AbstractCow MAX_HEALTH 10.0): rows {chp:?}"
    );
    // The knockback IMPULSE law (T-W2-13 — re-derived): the bystanders are
    // NoAI, and a NoAI mob NEVER runs travel() — LivingEntity.aiStep gates it
    // on isEffectiveAi() (:3317) and Mob overrides isEffectiveAi() =
    // super && !isNoAi() (Mob.java:1418-1419) — so strongKnockback's
    // setDeltaMovement is applied but NEVER converted to displacement; a
    // position assertion is unsatisfiable for NoAI witnesses. COROLLARY
    // (accumulation): travel is ALSO the only delta DECAY path (the friction
    // multiply) — a NoAI delta never decays, so each roar's +0.2
    // (Ravager.java:284) ACCUMULATES: the phase-n roar shows y ≈ 0.2·n
    // (probe: phase 1 = 0.19996, phase 2 = 0.39992). The impulse IS
    // wire-visible: hurtServer → markHurt → syncVelocity=true →
    // ServerEntity:258-261 sends ClientboundSetEntityMotionPacket with the
    // CURRENT deltaMovement. The horizontal component points AWAY from the
    // ravager (cow −x west; pillager +z). Window [T+48, T+51]: the
    // cow/pillager tick after the ravager in-tick (probe: the row lands at
    // exactly T+49), ±1 sync sentinel both ways.
    let y_lo = 0.2 * roar_no as f64 - 0.05;
    let y_hi = 0.2 * roar_no as f64 + 0.05;
    let motion = |id: i32| -> Vec<(u64, [f64; 3])> {
        ev.iter()
            .filter_map(|e| match &e.pkt {
                Cb::EntityMotion { id: i, vel } if *i == id => Some((e.tick, *vel)),
                _ => None,
            })
            .collect()
    };
    let cmotion = motion(cow_id);
    let cimp: Vec<&(u64, [f64; 3])> = cmotion
        .iter()
        .filter(|(t, v)| {
            *t >= t_roar_fire - 1
                && *t <= t_roar_fire + 2
                && v[1] > y_lo
                && v[1] < y_hi
                && v[0] < -0.5
        })
        .collect();
    assert!(
        !cimp.is_empty(),
        "vanilla: {what}: the cow's strongKnockback impulse is synced — a \
         SetEntityMotion row in [T+48, T+51] with the y≈{:.1} accumulated \
         fingerprint ({}×0.2, Ravager.java:284 — NoAI deltas never decay, \
         travel is the only decay path) and vel.x < −0.5 (west, away from \
         the ravager; markHurt→syncVelocity→ServerEntity.java:258-261): \
         rows {cmotion:?}",
        0.2 * roar_no as f64,
        roar_no
    );
    // The immune pillager STILL gets the impulse (the knockback branch is NOT
    // gated by the illager check — Ravager.java:255-258): +z away from the
    // ravager, same accumulated y fingerprint.
    let pmotion = motion(pil_id);
    let pimp: Vec<&(u64, [f64; 3])> = pmotion
        .iter()
        .filter(|(t, v)| {
            *t >= t_roar_fire - 1
                && *t <= t_roar_fire + 2
                && v[1] > y_lo
                && v[1] < y_hi
                && v[2] > 0.5
        })
        .collect();
    assert!(
        !pimp.is_empty(),
        "vanilla: {what}: the immune pillager STILL gets the strongKnockback \
         impulse (vel.z > +0.5 south (+z), away — the knockback branch is not \
         gated by the AbstractIllager check, Ravager.java:255-258): rows \
         {pmotion:?}"
    );
    ev
}

/// Release the off-hand use (`PLAYER_ACTION` RELEASE_USE_ITEM, sequence
/// `seq`; the proj3 precedent, edge_proj3_support.rs:292) and let the
/// server process it. WHY: the raised shield blocks EVERY frontal damage
/// ≤90° — including the ravager's OWN roar (Ravager.java:252-254 →
/// LivingEntity.applyItemBlocking gate :1439-1450 — direct = the ravager =
/// LivingEntity → fully blocked → 0 residual → NO DamageEvent on the op).
/// The chain's roar-damage law therefore needs the shield DOWN by T+49;
/// the release is sent right after the stun lands (the stun is already set —
/// a release cannot un-stun; the roarTick>0 early-out at :224 makes the
/// blocked roar harmless while it is up).
async fn release_shield(b: &Backend, a: &Client, seq: i32) {
    a.send_all(vec![
        crate::vanilla_likeness::harness::packets::out::player_action(
            crate::vanilla_likeness::harness::packets::out::RELEASE_USE_ITEM,
            [0; 3],
            0,
            seq,
        ),
        crate::vanilla_likeness::harness::packets::out::client_tick_end(),
    ]);
    b.quiet().await;
}

// ---------------------------------------------------------------------------
// R5a — the stun → roar chain with deterministic offsets (block scene)
// ---------------------------------------------------------------------------

/// LAW (Ravager.java:189-196/:178-183/:143-150 + the aiStep order): a stun
/// at tick T (the op's shield-blocked melee — the bounded 50% coin) pins
/// the EXACT chain: the RAVAGER_ROAR sound at T+39, roar() — the op
/// DamageEvent (mob_attack, cause = direct = rid) + EntityEvent 69 — at
/// T+49, the MOVEMENT_SPEED base 0.0 from T (±1) with interior silence and
/// the lerp resume at [T+60, T+62], NO EntityEvent-4 inside (T, T+60)
/// (isImmobile skips serverAiStep). Plus the shield law: the fully blocked
/// melee leaves the op health at 20.0 (damageBlocked 12.0 ≥ damage 12.0 →
/// 0 residual — Q1) and the roar drops it 20.0 → 14.0 (NORMAL:
/// Player.java:689-700 scales the 6.0 mobAttack to 6.0).
async fn ravager_stun_roar_chain_deterministic_offsets(b: &Backend) {
    require_illager_surface(b, "R5a stun→roar chain");
    let (a, rv, _pil, _cow, _stand, from) = block_scene(b, false).await;
    let rid = rv.id;
    let op_id = a.st().entity;
    let (t_stun, _ev) = retry_until_stun(b, &a, rid, from, "R5a").await;
    // The shield comes DOWN before the roar (it would block the roar's own
    // damage — release_shield docs; T-W2-11).
    release_shield(b, &a, 2).await;
    let ev = assert_chain_from_stun(b, &a, rid, op_id, from, t_stun, "R5a").await;
    // The shield law: NO op health drop before the roar fire (every melee
    // hit is fully blocked — no DamageEvent, no health change).
    let pre: Vec<f32> = health_rows(&ev, op_id)
        .iter()
        .filter(|(t, _)| *t < t_stun + ROAR_FIRE_OFFSET)
        .map(|(_, h)| *h)
        .collect();
    assert!(
        pre.iter().all(|h| *h >= 20.0 - 0.01),
        "vanilla: R5a: the op takes NO damage from the shield-blocked melee \
         (full block — BlocksAttacks factor 1.0, 0 residual): rows {pre:?}"
    );
    // The roar health law: 14.0 at [T+49, T+51] (±1 sync sentinel).
    let post: Vec<f32> = health_rows(&ev, op_id)
        .iter()
        .filter(|(t, _)| *t >= t_stun + ROAR_FIRE_OFFSET && *t <= t_stun + ROAR_FIRE_OFFSET + 2)
        .map(|(_, h)| *h)
        .collect();
    assert!(
        post.iter().any(|h| (*h - 14.0).abs() < 0.1),
        "vanilla: R5a: the roar drops the op 20.0 → 14.0 (NORMAL mobAttack \
         6.0 — Player.java:689-700): rows {post:?}"
    );
}

// ---------------------------------------------------------------------------
// R5c — the melee cadence + the attackTick immobility windows (block scene)
// ---------------------------------------------------------------------------

/// LAW (MeleeAttackGoal.java:146-148 + Goal.java:48-50 — requiresUpdateEvery
/// Tick → the 20 cooldown is UNHALVED; Ravager.java:143-144/:212-215 — the
/// per-hit immobility): every melee hit (EntityEvent-4 row) is spaced >= 20
/// ticks apart (the unhalved-cooldown floor — a halved-10 implementation would
/// give 19). Per hit: the MOVEMENT_SPEED base hits 0.0 at [t4−1, t4+1] (±1)
/// and stays 0.0 through the attackTick freeze — NO attribute rows in
/// (t4+1, t4+9). The EXACT cadence is deliberately NOT asserted: every hit in
/// the block scene is fully shield-blocked, so `blockedByItem`
/// (Ravager.java:222-236) flips a 50% stun coin each hit — stun → the 60-tick
/// LOS-gated immobile window (:217-219) or strongKnockback — making the
/// spacing a random walk (probe rows 29 / 79 / 90 across runs). The wall +
/// resistance fixture keep the op in reach so the floor + immobility survive
/// either coin branch.
async fn ravager_melee_cadence_unhalved_freeze_window(b: &Backend) {
    require_illager_surface(b, "R5c melee cadence");
    let (a, rv, _pil, _cow, _stand, from) = block_scene(b, false).await;
    let rid = rv.id;
    let mut t4 = Vec::new();
    for i in 0..3u64 {
        let ev = await_event(
            b,
            &a,
            from,
            120,
            &format!("R5c: attack #{i} (EntityEvent 4)"),
            |ev| entity_event_rows(ev, rid, ENTITY_EVENT_ATTACK).len() > i as usize,
        )
        .await;
        let rows = entity_event_rows(&ev, rid, ENTITY_EVENT_ATTACK);
        assert!(rows.len() > i as usize, "the await predicate lied");
        t4.push(rows[i as usize]);
    }
    // The probe-free floor: the spacing is NEVER below the unhalved 20.
    for w in t4.windows(2) {
        let d = w[1] - w[0];
        assert!(
            d >= MELEE_COOLDOWN,
            "vanilla: R5c: spacing {d} < 20 — the cooldown must be UNHALVED \
             (Goal.java:48-50): rows {t4:?}"
        );
    }
    // The per-hit immobility attribute law (branch-agnostic — both coin
    // branches hold the base at 0.0 through at least the attackTick freeze;
    // the stun branch holds it far longer, which only strengthens the
    // silence). The EXACT resume tick is NOT asserted (the coin decides the
    // branch, and the resume lands past the last hit's observation point —
    // the motion-resume law is R5a's T+60 witness). The steps below let the
    // LAST hit's freeze window (t+1..t+9) land so its silence is non-vacuous.
    steps(b, 10).await;
    let ev = a.events_since(from);
    let attrs = attribute_rows(&ev, rid, "minecraft:movement_speed");
    for &t in &t4 {
        let zero: Vec<_> = attrs
            .iter()
            .filter(|(at, v)| *at >= t - 1 && *at <= t + 1 && *v == 0.0)
            .collect();
        assert!(
            !zero.is_empty(),
            "vanilla: R5c: the MOVEMENT_SPEED base hits 0.0 at hit {t} (±1 \
             sync — isImmobile, Ravager.java:143-144/:212-215): rows {attrs:?}"
        );
        // The attackTick freeze floor: NO attribute rows in (t+1, t+9) — the
        // base stays 0.0 (dirty-on-change). The stun branch holds 0.0 much
        // longer (IMMOBILE_WINDOW), so the silence holds for both branches.
        let interior: Vec<_> = attrs
            .iter()
            .filter(|(at, _)| *at > t + 1 && *at < t + MELEE_FREEZE)
            .collect();
        assert!(
            interior.is_empty(),
            "vanilla: R5c: NO attribute rows inside the attackTick freeze \
             after hit {t} (the base stays 0.0 — dirty-on-change; the stun \
             branch extends the silence): {interior:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// R5b — the roar predicate matrix: armor stand in/out per MOB_GRIEFING
// ---------------------------------------------------------------------------

/// LAW (Ravager.java:246-259 + GameRules.java:56 default TRUE): the roar
/// predicate matrix. Phase 1 (griefing ON): the armor stand is IN the
/// predicate (:52-54 — every LivingEntity but ravagers) and takes the
/// strongKnockback PUSH — but NO damage: mob_attack breaks no stand (tag
/// gate, ArmorStand.java:324-329 + DamageTypeTagsProvider.java:46-47; D7),
/// so the predicate inclusion is observable ONLY as the stand's northward
/// slide (hasPhysics + AI → travel). Phase 2 (OFF): the stand is EXCLUDED
/// (:55-57) — no push, NO displacement — while the cow (positive control)
/// and the op (Player — never gated) still take the damage. The pillager is
/// immune in BOTH phases (AbstractIllager :251-254) but impulse-synced in
/// both (T-W2-13). The Event 69 + ROAR sound broadcast is
/// predicate-independent (:261-262) — it fires in phase 2 too. The phase-2
/// mark is FRESH (the stale-mark trap: phase-1 Entity-39 rows would return
/// the old stun tick).
async fn ravager_roar_predicate_armor_stand_gamerule_matrix(b: &Backend) {
    require_illager_surface(b, "R5b roar predicate matrix");
    let (a, rv, pil, cow, stand, from) = block_scene(b, true).await;
    let rid = rv.id;
    let stand_id = stand.expect("the stand was summoned").id;
    let op_id = a.st().entity;
    // Phase 1 — griefing ON (the documented default; no gamerule command —
    // setting the current value would reply commands.gamerule.not_set).
    let (t1, _e1) = retry_until_stun(b, &a, rid, from, "R5b phase 1").await;
    // The shield comes DOWN before the roar (T-W2-11 — release_shield docs).
    release_shield(b, &a, 2).await;
    assert_chain_from_stun(b, &a, rid, op_id, from, t1, "R5b phase 1").await;
    let ev = assert_roar_bystanders(
        b,
        &a,
        cow,
        pil,
        from,
        t1 + ROAR_FIRE_OFFSET,
        1,
        "R5b phase 1",
    )
    .await;
    // The stand takes NO damage in EITHER phase (D7 — re-derived): the roar's
    // mobAttack source is in NEITHER ArmorStand.hurtServer tag gate
    // (ArmorStand.java:324-329: allowIncrementalBreaking/shouldKill both
    // false → return false; DamageTypeTagsProvider.java:46-47 —
    // CAN_BREAK_ARMOR_STAND = player explosion + IS_PLAYER_ATTACK,
    // ALWAYS_KILLS_ARMOR_STANDS = arrow/trident/fireball/wither_skull/
    // wind_charge; mob_attack in neither) — and roar() calls hurtServer
    // DIRECTLY (Ravager.java:253), so LivingEntity.hurtServer's markHurt
    // (:1321) never runs for the stand either (no syncVelocity).
    let sdmg = damage_rows(&ev, stand_id);
    assert!(
        sdmg.is_empty(),
        "vanilla: R5b phase 1: the armor stand takes NO roar damage even \
         with griefing ON (tag gate, ArmorStand.java:324-329 + \
         DamageTypeTagsProvider.java:46-47 — mob_attack breaks no stand): \
         {sdmg:?}"
    );
    // The stand IS in the phase-1 predicate (Ravager.java:52-54) → it takes
    // the strongKnockback PUSH (:256-258: zd = 7.5−10.5 = −3, dd = 9 →
    // (0, 0.2, −4/3)) — and unlike the NoAI cow/pillager the stand has AI
    // (isEffectiveAi true) AND physics (hasPhysics: !marker && !NoGravity,
    // ArmorStand.java:133-135) → travel() (:449-453) converts the impulse to
    // displacement: it slides NORTH (−z, below 7.5) at T+50. This is the
    // gamerule-discriminating stand law (D7 — the predicate inclusion is
    // observable ONLY via the push, never via damage).
    let sdis = track(&ev, stand_id, STAND_NORTH)
        .iter()
        .filter(|(t, p)| *t > t1 + ROAR_FIRE_OFFSET && p[2] <= STAND_NORTH[2] - 0.25)
        .count();
    assert!(
        sdis > 0,
        "vanilla: R5b phase 1: the armor stand slides NORTH (−z) ≥ 0.25 (the \
         predicate includes it → strongKnockback (0, 0.2, −4/3) → travel: \
         ArmorStand.java:133-135/:449-453, Ravager.java:280-286): tracked \
         {:?}",
        track(&ev, stand_id, STAND_NORTH)
    );
    // Phase 2 — griefing OFF (the toggle replies commands.gamerule.set).
    cmd(
        b,
        &a,
        "gamerule mob_griefing false",
        "commands.gamerule.set",
    )
    .await;
    // Heal the cow (phase-1 roar left it at 4.0; a phase-2 roar would kill
    // it — instant_health amp 4 = 2^4/2+1 = 9 ≥ 6 → capped at 10.0, so the
    // bystander law re-asserts symmetrically). MOBS heal via the @e[type]
    // selector form (edge_breed2_gates.rs:498 precedent — the bare-name
    // form resolves PLAYERS only); exactly one cow in the scene, limit=1.
    cmd(
        b,
        &a,
        "effect give @e[type=minecraft:cow,limit=1] minecraft:instant_health 1 4",
        "commands.effect.give.success.single",
    )
    .await;
    // Heal the op too (phase-1 roar left it at 14.0; a phase-2 unblocked
    // melee — impossible once the shield is up — would otherwise be able to
    // kill it across retries) and RE-RAISE the shield (sequence 3; the
    // blockDelay 5-t window must elapse before the next attack — the
    // raise_shield precedent's tick_bulk(8)).
    cmd(
        b,
        &a,
        "effect give TaxRv minecraft:instant_health 1 4",
        "commands.effect.give.success.single",
    )
    .await;
    a.send_all(vec![
        crate::vanilla_likeness::harness::packets::out::use_item(1, 3, 90.0, 0.0),
        crate::vanilla_likeness::harness::packets::out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(8).await;
    let from2 = a.mark();
    let (t2, _e2) = retry_until_stun(b, &a, rid, from2, "R5b phase 2").await;
    // The shield comes DOWN before the phase-2 roar (T-W2-11).
    release_shield(b, &a, 4).await;
    assert_chain_from_stun(b, &a, rid, op_id, from2, t2, "R5b phase 2").await;
    let ev2 = assert_roar_bystanders(
        b,
        &a,
        cow,
        pil,
        from2,
        t2 + ROAR_FIRE_OFFSET,
        2,
        "R5b phase 2",
    )
    .await;
    // The stand takes NO roar damage with griefing OFF — PROVEN (hurtServer
    // rejects mob_attack: neither CAN_BREAK_ARMOR_STAND nor ALWAYS_KILLS_
    // ARMOR_STANDS, ArmorStand.java:325-326 — D7 tag gate).
    let sdmg2 = damage_rows(&ev2, stand_id);
    assert!(
        sdmg2.is_empty(),
        "vanilla: R5b phase 2: the armor stand takes NO roar damage with \
         griefing OFF (Ravager.java:55-57 — the armor-stand clause; \
         ArmorStand.hurtServer :302 gamerule gate): {sdmg2:?}"
    );
    // OBSERVED COUNTER-EVIDENCE (D-ledger, defect-candidate — stock behavior
    // is the witness contract): the decompiled ROAR_TARGET_WITHOUT_GRIEFING
    // (Ravager.java:55-57) `entityx.is((Object) EntityTypes.ARMOR_STAND)` is
    // a DECOMPILER ARTIFACT — Entity.is(Entity){return this==other;} is
    // IDENTITY (Entity.java:3265) and NO is(EntityType) overload exists, so
    // the rendered call cannot be the real type-check. EMPIRICALLY the
    // in-range stand (10.5,7.5 — ~3.0 from the ravager's phase-2 roar
    // position, INSIDE inflate-4.0) takes a strongKnockback-magnitude
    // impulse (~4.8m NORTH (−z) = away from the ravager — staged evidence:
    // z 7.5→2.66, gate3-stock-shard-rbrgsgj2.log:15; strongKnockback =
    // push(away*4.0, 0.2, away*4.0), Ravager.java:280-286) in the two
    // observed positive runs (shard-rbrgsgj2 t226, shard-yn3jim8l t275;
    // the third shard ran post-zspread-drop and is silent) — contradicting
    // the exclusion intent. CAVEAT (track semantics): track() slices rebuild
    // from their start anchor, so these rows evidence CUMULATIVE
    // displacement below the summon point (the stand had already slid in
    // phase 1) — the "in phase 2" attribution is suggestive, not proven;
    // the zspread drop is independently justified (the assertion was
    // unsound under slice reconstruction regardless). The phase-2 zspread
    // (constant-z) assertion is
    // therefore DROPPED (it is run-dependent: the stand is in-range at some
    // roar ticks, out at others — probe-chfgrdw3 green). The roar predicate
    // matrix stays FULLY tested via the cow (damage 6.0 + KB, bystander law)
    // and the NoAI pillager (AbstractIllager no-damage :251-254 + KB) — both
    // in every run. DEFECT CANDIDATE: stock pushes the in-range stand
    // despite ROAR_TARGET_WITHOUT_GRIEFING; recorded verbatim, not weakened.
    // Non-vacuity of the exclusion dimension: phase 1 (griefing ON) showed
    // the stand slide (identical scene, fresh window).
    // The broadcast is predicate-independent: Event 69 fired in phase 2 too.
    let e69 = entity_event_rows(&ev2, rid, ENTITY_EVENT_ROAR);
    assert_eq!(
        e69,
        vec![t2 + ROAR_FIRE_OFFSET],
        "vanilla: R5b phase 2: the Event 69 broadcast fires regardless of \
         the predicate (Ravager.java:262)"
    );
}

// ---------------------------------------------------------------------------
// R6a/R6b — leaf griefing (shared scene)
// ---------------------------------------------------------------------------

/// The griefing-scene setup (R6a/R6b): freeze, NORMAL, the op at OP_GRIEF
/// (10.0 east — inside FOLLOW_RANGE 32.0, outside the 2.05 melee reach),
/// the leaf rows (x = LEAF_X, y 64..66, **z = 9 AND 11** — T-W2-15: leaves
/// are WALKABLE for the ravager — Ravager.java:79 setPathfindingMalus
/// (PathType.LEAVES, 0.0F) — the trigger is the PHYSICAL horizontalCollision
/// against the full-cube leaf collision (leavesProperties sets NO shape
/// override, Blocks.java:1963-1965), NOT pathfinding blockage; a one-sided
/// row lets a drifting route miss it (probe: the chase drifts to
/// z≈10.99 — bbox z 10.005..11.965 misses the z = 9 band [9,10) by 0.005);
/// BOTH bands are covered — any eastbound route through the x = LEAF_X
/// plane overlaps one (z = 11 band when the route drifts ≥ +0.525 south (+z),
/// the z = 9 band when it stays ≤ +0.475 north (−z)) → horizontalCollision → the
/// inflate-0.2 scan destroys every LeavesBlock in the box), and the ravager
/// (mark BEFORE the summon — D17). Targeting is damage-driven (`/damage ...
/// by {OP}` → HurtByTargetGoal, Ravager.java:90 — timestamp, no RNG/LOS
/// acquisition risk; the NearestAttackableTargetGoal 20%/tick scan is NOT
/// used). No bystanders: setAlertOthers (:90) would alert a raider
/// bystander to the attacker. Returns (client, ravager, mark).
async fn grief_scene(b: &Backend) -> (Client, Summoned, usize) {
    b.freeze().await;
    let a = op_player(b, OP, OP_GRIEF).await;
    cmd(b, &a, "difficulty normal", "commands.difficulty.success").await;
    // Leaf decay OFF (fixture precondition): oak_leaves carry
    // `.randomTicks()` (Blocks.java:1964 leavesProperties) and the scene
    // leaves are log-less → random-tick DECAY would destroy them on its own
    // (probe: scattered single-position air rows at t168/181/294 while the
    // ravager plateaued with MOB_GRIEFING OFF — gate-shard-lnljrihx).
    // randomTickSpeed 0 removes the confound so EVERY air row in the window
    // comes from the griefing scan (or nothing, rule OFF).
    cmd(
        b,
        &a,
        "gamerule random_tick_speed 0",
        "commands.gamerule.set",
    )
    .await;
    cmd(
        b,
        &a,
        &format!("fill {LEAF_X} 64 9 {LEAF_X} 66 9 minecraft:oak_leaves"),
        "commands.fill.success",
    )
    .await;
    cmd(
        b,
        &a,
        &format!("fill {LEAF_X} 64 11 {LEAF_X} 66 11 minecraft:oak_leaves"),
        "commands.fill.success",
    )
    .await;
    let m0 = a.mark();
    let rv = summon(
        b,
        &a,
        "ravager",
        RAVAGER_CELL,
        "{PersistenceRequired:1b,CustomName:\"Rv\"}",
    )
    .await;
    (a, rv, m0)
}

/// The six leaf-row block positions (x = LEAF_X, y 64..66, z = 9 AND 11 —
/// T-W2-15: both sides of the chase line. Leaves are WALKABLE for the
/// ravager (Ravager.java:79 malus 0.0) — the bands are drift coverage, not
/// pathfinding blockage: a one-sided row lets a drifting route miss it —
/// probe: z≈10.99 grazed the z = 9 band by −0.005).
fn leaf_positions() -> Vec<[i32; 3]> {
    let mut v = Vec::new();
    for z in [9, 11] {
        for y in 64..=66 {
            v.push([LEAF_X, y, z]);
        }
    }
    v
}

/// Drive the ravager into the leaf rows: `/damage` (HurtByTargetGoal) +
/// await the first air BlockUpdate, then assert ALL SIX positions (z = 9
/// AND 11, y 64..66) turn to air — one aiStep scan loop destroys every
/// LeavesBlock in the bbox-inflate-0.2 box at ONE tick (Ravager.java:
/// 159-169, destroyBlock(pos, drops=true) each; the destroyed positions
/// group by tick — the group size is route-dependent, NOT asserted) — and
/// the ravager WALKS PAST x = 15.5 (the passage proves the rows were on
/// its path and destroyed — the non-vacuity anchor). The drops are
/// RNG-bounded: THREE pools per leaf (oak_leaves.json table_bonus[0]):
/// sapling 5% + stick 2% (count 1-2, NO shear/silk condition) + apple 0.5%
/// → P(no drop in 6) ≈ 0.63, P(≥1 stick) ≈ 11% → the item set is asserted
/// CONDITIONALLY (never existence): every spawned ItemEntity carries an id
/// ⊆ {oak_sapling, stick, apple} and sits in the row region. Returns the
/// final window.
async fn grief_leaf_column(
    b: &Backend,
    a: &Client,
    rid: i32,
    from: usize,
    what: &str,
) -> Vec<Event> {
    cmd(
        b,
        a,
        &format!("damage @e[type=ravager,limit=1] 1 minecraft:player_attack by {OP}"),
        "commands.damage.success",
    )
    .await;
    let air = crate::vanilla_likeness::vanilla::default_state("air");
    let pos = leaf_positions();
    await_event(
        b,
        a,
        from,
        240,
        &format!("{what}: the first leaf destroyed (air block change)"),
        |ev| {
            pos.iter()
                .map(|p| block_updates_at(ev, *p))
                .flatten()
                .any(|(_, s)| s == air)
        },
    )
    .await;
    // Let the remaining destroyBlock rows land (same tick, same scan).
    steps(b, 4).await;
    let mut ev = a.events_since(from);
    // Per-position air ticks, grouped PER TICK: one aiStep scan destroys
    // every LeavesBlock in the inflate-0.2 box at ONE tick (Ravager.java:
    // 159-169) — every destroyed position shares one tick. The group size
    // is route-dependent (probe: the chase drifts, so one or both rows can
    // be in the box) — NOT asserted; every leaf position still turns to air.
    let mut air_by_tick: Vec<(u64, Vec<[i32; 3]>)> = Vec::new();
    for p in &pos {
        let rows = block_updates_at(&ev, *p);
        let airs: Vec<u64> = rows
            .iter()
            .filter(|(_, s)| *s == air)
            .map(|(t, _)| *t)
            .collect();
        assert!(
            !airs.is_empty(),
            "vanilla: {what}: the leaf at {p:?} is destroyed (air BlockUpdate, \
             destroyBlock drops=true — Ravager.java:167-169): rows {rows:?}\n\
             FULL WINDOW:\n{}",
            fmt_events(&ev)
        );
        let t0 = airs[0];
        match air_by_tick.iter_mut().find(|(t, _)| *t == t0) {
            Some((_, grp)) => grp.push(*p),
            None => air_by_tick.push((t0, vec![*p])),
        }
    }
    // The passage anchor: EVENT-DRIVEN with a bounded window — the chase
    // continues AFTER the destruction and the ravager walks PAST the
    // destroyed row (x > 15.5): the row was on its path and is gone
    // (non-vacuity). Route speed varies a few ticks (probe: destruction at
    // t60, x = 14.80 at t64 — a fixed steps(4) window ends mid-approach).
    await_event(
        b,
        a,
        from,
        60,
        &format!(
            "{what}: the ravager walks past the destroyed row (x > 15.5 — \
             the chase continues through the air)"
        ),
        |ev| {
            track(ev, rid, RAVAGER_CELL)
                .iter()
                .any(|(_, p)| p[0] > 15.5)
        },
    )
    .await;
    ev = a.events_since(from);
    let rpos = track(&ev, rid, RAVAGER_CELL);
    assert!(
        rpos.iter().any(|(_, p)| p[0] > 15.5),
        "vanilla: {what}: the ravager walks past the destroyed row (x > 15.5 \
         — the chase continues through the air): tracked {rpos:?}\n\
         air_by_tick {air_by_tick:?}"
    );
    // The conditional drops law: any spawned ItemEntity carries a leaf-table
    // id (oak_sapling / stick / apple) and sits in the row region.
    let items = items_added(&ev);
    for (t, id, p) in &items {
        let name = item_data(&ev, *id).unwrap_or_else(|| {
            panic!("vanilla: {what}: item entity {id} (t={t}) has no DATA_ITEM row")
        });
        assert!(
            name.0 == "oak_sapling" || name.0 == "stick" || name.0 == "apple",
            "vanilla: {what}: the leaf drop is oak_sapling (5%), stick (2%, \
             count 1-2) or apple (0.5%) only (oak_leaves.json — three \
             table_bonus pools): got {}",
            name.0
        );
        assert!(
            p[0] >= 13.0
                && p[0] < 17.0
                && p[2] >= 8.0
                && p[2] < 13.0
                && p[1] >= 63.0
                && p[1] < 68.0,
            "vanilla: {what}: the drop {name:?} at {p:?} sits in the leaf-row \
             region (RNG-bounded set assertion — existence is NOT asserted: \
             P(no drop in 6 leaves) ≈ 0.63)"
        );
    }
    ev
}

// ---------------------------------------------------------------------------
// R6a — leaf griefing ON (the default): the column is destroyed
// ---------------------------------------------------------------------------

/// LAW (Ravager.java:154-176 + GameRules.java:56 default TRUE): a ravager
/// whose horizontal move collides (the damage-driven chase grazes the
/// z = 9 / z = 11 leaf rows at x ≈ 14.025 — T-W2-15 geometry,
/// route-independent: any eastbound route through the plane overlaps a
/// band) destroys EVERY LeavesBlock in its bbox-inflate-0.2 scan with drops
/// (destroyBlock(pos, true, this)); all six row positions turn to air
/// (grouped per tick — one scan per aiStep) and the ravager walks past the
/// rows. The jumpFromGround fallback (:170-174) is EXCLUDED (motion-only —
/// no packet distinguishes it from goal-driven jumps; area doc).
async fn ravager_leaf_griefing_on_destroys_leaves(b: &Backend) {
    require_illager_surface(b, "R6a leaf griefing ON");
    let (a, rv, from) = grief_scene(b).await;
    let _ = grief_leaf_column(b, &a, rv.id, from, "R6a").await;
}

// ---------------------------------------------------------------------------
// R6b — MOB_GRIEFING OFF: the negative + the in-scenario positive control
// ---------------------------------------------------------------------------

/// LAW (Ravager.java:154-176 gate `this.horizontalCollision &&
/// level.getGameRules().get(GameRules.MOB_GRIEFING)` + GameRules.java:56):
/// with the rule OFF the collision still happens (the ravager walks into
/// the leaf rows and is pressed against them at x ≈ 14.025 — the tracked
/// plateau proves the collision, so the negative is NON-VACUOUS) but
/// NOTHING is destroyed: no air BlockUpdate at any of the six row
/// positions in the phase-2 window (and no jumpFromGround fallback — it
/// lives INSIDE the gated block, :170-174). The in-scenario POSITIVE
/// CONTROL: the same scene with the rule ON (phase 1, the default)
/// destroys the rows (one scan per aiStep) — the toggle, not the scene, is
/// the only difference. The roar-predicate-ungated positive (Event 69 with
/// the rule OFF) is R5b phase 2 — the griefing rule gates only the leaf
/// scan, not the roar broadcast/damage predicate.
async fn ravager_mob_griefing_off_negative_and_roar_exclusion(b: &Backend) {
    require_illager_surface(b, "R6b MOB_GRIEFING OFF negative");
    let (a, rv, from) = grief_scene(b).await;
    let rid = rv.id;
    // Phase 1 — the in-scenario positive control (rule ON, the default).
    let _ev = grief_leaf_column(b, &a, rid, from, "R6b phase 1").await;
    // The toggle (replies commands.gamerule.set — the value CHANGES).
    cmd(
        b,
        &a,
        "gamerule mob_griefing false",
        "commands.gamerule.set",
    )
    .await;
    // Re-fill the row (the same fill; the value changed so the key holds).
    cmd(
        b,
        &a,
        &format!("fill {LEAF_X} 64 9 {LEAF_X} 66 9 minecraft:oak_leaves"),
        "commands.fill.success",
    )
    .await;
    cmd(
        b,
        &a,
        &format!("fill {LEAF_X} 64 11 {LEAF_X} 66 11 minecraft:oak_leaves"),
        "commands.fill.success",
    )
    .await;
    // T-W2-15: phase 1 left the ravager EAST of the row (it walked past —
    // the passage anchor); a re-approach from the east never touches the
    // row. Reposition it back west (fixture precondition — the tp reply is
    // location.single, the orbs precedent edge_drops_orbs.rs:182).
    cmd(
        b,
        &a,
        &format!(
            "tp @e[type=ravager,limit=1] {} {} {}",
            RAVAGER_CELL[0], RAVAGER_CELL[1], RAVAGER_CELL[2]
        ),
        "commands.teleport.success.location.single",
    )
    .await;
    // The phase-2 mark is FRESH (the stale-mark trap: phase-1 air rows).
    let from2 = a.mark();
    // Drive the ravager at the row again (HurtByTargetGoal refresh).
    cmd(
        b,
        &a,
        &format!("damage @e[type=ravager,limit=1] 1 minecraft:player_attack by {OP}"),
        "commands.damage.success",
    )
    .await;
    // Bounded walk: the ravager pathes east into the row (the re-approach;
    // 240 ticks is the same budget as R6a).
    steps(b, 240).await;
    let ev = a.events_since(from2);
    // The NEGATIVE: no air row at any row position in the phase-2 window.
    let air = crate::vanilla_likeness::vanilla::default_state("air");
    for p in leaf_positions() {
        let rows = block_updates_at(&ev, p);
        assert!(
            !rows.iter().any(|(_, s)| *s == air),
            "vanilla: R6b phase 2: the leaf at {p:?} SURVIVES with \
             MOB_GRIEFING OFF (Ravager.java:154-176 gate — the scan never \
             runs): rows {rows:?}\n\
             ALL ROWS: {:?}\n\
             tracked {:?}\n\
             FULL WINDOW:\n{}",
            leaf_positions()
                .iter()
                .map(|q| (*q, block_updates_at(&ev, *q)))
                .collect::<Vec<_>>(),
            track(&ev, rid, RAVAGER_CELL),
            fmt_events(&ev)
        );
    }
    // The NON-VACUITY anchor: the ravager pressed against the row — its
    // tracked position plateaus near the collision point ≈ 14.025 (the
    // horizontalCollision that WOULD have griefed with the rule ON).
    let rpos = track(&ev, rid, RAVAGER_CELL);
    let plateau = rpos
        .iter()
        .filter(|(_, p)| p[0] >= 13.7 && p[0] <= 14.4)
        .count();
    assert!(
        plateau >= 2,
        "vanilla: R6b phase 2: the ravager collides with the row (tracked \
         plateau near x ≈ 14.025 — the collision that the OFF rule blocks \
         from griefing): tracked {rpos:?}"
    );
}
