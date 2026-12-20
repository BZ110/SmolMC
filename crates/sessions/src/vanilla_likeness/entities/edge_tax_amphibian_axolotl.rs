//! `edge_tax_amphibian` AXOLOTL rows — the air-supply wire contract (A1/A2),
//! the splash-water rehydrate with its 6000 clamp + out-of-AABB control
//! (A3), the play-dead trigger lattice + its regeneration-heal and
//! ambient-suppression consequences (A4), the exact 199-tick play-dead wire
//! duration + the re-trigger gate (A5), the bucket capture/release round
//! trip with variant/baby/from-bucket preservation (A6), the FromBucket-NBT
//! despawn immunity (A7) and the ambient water/air variant selection with
//! the tadpole null-ambient negative (A8). Status: AWAITING VALIDATION.
//!
//! The full wire-shape inventory (indices, air/rehydrate/play-dead/bucket
//! source chains, the trigger-probability lattice, the SmolMC surface
//! investigation) lives in `edge_tax_amphibian_support` and is repeated per
//! test in the VANILLA blocks below. Dedup citations:
//! - dry-out DAMAGE at `{Air:-15}` (2 hits, 20 ticks apart, health 14→10):
//!   `combat/edge_residual_mobs::axolotl_dries_out_every_twenty_ticks` —
//!   CITED; this slice pins the AIR WIRE side (index 1) instead.
//! - axolotl VARIANT NBT sync (index 18, ZERO strategy):
//!   `edge_spawn_nbt::int_variant_tags` — CITED.
//! - axolotl category pairing (AXOLOTLS) + NoAI summon: `edge_spawn_summon`
//!   — CITED. Instant-despawn distances + the CustomName persistence row:
//!   `edge_spawn_despawn` — CITED (A7 adds the FromBucket NBT leg).
//! - registry metadata (clientTrackingRange 10, updateInterval 3,
//!   AXOLOTLS): `edge_sync2_cadence`/`edge_sync2_rows` — CITED.
//! - attributes (max_health 14, attack 2, speed 1, step 1): `attr_base_rows`
//!   — CITED (the 90-species matrix includes axolotl/frog/tadpole).
//! - loot table `entities/axolotl` (empty): `edge_loot2_rows` — CITED.
//! - ambient cadence mechanism + sound wire shape: `edge_sounds` (its five
//!   summonable-kind rows; amphibians were NOT covered there — grep) —
//!   mechanism CITED, species rows NEW here.
//!
//! SmolMC mask ordering (HISTORY — superseded by U6, 2026-12-20): every
//! scenario used to run its terrain fixtures and then its FIRST `/summon`,
//! which answered the uniform `commands.summon.failed` (the
//! `edge_tax_equine` pattern, old `handlers.rs:1199-1201` cite). At main
//! `1f246bd` the axolotl IS rostered (`mobs.rs:109`/:199; the CURRENT
//! roster-miss refusal is `handlers.rs:1506`) so the summons succeed and
//! every row now runs its real assertions: A1-A3 defect reds (the mob air
//! value is never wire-synced — pairing `mobs.rs spawn_packets` :1002-1058
//! carries no index 1), A4/A5 defect reds (no play-dead concept), A6
//! defect red (no Bucketable/mob-capture). A7/A8 are RE-MASKED setup rows
//! (A7: `FromBucket:1b` is dropped by the SpawnMob field list
//! `handlers.rs:1514-1531` — U2 ruling; A8: the tadpole summon is refused
//! at `handlers.rs:1506` — Ruling C). Per-row outcome notes sit above each
//! fn; the support-module SmolMC-surface block carries the family record.
//! `weather clear` / gamerule hygiene still run AFTER the summon (they are
//! stock-side contamination guards, never mask points).

use super::edge_tax_amphibian_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::vanilla;

const OP_AXO: &str = "TaxAmAxo";
const OP_AIR: &str = "TaxAmAir";
const OP_HYDRATE: &str = "TaxAmHydr";
const OP_DEAD: &str = "TaxAmDead";
const OP_DUR: &str = "TaxAmDur";
const OP_BUCKET: &str = "TaxAmBuck";
const OP_DESPAWN: &str = "TaxAmDspw";
const OP_SND: &str = "TaxAmSnd";

/// The water pen interior is (4..8, 4..8) with the stone ring (3..9); the
/// pool floor is water at y 63 (the grass layer replaced), so an entity
/// summoned at y 63.5 has its bbox inside the water block.
const POOL_X0: i32 = 4;
const POOL_Z0: i32 = 4;

/// The five punched-axolotl cells inside the pen.
const PUNCH_CELLS: [(f64, f64); PUNCH_TARGETS] =
    [(4.5, 4.5), (7.5, 4.5), (4.5, 7.5), (7.5, 7.5), (6.5, 5.5)];

/// Spawn the five schedule axolotls in the pen; returns their ids.
/// ALL FIVE carry `{Silent:1b}` (A4's attribution law — the candidates
/// must never emit ambients that could contaminate the suppression window;
/// A4 un-silences the triggered X via `/data merge` after the anchor, and
/// A5 has no sound assertions, so the silent schedule is shared).
async fn summon_schedule_axolotls(b: &Backend, c: &Client) -> Vec<i32> {
    let mut axos = Vec::new();
    for (x, z) in PUNCH_CELLS {
        let (_, id, _, _) = summon_wait_trim(
            b,
            c,
            "axolotl",
            [x, 63.5, z],
            "{Silent:1b,PersistenceRequired:1b}",
        )
        .await;
        axos.push(id);
    }
    axos
}

// ---------------------------------------------------------------------------
// A1 — the air-supply WIRE contract on dry land
// ---------------------------------------------------------------------------

/// VANILLA: `world/entity/animal/axolotl/Axolotl.java` — the air value is
/// ENTITY-DATA index 1 (`Entity.DATA_AIR_SUPPLY_ID`, `Entity.java:265`),
/// initialized in the `Entity` CONSTRUCTOR to `getMaxAirSupply()` — a
/// VIRTUAL call resolving to `Axolotl.getMaxAirSupply()` = **6000**
/// (`Axolotl.java:300-303`; `Entity.java:339`). Pairing packets carry only
/// NON-default values (`SynchedEntityData.getNonDefaultValues` :103-116),
/// so a plain axolotl's AddEntity pairing OMITS index 1 (health index 9 =
/// 14.0 is present — `attr_base` CITED). On dry ground `baseTick` →
/// `handleAirSupply` (:192-204, gated `!isNoAi`) → `isInWaterOrRain()`
/// false → `setAirSupply(pre − 1)` (:283) → one dirty update per tick.
/// `weather clear` pins out rain (the `isInWaterOrRain` rain leg,
/// `Entity.java:1727-1735`); a fresh world cannot rain before
/// `RAIN_DELAY` = 12000 ticks (`ServerLevel.java:195`) regardless.
/// PATH: op player; summon `{PersistenceRequired:1b}` on dry grass (AI ON —
/// NoAI would skip `handleAirSupply`); weather clear; 30 stepped ticks.
/// EXPECT: pairing has NO index-1 value and index 9 = 14.0; then exactly
/// 30 index-1 updates, the arithmetic sequence 5999, 5998, …, 5970, one per
/// tick, first at ≥ T0+1, last at ≤ T0+31; zero `dry_out` DamageEvents
/// (air never reaches −20: `LivingEntity.java:506-508`).
/// WHY: the decrement is unconditional per baseTick while out of water;
/// 6000 − k after k ticks is exact integer arithmetic.
/// DETECTS: air not synced (no index-1 updates), a wrong initial value
/// (pairing showing 3000 or 6000), a wrong decrement rate (0.5/tick or
/// every-2-ticks), dry-out damage leaking in, rain refilling air.
/// LIMITS: the sealed dry cell pins the land state (no water body can pull
/// the wanderer into the reset branch inside the window); the dry-out
/// DAMAGE side at `{Air:-15}` is the `edge_residual_mobs` contract
/// (CITED), not re-pinned here.
// U6 UNMASKED — genuine defect red (MISSING): the summon succeeds (the
// axolotl is rostered, mobs.rs:199) and the row runs to the air-sequence
// assertion; production never syncs the mob air value (the pairing
// mobs.rs spawn_packets :1002-1058 carries no index 1; a plain summon
// leaves air = None, mobs.rs:1196), so the 30-update dry-land stream
// never exists. No assertion change — the contract is carried by this red.
async fn sc_axolotl_air_supply_wire_decrements_on_dry_land(b: &Backend) {
    let c = rig(b, OP_AXO, [8.5, 64.0, 8.5]).await;
    // The sealed dry cell pins the subject's land state: the IDLE
    // `TryFindLiquid(6, 0.15, AXOLOTL_TRIES_TO_FIND)` could otherwise pull
    // a wandering axolotl into a nearby water body inside the 30-tick
    // window (the reset branch would then break the exact sequence).
    sealed_cell(b, &c, 10, 8).await;
    let m = c.mark();
    let (t0, id, pos, _) = summon_wait_trim(
        b,
        &c,
        "axolotl",
        [10.5, 64.0, 8.5],
        "{PersistenceRequired:1b}",
    )
    .await;
    assert!(
        pos == [10.5, 64.0, 8.5],
        "summon position drifted: {pos:?} (frac_coord trap)"
    );
    weather_clear(b, &c).await;

    // Pairing: the FIRST SetEntityData for the id carries the non-default
    // values only — index 1 must be ABSENT (6000 = the constructor
    // default), index 9 = 14.0 present.
    let ev0 = c.events_since(m);
    let pairing = ev0
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == id => Some(values.clone()),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: no pairing SetEntityData for the axolotl:\n{}",
                fmt_events(&ev0)
            )
        });
    assert!(
        !pairing.iter().any(|(k, _)| *k == IDX_AIR),
        "vanilla: the plain axolotl pairing must OMIT index 1 (air 6000 == \
         the Entity-constructor default, SynchedEntityData.java:103-116): {pairing:?}"
    );
    assert_eq!(
        pairing
            .iter()
            .find(|(k, _)| *k == IDX_HEALTH)
            .map(|(_, v)| v.clone()),
        Some(MetaValue::Float(14.0)),
        "vanilla: pairing health index 9 = 14.0 (Axolotl.createAttributes): {pairing:?}"
    );

    steps(b, 30).await;
    b.quiet().await;
    let ev = c.events_since(m);
    let air = meta_ints(&ev, id, IDX_AIR);
    let expected: Vec<i32> = (1..=30i32).map(|k| AXOLOTL_MAX_AIR - k).collect();
    assert_eq!(
        air.len(),
        30,
        "vanilla: exactly one air update per dry-land tick (5999..5970), \
         got {}:\n{}",
        air.len(),
        fmt_events(&ev)
    );
    for (i, (got, want_v)) in air.iter().zip(expected.iter()).enumerate() {
        assert!(
            got.0 >= t0 + 1 + i as u64,
            "vanilla: air update #{i} arrived before its tick {}: {got:?} (T0 {t0})",
            t0 + 1 + i as u64
        );
        assert_eq!(
            got.1, *want_v,
            "vanilla: the air sequence must be 6000−k exactly (update #{i}: got {got:?}, want value {want_v})"
        );
    }
    assert!(
        air.last().map(|a| a.0 <= t0 + 31).unwrap_or(false),
        "vanilla: the 30th air update (5970) must land by tick {}: last {:#?}",
        t0 + 31,
        air.last()
    );
    let dry = hit_ticks(&c, &ev, id, "dry_out");
    assert!(
        dry.is_empty(),
        "vanilla: no dry-out damage while air > −20 (LivingEntity.java:506-508): {dry:?}"
    );
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// A2 — water resets air to the max, once
// ---------------------------------------------------------------------------

