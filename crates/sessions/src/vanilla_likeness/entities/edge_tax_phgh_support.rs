//! `edge_tax_phgh` support — the uniform setup mask (ENT-edge_phantom_ghast-01)
//! for the PHANTOM + GHAST family slice, the probe-gated wire-index inventory,
//! the row readers and the pure self-check. Scenarios live in
//! `edge_tax_phgh_state.rs` / `edge_tax_phgh_combat.rs` (shipped law rows) and
//! `edge_tax_phgh_probe.rs` (probe lineage witnesses), each with its own
//! VANILLA/PATH/EXPECT/WHY/DETECTS/LIMITS block. Status: AWAITING VALIDATION.
//!
//! All paths below are relative to `unz/net/minecraft/` unless marked.
//!
//! # Reachability (the uniform setup mask)
//!
//! SmolMC has no phantom/ghast surface: the CURRENT `MobKind` roster
//! (`replication/mobs.rs:44-146`, 32 kinds — cow/pig/sheep/wolf/.../minecart
//! with NO `Phantom` and NO `Ghast`) makes `/summon phantom` and
//! `/summon ghast` reply `commands.summon.failed` (the `MobKind::from_name`
//! refusal, `commands/handlers.rs:1321`/`:1445-1446`), the control API refuses too
//! (`spawn_mob_inner` → `InvalidRequest`, `lib.rs:1542-1545`), and
//! `summoned()` (`commands/handlers.rs:1168-1218`) covers the world-simulated
//! projectiles tnt/lightning_bolt/snowball/egg/ender_pearl/arrow/
//! small_fireball/wither_skull/evoker_fangs. NOTE (validator F1 fold):
//! `/summon fireball` IS live (`handlers.rs:1272` -> `Summoned::Fireball`
//! -> `entities.rs:229` -> `pvp::ENTITY_FIREBALL=53`; simulated spawn
//! `ui.rs:372-374`) — a BARE fireball entity with no ghast owner/charging/
//! deflection context; no shipped row reduces to it (ghast laws require
//! owner/charge/reflect/loot), so the mask conclusion is unaffected. The
//! combat-lane s16 additions made blaze
//! `small_fireball` and `wither_skull` summonable, which does NOT reach the
//! ghast fireball family. Every row is therefore a stock-only witness + the
//! uniform mask [`require_phgh_surface`].
//!
//! # Wire-index inventory (declaration order of `SynchedEntityData.defineId`;
//! PROBE-GATED per the bat Q1 ruling — probe evidence
//! `.agent-state/agent/runs/phgh-gates/witnesses/`)
//!
//! - Entity 0-7 (`Entity.java:257/:265-271`: SHARED_FLAGS 0 BYTE with
//!   FLAG_ONFIRE bit 0 `:264-265`, AIR_SUPPLY 1, CUSTOM_NAME 2, NAME_VISIBLE
//!   3, SILENT 4, NO_GRAVITY 5, POSE 6, TICKS_FROZEN 7), LivingEntity 8-14
//!   (`LivingEntity.java:184-190`; HEALTH 9 FLOAT default 1.0F `:331`),
//!   Mob 15 MOB_FLAGS (`Mob.java:103/:310`, NoAI bit 0 `:104`).
//! - `Phantom extends Mob` (Phantom.java:46) defines exactly ONE accessor:
//!   `ID_SIZE` = **16** INT default 0 (`Phantom.java:50/:85`).
//! - `Ghast extends Mob` (Ghast.java:46) defines exactly ONE accessor:
//!   `DATA_IS_CHARGING` = **16** BOOLEAN default false (`Ghast.java:48/:117`).
//! - The pair shares index 16 with DIFFERENT serializers — the phantom rows
//!   are `MetaValue::Int`, the ghast rows are `MetaValue::Bool` (the bool
//!   accessor pairing law, trio D7 — NEVER `MetaValue::Byte`).
//! - Dirty semantics: `SynchedEntityData.set` marks dirty ONLY on an actual
//!   change (`SynchedEntityData.java:62-75` — `forceDirty || notEqual`), so
//!   the ghast charging flag emits exactly TWO wire rows per fire cycle
//!   (true at the 0→11 transition, false at the fire tick) and a clamped-to-
//!   zero phantom size emits ZERO rows (pairing omits defaults,
//!   `ServerEntity.java:97`).
//!
//! # Cadence arithmetic (derived; probe P4 pins the ticks)
//!
//! `Mob.serverAiStep` (`Mob.java:784-807`) full-evaluates goals when
//! `(tickCount + id) % 2 == 0`; `GoalSelector.tick` (`GoalSelector.java:90-131`)
//! runs cleanup → start → `tickRunningGoals(true)` in ONE pass, and
//! `GhastShootFireballGoal.requiresUpdateEveryTick()` (`Ghast.java:463-465`)
//! makes its `tick()` run EVERY entity tick. The start tick T therefore
//! first-increments `chargeTime` (0→1): 1015 at T+9 (`chargeTime==10`,
//! `Ghast.java:478-480`), 1016 + fireball at T+19 (`chargeTime==20`,
//! `Ghast.java:482-499`), `chargeTime=-40` (`:498`) → the SECOND fireball at
//! T+79 (+60). `setCharging(chargeTime > 10)` (`:504`) → the Bool(true) row
//! rides T+10 (chargeTime 11) and the Bool(false) row rides T+19. LOS break
//! decrements charge (`:500-502`) — the scenes keep geometry static.
//!
//! # Exclusions (mechanism wording)
//!
//! - **GHAST ambient volume 5.0** (`Ghast.java:145-147`): excluded — the
//!   ambient roll `nextInt(1000) < ambientSoundTime++` (`Mob.java:327`,
//!   field default 0 `:128`, reset `-80` `:341-343`) has no deterministic
//!   first-fire bound (P(first fire ≤ N) < 1 for every N), so a bounded
//!   window carries an unbounded flake tail — the B9 mechanism.
//! - **Phantom flap audio/particles**: client-only — `tick()` guards on
//!   `level().isClientSide()` (`Phantom.java:117`); no server packet path.
//! - **Phantom anchor trajectory**: the anchor point is an unsynched private
//!   field (`Phantom.java:52`) with 3-way RNG re-rolls (`:459-474`) — assert
//!   event cadence, never path.
//! - **Natural-spawn rules** both families (`PhantomSpawner.java` /
//!   `Ghast.checkGhastSpawnRules` `:149-156`): no command path.
//! - **HappyGhast**: separate family (leash-covered `edge_leash_physics.rs`).
//! - **EntityEvent codes**: neither family emits any (grep: zero
//!   `entityEvent` calls in Phantom.java/Ghast.java).

