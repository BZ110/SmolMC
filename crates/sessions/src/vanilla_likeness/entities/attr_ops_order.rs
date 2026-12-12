//! H3 attribute-system slice C: modifier-operation ordering, computed values
//! and sanitizeValue clamping. Status: Awaiting validation.
//!
//! VANILLA ordering (`world/entity/ai/attributes/AttributeInstance.java`
//! `calculateValue` :165-188), in Java double semantics:
//! 1. `base = getBaseValue()`; every ADD_VALUE modifier is summed onto
//!    `base` (:170-172);
//! 2. `result = base` (the POST-ADD base); every ADD_MULTIPLIED_BASE
//!    modifier contributes `base * amount` (:179-181) — the post-ADD base,
//!    not the original one;
//! 3. every ADD_MULTIPLIED_TOTAL modifier multiplies `result *= 1 + amount`
//!    (:183-185);
//! 4. the result passes `Attribute.sanitizeValue` (:187) —
//!    `RangedAttribute.sanitizeValue` (RangedAttribute.java:31-34):
//!    NaN -> min, else `Mth.clamp(value, min, max)`.
//! The wire (`ClientboundUpdateAttributesPacket`) carries base + modifier
//! list, NOT the computed value; the computed value is observable through
//! `/attribute <t> <attr> get` (`AttributeCommand.java:48-49, 107-115`:
//! `getAttributeValue` -> `AttributeInstance.getValue` -> cached
//! `calculateValue`) whose console feedback is lang
//! `commands.attribute.value.get.success` = "The value of attribute %s for
//! entity %s is %s" with `Double.toString`.
//! `setBaseValue` (AttributeInstance.java:47-52) does NOT sanitize: the wire
//! base and `base get` report the RAW value; only the computed `get` clamps.
//!
//! SmolMC has no `/attribute` command, so every computed-value assertion here
//! is a stock-only witness; the ordering contract that IS backend-neutral
//! (the wire modifier rows and their insertion order) runs dual. SmolMC-side
//! reds are the known MISSING family.
use super::edge_phys_support::*;
use crate::vanilla_likeness::harness::Client;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::vanilla;

/// Generic SmolMC feedback key prefix for `/attribute` (see
/// attr_base_negatives::SMOL_KEY rationale).
const SMOL_KEY: &str = "commands.attribute.";

async fn attr_cmd(b: &Backend, w: &Client, command: &str, stock_line: &str) {
    cmd(b, w, command, stock_line, SMOL_KEY).await;
}