/// VANILLA: `Axolotl.handleAirSupply` (`Axolotl.java:281-292`): the ELSE
/// branch (alive && `isInWaterOrRain()`) sets air to `getMaxAirSupply()` =
/// 6000 EVERY tick — but `SynchedEntityData.set` marks dirty only on an
/// actual change (`ObjectUtils.notEqual`, `SynchedEntityData.java:68-74`):
/// the NBT `{Air:100}` made the CURRENT value 100 ≠ the 6000 default, so
/// the first in-water tick sends exactly ONE update to 6000; from then on
/// 6000 → 6000 is not dirty and NOTHING more is sent.
/// PATH: op player outside the pen; walled 5×5 water pen (grass y63
/// replaced by water); summon `{Air:100,PersistenceRequired:1b}` at y 63.5
/// (bbox inside the water block → `isInWater` true); 33 stepped ticks.
/// EXPECT: pairing index 1 = 100 (non-default); EXACTLY ONE index-1 update
/// after pairing, value 6000, within [T0+1, T0+3]; NO further index-1
/// updates through T0+33; zero `dry_out`.
/// WHY: 100 → 6000 is the else-branch reset; the silence afterwards is the
/// not-dirty-on-equal semantics — a build that re-sent every tick (or kept
/// decrementing in water) fails the count.
/// DETECTS: air not reset in water, a reset that keeps decrementing, a
/// spurious per-tick re-send of the same value.
/// LIMITS: the axolotl swims inside the walled pen (position not asserted);
/// no weather fixture here on purpose — the WATER branch must do the work
/// (a fresh world cannot rain within the window anyway,
/// `ServerLevel.java:195`); the dry-out damage side is `edge_residual_mobs`
/// (CITED).
// U6 UNMASKED — genuine defect red (MISSING): `{Air:100}` IS parsed
// (handlers.rs:1529) so the summon-side premise holds, but the air value
// is never wire-synced (no index 1 in the mob pairing, mobs.rs
// spawn_packets :1002-1058) and there is no in-water reset (mobs.rs:2269
// "LIMIT: no water/rain recovery") — the row fails at its pairing-air
// anchor. No assertion change.
async fn sc_axolotl_air_resets_to_max_in_water_once(b: &Backend) {
    let c = rig(b, OP_AIR, [2.5, 64.0, 2.5]).await;
    water_pen(b, &c, POOL_X0, POOL_Z0).await;
    let m = c.mark();
    let (t0, id, _, _) = summon_wait_trim(
        b,
        &c,
        "axolotl",
        [6.5, 63.5, 6.5],
        "{Air:100,PersistenceRequired:1b}",
    )
    .await;

    let ev0 = c.events_since(m);
    let pairing_air = ev0.iter().find_map(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == id => values
            .iter()
            .find(|(k, _)| *k == IDX_AIR)
            .map(|(_, v)| v.clone()),
        _ => None,
    });
    assert_eq!(
        pairing_air,
        Some(MetaValue::Int(100)),
        "vanilla: the {{Air:100}} NBT read (Entity.java:2343) must pair at \
         index 1 (non-default): {pairing_air:?}\n{}",
        fmt_events(&ev0)
    );

    steps(b, 33).await;
    b.quiet().await;
    let ev = c.events_since(m);
    let air = meta_ints(&ev, id, IDX_AIR);
    let post: Vec<&(u64, i32)> = air.iter().filter(|(t, _)| *t > t0).collect();
    assert_eq!(
        post.len(),
        1,
        "vanilla: EXACTLY one air update after the in-water reset (6000 == \
         default → not dirty afterwards, SynchedEntityData.java:68-74), \
         got {post:?}\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        post[0].1, AXOLOTL_MAX_AIR,
        "vanilla: the reset value is getMaxAirSupply() = 6000 (Axolotl.java:289,300-303)"
    );
    assert!(
        post[0].0 >= t0 + 1 && post[0].0 <= t0 + 3,
        "vanilla: the reset lands on the first in-water tick: {:?}",
        post[0]
    );
    let dry = hit_ticks(&c, &ev, id, "dry_out");
    assert!(dry.is_empty(), "vanilla: no dry-out in water: {dry:?}");
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// A3 — splash-water rehydrate (+1800, clamped at 6000, AABB-bounded)
// ---------------------------------------------------------------------------

