//! `entities::edge_patrol_captain` — the CAPTAIN family: the 6% leader roll
//! on plain summons, the ominous-banner HEAD contract, the guaranteed banner
//! drop (chance 2.0), the NBT-summon no-finalize boundary and the peaceful
//! summon gate. Full source citations: `edge_patrol_support.rs` module doc;
//! coverage matrix + traps: `docs/vanilla-likeness/areas/entities-edge_patrol.md`.
//!
//! Every scenario is stock-first (`dual!`): the SmolMC twin panics at
//! `require_surface` with the uniform SETUP mask ENT-edge_patrol-01 (U12
//! re-verification at pin `0e4e320`: pillager is absent from the 39-kind
//! roster — no row summons vindicator or evoker (both rostered); C5's witch
//! batch IS summonable (witch rostered) but the row stays blocked by its
//! 200-pillager positive control (row atomicity; validator U12 F1 fold);
//! the patrol NBT fields are dropped; no patrol worldgen —
//! see the support module header), the ignored stock witness carries the
//! vanilla contract against unmodified 26.3.

use super::edge_patrol_support::{
    banner_patch_component_ids, dropped_stack, equipment_map, kill_uuid_stock, patrol_setup,
};
use super::edge_phys_support::dual;
use super::edge_raid_support::set_difficulty;
use super::edge_spawn_support::{
    OP, is_failure, key_of, removed_ticks, reply, summon, summon_batch, summon_cmd, wait_events,
};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;
use std::collections::{HashMap, HashSet};

/// The 200-position summon grid for the roll witness: 20 columns x 10 rows,
/// 3-block spacing, centred on the operator (max ~32 blocks — tracking and
/// simulation range are ample; the positions are unique so no cramming).
fn roll_grid() -> Vec<[f64; 3]> {
    let mut out = Vec::with_capacity(200);
    for k in 0..20 {
        for j in 0..10 {
            out.push([-28.5 + 3.0 * k as f64, 64.0, -13.5 + 3.0 * j as f64]);
        }
    }
    out
}

/// The 20-position grid for the drop witness (5 x 4, ~10-22 blocks from the
/// operator; reused across rounds — duplicates stack, which `summon_batch`
/// handles, and frozen-stock mobs cannot be pushed between steps).
fn drop_grid() -> Vec<[f64; 3]> {
    let mut out = Vec::with_capacity(20);
    for k in 0..5 {
        for j in 0..4 {
            out.push([10.5 + 3.0 * k as f64, 64.0, 5.5 + 3.0 * j as f64]);
        }
    }
    out
}

/// The 60-position witch grid for the canBeLeader contrast (10 x 6, north
/// of the pillager roll grid — no stacking between the two batches).
fn witch_grid() -> Vec<[f64; 3]> {
    let mut out = Vec::with_capacity(60);
    for k in 0..10 {
        for j in 0..6 {
            out.push([-30.5 + 3.0 * k as f64, 64.0, 20.5 + 3.0 * j as f64]);
        }
    }
    out
}

/// Summons `positions` of `kind` (plain — no NBT, so `SummonCommand` runs
/// `finalizeSpawn` with reason COMMAND), waits for the equipment pairing
/// bundle of every entity (bounded), and returns (ids, merged equipment map).
/// For kinds whose `finalizeSpawn` grants NO equipment (the witch — no
/// `setItemSlot` anywhere in its spawn chain) NO Equipment packets are ever
/// sent; use [`summon_plain_bare`] for those.
async fn summon_plain_with_equipment(
    b: &Backend,
    c: &Client,
    kind: &str,
    positions: &[[f64; 3]],
) -> (
    Vec<i32>,
    HashMap<i32, HashMap<u8, (String, Vec<i32>)>>,
    Vec<Event>,
) {
    let mark = c.mark();
    let ids = summon_batch(b, c, kind, positions, "").await;
    let n = positions.len();
    wait_events(
        b,
        c,
        mark,
        20,
        &format!("{n} Equipment packets of {kind}"),
        |ev| {
            let mut seen: HashSet<i32> = HashSet::new();
            for e in ev {
                if let Cb::Equipment { id, .. } = &e.pkt {
                    seen.insert(*id);
                }
            }
            seen.len() >= n
        },
    )
    .await;
    b.quiet().await;
    let ev = c.events_since(mark);
    let map = equipment_map(&ev);
    (ids, map, ev)
}