/// VANILLA: post-add-base discrimination. base 2, ADD_VALUE +3,
///   ADD_MULTIPLIED_BASE +0.5 -> ((2+3) + (2+3)*0.5) = 7.5.
///   A mutant multiplying the PRE-ADD base gives 2*1.5 + 3 = 6.0; 7.5 is
///   produced only by calculateValue's post-ADD base (:179-181 iterates over
///   the base AFTER the ADD_VALUE loop :170-172 accumulated onto it).
///   NOTE (mathematical identity): with a single multiplier, BASEMUL-over-
///   post-add-base equals TOTAL semantics ((B+a)(1+m) either way), so the
///   computed value cannot distinguish op 1 from op 2 — the op-ID distinction
///   is asserted on the WIRE (op 1 vs op 2) by
///   `op_order_full_combination_syncs_modifier_rows` instead.
/// PATH: `attribute ... base set 2` -> `modifier add ... add_value` ->
///   `modifier add ... add_multiplied_base` -> `... get`.
/// EXPECT: "The value of attribute Speed for entity AttrBM is 7.5".
/// WHY: AttributeInstance.calculateValue :170-181: base becomes 5, then
///   result += base(5) * 0.5 = 2.5 -> 7.5.
/// DETECTS: pre-add-base BASE multiplication, ADD ignored or applied twice,
///   clamp interference (7.5 is inside [0, 1024], so no clamp can mask it).
/// LIMITS: stock-only (SmolMC lacks `/attribute`); fresh named cow, no other
///   modifiers.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_witness_op_order_base_multiplier_uses_post_add_base() {
    let b = Backend::stock("smolmc-flat").await;
    // watcher() joins an observer (which loads the chunks the @e[name=...]
    // selectors scan), disables natural spawning, FREEZES the tick loop and
    // parks the observer at W_POS (edge_phys_support.rs:96-121) — the explicit
    // freeze of the first revision is replaced by this proven setup.
    let _w = watcher(&b).await;
    let Backend::Stock(s) = &b else {
        unreachable!()
    };
    let nbt = "{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"AttrBM\"}";
    s.summon("minecraft:cow", [SITE_X, GROUND, SITE_Z], Some(nbt))
        .await;
    let sel = "@e[name=AttrBM,limit=1]";
    s.run(
        &format!("attribute {sel} minecraft:movement_speed base set 2"),
        "The base value for attribute Speed for entity AttrBM set to 2.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:movement_speed modifier add custom:add3 3 add_value"),
        "Added modifier custom:add3 to attribute Speed for entity AttrBM",
    )
    .await;
    s.run(
        &format!(
            "attribute {sel} minecraft:movement_speed modifier add custom:bm 0.5 add_multiplied_base"
        ),
        "Added modifier custom:bm to attribute Speed for entity AttrBM",
    )
    .await;
    let line = s
        .run(
            &format!("attribute {sel} minecraft:movement_speed get"),
            "The value of attribute Speed for entity AttrBM is 7.5",
        )
        .await;
    assert!(line.contains("is 7.5"), "unexpected value line: {line}");
}

/// VANILLA: TOTAL-after-ADD discrimination. base 2, ADD_VALUE +3,
///   ADD_MULTIPLIED_TOTAL +1.0 (x2) -> (2+3)*(1+1) = 10.0. A mutant applying
///   TOTAL before ADD gives 2*2+3 = 7.0; TOTAL adding instead of multiplying
///   gives 2+3+... = 6.0 (amount 1 added: 2+3+1 = 6). Only 10.0 matches
///   calculateValue :183-185 (`result *= 1 + amount`).
/// EXPECT: "The value of attribute Speed for entity AttrTA is 10.0".
/// DETECTS: TOTAL applied pre-ADD, TOTAL used as `amount` not `1+amount`,
///   TOTAL skipped.
/// LIMITS: stock-only; fresh named cow.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_witness_op_order_total_after_add() {
    let b = Backend::stock("smolmc-flat").await;
    // watcher() joins an observer (which loads the chunks the @e[name=...]
    // selectors scan), disables natural spawning, FREEZES the tick loop and
    // parks the observer at W_POS (edge_phys_support.rs:96-121) — the explicit
    // freeze of the first revision is replaced by this proven setup.
    let _w = watcher(&b).await;
    let Backend::Stock(s) = &b else {
        unreachable!()
    };
    let nbt = "{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"AttrTA\"}";
    s.summon("minecraft:cow", [SITE_X + 4.0, GROUND, SITE_Z], Some(nbt))
        .await;
    let sel = "@e[name=AttrTA,limit=1]";
    s.run(
        &format!("attribute {sel} minecraft:movement_speed base set 2"),
        "The base value for attribute Speed for entity AttrTA set to 2.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:movement_speed modifier add custom:add3 3 add_value"),
        "Added modifier custom:add3 to attribute Speed for entity AttrTA",
    )
    .await;
    s.run(
        &format!(
            "attribute {sel} minecraft:movement_speed modifier add custom:tm 1 add_multiplied_total"
        ),
        "Added modifier custom:tm to attribute Speed for entity AttrTA",
    )
    .await;
    let line = s
        .run(
            &format!("attribute {sel} minecraft:movement_speed get"),
            "The value of attribute Speed for entity AttrTA is 10.0",
        )
        .await;
    assert!(line.contains("is 10.0"), "unexpected value line: {line}");
}