/// VANILLA: `AbstractThrownPotion.onHit` (:82-90) runs
/// `affectEntitiesAround` on EVERY hit; :111-148: the AABB is the
/// projectile bbox inflated (4, 2, 4) and every `Axolotl` inside receives
/// `rehydrate()` when the potion is in `minecraft:rehydrates_axolotls` —
/// exactly `minecraft:water` (`data/minecraft/tags/potion/rehydrates_axolotls.json`;
/// `Potions.WATER` has no effects, `Potions.java:12`). `Axolotl.rehydrate`
/// (:294-298): air += 1800 (`REHYDRATE_AIR_SUPPLY` :94) clamped to
/// `getMaxAirSupply()` = 6000.
/// PATH: op player on dry grass; THREE NoAI axolotls — NoAI pins
/// `handleAirSupply` OFF (`Axolotl.baseTick:196`), so the air values stay
/// EXACT (no decay ambiguity) and the positions stay put: AX1
/// `{Air:3000}` 2.0 blocks east, AX2 `{Air:5000}` 3.5 east, CTRL
/// `{Air:2000}` 8.0 south (outside every splash AABB). One splash water
/// bottle thrown east at pitch +45° (`calculateViewVector`
/// `Entity.java:2123-2132`: positive pitch looks DOWN; shoot power 0.5,
/// `ThrowablePotionItem.java:17`): the projectile lands ~1 block out and
/// its hit AABB covers AX1+AX2 but not CTRL.
/// EXPECT: pairing index 1 = 3000/5000/2000; after the hit (bounded window
/// +5): AX1 index 1 == 4800 EXACTLY (3000+1800, no clamp), AX2 == 6000
/// EXACTLY (5000+1800 clamped — the clamp leg), CTRL: NO index-1 update at
/// all; zero `dry_out` anywhere; the `entity.splash_potion.throw` sound
/// (PLAYERS source 7, volume 0.5 — `SplashPotionItem.java:24`) proves the
/// throw action happened.
/// WHY: rehydrate is pure integer arithmetic on the synced air value; the
/// control separates "rehydrate ran" from "the potion's AABB happened to
/// cover everything".
/// DETECTS: rehydrate missing, +1800 not clamped (6800 on the wire), the
/// AABB ignoring entities (no jump) or unbounded (CTRL jumps), dry-out
/// leaking into the NoAI legs.
/// LIMITS: the landing point is throw-physics dependent; the ±4.1
/// horizontal AABB margin around a ~1-block landing covers 2.0/3.5 blocks
/// with ≥ 1.5 margin for both targets (disclosed lattice); a direct
/// ENTITY hit would run the same `affectEntitiesAround` (:82-90) so the
/// row is hit-type agnostic.
// U6 UNMASKED — genuine defect red (MISSING): NoAI + Air NBT parse
// (handlers.rs:1524/:1529) and splash potions ARE thrown
// (combat.rs:7821-7900), but the air pairing anchors (3000/5000/2000)
// never arrive (mob air never wire-synced, mobs.rs spawn_packets
// :1002-1058) and `rehydrate` is absent (grep at `1f246bd`) — the row
// fails at its first pairing anchor. No assertion change.
async fn sc_axolotl_rehydrate_splash_water_clamped_at_max(b: &Backend) {
    let c = rig(b, OP_HYDRATE, [8.5, 64.0, 8.5]).await;
    let m = c.mark();
    let (_t1, ax1, _, _) = summon_wait_trim(
        b,
        &c,
        "axolotl",
        [10.5, 64.0, 8.5],
        "{NoAI:1b,Air:3000,PersistenceRequired:1b}",
    )
    .await;
    let (_t2, ax2, _, _) = summon_wait_trim(
        b,
        &c,
        "axolotl",
        [12.0, 64.0, 8.5],
        "{NoAI:1b,Air:5000,PersistenceRequired:1b}",
    )
    .await;
    let (_t3, ctrl, _, _) = summon_wait_trim(
        b,
        &c,
        "axolotl",
        [8.5, 64.0, 16.5],
        "{NoAI:1b,Air:2000,PersistenceRequired:1b}",
    )
    .await;
    weather_clear(b, &c).await;

    // Pairing anchors (all three non-default at summon).
    let ev0 = c.events_since(m);
    for (id, want) in [(ax1, 3000), (ax2, 5000), (ctrl, 2000)] {
        let got = ev0.iter().find_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == id => values
                .iter()
                .find(|(k, _)| *k == IDX_AIR)
                .map(|(_, v)| v.clone()),
            _ => None,
        });
        assert_eq!(
            got,
            Some(MetaValue::Int(want)),
            "vanilla: pairing air for #{id} must be {want} (Entity.java:2343): {got:?}"
        );
    }

    give_splash_water(b, &c, OP_HYDRATE).await;
    let throw_mark = c.mark();
    c.send(out::use_item(0, 1, -90.0, 45.0));
    let thrown = await_event(b, &c, throw_mark, 30, "the splash potion AddEntity", |ev| {
        !added(ev, vanilla::entity_type("splash_potion")).is_empty()
    })
    .await;
    let (_throw_tick, potion, _, _) = added(&thrown, vanilla::entity_type("splash_potion"))
        .into_iter()
        .next()
        .expect("the predicate just saw it");
    // Positive evidence the throw action happened: the throw sound.
    let throw_sounds = sounds_named(&thrown, "entity.splash_potion.throw");
    assert_eq!(
        throw_sounds.len(),
        1,
        "vanilla: exactly one throw sound (SplashPotionItem.java:24):\n{}",
        fmt_events(&thrown)
    );
    // The hit (RemoveEntities of the potion) — bounded.
    let hit_ev = await_event(
        b,
        &c,
        throw_mark,
        30,
        "the splash potion hit removal",
        |ev| removed_at(ev, potion).is_some(),
    )
    .await;
    let hit_tick = removed_at(&hit_ev, potion).expect("the predicate just saw it");

    // Wait for the rehydrate wire updates (hit tick or the next sync).
    steps(b, 5).await;
    b.quiet().await;
    let ev = c.events_since(m);
    let a1 = meta_ints(&ev, ax1, IDX_AIR);
    let a2 = meta_ints(&ev, ax2, IDX_AIR);
    let ac = meta_ints(&ev, ctrl, IDX_AIR);
    // The air stream is NOT quiet: a NoAI dry axolotl below max air
    // REGENERATES +4/tick — `LivingEntity.baseTick` :455-457 (eyes NOT in
    // water + `getAirSupply() < getMaxAirSupply()` → `increaseAirSupply` =
    // `min(current + 4, max)`, :609-610). Run 1 proved it: 3000→3004→3008→…
    // (the AI-on A1 axolotl hides this — its `handleAirSupply` −1/tick
    // overwrites the +4 within the same baseTick, one packet per tick).
    // The rehydrate (splash hit → `AbstractThrownPotion` :137-147 →
    // `rehydrate()` Axolotl.java:294-298: `min(air + 1800, max)`) is the
    // ONLY ≥1800 delta in the stream; recovery coalescing between the last
    // observed update and the hit adds ≤ +4/tick.
    // A rehydrate wire jump is EITHER the full +1800 (AX1, unclamped: 3000 +
    // 1800 = 4800 < 6000, so the delta carries the whole constant) OR the
    // CLAMP landing (AX2: `min(5000 + 1800, 6000) = 6000` — Axolotl.java:297 —
    // so the air snaps to EXACTLY getMaxAirSupply() and the wire delta is < 1800:
    // 6000 − the last observed ~5016 ≈ 984, which a bare `>= 1800` filter can
    // never see; round 2 proved exactly this). The control (CTRL, Air:2000,
    // outside the AABB) is pure +4/tick recovery: never a >= 1800 delta and
    // never 6000. So ONE filter covers all three legs: delta >= 1800 (the
    // unclamped constant) OR "lands exactly at max air from strictly below"
    // (the clamp). NoAI recovery (+4/tick) needs 250 ticks to climb 5000 → 6000,
    // so a max-air landing inside the hit window is ONLY the rehydrate clamp.
    // Subtract the recovery of the matched dry control across the same
    // stepped interval. Both must show post-hit recovery packets. This
    // distinguishes even a one-unit rehydration error from coalescing.
    let control_air = |tick| {
        ac.iter()
            .find(|(t, _)| *t == tick)
            .unwrap_or_else(|| panic!("no control air sample at {tick}: {ac:?}"))
            .1
    };
    let control: Vec<_> = ac
        .iter()
        .copied()
        .filter(|(t, _)| *t >= hit_tick.saturating_sub(1))
        .collect();
    assert!(
        control.iter().any(|(t, _)| *t > hit_tick + 2) && control.len() >= 3,
        "outside control must continue recovering: {ac:?}"
    );
    for w in ac.windows(2) {
        assert_eq!(
            w[1].1 - w[0].1,
            4 * (w[1].0 - w[0].0) as i32,
            "outside control recovers four per tick: {ac:?}"
        );
    }
    let jumps: Vec<Vec<_>> = [&a1, &a2, &ac]
        .into_iter()
        .map(|s| {
            s.windows(2)
                .filter(|w| {
                    (w[1].1 - w[0].1 >= AXOLOTL_REHYDRATE
                        || (w[1].1 == AXOLOTL_MAX_AIR && w[0].1 < AXOLOTL_MAX_AIR))
                        && (hit_tick..=hit_tick + 2).contains(&w[1].0)
                })
                .map(|w| (w[0], w[1]))
                .collect()
        })
        .collect();
    assert_eq!(
        jumps[0].len(),
        1,
        "vanilla: AX1 gets exactly one rehydrate jump (≥1800 delta) at the \
         hit:\n{}",
        fmt_events(&ev)
    );
    let ((before, a1_prev), (after, a1_new)) = jumps[0][0];
    let recovered = control_air(after) - control_air(before);
    assert_eq!(
        a1_new - a1_prev - recovered,
        AXOLOTL_REHYDRATE,
        "unclamped splash increment after {recovered} recovery: {a1:?}, control {ac:?}"
    );
    assert!(
        a1_new < AXOLOTL_MAX_AIR,
        "vanilla: AX1 stays below max — the +1800 is NOT clamped at this \
         level ({a1_new} < 6000): {a1_prev} → {a1_new}"
    );
    assert_eq!(
        jumps[1].len(),
        1,
        "vanilla: AX2 gets exactly one rehydrate jump at the hit:\n{}",
        fmt_events(&ev)
    );
    let ((_, a2_prev), (_, a2_new)) = jumps[1][0];
    assert_eq!(
        a2_new, AXOLOTL_MAX_AIR,
        "vanilla: AX2's rehydrate CLAMPS to getMaxAirSupply() 6000 \
         (Axolotl.java:297 Math.min): {a2_prev} → {a2_new}"
    );
    assert!(
        a2_prev + AXOLOTL_REHYDRATE > AXOLOTL_MAX_AIR,
        "vanilla: the clamp FIRED for AX2 (prev + 1800 would exceed max): \
         {a2_prev} + 1800 > 6000"
    );
    // The control: pure recovery stream, NO jump (outside the AABB).
    assert!(
        jumps[2].is_empty(),
        "vanilla: the control axolotl 8 blocks south is OUTSIDE the splash \
         AABB — no ≥1800 jump (its +4/tick recovery continues): {:?}",
        jumps[2]
    );
    for id in [ax1, ax2, ctrl] {
        let dry = hit_ticks(&c, &ev, id, "dry_out");
        assert!(
            dry.is_empty(),
            "vanilla: NoAI axolotls never dry out: {dry:?}"
        );
    }
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// A4/A5 — play-dead: trigger lattice, heal + ambient consequences, duration
// ---------------------------------------------------------------------------

/// The punch schedule shared by A4/A5: 13 rounds × 5 batched bare-hand
/// punches (12-tick cadence), anchored at the first `PLAYING_DEAD` TRUE.
/// Returns (first-TRUE axolotl index, its TRUE tick).
///
/// Each eligible hit has at least a 1/9 trigger probability. Attack
/// strength resets within the batch. The 13 rounds cannot deal more
/// than 13 HP per target. The conditional bound excludes missed swings.
async fn play_dead_schedule(b: &Backend, c: &Client, mark: usize, axos: &[i32]) -> (usize, u64) {
    for _round in 0..PUNCH_ROUNDS {
        let mut pkts: Vec<Vec<u8>> = axos.iter().map(|id| out::attack(*id)).collect();
        pkts.push(out::client_tick_end());
        c.send_all(pkts);
        b.quiet().await;
        steps(b, PUNCH_INTERVAL).await;
        // Scan for the first TRUE (index 19 is a BOOLEAN).
        let ev = c.events_since(mark);
        for (i, id) in axos.iter().enumerate() {
            let trues: Vec<(u64, bool)> = bools(&ev, *id, AXO_IDX_PLAYING_DEAD)
                .into_iter()
                .filter(|(_, v)| *v)
                .collect();
            if !trues.is_empty() {
                return (i, trues[0].0);
            }
        }
    }
    panic!(
        "LATTICE BOUND BREACHED: no axolotl triggered play-dead in 13 rounds \
         (conditional P < 0.0005 for 65 eligible hits — Axolotl.hurtServer:429-437)"
    );
}

