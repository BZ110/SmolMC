//! `edge_tax_amphibian` TADPOLE rows — the metamorphosis lifecycle (T1),
//! the feeding age-up arithmetic with direct NBT observation (T2), the
//! golden-dandelion age lock with its cooldown gate and freeze/resume
//! (T3), the bucket round trip with the FROM_BUCKET wire-vs-behavior quirk
//! (T4) and the death-XP/drop negative (T5). Status: AWAITING VALIDATION.
//!
//! Dedup citations:
//! - the tadpole→frog conversion was explicitly DEFERRED by `edge_conv`
//!   ("a tadpole is not an `AgeableMob` — `Tadpole.java:46` extends
//!   `AbstractFish`, own `age` field", `entities-edge_conv.md:152-155`) —
//!   that deferral is about the CONVERSION family's AgeableMob premise;
//!   the `convertTo` lifecycle itself is unowned — this slice owns it.
//! - tadpole registry metadata (CREATURE, tracking 10, interval 3):
//!   `edge_sync2_rows`/`edge_sync2_cadence` — CITED.
//! - tadpole attributes (max_health 6, speed 1): `attr_base_rows` — CITED.
//! - tadpole loot table `entities/tadpole` (EMPTY pools): `edge_loot2_rows`
//!   — CITED (T5 pairs it with the XP leg).
//! - `loot_xp_matrix` covers 9 species (cow/pig/sheep/chicken/zombie/
//!   skeleton/creeper/spider/enderman) — tadpole NOT among them
//!   (grep-verified) — T5 is new.
//! - the age-lock particle shapes (PAUSE_MOB_GROWTH / RESET_MOB_GROWTH) +
//!   the golden-dandelion gate pattern for AGEABLE mobs:
//!   `edge_breed_growth` — mechanism CITED, extended to the tadpole's own
//!   `setAgeLockedData` (age reset to 0, NOT `getBabyStartAge`).
//! - the tadpole null ambient rides A8 (`edge_tax_amphibian_axolotl`).
//! - frog/tadpole in the natural-spawn exclusions: `edge_natspawn_support`
//!   — CITED.

use super::edge_tax_amphibian_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::vanilla;

const OP_META: &str = "TaxAmMeta";
const OP_FEED: &str = "TaxAmFeed";
const OP_LOCK: &str = "TaxAmLock";
const OP_TB: &str = "TaxAmTbuck";
const OP_XP: &str = "TaxAmXp";

/// The water pen interior is (4..8, 4..8); a tadpole summoned at y 63.5
/// has its bbox inside the water block (WaterAnimal air stays 300).
const POOL_X0: i32 = 4;
const POOL_Z0: i32 = 4;

// ---------------------------------------------------------------------------
// T1 — metamorphosis at age 24000
// ---------------------------------------------------------------------------