/// VANILLA: single-op and multi-modifier sums. Cow "AttrAdd": base 2 + ADD 3
///   -> 5.0. Cow "AttrTot": base 2 * (1+0.5) -> 3.0 (TOTAL alone: no ADD,
///   result = base*(1+amount)). Cow "AttrMulti": base 2, ADD +1, ADD +2
///   (summed, :170-172), BASEMUL 0.25 and 0.5 (both against the POST-ADD base
///   5, :179-181) -> 5 + 5*0.25 + 5*0.5 = 8.75.
/// EXPECT: the three exact `get` lines 5.0 / 3.0 / 8.75, plus
///   `modifier value get custom:b2` = 0.5 ("The value of modifier %s on
///   attribute %s for entity %s is %s", lang
///   commands.attribute.modifier.value.get.success).
/// WHY: 8.75 rejects "only the first/last modifier per operation counted"
///   (7.5 / 6.25), pre-add-base BASEMUL (2*0.75+3 = 4.5), and BASE-as-TOTAL
///   misuse.
/// DETECTS: per-operation dedup, wrong sum order, TOTAL/ADD confusion.
/// LIMITS: stock-only; three fresh named cows on one server.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_witness_op_order_single_and_multiple_modifiers() {
    let b = Backend::stock("smolmc-flat").await;
    // watcher() joins an observer (which loads the chunks the @e[name=...]
    // selectors scan), disables natural spawning, FREEZES the tick loop and
    // parks the observer at W_POS (edge_phys_support.rs:96-121) — the explicit
    // freeze of the first revision is replaced by this proven setup.
    let _w = watcher(&b).await;
    let Backend::Stock(s) = &b else {
        unreachable!()
    };
    // ADD only.
    s.summon(
        "minecraft:cow",
        [SITE_X, GROUND, SITE_Z],
        Some("{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"AttrAdd\"}"),
    )
    .await;
    let sel = "@e[name=AttrAdd,limit=1]";
    s.run(
        &format!("attribute {sel} minecraft:movement_speed base set 2"),
        "The base value for attribute Speed for entity AttrAdd set to 2.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:movement_speed modifier add custom:add3 3 add_value"),
        "Added modifier custom:add3 to attribute Speed for entity AttrAdd",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:movement_speed get"),
        "The value of attribute Speed for entity AttrAdd is 5.0",
    )
    .await;
    // TOTAL only.
    s.summon(
        "minecraft:cow",
        [SITE_X + 4.0, GROUND, SITE_Z],
        Some("{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"AttrTot\"}"),
    )
    .await;
    let sel = "@e[name=AttrTot,limit=1]";
    s.run(
        &format!("attribute {sel} minecraft:movement_speed base set 2"),
        "The base value for attribute Speed for entity AttrTot set to 2.0",
    )
    .await;
    s.run(
        &format!(
            "attribute {sel} minecraft:movement_speed modifier add custom:tot05 0.5 add_multiplied_total"
        ),
        "Added modifier custom:tot05 to attribute Speed for entity AttrTot",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:movement_speed get"),
        "The value of attribute Speed for entity AttrTot is 3.0",
    )
    .await;
    // Two ADDs + two BASEMULs.
    s.summon(
        "minecraft:cow",
        [SITE_X + 8.0, GROUND, SITE_Z],
        Some("{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"AttrMulti\"}"),
    )
    .await;
    let sel = "@e[name=AttrMulti,limit=1]";
    s.run(
        &format!("attribute {sel} minecraft:movement_speed base set 2"),
        "The base value for attribute Speed for entity AttrMulti set to 2.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:movement_speed modifier add custom:a1 1 add_value"),
        "Added modifier custom:a1 to attribute Speed for entity AttrMulti",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:movement_speed modifier add custom:a2 2 add_value"),
        "Added modifier custom:a2 to attribute Speed for entity AttrMulti",
    )
    .await;
    s.run(
        &format!(
            "attribute {sel} minecraft:movement_speed modifier add custom:b1 0.25 add_multiplied_base"
        ),
        "Added modifier custom:b1 to attribute Speed for entity AttrMulti",
    )
    .await;
    s.run(
        &format!(
            "attribute {sel} minecraft:movement_speed modifier add custom:b2 0.5 add_multiplied_base"
        ),
        "Added modifier custom:b2 to attribute Speed for entity AttrMulti",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:movement_speed modifier value get custom:b2"),
        "The value of modifier custom:b2 on attribute Speed for entity AttrMulti is 0.5",
    )
    .await;
    let line = s
        .run(
            &format!("attribute {sel} minecraft:movement_speed get"),
            "The value of attribute Speed for entity AttrMulti is 8.75",
        )
        .await;
    assert!(line.contains("is 8.75"), "unexpected value line: {line}");
}