/// Count delivered player damage, not attacks sent. Wait for the sensor
/// before attempting a risky hit on a low-health target. The first heal
/// may lag the trigger (PlayDead.java:14-32 and HurtBySensor.java:19-39).
async fn phase2_punches(b: &Backend, c: &Client, mark: usize, x: i32) -> usize {
    let player = c.st().entity;
    let attack = damage_type_id(c, "minecraft:player_attack");
    let mut landed = 0;
    for _ in 0..5 {
        let latest = healths(&c.events_since(mark), x)
            .last()
            .expect("paired axolotl health")
            .1;
        if latest < 2.0 {
            if landed > 0 {
                break;
            }
            steps(b, PUNCH_INTERVAL).await;
            continue;
        }
        let start = c.mark();
        c.send_all(vec![out::attack(x), out::client_tick_end()]);
        b.quiet().await;
        steps(b, PUNCH_INTERVAL).await;
        let hits = damage_events_of(&c.events_since(start), x);
        let accepted = hits
            .iter()
            .filter(|(_, source, cause, direct)| {
                (*source, *cause, *direct) == (attack, player, player)
            })
            .count();
        assert!(
            accepted <= 1,
            "multiple player hits from one swing on #{x}: {hits:?}"
        );
        landed += accepted;
    }
    landed
}