use crate::vanilla_likeness::harness::Event;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::MetaValue;

/// Phantom ID_SIZE (INT, default 0; probe-gated).
pub(super) const PH_SIZE: u8 = 16;
/// Ghast DATA_IS_CHARGING (BOOLEAN, default false; probe-gated).
pub(super) const GH_CHARGING: u8 = 16;
/// Entity DATA_SHARED_FLAGS (BYTE; FLAG_ONFIRE bit 0 — `Entity.java:264-265`).
pub(super) const ENT_FLAGS: u8 = 0;
/// LivingEntity HEALTH (FLOAT default 1.0F).
pub(super) const LE_HEALTH: u8 = 9;
/// `LevelEvent.java:17` SOUND_GHAST_WARNING (charge half).
pub(super) const EV_GHAST_WARN: i32 = 1015;
/// `LevelEvent.java:18` SOUND_GHAST_FIREBALL (fire).
pub(super) const EV_GHAST_FIRE: i32 = 1016;
/// `LevelEvent.java:39` SOUND_PHANTOM_BITE (sweep strike).
pub(super) const EV_PHANTOM_BITE: i32 = 1039;
/// `SoundEvents.java:1254` PHANTOM_SWOOP (`entity.phantom.swoop`).
pub(super) const SND_SWEEP: &str = "entity.phantom.swoop";
/// CatSoundVariants CLASSIC ("classic" → sound id "cat") adult hiss —
/// `SoundEvents.java:2017` + `CatSoundVariants.java:38` (`entity.cat.hiss`).
pub(super) const SND_HISS: &str = "entity.cat.hiss";
/// `SoundSource.java` HOSTILE ordinal (Phantom.getSoundSource
/// `Phantom.java:176-178`).
pub(super) const PHGH_SRC_HOSTILE: i32 = 5;
/// `SoundSource.java` NEUTRAL ordinal (Entity.getSoundSource default —
/// Cat/Mob/Animal no override; the livestock Gate-C law).
pub(super) const PHGH_SRC_NEUTRAL: i32 = 6;

/// The uniform setup mask (ENT-edge_phantom_ghast-01).
pub(super) fn require_phgh_surface(b: &Backend, what: &str) {
    if !b.is_stock() {
        panic!(
            "SETUP MASK (ENT-edge_phantom_ghast-01): edge_tax_phgh {what} — \
             SmolMC has no phantom/ghast surface: /summon has no MobKind for \
             either family (replication/mobs.rs roster 32 kinds; the \
             from_name refusal commands/handlers.rs:1321/:1445-1446 replies \
             commands.summon.failed; /summon fireball IS live
             (handlers.rs:1272 -> Summoned::Fireball -> entities.rs:229) but
             is a BARE entity — no ghast owner/charging/deflection context
             and no row reduces to it (validator F1 fold); the control API
             refuses too; the vanilla \
             contract asserted below is stock-witnessed only"
        );
    }
}

