//! `edge_tax_decor_cush` — Cushion laws (REMAINDER cluster). Every row is
//! a stock-only witness under the uniform ENT-edge_remn-01 mask
//! (`edge_tax_remn_support::require_remn_surface`). Status: AWAITING
//! VALIDATION.
//!
//! Wire-index inventory, D-ledger (R-D2/R-D3) and exclusion mechanism
//! wording live in `edge_tax_remn_support.rs`. The cushion chain:
//! `Cushion extends BlockAttachedEntity extends Entity` (`Cushion.java:43`,
//! `BlockAttachedEntity.java:23`) — exactly ONE synched accessor,
//! `DATA_COLOR` idx **8** DYE_COLOR default WHITE (`Cushion.java:47/:268`).

use super::edge_breed_support::{set_difficulty, sounds_named, steps};
use super::edge_drops_support::{added, dual};
use super::edge_persist_support::set_passengers_events;
use super::edge_phys_support::GROUND;
use super::edge_tame2_support::{rig, summon_wait_trim};
use super::edge_tax_remn_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::vanilla;

/// The last `DATA_ITEM=8` stack paired for item entity `id` in `ev`.
fn stack_of(
    ev: &[crate::vanilla_likeness::harness::Event],
    id: i32,
) -> Option<crate::vanilla_likeness::harness::packets::Stack> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == id => values.iter().find_map(|(k, v)| match v {
            MetaValue::Stack(s) if *k == ITEM_DATA => Some(s.clone()),
            _ => None,
        }),
        _ => None,
    })
}

