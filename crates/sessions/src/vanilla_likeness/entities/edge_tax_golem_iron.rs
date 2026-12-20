//! `edge_tax_golem_iron` — the IRON GOLEM slice (T2): the iron-ingot repair
//! lattice (full-health PASS, +25 heal, cap, consume) and the crackiness
//! damage-sound thresholds. Status: AWAITING VALIDATION. SmolMC note
//! (UNMASK U1, 2026-12-20): the uniform `commands.summon.failed` setup mask
//! is RETIRED for this leg — iron_golem is rostered (mobs.rs:66/:185) and
//! `/summon` succeeds; both rows below stay RED as genuine defects (IG-01
//! heal/repair MISSING, IG-02 crackiness sound MISSING — area doc); stock
//! witnesses re-verified exact first. Flower-offer and persistent-anger rows
//! are source-backed exclusions in `edge_tax_golem_support.rs`.
//!
//! All expectations come from `unz/net/minecraft/world/entity/animal/golem/
//! IronGolem.java` and `LivingEntity`/`Crackiness`; citations inline.

use super::edge_spawn_support::summon;
use super::edge_tax_golem_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::MetaValue;
use crate::vanilla_likeness::harness::{Spec, fmt_events};

const OP_IRON: &str = "TaxGoIr";
const IRON_POS: [f64; 3] = [10.5, 64.0, 8.5];

/// The last health row (index 9, FLOAT — IDX_HEALTH) of entity `id` in `ev`, or `None`.
fn last_health(ev: &[crate::vanilla_likeness::harness::Event], id: i32) -> Option<f32> {
    meta_reports(ev, id, IDX_HEALTH)
        .pop()
        .and_then(|(_, v)| match v {
            MetaValue::Float(f) => Some(f),
            _ => None,
        })
}