/// VANILLA: the trigger (`Axolotl.hurtServer` :429-437) + the wire mirror
/// (`customServerAiStep` :397-412 → index 19) + the three OBSERVABLE
/// consequences of `PlayDead.start` (`PlayDead.java:26-32`):
/// 1. REGENERATION 200/amp 0 — mob effects are NOT sent to tracking
///    observers in 26.3 (`LivingEntity.onEffectAdded` → passengers only,
///    :1119-1138; `ServerEntity` has no effect path), so the effect is
///    pinned through its HEALING: `RegenerationMobEffect` heals 1.0 when
///    `duration % 50 == 0` (interval `50 >> amp` = 50; the first
///    tickServer runs no earlier than T+2. Actual onset depends on
///    HURT_BY_ENTITY being present when the behavior starts).
/// 2. Ambient suppression (`Axolotl.playAmbientSound` :159-163): while
///    playing dead NO idle sound. Attribution law: the four schedule
///    candidates carry `{Silent:1b}` at summon (`Entity.load` reads
///    "Silent" :2358 → `Entity.playSound` :1604-1609 emits nothing), so
///    X is the ONLY possible emitter in the pen → ZERO idle sounds inside
///    [T, T+198] is deterministic (no probability lattice). X is
///    un-silenced via `/data merge entity <uuid> {Silent:0b}` right after
///    the anchor (the brain survives the merge: `saveWithoutId` packs
///    TAG_BRAIN :776 and `load` restores it :849-850), and the POSITIVE
///    control is X's own POST-EPISODE RESUME: ≥1 `entity.axolotl.idle_water`
///    inside [T+200, T+510] — P(failure) ≤ Π_{v=1..185}(1−v/1000) ≈ 3e-8
///    (worst case: the counter sits at its −120 reset at T+200).
/// 3. NO damage immunity (the scout row's premise is REFUTED by source):
///    `super.hurtServer` runs unconditionally after the trigger block —
///    `phase2_punches` keeps punching ONLY X inside the episode and its
///    health must DROP at punch ticks.
/// PATH: walled 5×5 water pen; 5 SILENT punched axolotls; the shared
/// 13-round schedule (phase 1, anchored at the first TRUE); un-silence X
/// via the merge; `phase2_punches` (≥1 verified hit required —
/// helper doc); await the episode end; extend to ≈T+517; assert.
/// EXPECT: ≥1 TRUE (lattice, conditional miss bound <0.0005); X: the FIRST health increase
/// lands in [T+2, T+52] and EVERY in-episode increase is exactly +1.0 OR
/// capped (inc < 1.0 ONLY when the post-heal value is exactly max 14.0 —
/// the LivingEntity.setHealth clamp; attack-cooldown partial punch damage
/// leaves fractional health, so the first heal can legitimately cap); ≥1
/// health DECREASE in [T+1, T+198] (no immunity); ZERO
/// `entity.axolotl.idle_*` in [T, T+198] (deterministic suppression); ≥1
/// `idle_water` in [T+200, T+510] (resume); zero `dry_out` for all five.
/// WHY: every timestamp above is derived tick-by-tick in the support
/// module doc (play-dead contract); the Silent/merge attribution law and
/// the resume lattice bound are derived above.
/// DETECTS: a missing trigger mirror, a wrong heal cadence (or no
/// regeneration at all), ambient sound leaking while playing dead (the
/// resume positive rules out the "sound system dead" vacuous pass), an
/// accidental invulnerability implementation, dry-out leaking into water.
/// LIMITS: the trigger is probabilistic (conditional miss bound <0.0005); the resume
/// positive carries the disclosed ≈3e-8 bound; the merge-unsilence reload
/// can reset the effect phase, so the first-heal WINDOW is [T+2, T+52]
/// (source-backed, see the heal block below) and the later lattice ticks
/// are disclosed, not asserted; the move/look-control halt is
/// NOT wire-assertable without a swim-physics port (documented exclusion
/// in the area doc).
// U6 UNMASKED — genuine defect red (MISSING): the 5 axolotl summons
// succeed (Silent:1b is dropped by the SpawnMob field list
// handlers.rs:1514-1531 — a SECONDARY limit: were play-dead ever
// implemented, the un-silenced candidates would contaminate the
// suppression window; recorded, not asserted here). The punches execute,
// but NO play-dead concept exists (grep at `1f246bd`), so index 19 never
// appears and the schedule panics at its lattice bound. No assertion
// change.
async fn sc_axolotl_play_dead_trigger_heal_and_ambient_suppression(b: &Backend) {
    let c = rig(b, OP_DEAD, [6.5, 64.0, 6.5]).await;
    water_pen(b, &c, POOL_X0, POOL_Z0).await;
    let m = c.mark();
    let axos = summon_schedule_axolotls(b, &c).await;
    gamerule(b, &c, "spawn_mobs", "false").await;
    gamerule(b, &c, "spawn_monsters", "false").await;
    steps(b, 2).await;

    let (xi, t_true) = play_dead_schedule(b, &c, m, &axos).await;
    let x = axos[xi];
    // Un-silence X so the POST-EPISODE resume positive is observable (the
    // four candidates stay Silent for the whole scenario). The merge
    // reloads the live entity — the brain (PLAY_DEAD_TICKS) survives via
    // TAG_BRAIN (module doc), the episode continues.
    let x_uuid = uuid_of(&c.events_since(m), x);
    let x_uuid_str = uuid_str(x_uuid);
    cmd(
        b,
        &c,
        &format!("data merge entity {x_uuid_str} {{Silent:0b}}"),
        "commands.data.entity.modified",
    )
    .await;
    // Phase 2: keep punching X inside the episode (no-immunity evidence).
    // Count only confirmed hits.
    let p2 = phase2_punches(b, &c, m, x).await;
    assert!(
        p2 >= 1,
        "vanilla: phase 2 needs a player damage event for X #{x}"
    );
    // Extend the window past the episode end (T+199 FALSE) + margin.
    await_event(b, &c, m, 230, "the play-dead episode end", |ev| {
        bools(ev, x, AXO_IDX_PLAYING_DEAD).iter().any(|(_, v)| !*v)
    })
    .await;
    // The post-episode resume window: to ≥T+519 (the [T+200, T+510]
    // positive bound; worst-case resume lattice ≈3e-8 — docstring).
    steps(b, 320).await;
    b.quiet().await;
    let ev = c.events_since(m);

    // 1. The trigger happened for X (observed on the wire).
    let x_trues: Vec<u64> = bools(&ev, x, AXO_IDX_PLAYING_DEAD)
        .into_iter()
        .filter(|(_, v)| *v)
        .map(|(t, _)| t)
        .collect();
    assert!(
        x_trues.contains(&t_true),
        "vanilla: X #{x} must show PLAYING_DEAD true at the schedule anchor {t_true}: {x_trues:?}"
    );

    // 2. The regeneration heals — bounded lattice, r7 source-truth pins.
    //    `prev` is seeded from the LAST pre-episode update so the first
    //    heal (the first increase at/after t_true) is caught — with a
    //    None seed the first comparison would be skipped.
    //    THE EFFECT: PlayDead.start (PlayDead.java:26-32) adds
    //    REGENERATION 200/amp0 (:31). `MobEffectInstance.tickServer`
    //    (:203-220) passes the current DURATION as `tickCount` (:207);
    //    RegenerationMobEffect.shouldApplyEffectTickThisTick (:22-25)
    //    fires when `duration % (50 >> amp) == 0` (amp 0 → interval 50),
    //    and applyEffectTick (:13-19) heals 1.0 while health < max.
    //    → earliest lattice T+2/T+52/T+102/T+152 (duration 200→150→100→50;
    //    the T+2 lower bound: the activity activates with the wire tick,
    //    the behavior starts on a later brain tick, the first tickServer
    //    runs in the NEXT baseTick).
    //    THE PUNCH-DAMAGE LAW (r7 root cause of the round-3..7 reds):
    //    Player.attack (Player.java:919-928) scales the bare-hand
    //    baseDamage (ATTACK_DAMAGE 1.0, :210) by `baseDamageScaleFactor()`
    //    = 0.2 + getAttackStrengthScale(0.5F)² × 0.8 (:1168-1171), where
    //    the scale = clamp((attackStrengthTicker + 0.5) / delay, 0, 1)
    //    (:1801-1803) and delay = 20 / ATTACK_SPEED (:1790-1792) =
    //    20/4.0 = 5.0 (Attributes.java:16, ATTACK_SPEED base 4.0). The
    //    ticker increments per player tick (:267) and RESETS on every
    //    attack (:928 → :1815-1822). `play_dead_schedule` batches FIVE
    //    attack packets in ONE tick (:519): the first attack spends the
    //    accumulated ticker and resets it, so the remaining four attacks
    //    of the batch see ticker = 0 → scale = 0.5/5 = 0.1 → factor =
    //    0.2 + 0.01×0.8 = 0.208 → each lands 1.0 × 0.208 = 0.208. X is
    //    not the batch's first axolotl, so every schedule round deals
    //    −0.208 (observed 14 → 13.792 → 13.584, rounds 6-7; DamageEvent
    //    src 34 = the player attack, census {2..6} = clean fresh world).
    //    `phase2_punches` sends ONE attack after the 12-tick gap →
    //    ticker = 12 → scale = clamp(12.5/5) = 1.0 → full −1.0 (observed).
    //    THE CAP: the first heal at fractional health is a CAPPED heal —
    //    heal(1.0) (RegenerationMobEffect :15) → LivingEntity.heal
    //    (:1228-1235) → setHealth (:1241-1243) `Mth.clamp(h, 0, max)`:
    //    13.584 + 1.0 clamps to 14.0 (max, Axolotl.java:414-415) →
    //    observed increment +0.416. This is REAL vanilla — the clamp IS
    //    the contract, not slack.
    //    THIS ROW PINS: (a) the FIRST increase inside [T+2, T+52] —
    //    lower bound T+2 (prompt application, above); upper bound T+52 =
    //    the SECOND lattice opportunity, which covers the merge-
    //    unsilence phase-reset shift class (the `data merge` reload can
    //    reset the effect phase — observed first-heal T+14/T+19, rounds
    //    3/4; run 1: post-merge 50-cadence from a NEW phase) with
    //    source-backed headroom instead of the old arbitrary T+12;
    //    (b) EVERY in-episode increase is exactly +1.0 OR capped —
    //    `inc < 1.0` ONLY when the post-heal value is exactly max 14.0
    //    (the setHealth clamp; any other sub-1.0 increase is an
    //    anomaly); (c) ≥1 in-episode increase. The exact {T+52, T+102,
    //    T+152} cadence is NOT pinable through the merge — disclosed,
    //    not asserted.
    let hs = healths(&ev, x);
    // DIAGNOSTIC (rounds 3-6 fractional-health drain): X's DamageEvents
    // (tick, source_type, cause, direct) + the AddEntity id census (stray /
    // world-persistence check) make the drain's source conclusive on red.
    let xdmg = damage_events_of(&ev, x);
    let mut add_ids: std::collections::BTreeSet<i32> = std::collections::BTreeSet::new();
    for e in &ev {
        if let Cb::AddEntity { id, .. } = &e.pkt {
            add_ids.insert(*id);
        }
    }
    let mut prev: Option<(u64, f32)> = hs.iter().filter(|(t, _)| *t < t_true).next_back().copied();
    // (tick, increment, post-heal health) — the post-heal value keys the
    // capped-heal exception in the first-heal re-check below.
    let mut first_inc: Option<(u64, f32, f32)> = None;
    for h in hs
        .iter()
        .filter(|(t, _)| *t >= t_true && *t <= t_true + 198)
    {
        if let Some(p) = prev {
            if h.1 > p.1 {
                let inc = h.1 - p.1;
                if first_inc.is_none() {
                    first_inc = Some((h.0, inc, h.1));
                }
                // r7: `inc < 1.0` is permitted ONLY for a CAPPED heal —
                // post-heal exactly max 14.0 (Axolotl.java:414-415). The
                // cap lives in LivingEntity.setHealth (:1241-1243,
                // Mth.clamp(h, 0, max)) reached via heal (:1228-1235);
                // the effect itself always heals 1.0
                // (RegenerationMobEffect.java:13-19). Every other
                // increase stays exactly +1.0.
                assert!(
                    (inc - 1.0).abs() < 1e-6 || (h.1 == 14.0 && inc < 1.0),
                    "vanilla: every in-episode Regeneration increase is \
                     exactly +1.0 (amp 0: RegenerationMobEffect.java:13-19 \
                     heals 1.0 while health < max) OR capped — `inc < 1.0` \
                     is permitted ONLY when the post-heal value is exactly \
                     max 14.0 (Axolotl.java:414-415), because heal → \
                     LivingEntity.setHealth (:1241-1243) clamps with \
                     Mth.clamp(h, 0, max): a heal from fractional health \
                     (attack-cooldown partial damage, Player.java:1168-1171) \
                     lands < 1.0 BY THE CLAMP, not by the effect. Any other \
                     sub-1.0 increase is a health-stream anomaly.\ngot \
                     inc={inc} post-heal={:?}\nX health (tick,hp): {hs:?}\n\
                     X DamageEvents (tick,src,cause,direct): {xdmg:?}\n\
                     t_true={t_true}\nAddEntity ids (stray census): \
                     {add_ids:?}",
                    h
                );
            }
        }
        prev = Some(*h);
    }
    let (f_t, f_inc, f_post) = first_inc.unwrap_or_else(|| {
        panic!(
            "vanilla: X #{x} must show the FIRST heal inside the bounded \
             [T+2, T+52] window — the effect is added by PlayDead.start \
             (REGENERATION 200/0) and the first tickServer heals at \
             duration 200 (health was < 14 at the trigger punch, so the \
             heal is not a no-op):\n{}",
            fmt_events(&ev)
        )
    });
    // DIAGNOSTIC (round-3/4 reds carried no event dump): X's health stream
    // + PLAYING_DEAD bools around [T-2, T+60] make a window violation
    // self-explaining (pre-merge heal? late effect application? no-op at
    // max health?).
    let hs_win: Vec<&(u64, f32)> = hs
        .iter()
        .filter(|(t, _)| *t >= t_true.saturating_sub(2) && *t <= t_true + 60)
        .collect();
    let xb_win: Vec<(u64, bool)> = bools(&ev, x, AXO_IDX_PLAYING_DEAD)
        .into_iter()
        .filter(|(t, _)| *t >= t_true.saturating_sub(2) && *t <= t_true + 60)
        .collect();
    assert!(
        f_t >= t_true + 2 && f_t <= t_true + 52,
        "vanilla: the first heal lands inside the bounded [T+2, T+52] \
         window. Lower bound T+2: prompt application — PlayDead.start adds \
         REGENERATION 200/0 (PlayDead.java:26-32) and the first tickServer \
         heals at duration 200 (RegenerationMobEffect.java:22-25 interval \
         50>>0; MobEffectInstance.tickServer :203-220 passes duration as \
         tickCount). Upper bound T+52: the SECOND lattice opportunity \
         (T+2/T+52/T+102/T+152) — source-backed headroom covering the \
         merge-unsilence phase-reset shift class (observed T+14/T+19, \
         rounds 3/4) instead of arbitrary slack: {f_t} (T {t_true}):\n\
         X health [T-2,T+60]: {hs_win:?}\n\
         X PLAYING_DEAD [T-2,T+60]: {xb_win:?}"
    );
    assert!(
        (f_inc - 1.0).abs() < 1e-6 || (f_post == 14.0 && f_inc < 1.0),
        "vanilla: the first heal is +1.0 or capped at max 14.0 (the \
         setHealth clamp, LivingEntity.java:1241-1243 — got inc={f_inc} \
         post-heal={f_post})"
    );

    // 3. NO immunity: the phase-2 in-episode punches must still land.
    let mut post_drops = 0usize;
    for pair in hs.windows(2) {
        let (_t0, h0) = pair[0];
        let (t1, h1) = pair[1];
        if t1 > t_true && t1 <= t_true + 198 && h1 < h0 {
            post_drops += 1;
        }
    }
    assert!(
        post_drops >= 1,
        "vanilla: play-dead grants NO damage immunity — super.hurtServer \
         runs unconditionally (Axolotl.java:436); X #{x} must take ≥1 \
         phase-2 punch damage inside [T+1, T+198]:\n{}",
        fmt_events(&ev)
    );

    // 4. Ambient suppression — DETERMINISTIC: the four candidates are
    //    Silent for the whole scenario, so X is the only possible emitter
    //    in the pen; a playing-dead X must emit NOTHING idle inside the
    //    episode window.
    let episode_idle: Vec<(u64, Cb)> = sounds_named(&ev, "entity.axolotl.idle_water")
        .into_iter()
        .chain(sounds_named(&ev, "entity.axolotl.idle_air"))
        .filter(|(t, _)| *t >= t_true && *t <= t_true + 198)
        .collect();
    assert!(
        episode_idle.is_empty(),
        "vanilla: a playing-dead axolotl plays NO ambient (Axolotl.java:159-163) \
         — with the four candidates Silent, ANY idle sound in [T, T+198] \
         would be X's: {episode_idle:?}\n{}",
        fmt_events(&ev)
    );

    // 4b. The positive control: un-silenced X RESUMES ambients after the
    //     episode (P(failure) ≤ ~3e-8 — docstring lattice).
    let resume: Vec<(u64, Cb)> = sounds_named(&ev, "entity.axolotl.idle_water")
        .into_iter()
        .filter(|(t, _)| *t >= t_true + 200 && *t <= t_true + 510)
        .collect();
    assert!(
        !resume.is_empty(),
        "vanilla: after the episode ends, X must resume its water ambient \
         (the cadence roll keeps running — Mob.java:327; P(silent across \
         [T+200, T+510]) ≤ ~3e-8 worst case): {}\n{}",
        resume.len(),
        fmt_events(&ev)
    );

    // 5. No dry-out anywhere (all five in water).
    for id in axos.iter() {
        let dry = hit_ticks(&c, &ev, *id, "dry_out");
        assert!(dry.is_empty(), "vanilla: no dry-out in water: {dry:?}");
    }
    c.assert_healthy();
}