/// VANILLA: full combination ((2+3) + (2+3)*0.5) * (1+1) = 15.0, observed on
///   the WIRE: after each `modifier add` the resync carries the movement_speed
///   row with base 2.0 and the modifiers in INSERTION order
///   (`AttributeInstance.modifierById` is an `Object2ObjectArrayMap`,
///   AttributeInstance.java:26; the packet serializes `getModifiers()` =
///   `modifierById.values()`, ClientboundUpdateAttributesPacket.java:34).
/// EXPECT: dual — the final UpdateAttributes row for the cow is
///   (movement_speed, 2.0, [(custom:add3, 3.0, op 0), (custom:bm05, 0.5, op
///   1), (custom:tm1, 1.0, op 2)]) in that exact order; an earlier packet
///   already carried (movement_speed, 2.0, [(custom:add3, 3.0, 0)]).
/// WHY: op ids come from `AttributeModifier.Operation` (ADD_VALUE 0,
///   ADD_MULTIPLIED_BASE 1, ADD_MULTIPLIED_TOTAL 2, AttributeModifier.java:28);
///   15.0 itself is asserted stock-side in
///   `stock_witness_op_order_full_combination_value`.
/// DETECTS: wrong op ids, modifiers dropped/reordered on resync, base
///   mutation not synced.
/// LIMITS: stock honours the summon NBT; SmolMC lacks `/attribute` (red
///   MISSING) and ignores summon NBT (ENT-edge_sync-04 family).
async fn full_combination_wire(b: &Backend) {
    let w = watcher(b).await;
    let mark = w.mark();
    let cow = summon(
        b,
        &w,
        "cow",
        [SITE_X, GROUND, SITE_Z],
        "{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"AttrFull\"}",
    )
    .await;
    let sel = "@e[name=AttrFull,limit=1]";
    let ms = vanilla::attribute("movement_speed");
    attr_cmd(
        b,
        &w,
        &format!("attribute {sel} minecraft:movement_speed base set 2"),
        "The base value for attribute Speed for entity AttrFull set to 2.0",
    )
    .await;
    attr_cmd(
        b,
        &w,
        &format!("attribute {sel} minecraft:movement_speed modifier add custom:add3 3 add_value"),
        "Added modifier custom:add3 to attribute Speed for entity AttrFull",
    )
    .await;
    // First sync after the ADD: base 2.0 with exactly the one modifier.
    b.until(
        &w,
        8,
        "UpdateAttributes cow movement_speed [(custom:add3, 3.0, 0)]",
        |st| {
            st.events[mark..].iter().any(|e| match &e.pkt {
                Cb::UpdateAttributes { id, values } if *id == cow => values.iter().any(|v| {
                    v.attribute == ms
                        && (v.base - 2.0).abs() < 1e-12
                        && v.modifiers == vec![("custom:add3".to_string(), 3.0_f64, 0_i32)]
                }),
                _ => false,
            })
        },
    )
    .await;
    attr_cmd(
        b,
        &w,
        &format!(
            "attribute {sel} minecraft:movement_speed modifier add custom:bm05 0.5 add_multiplied_base"
        ),
        "Added modifier custom:bm05 to attribute Speed for entity AttrFull",
    )
    .await;
    attr_cmd(
        b,
        &w,
        &format!(
            "attribute {sel} minecraft:movement_speed modifier add custom:tm1 1 add_multiplied_total"
        ),
        "Added modifier custom:tm1 to attribute Speed for entity AttrFull",
    )
    .await;
    // Final sync: all three modifiers, insertion order.
    let want: Vec<(String, f64, i32)> = vec![
        ("custom:add3".to_string(), 3.0, 0),
        ("custom:bm05".to_string(), 0.5, 1),
        ("custom:tm1".to_string(), 1.0, 2),
    ];
    b.until(
        &w,
        8,
        "UpdateAttributes cow movement_speed full ordered modifier list",
        move |st| {
            st.events[mark..].iter().any(|e| match &e.pkt {
                Cb::UpdateAttributes { id, values } if *id == cow => values.iter().any(|v| {
                    v.attribute == ms && (v.base - 2.0).abs() < 1e-12 && v.modifiers == want
                }),
                _ => false,
            })
        },
    )
    .await;
    w.assert_healthy();
}