/// VANILLA: `IronGolem.mobInteract` (`IronGolem.java:268-287`): non-ingot →
/// PASS (`:271-273`). Iron ingot → `heal(25.0F)` (`:276`,
/// `IRON_INGOT_HEAL_AMOUNT :56`; `LivingEntity.heal:1228-1235` + `setHealth`
/// clamp `:1241-1243`); if health did NOT change (full health) → PASS
/// BEFORE sound/consume (`:277-279`); else pitch `1.0 + (rand−rand)·0.2` →
/// `(0.8, 1.2)` open (`:280`), `playSound(IRON_GOLEM_REPAIR, 1.0, pitch)`
/// (`:282`), `consume(1)` (`:283`), SUCCESS. Max health 100 (`:93`).
/// `/damage <target> <amount>` applies `damageSources().generic()` through
/// `hurtServer` (`server/commands/DamageCommand.java:25-27,42-53`; the
/// modern damage-cooldown gate `LivingEntity.java:1292-1307` blocks a repeat
/// within ≤10 ticks — the 21-tick spacing below keeps every application
/// full).
/// PATH: summon → /damage 30 (100→70, crosses crackiness NONE→LOW: the
/// `entity.iron_golem.damage` sound rides `IronGolem.hurtServer:212-221` +
/// `Crackiness.GOLEM(0.75,0.5,0.25)` `Crackiness.java:7,18-21`) → interact
/// with ingot → heal 25 → 95.0 + repair sound + ingot 3→2 → interact again →
/// 95+25 clamped 100.0 + repair + 2→1 → interact at full → PASS (no sound,
/// no consume).
/// EXPECT: exact health rows 70.0 (after /damage 30) → 95.0 → 100.0 (cap);
/// exactly one `entity.iron_golem.repair` per successful heal with volume
/// 1.0 and pitch strictly inside (0.8, 1.2); ingot count 3→2→1 then stays 1;
/// the full-health interactions produce NO repair sound and NO consume.
/// WHY: heal is `setHealth(health + 25)` clamped to max (`LivingEntity.java
/// :1241-1243`); pitch band from `1.0 + (r1−r2)·0.2` over `r ∈ [0,1)` →
/// open interval; PASS-before-consume ordering (`:277-279`) makes the
/// full-health case consume nothing.
/// DETECTS: healing without ingot, heal ≠ 25, cap breach, consume on PASS,
/// repair-sound drift, wrong ingot count transitions.
/// LIMITS: the repair pitch is RNG-banded (never exact); the held-stack
/// durability side effects are not asserted; the `/damage` generic source
/// never sets a player attacker, so no anger/retaliation interference.
async fn sc_iron_golem_ingot_heal_lattice(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_IRON, [8.5, 64.0, 8.5]).await;
    inventory(b, &a, OP_IRON, &[(0, "iron_ingot", 3)]).await;
    assert_eq!(slot(&a, 36).count, 3, "setup: 3 iron ingots selected");
    let golem = summon(b, &a, "iron_golem", IRON_POS, "{NoAI:1b}").await;

    // Phase A — full health: PASS before sound/consume.
    let m = a.mark();
    steps(b, 2).await;
    poke(b, &a, golem.id).await;
    steps(b, 2).await;
    let ev = a.events_since(m);
    assert!(
        sound_reports(&ev, "entity.iron_golem.repair").is_empty(),
        "vanilla: at full health the ingot interaction returns PASS \
         BEFORE any sound/consume (IronGolem.java:277-279):\n{}",
        fmt_events(&ev)
    );
    assert!(
        last_health(&ev, golem.id).is_none(),
        "vanilla: no health change at full health"
    );
    assert_eq!(slot(&a, 36).count, 3, "vanilla: PASS consumes nothing");

    // Phase B — damaged: /damage 30 → 70, then heal +25 → 95.
    cmd(
        b,
        &a,
        "damage @e[type=minecraft:iron_golem,limit=1] 30",
        "commands.damage.success",
    )
    .await;
    steps(b, 2).await;
    assert_eq!(
        last_health(&a.st().events, golem.id),
        Some(70.0),
        "vanilla: /damage 30 leaves 70.0 (100 − 30)"
    );
    let m = a.mark();
    poke(b, &a, golem.id).await;
    let ev = await_event(b, &a, m, 6, "the repair", |ev| {
        !sound_reports(ev, "entity.iron_golem.repair").is_empty()
    })
    .await;
    assert_eq!(
        last_health(&ev, golem.id),
        Some(95.0),
        "vanilla: heal(25) from 70 → 95.0 (IronGolem.java:56,276)"
    );
    assert_one_sound_volume_range(&ev, "entity.iron_golem.repair", 1.0, 0.8, 1.2, "the heal");
    assert_eq!(
        slot(&a, 36).count,
        2,
        "vanilla: consume(1) ingot (IronGolem.java:283)"
    );

    // Phase C — cap: 95 + 25 clamps to 100.
    let m = a.mark();
    poke(b, &a, golem.id).await;
    let ev = await_event(b, &a, m, 6, "the capped repair", |ev| {
        !sound_reports(ev, "entity.iron_golem.repair").is_empty()
    })
    .await;
    assert_eq!(
        last_health(&ev, golem.id),
        Some(100.0),
        "vanilla: setHealth clamps 95+25 to max 100 (LivingEntity.java:1242)"
    );
    assert_one_sound_volume_range(
        &ev,
        "entity.iron_golem.repair",
        1.0,
        0.8,
        1.2,
        "the capped heal",
    );
    assert_eq!(slot(&a, 36).count, 1, "vanilla: second ingot consumed");

    // Phase D — full again: PASS (no sound, no consume).
    let m = a.mark();
    poke(b, &a, golem.id).await;
    steps(b, 2).await;
    let ev = a.events_since(m);
    assert!(
        sound_reports(&ev, "entity.iron_golem.repair").is_empty(),
        "vanilla: full-health ingot → PASS, no repair sound:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(slot(&a, 36).count, 1, "vanilla: PASS consumes nothing");
    a.assert_healthy();
}

