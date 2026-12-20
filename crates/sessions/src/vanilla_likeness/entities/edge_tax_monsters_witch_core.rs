//! `edge_tax_monsters_witch_core` — the WITCH slice scenarios
//! (`entities::edge_tax_monsters_witch_*`).
//!
//! W1 wire pairing (fresh witch {9}=26.0 EXACTLY — the Raider-16 /
//! Witch-17 false defaults never sync; the accessor space ENDS at 17),
//! W2 heal-drink cycle (the using-item 17 true→false pair exactly 32t
//! apart + the WITCH_DRINK sound + the main-hand POTION→empty equipment;
//! the heal branch is the SOLE eligible branch at dist 8), W3 splash
//! throw at the close-geometry player (POISON branch — AddEntity of
//! splash_potion + the WITCH_THROW sound + the projectile's wire-8 item
//! stack carrying a real potion_contents), W4... (see the dual! block)
//! retaliation Raider-ignore pair (a Raider attacker NEVER arms the
//! witch; a non-Raider attacker DOES → it throws at the attacker), the
//! kill matrix (XP 5 → {3,1,1} mergeable + the no-condition loot table +
//! the death sound; the /kill negative drops ZERO orbs BUT STILL drops
//! loot — the witch-table contrast vs the hoglin's killed_by_player
//! gate), and the fire-branch drink (NoAI burning witch — the isOnFire()
//! leg: the drink-stack potion id is bounded {11, 24}; the self-effect
//! APPLICATION is the oracle gap).
//! Status: AWAITING VALIDATION (every case). U4 UNMASK (2026-12-20, base
//! `366a5ec`): the witch IS rostered (39 kinds — `replication/mobs.rs`
//! :77-80/:192) — the uniform D1 summon mask is STALE/RETIRED; the rows
//! run real assertions (W1 green parity; W2/W3/W5 defect reds MISSING;
//! W4/W6 RE-MASKED via the precise setup helpers in the support — U2
//! ruling: setup-blocked rows are MASK territory).
//!
//! All expectations come from `unz/net/minecraft/world/entity/monster/
//! Witch.java`, `world/entity/raid/Raider.java`, `world/entity/monster/
//! {Monster,PatrollingMonster}.java`, `world/entity/{Mob,LivingEntity,
//! Entity,ExperienceOrb}.java`, `world/entity/ai/goal/RangedAttackGoal
//! .java`, `world/entity/ai/goal/target/{NearestAttackableTargetGoal,
//! NearestAttackableWitchTargetGoal,HurtByTargetGoal,TargetGoal}.java`,
//! `world/entity/projectile/{Projectile,ThrowableProjectile}.java` +
//! `throwableitemprojectile/{AbstractThrownPotion,ThrownSplashPotion,
//! ThrowableItemProjectile}.java`, `world/item/{Items,Item,ItemStack}.java`
//! + `item/alchemy/Potions.java` + `item/component/{Consumable,
//! Consumables}.java`, `server/commands/{SummonCommand,DamageCommand,
//! KillCommand}.java`, `server/level/ServerEntity.java`,
//! `sounds/{SoundEvent,SoundEvents}.java`, `network/syncher/
//! SynchedEntityData.java` and the loot/tag data under `unz/data/`;
//! citations inline and in the support header.

use super::edge_spawn_support::summon;
use super::edge_tax_monsters_witch_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, Component, MetaValue};
use crate::vanilla_likeness::harness::{Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const OP: &str = "TaxWt";

dual!(
    sc_witch_wire_pairing_health26_using_item_17_ends_at_17 /
    stock_witch_wire_pairing_health26_using_item_17_ends_at_17 =>
        witch_wire_pairing_health26_using_item_17_ends_at_17();
    sc_witch_heal_drink_cycle_using_item_32_sound_equipment /
    stock_witch_heal_drink_cycle_using_item_32_sound_equipment =>
        witch_heal_drink_cycle_using_item_32_sound_equipment();
    sc_witch_splash_throw_poison_close_add_entity_sound_item /
    stock_witch_splash_throw_poison_close_add_entity_sound_item =>
        witch_splash_throw_poison_close_add_entity_sound_item();
    sc_witch_retaliation_raider_ignore_non_raider_arms_throw /
    stock_witch_retaliation_raider_ignore_non_raider_arms_throw =>
        witch_retaliation_raider_ignore_non_raider_arms_throw();
    sc_witch_kill_matrix_xp5_loot_kill_negative_still_drops /
    stock_witch_kill_matrix_xp5_loot_kill_negative_still_drops =>
        witch_kill_matrix_xp5_loot_kill_negative_still_drops();
    sc_witch_fire_branch_drink_noai_oracle_gap /
    stock_witch_fire_branch_drink_noai_oracle_gap =>
        witch_fire_branch_drink_noai_oracle_gap();
);

// ---------------------------------------------------------------------------
// Local helpers (area-local — the hoglin pattern; the shared chain is NOT
// widened). The support module carries the constants + readers; this section
// holds the scenario-local attribution helpers.
// ---------------------------------------------------------------------------

/// Nearest-cell attribution for a sound row: the cell of `cells` minimizing
/// the squared distance to the row's truncated wire position (the hoglin
/// `nearest_cell_sound` pattern — the witch walks toward its target, so a
/// static ±1 band is too tight for the movement scenarios).
fn nearest_cell_sound(ev: &[Event], name: &str, cells: &[[f64; 3]]) -> Vec<(u64, usize, f32, f32)> {
    let want = vanilla::sound(name);
    let mut out = Vec::new();
    for e in ev {
        if let Cb::Sound {
            sound,
            pos,
            volume,
            pitch,
            ..
        } = &e.pkt
            && *sound == want
        {
            let base: [f64; 3] = [
                pos[0] as f64 / 8.0,
                pos[1] as f64 / 8.0,
                pos[2] as f64 / 8.0,
            ];
            let (best_i, _best_d) = cells
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let d = (c[0] - base[0]).powi(2)
                        + (c[1] - base[1]).powi(2)
                        + (c[2] - base[2]).powi(2);
                    (i, d)
                })
                .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
                .expect("cells non-empty");
            out.push((e.tick, best_i, *volume, *pitch));
        }
    }
    out
}