dual! {
    op_order_full_combination_syncs_modifier_rows / stock_witness_op_order_full_combination_syncs_modifier_rows => full_combination_wire();
}

/// VANILLA: the computed value of the full combination,
///   ((2+3) + (2+3)*0.5) * (1+1) = 15.0, via
///   `AttributeInstance.getValue` -> `calculateValue` (:156-188) ->
///   `getAttributeValue` feedback lang commands.attribute.value.get.success.
/// EXPECT: "The value of attribute Speed for entity AttrV is 15.0".
/// WHY: swapped orders give different numbers: BASEMUL on the pre-add base
///   (2*1.5+3)*2 = 12.0; TOTAL applied before ADD ((2*2)+3+2*0.5) = 9.5;
///   TOTAL-as-amount ((2+3)+2*0.5)+(2+3)+1*... != 15.0 — 15.0 pins the
///   vanilla sequence. (BASEMUL-vs-TOTAL equivalence for a single multiplier
///   is the mathematical identity noted in
///   `stock_witness_op_order_base_multiplier_uses_post_add_base`; the op IDs
///   are pinned on the wire by the dual test.)
/// DETECTS: any reordering of the three operations, a missing operation.
/// LIMITS: stock-only (SmolMC lacks `/attribute`); fresh named cow.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_witness_op_order_full_combination_value() {
    let b = Backend::stock("smolmc-flat").await;
    // watcher() joins an observer (which loads the chunks the @e[name=...]
    // selectors scan), disables natural spawning, FREEZES the tick loop and
    // parks the observer at W_POS (edge_phys_support.rs:96-121) — the explicit
    // freeze of the first revision is replaced by this proven setup.
    let _w = watcher(&b).await;
    let Backend::Stock(s) = &b else {
        unreachable!()
    };
    let nbt = "{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"AttrV\"}";
    s.summon("minecraft:cow", [SITE_X, GROUND, SITE_Z], Some(nbt))
        .await;
    let sel = "@e[name=AttrV,limit=1]";
    s.run(
        &format!("attribute {sel} minecraft:movement_speed base set 2"),
        "The base value for attribute Speed for entity AttrV set to 2.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:movement_speed modifier add custom:add3 3 add_value"),
        "Added modifier custom:add3 to attribute Speed for entity AttrV",
    )
    .await;
    s.run(
        &format!(
            "attribute {sel} minecraft:movement_speed modifier add custom:bm05 0.5 add_multiplied_base"
        ),
        "Added modifier custom:bm05 to attribute Speed for entity AttrV",
    )
    .await;
    s.run(
        &format!(
            "attribute {sel} minecraft:movement_speed modifier add custom:tm1 1 add_multiplied_total"
        ),
        "Added modifier custom:tm1 to attribute Speed for entity AttrV",
    )
    .await;
    let line = s
        .run(
            &format!("attribute {sel} minecraft:movement_speed get"),
            "The value of attribute Speed for entity AttrV is 15.0",
        )
        .await;
    assert!(line.contains("is 15.0"), "unexpected value line: {line}");
}

