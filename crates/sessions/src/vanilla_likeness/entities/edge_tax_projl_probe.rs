//! `edge_tax_projl` PROBE — the Q1 index-chain probe-gating witnesses for
//! the projectile + AreaEffectCloud slice, plus the Q2 `potion_contents`
//! syntax unlock. ALL probes are STOCK-ONLY `#[ignore]` witnesses: none of
//! the four entities is SmolMC-summonable (support module doc — reachability
//! re-verified at `725da6f`), so a SmolMC counterpart does not exist.
//!
//! Index chain derived from the `SynchedEntityData.defineId` declaration
//! order (support module doc, full citation list): arrow 8/9/10 (FLAGS/
//! PIERCE_LEVEL/IN_GROUND — `AbstractArrow.java:67-69`), trident additions
//! 11/12 (ID_LOYALTY BYTE / ID_FOIL BOOLEAN — `ThrownTrident.java:34-35`),
//! AEC 8/9/10 (RADIUS FLOAT / WAITING BOOLEAN / PARTICLE —
//! `AreaEffectCloud.java:36-38`), bottle item stack 8
//! (`ThrowableItemProjectile.java:19`), orb value 8
//! (`ExperienceOrb.java:33` — execution-proven by the zombie-split row in
//! `entities/loot_xp_matrix.rs`, whose idx-8 Int decode the X1 law row
//! re-proves on stock).
//!
//! Probe-red rule (carried Q1 ruling): a probe-red means the memo/derived
//! index is WRONG — re-derive + D-ledger, never ship unprobed.
//! Status: AWAITING VALIDATION.

use super::edge_breed_support::await_event;
use super::edge_phys_support::GROUND;
use super::edge_tax_equine_support::*;
use super::edge_tax_projl_support::{
    AEC_PARTICLE, AEC_RADIUS, AEC_WAITING, ARROW_IN_GROUND, BOTTLE_ITEM, TRIDENT_FOIL,
    TRIDENT_LOYALTY, added_of_kind, meta_rows, stock_witness,
};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::vanilla;