/// Plain summons WITHOUT the equipment wait — for kinds whose `finalizeSpawn`
/// grants no equipment (no `SetEquipment` is ever sent for them; the observed
/// stock dump of 60 witches: AddEntity + EntityData only). `summon_batch`
/// already asserts every success reply and every AddEntity at its position;
/// the caller scans the returned events for whatever equipment (if any)
/// arrived, and the scenario's in-scenario control carries the positive
/// evidence that the equipment channel works.
async fn summon_plain_bare(
    b: &Backend,
    c: &Client,
    kind: &str,
    positions: &[[f64; 3]],
) -> (Vec<i32>, Vec<Event>) {
    let mark = c.mark();
    let ids = summon_batch(b, c, kind, positions, "").await;
    b.quiet().await;
    let ev = c.events_since(mark);
    (ids, ev)
}

/// VANILLA: `PatrollingMonster.finalizeSpawn` (`PatrollingMonster.java:67-82`)
/// rolls a patrol captain with `level.getRandom().nextFloat() < 0.06F` for
/// every spawn reason outside {PATROL, EVENT, STRUCTURE} (:68 — a plain
/// `/summon` runs `EntitySpawnReason.COMMAND`, `SummonCommand.java:71-75`, so
/// the roll is ACTIVE); a captain (with `canBeLeader()` true — pillager,
/// :62-64) gets HEAD = the ominous banner (`Raid.getOminousBannerInstance`,
/// `Raid.java:704-705` — the `white_banner` item carrying the four-component
/// patch of `getBannerComponentPatch` :689-700) and `setDropChance(HEAD,
/// 2.0F)` (:72-75). `Pillager.finalizeSpawn` (`Pillager.java:147-159`) gives
/// EVERY summoned pillager a CROSSBOW mainhand before the super call.
/// PATH: 200 plain `/summon minecraft:pillager` on a 3-block grid → the
/// tracking-start pairing bundle (AddEntity + Equipment, spawn tick).
/// EXPECT: 200 AddEntity; every pillager slot 0 = `crossbow`; slot 5 is
/// either the `white_banner` carrying ALL FOUR patch component ids or ABSENT;
/// at least one captain (the roll fired); no other equipment slots.
/// WHY: the 6% roll is a per-summon uniform draw — P(no captain in 200) =
/// 0.94^200 ≈ 4.2e-6 (disclosed; not asserted as a distribution — only the
/// every-run guarantee "≥1" with that bound and the structural contract).
/// The banner patch VALUES are owned by `edge_raid_waves` (wire-verified,
/// `entities-edge_raid.md` Open questions 1); this slice asserts component-id
/// PRESENCE in the patrol-captain context.
/// DETECTS: a captain roll that never fires, a banner without the patch
/// components, a banner on the wrong slot, equipment beyond mainhand/HEAD, a
/// missing crossbow (finalizeSpawn not run for COMMAND summons).
/// LIMITS: the captain COUNT is disclosed, not distribution-asserted (a
/// two-sided binomial range would flake); the 1/300 crossbow-enchantment
/// provider (`Pillager.java:161-169`) may add the `enchantments` component to
/// some crossbows (harness-decodable; the item id is unaffected).
async fn sc_summoned_pillagers_roll_captains_at_six_percent_with_the_banner_contract(b: &Backend) {
    let c = patrol_setup(b, "summoned_pillagers_roll_captains").await;
    let positions = roll_grid();
    let (ids, map, ev) = summon_plain_with_equipment(b, &c, "pillager", &positions).await;
    assert_eq!(ids.len(), 200, "PRECONDITION: 200 summons");

    let patch = banner_patch_component_ids();
    let mut failures: Vec<String> = Vec::new();
    let mut captains = 0usize;
    for id in &ids {
        let Some(slots) = map.get(id) else {
            failures.push(format!("pillager {id} got no equipment packet"));
            continue;
        };
        // Slot hygiene: only mainhand (0) and HEAD (5) may appear.
        for slot in slots.keys() {
            if *slot != 0 && *slot != 5 {
                failures.push(format!("pillager {id} carries unexpected slot {slot}"));
            }
        }
        // Every summoned pillager: the finalizeSpawn crossbow.
        match slots.get(&0) {
            Some((name, _)) if name == "crossbow" => {}
            other => failures.push(format!(
                "pillager {id} mainhand {:?} != crossbow (SummonCommand finalizeSpawn)",
                other.map(|(n, _)| n)
            )),
        }
        // HEAD: the captain banner or nothing.
        match slots.get(&5) {
            Some((name, comps)) if name == "white_banner" => {
                for want in &patch {
                    if !comps.contains(want) {
                        failures.push(format!(
                            "pillager {id} banner lacks the {want} component of the ominous patch"
                        ));
                    }
                }
                captains += 1;
            }
            Some((name, _)) => failures.push(format!(
                "pillager {id} HEAD slot holds {name}, expected the white_banner ominous patch or nothing"
            )),
            None => {}
        }
    }
    // The 6% roll: at least one captain in 200 (bound 0.94^200 ≈ 4.2e-6).
    if captains == 0 {
        failures.push(
            "no captain among 200 plain summons — the 6% roll \
             (PatrollingMonster.finalizeSpawn :68) never fired; P(this) \
             = 0.94^200 ≈ 4.2e-6"
                .to_string(),
        );
    }
    assert!(
        failures.is_empty(),
        "captain roll/equipment rows ({} captains of 200 — disclosed, \
         expectation 6%):\n{}\n{}",
        captains,
        failures.join("\n"),
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: a patrol captain's banner drops GUARANTEED on death —
/// `Mob.dropCustomDeathLoot` (`Mob.java:968-1000`) drops each non-empty slot
/// iff `!empty && !PREVENT_EQUIPMENT_DROP && (killedByPlayer || preserve) &&
/// nextFloat() < dropChance` (:993); the captain's HEAD chance is 2.0
/// (`PatrollingMonster.java:74`), which makes the comparison always true and
/// is PRESERVED (`DropChances.isPreserved` = chance > 1.0,
/// `DropChances.java:56-58`) so the killer requirement drops out. The banner
/// item has no durability (`Blocks.java:1080-1082`), so it drops pristine
/// (:995-997 skipped) at EXACTLY the captain's position
/// (`Entity.spawnAtLocation` offset (0,0,0), `Entity.java:2426-2438`).
/// Death removal: `LivingEntity.kill` → `die()` at command time; `tickDeath`
/// (`LivingEntity.java:579-586`) fires EntityEvent 60 + `remove(KILLED)` at
/// `deathTime >= 20`, and frozen-stock mobs tick only on stepped iterations.
/// PATH: plain summons in 20-rounds until a captain appears (≤10 rounds —
/// P(miss) = 0.94^200 ≈ 4.2e-6, disclosed) → console `kill <uuid>` → 25
/// stepped ticks.
/// EXPECT: exactly the banner drop contract — an `item` AddEntity at the
/// captain's AddEntity position stamped [t_kill−1, t_kill+1] whose DATA_8
/// stack is a count-1 `white_banner` carrying all four patch component ids;
/// EntityEvent 60 AND the RemoveEntities of the captain at t_kill+20 exactly.
/// WHY: chance 2.0 > 1.0 ⇒ preserved + `nextFloat() < 2.0` always true ⇒
/// guaranteed on ANY death (the console kill has no player entity — the
/// `preserve` branch carries it); the frozen-server mob-tick rule pins the
/// removal tick exactly (the G4 trap-9 command-stamp model).
/// DETECTS: a banner that never drops, a drop at the wrong position, a drop
/// without the patch components, a removal at the wrong tick, a "drop" that
/// is actually the crossbow mislabelled.
/// LIMITS: the crossbow (slot 0, chance 0.085) may ALSO drop (RNG — not
/// asserted either way); the death XP orbs (`Mob.java:345-365` — the banner
/// adds nothing at chance 2.0 > 1.0; the crossbow adds 1..3) belong to the
/// XP slices and are not asserted; the drop stamp window [t_kill−1, t_kill+1]
/// discloses the frozen-server broadcast-boundary artifact (the death+drop
/// itself is synchronous at command time — the G4 trap-9 stamp model).
async fn sc_captain_banner_drop_is_guaranteed_on_death(b: &Backend) {
    let c = patrol_setup(b, "captain_banner_drop").await;
    let grid = drop_grid();
    // Rounds of 20 plain summons until a captain (banner HEAD) appears.
    let mut captain: Option<(i32, [u8; 16], [f64; 3])> = None;
    let mut rounds = 0usize;
    while captain.is_none() && rounds < 10 {
        rounds += 1;
        let (ids, map, ev) = summon_plain_with_equipment(b, &c, "pillager", &grid).await;
        for id in &ids {
            let is_captain = map
                .get(id)
                .and_then(|m| m.get(&5))
                .is_some_and(|(name, comps)| {
                    name == "white_banner"
                        && banner_patch_component_ids()
                            .iter()
                            .all(|w| comps.contains(w))
                });
            if is_captain {
                let add = ev.iter().find_map(|e| match &e.pkt {
                    Cb::AddEntity {
                        id: i, uuid, pos, ..
                    } if *i == *id => Some((*uuid, *pos)),
                    _ => None,
                });
                let (uuid, pos) = add.expect("captain AddEntity");
                captain = Some((*id, uuid, pos));
                break;
            }
        }
    }
    let Some((cap_id, cap_uuid, cap_pos)) = captain else {
        panic!(
            "PRECONDITION: no captain in {rounds} rounds x 20 plain \
             summons — P(miss) = 0.94^200 ≈ 4.2e-6 (the 6% roll, \
             PatrollingMonster.finalizeSpawn :68)"
        );
    };

    // Kill the captain (console, no player entity — the `preserve` branch of
    // the drop condition carries the guarantee) and pin the frozen tick.
    let kmark = c.mark();
    kill_uuid_stock(b, cap_uuid).await;
    let Backend::Stock(s) = b else {
        unreachable!("require_surface admitted stock only")
    };
    let t_kill = s.game_time().await;
    // 25 stepped ticks: deathTime reaches 20 at t_kill+20 (frozen mobs tick
    // only on stepped iterations).
    b.tick(25).await;
    b.quiet().await;
    let ev = c.events_since(kmark);

    // The guaranteed banner drop at the captain's position.
    let want_item = vanilla::entity_type("item");
    let drops: Vec<(u64, i32, [f64; 3])> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::AddEntity { id, kind, pos, .. } if *kind == want_item => Some((e.tick, *id, *pos)),
            _ => None,
        })
        .collect();
    let banner = drops.iter().find(|(t, id, p)| {
        *p == cap_pos
            && *t >= t_kill.saturating_sub(1)
            && *t <= t_kill + 1
            && dropped_stack(&ev, *id).is_some_and(|s| s.name() == "white_banner" && s.count == 1)
    });
    let Some((_, banner_id, _)) = banner else {
        panic!(
            "the captain's banner must drop guaranteed at its position \
             (chance 2.0, preserved — Mob.java:993; DropChances.java:56-58); \
             captain {cap_id} at {cap_pos:?}, kill tick {t_kill}, item \
             entities in window: {drops:?}\n{}",
            fmt_events(&ev)
        );
    };
    let stack = dropped_stack(&ev, *banner_id).expect("banner stack");
    for want in banner_patch_component_ids() {
        assert!(
            stack.components.iter().any(|(i, _)| *i == want),
            "dropped banner lacks the {want} component of the ominous patch \
             (Raid.getBannerComponentPatch :689-700 — values owned by \
             edge_raid_waves)\n{}",
            fmt_events(&ev)
        );
    }

    // Death removal: EntityEvent 60 + RemoveEntities at t_kill+20 exactly.
    let ev60: Vec<&Event> = ev
        .iter()
        .filter(|e| matches!(e.pkt, Cb::EntityEvent { id, event } if id == cap_id && event == 60))
        .collect();
    assert_eq!(
        ev60.len(),
        1,
        "PRECONDITION: exactly one EntityEvent 60 (tickDeath, \
         LivingEntity.java:579-586):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        ev60[0].tick,
        t_kill + 20,
        "EntityEvent 60 at kill+20 (deathTime >= 20 on stepped ticks)"
    );
    let removals = removed_ticks(&ev, cap_id);
    assert_eq!(
        removals,
        vec![t_kill + 20],
        "the captain's RemoveEntities lands at kill+20 exactly (tickDeath \
         removes at deathTime 20)\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: the NBT-summon boundary — `/summon <type> <pos> <nbt>` passes
/// `finalize = false` (`SummonCommand.java:37-45,49-83`): the NBT IS applied
/// (`EntityType.loadEntityRecursive` → `load`/`readAdditionalSaveData`,
/// `EntityType.java:340-397` — `PatrolLeader`/`Patrolling` ride
/// `PatrollingMonster.java:55-60`) but `finalizeSpawn` NEVER runs, so the
/// captain banner (:72-75) and the pillager crossbow (`Pillager.java:147-159`)
/// are NOT granted — the banner cannot be NBT-faked; it comes only from a
/// spawn finalization.
/// PATH: NBT summon `{Patrolling:1b,PatrolLeader:1b}` at P1 + a PLAIN summon
/// at P2 in the same window (the positive equipment-channel control).
/// EXPECT: the NBT captain has NO slot-5 entry and NO slot-0 entry in any
/// Equipment packet; the plain control carries the slot-0 `crossbow`
/// (proving the equipment channel delivers in this window).
/// WHY: `createEntity`'s `finalize` flag is the only difference between the
/// two grammar branches; `loadEntityRecursive` contains no finalizeSpawn
/// (`loadStaticEntity` → `create` only).
/// DETECTS: an NBT summon that finalizes anyway (a banner appearing on a
/// flag-only captain), a finalizeSpawn that skips the crossbow for plain
/// summons, an equipment channel that silently delivers nothing (the control
/// catches it).
/// LIMITS: the NBT flags themselves are server-side state (not wire-visible);
/// their behavioural effect is witnessed by `edge_patrol_group` (the target
/// NBT drives the patrol goal). The captain sits ≥5 blocks from the control —
/// with no `patrol_target` its goal can never activate
/// (`LongDistancePatrolGoal.canUse` requires `hasPatrolTarget`, :149-153).
async fn sc_nbt_captain_flags_alone_grant_no_banner_or_weapon(b: &Backend) {
    let c = patrol_setup(b, "nbt_captain_flags").await;
    let nbt_pos = [10.5, 64.0, 10.5];
    let plain_pos = [15.5, 64.0, 10.5];
    let mark = c.mark();
    let nbt = summon(
        b,
        &c,
        "pillager",
        nbt_pos,
        "{Patrolling:1b,PatrolLeader:1b}",
    )
    .await;
    let plain = summon(b, &c, "pillager", plain_pos, "").await;
    b.quiet().await;
    let ev = c.events_since(mark);
    let map = equipment_map(&ev);

    // The NBT captain: no banner, no weapon — finalizeSpawn never ran.
    let nbt_slots = map.get(&nbt.id);
    for slot in [0u8, 5] {
        assert!(
            nbt_slots.and_then(|m| m.get(&slot)).is_none(),
            "the NBT-summoned captain must NOT carry slot {slot} equipment \
             — finalize=false skips finalizeSpawn (SummonCommand.java:71-75, \
             :37-45); got {:?}\n{}",
            nbt_slots.and_then(|m| m.get(&slot)),
            fmt_events(&ev)
        );
    }
    // The plain control: the finalizeSpawn crossbow (channel proof).
    match map.get(&plain.id).and_then(|m| m.get(&0)) {
        Some((name, _)) if name == "crossbow" => {}
        other => panic!(
            "PRECONDITION: the plain-summoned control carries the \
             crossbow (equipment channel proof); got {other:?}\n{}",
            fmt_events(&ev)
        ),
    }
    c.assert_healthy();
}

/// VANILLA: the peaceful summon gate — `SummonCommand.createEntity`
/// (`SummonCommand.java:52-54`) refuses `!isAllowedInPeaceful()` types with
/// `commands.summon.failed.peaceful`; all five illagers are
/// `.notInPeaceful()` (`EntityTypes.java:218,291,303,339,343` — pillager
/// :291 among them). The gate is difficulty-specific: the same summon
/// succeeds once the difficulty leaves peaceful.
/// PATH: `difficulty peaceful` → `/summon minecraft:pillager` → exactly one
/// red `commands.summon.failed.peaceful`; `difficulty normal` → the same
/// summon succeeds with the AddEntity at the position.
/// EXPECT: the peaceful failure key EXACTLY (not the generic
/// `commands.summon.failed`), then success — the gate is the difficulty, not
/// the roster.
/// WHY: `isAllowedInPeaceful` is the entity-type flag; the peaceful check
/// precedes entity creation, so no AddEntity can appear while peaceful.
/// DETECTS: a summon that succeeds on peaceful, a wrong failure key (which
/// would conflate the roster failure with the peaceful gate), a gate that
/// never lifts.
/// LIMITS: SmolMC's own peaceful check (handlers.rs:1509-1510 at pin
/// `0e4e320`) sits AFTER the MobKind roster check (:1505-1506) — for a
/// pillager it is unreachable (the roster fails first with
/// `commands.summon.failed`); the mask fires before any of this runs
/// (`require_surface`).
async fn sc_peaceful_difficulty_blocks_illager_summon(b: &Backend) {
    let c = patrol_setup(b, "peaceful_summon_gate").await;
    set_difficulty(b, &c, OP, "peaceful", 0).await;
    b.quiet().await;
    let pos = [10.5, 64.0, 10.5];
    let cmd = summon_cmd("pillager", pos, "");
    let (texts, ev) = reply(b, &c, &cmd).await;
    assert!(
        texts.len() == 1
            && is_failure(&texts[0])
            && key_of(&texts[0]).as_deref() == Some("commands.summon.failed.peaceful"),
        "/{cmd}: peaceful must fail with exactly one red \
         commands.summon.failed.peaceful (SummonCommand.java:52-54; \
         EntityTypes.java:291 notInPeaceful); got: {}",
        super::edge_spawn_support::show(&texts)
    );
    // The gate precedes entity creation: no AddEntity may appear while peaceful.
    let want = vanilla::entity_type("pillager");
    let adds: Vec<&Event> = ev
        .iter()
        .filter(|e| matches!(e.pkt, Cb::AddEntity { kind: k, .. } if k == want))
        .collect();
    assert!(
        adds.is_empty(),
        "no pillager AddEntity may appear while peaceful: {adds:?}\n{}",
        fmt_events(&ev)
    );
    // The gate is difficulty-specific: the same summon succeeds on normal.
    set_difficulty(b, &c, OP, "normal", 2).await;
    b.quiet().await;
    summon(b, &c, "pillager", [13.5, 64.0, 10.5], "").await;
    c.assert_healthy();
}

/// VANILLA: the `canBeLeader()` override exclusion — the 6% captain roll
/// (`PatrollingMonster.finalizeSpawn` :68) ends with `&& this.canBeLeader()`;
/// a WITCH overrides `canBeLeader()` to FALSE (`Witch.java:255-257` — the
/// Ravager does too, `Ravager.java:365-367`), so a witch NEVER becomes a
/// patrol captain through any spawn reason: its HEAD slot can never carry
/// the banner, deterministically (no RNG involved in the exclusion).
/// PATH: 60 plain `/summon minecraft:witch` + the 200-pillager roll grid as
/// the IN-SCENARIO positive control (the banner channel demonstrably works
/// on this backend — the pillager side carries the same disclosed ≥1 bound
/// as the roll witness). The witches' `finalizeSpawn` grants NO equipment at
/// all (no `setItemSlot` in the witch/raider/patrolling spawn chain), so no
/// `SetEquipment` is ever sent for them — the observed stock dump of 60
/// witches: AddEntity + EntityData only.
/// EXPECT: ZERO slot-5 entries across all 60 witches (deterministic — and
/// zero Equipment packets at all, asserted by the scan); the 200 pillagers
/// yield ≥1 captain (bound 0.94^200 ≈ 4.2e-6) and every captain banner is the
/// `white_banner` carrying the four patch components.
/// WHY: the exclusion is a boolean guard before any draw — P(witch captain)
/// = 0 exactly; the pillager control makes the witch zero a real negative
/// (AUTHORING: a negative needs positive evidence of its trigger in the same
/// scenario — here the trigger is "the captain/banner machinery works", and
/// the 60 witch AddEntitys are the positive evidence the witches were
/// observed at all).
/// DETECTS: a witch captain (the canBeLeader guard ignored/inverted), a
/// banner channel that silently delivers nothing (the control catches it).
/// LIMITS: the Ravager exclusion shares the same one-line override and is
/// cited, not summoned (the fact class is witnessed once); the witch control
/// batch reuses the roll witness's disclosed bound.
async fn sc_witch_never_rolls_a_captain_while_pillagers_do(b: &Backend) {
    let c = patrol_setup(b, "witch_captain_exclusion").await;
    // The witches: deterministic zero captains. No equipment wait — the
    // witch spawn chain grants no equipment (no SetEquipment is ever sent).
    let (witch_ids, witch_ev) = summon_plain_bare(b, &c, "witch", &witch_grid()).await;
    assert_eq!(witch_ids.len(), 60, "PRECONDITION: 60 witch summons");
    let witch_map = equipment_map(&witch_ev);
    let mut witch_failures: Vec<String> = Vec::new();
    for id in &witch_ids {
        match witch_map.get(id).and_then(|m| m.get(&5)) {
            Some((name, _)) => witch_failures.push(format!(
                "witch {id} carries HEAD slot {name} — canBeLeader() is FALSE \
                 (Witch.java:255-257): the 6% roll is excluded before any \
                 draw (PatrollingMonster.finalizeSpawn :68)"
            )),
            None => {}
        }
    }
    assert!(
        witch_failures.is_empty(),
        "witch captain rows ({} of 60):\n{}\n{}",
        witch_failures.len(),
        witch_failures.join("\n"),
        fmt_events(&witch_ev)
    );
    // The in-scenario positive control: the pillager roll fires (same
    // disclosed bound as the roll witness) and every captain banner carries
    // the ominous patch.
    let (_ids, map, ev) = summon_plain_with_equipment(b, &c, "pillager", &roll_grid()).await;
    let patch = banner_patch_component_ids();
    let mut captains = 0usize;
    let mut failures = witch_failures;
    for (id, slots) in &map {
        if let Some((name, comps)) = slots.get(&5) {
            if name != "white_banner" {
                failures.push(format!("pillager {id} HEAD slot holds {name}"));
                continue;
            }
            for want in &patch {
                if !comps.contains(want) {
                    failures.push(format!(
                        "pillager {id} captain banner lacks the {want} component"
                    ));
                }
            }
            captains += 1;
        }
    }
    if captains == 0 {
        failures.push(
            "no captain among the 200 control pillagers — the banner channel \
             control failed; P(this) = 0.94^200 ≈ 4.2e-6"
                .to_string(),
        );
    }
    assert!(
        failures.is_empty(),
        "witch exclusion / pillager control rows ({} control captains of \
         200):\n{}\n{}",
        captains,
        failures.join("\n"),
        fmt_events(&ev)
    );
    c.assert_healthy();
}

dual! {
    summoned_pillagers_roll_captains_at_six_percent_with_the_banner_contract / stock_summoned_pillagers_roll_captains_at_six_percent_with_the_banner_contract => sc_summoned_pillagers_roll_captains_at_six_percent_with_the_banner_contract();
    captain_banner_drop_is_guaranteed_on_death / stock_captain_banner_drop_is_guaranteed_on_death => sc_captain_banner_drop_is_guaranteed_on_death();
    nbt_captain_flags_alone_grant_no_banner_or_weapon / stock_nbt_captain_flags_alone_grant_no_banner_or_weapon => sc_nbt_captain_flags_alone_grant_no_banner_or_weapon();
    witch_never_rolls_a_captain_while_pillagers_do / stock_witch_never_rolls_a_captain_while_pillagers_do => sc_witch_never_rolls_a_captain_while_pillagers_do();
    peaceful_difficulty_blocks_illager_summon / stock_peaceful_difficulty_blocks_illager_summon => sc_peaceful_difficulty_blocks_illager_summon();
}