/// VANILLA: sanitizeValue clamping and the RAW wire/base value.
///   `RangedAttribute.sanitizeValue` (RangedAttribute.java:31-34):
///   NaN -> min, else `Mth.clamp(value, min, max)`; applied only in
///   `calculateValue` (AttributeInstance.java:187). `setBaseValue` (:47-52)
///   stores the raw double.
/// EXPECT (stock console):
///   - AttrHi: max_health base 1000 + ADD 100 -> `get` 1024.0 (max_health
///     max 1024, Attributes.java:34) while `base get` still reports 1000.0;
///   - AttrLo: movement_speed base 0.5 + ADD -1 -> `get` 0.0 (min 0);
///   - AttrRaw: armor base set -5 -> `base get` -5.0 (raw) but `get` 0.0
///     (armor min 0, Attributes.java:12);
///   - AttrBnd: max_health base 1 -> `get` 1.0; base 0 -> `get` 1.0 (clamped
///     at min) with `base get` 0.0; base 1024 -> `get` 1024.0;
///   - AttrBnd2: movement_speed base 0 -> `get` 0.0 (exactly at min, no
///     modifier involved).
/// WHY: clamp is `min <= v <= max` with the boundary values themselves
///   unclamped (Mth.clamp keeps in-range values); out-of-range results snap
///   to the nearest bound.
/// DETECTS: clamping applied to the stored base (wire/base get), clamping
///   skipped on `get`, off-by-one at the bounds, min/max swapped.
/// LIMITS: stock-only; NaN cannot be injected through `/attribute` —
///   PROBED 2026-12-11 (validator A-1, log `attr_probe_b1a1b.log`):
///   `base set NaN` is rejected at the command parser (observed
///   "System chat: Expected double") and the base stays untouched, so
///   `RangedAttribute.sanitizeValue` NaN→min (RangedAttribute.java:32-34)
///   is unreachable through the command surface (resolved — no longer an
///   open question); fresh named cows.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_witness_clamp_value_and_raw_base() {
    let b = Backend::stock("smolmc-flat").await;
    // watcher() joins an observer (which loads the chunks the @e[name=...]
    // selectors scan), disables natural spawning, FREEZES the tick loop and
    // parks the observer at W_POS (edge_phys_support.rs:96-121) — the explicit
    // freeze of the first revision is replaced by this proven setup.
    let _w = watcher(&b).await;
    let Backend::Stock(s) = &b else {
        unreachable!()
    };
    // Above max: max_health 1000 + 100 -> 1024.
    s.summon(
        "minecraft:cow",
        [SITE_X, GROUND, SITE_Z],
        Some("{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"AttrHi\"}"),
    )
    .await;
    let sel = "@e[name=AttrHi,limit=1]";
    s.run(
        &format!("attribute {sel} minecraft:max_health base set 1000"),
        "The base value for attribute Max Health for entity AttrHi set to 1000.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:max_health modifier add custom:over 100 add_value"),
        "Added modifier custom:over to attribute Max Health for entity AttrHi",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:max_health get"),
        "The value of attribute Max Health for entity AttrHi is 1024.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:max_health base get"),
        "The base value of attribute Max Health for entity AttrHi is 1000.0",
    )
    .await;
    // Below min: movement_speed 0.5 - 1 -> 0.
    s.summon(
        "minecraft:cow",
        [SITE_X + 4.0, GROUND, SITE_Z],
        Some("{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"AttrLo\"}"),
    )
    .await;
    let sel = "@e[name=AttrLo,limit=1]";
    s.run(
        &format!("attribute {sel} minecraft:movement_speed base set 0.5"),
        "The base value for attribute Speed for entity AttrLo set to 0.5",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:movement_speed modifier add custom:under -1 add_value"),
        "Added modifier custom:under to attribute Speed for entity AttrLo",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:movement_speed get"),
        "The value of attribute Speed for entity AttrLo is 0.0",
    )
    .await;
    // Raw base below min: armor -5 -> base get -5.0, get 0.0.
    s.summon(
        "minecraft:cow",
        [SITE_X + 8.0, GROUND, SITE_Z],
        Some("{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"AttrRaw\"}"),
    )
    .await;
    let sel = "@e[name=AttrRaw,limit=1]";
    s.run(
        &format!("attribute {sel} minecraft:armor base set -5"),
        "The base value for attribute Armor for entity AttrRaw set to -5.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:armor base get"),
        "The base value of attribute Armor for entity AttrRaw is -5.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:armor get"),
        "The value of attribute Armor for entity AttrRaw is 0.0",
    )
    .await;
    // Exact boundaries: max_health 1 / 0 / 1024; movement_speed 0.
    s.summon(
        "minecraft:cow",
        [SITE_X, GROUND, SITE_Z + 4.0],
        Some("{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"AttrBnd\"}"),
    )
    .await;
    let sel = "@e[name=AttrBnd,limit=1]";
    s.run(
        &format!("attribute {sel} minecraft:max_health base set 1"),
        "The base value for attribute Max Health for entity AttrBnd set to 1.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:max_health get"),
        "The value of attribute Max Health for entity AttrBnd is 1.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:max_health base set 0"),
        "The base value for attribute Max Health for entity AttrBnd set to 0.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:max_health get"),
        "The value of attribute Max Health for entity AttrBnd is 1.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:max_health base get"),
        "The base value of attribute Max Health for entity AttrBnd is 0.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:max_health base set 1024"),
        "The base value for attribute Max Health for entity AttrBnd set to 1024.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:max_health get"),
        "The value of attribute Max Health for entity AttrBnd is 1024.0",
    )
    .await;
    s.summon(
        "minecraft:cow",
        [SITE_X + 4.0, GROUND, SITE_Z + 4.0],
        Some("{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"AttrBnd2\"}"),
    )
    .await;
    let sel = "@e[name=AttrBnd2,limit=1]";
    s.run(
        &format!("attribute {sel} minecraft:movement_speed base set 0"),
        "The base value for attribute Speed for entity AttrBnd2 set to 0.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:movement_speed get"),
        "The value of attribute Speed for entity AttrBnd2 is 0.0",
    )
    .await;
}