/// VANILLA: the play-dead DURATION contract. Hit sets `PLAY_DEAD_TICKS =
/// 200` (`Axolotl.hurtServer` :429-437); `ValidatePlayDead` is CORE
/// (`AxolotlAi.java:67`) → every brain tick `ticks > 0` → `set(ticks − 1)`,
/// `ticks <= 0` → erase + `useDefaultActivity` (`ValidatePlayDead.java:12-30`);
/// the mirror (`customServerAiStep` :407-409) reads `present && > 0` into
/// the BOOLEAN index 19. Anchored at the first TRUE wire tick T: tick T
/// stores 199 (TRUE); tick T+j stores 200−(j+1) → the mirror is TRUE for
/// j = 0..198 and FALSE at j = 199 (the decrement stored 0) → the FALSE
/// update lands EXACTLY at T+199. The re-trigger gate (`!isPlayingDead()`,
/// the last hurtServer conjunct) is exercised by `phase2_punches`: ≥1
/// in-episode punch lands (verified via a player damage event). A broken gate
/// could reset 200 on a qualifying roll and delay FALSE beyond T+199.
/// PATH: the same 5-axolotl SILENT water-pen schedule; phase-2 punches on
/// the triggered X only; window to T+230 from the phase-2 end.
/// EXPECT: X's index-19 shows exactly ONE true (at T) and exactly ONE false
/// (at T+199); ≥1 phase-2 punch landed; zero `dry_out`.
/// WHY: the 199-tick wire duration is the integer trace above (the memory
/// value 200 counts brain ticks; the mirror reads the post-decrement value).
/// DETECTS: an episode twice as long (a re-trigger or a wrong decrement),
/// a 200-vs-199 off-by-one, a mirror that reads the memory before the
/// decrement, early erasure.
/// LIMITS: the trigger is probabilistic (disclosed lattice); the FALSE
/// packet is observed via a bounded await (T+230 worst case).
// U6 UNMASKED — genuine defect red (MISSING): same surface as the A4 row
// (summons succeed; Silent:1b dropped — secondary limit). NO play-dead
// concept exists (grep at `1f246bd`), so index 19 never appears and the
// schedule panics at its lattice bound before the duration assertions.
// No assertion change.
async fn sc_axolotl_play_dead_duration_exactly_199_ticks(b: &Backend) {
    let c = rig(b, OP_DUR, [6.5, 64.0, 6.5]).await;
    water_pen(b, &c, POOL_X0, POOL_Z0).await;
    let m = c.mark();
    let axos = summon_schedule_axolotls(b, &c).await;
    gamerule(b, &c, "spawn_mobs", "false").await;
    gamerule(b, &c, "spawn_monsters", "false").await;
    steps(b, 2).await;

    let (xi, t_true) = play_dead_schedule(b, &c, m, &axos).await;
    let x = axos[xi];
    // The re-trigger gate exercise: ≥1 in-episode punch on X (a broken
    // `!isPlayingDead()` gate would re-set 200 and push FALSE past T+199).
    let p2 = phase2_punches(b, &c, m, x).await;
    assert!(
        p2 >= 1,
        "vanilla: the gate test needs ≥1 landed in-episode punch on X #{x} \
         (no qualifying damage packet)"
    );
    await_event(b, &c, m, 230, "the play-dead FALSE at T+199", |ev| {
        bools(ev, x, AXO_IDX_PLAYING_DEAD)
            .iter()
            .any(|(t, v)| !*v && *t >= t_true + PLAY_DEAD_WIRE_TRUE_TICKS)
    })
    .await;
    steps(b, 6).await;
    b.quiet().await;
    let ev = c.events_since(m);

    let updates = bools(&ev, x, AXO_IDX_PLAYING_DEAD);
    let trues: Vec<u64> = updates
        .iter()
        .filter(|(_, v)| *v)
        .map(|(t, _)| *t)
        .collect();
    let falses: Vec<u64> = updates
        .iter()
        .filter(|(_, v)| !*v)
        .map(|(t, _)| *t)
        .collect();
    assert_eq!(
        trues,
        vec![t_true],
        "vanilla: X #{x} shows exactly ONE playing-dead true (at the anchor): {trues:?}"
    );
    assert_eq!(
        falses,
        vec![t_true + PLAY_DEAD_WIRE_TRUE_TICKS],
        "vanilla: the FALSE lands exactly at T+{PLAY_DEAD_WIRE_TRUE_TICKS} \
         (the 200-tick memory counted by the CORE ValidatePlayDead; a \
         re-trigger would push it later): {falses:?}\n{}",
        fmt_events(&ev)
    );
    for id in axos.iter() {
        let dry = hit_ticks(&c, &ev, *id, "dry_out");
        assert!(dry.is_empty(), "vanilla: no dry-out in water: {dry:?}");
    }
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// A6 — bucket capture + release round trip
// ---------------------------------------------------------------------------

/// VANILLA: capture — `Axolotl.mobInteract` (:450-452) →
/// `Bucketable.bucketMobPickup` (:93-127): held `WATER_BUCKET` →
/// `item.bucket.fill_axolotl` at 1.0/1.0 NEUTRAL (Entity.playSound
/// :1604-1609), `saveToBucketTag` (:455-468: default data + the
/// AXOLOTL_VARIANT item COMPONENT + Age/AgeLocked/HuntingCooldown),
/// `createFilledResult` → `axolotl_bucket` in hand, **`discard()`** →
/// RemoveEntities. Release — `BucketItem.use` (:47-83) with
/// `MobBucketItem.getFluidContext` NONE (:69-71): the server raycasts from
/// the player's look, hits the pen grass, `emptyContents` PLACES WATER at
/// the clicked-relative pos and `checkExtraContent` → `MobBucketItem.spawn`
/// (:52-66): create with the stack config (components applied —
/// `EntityType.appendComponentsConfig` :125-129 → the GOLD variant comes
/// back through `applyImplicitComponents` :319-332), `loadFromBucketTag`
/// (Age −24000 → the AgeableMob boundary crosses → BABY index 16 true),
/// **`setFromBucket(true)`** → index 20 true, AddEntity,
/// `item.bucket.empty_axolotl` (NEUTRAL 1.0/1.0 — `Items.java:1481-1483` +
/// `MobBucketItem.playEmptySound` :44-47), item → empty bucket.
/// PATH: op player + pen2; baby GOLD axolotl `{Variant:2,Age:-24000,
/// PersistenceRequired:1b}` adjacent; water bucket in hand; poke (capture);
/// then look down-east at pitch +60 (steep: the ray hits the pen grass
/// BEFORE the pen wall at x=10) and `use_item` (release — water placed at
/// the relative pos inside the pen, axolotl spawned in it).
/// EXPECT: capture: RemoveEntities + the fill sound (1.0/1.0, source 6) +
/// hotbar slot 36 → `axolotl_bucket` ×1; release: AddEntity(axolotl) with
/// pairing index 16 = true (BABY), 18 = 2 (GOLD via the component), 20 =
/// true (FROM_BUCKET), 9 = 14.0; the empty_axolotl sound; slot 36 →
/// `bucket` ×1.
/// WHY: the round trip preserves variant + baby age through the ITEM
/// COMPONENT and the BUCKET_ENTITY_DATA tag; `setFromBucket(true)` is the
/// only FROM_BUCKET wire setter on the axolotl path.
/// DETECTS: capture without discard, a missing fill/empty sound, a variant
/// lost in the round trip (component path broken), a baby released as an
/// adult, FROM_BUCKET never set, the item not transformed.
/// LIMITS: the release raycast depends on the exact look vector (pitch +60
/// → the water lands ~0.9 blocks out, inside the pen, clear of the wall);
/// the released axolotl's pairing is asserted at spawn (its later swimming
/// is irrelevant); the FILLED_BUCKET advancement toast is noise-filtered
/// by the harness.
// U6 UNMASKED — stays red as a genuine defect (MISSING): every summon
// succeeds at the 39-kind roster, the pen/inventory fixtures run, and the
// capture poke executes — but production has NO Bucketable/mob-capture
// concept (grep at `1f246bd`: only cow-milk buckets, mobs/husbandry.rs:
// 185+), so the capture discard never arrives and the row fails at its
// first asserted phase. Downstream (secondary) limits: `Variant:2` and
// `Age:-24000` are ALSO dropped by the SpawnMob field list
// (handlers.rs:1514-1531), so even with Bucketable the variant/baby
// assertions would need the NBT leg first. No assertion change.
async fn sc_axolotl_bucket_round_trip_preserves_variant_and_baby(b: &Backend) {
    let c = rig(b, OP_BUCKET, [8.5, 64.0, 8.5]).await;
    pen2(b, 8, 8).await;
    inventory(b, &c, OP_BUCKET, &[(0, "water_bucket", 1)]).await;
    let (t0, axo, _, _) = summon_wait_trim(
        b,
        &c,
        "axolotl",
        [9.5, 64.0, 9.5],
        "{Variant:2,Age:-24000,PersistenceRequired:1b}",
    )
    .await;
    steps(b, 2).await;

    // --- capture ---
    let cm = c.mark();
    poke(b, &c, axo).await;
    let cap = await_event(b, &c, cm, 10, "the capture discard", |ev| {
        removed_at(ev, axo).is_some()
    })
    .await;
    let cap_tick = removed_at(&cap, axo).expect("the predicate just saw it");
    let fill = sounds_named(&cap, "item.bucket.fill_axolotl");
    assert_eq!(
        fill.len(),
        1,
        "vanilla: exactly one fill_axolotl on capture (Bucketable.java:100):\n{}",
        fmt_events(&cap)
    );
    if let Cb::Sound {
        volume,
        pitch,
        source,
        ..
    } = &fill[0].1
    {
        assert!(
            (*volume - 1.0).abs() < 1e-6 && (*pitch - 1.0).abs() < 1e-6 && *source == 6,
            "vanilla: the pickup sound is 1.0/1.0 NEUTRAL(6): v{volume} p{pitch} s{source}"
        );
    }
    assert!(
        cap_tick >= t0,
        "the capture must not precede the summon: {cap_tick} < {t0}"
    );
    b.refresh_inventory(&c).await;
    assert_eq!(
        (slot(&c, 36).item, slot(&c, 36).count),
        (vanilla::item_id("axolotl_bucket"), 1),
        "vanilla: the hand holds axolotl_bucket ×1 after capture: {:?}",
        slot(&c, 36)
    );

    // --- release ---
    let rm = c.mark();
    c.send(out::use_item(0, 2, -90.0, 60.0));
    let rel = await_event(b, &c, rm, 10, "the released axolotl AddEntity", |ev| {
        !added(ev, vanilla::entity_type("axolotl")).is_empty()
    })
    .await;
    let (rel_tick, axo2, _rpos, _) = added(&rel, vanilla::entity_type("axolotl"))
        .into_iter()
        .next()
        .expect("the predicate just saw it");
    assert!(
        rel_tick > cap_tick,
        "the release must follow the capture: {rel_tick} <= {cap_tick}"
    );
    let pairing = rel
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == axo2 => Some(values.clone()),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: no pairing for the released axolotl:\n{}",
                fmt_events(&rel)
            )
        });
    let idx = |k: u8| {
        pairing
            .iter()
            .find(|(i, _)| *i == k)
            .map(|(_, v)| v.clone())
    };
    assert_eq!(
        idx(AGEABLE_IDX_BABY),
        Some(MetaValue::Bool(true)),
        "vanilla: Age −24000 crosses the AgeableMob boundary on load \
         (AgeableMob.java:145-154) → BABY index 16 true: {pairing:?}"
    );
    assert_eq!(
        idx(AXO_IDX_VARIANT),
        Some(MetaValue::Int(2)),
        "vanilla: the GOLD variant survives via the AXOLOTL_VARIANT item \
         component (Axolotl.java:319-332 + EntityType.java:125-129): {pairing:?}"
    );
    assert_eq!(
        idx(AXO_IDX_FROM_BUCKET),
        Some(MetaValue::Bool(true)),
        "vanilla: MobBucketItem.spawn sets setFromBucket(true) \
         (MobBucketItem.java:57) → index 20 true: {pairing:?}"
    );
    assert_eq!(
        idx(IDX_HEALTH),
        Some(MetaValue::Float(14.0)),
        "vanilla: the released axolotl is at full health: {pairing:?}"
    );
    let empty = sounds_named(&rel, "item.bucket.empty_axolotl");
    assert!(
        empty.is_empty(),
        "vanilla: the empty_axolotl sound is NEVER addressed to the actor -- \
         `MobBucketItem.playEmptySound` (MobBucketItem.java:46-48) calls \
         `level.playSound(user, ...)` (Level.java:364-366 -> \
         ServerLevel.playSeededSound :1117-1127), which extracts `user` as \
         the `except` Player; `PlayerList.broadcast` then excludes them -- \
         the identical actor-exclusion the integrated milking witness pins \
         for COW_MILK (edge_breed_interact.rs:359 `is_empty`). The release \
         is proven by the AddEntity + metadata above. empty_axolotl leaked \
         to the actor: {}:\n{}",
        empty.len(),
        fmt_events(&rel)
    );
    b.refresh_inventory(&c).await;
    assert_eq!(
        (slot(&c, 36).item, slot(&c, 36).count),
        (vanilla::item_id("bucket"), 1),
        "vanilla: the hand holds the empty bucket after release: {:?}",
        slot(&c, 36)
    );
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// A7 — FromBucket NBT blocks the instant despawn
// ---------------------------------------------------------------------------

