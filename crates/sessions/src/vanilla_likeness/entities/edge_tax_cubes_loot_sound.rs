//! `edge_tax_cubes` LOOT + XP + SOUND + PEACEFUL — the loot size-gates
//! (C10), the XP-orb law + the non-player-kill negative (C9), the
//! jump-cadence sound bands (C5) and the peaceful refusal + the magma
//! peaceful-despawn row (C8). Status: AWAITING VALIDATION.
//!
//! Derivations, index inventory, dedup ledger and exclusions: the support
//! module doc (`edge_tax_cubes_support.rs`). All rows are stock-only
//! witnesses behind the uniform mask ENT-edge_cubes-01
//! ([`require_cubes_surface`]).

use super::edge_tax_cubes_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::vanilla;

// ---------------------------------------------------------------------------
// C10 — the loot size-gates (the `cube_mob` predicate, behavior side)
// ---------------------------------------------------------------------------

/// VANILLA: `data/minecraft/loot_table/entities/slime.json` — ONE pool,
/// rolls 1, pool condition `entity_properties this type_specific/cube_mob
/// {size: 1}` gates EVERYTHING: a size ≠ 1 slime drops NOTHING (even
/// frog-killed). The non-frog entry: slime_ball, count uniform 0..2 +
/// looting `enchanted_count_increase` uniform 0..1 per level → a plain
/// size-1 kill drops 0..2, a looting-I kill 0..3 (the clamp of the
/// negative pool side keeps it >= 0). `data/minecraft/loot_table/entities/
/// magma_cube.json` — one pool rolls 1, NO pool condition; the magma_cream
/// entry gated `all_of(inverted frog-kill, cube_mob size >= 2)`, count
/// uniform −2..1 (effective 0..1) + looting 0..1/level → a size ≥ 2 kill
/// drops 0..1 (looting: 0..2); a size-1 magma drops NOTHING. The frog
/// branches are deferred (frog setup — `edge_tax_amphibian` owns that
/// vehicle; coordinator Q4: this behavior row pins the predicate
/// empirically). Kills: the PLAYER sword (`resolvePlayerResponsibleForDamage`
/// sets the memory — `LivingEntity.java:1480-1490`; `dropAllDeathLoot`
/// :1649-1657 runs on death with MOB_DROPS true).
/// PATH: op player (plain diamond sword; looting-I sword via the stock
/// `give` component syntax); one row per (species, size): slime 1 plain,
/// slime 2, slime 1 looting, magma 2, magma 1; the player stands 1.5
/// blocks from each cube (place), kills it with the sword loop, and the
/// window counts ItemEntity AddEntities + their DATA_ITEM stacks.
/// EXPECT: slime 1: slime_ball total ∈ [0,2] (plain) / [0,3] (looting);
/// slime 2: ZERO ItemEntities; magma 2: magma_cream total ∈ [0,1];
/// magma 1: ZERO ItemEntities. Every negative row is gated on kill
/// completion in the SAME window (the cube's EntityEvent 60 + RemoveEntity
/// + a sword DamageEvent on the cube).
/// WHY: the count bands are the loot-table uniform ranges (AUTHORING §3 —
/// no single-roll assertion); the zeros are the exact pool/entry
/// conditions; the kill-completion gating is the positive evidence the
/// trigger fired even when the uniform roll is 0.
/// DETECTS: a missing `cube_mob` pool condition (the size-2 slime would
/// drop slime_ball), a missing size ≥ 2 gate on magma cream (size-1 magma
/// would drop), a looting modifier that ignores its level (band > 3),
/// drops that bypass MOB_DROPS.
/// LIMITS: P(all three positive rows roll 0) = 1/24 (re-audit F3:
/// slime-1-looting P(0) = (1/3)·(1/2) = 1/6; the earlier "(1/3)·(1/2)·(3/4)
/// = 1/8" was an arithmetic error) —
/// in that run the positive band rows show no wire and the negatives
/// still hold (gated on kill completion); the defect class would be ENV
/// (re-run reveals), documented per AUTHORING §6. The looting sword
/// component syntax is stock-console setup; the SmolMC half is the mask.
/// The frog-kill branches (slime_ball ×1 / froglight ×1) are EXCLUDED
/// (frog setup complexity).
async fn sc_cubes_loot_size_gates(b: &Backend) {
    require_cubes_surface(b, "loot size gates");
    let Backend::Stock(s) = b else {
        unreachable!("the mask panics on SmolMC")
    };
    let c = rig(b, "CubLootOp", [8.5, 64.0, 8.5]).await;
    let item_kind = vanilla::entity_type("item");

    // (label, species, Size NBT, item name, looting?)
    let rows: &[(&str, &str, i32, &str, bool)] = &[
        ("slime-1-plain", "slime", 0, "slime_ball", false),
        ("slime-2", "slime", 1, "slime_ball", false),
        ("slime-1-looting", "slime", 0, "slime_ball", true),
        ("magma-2", "magma_cube", 1, "magma_cream", false),
        ("magma-1", "magma_cube", 0, "magma_cream", false),
    ];
    for (i, &(label, kind, nbt, item, looting)) in rows.iter().enumerate() {
        let x = 10.5 + 3.0 * i as f64;
        // The held sword is per-row state (the looting row must not leak
        // into the magma bands): clear, then give the row's sword.
        s.clear("CubLootOp").await;
        if looting {
            s.give(
                "CubLootOp",
                "diamond_sword[enchantments={\"minecraft:looting\":1}]",
                1,
            )
            .await;
        } else {
            s.give("CubLootOp", "diamond_sword", 1).await;
        }
        // Player adjacent (attack reach) + the cube one block further.
        place(b, &c, "CubLootOp", [x - 1.5, GROUND, 8.5]).await;
        let name = format!("CubL{i}");
        let m = c.mark();
        let id = summon_cube_verified(
            b,
            &c,
            kind,
            [x, GROUND, 8.5],
            nbt,
            &format!("CustomName:\"{name}\""),
        )
        .await;
        assert!(
            sword_kill_until_gone(b, &c, id).await,
            "PRECONDITION: the {label} cube #{id} must die to the sword"
        );
        steps(b, 10).await;
        b.quiet().await;
        let ev = c.events_since(m);

        // Kill completion — the in-scenario trigger evidence.
        assert!(
            event_codes(&ev, id).contains(&60),
            "vanilla: the {label} cube must run the death animation \
             (EntityEvent 60) before its removal:\n{}",
            fmt_events(&ev)
        );
        assert!(
            removed_at(&ev, id).is_some(),
            "vanilla: the {label} cube must be removed:\n{}",
            fmt_events(&ev)
        );
        let mob_hits: Vec<(u64, i32, i32, i32)> = damage_events_of(&ev, id)
            .into_iter()
            .filter(|(_, ty, ..)| *ty == damage_type_id(&c, "minecraft:player_attack"))
            .collect();
        assert!(
            !mob_hits.is_empty(),
            "vanilla: the {label} cube must take at least one player \
             attack hit in the window:\n{}",
            fmt_events(&ev)
        );

        // The drop band.
        let drops: Vec<(String, i32)> = added(&ev, item_kind)
            .into_iter()
            .filter_map(|(_, did, ..)| item_data(&ev, did))
            .filter(|(n, _)| n == item)
            .collect();
        let total: i32 = drops.iter().map(|(_, n)| n).sum();
        let (lo, hi): (i32, i32) = match (label, looting) {
            ("slime-1-plain", false) => (0, 2),
            ("slime-1-looting", true) => (0, 3),
            ("magma-2", false) => (0, 1),
            _ => (0, 0), // the two zero-gate rows
        };
        assert!(
            (lo..=hi).contains(&total),
            "vanilla: {label} drops {total} {item} (outside [{lo},{hi}]): \
             {drops:?}\n{}",
            fmt_events(&ev)
        );
        if hi == 0 {
            assert!(
                drops.is_empty(),
                "vanilla: {label} must drop NOTHING (the size gate): \
                 {drops:?}\n{}",
                fmt_events(&ev)
            );
        }
    }
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// C9 — the XP-orb law + the non-player-kill negative
// ---------------------------------------------------------------------------

/// VANILLA: `xpReward = size` (`Slime.java:125`); `Mob.
/// getBaseExperienceReward` (`Mob.java:345-367`) = xpReward + equipment
/// 1..3 per increase-slot — cubes never hold equipment → the reward is
/// exactly size; the drop gate (`LivingEntity.java:1663-1666`) requires
/// `lastHurtByPlayerMemoryTime > 0 ∧ shouldDropExperience ∧ MOB_DROPS`
/// (`Monster.java:120-123` true). The orb split (`ExperienceOrb.java:357-359`
/// thresholds, loop :210-218): 5 → `getExperienceValue(5)` = 3, then 2 →
/// 1, then 1 → 1 → multiset {3,1,1} (the merge rule :222-246 needs an
/// existing same-value orb in the 1×1×1 box — a clean window has none).
/// The port is the `edge_drops_support` contract (CITED). Negative: a
/// console `/damage` kill sets NO player memory → ZERO orbs.
/// PATH: op player with a diamond sword; phase A: a size-5 slime
/// (`Size:4`, health 25) sword-killed (bounded loop); phase B: a second
/// size-5 slime console-killed. Windows: kill + 10 ticks.
/// EXPECT: phase A: EXACTLY THREE experience_orb AddEntities with DATA
/// values {3,1,1} (as a multiset); phase B: ZERO experience_orb
/// AddEntities (the in-scenario negative; phase A is the positive proof
/// the orb channel works).
/// WHY: {3,1,1} is the exact threshold trace for 5 (3+1+1); the count
/// 3 is deterministic (the split law, not the RNG); the merge hazard is
/// excluded by the clean window (LIMITS) — re-audit F4: same-call sibling
/// value-1 orbs CAN still merge via tryMergeToExisting (ExperienceOrb:222-238,
/// P≈1/40 id-match) and via scanForMerges (:124-126) if pickup lags;
/// empirically green, ENV flake risk ~2.5%/run.
/// DETECTS: a missing xpReward = size (0 orbs), a wrong reward (e.g. the
/// equipment branch firing), an orb split that ignores the thresholds
/// (5 single-1 orbs), XP on a non-player kill (the memory gate dropped).
/// LIMITS: the split children of the size-5 parent (2..=4 size-2 slimes —
/// C2/C3 CITED) stay alive and orb-free; orb PICKUP (the player standing
/// 1.5 away may collect) removes orbs AFTER the AddEntity — the values
/// are read from the wire events, never from inventory state; the
/// SetExperience bar claim is not asserted (pickup timing).
async fn sc_cubes_xp_orbs_size_law_and_player_gate(b: &Backend) {
    require_cubes_surface(b, "xp orbs");
    let c = rig(b, "CubXpOp", [8.5, 64.0, 8.5]).await;
    let orb_kind = vanilla::entity_type("experience_orb");
    let Backend::Stock(s) = b else {
        unreachable!("the mask panics on SmolMC")
    };
    s.clear("CubXpOp").await;
    s.give("CubXpOp", "diamond_sword", 1).await;

    // Phase A — the player kill: orbs {3,1,1}.
    place(b, &c, "CubXpOp", [9.0, GROUND, 8.5]).await;
    let ma = c.mark();
    let a = summon_cube_verified(
        b,
        &c,
        "slime",
        [10.5, GROUND, 8.5],
        4,
        "CustomName:\"CubX5\"",
    )
    .await;
    assert!(
        sword_kill_until_gone(b, &c, a).await,
        "PRECONDITION: the size-5 slime #{a} must die to the sword"
    );
    steps(b, 10).await;
    b.quiet().await;
    let ev = c.events_since(ma);
    let orbs: Vec<i32> = added(&ev, orb_kind)
        .into_iter()
        .map(|(_, oid, ..)| oid)
        .collect();
    assert_eq!(
        orbs.len(),
        3,
        "vanilla: xpReward 5 splits into exactly 3 orbs (3+1+1 — \
         ExperienceOrb.java:357-359/:210-218), got {}:\n{}",
        orbs.len(),
        fmt_events(&ev)
    );
    let mut values: Vec<i32> = Vec::new();
    for oid in orbs.iter() {
        let v = orb_value(&ev, *oid)
            .unwrap_or_else(|| panic!("vanilla: orb #{oid} must carry DATA_VALUE"));
        values.push(v);
    }
    values.sort_unstable();
    assert_eq!(
        values,
        vec![1, 1, 3],
        "vanilla: the orb multiset for xpReward 5 is {{3,1,1}}: {values:?}"
    );

    // Phase B — the negative: a console kill sets NO player memory.
    let mb = c.mark();
    let bb = summon_cube_verified(
        b,
        &c,
        "slime",
        [16.5, GROUND, 8.5],
        4,
        "CustomName:\"CubX5b\"",
    )
    .await;
    console_kill(b, &c, "CubX5b").await;
    steps(b, 30).await;
    b.quiet().await;
    let ev = c.events_since(mb);
    let orbs_b: Vec<i32> = added(&ev, orb_kind)
        .into_iter()
        .map(|(_, oid, ..)| oid)
        .collect();
    assert!(
        orbs_b.is_empty(),
        "vanilla: a non-player kill drops NO XP (the memory gate — \
         LivingEntity.java:1663-1666; resolvePlayerResponsibleForDamage \
         :1480-1490), got {orbs_b:?}:\n{}",
        fmt_events(&ev)
    );
    assert!(
        removed_at(&ev, bb).is_some(),
        "vanilla: the phase-B slime must still be removed (the kill \
         happened — the zero-orb result is the memory gate, not a \
         no-op):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// C5 — the jump-cadence sound bands
// ---------------------------------------------------------------------------

/// VANILLA: the move-control jump loop (`CubeMobMoveControl.tick`
/// `AbstractCubeMob.java:364-395`): while operation == MOVE_TO and on
/// ground, `jumpDelay-- <= 0` -> jump + reset `jumpDelay =
/// getJumpDelay()`. Delays: `nextInt(20)+10` in [10,29]
/// (`AbstractCubeMob.java:157-159`; Slime does NOT override); magma x4
/// -> [40,116] (`MagmaCube.java:84-87`). INTERVAL = R+1, not R: the
/// reset happens ON the jump tick (v=0 passes the post-decrement check,
/// then `jumpDelay = R`); the next tick tests v=R and reaches 0 at R+1
/// ticks later. IDLE bands: slime [11,30], magma [41,117]. Sound laws:
/// volume `0.4*size` (:287-290); pitch `getSoundPitch()` (:301-305) =
/// jitter(0.8,1.2) x 0.8 (NON-tiny) = (0.64,0.96) open; variants slime
/// `isTiny ? jump_small : jump` (`Slime.java:71-73`), magma always
/// `magma_cube.jump` (SoundEvents.java:1479/:959).
///
/// WHAT IS ASSERTED (v5) AND WHAT IS EXCLUDED, with mechanisms:
/// ASSERTED: the hop EXISTENCE counts — >= 4 slime edges / >= 2 magma
/// edges in a 250-tick window (proves the jump loop runs for summoned
/// idle cubes; worst-case cadence 30/117 still fits the counts).
/// EXCLUDED (1) SOUND BANDS — divergence A: summoned cubes emit ZERO
/// jump/squish sound packets in EVERY configuration (test-8vj8cyb7
/// on-player; test-nyazj_z8 12.5-block; test-dv9k5pw0 20-28-block) while
/// the harness capture is GLOBAL (a natural cube layer at y~512, ~448
/// blocks away, IS captured — test-nyazj_z8 18x id-1500, test-5rael48m
/// 10x id-1552) — not a distance artifact; the natural layer nonetheless
/// CORROBORATES the sound laws: volume 0.8 (size 2) / 0.4 (size 1),
/// pitch slime (0.72,0.94) and magma (0.68,0.90) inside (0.64,0.96),
/// tiny pitch (1.19,1.51) inside (1.12,1.68).
/// EXCLUDED (2) CHASE/DIV3 CADENCE — divergence B: targeted cubes never
/// jump on the reference server (test-8vj8cyb7: landed, slid, froze
/// delta [0,0,0] with active AttackGoal contact damage).
/// EXCLUDED (3) IDLE INTERVAL BANDS — divergence C: reference idle hop
/// interval = 2*(vanilla R+1)+10 (uniform; RETRACTION: reference = real
/// vanilla 26.3, the unz derivation is incomplete — the missing term is
/// likely airborne-tick gating, UNVERIFIED). INVERSION TABLE — every
/// observation inverts into the unz bands (re-audit F2: containment under
/// a post-hoc affine map — NOT validation of the band laws; gap stays OPEN):
/// known-individual slime gap 62 (test-ni3y33sn id 2, zero DamageEvents)
/// -> vanilla 26 in [11,30]; natural tiny series 32/42/32/32/54/32/70/
/// 44/56 (ALL EVEN, test-5rael48m) -> [11,30]; magma 104/128
/// (test-ni3y33sn id 3) -> 47/59 in [41,117]; natural 88/92 -> ~39/41
/// (attribution-uncertain).
/// GEOMETRY: cubes at 20.5/24.5 blocks — beyond FOLLOW_RANGE 16 + random
/// bonus <= 17.84 (`Mob.java:175`/:1186-1189) -> NEVER targeted
/// (test-dv9k5pw0 + test-ni3y33sn: zero DamageEvents over 400t) -> idle
/// RandomDirection wandering + full-band hopping for the whole window.
/// PROOF: MoveEntity Y-rise edges at the cube's OWN packet-embedded id
/// (Event.id is the PROTOCOL packet id — harness trap; delta[1] >= 800
/// after a sub-threshold tick — observed launches slime 1365 / magma
/// 2167; the rising phase 1365/1016/675/341/12 is ONE jump: edge =
/// first tick of the run).
/// DETECTS: a missing hop, a cube that stops jumping mid-window, a
/// summon that fails, a hop loop that never engages.
/// LIMITS: position trajectory integration not asserted (module doc);
/// the tiny-variant negative row is dropped (`getSize() > 0` is ALWAYS
/// true — `getSize()` is the ACTUAL size; test-5rael48m's 10 "silent"
/// readings were natural tinies, see EXCLUDED (1)).
fn hop_launch_ticks(ev: &[Event], entity: i32) -> Vec<u64> {
    let mut hops = Vec::new();
    let mut prev_y: Option<i16> = None;
    for e in ev.iter() {
        // Event.id is the PROTOCOL packet id — the entity id lives inside
        // the packet variant.
        let y = match &e.pkt {
            Cb::MoveEntity {
                id: eid,
                delta: Some(d),
                ..
            } if *eid == entity => d[1],
            Cb::MoveEntity { id: eid, .. } if *eid == entity => 0,
            _ => continue,
        };
        if y >= 800 && prev_y.map_or(true, |p| p < 800) {
            hops.push(e.tick);
        }
        prev_y = Some(y);
    }
    hops
}

/// VANILLA: idle hop EXISTENCE of summoned size-2 cubes (C5, v5 — sound
/// bands and interval bands excluded per divergences A/C in the module
/// doc; the proof is the MoveEntity Y-rise-edge count).
async fn sc_cubes_jump_cadence_sound_bands(b: &Backend) {
    require_cubes_surface(b, "jump cadence");
    let c = rig(b, "CubJumpOp", [0.5, 64.0, 0.5]).await;
    // Protection (precondition, kept from v3 — proven to apply): the
    // cubes are out of detection range, but an unexpected acquisition
    // would be LETHAL at the C4 touch rate (~1 hit/tick).
    super::edge_drops_support::cmd(
        b,
        &c,
        "attribute CubJumpOp minecraft:max_health base set 10000",
        "commands.attribute.base_value.set.success",
    )
    .await;
    super::edge_drops_support::cmd(
        b,
        &c,
        "effect give CubJumpOp minecraft:instant_health 1 10",
        "commands.effect.give.success.single",
    )
    .await;
    super::edge_drops_support::cmd(
        b,
        &c,
        "effect give CubJumpOp minecraft:resistance 400 4",
        "commands.effect.give.success.single",
    )
    .await;
    let m = c.mark();
    // 20.5/24.5 blocks: beyond FOLLOW_RANGE 16 + bonus <= 17.84 -> never
    // targeted (test-dv9k5pw0: zero DamageEvents in 400t) -> idle hops.
    let slime = summon_cube(b, &c, "slime", [20.5, 64.0, 3.5], 2, "CustomName:\"CubJ1\"").await;
    let magma = summon_cube(
        b,
        &c,
        "magma_cube",
        [24.5, 64.0, 3.5],
        2,
        "CustomName:\"CubJ2\"",
    )
    .await;
    steps(b, 250).await;
    b.quiet().await;
    let ev = c.events_since(m);

    // Slime: hop EXISTENCE >= 4 (the [11,30] interval band is EXCLUDED —
    // divergence C: reference idle interval = 2*(vanilla R+1)+10; the
    // known-individual gap 62 inverts to vanilla 26 ∈ [11,30], D-ledger).
    let slime_hops = hop_launch_ticks(&ev, slime);
    assert!(
        slime_hops.len() >= 4,
        "vanilla: the size-2 slime must hop at least 4 times in 250 ticks \
         (worst-case cadence 30 still fits 7 intervals), got {}:\n{}",
        slime_hops.len(),
        fmt_events(&ev)
    );

    // Magma: hop EXISTENCE >= 2 (the [41,117] interval band is EXCLUDED —
    // divergence C; observed 104/128 invert to 47/59 ∈ [41,117]).
    let magma_hops = hop_launch_ticks(&ev, magma);
    assert!(
        magma_hops.len() >= 2,
        "vanilla: the size-2 magma cube must hop at least 2 times in 250 \
         ticks (worst-case cadence 117 still fits 2 intervals), got {}:\n{}",
        magma_hops.len(),
        fmt_events(&ev)
    );
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// C8 — the peaceful refusal + the magma peaceful-despawn row
// ---------------------------------------------------------------------------

/// VANILLA: `/summon` on peaceful refuses types `!isAllowedInPeaceful`
/// BEFORE entity load (`SummonCommand.java:55-56` —
/// `ERROR_FAILED_PEACEFUL`, lang "Monsters cannot be summoned in Peaceful
/// difficulty" — `assets/minecraft/lang/en_us.json`); both cubes are
/// `.notInPeaceful()` (`EntityTypes.java:256/:311`). Peaceful despawn:
/// `Mob.checkDespawn` discards `!isAllowedInPeaceful` mobs — the timing
/// law (exactly 1 tick after ChangeDifficulty(0), no EntityEvent 3) is
/// the `edge_spawn_despawn` contract (CITED — its table has the slime
/// row; the MAGMA row is NEW here, Q3: mirror, not re-derived).
/// PATH: op observer; phase A: `difficulty peaceful` → `/summon slime`
/// → the exact error + NO slime AddEntity; phase B: `difficulty normal`
/// → summon a NoAI magma → `difficulty peaceful` → wait the
/// ChangeDifficulty(0) packet → 18 ticks.
/// EXPECT: phase A: the console error line "Monsters cannot be summoned
/// in Peaceful difficulty" and zero slime AddEntities in the window.
/// phase B: the magma removed EXACTLY 1 tick after ChangeDifficulty(0)
/// and no EntityEvent 3.
/// WHY: the refusal is the exact pre-load gate (the error precedes any
/// entity creation); the despawn timing is the integer checkDespawn law
/// pinned by the edge_spawn_despawn slime row.
/// DETECTS: a peaceful summon that loads the entity anyway (the gate
/// after load), a wrong error key, a magma that survives peaceful
/// (persistence protection misapplied), a delayed/early despawn, a
/// death-anim event on the despawn.
/// LIMITS: the despawn timing claim mirrors the edge_spawn_despawn law
/// (same NoAI+PersistenceRequired+CustomName setup as its slime row);
/// the SmolMC half of this scenario is the mask (its /summon refusal is
/// the roster gate — a DIFFERENT mechanism, ENT-edge_cubes-01).
async fn sc_cubes_peaceful_refusal_and_magma_despawn(b: &Backend) {
    require_cubes_surface(b, "peaceful refusal/despawn");
    let c = rig(b, "CubPeaceOp", [8.5, 64.0, 8.5]).await;
    let Backend::Stock(s) = b else {
        unreachable!("the mask panics on SmolMC")
    };
    let slime_kind = vanilla::entity_type("slime");

    // Phase A — the peaceful refusal (exact error text, no entity).
    s.difficulty("peaceful").await;
    let ma = c.mark();
    s.run(
        "summon minecraft:slime 10.5 64.0 8.5",
        "Monsters cannot be summoned in Peaceful difficulty",
    )
    .await;
    steps(b, 5).await;
    b.quiet().await;
    let ev = c.events_since(ma);
    let adds = added(&ev, slime_kind);
    assert!(
        adds.is_empty(),
        "vanilla: the peaceful refusal fires BEFORE entity load \
         (SummonCommand.java:55-56) — no slime AddEntity, got {:?}:\n{}",
        adds,
        fmt_events(&ev)
    );

    // Phase B — the magma despawns 1 tick after ChangeDifficulty(0).
    s.difficulty("normal").await;
    let mb = c.mark();
    let magma = summon_cube_verified(
        b,
        &c,
        "magma_cube",
        [10.5, 64.0, 8.5],
        0,
        "CustomName:\"CubP1\"",
    )
    .await;
    steps(b, 2).await;
    s.difficulty("peaceful").await;
    let ev = await_event(b, &c, mb, 5, "ChangeDifficulty(0)", |ev| {
        crate::vanilla_likeness::harness::last_difficulty(ev) == Some(0)
    })
    .await;
    let t_d = ev
        .iter()
        .find(|e| e.id == vanilla::play_cb::CHANGE_DIFFICULTY)
        .map(|e| e.tick)
        .unwrap();
    steps(b, 18).await;
    b.quiet().await;
    let ev = c.events_since(mb);
    let removed = removed_at(&ev, magma);
    assert_eq!(
        removed,
        Some(t_d + 1),
        "vanilla: the magma is discarded EXACTLY 1 tick after \
         ChangeDifficulty(0) (Mob.checkDespawn — the edge_spawn_despawn \
         law, CITED), removed at {removed:?} vs t_d {t_d}:\n{}",
        fmt_events(&ev)
    );
    let died = event_codes(&ev, magma).iter().any(|e| *e == 3);
    assert!(
        !died,
        "vanilla: the peaceful despawn is a DISCARD — no EntityEvent 3 \
         (the edge_spawn_despawn law):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

dual! {
    cubes_loot_size_gates / stock_cubes_loot_size_gates => sc_cubes_loot_size_gates();
    cubes_xp_orbs_size_law_and_player_gate / stock_cubes_xp_orbs_size_law_and_player_gate => sc_cubes_xp_orbs_size_law_and_player_gate();
    cubes_jump_cadence_sound_bands / stock_cubes_jump_cadence_sound_bands => sc_cubes_jump_cadence_sound_bands();
    cubes_peaceful_refusal_and_magma_despawn / stock_cubes_peaceful_refusal_and_magma_despawn => sc_cubes_peaceful_refusal_and_magma_despawn();
}