/// VANILLA: the color pairing law. `readAdditionalSaveData` reads
/// `color` (DyeColor.CODEC — string enum name, `DyeColor.java:33`;
/// orElse WHITE `Cushion.java:280`) → `setColor` writes the synched
/// `DATA_COLOR` (`:57-59`). RED = 14 on the wire (idMapper VarInt —
/// `DyeColor.java:45`, harness `DYE_COLOR` arm). The default WHITE never
/// pairs (`ServerEntity.java:97` — the cushion defines ONLY idx 8; every
/// Entity-level accessor stays at its define default).
/// PATH: two cushions 8 apart — A `{color:"red"}` at [10.5,64,10.5], B
///   bare at [18.5,64,18.5] — at T; window 2 ticks (the 101-tick check
///   never fires in-window; both are grounded → survives anyway).
/// EXPECT: A pairs idx-8 Int(14) at T TWICE (R-D6); B's idx-8 is EMPTY
///   window-wide; both AddEntity'd.
/// WHY: the Q1 probe of idx 8 + the "default never pairs" negative in one
///   scene; the persist2 red=14 corroboration is #[ignore]d stock
///   (execution unverified) — this row IS the probe.
/// DETECTS: a wrong index, a wrong color id, a default leaking a pair, a
///   missing NBT read.
/// LIMITS: two-entity scene (id attribution); the color NBT SYNTAX
///   (`"red"` string form) is the persist2 precedent — the probe row
///   itself proves it (a rejected NBT fails the summon-success gate in
///   `summon_wait_trim`).
async fn sc_cush_color_pairing(b: &Backend) {
    require_remn_surface(b, "color pairing");
    let c = rig(b, "CushCol", [10.5, GROUND, 10.5]).await;
    let m = c.mark();
    let (t, id_a, _, _) =
        summon_wait_trim(b, &c, "cushion", [10.5, GROUND, 10.5], "{color:\"red\"}").await;
    let (_, id_b, _, _) = summon_wait_trim(b, &c, "cushion", [18.5, GROUND, 18.5], "").await;
    steps(b, 2).await;
    b.quiet().await;
    let ev = c.events_since(m);
    let rows_a = int_rows(&ev, id_a, CU_COLOR);
    assert_eq!(
        rows_a,
        vec![(t, DYE_RED), (t, DYE_RED)],
        "vanilla: the red color NBT pairs idx-8 as Int(14) at T — TWICE \
         (Cushion.java:280 → :57-59; DyeColor.java:33/:45; R-D6 initial \
         bundle + dirty resend, the mannequin idx-19 law), got {rows_a:?}:\n{}",
        fmt_events(&ev)
    );
    let rows_b = int_rows(&ev, id_b, CU_COLOR);
    assert!(
        rows_b.is_empty(),
        "vanilla: the bare cushion's WHITE is the define default \
         (Cushion.java:45/:268) → idx-8 NEVER pairs, got {rows_b:?}:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: the sit/sneak/dismount trio (Cu-L7 + R-D2). `interact`
/// (`Cushion.java:124-135`): `!player.isSecondaryUseActive()
/// (== isShiftKeyDown, Player.java:292-294) && !isVehicle()` →
/// `startRiding` → `CUSHION_SIT` sound + SUCCESS_SERVER; else PASS.
/// `handleInteract` sets the shift state FROM THE PACKET FLAG
/// (`ServerGamePacketListenerImpl.java:2133`), so
/// `out::interact(id, 0, at, sneaking)` drives both branches. The
/// dismount leg (R-D2): `Player.rideTick` (`Player.java:436-443`) calls
/// `stopRiding()` while `wantsToStopRiding()` (= isShiftKeyDown,
/// `:296-298` — NO extra gate) and isPassenger; shift is set by
/// `ServerboundPlayerInputPacket` (`:440`) → driver `out::player_input(32)`.
/// `removePassenger` (`Cushion.java:138-144`) plays `CUSHION_GET_UP` while
/// the removal reason is null. The mount broadcasts SetPassengers; the
/// dismount broadcasts the cleared set.
/// PATH: A at [10.5,64,10.5], B at [10.5,64,12.5] (both within the 3.0
///   interaction range of the player at [10.5,64,10.0]); phase 1:
///   interact(A, sneaking=false); phase 2: interact(B, sneaking=true) +
///   immediate player_input(0) (clears shift BEFORE any tick — the
///   dismount cannot contaminate phase 2); phase 3: player_input(32).
/// EXPECT: phase 1 — ≥1 CUSHION_SIT + SetPassengers(A,[player]); phase 2 —
///   ZERO SIT sounds + ZERO SetPassengers rows for B (PASS); phase 3 —
///   ≥1 CUSHION_GET_UP + SetPassengers(A,[]).
/// WHY: the sneak gate is a packet-flag law (no command path needed —
///   OQ-2 resolved); the phase-2 shift-clear ordering is what keeps the
///   negative clean.
/// DETECTS: a sneak interact that mounts anyway, a dismount that skips
///   GET_UP or the cleared passenger set, a wrong index/driver.
/// LIMITS: three-phase scene — each phase asserts on its own window; the
///   SetPassengers reader re-decodes the raw packet (Cb::Other shape);
///   the player rides a non-moving vehicle (no position-sync interplay).
async fn sc_cush_sit_and_dismount(b: &Backend) {
    require_remn_surface(b, "sit/sneak/dismount");
    let c = rig(b, "CushSit", [10.5, GROUND, 10.0]).await;
    set_difficulty(b, &c, "normal", 2).await;
    let m = c.mark();
    let (_, id_a, _, _) = summon_wait_trim(b, &c, "cushion", [10.5, GROUND, 10.5], "").await;
    let (_, id_b, _, _) = summon_wait_trim(b, &c, "cushion", [10.5, GROUND, 12.5], "").await;
    let me = c.entity();
    steps(b, 2).await;

    // Phase 1: the plain interact mounts A.
    let m1 = c.mark();
    c.send(out::interact(id_a, 0, [0.0, 0.5, 0.0], false));
    steps(b, 2).await;
    b.quiet().await;
    let ev1 = c.events_since(m1);
    let sit = sounds_named(&ev1, SND_CUSHION_SIT);
    assert!(
        !sit.is_empty(),
        "vanilla: the interact with shift OFF mounts A and plays \
         CUSHION_SIT (Cushion.java:125-128):\n{}",
        fmt_events(&ev1)
    );
    let pass1 = set_passengers_events(&ev1);
    assert!(
        pass1
            .iter()
            .any(|(_, veh, ps)| *veh == id_a && *ps == vec![me]),
        "vanilla: the mount broadcasts SetPassengers(A,[player]) \
         (observed TWICE in one tick — the startRiding broadcast plus the \
         passenger-list re-sync; `.any` is the robust form), got \
         {pass1:?}:\n{}",
        fmt_events(&ev1)
    );

    // Phase 2: the sneak interact on B is a PASS — and the immediate
    // player_input(0) clears the shift flag the packet set BEFORE any
    // tick can run the rideTick dismount.
    let m2 = c.mark();
    c.send(out::interact(id_b, 0, [0.0, 0.5, 0.0], true));
    c.send(out::player_input(0));
    steps(b, 2).await;
    b.quiet().await;
    let ev2 = c.events_since(m2);
    assert!(
        sounds_named(&ev2, SND_CUSHION_SIT).is_empty(),
        "vanilla: isSecondaryUseActive() true → interact returns PASS \
         (Cushion.java:125/:133) — ZERO SIT sounds:\n{}",
        fmt_events(&ev2)
    );
    assert!(
        !set_passengers_events(&ev2)
            .iter()
            .any(|(_, veh, ps)| *veh == id_b && !ps.is_empty()),
        "vanilla: B never gains a passenger:\n{}",
        fmt_events(&ev2)
    );

    // Phase 3: shift while riding → rideTick dismount → GET_UP + cleared
    // SetPassengers (R-D2 — the same removePassenger leg as /ride).
    let m3 = c.mark();
    c.send(out::player_input(32));
    steps(b, 2).await;
    b.quiet().await;
    let ev3 = c.events_since(m3);
    let up = sounds_named(&ev3, SND_CUSHION_GET_UP);
    assert!(
        !up.is_empty(),
        "vanilla: the shift dismount runs removePassenger → CUSHION_GET_UP \
         (Cushion.java:138-144; Player.java:436-443 — R-D2):\n{}",
        fmt_events(&ev3)
    );
    let pass3 = set_passengers_events(&ev3);
    assert!(
        pass3
            .iter()
            .any(|(_, veh, ps)| *veh == id_a && ps.is_empty()),
        "vanilla: the dismount broadcasts the CLEARED SetPassengers(A,[]), \
         got {pass3:?}:\n{}",
        fmt_events(&ev3)
    );
    c.send(out::player_input(0));
    c.assert_healthy();
}

/// VANILLA: the survival attack-break law. The ATTACK packet reaches
/// `skipAttackInteraction` (`BlockAttachedEntity.java:70-76`): the player
/// mayInteract → `hurtOrSimulate(playerAttack, 0.0F)` — damage ZERO, so
/// the normal damage path (and its DamageEvent) NEVER runs.
/// `Cushion.hurtServer` (`:114-116`): the mayBuild/mayInteract gates pass
/// for a survival player → `BlockAttachedEntity.hurtServer` (`:97-111`):
/// MOB_GRIEFING on → `kill` + `dropItem(source player)`. `dropItem`
/// (`:62-81`): CUSHION_BREAK sound + `showBreakingParticles` (10 BLOCK
/// particles of `WOOL.pick(color).defaultBlockState()` — `:195-202`,
/// ServerLevel.java:1377 flags false/false) + ENTITY_DROPS on + the
/// player is NOT in creative (hasInfiniteMaterials false) →
/// `spawnAtLocation(getCushionItemStackWithData())` (`:304-309`) — the
/// `red_cushion` item (ColorCollection createSimpleColored —
/// ItemIds.java:475) with the color RIDING THE ITEM ID
/// (`Items.CUSHION.pick(color)`, :305) and the entity's CUSTOM_NAME copy
/// ONLY as a component (R-D7 — the wire carries NO cushion/color
/// component on the drop; the plain-string NBT name is a literal text
/// component, quotes verbatim).
/// PATH: survival player at [9.0,64,10.5]; `{color:"red",
///   CustomName:'"Comfy"'}` cushion at [10.5,64,10.5]; settle 2 ticks, then
///   one attack; window 2 ticks (the kill lands at t+3 — settle 2 + 1
///   processing tick).
/// EXPECT: RemoveEntities(cushion) at T+3; ONE ItemEntity(red_cushion)
///   whose stack components are EXACTLY [custom_name = "\"Comfy\""]
///   (len 1 — no cushion/color row); ≥1 CUSHION_BREAK; ONE Cb::Particles
///   count 10, particle "block", block_state = red_wool default; ZERO
///   DamageEvents (the 0.0F law).
/// WHY: the break is a kill+dropItem path, NOT a damage path — the zero
///   DamageEvent is the discriminator; the item law pins the id-carried
///   color + the verbatim name copy (R-D7).
/// DETECTS: a damage-path break, a stray cushion/color component, a wrong
///   particle count/state, a creative no-drop leak.
/// LIMITS: single-entity scene (sound/particle attribution by position —
///   the only emitters are the cushion); the ENTITY_DROPS-off and
///   creative-attacker negatives are the gamerule/gamemode variants
///   (not authored — the positive law carries the lane).
async fn sc_cush_attack_break(b: &Backend) {
    require_remn_surface(b, "attack-break");
    let c = rig(b, "CushBrk", [9.0, GROUND, 10.5]).await;
    set_difficulty(b, &c, "normal", 2).await;
    let m = c.mark();
    let (t, id, _, _) = summon_wait_trim(
        b,
        &c,
        "cushion",
        [10.5, GROUND, 10.5],
        "{color:\"red\",CustomName:'\"Comfy\"'}",
    )
    .await;
    steps(b, 2).await; // settle the summon (targeting trap)
    let m2 = c.mark();
    c.send(out::attack(id));
    steps(b, 2).await;
    b.quiet().await;
    let ev = c.events_since(m2);
    // The kill. Tick law: the attack is sent after the 2-tick settle
    // (t+2) and processed on the next server tick → t+3.
    let removed: Vec<u64> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::RemoveEntities { ids } if ids.contains(&id) => Some(e.tick),
            _ => None,
        })
        .collect();
    assert_eq!(
        removed,
        vec![t + 3],
        "vanilla: the attack kills the cushion on the tick after the attack \
         (BlockAttachedEntity.java:103-107; settle 2 + 1 processing tick):\n{}",
        fmt_events(&ev)
    );
    // Zero damage events — the 0.0F hurtOrSimulate law.
    let dmg: Vec<_> = ev
        .iter()
        .filter(|e| matches!(&e.pkt, Cb::DamageEvent { id: d, .. } if *d == id))
        .collect();
    assert!(
        dmg.is_empty(),
        "vanilla: skipAttackInteraction → hurtOrSimulate(playerAttack, \
         0.0F) (BlockAttachedEntity.java:72) — the kill is NOT a damage \
         path → ZERO DamageEvents:\n{}",
        fmt_events(&ev)
    );
    // The colored drop with the custom-name copy.
    let item_kind = vanilla::entity_type("item");
    let items = added(&ev, item_kind);
    assert_eq!(
        items.len(),
        1,
        "vanilla: exactly one ItemEntity (ENTITY_DROPS on — \
         Cushion.java:65/:74):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(items[0].0, t + 3, "vanilla: the drop rides the kill tick");
    let stack =
        stack_of(&ev, items[0].1).expect("vanilla: the dropped item pairs its DATA_ITEM=8 stack");
    assert_eq!(
        stack.name(),
        "red_cushion",
        "vanilla: the drop is the COLORED cushion item (Items.java:1505-1509 \
         ColorCollection — ItemIds.java:475), got {}:\n{}",
        stack.name(),
        fmt_events(&ev)
    );
    // R-D7: the drop stack carries CUSTOM_NAME ONLY — the color rides the
    // ITEM ID (`Items.CUSHION.pick(color)` → red_cushion, :305); there is
    // NO cushion/color component on the drop (probe-red #1 of this family:
    // the first stock run asserted a VarInt(14) component that the wire
    // never carried).
    let name_id = vanilla::component_id("custom_name");
    assert_eq!(
        stack.components.len(),
        1,
        "vanilla: getCushionItemStackWithData sets CUSTOM_NAME ONLY \
         (Cushion.java:304-309 — the color rides Items.CUSHION.pick → the \
         item id; NO cushion/color component — R-D7), got {:?}:\n{}",
        stack.components,
        fmt_events(&ev)
    );
    assert!(
        matches!(&stack.components[0], (cid, comp)
            if *cid == name_id
                && matches!(comp, crate::vanilla_likeness::harness::packets::Component::Text(t)
                    if t.plain() == "\"Comfy\"")),
        "vanilla: the CUSTOM_NAME copy preserves the SNBT string content \
         VERBATIM (quotes included — a plain-string NBT custom name is a \
         literal text component, no JSON re-parse; :307), got {:?}:\n{}",
        stack.components,
        fmt_events(&ev)
    );
    // The break sound + the 10 wool particles.
    let snd = sounds_named(&ev, SND_CUSHION_BREAK);
    assert!(
        !snd.is_empty(),
        "vanilla: dropItem plays CUSHION_BREAK (Cushion.java:63):\n{}",
        fmt_events(&ev)
    );
    let parts: Vec<_> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::Particles {
                particle, count, ..
            } => Some((e.tick, particle, *count)),
            _ => None,
        })
        .collect();
    assert_eq!(
        parts.len(),
        1,
        "vanilla: exactly one particle packet (showBreakingParticles — \
         Cushion.java:64/:195-202):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        (parts[0].2, parts[0].1.name(), parts[0].1.block_state),
        (10, "block", Some(vanilla::default_state("red_wool"))),
        "vanilla: 10 BLOCK particles of the red wool default state \
         (Cushion.java:199 — WOOL.pick(color)):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: the 101-tick survival check (R-D3). `BlockAttachedEntity.tick`
/// (`:48`) `ticksSinceLastCheck++ >= 100` is a POST-increment compare on a
/// 0-based field → the first check fires on the entity's 101ST server tick
/// (an entity added between ticks first ticks the NEXT tick — B-D3).
/// `tickAtCheckInterval` (`Cushion.java:152-167`: fluid + fire — no-ops
/// here), then `!survives()` → `discard` + `dropItem(null)` (`:51-54`).
/// `survives()` = `wouldSurviveAt` (`:257-259`) — `hasAnchorBelow`
/// (`:212-220`) needs a non-empty block shape under the bounding box; an
/// AIRBORNE summon (y=70 over air) has none → discard + drop at T+101.
/// The drop is `dropItem(null)`: causedBy null → the player gates skip →
/// the red cushion item drops (ENTITY_DROPS on).
/// PATH: `{color:"red"}` cushion at [10.5,70.0,10.5] (air); window 102
///   ticks (bulk to just before the exact window, then the assertion).
/// EXPECT: RemoveEntities EXACTLY at T+101 (not T+100/T+102 — the
///   post-increment law); ONE ItemEntity(red_cushion) + CUSHION_BREAK +
///   10 block particles all at T+101; the cushion is ALIVE window-wide
///   before T+101 (the single-removal assertion IS the aliveness proof).
/// WHY: the exact-tick boundary pins the post-increment arithmetic; an
///   off-by-one lands at T+100/T+102 and fails.
/// DETECTS: an off-by-one on the check interval, a check that fires early
///   (gravity/fall — a plain Entity has none), a missing drop.
/// LIMITS: single-entity scene; the fire-destroy leg (Cu6) and the
///   lightning leg (Cu7) are tails (not authored — the mechanism is cited
///   in the support header).
async fn sc_cush_airborne_101(b: &Backend) {
    require_remn_surface(b, "airborne 101-tick check");
    let c = rig(b, "CushAir", [10.5, GROUND, 10.5]).await;
    let m = c.mark();
    let (t, id, _, _) =
        summon_wait_trim(b, &c, "cushion", [10.5, 70.0, 10.5], "{color:\"red\"}").await;
    steps(b, 100).await; // just before the exact window (T+100 alive)
    b.quiet().await;
    let ev_mid = c.events_since(m);
    let removed_mid: Vec<_> = ev_mid
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::RemoveEntities { ids } if ids.contains(&id) => Some(e.tick),
            _ => None,
        })
        .collect();
    assert!(
        removed_mid.is_empty(),
        "vanilla: the airborne cushion survives T+1..=T+100 (the check is \
         the 101ST tick — R-D3), got {removed_mid:?}:\n{}",
        fmt_events(&ev_mid)
    );
    steps(b, 2).await; // the exact window: T+101
    b.quiet().await;
    let ev = c.events_since(m);
    let removed: Vec<u64> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::RemoveEntities { ids } if ids.contains(&id) => Some(e.tick),
            _ => None,
        })
        .collect();
    assert_eq!(
        removed,
        vec![t + 101],
        "vanilla: the post-increment check fires on the 101ST tick \
         (BlockAttachedEntity.java:48 — R-D3): removal at T+101, got \
         {removed:?} (T={t}):\n{}",
        fmt_events(&ev)
    );
    let item_kind = vanilla::entity_type("item");
    let items = added(&ev, item_kind);
    assert_eq!(
        items.len(),
        1,
        "vanilla: discard drops the cushion item (dropItem(null) — :53):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(items[0].0, t + 101, "vanilla: the drop rides T+101");
    let stack = stack_of(&ev, items[0].1).expect("vanilla: the dropped item pairs DATA_ITEM=8");
    assert_eq!(
        stack.name(),
        "red_cushion",
        "vanilla: the dropped item keeps the red color:\n{}",
        fmt_events(&ev)
    );
    assert!(
        !sounds_named(&ev, SND_CUSHION_BREAK).is_empty(),
        "vanilla: the discard path plays CUSHION_BREAK (Cushion.java:63):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

dual! {
    decor_cush_color_pairing / stock_decor_cush_color_pairing => sc_cush_color_pairing();
    decor_cush_sit_and_dismount / stock_decor_cush_sit_and_dismount => sc_cush_sit_and_dismount();
    decor_cush_attack_break / stock_decor_cush_attack_break => sc_cush_attack_break();
    decor_cush_airborne_101 / stock_decor_cush_airborne_101 => sc_cush_airborne_101();
}
