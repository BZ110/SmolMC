//! `edge_tax_bat` PROBE (B4 punch-order — ONE bounded cycle).
//!
//! The open design item of the PARTIAL report: does the punch DamageEvent
//! land BEFORE the bat's first entity tick (packet-first → the
//! `hurtServer` invuln-gate wake `Bat.java:197-208` sets resting=false
//! before the wake branch can run → NO 1025), or AFTER (entity-tick-first
//! → the proximity wake `Bat.java:139-149` fires 1025 on the first tick
//! and the punch lands on an already-awake bat)?
//!
//! Scene: ceiling stone [10,65,10] (removes the unconditional wake
//! `Bat.java:150-155`), bat `{BatFlags:1b}` at [10.5,64,10.5], player at
//! [8.5,64,8.5] (distance 2.83 — inside BOTH the attack reach and the
//! proximity range 4.0: `Bat.java:144-149` +
//! `TargetingConditions.forNonCombat().range(4.0)`). The attack goes out
//! IMMEDIATELY after the summon success (before any step).
//!
//! ASSERT (the packet-first law): exactly ONE DamageEvent attributed to
//! the player (source_type = player_attack, cause = direct = the player
//! id), ZERO 1025, idx-16 rows [1,1,0] (pairing + dirty resend at T,
//! transition at T+1 — B-D3), idx-9 shows 6.0 → 5.0.
//! Probe-red → re-order the scene or exclude with mechanism; ship
//! whichever branch stock shows. Status: AWAITING VALIDATION.

use super::edge_ai_goals2_support::level_events_full;
use super::edge_phys_support::{GROUND, setblock};
use super::edge_tax_bat_support::*;
use super::edge_tax_equine_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{MetaValue, out};

async fn sc_probe_punch_order(b: &Backend) {
    require_bat_surface(b, "punch-order probe");
    let c = rig(b, "BatProbeE", [8.5, GROUND, 8.5]).await;
    setblock(b, &c, [10, 65, 10], "stone").await;
    steps(b, 2).await; // the admin reply must not race into the window
    let me = c.entity();
    let patk = damage_type_id(&c, "minecraft:player_attack");
    let m = c.mark();
    let (_, id, _, _) = summon_wait_trim(
        b,
        &c,
        "bat",
        [10.5, GROUND, 10.5],
        "{BatFlags:1b,PersistenceRequired:1b}",
    )
    .await;
    // The attack goes out IMMEDIATELY — before any step: the packet must
    // be processed before the bat's first entity tick for the
    // hurtServer-wake law (Bat.java:197-208) to hold without a 1025.
    c.send(out::attack(id));
    steps(b, 2).await;
    b.quiet().await;
    let ev = c.events_since(m);
    let dmg = bat_damage_rows(&ev, id);
    assert_eq!(
        dmg.len(),
        1,
        "PROBE P-E': exactly ONE punch DamageEvent (the packet must be \
         processed):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        (dmg[0].1, dmg[0].2, dmg[0].3),
        (patk, me, me),
        "PROBE P-E': the punch is attributed to the player (player_attack \
         source, cause = direct = player id {me}):\n{}",
        fmt_events(&ev)
    );
    let lift = level_events_full(&ev, LIFTOFF);
    assert!(
        lift.is_empty(),
        "PROBE P-E': packet-first ordering → hurtServer wakes the bat \
         (Bat.java:197-208) BEFORE the wake branch can run → ZERO 1025, \
         got {lift:?}:\n{}",
        fmt_events(&ev)
    );
    let r16 = bat_flags_rows(&ev, id);
    assert_eq!(
        r16.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(),
        vec![MetaValue::Byte(1), MetaValue::Byte(1), MetaValue::Byte(0)],
        "PROBE P-E': idx-16 rows [1,1,0] (pairing + dirty resend at T, \
         the hurt-wake transition at T+1 — B-D3):\n{}",
        fmt_events(&ev)
    );
    let r9 = bat_health_rows(&ev, id);
    assert!(
        r9.iter().any(|(_, h)| *h == 5.0) && r9.iter().all(|(_, h)| *h == 6.0 || *h == 5.0),
        "PROBE P-E': idx-9 must show 6.0 → 5.0 (the 1.0 punch on the \
         6.0-max bat; Bat.java:98-100 — no ATTACK_DAMAGE override), got \
         {r9:?}:\n{}",
        fmt_events(&ev)
    );
}

dual! {
    bat_probe_punch_order / stock_bat_probe_punch_order => sc_probe_punch_order();
}
