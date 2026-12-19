//! `edge_tax_cubes` SIZE CORE — the deterministic Size-NBT surface:
//! C1 the boundary ladder (clamp rows, load-time health materialisation,
//! the 1024 health saturation, the magma armor saturation), C2 the split
//! gate negative (size-1) with the size-2 positive control in the same
//! scenario, C3 the split CHAIN (4→2→1→no-split) with child FULL health.
//! Status: AWAITING VALIDATION.
//!
//! Derivations, index inventory, dedup ledger and exclusions: the support
//! module doc (`edge_tax_cubes_support.rs`). All rows are stock-only
//! witnesses behind the uniform mask ENT-edge_cubes-01
//! ([`require_cubes_surface`]).

use super::edge_tax_cubes_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;

/// The console float format of `data get entity ... Health` for the
/// load-time health `h` (Java prints f32 with one decimal: 1.0 → "1.0f",
/// 1024.0 → "1024.0f" — Rust's `{}` would print "1"/"1024").
fn health_line(h: f32) -> String {
    format!("has the following entity data: {:.1}f", h)
}

// ---------------------------------------------------------------------------
// C1 — the Size-NBT boundary ladder + load-time health
// ---------------------------------------------------------------------------

/// VANILLA: the Size ladder end-to-end. `Size` NBT is an INT tag holding
/// size−1 (`AbstractCubeMob.java:105/:111`); the NBT summon path runs
/// `finalize=false` (`SummonCommand.java:45-46`) so the pre-state is
/// exactly the NBT (V2). `setSize` clamps the raw arg to [1,127] (:81),
/// sets MAX_HEALTH base = actual² (:94-96) — the RangedAttribute range
/// 1..1024 + `sanitizeValue` clamp the base (`Attributes.java:34`,
/// `RangedAttribute.java:31-34`) — MOVEMENT_SPEED base = 0.2F+0.1F·actual
/// widened (:87), and the load-time health = `setHealth(getFloatOr("Health",
/// getMaxHealth()))` AFTER the cube setSize (`LivingEntity.java:837` after
/// `AbstractCubeMob.java:111-112`) clamped to [0,max] (:1241-1242) →
/// health = clamp((N+1)², 1, 1024) — the clamp rides `getMaxHealth`'s
/// VALUE resolution (`AttributeInstance.getValue` :156/:187
/// `sanitizeValue`), NOT the stored base. Magma armor base = RAW
/// 3·(NBT+1) (`MagmaCube.java:65` uses the `size` ARG, not the clamped
/// actual) — `base get` reports the UNCLAMPED stored base
/// (`AttributeInstance.java:44/:47-49`: 381 for Size:126).
/// ATTACK_DAMAGE base = actual (`Slime.java:124`, `MagmaCube.java:64`).
/// PATH: op observer; one NoAI+PersistenceRequired summon per row with an
/// explicit `Size` tag + unique CustomName; pairing read (index 18/9,
/// absent = the defined default 1/1.0); stock console `data get ... Health`
/// + `attribute ... base get` per row.
/// EXPECT: per row: meta-18 == clamp(N+1,1,127) (absent when 1), pairing
/// health == clamp((N+1)²,1,1024) when size ≠ 1 (absent = 1.0 when size
/// 1), pre-tick `data get Health` == the same value, movement_speed/
/// attack_damage bases == the cited formulas, MAX_HEALTH base == the RAW
/// (N+1)² (1089 for Size:32, 16129 for Size:126+), magma armor base ==
/// the RAW 3·(NBT+1).
/// WHY: every expected value is the exact Java literal of the cited line
/// (float32 arithmetic then widen for the speed column; the self-check
/// pins the arithmetic). The base-vs-VALUE split was stock-observed:
/// Size:32 landed health 1024.0f WITH base 1089.0 (probe-i03rttaa).
/// DETECTS: a Size tag read as 1-based (off-by-one), a missing clamp
/// (size 0/200 rows), a health that ignores getMaxHealth (rows land at
/// 1.0), a max_health base that pre-clamps (Size:32 → 1024 instead of
/// 1089), a magma armor that uses the clamped actual (Size:126 → 30
/// instead of 381) or the NBT value instead of the arg (Size:−1 → −3).
/// LIMITS: stock-only (SmolMC has no /attribute and no cube surface — the
/// mask); the pairing reads are the wire side, the console reads the
/// server side of the SAME load; the natural-size RNG (`setSpawnSize`) is
/// NOT exercised (the NBT path skips finalize — V2/V7).
async fn sc_cubes_size_nbt_ladder_and_load_health(b: &Backend) {
    require_cubes_surface(b, "size ladder");
    let Backend::Stock(s) = b else {
        unreachable!("the mask panics on SmolMC")
    };
    let c = rig(b, "CubSzOp", [0.5, 64.0, 0.5]).await;

    // (Size NBT, meta18 (None = absent = 1), load health [clamped to the
    // 1..1024 VALUE range — AttributeInstance.getValue :156/:187 sanitize],
    // MAX_HEALTH RAW base console [`setBaseValue` stores the UNCLAMPED
    // actual² — AttributeInstance.java:47-49; `base get` reports the stored
    // base], speed base console, attack_damage base console) — slime rows.
    // The speed column is `(0.2F + 0.1F * actual) as f64` (self-check pinned).
    let slime_rows: &[(i32, Option<i32>, f32, &str, &str, &str)] = &[
        (-1, None, 1.0, "1.0", "0.30000001192092896", "1.0"),
        (0, None, 1.0, "1.0", "0.30000001192092896", "1.0"),
        (1, Some(2), 4.0, "4.0", "0.4000000059604645", "2.0"),
        (31, Some(32), 1024.0, "1024.0", "3.4000000953674316", "32.0"),
        (32, Some(33), 1024.0, "1089.0", "3.5", "33.0"),
        (
            126,
            Some(127),
            1024.0,
            "16129.0",
            "12.899999618530273",
            "127.0",
        ),
        (
            127,
            Some(127),
            1024.0,
            "16129.0",
            "12.899999618530273",
            "127.0",
        ),
        (
            200,
            Some(127),
            1024.0,
            "16129.0",
            "12.899999618530273",
            "127.0",
        ),
    ];
    for (i, &(nbt, meta, health, mh_base, speed, atk)) in slime_rows.iter().enumerate() {
        let name = format!("CubS{i}");
        let pos = [2.5 + 3.0 * i as f64, GROUND, 0.5];
        let mark = c.mark();
        let id =
            summon_cube_verified(b, &c, "slime", pos, nbt, &format!("CustomName:\"{name}\"")).await;
        let ev = c.events_since(mark);
        // Wire side: meta-18 (absent = 1) and the pairing health.
        assert_eq!(
            pair_int(&ev, id, CUBE_IDX_SIZE),
            meta,
            "vanilla: slime Size:{nbt} -> ID_SIZE (index 18) must be \
             clamp({}+1,1,127) = {:?} (None = absent = default 1):\n{}",
            nbt,
            meta,
            fmt_events(&ev)
        );
        let want_health_pair = if (nbt + 1).clamp(1, 127) == 1 {
            None
        } else {
            Some(health)
        };
        assert_eq!(
            pair_float(&ev, id, CUBE_IDX_HEALTH),
            want_health_pair,
            "vanilla: slime Size:{nbt} pairing health must be the load \
             max {health} (index 9; absent = default 1.0 when size 1):\n{}",
            fmt_events(&ev)
        );
        // Server side: the pre-tick Health + the attribute bases.
        let sel = format!("@e[name={name},limit=1]");
        let h = s
            .run(
                &format!("data get entity {sel} Health"),
                &health_line(health),
            )
            .await;
        assert!(
            h.contains(&health_line(health)),
            "vanilla: slime Size:{nbt} pre-tick Health must be {health}:\n{h}"
        );
        let ms = super::attr_base_support::base_get_line("movement_speed", &name, speed);
        s.run(
            &format!("attribute {sel} minecraft:movement_speed base get"),
            &ms,
        )
        .await;
        let mh = super::attr_base_support::base_get_line("max_health", &name, mh_base);
        s.run(
            &format!("attribute {sel} minecraft:max_health base get"),
            &mh,
        )
        .await;
        let ad = super::attr_base_support::base_get_line("attack_damage", &name, atk);
        s.run(
            &format!("attribute {sel} minecraft:attack_damage base get"),
            &ad,
        )
        .await;
    }

    // Magma rows: armor base = RAW 3·(NBT+1) — `MagmaCube.java:65` uses the
    // `size` ARG (not the clamped actual), and `base get` reports the
    // UNCLAMPED stored base (AttributeInstance.java:44/:47-49): 381 for
    // Size:126.
    let magma_rows: &[(i32, Option<i32>, f32, &str, &str, &str)] = &[
        (-1, None, 1.0, "0.30000001192092896", "0.0", "1.0"),
        (1, Some(2), 4.0, "0.4000000059604645", "6.0", "2.0"),
        (9, Some(10), 100.0, "1.2000000476837158", "30.0", "10.0"),
        (
            126,
            Some(127),
            1024.0,
            "12.899999618530273",
            "381.0",
            "127.0",
        ),
    ];
    for (i, &(nbt, meta, health, speed, armor, atk)) in magma_rows.iter().enumerate() {
        let name = format!("CubM{i}");
        let pos = [2.5 + 3.0 * i as f64, GROUND, 20.5];
        let mark = c.mark();
        let id = summon_cube_verified(
            b,
            &c,
            "magma_cube",
            pos,
            nbt,
            &format!("CustomName:\"{name}\""),
        )
        .await;
        let ev = c.events_since(mark);
        assert_eq!(
            pair_int(&ev, id, CUBE_IDX_SIZE),
            meta,
            "vanilla: magma Size:{nbt} -> ID_SIZE (index 18) must be \
             clamp({}+1,1,127) = {:?}:\n{}",
            nbt,
            meta,
            fmt_events(&ev)
        );
        let want_health_pair = if (nbt + 1).clamp(1, 127) == 1 {
            None
        } else {
            Some(health)
        };
        assert_eq!(
            pair_float(&ev, id, CUBE_IDX_HEALTH),
            want_health_pair,
            "vanilla: magma Size:{nbt} pairing health must be {health}:\n{}",
            fmt_events(&ev)
        );
        let sel = format!("@e[name={name},limit=1]");
        let h = s
            .run(
                &format!("data get entity {sel} Health"),
                &health_line(health),
            )
            .await;
        assert!(
            h.contains(&health_line(health)),
            "vanilla: magma Size:{nbt} pre-tick Health must be {health}:\n{h}"
        );
        let ms = super::attr_base_support::base_get_line("movement_speed", &name, speed);
        s.run(
            &format!("attribute {sel} minecraft:movement_speed base get"),
            &ms,
        )
        .await;
        let ar = super::attr_base_support::base_get_line("armor", &name, armor);
        s.run(&format!("attribute {sel} minecraft:armor base get"), &ar)
            .await;
        let ad = super::attr_base_support::base_get_line("attack_damage", &name, atk);
        s.run(
            &format!("attribute {sel} minecraft:attack_damage base get"),
            &ad,
        )
        .await;
    }
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// C2 — the split gate: size-1 negative + size-2 positive control
// ---------------------------------------------------------------------------

/// VANILLA: `AbstractCubeMob.remove` splits a removal ONLY when
/// `!isClientSide ∧ size > 1 ∧ isDeadOrDying` (`AbstractCubeMob.java:194`)
/// — a size-1 slime (`Size:0` → ID_SIZE 1) NEVER splits; a size-2 slime
/// splits into `getSplitCount` = `2 + nextInt(3)` ∈ 2..=4 (:219-221)
/// children of `halfSize = size / 2` = 1 (:197 — integer floor), each
/// `setSize(1, true)` (:215 — full health 1.0 = the default → absent on
/// the wire) snapped within `width/4` = ±0.26 of the parent (:202-203,
/// :216 — width 1.04 for size 2). The death itself: `tickDeath`
/// deathTime ≥ 20 → EntityEvent 60 + `remove(KILLED)`
/// (`LivingEntity.java:579-586`).
/// PATH: op observer; two phases in ONE scenario — phase A: size-1 slime
/// (NoAI+PersistenceRequired+CustomName) console-killed (`/damage ...
/// 1000.0`, generic source); phase B: size-2 slime, same kill. Windows:
/// removal (bounded 30) + 10 settle ticks each.
/// EXPECT: phase A: the parent is removed with EntityEvent 60 and ZERO
/// same-kind AddEntities in the whole window (the negative); phase B: the
/// parent removed + 2..=4 child AddEntities, each meta-18 ABSENT (= 1)
/// and within 1.5 blocks of the parent position (the positive control —
/// the in-scenario proof that the observation channel works).
/// WHY: the child count is the only RNG (bounded 2..=4 — AUTHORING §3
/// band form); the size-1 row is a guaranteed zero (the gate is exact).
/// DETECTS: a size-1 slime that splits (infinite loop / size-0 children),
/// a split gate that fires at size ≥ 1, children of the wrong size,
/// children spawned far away, a missing death animation event.
/// LIMITS: the split conversion's name/effect copy + the evt-60/removal
/// order are the `edge_conv` S4 contracts (CITED); the ±0.26 offsets are
/// asserted only as the ≤1.5 membership band (edge_conv precedent);
/// console kills set NO player memory (no XP claim here — C9 owns XP).
async fn sc_cubes_size1_no_split_size2_splits_control(b: &Backend) {
    require_cubes_surface(b, "split gate");
    let c = rig(b, "CubGateOp", [8.5, 64.0, 8.5]).await;
    let slime_kind = crate::vanilla_likeness::vanilla::entity_type("slime");

    // Phase A — the negative: size-1 never splits.
    let ma = c.mark();
    let tiny = summon_cube_verified(
        b,
        &c,
        "slime",
        [10.5, 64.0, 8.5],
        0,
        "CustomName:\"CubTiny\"",
    )
    .await;
    steps(b, 2).await;
    console_kill(b, &c, "CubTiny").await;
    await_event(b, &c, ma, 30, "the size-1 removal", |ev| {
        removed_at(ev, tiny).is_some()
    })
    .await;
    steps(b, 10).await;
    let ev = c.events_since(ma);
    let t_removed = removed_at(&ev, tiny).expect("the await just saw it");
    assert!(
        event_codes(&ev, tiny).contains(&60),
        "vanilla: the dying size-1 slime must broadcast EntityEvent 60 \
         (tickDeath deathTime >= 20, LivingEntity.java:579-586) before \
         its removal at {t_removed}:\n{}",
        fmt_events(&ev)
    );
    let children_a: Vec<i32> = added(&ev, slime_kind)
        .into_iter()
        .filter(|(_, id, ..)| *id != tiny)
        .map(|(_, id, ..)| id)
        .collect();
    assert!(
        children_a.is_empty(),
        "vanilla: a size-1 slime must NEVER split (AbstractCubeMob.java:194 \
         size > 1 gate) — zero same-kind AddEntities in the window, got \
         {children_a:?}:\n{}",
        fmt_events(&ev)
    );

    // Phase B — the positive control: size-2 splits into 2..=4 size-1.
    let mb = c.mark();
    let two = summon_cube_verified(
        b,
        &c,
        "slime",
        [14.5, 64.0, 8.5],
        1,
        "CustomName:\"CubTwo\"",
    )
    .await;
    steps(b, 2).await;
    console_kill(b, &c, "CubTwo").await;
    await_event(b, &c, mb, 30, "the size-2 removal", |ev| {
        removed_at(ev, two).is_some()
    })
    .await;
    steps(b, 10).await;
    let ev = c.events_since(mb);
    assert!(
        event_codes(&ev, two).contains(&60),
        "vanilla: EntityEvent 60 before the size-2 removal:\n{}",
        fmt_events(&ev)
    );
    let children: Vec<(u64, i32, [f64; 3], [f64; 3])> = added(&ev, slime_kind)
        .into_iter()
        .filter(|(_, id, ..)| *id != two)
        .collect();
    assert!(
        (2..=4).contains(&children.len()),
        "vanilla: a size-2 slime must split into 2 + nextInt(3) = 2..=4 \
         children (AbstractCubeMob.java:219-221), got {}:\n{}",
        children.len(),
        fmt_events(&ev)
    );
    for (_, cid, cpos, _) in children.iter() {
        assert_eq!(
            pair_int(&ev, *cid, CUBE_IDX_SIZE),
            None,
            "vanilla: size-2 children are halfSize = 2/2 = 1 (:197) -> \
             ID_SIZE 1 = the defined default -> ABSENT from the pairing \
             (child #{cid}):\n{}",
            fmt_events(&ev)
        );
        let dx = cpos[0] - 14.5;
        let dy = cpos[1] - 64.5;
        let dz = cpos[2] - 8.5;
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        assert!(
            dist <= 1.5,
            "vanilla: the size-2 child #{cid} snaps within width/4 of the \
             parent (:202-203/:216 — offsets ±0.26 + y+0.5), distance \
             {dist} > 1.5 at {cpos:?}:\n{}",
            fmt_events(&ev)
        );
    }
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// C3 — the split chain 4→2→1→no-split + child full health
// ---------------------------------------------------------------------------

/// VANILLA: the chain. A size-4 slime (`Size:3`) killed -> 2..=4 children
/// of `halfSize = 4/2 = 2` (`AbstractCubeMob.java:197`), each
/// `setSize(2, true)` (:215) -> FULL health `setHealth(getMaxHealth())`
/// (:88-90) = 4.0 (2² — `setCubeMobHealth` :94-96) — the wire shows
/// ID_SIZE 2 (index 18) AND health 4.0 (index 9, non-default). Killing
/// each size-2 child -> 2..=4 grandchildren of halfSize 1 (absent-18
/// sentinel, health 1.0 = default -> absent). Killing one size-1
/// grandchild -> ZERO further splits (:194 gate).
/// PATH: op observer; one size-4 mom (NoAI+PersistenceRequired+CustomName
/// "CubMom"); console-kill rounds separated by bounded windows; children
/// inherit the mom's CustomName (convertCommon — `edge_conv` S4 CITED),
/// so each round renames exactly one remaining "CubMom" via
/// `data merge entity @e[name=CubMom,limit=1] {CustomName:"CubKidK"}`
/// before killing that name (deterministic per-child targeting).
/// EXPECT: round 1: mom removed (evt 60) + 2..=4 children each meta-18
/// == 2 AND pairing health == 4.0 AND within 1.5 of the mom; round 2:
/// per killed child: removed + 2..=4 grandchildren each meta-18 ABSENT
/// (= 1); round 3: the renamed size-1 grandchild removed + ZERO
/// AddEntities afterwards.
/// WHY: the per-round counts are the only RNG (bands 2..=4); the child
/// health 4.0 is exact (setSize(half, true) full-health law — the NEW
/// assertion vs `edge_conv`/`mobs_deep`, which check count/size only).
/// DETECTS: a split chain that stops at depth 1 (children not killable /
/// grandchildren absent), children spawned at partial health (updateHealth
/// dropped), a size-1 grandchild that splits, a wrong halfSize floor
/// (4→3→1 would show meta 3... — the 2 assertion rejects it).
/// LIMITS: the rename channel (`data merge`) is SETUP only — it changes
/// the CustomName (index 2), never the size/health under test; the
/// conversion's name copy is CITED (edge_conv S4), not re-asserted; the
/// 20-tick death animation sits inside every bounded window.
async fn sc_cubes_split_chain_depth_and_child_full_health(b: &Backend) {
    require_cubes_surface(b, "split chain");
    let c = rig(b, "CubChainOp", [8.5, 64.0, 8.5]).await;
    let slime_kind = crate::vanilla_likeness::vanilla::entity_type("slime");

    let m = c.mark();
    let mom = summon_cube_verified(
        b,
        &c,
        "slime",
        [10.5, 64.0, 8.5],
        3,
        "CustomName:\"CubMom\"",
    )
    .await;
    steps(b, 2).await;

    // Round 1 — the size-4 mom splits into size-2 children at FULL health.
    console_kill(b, &c, "CubMom").await;
    await_event(b, &c, m, 30, "the mom removal", |ev| {
        removed_at(ev, mom).is_some()
    })
    .await;
    steps(b, 10).await;
    let ev = c.events_since(m);
    assert!(
        event_codes(&ev, mom).contains(&60),
        "vanilla: EntityEvent 60 before the mom removal:\n{}",
        fmt_events(&ev)
    );
    let kids: Vec<(u64, i32, [f64; 3], [f64; 3])> = added(&ev, slime_kind)
        .into_iter()
        .filter(|(_, id, ..)| *id != mom)
        .collect();
    assert!(
        (2..=4).contains(&kids.len()),
        "vanilla: the size-4 mom splits into 2..=4 children, got {}:\n{}",
        kids.len(),
        fmt_events(&ev)
    );
    for (_, kid, kpos, _) in kids.iter() {
        assert_eq!(
            pair_int(&ev, *kid, CUBE_IDX_SIZE),
            Some(2),
            "vanilla: size-4 children are halfSize = 4/2 = 2 (:197) -> \
             ID_SIZE 2 at index 18 (child #{kid}):\n{}",
            fmt_events(&ev)
        );
        assert_eq!(
            pair_float(&ev, *kid, CUBE_IDX_HEALTH),
            Some(4.0),
            "vanilla: setSize(2, true) sets FULL health (:215 -> :88-90) \
             = 2² = 4.0 (index 9) — child #{kid}:\n{}",
            fmt_events(&ev)
        );
        let dx = kpos[0] - 10.5;
        let dy = kpos[1] - 64.5;
        let dz = kpos[2] - 8.5;
        assert!(
            (dx * dx + dy * dy + dz * dz).sqrt() <= 1.5,
            "vanilla: the size-4 child #{kid} snaps within width/4 of the \
             mom (:202-203/:216):\n{}",
            fmt_events(&ev)
        );
    }

    // Round 2 — every size-2 child splits into size-1 grandchildren.
    // The children inherited the mom's name (convertCommon — CITED);
    // rename one at a time for deterministic targeting.
    let mut grand_total = 0usize;
    for (k, (_, kid, _, _)) in kids.iter().enumerate() {
        let kid_name = format!("CubKid{k}");
        super::edge_drops_support::cmd(
            b,
            &c,
            &format!("data merge entity @e[name=CubMom,limit=1] {{CustomName:\"{kid_name}\"}}"),
            "commands.data.entity.modified",
        )
        .await;
        let mk = c.mark();
        console_kill(b, &c, &kid_name).await;
        await_event(
            b,
            &c,
            mk,
            30,
            &format!("the size-2 child #{kid} removal"),
            |ev| removed_at(ev, *kid).is_some(),
        )
        .await;
        steps(b, 10).await;
        let ev = c.events_since(mk);
        let grs: Vec<i32> = added(&ev, slime_kind)
            .into_iter()
            .filter(|(_, id, ..)| *id != *kid)
            .map(|(_, id, ..)| id)
            .collect();
        assert!(
            (2..=4).contains(&grs.len()),
            "vanilla: the size-2 child #{kid} splits into 2..=4 size-1 \
             grandchildren, got {}:\n{}",
            grs.len(),
            fmt_events(&ev)
        );
        for gid in grs.iter() {
            assert_eq!(
                pair_int(&ev, *gid, CUBE_IDX_SIZE),
                None,
                "vanilla: grandchildren are halfSize = 2/2 = 1 (:197) -> \
                 ID_SIZE 1 = default -> ABSENT (grandchild #{gid} of \
                 #{kid}):\n{}",
                fmt_events(&ev)
            );
        }
        grand_total += grs.len();
    }
    assert!(
        grand_total >= 2,
        "vanilla: the chain produced {grand_total} grandchildren (>= 2)"
    );

    // Round 3 — one size-1 grandchild: removal, ZERO further splits.
    // The grandchildren inherited their (renamed) parent's name; pick one
    // and give it a fresh name for deterministic targeting.
    let m3 = c.mark();
    super::edge_drops_support::cmd(
        b,
        &c,
        "data merge entity @e[name=CubKid0,limit=1] {CustomName:\"CubG\"}",
        "commands.data.entity.modified",
    )
    .await;
    console_kill(b, &c, "CubG").await;
    steps(b, 30).await;
    let ev = c.events_since(m3);
    let new_adds: Vec<i32> = added(&ev, slime_kind)
        .into_iter()
        .map(|(_, id, ..)| id)
        .collect();
    assert!(
        new_adds.is_empty(),
        "vanilla: a size-1 grandchild must NEVER split (:194 size > 1 \
         gate) — zero AddEntities in the round-3 window, got {new_adds:?}:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

dual! {
    cubes_size_nbt_ladder_and_load_health / stock_cubes_size_nbt_ladder_and_load_health => sc_cubes_size_nbt_ladder_and_load_health();
    cubes_size1_no_split_size2_splits_control / stock_cubes_size1_no_split_size2_splits_control => sc_cubes_size1_no_split_size2_splits_control();
    cubes_split_chain_depth_and_child_full_health / stock_cubes_split_chain_depth_and_child_full_health => sc_cubes_split_chain_depth_and_child_full_health();
}