/// VANILLA: `Axolotl.readAdditionalSaveData` (:152-156) reads
/// `FromBucket` → `setFromBucket` (index 20, non-default → paired). The
/// instant-despawn check `Mob.checkDespawn` (:754-780) runs EVERY tick for
/// ALL entities (`ServerLevel.java:412-417` — NoAI is irrelevant) and
/// discards when `!isPersistent && distSqr > despawnDistance² &&
/// removeWhenFarAway(distSqr)`, where `isPersistent =
/// isPersistenceRequired() || requiresCustomPersistence()`. BOTH FromBucket
/// gates close for the NBT row: `requiresCustomPersistence` (:531-533) =
/// `super || fromBucket()` → TRUE (the `!isPersistent` leg fails first),
/// and `removeWhenFarAway` (:588-590) = `!fromBucket() && !hasCustomName()`
/// → false as well. The instant-despawn geometry (summon just beyond 128
/// blocks → removed at +1 for the open gates) is the `edge_spawn_despawn`
/// contract (CITED: `instant_despawn_by_category`).
/// PATH: op player at (0.5, 64, 0.5); two NoAI axolotls at y 192 (squared
/// distance 2²+128² / 4²+128² > 128²): FB `{FromBucket:1b}` at x 2.5, CTRL
/// at x 4.5; watch 38 ticks.
/// EXPECT: CTRL removed within the observation window. FB stays. FB pairing index
/// 20 = true; CTRL pairing has NO index 20.
/// WHY: the despawn check consults `removeWhenFarAway`, whose axolotl
/// override closes permanently under FromBucket.
/// DETECTS: FromBucket NBT ignored, the despawn gate ignoring fromBucket,
/// the flag pairing as false.
/// LIMITS: the 38-tick window is the `edge_spawn_despawn` instant-despawn
/// cadence (CITED); random despawn (Mob.checkDespawn) is out of scope here.
// U6 RE-MASK — setup-blocked (U2 ruling; do NOT ship as a defect red):
// this row's subject state requires `FromBucket:1b` at summon, and the
// SpawnMob field list (handlers.rs:1514-1531 at `1f246bd`) has NO
// from_bucket field (the parser keys are explicit — Air :1529 /
// Moistness :1530 are the only extra int keys), so the NBT is silently
// dropped: the FB subject can never pair index 20 = true and the row's
// first assertion fails on the SETUP premise, not on production
// behaviour. The axolotl summon itself succeeds (roster miss refusal
// handlers.rs:1506 does NOT fire here). Re-masked per U2; family mask
// text in the support module carries the mechanism. No assertion change.
async fn sc_axolotl_from_bucket_nbt_blocks_instant_despawn(b: &Backend) {
    let c = rig(b, OP_DESPAWN, [0.5, 64.0, 0.5]).await;
    let m = c.mark();
    let (_tf, fb, _, _) = summon_wait_trim(
        b,
        &c,
        "axolotl",
        [2.5, 192.0, 0.5],
        "{NoAI:1b,FromBucket:1b}",
    )
    .await;
    let (_tc, ctrl, _, _) =
        summon_wait_trim(b, &c, "axolotl", [4.5, 192.0, 0.5], "{NoAI:1b}").await;

    // FB pairing: index 20 = true.
    let ev0 = c.events_since(m);
    let fb_flag = ev0.iter().find_map(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == fb => values
            .iter()
            .find(|(k, _)| *k == AXO_IDX_FROM_BUCKET)
            .map(|(_, v)| v.clone()),
        _ => None,
    });
    assert_eq!(
        fb_flag,
        Some(MetaValue::Bool(true)),
        "vanilla: {{FromBucket:1b}} pairs at index 20 (Axolotl.java:155,362-364): {fb_flag:?}"
    );
    let ctrl_flag = ev0.iter().find_map(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == ctrl => values
            .iter()
            .find(|(k, _)| *k == AXO_IDX_FROM_BUCKET)
            .map(|(_, v)| v.clone()),
        _ => None,
    });
    assert_eq!(
        ctrl_flag, None,
        "vanilla: the control axolotl pairs NO from-bucket flag (default false omitted)"
    );

    steps(b, 38).await;
    b.quiet().await;
    let ev = c.events_since(m);
    assert!(
        removed_at(&ev, ctrl).is_some(),
        "vanilla: the control axolotl beyond 128 blocks instant-despawns \
         (edge_spawn_despawn geometry; Axolotl.removeWhenFarAway :588-590):\n{}",
        fmt_events(&ev)
    );
    assert!(
        removed_at(&ev, fb).is_none(),
        "vanilla: the FromBucket axolotl must STAY (removeWhenFarAway false):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// A8 — ambient variants: water vs air, gaps, and the tadpole null-ambient
// ---------------------------------------------------------------------------

/// VANILLA: `Axolotl.getAmbientSound` (:546-548): `isInWater()` ?
/// `entity.axolotl.idle_water` : `entity.axolotl.idle_air` — a state-
/// dependent variant selection NO existing slice covers (`edge_sounds`
/// covers the six summonable kinds only — grep-verified). Cadence:
/// `Mob.baseTick` (:322-333): `random.nextInt(1000) < ambientSoundTime++`
/// → play + reset to −120 (`Animal.getAmbientSoundInterval` :127-129) →
/// consecutive ambients ≥ 122 ticks apart. `Tadpole.getAmbientSound` =
/// **null** (`Tadpole.java:142-144`) → `makeSound(null)` is a no-op
/// (`LivingEntity.java:1561-1565`) → the tadpole emits NOTHING, ever.
/// PATH: op player beside a walled 5×5 water pen (water axolotl W +
/// tadpole T inside) and a SEALED 1×1 dry cell at (11, 4) (axolotl D —
/// the walls pin its land state); `weather clear` + spawn gamerules off;
/// 400 stepped ticks.
/// EXPECT: W: ≥1 sound, ALL `entity.axolotl.idle_water`; D: ≥1
/// `entity.axolotl.idle_air`; every ambient: volume 1.0, source 6
/// (NEUTRAL), pitch ∈ (0.8, 1.2) (adult `getVoicePitch`
/// `LivingEntity.java:2457-2459`); consecutive gaps ≥ 122 per id; T: ZERO
/// sounds whose registry id starts with `entity.tadpole` in the whole
/// window (positive evidence: W/D fired — the sound pipeline is alive —
/// and both axolotls + the tadpole paired).
/// WHY: the water/air split is the exact state predicate; the 121-gap is
/// the −120 reset climb; the tadpole silence is the null ambient.
/// DETECTS: a single ambient id for both states, the gap reset missing
/// (back-to-back ambients), a tadpole ambient leaking, a wrong volume.
/// LIMITS: the ambient rolls are per-entity random — the ≥1-existence
/// claims ride the cadence lattice (P(silent in 400 ticks) ≈ e^−80 from
/// counter 0; a mid-episode phase only helps); D's dry state is pinned by
/// the sealed cell (no water anywhere near it) + weather clear (no rain
/// leg); W/T are NoAI inside the pen (an AI-on W would HUNT T — the
/// axolotl_hunt_targets tag contains tadpole; positions not asserted); the per-id gap
/// check mixes the two subjects only if a build crossed the ids (the
/// global per-id count assertions catch that).
// U6 RE-MASK — setup-blocked (do NOT ship as a defect red): the scene's
// third summon is `minecraft:tadpole`, ABSENT from the 39-kind roster
// (`from_name` mobs.rs:175-219 — no Tadpole arm at `1f246bd`; Ruling C
// stands), so `summon_wait_trim`'s `cmd(..., "commands.summon.success")`
// panics at `commands.summon.failed` (handlers.rs:1506) — the row never
// executes. The axolotl W/D legs are unmasked, but the tadpole
// null-ambient negative is part of THIS row's contract, so the row stays
// masked as a unit (Ruling C). A future split row (axolotl-only
// ambients) would be unmaskable — recorded, not shipped. No assertion
// change.
async fn sc_axolotl_ambient_variants_water_air_and_tadpole_null(b: &Backend) {
    let c = rig(b, OP_SND, [2.5, 64.0, 2.5]).await;
    water_pen(b, &c, POOL_X0, POOL_Z0).await;
    sealed_cell(b, &c, 11, 4).await;
    let m = c.mark();
    // The subject ids are NOT asserted per-entity (sound packets carry no
    // entity id — the per-id streams + the sealed-cell/walled-pen geometry
    // are the attribution cross-checks), so the bindings stay unnamed.
    // W and T carry NoAI: an AI-on water axolotl HUNTS tadpoles —
    // `AxolotlAttackablesSensor` (8-block detection, `mob.isInWater()`,
    // hunt targets = `EntityTypeTags.AXOLOTL_HUNT_TARGETS` which CONTAINS
    // `minecraft:tadpole` — data/minecraft/tags/entity_type/
    // axolotl_hunt_targets.json) → FIGHT → the run-1 red proved it (W
    // attacked T three times; `entity.tadpole.hurt`/`death` packets
    // contaminated the null-ambient check). NoAI pins the brain off
    // (no FIGHT); the AMBIENT cadence is baseTick-gated (Mob.java:327),
    // NOT AI-gated, so the sound contract is unaffected.
    let (_, _w, _, _) = summon_wait_trim(
        b,
        &c,
        "axolotl",
        [6.5, 63.5, 6.5],
        "{PersistenceRequired:1b,NoAI:1b}",
    )
    .await;
    let (_, _d, _, _) = summon_wait_trim(
        b,
        &c,
        "axolotl",
        [11.5, 64.5, 4.5],
        "{PersistenceRequired:1b}",
    )
    .await;
    let (_, _tad, _, _) = summon_wait_trim(
        b,
        &c,
        "tadpole",
        [5.5, 63.5, 5.5],
        "{PersistenceRequired:1b,NoAI:1b}",
    )
    .await;
    weather_clear(b, &c).await;
    gamerule(b, &c, "spawn_mobs", "false").await;
    gamerule(b, &c, "spawn_monsters", "false").await;

    steps(b, 400).await;
    b.quiet().await;
    let ev = c.events_since(m);

    // Every sound packet in the window, resolved to its registry name.
    let all_sounds: Vec<(u64, String, Cb)> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::Sound { sound, inline, .. } | Cb::SoundEntity { sound, inline, .. } => {
                let name = inline
                    .clone()
                    .unwrap_or_else(|| vanilla::sound_name(*sound).to_owned());
                Some((e.tick, name, e.pkt.clone()))
            }
            _ => None,
        })
        .collect();

    // Per-state existence + wire shape. With one subject per state and the
    // ids asserted per stream, a crossed build (both ids from both subjects)
    // would still satisfy existence — the gap check below and the sealed
    // cell geometry are the cross-checks (D cannot reach water, W cannot
    // reach dry ground inside the walled pen).
    for (want, label) in [
        ("entity.axolotl.idle_water", "water"),
        ("entity.axolotl.idle_air", "air"),
    ] {
        let stream: Vec<(u64, Cb)> = all_sounds
            .iter()
            .filter(|(_, n, _)| n == want)
            .map(|(t, _, pkt)| (*t, pkt.clone()))
            .collect();
        assert!(
            !stream.is_empty(),
            "vanilla: the {label} axolotl must emit ≥1 `{want}` in 400 ticks \
             (cadence lattice: P(silent) ≈ e^−80):\n{}",
            fmt_events(&ev)
        );
        for (t, pkt) in &stream {
            if let Cb::Sound {
                volume,
                pitch,
                source,
                ..
            } = pkt
            {
                assert!(
                    (*volume - 1.0).abs() < 1e-6 && *source == 6,
                    "vanilla: ambient volume 1.0 source NEUTRAL(6): v{volume} s{source}"
                );
                assert!(
                    *pitch > 0.8 && *pitch < 1.2,
                    "vanilla: adult voice pitch ∈ (0.8, 1.2) (LivingEntity.java:2457-2459): p{pitch} at tick {t}"
                );
            }
        }
        // The −120 reset climb: consecutive ambients of one id ≥ 122 apart.
        let ticks: Vec<u64> = stream.iter().map(|(t, _)| *t).collect();
        for w in ticks.windows(2) {
            assert!(
                w[1] - w[0] >= AMBIENT_MIN_GAP,
                "vanilla: consecutive `{want}` ambients are ≥ 122 ticks \
                 apart (the −120 reset climb, Mob.java:322-333 + \
                 Animal.java:127-129): gap {} ({w:?})",
                w[1] - w[0]
            );
        }
    }

    // The tadpole null ambient: zero `entity.tadpole.*` sounds at all.
    let tadpole_sounds: Vec<&(u64, String, Cb)> = all_sounds
        .iter()
        .filter(|(_, n, _)| n.starts_with("entity.tadpole"))
        .collect();
    assert!(
        tadpole_sounds.is_empty(),
        "vanilla: Tadpole.getAmbientSound is NULL (Tadpole.java:142-144) → \
         makeSound(null) is a no-op — no tadpole sound in 400 ticks \
         (positive evidence: both axolotl streams fired above):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

dual! {
    axolotl_air_supply_wire_decrements_on_dry_land / stock_axolotl_air_supply_wire_decrements_on_dry_land => sc_axolotl_air_supply_wire_decrements_on_dry_land();
    axolotl_air_resets_to_max_in_water_once / stock_axolotl_air_resets_to_max_in_water_once => sc_axolotl_air_resets_to_max_in_water_once();
    axolotl_rehydrate_splash_water_clamped_at_max / stock_axolotl_rehydrate_splash_water_clamped_at_max => sc_axolotl_rehydrate_splash_water_clamped_at_max();
    axolotl_play_dead_trigger_heal_and_ambient_suppression / stock_axolotl_play_dead_trigger_heal_and_ambient_suppression => sc_axolotl_play_dead_trigger_heal_and_ambient_suppression();
    axolotl_play_dead_duration_exactly_199_ticks / stock_axolotl_play_dead_duration_exactly_199_ticks => sc_axolotl_play_dead_duration_exactly_199_ticks();
    axolotl_bucket_round_trip_preserves_variant_and_baby / stock_axolotl_bucket_round_trip_preserves_variant_and_baby => sc_axolotl_bucket_round_trip_preserves_variant_and_baby();
    axolotl_from_bucket_nbt_blocks_instant_despawn / stock_axolotl_from_bucket_nbt_blocks_instant_despawn => sc_axolotl_from_bucket_nbt_blocks_instant_despawn();
    axolotl_ambient_variants_water_air_and_tadpole_null / stock_axolotl_ambient_variants_water_air_and_tadpole_null => sc_axolotl_ambient_variants_water_air_and_tadpole_null();
}