/// P1 — the arrow ground chain: a summoned trident that lodges in a wall
/// pairs IN_GROUND as `MetaValue::Bool` at index 10 (BOOLEAN accessor law,
/// trio D7), with indices 8/9 (FLAGS/PIERCE_LEVEL defaults) absent.
///
/// VANILLA: `AbstractArrow.onHitBlock` (`AbstractArrow.java:591-616`) sets
///   `setInGround(true)` (:610) on the block hit; IN_GROUND is index 10
///   (`:69/:146`, BOOLEAN). The summoned ctor keeps FLAGS/PIERCE_LEVEL at
///   their defined defaults (`:144-145`), and pairing carries NON-DEFAULTS
///   only (`ServerEntity.java:97`), so 8/9 emit no rows.
/// EXPECT: exactly one idx-10 row, `Bool(true)`; zero idx-8/idx-9 rows;
///   the AddEntity of the trident is the positive trigger.
/// DETECTS: an off-by-one ground-index chain, a Byte pairing for a BOOLEAN
///   accessor, or a never-grounding trident (motion/geometry wrong).
/// LIMITS: flat ground, stone wall face at x=12, player 10 blocks away
///   (never touches the trident).
async fn sc_probe_trident_ground_chain(b: &Backend) {
    let c = rig(b, "ProjlProbe1", [20.5, GROUND, 20.5]).await;
    b.set_block([12, 64, 10], "stone", &[]).await;
    b.set_block([12, 65, 10], "stone", &[]).await;
    steps(b, 2).await; // the set_block admin replies must not race (D-law)
    let m = c.mark();
    let (_, id, _, _) = summon_wait_trim(
        b,
        &c,
        "trident",
        [9.5, GROUND + 0.8, 10.5],
        "{Motion:[1.0d,0.0d,0.0d]}",
    )
    .await;
    let ev = await_event(
        b,
        &c,
        m,
        10,
        "the summoned trident grounds in the wall",
        |ev| {
            meta_rows(ev, id, ARROW_IN_GROUND)
                .iter()
                .any(|(_, v)| matches!(v, MetaValue::Bool(true)))
        },
    )
    .await;
    let r10 = meta_rows(&ev, id, ARROW_IN_GROUND);
    assert_eq!(
        r10.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(),
        vec![MetaValue::Bool(true)],
        "PROBE P1: the grounding must pair IN_GROUND as Bool(true) at \
         index 10 (AbstractArrow.java:69/:610, BOOLEAN — never Byte), got \
         {r10:?}:\n{}",
        fmt_events(&ev)
    );
    let r8 = meta_rows(&ev, id, 8);
    let r9 = meta_rows(&ev, id, 9);
    assert!(
        r8.is_empty() && r9.is_empty(),
        "PROBE P1: the summoned trident keeps FLAGS/PIERCE_LEVEL at their \
         defaults — pairing omits them (ServerEntity.java:97), got 8={r8:?} \
         9={r9:?}:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// P2 — the trident additions: a `/summon` with a loyalty-III item stack
/// pairs ID_LOYALTY as `Byte(3)` at index 11 (BYTE accessor) twice (pairing
/// + dirty resend — B-D2), while ID_FOIL stays at its default (no rows):
/// `readAdditionalSaveData` recomputes loyalty from the item origin
/// (`ThrownTrident.java:222`) but NEVER reloads the foil (memo T-L8 — the
/// item ctors `:48/:54` are the only foil setters).
///
/// VANILLA: `ThrownTrident.java:34` ID_LOYALTY BYTE (index 11 after the
///   arrow trio), `:35` ID_FOIL BOOLEAN (index 12);
///   `getLoyaltyFromItem` (:231-239) clamps
///   `EnchantmentHelper.getTridentReturnToOwnerAcceleration` (which sums the
///   item's Loyalty levels, `EnchantmentHelper.java:471-478`) to [0,127].
///   The `minecraft:enchantments` component codec is a PLAIN map —
///   `ItemEnchantments.CODEC` = `unboundedMap(Enchantment.CODEC, intRange)`
///   (`ItemEnchantments.java:33-34`), NOT a `{levels:{...}}` wrapper; the
///   loyalty effect itself is the data-driven `trident_return_acceleration`
///   linear base 1 + 1/level (`data/minecraft/enchantment/loyalty.json`).
/// EXPECT: idx-11 == [(T, Byte(3)), (T, Byte(3))]; zero idx-12 rows.
/// DETECTS: an off-by-one trident index chain, a Bool pairing for the BYTE
///   loyalty accessor, a foil row on a plain summon.
/// LIMITS: the enchantment component syntax must parse (a parse failure
///   fails the summon-feedback precondition first).
async fn sc_probe_trident_loyalty_foil(b: &Backend) {
    let c = rig(b, "ProjlProbe2", [20.5, GROUND, 20.5]).await;
    let m = c.mark();
    let (_, id, _, _) = summon_wait_trim(
        b,
        &c,
        "trident",
        [10.5, GROUND + 0.5, 10.5],
        "{item:{id:\"minecraft:trident\",count:1,components:{\"minecraft:enchantments\":{\"minecraft:loyalty\":3}}}}",
    )
    .await;
    steps(b, 2).await;
    let ev = c.events_since(m);
    let r11 = meta_rows(&ev, id, TRIDENT_LOYALTY);
    assert_eq!(
        r11.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(),
        vec![MetaValue::Byte(3), MetaValue::Byte(3)],
        "PROBE P2: the loyalty-III item origin must pair ID_LOYALTY as \
         Byte(3) twice (pairing + dirty resend — B-D2; \
         ThrownTrident.java:222/:231-239), got {r11:?}:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        (r11[0].0, r11[1].0),
        (r11[0].0, r11[0].0),
        "PROBE P2: both rows ride ONE tick (pairing + resend):\n{}",
        fmt_events(&ev)
    );
    let r12 = meta_rows(&ev, id, TRIDENT_FOIL);
    assert!(
        r12.is_empty(),
        "PROBE P2: a plain summon NEVER reloads the foil (memo T-L8 — \
         readAdditionalSaveData ThrownTrident.java:219-223 does not touch \
         ID_FOIL; default false pairs nothing), got {r12:?}:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// P3 — the AEC chain: a summoned cloud pairs DATA_RADIUS as
/// `Float(1.5)` at index 8 (twice — pairing + resend), flips DATA_WAITING
/// `Bool(true)` at the first server tick and `Bool(false)` at tickCount ==
/// waitTime (20), and carries the custom particle at index 10.
///
/// VANILLA: `AreaEffectCloud.java:36-38` (indices 8/9/10 after Entity 0-7);
///   `serverTick` (:215-224): shouldWait = tickCount < waitTime (:220) —
///   first tick flips false→true, tickCount == 20 flips true→false;
///   `readAdditionalSaveData` (:361) setRadius(1.5) — non-default, pairs;
///   `setCustomParticle` (:363) → updateParticle (:127-136) — non-default
///   particle pairs at 10. An entity added between ticks first ticks on the
///   NEXT tick (B-D3).
/// EXPECT: idx-8 == [(T, Float(1.5)), (T, Float(1.5))]; idx-9 ==
///   [(T+1, Bool(true)), (T+20, Bool(false))]; two idx-10 rows whose
///   particle kind is flame (pairing + resend — B-D2).
/// DETECTS: an off-by-one AEC index chain, a Byte pairing for the BOOLEAN
///   waiting accessor, a wrong wait-window boundary.
/// LIMITS: flat ground, no effects on the cloud (no application side
///   effects inside the window).
async fn sc_probe_cloud_radius_waiting_particle(b: &Backend) {
    let c = rig(b, "ProjlProbe3", [30.5, GROUND, 30.5]).await;
    let m = c.mark();
    let (_, id, _, _) = summon_wait_trim(
        b,
        &c,
        "area_effect_cloud",
        [10.5, GROUND, 10.5],
        "{Radius:1.5f,custom_particle:{type:\"minecraft:flame\"}}",
    )
    .await;
    steps(b, 24).await; // T+1 .. T+24 covers the waiting window + t=20
    let ev = c.events_since(m);
    let r8 = meta_rows(&ev, id, AEC_RADIUS);
    assert_eq!(
        r8.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(),
        vec![MetaValue::Float(1.5), MetaValue::Float(1.5)],
        "PROBE P3: the NBT radius must pair Float(1.5) twice at index 8 \
         (pairing + dirty resend — B-D2; AreaEffectCloud.java:36/:361), \
         got {r8:?}:\n{}",
        fmt_events(&ev)
    );
    let r9 = meta_rows(&ev, id, AEC_WAITING);
    assert_eq!(
        r9.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(),
        vec![MetaValue::Bool(true), MetaValue::Bool(false)],
        "PROBE P3: DATA_WAITING must flip Bool(true) at the first server \
         tick and Bool(false) at tickCount == waitTime 20 (index 9; \
         AreaEffectCloud.java:37/:219-224), got {r9:?}:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        (r9[0].0, r9[1].0),
        (r8[0].0 + 1, r8[0].0 + 20),
        "PROBE P3: the waiting transitions ride T+1 (first entity tick, \
         B-D3) and T+20 (tickCount == 20), got {r9:?} vs T={}\n{}",
        r8[0].0,
        fmt_events(&ev)
    );
    let r10 = meta_rows(&ev, id, AEC_PARTICLE);
    assert_eq!(
        r10.len(),
        2,
        "PROBE P3: the custom particle must pair twice (pairing + dirty \
         resend — B-D2; AreaEffectCloud.java:38/:363/:127-136), got \
         {r10:?}:\n{}",
        fmt_events(&ev)
    );
    let want_kind = vanilla::particle("flame");
    for (_, v) in &r10 {
        match v {
            MetaValue::Particle(p) => assert_eq!(
                p.kind,
                want_kind,
                "PROBE P3: the particle kind must be the custom flame, got \
                 kind {} (want {want_kind}):\n{}",
                p.kind,
                fmt_events(&ev)
            ),
            other => panic!(
                "PROBE P3: idx-10 must pair MetaValue::Particle, got {other:?}:\n{}",
                fmt_events(&ev)
            ),
        }
    }
    c.assert_healthy();
}

/// P4 — the bottle item chain: EVERY summoned throwable-item projectile
/// pairs DATA_ITEM_STACK at index 8 twice (pairing + dirty resend), whether
/// the stack is the plain default experience bottle or a loaded potion —
/// `ItemStack` overrides neither `equals` nor `hashCode` (only the static
/// `hashItemAndComponents` helper, `ItemStack.java:719-726`), so
/// `SynchedEntityData.set`'s `ObjectUtils.notEqual` is reference-identity
/// and `readAdditionalSaveData`'s unconditional `setItem`
/// (`ThrowableItemProjectile.java:57-62`) always marks the accessor dirty;
/// pairing's `isSetToDefault` is likewise identity (`SynchedEntityData.java:179`).
///
/// VANILLA: `ThrowableItemProjectile.java:19` DATA_ITEM_STACK (index 8,
///   ITEM_STACK); `readAdditionalSaveData` (:57-62) loads the `Item` key
///   (capital I — NOT the arrow chain's lowercase `item`) and falls back to
///   `new ItemStack(getDefaultItem())`; `setItem` (:34-36) always calls
///   `entityData.set` with a fresh stack.
/// EXPECT: both bottles pair two idx-8 rows each; the plain bottle's value
///   is `experience_bottle` count 1, the potion bottle's is `potion` count 1.
/// DETECTS: an off-by-one bottle index, a wrong NBT key (`item` vs `Item`),
///   or a dropped pairing/resend row.
/// LIMITS: both bottles fly with Motion and shatter on contact — the
///   assertions are on the pairing/resend rows only.
async fn sc_probe_bottle_item_stack(b: &Backend) {
    let c = rig(b, "ProjlProbe4", [30.5, GROUND, 30.5]).await;
    let m = c.mark();
    let (_, id_plain, _, _) = summon_wait_trim(
        b,
        &c,
        "experience_bottle",
        [10.5, GROUND + 1.0, 10.5],
        "{Motion:[0.5d,0.0d,0.0d]}",
    )
    .await;
    let (_, id_potion, _, _) = summon_wait_trim(
        b,
        &c,
        "experience_bottle",
        [14.5, GROUND + 1.0, 10.5],
        "{Motion:[0.5d,0.0d,0.0d],Item:{id:\"minecraft:potion\",count:1}}",
    )
    .await;
    steps(b, 4).await;
    let ev = c.events_since(m);
    let r8p = meta_rows(&ev, id_potion, BOTTLE_ITEM);
    assert_eq!(
        r8p.len(),
        2,
        "PROBE P4: the non-default potion stack must pair twice (pairing + \
         dirty resend — B-D2; ThrowableItemProjectile.java:19/:58-63), got \
         {r8p:?}:\n{}",
        fmt_events(&ev)
    );
    for (_, v) in &r8p {
        match v {
            MetaValue::Stack(s) => assert_eq!(
                (s.name(), s.count),
                ("potion", 1),
                "PROBE P4: the idx-8 stack must be the loaded potion, got \
                 {s:?}:\n{}",
                fmt_events(&ev)
            ),
            other => panic!(
                "PROBE P4: idx-8 must pair MetaValue::Stack, got {other:?}:\n{}",
                fmt_events(&ev)
            ),
        }
    }
    let r8plain = meta_rows(&ev, id_plain, BOTTLE_ITEM);
    assert_eq!(
        r8plain.len(),
        2,
        "PROBE P4: the plain bottle must ALSO pair twice — ItemStack has no \
         value equality, so setItem's fresh default stack is reference-\
         unequal (SynchedEntityData.java:68/:179), got {r8plain:?}:\n{}",
        fmt_events(&ev)
    );
    let want_plain = vanilla::item_id("experience_bottle");
    for (_, v) in &r8plain {
        match v {
            MetaValue::Stack(s) => assert_eq!(
                (s.item, s.count),
                (want_plain, 1),
                "PROBE P4: the plain bottle's idx-8 stack must be \
                 experience_bottle count 1, got {s:?}:\n{}",
                fmt_events(&ev)
            ),
            other => panic!(
                "PROBE P4: idx-8 must pair MetaValue::Stack, got {other:?}:\n{}",
                fmt_events(&ev)
            ),
        }
    }
    c.assert_healthy();
}

/// P5 — the Q2 `potion_contents` syntax unlock + the C-L3 reapplication
/// window: a cloud carrying `potion_contents:{potion:"minecraft:slowness"}`
/// with the observing player inside its slab applies slowness at tickCount
/// 20 and re-applies exactly reapplicationDelay (20) ticks later.
///
/// VANILLA: `AreaEffectCloud.readAdditionalSaveData` (:364) reads
///   `potion_contents` via `PotionContents.CODEC` — FULL_CODEC's optional
///   `potion` field is a Potion registry id (`PotionContents.java:48-51`);
///   `Potions.SLOWNESS` carries `MobEffectInstance(SLOWNESS, 1800)`
///   (`Potions.java:28`). The application branch (:239-305) runs at
///   `tickCount % 5 == 0` once NOT waiting (tickCount >= 20): first
///   application at tickCount 20, the victim records
///   `tickCount + reapplicationDelay` (:269, default 20 `:73`), eviction at
///   `tickCount >= recorded` (:240-242) → the next application is exactly
///   20 ticks later (tickCount 40).
/// EXPECT: exactly two `UpdateMobEffect(slowness, 0, 1800)` rows on the
///   player at T+20 and T+40.
/// DETECTS: a wrong potion-contents syntax (the summon would fail), a wrong
///   application cycle, a wrong reapplication delay, a victim outside the
///   y-slab never being affected.
/// LIMITS: one player victim standing exactly at the cloud position; no
///   other effects in the scene.
async fn sc_probe_cloud_potion_contents(b: &Backend) {
    let c = rig(b, "ProjlProbe5", [10.5, GROUND, 10.5]).await;
    let m = c.mark();
    let (_, id, _, _) = summon_wait_trim(
        b,
        &c,
        "area_effect_cloud",
        [10.5, GROUND, 10.5],
        "{Radius:2.0f,potion_contents:{potion:\"minecraft:slowness\"}}",
    )
    .await;
    steps(b, 42).await; // T+1 .. T+42: applications at tickCount 20 and 40
    let ev = c.events_since(m);
    let cloud_kind = vanilla::entity_type("area_effect_cloud");
    let adds = added_of_kind(&ev, cloud_kind);
    assert_eq!(
        adds.len(),
        1,
        "PROBE P5: the cloud's AddEntity is the positive trigger, got \
         {adds:?}:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        adds[0].id, id,
        "PROBE P5: the paired AddEntity must be the summoned cloud"
    );
    let slowness = vanilla::mob_effect("slowness");
    let rows: Vec<(u64, i32, i32, i32)> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::UpdateMobEffect {
                id: t,
                effect,
                amplifier,
                duration,
                ..
            } if *t == c.entity() && *effect == slowness => {
                Some((e.tick, *effect, *amplifier, *duration))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        rows.len(),
        2,
        "PROBE P5: the potion_contents syntax must yield exactly two \
         slowness applications (tickCount 20 + the reapplication at 40 — \
         AreaEffectCloud.java:239/:269), got {rows:?}:\n{}",
        fmt_events(&ev)
    );
    for &(_, e, a, d) in &rows {
        assert_eq!(
            (e, a, d),
            (slowness, 0, 1800),
            "PROBE P5: the application must carry the potion's \
             MobEffectInstance(SLOWNESS, 1800) at scale 1.0 \
             (Potions.java:28; AreaEffectCloud.java:250/:278), got \
             ({e},{a},{d}):\n{}",
            fmt_events(&ev)
        );
    }
    assert_eq!(
        (rows[0].0, rows[1].0),
        (rows[0].0, rows[0].0 + 20),
        "PROBE P5: the reapplication window is exactly \
         reapplicationDelay = 20 ticks (:73/:269), got {:?}:\n{}",
        rows.iter().map(|r| r.0).collect::<Vec<_>>(),
        fmt_events(&ev)
    );
    c.assert_healthy();
}

stock_witness! {
    edge_tax_projl_probe_trident_ground_chain => sc_probe_trident_ground_chain();
    edge_tax_projl_probe_trident_loyalty_foil => sc_probe_trident_loyalty_foil();
    edge_tax_projl_probe_cloud_radius_waiting_particle => sc_probe_cloud_radius_waiting_particle();
    edge_tax_projl_probe_bottle_item_stack => sc_probe_bottle_item_stack();
    edge_tax_projl_probe_cloud_potion_contents_reapply => sc_probe_cloud_potion_contents();
}