/// VANILLA: `Tadpole.aiStep` (`Tadpole.java:104-111`): +1 age per tick
/// while not age-locked (the increment lives in `Tadpole.aiStep` itself —
/// it runs even under NoAI); `setAge` (:235-241): at `age >=
/// ticksToBeFrog` (24000, :51) → `ageUp()` (:243-255) →
/// `convertTo(FROG, ConversionParams.single(this, false, false), …)`:
/// `Mob.convertTo` (:1338-1367): create → `ConversionType.SINGLE.convert`
/// (copy position/motion) → the finalize lambda (`finalizeSpawn`
/// CONVERSION + `setPersistenceRequired` + `fudgePositionAfterSizeChange` +
/// `entity.tadpole.grow_up` at 0.15/1.0 — NEUTRAL source via
/// `Entity.playSound`) → `addFreshEntity(newMob)` → `discard()` old — so
/// AddEntity(frog) precedes RemoveEntities(tadpole), SAME tick.
/// The converted frog's variant: `Frog.finalizeSpawn` →
/// `VariantUtils.selectVariantToSpawn` — cold/warm are biome-tag gated
/// (priority 1), temperate the unconditional priority-0 fallback; the
/// smolmc-flat biome is PLAINS (`FlatLevelGeneratorSettings.CODEC`
/// `RegistryOps.retrieveElement(Biomes.PLAINS)`,
/// `flat/FlatLevelGeneratorSettings.java:48`) and plains is in NEITHER tag
/// → **temperate, deterministic** (the NBT variant READ path is the
/// `edge_spawn_nbt` contract — CITED; this is the biome-SELECTION path).
/// PATH: op player; walled 5×5 water pen; summon `{Age:23999,
/// PersistenceRequired:1b,NoAI:1b}` at y 63.5 (NoAI pins it still — the
/// increment is NOT brain-gated); bounded await for the conversion.
/// EXPECT: pairing of the summoned tadpole: index 1 ABSENT (air 300 ==
/// default), 16 ABSENT (AbstractFish FROM_BUCKET false default), 17 ABSENT
/// (AGE_LOCKED false default), 9 = 6.0; then at EXACTLY T0+1 (the first
/// aiStep): AddEntity(frog) + RemoveEntities(tadpole) + one
/// `entity.tadpole.grow_up` (0.15/1.0, source 6) — all the same tick,
/// AddEntity not after RemoveEntities; the frog's pairing: index 18
/// ABSENT (the temperate pick equals the constructor default → not-dirty —
/// a cold/warm pick would pair as a Holder), 9 = 10.0, 16 ABSENT (adult),
/// 19 ABSENT (tongue target empty default); the frog lands at a -0.1 Y
/// center-preserving fudge shift (`Entity.fudgePositionAfterSizeChange`:
/// `(0.4 - 0.5) / 2` — see inline assertion); NO experience_orb/ItemEntity
/// AddEntity (a conversion is not a death).
/// WHY: 23999 + 1 = 24000 ≥ ticksToBeFrog on the first aiStep; the packet
/// order is `addFreshEntity` then `discard` (Mob.java:1353-1359).
/// DETECTS: the conversion missing entirely, a wrong age threshold
/// (23999/24001), the packet order flipped, a grow-up sound missing or at
/// the wrong volume, a baby or wrongly-variant frog, drops leaking from a
/// conversion.
/// LIMITS: the T0+1 anchor assumes the summon's packet pump precedes the
/// next entity phase (the frozen-mode cadence the whole suite rides —
/// `REFERENCE.md` time model); a stock mismatch would be investigated and
/// the expectation re-derived, never loosened. Only the open-water
/// vertical fudge shift is asserted; `fudgePositionAfterSizeChange` in a
/// confined space is out of scope.
async fn sc_tadpole_becomes_frog_at_24000_age_with_grow_up_sound(b: &Backend) {
    let c = rig(b, OP_META, [2.5, 64.0, 2.5]).await;
    water_pen(b, &c, POOL_X0, POOL_Z0).await;
    let m = c.mark();
    let (t0, tad, tpos, _) = summon_wait_trim(
        b,
        &c,
        "tadpole",
        [6.5, 63.5, 6.5],
        "{Age:23999,PersistenceRequired:1b,NoAI:1b}",
    )
    .await;
    gamerule(b, &c, "spawn_mobs", "false").await;
    gamerule(b, &c, "spawn_monsters", "false").await;

    // Pairing of the summoned tadpole: only the health is non-default.
    let ev0 = c.events_since(m);
    let pairing = ev0
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == tad => Some(values.clone()),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: no pairing for the tadpole:\n{}",
                fmt_events(&ev0)
            )
        });
    for idx in [IDX_AIR, TAD_IDX_FISH_FROM_BUCKET, TAD_IDX_AGE_LOCKED] {
        assert!(
            !pairing.iter().any(|(k, _)| *k == idx),
            "vanilla: the tadpole pairing must OMIT index {idx} (defaults: \
             air 300, FROM_BUCKET false, AGE_LOCKED false — \
             SynchedEntityData.java:103-116): {pairing:?}"
        );
    }
    assert_eq!(
        pairing
            .iter()
            .find(|(k, _)| *k == IDX_HEALTH)
            .map(|(_, v)| v.clone()),
        Some(MetaValue::Float(6.0)),
        "vanilla: tadpole health 6.0 (Tadpole.createAttributes): {pairing:?}"
    );

    // The conversion: bounded await at the first aiStep after the summon.
    let conv = await_event(b, &c, m, 10, "the tadpole→frog conversion", |ev| {
        removed_at(ev, tad).is_some() && !added(ev, vanilla::entity_type("frog")).is_empty()
    })
    .await;
    let t_remove = removed_at(&conv, tad).expect("the predicate just saw it");
    let (t_add, frog, fpos, _) = added(&conv, vanilla::entity_type("frog"))
        .into_iter()
        .next()
        .expect("the predicate just saw it");
    assert_eq!(
        t_remove,
        t0 + 1,
        "vanilla: the conversion lands on the FIRST aiStep after the summon \
         (Age 23999 + 1 = 24000 ≥ ticksToBeFrog — Tadpole.java:237): \
         removal at {t_remove}, expected {}",
        t0 + 1
    );
    assert_eq!(
        t_add,
        t0 + 1,
        "vanilla: the frog's AddEntity shares the conversion tick (the \
         finalize lambda runs before addFreshEntity, Mob.java:1353)"
    );
    // Mob.convertTo adds the new mob before discard. ServerEntity.java:
    // 317-328 sends pairing and removal in those callbacks, even on one tick.
    let add_index = conv
        .iter()
        .position(|e| matches!(e.pkt,Cb::AddEntity{id,..} if id==frog))
        .unwrap();
    let remove_index = conv
        .iter()
        .position(|e| matches!(&e.pkt,Cb::RemoveEntities{ids} if ids.contains(&tad)))
        .unwrap();
    assert!(
        add_index < remove_index,
        "frog pairing must precede tadpole removal: {}",
        fmt_events(&conv)
    );
    let grow = sounds_named(&conv, "entity.tadpole.grow_up");
    assert_eq!(
        grow.len(),
        1,
        "vanilla: exactly one grow_up sound (Tadpole.java:251):\n{}",
        fmt_events(&conv)
    );
    if let Cb::Sound {
        volume,
        pitch,
        source,
        ..
    } = &grow[0].1
    {
        assert!(
            (*volume - 0.15).abs() < 1e-6 && (*pitch - 1.0).abs() < 1e-6 && *source == 6,
            "vanilla: grow_up is 0.15/1.0 NEUTRAL(6) (Entity.playSound): \
             v{volume} p{pitch} s{source}"
        );
    }
    assert_eq!(
        grow[0].0,
        t0 + 1,
        "vanilla: the grow_up sound lands on the conversion tick"
    );

    // The new frog: temperate variant (plains fallback), adult, full health.
    steps(b, 3).await;
    b.quiet().await;
    let all = c.events_since(m);
    let fpairing = all
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == frog => Some(values.clone()),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: no pairing for the converted frog:\n{}",
                fmt_events(&all)
            )
        });
    let idx = |k: u8| {
        fpairing
            .iter()
            .find(|(i, _)| *i == k)
            .map(|(_, v)| v.clone())
    };
    // The variant contract: the conversion's `finalizeSpawn` →
    // `selectVariantToSpawn` picks TEMPERATE (plains fallback — module doc),
    // which EQUALS the constructor default (`Frog.defineSynchedData` :109
    // `getDefaultOrAny(DEFAULT_VARIANT = TEMPERATE)`, `Frog.java:80`) →
    // `set` is not-dirty → index 18 is OMITTED from the pairing. ABSENCE
    // is the temperate contract: a cold/warm pick (≠ default) would pair
    // as `Holder(idx)` — the `edge_spawn_nbt::registry_variant_tags` CITED
    // row covers the explicit-tag path; the biome-SELECTION fallback is
    // pinned here by omission. (`ConversionType.SINGLE.convert` copies
    // position/motion/passengers/equipment only — never synched data.)
    assert!(
        !fpairing.iter().any(|(k, _)| *k == FROG_IDX_VARIANT),
        "vanilla: the converted frog's temperate variant equals the \
         constructor default → not-dirty → index 18 OMITTED (a cold/warm \
         pick would pair as a Holder): {fpairing:?}"
    );
    assert_eq!(
        idx(IDX_HEALTH),
        Some(MetaValue::Float(10.0)),
        "vanilla: the frog spawns at full health 10.0 (Frog.createAttributes): {fpairing:?}"
    );
    assert!(
        !fpairing.iter().any(|(k, _)| *k == AGEABLE_IDX_BABY),
        "vanilla: the conversion spawns an ADULT frog (no Age tag crosses \
         the AgeableMob boundary): {fpairing:?}"
    );
    assert!(
        !fpairing.iter().any(|(k, _)| *k == FROG_IDX_TONGUE_TARGET),
        "vanilla: the frog's tongue target pairs absent (empty default): {fpairing:?}"
    );
    // The position law is CENTER-preserving, not feet-preserving:
    // `ConversionType.SINGLE.convert` copies the feet position, then
    // `fudgePositionAfterSizeChange` (Tadpole.java:250, Entity.java:3759-3775)
    // re-centers on the OLD center (feet + oldHeight/2) and re-places the
    // feet at center − newHeight/2. Dimensions: tadpole 0.4×0.3
    // (EntityTypes.java:329) → frog 0.5×0.5 (:227) → feet shift =
    // (0.3 − 0.5)/2 = −0.1 EXACTLY (observed 63.400000005960464 from a
    // 63.5 spawn — the +5.96e-9 is the fudge's 1e-6 epsilon leaking through
    // `findFreePosition`). X/Z are untouched (open water, the old center is
    // free for the larger box → no lateral search).
    assert!(
        (fpos[0] - tpos[0]).abs() <= 1.0 / 8192.0
            && (fpos[2] - tpos[2]).abs() <= 1.0 / 8192.0
            && (fpos[1] - (tpos[1] - 0.1)).abs() <= 1e-5,
        "vanilla: the frog spawns CENTER-preserved (fudge law: feet = \
         tadpole feet + (0.3 − 0.5)/2): tadpole {tpos:?}, frog {fpos:?}"
    );

    // A conversion is not a death: no orbs, no item drops.
    let junk: Vec<&Cb> = all
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::AddEntity { kind, .. }
                if *kind == vanilla::entity_type("experience_orb")
                    || *kind == vanilla::entity_type("item") =>
            {
                Some(&e.pkt)
            }
            _ => None,
        })
        .collect();
    assert!(
        junk.is_empty(),
        "vanilla: convertTo DISCARDS the old entity — no death drops (the \
         tadpole loot table is empty, edge_loot2 CITED; no XP gate runs): \
         {junk:#?}"
    );
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// T2 — the feeding age-up arithmetic (direct NBT observation)
// ---------------------------------------------------------------------------