/// The first (tick, bool) using-item TRUE row for `id`, if any.
fn first_using_true(ev: &[Event], id: i32) -> Option<(u64, bool)> {
    using_item_rows(ev, id).into_iter().find(|(_, b)| *b)
}

/// Paired `Cb::Equipment { id, slots }` entries WITH their arrival tick
/// ((tick, slot, stack)) — the W2 T+1 diff-timing assertion needs the tick
/// (the support's `equipment_for` drops it).
fn equipment_rows(
    ev: &[Event],
    entity_id: i32,
) -> Vec<(u64, u8, crate::vanilla_likeness::harness::packets::Stack)> {
    use crate::vanilla_likeness::harness::packets::Cb;
    let mut out = Vec::new();
    for e in ev {
        if let Cb::Equipment { id, slots } = &e.pkt
            && *id == entity_id
        {
            for (slot, st) in slots.iter() {
                out.push((e.tick, *slot, st.clone()));
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// W1 — wire pairing: fresh witch {9} = 26.0 EXACTLY; the accessor space
// ends at 17 (the Raider-16 / Witch-17 false defaults never sync).
// ---------------------------------------------------------------------------

/// VANILLA: `Witch.defineSynchedData :80-83` defines `DATA_USING_ITEM`
/// (wire 17, `Witch.java:53`) after `Raider.IS_CELEBRATING` (wire 16,
/// `Raider.java:48,73-76`); `PathfinderMob`/`Monster`/`PatrollingMonster` define
/// NOTHING (whole-file `defineId` greps 2026-12-17) → the chain is Entity
/// 0-7, LivingEntity 8-14 (HEALTH **9**), Mob 15, Raider 16, Witch 17. The
/// spawn pairing bundle syncs ONLY NON-DEFAULT values
/// (`ServerEntity.java:97,415` → `SynchedEntityData.getNonDefaultValues
/// :103-115`): a fresh witch's health 26.0 (`Witch.createAttributes
/// :108-110`) ≠ the SYNCHED default 1.0F (`LivingEntity.java:331`; the
/// 20.0 is the ATTRIBUTE default, a different namespace) → non-default; the flags 8/15,
/// celebrating 16 and using-item 17 all sit at their false/zero defaults →
/// NEVER synced. MAX_HEALTH 26 is deduped as an attribute
/// (`attr_base_rows.rs:14525`); here 26.0 is the PAIRING wire value.
/// PATH: op 5 blocks east (tracking); `/summon minecraft:witch <cell>
/// {PersistenceRequired:1b}` (the mark PRECEDES the summon — the pairing
/// EntityData lands in the same tracking flush as the AddEntity, the hoglin
/// H5 pattern). EXPECT: the witch's synced-index SET == {9} EXACTLY; wire 9
/// == 26.0 (f32); NO index ≥ 18 EVER (the accessor space ends at 17);
/// indices 16/17 ABSENT in the bundle. WHY: 26.0 is the only non-default
/// accessor; the false defaults are filtered by getNonDefaultValues.
/// DETECTS: a wrong chain (16/17 misplaced), a pairing bundle that synced
/// the false defaults (the getNonDefaultValues regression), an out-of-chain
/// index ≥ 18, a wrong max health. LIMITS: the using-item TRUE row is the
/// W2/W6 subject (a fresh witch never drinks in this window); attribute
/// VALUES are deduped.
async fn witch_wire_pairing_health26_using_item_17_ends_at_17(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_PAIR).await;
    let m0 = a.mark();
    let w = summon(b, &a, "witch", WITCH_CELL, "{PersistenceRequired:1b}").await;
    let ev = await_event(b, &a, m0, 6, "the witch pairing bundle", |ev| {
        added(ev, witch_kind()).len() >= 1
    })
    .await;
    let set = uniq_indices(&ev, w.id);
    assert_eq!(
        set,
        vec![IDX_HEALTH],
        "vanilla: the fresh witch pairing set == {{9}} EXACTLY — the Raider-16 / \
         Witch-17 false defaults never sync (SynchedEntityData.getNonDefaultValues \
         :103-115; Witch.java:53,80-83 + Raider.java:48,73-76): {set:?}\n{}",
        fmt_events(&ev)
    );
    let hp = paired_meta(&ev, w.id, IDX_HEALTH);
    assert!(
        matches!(hp, Some(MetaValue::Float(f)) if (f - WITCH_MAX_HEALTH).abs() < 1e-6),
        "vanilla: wire 9 == 26.0 (Witch.createAttributes :108-110): {hp:?}"
    );
    // The accessor space ENDS at 17: no index ≥ 18 may EVER appear, and
    // the two family accessors (16 celebrating / 17 using-item) are absent
    // at their false defaults.
    let all = synced_indices(&ev, w.id);
    assert!(
        all.iter().all(|i| *i <= IDX_WITCH_USING_ITEM),
        "vanilla: NO wire index ≥ 18 on a witch (the accessor space ends at \
         Witch.DATA_USING_ITEM = 17): {all:?}"
    );
    assert!(
        !all.contains(&IDX_RAIDER_CELEBRATING) && !all.contains(&IDX_WITCH_USING_ITEM),
        "vanilla: the false-default accessors 16/17 are ABSENT from the bundle: \
         {all:?}"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// W2 — heal-drink cycle: the using-item 17 true→false pair exactly 32t
// apart + the WITCH_DRINK sound + the main-hand POTION equipment.
// ---------------------------------------------------------------------------

/// VANILLA: `Witch.aiStep :138-158` — the heal branch
/// (`:144-145`: `random.nextFloat() < 0.05 && getHealth() < getMaxHealth()`
/// → HEALING) is the SOLE eligible branch here: the op damaged the witch
/// (health 21 < 26), the op is 8 blocks away (branch 4 swiftness needs
/// `distanceToSqr > 121` → 64 ≤ 121 blocked; branches 1-2 need water/fire —
/// absent). On the pick (`:150-158`): main-hand = a POTION item
/// (`PotionContents.createItemStack :151`), `usingTime = getUseDuration`
/// = 32 (`Consumable.consumeTicks (int)(1.6×20) = 32`; `Items.java:1571`
/// DEFAULT_DRINK 1.6s), `setUsingItem(true)` (`:153` — wire 17 TRUE) +
/// `playSound(WITCH_DRINK, 1.0F, 0.8F+rand×0.4F)` (`:155` — pitch band
/// (0.8, 1.2)). Completion exactly 33 ticks later: `usingTime = 32` is set
/// at T0 (`:152`); the start tick skips the `<= 0` check (the drinking
/// branch ran false then); the FIRST post-decrement check runs at T0+1
/// seeing 32, and `usingTime-- <= 0` passes when the checked value is 0 →
/// T0+33: `setUsingItem(false)` (`:124` —
/// wire 17 FALSE; the UPDATE path syncs the dirty →default value) +
/// main-hand emptied (`:127`). The witch's OWN healing effect is an
/// ORACLE GAP (no wire row — `LivingEntity.onEffectAdded :1120-1127` sends
/// UpdateMobEffect only to player passengers).
/// PATH: op 8 blocks east (auto-target ≤ 16, drink-sound ≤ 16, dist ≤ 11
/// → branch 4 blocked); `/damage <witch> 5 generic by @s` (health 21 < 26;
/// arms the hurt-by target — same op); observe ≤ 400t (the heal roll is
/// 5%/tick — miss 0.95^400 ≈ 1.23e-9, the blaze derived-window precedent).
/// EXPECT: a wire-17 TRUE row at tick T; a WITCH_DRINK sound ×≥1 (vol 1.0,
/// pitch (0.8, 1.2)) at ~T; a MAINHAND(0) POTION equipment row at EXACTLY
/// T+1 (the per-tick `detectEquipmentUpdates` diff — `LivingEntity.java
/// :2943` runs BEFORE `aiStep` `:2954`, so an aiStep-T change diffs at
/// T+1) carrying the HEALING potion id 24 (PotionIds.java:33 — the sole
/// eligible branch pins the TYPE); a wire-17 FALSE row at EXACTLY T+33
/// (the drink countdown: 32 decrements start at T+1, the check passes at
/// T+33). WHY: 32 = (int)(1.6×20) decrements; the gap 33 =
/// DRINK_USE_DURATION + 1 (the start tick does not decrement). DETECTS: a
/// missing drink, a wrong duration (≠ 32/33), a missing sound / equipment,
/// a WRONG drink TYPE (a swiftness/water-breathing drink fails the id
/// 24), a using-item flag that never clears. LIMITS: the dist² ≤ 121
/// sole-branch argument is GOAL-PRECEDENCE-dependent — `RangedAttackGoal`
/// (`Witch.java:70`) is added at priority 2 BEFORE
/// `WaterAvoidingRandomStrollGoal` (`:71`, also priority 2 → loses the
/// tie while a target exists) and stops moving at `dist² ≤ attackRadius²
/// 100 && seeTime ≥ 5` (`RangedAttackGoal.java:84`) → the witch CONVERGES
/// to ≤ 10 blocks, keeping branch 4 blocked; the witch ALSO throws
/// at the op in the window (RangedAttackGoal — the splash rows are
/// tolerated, the drink rows are asserted); the self-effect APPLICATION is
/// unobservable (the drink-stack id pins the TYPE).
async fn witch_heal_drink_cycle_using_item_32_sound_equipment(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_DRINK).await;
    // The CustomName disambiguates the `/damage` selector (one witch, but
    // the name form is the hoglin-proven disambiguation).
    let w = summon(
        b,
        &a,
        "witch",
        WITCH_CELL,
        "{PersistenceRequired:1b,CustomName:\"Wd\"}",
    )
    .await;
    let m0 = a.mark();
    cmd(
        b,
        &a,
        &damage_by_name(OP, "Wd", 5.0),
        "commands.damage.success",
    )
    .await;
    let ev = await_event(
        b,
        &a,
        m0,
        W2_WINDOW,
        "the witch's heal-drink using-item TRUE row",
        |ev| first_using_true(ev, w.id).is_some(),
    )
    .await;
    let (t_on, on) = first_using_true(&ev, w.id).expect("the TRUE row");
    assert!(on, "vanilla: the using-item row is TRUE at the drink start");
    // The equipment diff is PER-TICK (`detectEquipmentUpdates` —
    // `LivingEntity.java:2943,3093-3099` → `:3192-3194`
    // sendToTrackingPlayers) and the completion FALSE row lands at T+33 —
    // BOTH arrive after the first TRUE row, so a SECOND await extends the
    // window past them before the assertions read the full stream.
    let ev = await_event(
        b,
        &a,
        m0,
        W2_WINDOW + DRINK_COMPLETE_GAP + 2,
        "the drink completion FALSE row",
        |ev| {
            using_item_rows(ev, w.id)
                .iter()
                .any(|(t, f)| !*f && *t >= t_on)
        },
    )
    .await;
    // The drink sound (vol 1.0, adult... witch pitch band (0.8, 1.2)).
    let snd = sounds_named(&ev, "entity.witch.drink");
    assert!(
        !snd.is_empty(),
        "vanilla: entity.witch.drink must sound on the drink (Witch.java:155):\n{}",
        fmt_events(&ev)
    );
    for (_, pkt) in &snd {
        if let Cb::Sound { volume, pitch, .. } = pkt {
            assert!(
                (*volume - 1.0).abs() < 1e-6 && *pitch > 0.8 && *pitch < 1.2,
                "vanilla: the drink sound is vol 1.0, pitch (0.8, 1.2) (Witch.java:155): \
                 v={volume} p={pitch}"
            );
        }
    }
    // The main-hand POTION equipment row at EXACTLY T+1 (the
    // `detectEquipmentUpdates` diff runs BEFORE `aiStep` — `LivingEntity
    // .java:2943` vs `:2954` — so the aiStep-T setItemSlot diffs at T+1)
    // and carries the HEALING potion id 24 (the heal branch is the SOLE
    // eligible branch — no water, no fire, dist² 64 ≤ 121 blocks branch 4,
    // health 21 < 26 → HEALING deterministic; PotionIds.java:33 = the 25th
    // contiguous registration from WATER 0 at :9 → id 24). A swiftness
    // (13) / water-breathing (22) drink would fail here.
    let eq = equipment_rows(&ev, w.id);
    let pot = eq
        .iter()
        .find(|(_, slot, st)| *slot == 0 && st.name() == "potion");
    let (t_eq, _, st) = pot.unwrap_or_else(|| {
        panic!(
            "vanilla: the witch holds a POTION in the MAINHAND while \
             drinking (Witch.java:151): {eq:?}\n{}",
            fmt_events(&ev)
        )
    });
    assert_eq!(
        *t_eq,
        t_on + 1,
        "vanilla: the equipment diff lands at EXACTLY T+1 — \
         detectEquipmentUpdates (LivingEntity.java:2943) runs BEFORE \
         aiStep (:2954), so the aiStep-T setItemSlot diffs at T+1: \
         rows={eq:?}"
    );
    let potion_id = st.components.iter().find_map(|(_, c)| match c {
        Component::Potion { potion, .. } => *potion,
        _ => None,
    });
    assert_eq!(
        potion_id,
        Some(24),
        "vanilla: the drink stack carries the HEALING potion id 24 — \
         PotionIds.java:33 (the 25th contiguous registration from WATER 0 \
         at :9 → id 24); the heal branch (:144-145) is the SOLE eligible \
         branch (no water, no fire, dist² 64 ≤ 121 blocks branch 4, \
         health 21 < 26) → HEALING deterministic; a swiftness(13) / \
         water-breathing(22) drink fails here: components={:?}",
        st.components
    );
    // The completion: wire-17 FALSE at EXACTLY T+33 (the UPDATE path
    // syncs the dirty →default value; the start tick does not decrement).
    let off = using_item_rows(&ev, w.id)
        .into_iter()
        .find(|(t, b)| !*b && *t >= t_on);
    assert!(
        off.is_some_and(|(t, _)| t == t_on + DRINK_COMPLETE_GAP),
        "vanilla: the using-item clears at EXACTLY T+{DRINK_COMPLETE_GAP} \
         (usingTime=32 set at T0; the first `usingTime-- <= 0` check runs at \
         T0+1 seeing 32; the check passes at T0+33 — Witch.java:123,152; \
         Consumable.consumeTicks 32): rows={:?}",
        using_item_rows(&ev, w.id)
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// W3 — splash throw at the close-geometry player: the POISON branch
// (AddEntity of splash_potion + the WITCH_THROW sound + the wire-8 item
// stack carrying a real potion_contents).
// ---------------------------------------------------------------------------

/// VANILLA: `Witch.performRangedAttack :205-244` — the op is a PLAYER (not
/// a Raider, `:214`), at horizontal dist 6 < 8 (`:221` slowness gate) with
/// health 20 ≥ 8 and no poison → the POISON branch (`:224-225`). The
/// throw: `spawnProjectileUsingShoot(ThrownSplashPotion::new, …, xd,
/// yd + dist×0.2, zd, 0.75F (dist > 2), uncertainty 8.0F)` (`:236,247-249`)
/// → a `splash_potion` AddEntity near the witch; `playSound(WITCH_THROW,
/// 1.0F, 0.8F+rand×0.4F)` (`:240` — pitch (0.8, 1.2)). The projectile's
/// `DATA_ITEM_STACK` (`ThrowableItemProjectile.java:19`) is wire 8 in its
/// pairing bundle (non-default) and carries a `potion_contents` component
/// with the POISON registry id 28 (the harness `effects` field counts
/// CUSTOM effects — 0 for a stock potion; the registry id is the
/// observable). The flight is RNG
/// (uncertainty 8.0) → NO direction/landing assertion; 26.3 applies the
/// splash effects DIRECTLY on landing (NO AreaEffectCloud —
/// `ThrownSplashPotion.onHitAsPotion :24-77`), and those effects are an
/// ORACLE GAP (no wire row).
/// PATH: op 6 blocks east (auto-target ≤ 16; dist 6 < 8 → poison; within
/// the 16 throw-sound range); the target is acquired at ~10%/tick
/// (`NearestAttackableTargetGoal.java:44-50`), the FIRST throw at GOAL-TICK
/// 61 (`RangedAttackGoal.java:88-103`) → window 160t. EXPECT: ≥1
/// `splash_potion` AddEntity within ~3 blocks of the witch; ≥1 WITCH_THROW
/// sound (vol 1.0, pitch (0.8, 1.2)); the splash's wire-8 stack is a
/// `splash_potion` item carrying a `potion_contents` component with the
/// POISON registry id 28 (PotionIds.java registration-order derivation —
/// WATER 0 (:9) contiguous through POISON 29th (:37)). WHY: the poison
/// branch is the deterministic selection at dist < 8 + health ≥ 8; the id
/// pins the branch (poison, not slowness/harming/weakness). DETECTS: a witch
/// that never throws, a wrong potion (no contents / wrong id), a missing
/// throw sound, a splash entity that is not a splash_potion. LIMITS: the
/// harness's `effects` field counts CUSTOM effects (0 for a stock potion —
/// not asserted); the flight/landing is RNG; the area effect is
/// unobservable.
async fn witch_splash_throw_poison_close_add_entity_sound_item(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_THROW).await;
    let w = summon(b, &a, "witch", WITCH_CELL, "{PersistenceRequired:1b}").await;
    let m0 = a.mark();
    let ev = await_event(b, &a, m0, 160, "the witch's first splash throw", |ev| {
        !splash_near(ev, WITCH_CELL, 3.0).is_empty()
    })
    .await;
    let splashes = splash_near(&ev, WITCH_CELL, 3.0);
    assert!(
        !splashes.is_empty(),
        "vanilla: a splash_potion must be thrown at the close player \
         (Witch.java:236; POISON branch :224-225 at dist 6 < 8):\n{}",
        fmt_events(&ev)
    );
    // The throw sound (vol 1.0, pitch (0.8, 1.2)).
    let snd = sounds_named(&ev, "entity.witch.throw");
    assert!(
        !snd.is_empty(),
        "vanilla: entity.witch.throw must sound on the throw (Witch.java:240):\n{}",
        fmt_events(&ev)
    );
    for (_, pkt) in &snd {
        if let Cb::Sound { volume, pitch, .. } = pkt {
            assert!(
                (*volume - 1.0).abs() < 1e-6 && *pitch > 0.8 && *pitch < 1.2,
                "vanilla: the throw sound is vol 1.0, pitch (0.8, 1.2) (Witch.java:240): \
                 v={volume} p={pitch}"
            );
        }
    }
    // The projectile's wire-8 item stack carries a real potion_contents.
    let (_t, sid) = splashes[0];
    let stack = paired_meta(&ev, sid, IDX_SPLASH_ITEM_STACK);
    match stack {
        Some(MetaValue::Stack(st)) => {
            assert_eq!(
                st.name(),
                "splash_potion",
                "vanilla: the thrown projectile is a splash_potion item: {}",
                st.name()
            );
            // The harness decodes potion_contents directly into
            // Component::Potion { potion, color, effects, name }; `effects`
            // counts CUSTOM effects (0 for a stock potion). The load-bearing
            // field is the potion registry id: POISON.
            let potion_id = st.components.iter().find_map(|(_, c)| match c {
                Component::Potion { potion, .. } => *potion,
                _ => None,
            });
            assert_eq!(
                potion_id,
                Some(28),
                "vanilla: the thrown splash carries potion_contents with the \
                 POISON registry id 28 — PotionIds.java registration order: \
                 WATER is the 1st registration (:9, id 0) and POISON the 29th \
                 contiguous one (:37) → id 28; the POISON branch (:224-225) \
                 is the deterministic selection at dist 6 < 8 + health 20 \
                 ≥ 8; ThrowableItemProjectile.java:19 wire 8): \
                 components={:?}",
                st.components
            );
        }
        other => panic!(
            "vanilla: the splash projectile's wire-8 item stack must sync \
             (ThrowableItemProjectile.java:19): {other:?}\n{}",
            fmt_events(&ev)
        ),
    }
    let _ = w;
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// W4 — retaliation: a Raider attacker NEVER arms the witch; a non-Raider
// attacker DOES → it throws at the attacker (the HurtByTargetGoal
// ignore-list + arm branches made visible).
// ---------------------------------------------------------------------------

/// VANILLA: `Witch.registerGoals :74` — `HurtByTargetGoal(this,
/// Raider.class)`; the vararg is `ignoreDamageFromTheseTypes`
/// (`HurtByTargetGoal.java:31-38`): `canUse :35-62` (the timestamp guard
/// `:36-39`; the ignore-list loop `:43-56`) returns FALSE when
/// `lastHurtByMob` is assignable to `Raider` → a witch hurt by a PILLAGER
/// (a Raider) never arms it; hurt by a BLAZE (NOT a Raider) → `canAttack`
/// passes → `start :78-86` `setTarget(blaze)` → `RangedAttackGoal` throws
/// at the blaze. `lastHurtByMob` is set by `resolveMobResponsibleForDamage`
/// (`LivingEntity.java:1470-1478`). The op sits 21.4 blocks from BOTH
/// witches (BEYOND the 16 auto-target range — `Mob.java:175` FOLLOW_RANGE;
/// within the 128-block witch tracking + the splash's 4-chunk tracking) →
/// the hurt-by goal is the ONLY possible target source.
/// PATH: witch A "Wa" + NoAI pillager 1.5 blocks east; witch B "Wb" + NoAI
/// blaze 1.5 blocks east; step 5 ticks (the `canUse` timestamp guard —
/// `HurtByTargetGoal.java:39`: a same-tick summon+damage leaves
/// `lastHurtByMobTimestamp = tickCount = 0 == goal.timestamp` → canUse is
/// false forever); op 21.4 from both; `/damage Wa 1 by pillager` +
/// `/damage Wb 1 by blaze`; observe ≤ 160t (the heal-drink gate: the
/// damaged witch is ALSO heal-drink eligible — 0.05/tick branch 3; a drink
/// overlapping the FIRST throw attempt (~61 goal ticks after arming) GATES
/// it (`performRangedAttack :206`) but the goal still resets `attackTime =
/// 60` → the SECOND attempt lands ~121 goal ticks after arming; after the
/// heal the witch is at max health → no drink branch is eligible anymore →
/// the second attempt is clean; probe round-2 observed hp 25→26 at t73/t78
/// with NO splash in a 90t window). EXPECT: BOTH witches lose
/// health (the hits landed — anti-vacuity); NO splash within ~4 of A (the
/// Raider is ignored → no target → no throw); ≥1 splash within ~4 of B
/// (the non-Raider arms it → it throws at the blaze). WHY: A's silence is
/// the `Raider.class` ignore branch; B's throw proves the witch CAN throw
/// when armed (so A's absence is the ignore, not a dead witch). DETECTS:
/// a witch that retaliates against raiders, a witch that never retaliates,
/// a wrong arm branch. LIMITS: the hurt-by arming is observed via the
/// throw (no direct target wire row); the splash flight is RNG; the op is
/// beyond the 16 sound range (the hurt/throw sounds are NOT asserted —
/// the health rows + splash AddEntity are).
async fn witch_retaliation_raider_ignore_non_raider_arms_throw(b: &Backend) {
    require_pillager_surface(b, "W4 retaliation Raider-ignore");
    b.freeze().await;
    let a = op_player(b, OP, OP_W4).await;
    let wa = summon(
        b,
        &a,
        "witch",
        WITCH_A,
        "{PersistenceRequired:1b,CustomName:\"Wa\"}",
    )
    .await;
    let _pa = summon(b, &a, "pillager", PILLAGER_A, "{NoAI:1b}").await;
    let wb = summon(
        b,
        &a,
        "witch",
        WITCH_B,
        "{PersistenceRequired:1b,CustomName:\"Wb\"}",
    )
    .await;
    let _bb = summon(b, &a, "blaze", BLAZE_B, "{NoAI:1b}").await;
    // The timestamp guard (HurtByTargetGoal.canUse :39 `timestamp !=
    // this.timestamp` — the goal's `timestamp` field is 0): a same-tick
    // summon+damage would leave `lastHurtByMobTimestamp = tickCount = 0`
    // → the guard is false forever. Step 5 ticks so the witches' tickCount
    // is ≥ 1 when the damage lands (round-2 diagnosis: both witches took
    // the hit — hp 25.0 — yet NEVER armed: no splash in 160t).
    steps(b, 5).await;
    let m0 = a.mark();
    cmd(
        b,
        &a,
        "damage @e[name=Wa,limit=1] 1 minecraft:player_attack by @e[type=minecraft:pillager,limit=1]",
        "commands.damage.success",
    )
    .await;
    cmd(
        b,
        &a,
        "damage @e[name=Wb,limit=1] 1 minecraft:player_attack by @e[type=minecraft:blaze,limit=1]",
        "commands.damage.success",
    )
    .await;
    // Window 160 (probe round-2 diagnosis): the damaged witch is ALSO
    // heal-drink eligible (0.05/tick branch 3 — the probe observed both
    // witches drink, hp 25→26 at t73/t78). A drink overlapping the FIRST
    // throw attempt (~61 goal ticks after arming) GATES it
    // (`performRangedAttack :206` returns) but the goal still resets
    // `attackTime = 60` → the SECOND attempt lands ~121 goal ticks after
    // arming. After the heal the witch is at max health → NO drink branch
    // is eligible anymore (no fire/water; the blaze attacker is ≤ 11 blocks
    // → branch 4 blocked) → the second attempt is clean. 160 covers both.
    await_event(b, &a, m0, 160, "witch B's retaliation throw", |ev| {
        !splash_near(ev, WITCH_B, 4.0).is_empty()
    })
    .await;
    let all = a.events_since(m0);
    // Anti-vacuity: both hits landed (health rows dropped below 26).
    let ha = health_rows(&all, wa.id);
    let hb = health_rows(&all, wb.id);
    assert!(
        ha.iter().any(|(_, f)| *f < WITCH_MAX_HEALTH),
        "vanilla: witch A was hurt (the pillager hit landed — anti-vacuity for \
         the ignore negative): {ha:?}"
    );
    assert!(
        hb.iter().any(|(_, f)| *f < WITCH_MAX_HEALTH),
        "vanilla: witch B was hurt (the blaze hit landed): {hb:?}"
    );
    // A (Raider attacker) NEVER throws; B (non-Raider) DOES.
    let splash_a = splash_near(&all, WITCH_A, 4.0);
    assert!(
        splash_a.is_empty(),
        "vanilla: a witch hurt by a RAIDER never arms (HurtByTargetGoal.java:31-38,43-56 \
         — the Raider.class ignore list; Witch.java:74) → NO splash near A: {splash_a:?}\n{}",
        fmt_events(&all)
    );
    let splash_b = splash_near(&all, WITCH_B, 4.0);
    assert!(
        !splash_b.is_empty(),
        "vanilla: a witch hurt by a NON-Raider arms it (HurtByTargetGoal.start :78-86 \
         → setTarget → RangedAttackGoal throw) → a splash near B: {splash_b:?}\n{}",
        fmt_events(&all)
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// W5 — kill matrix: XP 5 → {3,1,1} mergeable + the no-condition loot
// table + the death sound; the /kill negative drops ZERO orbs BUT STILL
// drops loot (the witch-table contrast vs the hoglin killed_by_player).
// ---------------------------------------------------------------------------

/// VANILLA: the witch extends `Raider → PatrollingMonster → Monster`
/// (`Monster.java:32-35` xpReward 5; no Witch override) →
/// `Mob.getBaseExperienceReward :346-365` (empty hands → EXACTLY 5);
/// `Monster.shouldDropExperience :118-121` TRUE; the orb split is the
/// FIBONACCI ladder `ExperienceOrb.getExperienceValue :357-359` → 5 →
/// [3,1,1] mergeable, with the 1/40 `tryMergeToExisting :222-235`
/// absorption (hoglin trap #30: sum 5 ⟺ [3,1,1]; sum 4 ⟺ [3,1]). The
/// lethal branch `LivingEntity.java:1329-1334` plays `getDeathSound` =
/// WITCH_DEATH (`Witch.java:97-100`). Loot (`witch.json` — header
/// derivation): pool 1 rolls 1-3 over the six entries (each 0-2 +
/// looting; stick weight 2) + pool 2 redstone 4-8; **NO conditions** →
/// `dropAllDeathLoot :1649-1658` drops on ANY death INCLUDING `/kill`
/// (the `playerKilled` flag is passed but the table has no
/// `killed_by_player` condition — the hoglin-table contrast). The `/kill`
/// XP gate `dropExperience :1663-1667` fails (no killer →
/// `lastHurtByPlayerMemoryTime == 0`) → ZERO orbs, but the loot still
/// drops.
/// PATH: K1 "Wk1" + K2 "Wk2" 5 blocks apart; observer 5/7.1 blocks
/// (≤ 16 of both — the death sounds); `/damage Wk1 100 by @s` (player
/// kill) then `/kill Wk2`; hoglin H7 spacing + the 20t settle between the
/// mergeable tails (trap #25). EXPECT: K1 — orbs count ∈ {2,3} with the
/// sum-5/sum-4 law, values {3,1}; death sound ×1 nearest K1; removed
/// ≤30t; loot stacks ⊆ the seven names with the per-item ranges +
/// redstone 4-8; K2 — removed, ZERO orbs, BUT ≥1 loot stack (the
/// no-condition table). WHY: the /kill loot drop is the distinguishing
/// row vs the hoglin (whose table carries killed_by_player). DETECTS: a
/// wrong XP total, a missing loot pool, orbs on a /kill'd witch, a loot
/// table that gated on the killer. LIMITS: the loot TABLE inventory rows
/// are deduped (`edge_loot2_rows.rs:4054`); orb positions + loot draws
/// are RNG (ranges only); the attribute rows are deduped.
async fn witch_kill_matrix_xp5_loot_kill_negative_still_drops(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_KILL).await;
    let k1 = summon(
        b,
        &a,
        "witch",
        WITCH_K1,
        "{PersistenceRequired:1b,CustomName:\"Wk1\"}",
    )
    .await;
    let k2 = summon(
        b,
        &a,
        "witch",
        WITCH_K2,
        "{PersistenceRequired:1b,CustomName:\"Wk2\"}",
    )
    .await;
    // --- K1: the player kill — XP 5 → {3,1,1} mergeable + loot + death.
    let m0 = a.mark();
    cmd(
        b,
        &a,
        &damage_by_name(OP, "Wk1", 100.0),
        "commands.damage.success",
    )
    .await;
    let ev = await_event(b, &a, m0, 10, "witch K1 dies (first orb)", |ev| {
        !orbs(ev).is_empty()
    })
    .await;
    let o = orbs(&ev);
    assert!(
        (2..=3).contains(&o.len()),
        "vanilla: XP 5 → [3,1,1] with the 1/40 mergeable tail → 2 or 3 orbs \
         (ExperienceOrb.java:357-359,222-235; Monster.java:34): {o:?}"
    );
    let mut vals: Vec<i32> = o.iter().map(|(_, _, v)| *v).collect();
    vals.sort_unstable();
    let sum: i32 = vals.iter().sum();
    assert!(
        sum == 5 || (sum == 4 && vals == vec![1, 3]),
        "vanilla: XP 5 → [3,1,1], or [3,1] when vanilla's 1/40 merge absorbed one \
         [1] (hoglin trap #30): {vals:?}"
    );
    assert!(
        vals.iter().all(|v| *v == 3 || *v == 1),
        "vanilla: Fibonacci ladder values (≥3→3, else 1): {vals:?}"
    );
    let death = nearest_cell_sound(&ev, "entity.witch.death", &[WITCH_K1, WITCH_K2]);
    assert_eq!(
        death.len(),
        1,
        "vanilla: one K1 death sound (lethal branch)"
    );
    assert_eq!(
        death[0].1, 0,
        "vanilla: the death sound is nearest K1's cell: {death:?}"
    );
    assert!(
        (death[0].3 > 0.8 && death[0].3 < 1.2) && (death[0].2 - 1.0).abs() < 1e-6,
        "vanilla: the witch death-sound band (vol 1.0, pitch (0.8,1.2)): {:?}/{:?}",
        death[0].2,
        death[0].3
    );
    let _rem = await_event(b, &a, m0, 30, "witch K1 is removed", |ev| {
        removed_at(ev, k1.id).is_some()
    })
    .await;
    let ev_all = a.events_since(m0);
    let items = added(&ev_all, item_kind());
    let mut saw_redstone = false;
    for (t, id, _, _) in &items {
        if let Some(MetaValue::Stack(st)) = paired_meta(&ev_all, *id, 8) {
            let name = st.name();
            assert!(
                WITCH_LOOT_NAMES.contains(&name),
                "vanilla: only the witch.json pools may drop (got {name}): tick {t}"
            );
            if name == "redstone" {
                saw_redstone = true;
                assert!(
                    (4..=8).contains(&st.count),
                    "vanilla: redstone uniform 4-8 (witch.json pool 2): {}",
                    st.count
                );
            } else {
                assert!(
                    (1..=2).contains(&st.count),
                    "vanilla: the pool-1 entries drop 0-2 (a count-0 stack drops no \
                     entity — observed {name} = {}): {}",
                    st.count,
                    name
                );
            }
        }
    }
    assert!(
        saw_redstone,
        "vanilla: pool 2 (redstone 4-8, rolls 1) ALWAYS drops (witch.json — no \
         condition): {items:?}"
    );
    // Settle K1's mergeable tail before the K2 window (hoglin trap #25).
    steps(b, 20).await;
    // --- K2: /kill — ZERO orbs BUT the loot STILL drops (no condition).
    let m1 = a.mark();
    cmd(
        b,
        &a,
        "kill @e[name=Wk2,limit=1]",
        "commands.kill.success.single",
    )
    .await;
    let _rem = await_event(b, &a, m1, 30, "witch K2 is removed", |ev| {
        removed_at(ev, k2.id).is_some()
    })
    .await;
    steps(b, 3).await;
    let ev2 = a.events_since(m1);
    assert!(
        orbs(&ev2).is_empty(),
        "vanilla: /kill has NO killer entity → lastHurtByPlayerMemoryTime == 0 → \
         the dropExperience gate fails (LivingEntity.java:1663-1667): {:?}",
        orbs(&ev2)
    );
    let items2 = added(&ev2, item_kind());
    let drops2: Vec<String> = items2
        .iter()
        .filter_map(|(_, id, _, _)| match paired_meta(&ev2, *id, 8) {
            Some(MetaValue::Stack(st)) => Some(st.name().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        !drops2.is_empty(),
        "vanilla: the witch loot table has NO killed_by_player condition \
         (witch.json — dropAllDeathLoot :1649-1658) → /kill STILL drops loot \
         (the hoglin-table contrast): {drops2:?}"
    );
    for (_, id, _, _) in &items2 {
        if let Some(MetaValue::Stack(st)) = paired_meta(&ev2, *id, 8) {
            assert!(
                WITCH_LOOT_NAMES.contains(&st.name()),
                "vanilla: /kill drops only witch.json entries (got {}): {}",
                st.name(),
                st.name()
            );
        }
    }
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// W6 — fire-branch drink (NoAI burning witch): the isOnFire() leg,
// observable-only (the self-effect is an oracle gap).
// ---------------------------------------------------------------------------

/// VANILLA: `Witch.aiStep :142-143` — the fire branch
/// (`random.nextFloat() < 0.15 && (isOnFire() || lastDamageSource.is
/// (IS_FIRE)) && !hasEffect(FIRE_RESISTANCE)` → FIRE_RESISTANCE). The
/// witch is summoned ON FIRE via `{Fire:200}` (TICKS — `Entity.java:2342`
/// `getShortOr("Fire", 0)`); the fire also damages it (base tick, NOT
/// NoAI-gated — hoglin trap #14) → health < max → the heal branch (`:144`)
/// is ALSO eligible → P(drink/tick) = 0.15 + 0.85×0.05 = 0.1925; the
/// drink TYPE (fire_resistance vs healing) is RNG, but the drink stack's
/// potion id is a BOUNDED observable ∈ {11 FIRE_RESISTANCE, 24 HEALING}
/// (PotionIds.java:20/:33). The NoAI witch runs the drink body (gated only by
/// `isAlive && !isClientSide` — `Witch.java:114`; NoAI gates `serverAiStep`
/// /goals — `LivingEntity.java:3261-3265`) and NEVER acquires a target →
/// NO throw contamination.
/// PATH: NoAI burning witch + op 8 blocks east (the drink-sound range; no
/// target → no throw); observe ≤ 250t (miss 0.8075^250 ≈ 6.1e-24). EXPECT:
/// a wire-17 TRUE row at T + a WITCH_DRINK sound (vol 1.0, pitch (0.8,
/// 1.2)) + a MAINHAND POTION row at ~T carrying a potion id ∈ {11, 24} +
/// the wire-17 FALSE row at T+33;
/// the witch's health drops below 26 in the window (the fire damage — the
/// positive evidence the fire fixture materialised). WHY: 0.1925/tick is
/// the derived per-tick probability; 32 = the drink duration. DETECTS: a
/// witch that never drinks on fire, a wrong duration, a missing sound /
/// equipment, a drink stack outside {11, 24}. LIMITS: the self-effect
/// APPLICATION is the ORACLE GAP (`LivingEntity.onEffectAdded :1120-1127`
/// — UpdateMobEffect only to player passengers); the branch CHOICE is
/// wire-observable through the drink stack's bounded id; the fire damage
/// amount is not asserted (only "below max").
async fn witch_fire_branch_drink_noai_oracle_gap(b: &Backend) {
    require_fire_fixture_surface(b, "W6 fire-branch drink");
    b.freeze().await;
    let a = op_player(b, OP, OP_FIRE).await;
    let w = summon(
        b,
        &a,
        "witch",
        WITCH_CELL,
        "{NoAI:1b,PersistenceRequired:1b,Fire:200}",
    )
    .await;
    let m0 = a.mark();
    let ev = await_event(
        b,
        &a,
        m0,
        W6_WINDOW,
        "the burning witch's fire-branch drink TRUE row",
        |ev| first_using_true(ev, w.id).is_some(),
    )
    .await;
    let (t_on, on) = first_using_true(&ev, w.id).expect("the TRUE row");
    assert!(on, "vanilla: the using-item row is TRUE at the drink start");
    // The equipment diff is PER-TICK (`detectEquipmentUpdates` —
    // `LivingEntity.java:2943,3093-3099` → `:3192-3194`
    // sendToTrackingPlayers) and the completion FALSE row lands at T+33 —
    // BOTH arrive after the first TRUE row, so a SECOND await extends the
    // window past them before the assertions read the full stream.
    let ev = await_event(
        b,
        &a,
        m0,
        W6_WINDOW + DRINK_COMPLETE_GAP + 2,
        "the fire-branch drink completion FALSE row",
        |ev| {
            using_item_rows(ev, w.id)
                .iter()
                .any(|(t, f)| !*f && *t >= t_on)
        },
    )
    .await;
    let snd = sounds_named(&ev, "entity.witch.drink");
    assert!(
        !snd.is_empty(),
        "vanilla: entity.witch.drink must sound on the fire-branch drink \
         (Witch.java:142-143,155):\n{}",
        fmt_events(&ev)
    );
    for (_, pkt) in &snd {
        if let Cb::Sound { volume, pitch, .. } = pkt {
            assert!(
                (*volume - 1.0).abs() < 1e-6 && *pitch > 0.8 && *pitch < 1.2,
                "vanilla: the drink sound is vol 1.0, pitch (0.8, 1.2): v={volume} p={pitch}"
            );
        }
    }
    // The drink stack's potion id is BOUNDED to the two eligible branches
    // (fire_resistance 11 / healing 24 — PotionIds.java:20/:33); the
    // branch CHOICE is wire-observable even though the effect
    // APPLICATION is not (the oracle gap is application-only).
    let eq = equipment_for(&ev, w.id);
    let pot = eq
        .iter()
        .find(|(slot, st)| *slot == 0 && st.name() == "potion");
    let potion_id = pot.and_then(|(_, st)| {
        st.components.iter().find_map(|(_, c)| match c {
            Component::Potion { potion, .. } => *potion,
            _ => None,
        })
    });
    assert!(
        matches!(potion_id, Some(11) | Some(24)),
        "vanilla: the fire-branch drink stack carries a potion id in \
         {{11 FIRE_RESISTANCE, 24 HEALING}} — the two eligible branches \
         (:142-143 fire, :144-145 heal; PotionIds.java:20/:33 — the \
         branch CHOICE is wire-observable, the effect APPLICATION is the \
         oracle gap): potion_id={potion_id:?} eq={eq:?}"
    );
    let off = using_item_rows(&ev, w.id)
        .into_iter()
        .find(|(t, b)| !*b && *t >= t_on);
    assert!(
        off.is_some_and(|(t, _)| t == t_on + DRINK_COMPLETE_GAP),
        "vanilla: the using-item clears at EXACTLY T+{DRINK_COMPLETE_GAP} \
         (usingTime=32 set at T0; the first `usingTime-- <= 0` check runs at \
         T0+1 seeing 32; it passes at T0+33 — Witch.java:123,152): \
         rows={:?}",
        using_item_rows(&ev, w.id)
    );
    // The positive evidence the fire fixture materialised: the witch took
    // fire damage (health below max) — the base-tick burn, not NoAI-gated.
    let all = a.events_since(m0);
    let hp = health_rows(&all, w.id);
    assert!(
        hp.iter().any(|(_, f)| *f < WITCH_MAX_HEALTH),
        "vanilla: the burning witch takes fire damage (health < 26 — the base-tick \
         burn; hoglin trap #14) → the fire branch was eligible: {hp:?}"
    );
    a.assert_healthy();
}