/// VANILLA: the wire base is NOT sanitized — `setBaseValue`
///   (AttributeInstance.java:47-52) stores the raw double and the packet
///   serializes `getBaseValue()` (ClientboundUpdateAttributesPacket.java:34).
/// EXPECT: dual — `armor base set -5` produces an UpdateAttributes row
///   (armor, base -5.0) even though the computed value clamps to 0 (asserted
///   stock-side above); a subsequent `base set 3` (in range) resyncs base 3.0.
/// DETECTS: clamping applied before the wire encode, stale base rows.
/// LIMITS: stock-only command channel in practice (SmolMC lacks
///   `/attribute` -> red MISSING).
async fn clamp_wire_raw_scenario(b: &Backend) {
    let w = watcher(b).await;
    let mark = w.mark();
    let cow = summon(
        b,
        &w,
        "cow",
        [SITE_X, GROUND, SITE_Z],
        "{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"AttrWire\"}",
    )
    .await;
    let sel = "@e[name=AttrWire,limit=1]";
    let armor = vanilla::attribute("armor");
    attr_cmd(
        b,
        &w,
        &format!("attribute {sel} minecraft:armor base set -5"),
        "The base value for attribute Armor for entity AttrWire set to -5.0",
    )
    .await;
    b.until(&w, 8, "UpdateAttributes cow armor raw base -5.0", |st| {
        st.events[mark..].iter().any(|e| match &e.pkt {
            Cb::UpdateAttributes { id, values } if *id == cow => values
                .iter()
                .any(|v| v.attribute == armor && (v.base + 5.0).abs() < 1e-12),
            _ => false,
        })
    })
    .await;
    attr_cmd(
        b,
        &w,
        &format!("attribute {sel} minecraft:armor base set 3"),
        "The base value for attribute Armor for entity AttrWire set to 3.0",
    )
    .await;
    b.until(&w, 8, "UpdateAttributes cow armor base 3.0", |st| {
        st.events[mark..].iter().any(|e| match &e.pkt {
            Cb::UpdateAttributes { id, values } if *id == cow => values
                .iter()
                .any(|v| v.attribute == armor && (v.base - 3.0).abs() < 1e-12),
            _ => false,
        })
    })
    .await;
    w.assert_healthy();
}