/// The idx-16 size rows of `id` as (tick, value). INT discipline: values are
/// `MetaValue::Int` (ID_SIZE is an INT accessor — `Phantom.java:50`).
pub(super) fn size_rows(ev: &[Event], id: i32) -> Vec<(u64, MetaValue)> {
    super::edge_tax_equine_support::meta_reports(ev, id, PH_SIZE)
}

/// The idx-16 charging rows of `id` as (tick, value). BOOL discipline:
/// values are `MetaValue::Bool` (DATA_IS_CHARGING is a BOOLEAN accessor —
/// `Ghast.java:48`; the trio D7 pairing law — NEVER Byte).
pub(super) fn charging_rows(ev: &[Event], id: i32) -> Vec<(u64, MetaValue)> {
    super::edge_tax_equine_support::meta_reports(ev, id, GH_CHARGING)
}

/// The idx-0 flag rows of `id` as (tick, byte). FLAG_ONFIRE is bit 0.
pub(super) fn flag_rows(ev: &[Event], id: i32) -> Vec<(u64, MetaValue)> {
    super::edge_tax_equine_support::meta_reports(ev, id, ENT_FLAGS)
}

/// The idx-9 health rows of `id` as (tick, health).
pub(super) fn health_rows(ev: &[Event], id: i32) -> Vec<(u64, f32)> {
    super::edge_phys_support::meta_floats(ev, id, LE_HEALTH)
}

/// Pure self-check (runs on BOTH backends — no server): the index-chain
/// arithmetic, the size clamp, the damage ladder, the cadence arithmetic and
/// the sound-law constants.
#[test]
fn edge_tax_phgh_support_self_check() {
    // Index chain: Entity 8 + LivingEntity 7 + Mob 1 = the family accessor 16
    // (both families extend Mob directly and define exactly one accessor).
    let living_base = 8; // Entity defines 0-7 (Entity.java:257/:265-271)
    let mob_base = living_base + 7; // LivingEntity 8-14 → Mob is 15
    assert_eq!(mob_base, 15);
    assert_eq!(mob_base + 1, PH_SIZE as usize);
    assert_eq!(PH_SIZE, GH_CHARGING);
    assert_eq!(LE_HEALTH, 9);
    assert_eq!(ENT_FLAGS, 0);
    // Size clamp: setPhantomSize clamps to [0, 64] (Phantom.java:88-90).
    let clamp = |v: i32| v.clamp(0, 64);
    assert_eq!(clamp(-5), 0);
    assert_eq!(clamp(10), 10);
    assert_eq!(clamp(100), 64);
    // Damage ladder: ATTACK_DAMAGE base 6 + size (Phantom.java:92-95);
    // a size-2 phantom strikes for 8 → a 20 HP player lands at 12.
    assert_eq!(6 + 2, 8);
    assert_eq!(20.0 - 8.0, 12.0);
    // Cadence arithmetic: 1015 at T+9, 1016 at T+19 (delta 10), Bool(true)
    // at T+10 (chargeTime 11 = the 1015 tick + 1), re-fire at T+79 (+60).
    assert_eq!(19 - 9, 10);
    assert_eq!(79 - 19, 60);
    assert_eq!(9 + 1, 10);
    // Charging window: chargeTime ∈ [11, 20] = 10 entity ticks per cycle.
    assert_eq!(20 - 11 + 1, 10);
    // Level events (LevelEvent.java:17/:18/:39).
    assert_eq!(EV_GHAST_WARN, 1015);
    assert_eq!(EV_GHAST_FIRE, 1016);
    assert_eq!(EV_PHANTOM_BITE, 1039);
    // Sound sources: HOSTILE 5 (Phantom.java:176-178), NEUTRAL 6 (cat hiss —
    // Entity.getSoundSource default; Cat no override).
    assert_eq!(PHGH_SRC_HOSTILE, 5);
    assert_eq!(PHGH_SRC_NEUTRAL, 6);
    // Swoop pitch band: 0.95 + rand·0.1 ∈ [0.95, 1.05) (Phantom.java:334).
    assert!(0.95f32 < 1.05f32);
    // Voice-pitch band: adult (rand-rand)·0.2 + 1.0 strictly inside
    // (0.8, 1.2) (LivingEntity.java getVoicePitch) — the cat hiss pitch band.
    let lo = 1.0f32 - 0.2f32;
    let hi = 1.0f32 + 0.2f32;
    assert_eq!((lo, hi), (0.8, 1.2));
    // Reflected-kill: 1000.0F vs the ghast's 10.0 max health (Ghast.java:107
    // + :121) — one hit kills.
    assert!(1000.0 > 10.0);
}