/// VANILLA: `IronGolem.hurtServer` (`IronGolem.java:212-221`): after
/// `super.hurtServer`, plays `IRON_GOLEM_DAMAGE` (volume/pitch 1.0/1.0) ONLY
/// when `getCrackiness()` changed. `getCrackiness` =
/// `Crackiness.GOLEM.byFraction(health/maxHealth)` (`:223-225`);
/// `Crackiness.GOLEM = (0.75, 0.5, 0.25)` with
/// `byFraction: <0.25 HIGH, <0.5 MEDIUM, <0.75 LOW, else NONE`
/// (`Crackiness.java:7,18-21`). The plain hurt sound
/// (`IRON_GOLEM_HURT`, `:258-260`) rides every successful damage
/// application instead.
/// PATH: `/damage` sequence spaced 21 ticks (damage-cooldown gate
/// `LivingEntity.java:1292-1307`) at exact health fractions: 74 (0.74 LOW,
/// crossing NONE→LOW → damage sound), 65 (0.65 LOW, no crossing → silent),
/// 45 (0.45 MEDIUM, crossing → sound), 25 (0.25 — NOT < 0.25 → stays
/// MEDIUM, exact-boundary negative → silent), 24 (0.24 HIGH, crossing →
/// sound).
/// EXPECT: per phase the `entity.iron_golem.damage` count is 1, 0, 1, 0, 1
/// and the health rows are exactly 74.0, 65.0, 45.0, 25.0, 24.0.
/// WHY: thresholds are strict `<` comparisons (`Crackiness.java:19-20`);
/// 0.25 lands in MEDIUM by the `< 0.25` predicate.
/// DETECTS: crackiness sound on every hit, missing boundary handling
/// (≤ vs <), off-by-one thresholds, health drift.
/// LIMITS: `/damage` generic source carries no attacker → no anger
/// interference; `BYPASSES_COOLDOWN`-free source + 21-tick spacing keeps
/// each application full.
async fn sc_iron_golem_crackiness_damage_sound_thresholds(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_IRON, [8.5, 64.0, 8.5]).await;
    let golem = summon(b, &a, "iron_golem", IRON_POS, "{NoAI:1b}").await;
    let selector = "@e[type=minecraft:iron_golem,limit=1]";

    // (health after, expected damage-sound count)
    let phases: [(f32, usize); 5] = [(74.0, 1), (65.0, 0), (45.0, 1), (25.0, 0), (24.0, 1)];
    let damages = [26.0f32, 9.0, 20.0, 20.0, 1.0];
    for (i, (want_health, want_sounds)) in phases.iter().enumerate() {
        let m = a.mark();
        cmd(
            b,
            &a,
            &format!("damage {selector} {}", damages[i]),
            "commands.damage.success",
        )
        .await;
        steps(b, 2).await;
        let ev = a.events_since(m);
        assert_eq!(
            last_health(&ev, golem.id),
            Some(*want_health),
            "vanilla: phase {i} health after /damage {} is {want_health}",
            damages[i]
        );
        let dmg = sound_reports(&ev, "entity.iron_golem.damage");
        assert_eq!(
            dmg.len(),
            *want_sounds,
            "vanilla: phase {i} (health {want_health}) crackiness crossing \
             expects {want_sounds} entity.iron_golem.damage row(s) \
             (IronGolem.java:212-225; Crackiness.java:7,18-21), got \
             {dmg:?}:\n{}",
            fmt_events(&ev)
        );
        steps(b, 21).await; // damage-cooldown spacing (LivingEntity.java:1292-1307)
    }
    a.assert_healthy();
}

dual! {
    iron_golem_ingot_heal_lattice / stock_iron_golem_ingot_heal_lattice => sc_iron_golem_ingot_heal_lattice();
    iron_golem_crackiness_damage_sound_thresholds / stock_iron_golem_crackiness_damage_sound_thresholds => sc_iron_golem_crackiness_damage_sound_thresholds();
}