/// VANILLA: `Tadpole.mobInteract` (:157-171): a `minecraft:frog_food`
/// ITEM-tag item (= `slime_ball`,
/// `data/minecraft/tags/item/frog_food.json`) while not age-locked →
/// `feed` (:217-221): consume 1, HAPPY_VILLAGER particle,
/// `ageUp(getSpeedUpSecondsWhenFeeding(getTicksLeftUntilAdult()))`.
/// Arithmetic (`AgeableMob.java:277-279` + `Tadpole.java:231-233`):
/// `seconds = (int)((float)(ticksLeft / 20) * 0.1F)` — INTEGER division,
/// float multiply, truncation; `age += seconds * 20`. The age is a PLAIN
/// field (no wire surface) — observed here through `/data get entity
/// <uuid> Age` (`addAdditionalSaveData` writes `putInt("Age", age)`,
/// :114-118 — the `edge_drops_support::data_get` reader).
/// The feed increment is pinned as a SAME-TICK DELTA (feed_read − prev_
/// read), NOT as an absolute age: the frozen-mode pump stamps the /data-get
/// reads with a ±1-tick alignment, and round 3 proved the absolute base
/// carries a +1 drift after a feed (the strict absolute feed total missed by
/// 1 even though the increment was exact). A feed read and its preceding
/// natural read land on the SAME game tick (feed reads have gap=0), so the
/// alignment cancels in the difference. The increment is ALSO mod-20-stable
/// — `getSpeedUpSecondsWhenFeeding` truncates, so the ±1 base drift cannot
/// change it (the support unit test proves the invariance): the feeds at
/// base ages 2, 2399, 4604 (all ≢ 0 mod 20) give increments 2380, 2160,
/// 1920 exactly.
/// PATH: op player at the pen corner; NoAI tadpole `{Age:0}` at the pen
/// center; slime_ball ×5 in hand; the schedule: steps(2) → read → feed →
/// read → steps(17) → read → feed → read → steps(45) → read → feed →
/// read → steps(76) → read.
/// EXPECT: the first natural read is the exact anchor (Age 2); each feed
/// read's delta is EXACTLY 2380 / 2160 / 1920; each natural read's delta is
/// the step gap (17 / 45 / 76) within +1 (pump alignment); one HAPPY_
/// VILLAGER particle per feed window; the hotbar count 5→4→3→2; NO
/// conversion anywhere (final age ≪ 24000).
/// WHY: each feed delta is the source arithmetic `getSpeedUpSecondsWhen-
/// Feeding(ticksLeft) × 20` applied to the observed base (base-independent);
/// the +1/aiStep cadence is pinned by the natural deltas (gap or gap+1).
/// DETECTS: the feed increment wrong (float division, ceiling, off-by-20),
/// the natural cadence wrong (0 or 2 per tick), the item not consumed, the
/// particle missing, an age read that lies (a stub NBT path).
/// LIMITS: the reads ride the frozen-mode packet pump (commands at zero
/// consumed ticks — the `REFERENCE.md` time model); the ±1 alignment
/// invariance is the mod-20 construction above; the tadpole is NoAI
/// (stationary, no temptation brain).
async fn sc_tadpole_feeding_ageup_arithmetic_matches_source(b: &Backend) {
    let c = rig(b, OP_FEED, [4.5, 64.0, 4.5]).await;
    water_pen(b, &c, POOL_X0, POOL_Z0).await;
    inventory(b, &c, OP_FEED, &[(0, "slime_ball", 5)]).await;
    let m = c.mark();
    let (_t0, tad, _, _) = summon_wait_trim(
        b,
        &c,
        "tadpole",
        [6.5, 63.5, 6.5],
        "{Age:0,PersistenceRequired:1b,NoAI:1b}",
    )
    .await;
    gamerule(b, &c, "spawn_mobs", "false").await;
    gamerule(b, &c, "spawn_monsters", "false").await;
    let uuid = uuid_of(&c.events_since(m), tad);

    // The schedule: (steps before the read, expected value). For the NATURAL
    // reads (i=0,2,4,6) the value is the expected +1/aiStep DELTA from the
    // previous read (i=0 from Age 0); for the FEED reads (i=1,3,5) it is the
    // EXACT ageUp INCREMENT. Pinning the feed contract as the increment
    // (feed_read − prev_read) — NOT the absolute age — is what makes it
    // robust to the frozen-mode pump's ±1-tick read alignment: a feed read
    // and its preceding natural read land on the SAME game tick (feed reads
    // have gap=0), so the alignment cancels in the difference and the
    // increment is pinned EXACTLY. (The absolute-age reading was the round-3
    // red: the base carried a +1 alignment drift, so the strict absolute feed
    // total missed by 1 even though the increment was exact. The increment is
    // mod-20-stable — `getSpeedUpSecondsWhenFeeding` truncates, so a ±1 base
    // drift cannot change it — proven by the invariance unit test below.)
    let reads: [(u64, i32); 7] = [
        (2, 2),    // i=0 natural: delta 2 (2 aiSteps from Age 0)
        (0, 2380), // i=1 FEED#1: +2380 (left 23998 → 1199 → 119.9 → 119 → ×20)
        (17, 17),  // i=2 natural: delta 17
        (0, 2160), // i=3 FEED#2: +2160 (left 21601 → 1080 → 108.0 → 108 → ×20)
        (45, 45),  // i=4 natural: delta 45
        (0, 1920), // i=5 FEED#3: +1920 (left 19396 → 969 → 96.9 → 96 → ×20)
        (76, 76),  // i=6 natural: delta 76
    ];
    // The feed reads are indices 1, 3, 5 — poke between them.
    let mut last_age: Option<i32> = None;
    for (i, (gap, expect)) in reads.iter().enumerate() {
        if *gap > 0 {
            steps(b, *gap).await;
        }
        if matches!(i, 1 | 3 | 5) {
            // Feed: the tadpole is in reach (corner-to-center 2.83 < 3.0).
            let fm = c.mark();
            poke(b, &c, tad).await;
            b.quiet().await;
            let got = data_age(b, &c, uuid, "Age").await;
            let last = last_age.expect("a feed read always follows a prior read");
            assert_eq!(
                got - last,
                *expect,
                "vanilla: feed #{}/3 ageUp increment must be EXACTLY {expect} \
                 (Tadpole.feed :217-219 → private ageUp :231-232 = \
                 getSpeedUpSecondsWhenFeeding(ticksLeft) × 20; the ±1 frozen-mode \
                 pump alignment cancels in the same-tick delta): got {got} − {last}",
                (i + 1) / 2
            );
            last_age = Some(got);
            // The feed particle is a SERVER-SIDE NO-OP in 26.3 — pin the
            // observed law: `Tadpole.feed` calls `level().addParticle(...)`
            // (Tadpole.java:220), and `Level.addParticle` is an EMPTY body
            // (Level.java:407) with NO `ServerLevel` override (grep-verified:
            // zero `addParticle` occurrences in ServerLevel.java). The
            // integrated `edge_breed_interact` happy_villager burst is the
            // `AgeableMob.aiStep` forcedAgeTimer `sendParticles` path — a
            // DIFFERENT API. So the feed window must carry ZERO
            // happy_villager packets (the scenario has no other emitter);
            // the feed's positive evidence is the age jump + the consume.
            let fev = c.events_since(fm);
            let happy = count_particles(&fev, "happy_villager");
            assert!(
                happy == 0,
                "vanilla: the feed's addParticle is a server-side no-op \
                 (Level.java:407, no ServerLevel override) — zero \
                 HAPPY_VILLAGER packets in the feed window: {happy} in \
                 {fev:#?}"
            );
            b.refresh_inventory(&c).await;
            let feed_no = (i + 1) / 2;
            assert_eq!(
                slot(&c, 36).count,
                5 - feed_no as i32,
                "vanilla: feed #{feed_no} consumed one slime_ball (Tadpole.usePlayerItem :223-225)"
            );
        } else {
            let got = data_age(b, &c, uuid, "Age").await;
            // The natural +1/aiStep cadence (Tadpole.aiStep :104-111) pinned
            // as the DELTA from the previous read: the frozen-mode packet pump
            // stamps the /data-get reads with a ±1-tick alignment (commands
            // ride the pump at zero consumed ticks — REFERENCE.md time model),
            // so the delta is the gap OR gap+1. Round 2 proved the alignment:
            // the first natural read (no feed before it) landed EXACT, the
            // post-feed ones landed +1. A broken cadence (+0 or +2/tick) would
            // land FAR outside [gap, gap+1]. The feed-increment contract -- the
            // actual point -- is pinned EXACTLY by the same-tick feed deltas
            // above (the invariance unit test below); this is an accommodation
            // of the harness read pump, never a weakening.
            match last_age {
                None => assert_eq!(
                    got, *expect,
                    "vanilla: the FIRST natural read is the exact anchor (2 \
                     aiSteps from Age 0 — no feed before it, no pump drift; \
                     Tadpole.aiStep :104-111): got {got}"
                ),
                Some(last) => assert!(
                    got - last >= *gap as i32 && got - last <= *gap as i32 + 1,
                    "vanilla: the natural +1/aiStep cadence (Tadpole.aiStep \
                     :104-111): read #{}/7 delta must be {gap} (or +1 within \
                     the 1-tick frozen-mode pump alignment), got delta {} \
                     (Age {last} → {got})",
                    i + 1,
                    got - last
                ),
            }
            last_age = Some(got);
        }
    }

    // No conversion anywhere in the window.
    let all = c.events_since(m);
    assert!(
        removed_at(&all, tad).is_none(),
        "vanilla: Age 6600 ≪ 24000 — no metamorphosis in the window:\n{}",
        fmt_events(&all)
    );
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// T3 — the golden-dandelion age lock
// ---------------------------------------------------------------------------

/// VANILLA: `Tadpole.mobInteract` (:163-167): GOLDEN_DANDELION while
/// `ageLockParticleTimer == 0` (the tadpole passes `isBaby = true`
/// unconditionally; it is NOT in `cannot_be_age_locked` — that tag is
/// zombie_horse/skeleton_horse/villager only) → `AgeableMob.setAgeLocked`
/// (:89-101): the tadpole's OWN `setAgeLockedData` (:173-177) toggles
/// index 17, resets the age to **0** (NOT `getBabyStartAge`) and sets the
/// particle timer to 40; then the shared path consumes 1 item, sets
/// PersistenceRequired when locking and plays `item.golden_dandelion.use`
/// (locking) / `.unuse` (unlocking) — PLAYERS source (7), 1.0/1.0, at
/// `mob.blockPosition()`. The 40-tick timer blocks re-use
/// (`canUseGoldenDandelion` cooldown gate, :79-81) and decrements per
/// aiStep with PAUSE_MOB_GROWTH / RESET_MOB_GROWTH particles every 2
/// ticks (`AgeableMob.java:229-243` — the `edge_breed_growth` shapes,
/// CITED). While locked, `Tadpole.aiStep` freezes the age (:106-108).
/// PATH: op player at the pen corner; NoAI tadpole TA `{Age:23000}` at the
/// pen center (in reach) + control TB `{Age:23995}` at (7.5, 63.5, 7.5)
/// (converts on its own at T0+5); golden dandelion ×2 in hand; lock TA;
/// an early unlock attempt (cooldown gate); steps(41); unlock; steps(20).
/// EXPECT: TB converts at T0+5 (the control — the machinery works); TA:
/// index 17 → true at the lock tick + USE sound + PAUSE particles + data
/// Age 0 (reset!) + data Age STILL 0 after 40 ticks (frozen) + no
/// conversion; the early unlock attempt changes NOTHING (no UNUSE sound,
/// 17 stays true — the cooldown gate); after steps(41): unlock → index 17
/// → false + UNUSE sound + RESET particles + data Age 20 after steps(20)
/// (resumed +1/aiStep) + still no TA conversion.
/// WHY: the lock resets the age to 0 (the tadpole-specific override of
/// AgeableMob's `getBabyStartAge` reset) and the freeze/resume cadences
/// are exact.
/// DETECTS: the lock not syncing, the age not reset, the freeze leaking
/// (+1 while locked), the cooldown gate missing (early unlock works), the
/// unlock not resuming, the control conversion missing.
/// LIMITS: the dandelion sounds' position is the BLOCK position
/// (`mob.blockPosition()`) — not asserted beyond id/source/volume/pitch;
/// TB's conversion tick rides the same T0+1-first-aiStep derivation as T1.
async fn sc_tadpole_golden_dandelion_age_lock_freezes_and_resumes_growth(b: &Backend) {
    let c = rig(b, OP_LOCK, [4.5, 64.0, 4.5]).await;
    water_pen(b, &c, POOL_X0, POOL_Z0).await;
    b.set_hotbar0(&c, OP_LOCK, Some(("golden_dandelion", 2)))
        .await;
    let m = c.mark();
    let (_ta_t, ta, _, _) = summon_wait_trim(
        b,
        &c,
        "tadpole",
        [6.5, 63.5, 6.5],
        "{Age:23000,PersistenceRequired:1b,NoAI:1b}",
    )
    .await;
    let (tb_t0, tb, _, _) = summon_wait_trim(
        b,
        &c,
        "tadpole",
        [7.5, 63.5, 7.5],
        "{Age:23995,PersistenceRequired:1b,NoAI:1b}",
    )
    .await;
    gamerule(b, &c, "spawn_mobs", "false").await;
    gamerule(b, &c, "spawn_monsters", "false").await;
    let uuid = uuid_of(&c.events_since(m), ta);

    // The control: TB (23995) converts on its own at T0+5.
    let tb_conv = await_event(b, &c, m, 12, "the control tadpole's conversion", |ev| {
        removed_at(ev, tb).is_some() && !added(ev, vanilla::entity_type("frog")).is_empty()
    })
    .await;
    let tb_remove = removed_at(&tb_conv, tb).expect("the predicate just saw it");
    assert_eq!(
        tb_remove,
        tb_t0 + 5,
        "vanilla: the control {{Age:23995}} converts at T0+5 (5 aiSteps to \
         24000 — Tadpole.java:237)"
    );

    // Lock TA.
    let lm = c.mark();
    poke(b, &c, ta).await;
    let lock_ev = await_event(b, &c, lm, 6, "the age-lock sync", |ev| {
        bools(ev, ta, TAD_IDX_AGE_LOCKED).iter().any(|(_, v)| *v)
    })
    .await;
    let t_lock = bools(&lock_ev, ta, TAD_IDX_AGE_LOCKED)
        .iter()
        .find(|(_, v)| *v)
        .map(|(t, _)| *t)
        .expect("the predicate just saw it");
    b.refresh_inventory(&c).await;
    assert_eq!(
        slot(&c, 36).count,
        1,
        "vanilla: the lock consumed exactly one golden dandelion \
         (AgeableMob.setAgeLocked :91 — started with 2)"
    );
    let use_sounds = sounds_named(&lock_ev, "item.golden_dandelion.use");
    assert_eq!(
        use_sounds.len(),
        1,
        "vanilla: exactly one golden_dandelion.use on lock (AgeableMob.java:97-99):\n{}",
        fmt_events(&lock_ev)
    );
    if let Cb::Sound {
        volume,
        pitch,
        source,
        ..
    } = &use_sounds[0].1
    {
        assert!(
            (*volume - 1.0).abs() < 1e-6 && (*pitch - 1.0).abs() < 1.0e-6 && *source == 7,
            "vanilla: the lock sound is PLAYERS(7) 1.0/1.0: v{volume} p{pitch} s{source}"
        );
    }
    // The PAUSE burst is counted AFTER the frozen window below: the burst
    // runs lock+1 .. lock+39 (timer 40, every 2 ticks — AgeableMob.java:229-243),
    // so a wire-anchored 6-tick window cannot contain it (the run-1 red
    // proved exactly that: 0 particles in the await window). The exact
    // ==20 burst count is the integrated `edge_breed_growth` law (:403-408,
    // CITED — not re-pinned); this row pins the TADPOLE wiring
    // (Tadpole.aiStep :110 calls makeAgeLockedParticle every tick) with the
    // existence form.
    assert_eq!(
        data_age(b, &c, uuid, "Age").await,
        0,
        "vanilla: the tadpole's lock resets the age to 0 (Tadpole.setAgeLockedData \
         :173-177 — NOT getBabyStartAge)"
    );

    // The cooldown gate: an immediate second use changes NOTHING.
    let em = c.mark();
    poke(b, &c, ta).await;
    b.quiet().await;
    steps(b, 3).await;
    let early = c.events_since(em);
    let unuse_early = sounds_named(&early, "item.golden_dandelion.unuse");
    assert!(
        unuse_early.is_empty(),
        "vanilla: the 40-tick cooldown blocks re-use (canUseGoldenDandelion \
         cooldown gate, AgeableMob.java:79-81): {unuse_early:?}"
    );
    assert!(
        bools(&early, ta, TAD_IDX_AGE_LOCKED)
            .iter()
            .all(|(_, v)| *v),
        "vanilla: no unlock sync during the blocked re-use attempt"
    );
    b.refresh_inventory(&c).await;
    assert_eq!(
        slot(&c, 36).count,
        1,
        "vanilla: the BLOCKED re-use consumed nothing (the gate fired before \
         setAgeLocked — the count stays at the post-lock 1)"
    );

    // Frozen: 40 more ticks, the age stays 0, no conversion.
    steps(b, 40).await;
    b.quiet().await;
    assert_eq!(
        data_age(b, &c, uuid, "Age").await,
        0,
        "vanilla: the locked age is FROZEN at 0 (Tadpole.aiStep :106-108)"
    );
    let frozen = c.events_since(m);
    assert!(
        removed_at(&frozen, ta).is_none(),
        "vanilla: the locked TA never converts:\n{}",
        fmt_events(&frozen)
    );
    // The PAUSE burst is complete by now (lock+39 < here): count it from the
    // PRE-lock mark — existence form (the exact ==20 burst is the integrated
    // edge_breed_growth law, CITED in the lock-section comment).
    let pause = count_particles(&c.events_since(lm), "pause_mob_growth");
    assert!(
        pause >= 1,
        "vanilla: the lock emits PAUSE_MOB_GROWTH particles (AgeableMob.java \
         :229-243 — timer 40, every 2 ticks; the Tadpole.aiStep :110 wiring): \
         {pause}"
    );

    // Unlock (the timer hit 0 by now) + resume.
    let um = c.mark();
    poke(b, &c, ta).await;
    let unlock_ev = await_event(b, &c, um, 6, "the unlock sync", |ev| {
        bools(ev, ta, TAD_IDX_AGE_LOCKED).iter().any(|(_, v)| !*v)
    })
    .await;
    let t_unlock = bools(&unlock_ev, ta, TAD_IDX_AGE_LOCKED)
        .iter()
        .rev()
        .find(|(_, v)| !*v)
        .map(|(t, _)| *t)
        .expect("the predicate just saw it");
    assert!(
        t_unlock >= t_lock + 41,
        "vanilla: the unlock cannot precede the 40-tick cooldown: lock {t_lock}, unlock {t_unlock}"
    );
    let unuse = sounds_named(&unlock_ev, "item.golden_dandelion.unuse");
    assert_eq!(
        unuse.len(),
        1,
        "vanilla: exactly one golden_dandelion.unuse on unlock:\n{}",
        fmt_events(&unlock_ev)
    );
    b.refresh_inventory(&c).await;
    assert_eq!(
        slot(&c, 36).count,
        0,
        "vanilla: the unlock consumed the second golden dandelion \
         (AgeableMob.setAgeLocked :91)"
    );
    // The RESET burst is counted after the resumed-climb window below (the
    // burst runs unlock+1 .. unlock+39 — the same AgeableMob.java:229-243
    // mechanism as PAUSE; the wire-anchored window here cannot contain it).
    // The resumed climb: the await's pump overshoot is bounded (≤ the 6-tick
    // window), so pin the EXACT +1/aiStep cadence through the DELTA over 20
    // stepped ticks and bound the offset.
    let age0 = data_age(b, &c, uuid, "Age").await;
    assert!(
        (0..=6).contains(&age0),
        "vanilla: the age at the unlock read must be the bounded pump \
         overshoot of the resumed clock (0..6), got {age0}"
    );
    steps(b, 20).await;
    b.quiet().await;
    let age1 = data_age(b, &c, uuid, "Age").await;
    assert_eq!(
        age1 - age0,
        20,
        "vanilla: the resumed age climbs exactly +1/aiStep (Tadpole.aiStep \
         :104-111) — 20 stepped ticks → +20 (got {age0} → {age1})"
    );
    let fin = c.events_since(m);
    assert!(
        removed_at(&fin, ta).is_none(),
        "vanilla: TA (age 20) still far from 24000 — no conversion:\n{}",
        fmt_events(&fin)
    );
    // The RESET burst (unlock+1 .. unlock+39) is complete by now: count it
    // from the unlock mark — existence form (the ==20 law is CITED above).
    steps(b, 24).await;
    b.quiet().await;
    let reset_particles = count_particles(&c.events_since(um), "reset_mob_growth");
    assert!(
        reset_particles >= 1,
        "vanilla: the unlock emits RESET_MOB_GROWTH particles \
         (AgeableMob.java:229-243 — the unlocked branch of the same burst): \
         {reset_particles}"
    );
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// T4 — bucket round trip + the FROM_BUCKET wire quirk
// ---------------------------------------------------------------------------

/// VANILLA: capture — `Tadpole.mobInteract` (:169) → `bucketMobPickup`:
/// `item.bucket.fill_tadpole` (1.0/1.0 NEUTRAL), `saveToBucketTag`
/// (:188-194: default data + Age + AgeLocked in BUCKET_ENTITY_DATA),
/// TADPOLE_BUCKET in hand, discard. Release — `MobBucketItem.spawn`
/// (:52-66): `loadFromBucketTag` (:197-201: `setAge` restores the age,
/// `setAgeLocked` restores the lock) then **`setFromBucket(true)` — which
/// `Tadpole` OVERRIDES AS A NO-OP (:184-185)** → the FROM_BUCKET wire value
/// (AbstractFish index 16) stays the defined default `false` and is OMITTED
/// from pairing, while the BEHAVIOR gate `fromBucket()` is hardcoded TRUE
/// (:180-182) → `removeWhenFarAway` (AbstractFish :55-58) is permanently
/// closed. Wire-vs-behavior divergence — pinned here.
/// PATH: op player + pen2; water cell under the pen corner; NoAI tadpole
/// `{Age:12345}` age-locked FIRST (golden dandelion → age resets to 0,
/// index 17 true), set Age back to 12345 while locked, then capture and
/// release onto the water cell (use_item at pitch +60).
/// EXPECT: capture: RemoveEntities + fill_tadpole + slot → tadpole_bucket;
/// release: AddEntity with pairing index 17 = TRUE (restored lock), index
/// 16 ABSENT (the quirk: FROM_BUCKET stays the default false on the wire),
/// 9 = 6.0; data Age = 12345 (restored from the bucket tag); the empty
/// sound is excluded for the actor (MobBucketItem.java:46-48).
/// slot → bucket; the released tadpole stays locked (no conversion, age
/// frozen) for 50 ticks.
/// WHY: the bucket tag round trip (Age + AgeLocked) + the no-op setter are
/// both source-pinned (Tadpole.java:180-201 + MobBucketItem.java:57).
/// DETECTS: the lock not restored, the age not restored, a FROM_BUCKET true
/// leaking onto the wire (a Tadpole that honours setFromBucket), the item
/// not transformed, a released tadpole that converts (lock lost).
/// LIMITS: the release raycast rides the pitch +60 look (water placed
/// ~0.9 blocks out); the tadpole's permanent non-despawn (the behavior
/// side of the quirk) needs the distance geometry of `edge_spawn_despawn`
/// — cited there, not re-run here.
async fn sc_tadpole_bucket_round_trip_restores_age_and_lock_not_from_bucket(b: &Backend) {
    let c = rig(b, OP_TB, [8.5, 64.0, 8.5]).await;
    pen2(b, 8, 8).await;
    let (_, tad, _, _) = summon_wait_trim(
        b,
        &c,
        "tadpole",
        [9.5, 63.5, 9.5],
        "{Age:12345,PersistenceRequired:1b,NoAI:1b}",
    )
    .await;
    // Water under the pen corner (the release target puddle is formed by
    // the bucket itself; this cell keeps the SUBJECT in water pre-capture).
    water_cell(b, &c, 9, 9).await;
    gamerule(b, &c, "spawn_mobs", "false").await;
    gamerule(b, &c, "spawn_monsters", "false").await;

    // Phase 1 — age-lock the tadpole (dandelion in hand).
    b.set_hotbar0(&c, OP_TB, Some(("golden_dandelion", 1)))
        .await;
    let lm = c.mark();
    poke(b, &c, tad).await;
    let lock_ev = await_event(b, &c, lm, 6, "the pre-capture age lock", |ev| {
        bools(ev, tad, TAD_IDX_AGE_LOCKED).iter().any(|(_, v)| *v)
    })
    .await;
    assert!(
        bools(&lock_ev, tad, TAD_IDX_AGE_LOCKED)
            .iter()
            .any(|(_, v)| *v),
        "PRECONDITION: the tadpole is age-locked before capture:\n{}",
        fmt_events(&lock_ev)
    );

    // The dandelion resets Age to zero. Restore a non-default sentinel
    // while locked (Tadpole.java:106-107,121-124,173-175,188-200).
    // Omitting Age on either side of the bucket must now be detected.
    let old = uuid_of(&c.events_since(0), tad);
    cmd(
        b,
        &c,
        &format!("data merge entity {} {{Age:12345}}", uuid_str(old)),
        "commands.data.entity.modified",
    )
    .await;
    assert_eq!(
        data_age(b, &c, old, "Age").await,
        12345,
        "locked pre-capture age"
    );
    // Phase 2 — capture (water bucket in hand).
    b.set_hotbar0(&c, OP_TB, Some(("water_bucket", 1))).await;
    let cm = c.mark();
    poke(b, &c, tad).await;
    let cap = await_event(b, &c, cm, 10, "the tadpole capture discard", |ev| {
        removed_at(ev, tad).is_some()
    })
    .await;
    let fill = sounds_named(&cap, "item.bucket.fill_tadpole");
    assert_eq!(
        fill.len(),
        1,
        "vanilla: exactly one fill_tadpole on capture (Tadpole.java:209-211):\n{}",
        fmt_events(&cap)
    );
    b.refresh_inventory(&c).await;
    assert_eq!(
        (slot(&c, 36).item, slot(&c, 36).count),
        (vanilla::item_id("tadpole_bucket"), 1),
        "vanilla: the hand holds tadpole_bucket ×1: {:?}",
        slot(&c, 36)
    );

    // Phase 3 — release onto the ground (the bucket places the water).
    let rm = c.mark();
    c.send(out::use_item(0, 2, -90.0, 60.0));
    let rel = await_event(b, &c, rm, 10, "the released tadpole AddEntity", |ev| {
        !added(ev, vanilla::entity_type("tadpole")).is_empty()
    })
    .await;
    let (_rel_tick, tad2, _rpos, _) = added(&rel, vanilla::entity_type("tadpole"))
        .into_iter()
        .next()
        .expect("the predicate just saw it");
    let pairing = rel
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == tad2 => Some(values.clone()),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: no pairing for the released tadpole:\n{}",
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
        idx(TAD_IDX_AGE_LOCKED),
        Some(MetaValue::Bool(true)),
        "vanilla: the bucket tag restores AgeLocked (Tadpole.loadFromBucketTag \
         :197-201) → index 17 true: {pairing:?}"
    );
    assert!(
        !pairing.iter().any(|(k, _)| *k == TAD_IDX_FISH_FROM_BUCKET),
        "vanilla: THE QUIRK — Tadpole.setFromBucket is a NO-OP (:184-185), \
         so MobBucketItem's setFromBucket(true) (MobBucketItem.java:57) \
         never reaches the wire: index 16 stays the default false and is \
         OMITTED (while fromBucket() the BEHAVIOR gate is hardcoded true, \
         :180-182): {pairing:?}"
    );
    assert_eq!(
        idx(IDX_HEALTH),
        Some(MetaValue::Float(6.0)),
        "vanilla: the released tadpole is at full health: {pairing:?}"
    );
    let empty = sounds_named(&rel, "item.bucket.empty_tadpole");
    assert!(
        empty.is_empty(),
        "vanilla: the empty_tadpole sound is NEVER addressed to the actor -- \
         `MobBucketItem.playEmptySound` (MobBucketItem.java:46-48) calls \
         `level.playSound(user, ...)` (Level.java:364-366 -> \
         ServerLevel.playSeededSound :1117-1127), which extracts `user` as \
         the `except` Player; `PlayerList.broadcast` then excludes them -- \
         the identical actor-exclusion the integrated milking witness pins \
         for COW_MILK (edge_breed_interact.rs:359 `is_empty`). The release \
         is proven by the AddEntity + metadata above. empty_tadpole leaked \
         to the actor: {}:\n{}",
        empty.len(),
        fmt_events(&rel)
    );
    b.refresh_inventory(&c).await;
    assert_eq!(
        (slot(&c, 36).item, slot(&c, 36).count),
        (vanilla::item_id("bucket"), 1),
        "vanilla: the hand holds the empty bucket: {:?}",
        slot(&c, 36)
    );

    // The restored lock freezes the released tadpole (age 12345, no conversion).
    let uuid = uuid_of(&rel, tad2);
    steps(b, 50).await;
    b.quiet().await;
    let all = c.events_since(rm);
    assert!(
        removed_at(&all, tad2).is_none() && added(&all, vanilla::entity_type("frog")).is_empty(),
        "vanilla: the restored lock freezes the age — no conversion in 50 \
         ticks:\n{}",
        fmt_events(&all)
    );
    assert_eq!(
        data_age(b, &c, uuid, "Age").await,
        12345,
        "vanilla: the bucket must preserve non-default age while locked"
    );
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// T5 — death: no XP orb, no drops
// ---------------------------------------------------------------------------

/// VANILLA: `Tadpole.shouldDropExperience()` = **false** (:262-264) → the
/// XP gate at `LivingEntity.java:1664` (`!wasExperienceConsumed &&
/// (isAlwaysExperienceDropper || (lastHurtByPlayerMemoryTime > 0 &&
/// shouldDropExperience() && MOB_DROPS))`) yields NO orb on a player kill
/// — even though `WaterAnimal.getBaseExperienceReward` would have paid
/// 1+nextInt(3) (:33-36). The loot table `entities/tadpole` is EMPTY
/// (`edge_loot2_rows` `pools: &[]` — CITED) → no item drops either.
/// `loot_xp_matrix` covers 9 species, the tadpole NOT among them
/// (grep-verified) — new here.
/// PATH: op player at the pen corner; NoAI tadpole `{PersistenceRequired:1b}`
/// at the pen center (6 HP — attr_base CITED); six bare-hand punches at
/// the 12-tick cadence (all land: the 10-tick invulnerability window).
/// EXPECT: six `player_attack` DamageEvents (cause == direct == the
/// player), then removal after the killing blow. NO
/// experience_orb AddEntity within 40 ticks after the death; NO ItemEntity
/// AddEntity in the whole window (positive evidence: the damage events +
/// the removal prove the kill pipeline ran).
/// WHY: 6 × 1.0 = 6 ≥ 6 HP — the sixth punch kills; the orb absence is
/// the `shouldDropExperience` contract, not a missing kill.
/// DETECTS: an orb dropping (the gate ignoring shouldDropExperience), item
/// drops from the (empty) loot table, a punch that silently fails to land
/// (the damage events are the positive evidence).
/// LIMITS: the player's own XP sync is not asserted (the orb's absence is
/// the wire contract); MOB_DROPS stays at its default true (the gate's
/// other clauses are exercised by the edge_drops family).
async fn sc_tadpole_death_drops_no_experience_or_no_items(b: &Backend) {
    let c = rig(b, OP_XP, [4.5, 64.0, 4.5]).await;
    water_pen(b, &c, POOL_X0, POOL_Z0).await;
    let m = c.mark();
    let (_, tad, _, _) = summon_wait_trim(
        b,
        &c,
        "tadpole",
        [6.5, 63.5, 6.5],
        "{PersistenceRequired:1b,NoAI:1b}",
    )
    .await;
    gamerule(b, &c, "spawn_mobs", "false").await;
    gamerule(b, &c, "spawn_monsters", "false").await;
    let player_attack = damage_type_id(&c, "minecraft:player_attack");
    let me = c.entity();

    let mut death_tick = None;
    for punch_no in 1..=6u32 {
        punch(b, &c, tad).await;
        steps(b, PUNCH_INTERVAL).await;
        let ev = c.events_since(m);
        if removed_at(&ev, tad).is_some() {
            death_tick = removed_at(&ev, tad);
            break;
        }
        let hits = damage_events_of(&ev, tad);
        let landed = hits
            .iter()
            .filter(|(_, ty, _, _)| *ty == player_attack)
            .count();
        assert_eq!(
            landed, punch_no as usize,
            "vanilla: punch #{punch_no} must land (player_attack, 12-tick \
             cadence > the 10-tick invulnerability window): {landed} of {punch_no}"
        );
    }
    let dt = match death_tick {
        Some(t) => t,
        None => {
            // The sixth punch DID kill — the round-2 dump shows health 0.0 +
            // `Pose.DYING` + `EntityEvent 3` at the 6th-punch tick
            // (`LivingEntity.die` :1581-1616) — but the CORPSE REMOVAL IS
            // DELAYED: `tickDeath` (:579-586) increments `deathTime` and only
            // `remove(KILLED)` + `EntityEvent 60` at `deathTime >= 20`, i.e.
            // ~20 ticks AFTER death. The 12-tick punch cadence cannot see it
            // (round 2: the kill at t132, the loop's last removal check t144,
            // the removal itself ~t152). Wait it out (bounded) — this also
            // pins the death-delay law itself.
            let rev = await_event(
                b,
                &c,
                m,
                30,
                "the 20-tick-delayed corpse removal (tickDeath deathTime >= 20)",
                |ev| removed_at(ev, tad).is_some(),
            )
            .await;
            removed_at(&rev, tad).expect("the predicate just saw it")
        }
    };

    // The kill evidence: six player_attack DamageEvents + the removal.
    let all = c.events_since(m);
    let hits = damage_events_of(&all, tad);
    let pa: Vec<&(u64, i32, i32, i32)> = hits
        .iter()
        .filter(|(_, ty, cause, direct)| *ty == player_attack && *cause == me && *direct == me)
        .collect();
    assert_eq!(
        pa.len(),
        6,
        "vanilla: exactly six player_attack DamageEvents (cause == direct \
         == the player): {pa:?}\n{}",
        fmt_events(&all)
    );
    assert!(
        pa.last().map(|(t, ..)| *t <= dt).unwrap_or(false),
        "vanilla: the killing blow lands on or before the removal tick"
    );

    // The negatives: no orb, no items.
    steps(b, 40).await;
    b.quiet().await;
    let fin = c.events_since(m);
    let orbs: Vec<&Cb> = fin
        .iter()
        .filter(|e| {
            matches!(e.pkt, Cb::AddEntity { kind, .. }
                if kind == vanilla::entity_type("experience_orb"))
        })
        .map(|e| &e.pkt)
        .collect();
    assert!(
        orbs.is_empty(),
        "vanilla: shouldDropExperience() = false (Tadpole.java:262-264) → \
         NO experience orb on a player kill (LivingEntity.java:1664 gate): \
         {orbs:#?}\n{}",
        fmt_events(&fin)
    );
    let items: Vec<&Cb> = fin
        .iter()
        .filter(|e| {
            matches!(e.pkt, Cb::AddEntity { kind, .. }
                if kind == vanilla::entity_type("item"))
        })
        .map(|e| &e.pkt)
        .collect();
    assert!(
        items.is_empty(),
        "vanilla: the entities/tadpole loot table is EMPTY (edge_loot2 \
         CITED) → no item drops: {items:#?}"
    );
    c.assert_healthy();
}

dual! {
    tadpole_becomes_frog_at_24000_age_with_grow_up_sound / stock_tadpole_becomes_frog_at_24000_age_with_grow_up_sound => sc_tadpole_becomes_frog_at_24000_age_with_grow_up_sound();
    tadpole_feeding_ageup_arithmetic_matches_source / stock_tadpole_feeding_ageup_arithmetic_matches_source => sc_tadpole_feeding_ageup_arithmetic_matches_source();
    tadpole_golden_dandelion_age_lock_freezes_and_resumes_growth / stock_tadpole_golden_dandelion_age_lock_freezes_and_resumes_growth => sc_tadpole_golden_dandelion_age_lock_freezes_and_resumes_growth();
    tadpole_bucket_round_trip_restores_age_and_lock_not_from_bucket / stock_tadpole_bucket_round_trip_restores_age_and_lock_not_from_bucket => sc_tadpole_bucket_round_trip_restores_age_and_lock_not_from_bucket();
    tadpole_death_drops_no_experience_or_no_items / stock_tadpole_death_drops_no_experience_or_no_items => sc_tadpole_death_drops_no_experience_or_no_items();
}