dual! {
    clamp_wire_base_is_raw / stock_witness_clamp_wire_base_is_raw => clamp_wire_raw_scenario();
}

/// VANILLA: `/attribute ... base reset` (`AttributeCommand.java:58-59,
///   157-170`) -> `AttributeMap.resetBaseValue` (AttributeMap.java:142-153):
///   requires the supplier to know the attribute and restores
///   `supplier.getBaseValue(attribute)` — the createAttributes literal, NOT
///   the attribute registration default. Feedback lang
///   `commands.attribute.base_value.reset.success` = "The base value for
///   attribute %s for entity %s reset to default %s".
/// EXPECT: cow max_health: base get 10.0 -> base set 30 (`get` 30.0) ->
///   reset ("reset to default 10.0") -> `get` 10.0 and `base get` 10.0.
/// WHY: the cow supplier carries MAX_HEALTH 10.0 (AbstractCow.java:60), so
///   reset restores 10.0, not the 20.0 registration default.
/// DETECTS: reset restoring the registration default, reset failing silently,
///   reset not dirtying/syncing.
/// LIMITS: stock-only; fresh named cow.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_witness_base_reset_restores_supplier_base() {
    let b = Backend::stock("smolmc-flat").await;
    // watcher() joins an observer (which loads the chunks the @e[name=...]
    // selectors scan), disables natural spawning, FREEZES the tick loop and
    // parks the observer at W_POS (edge_phys_support.rs:96-121) — the explicit
    // freeze of the first revision is replaced by this proven setup.
    let _w = watcher(&b).await;
    let Backend::Stock(s) = &b else {
        unreachable!()
    };
    s.summon(
        "minecraft:cow",
        [SITE_X, GROUND, SITE_Z],
        Some("{NoAI:1b,OnGround:1b,PersistenceRequired:1b,CustomName:\"AttrReset\"}"),
    )
    .await;
    let sel = "@e[name=AttrReset,limit=1]";
    s.run(
        &format!("attribute {sel} minecraft:max_health base get"),
        "The base value of attribute Max Health for entity AttrReset is 10.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:max_health base set 30"),
        "The base value for attribute Max Health for entity AttrReset set to 30.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:max_health get"),
        "The value of attribute Max Health for entity AttrReset is 30.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:max_health base reset"),
        "The base value for attribute Max Health for entity AttrReset reset to default 10.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:max_health get"),
        "The value of attribute Max Health for entity AttrReset is 10.0",
    )
    .await;
    s.run(
        &format!("attribute {sel} minecraft:max_health base get"),
        "The base value of attribute Max Health for entity AttrReset is 10.0",
    )
    .await;
}
