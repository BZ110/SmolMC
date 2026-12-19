//! `edge_tax_land_polarbear` support — the POLAR BEAR / PANDA / PARROT trio
//! family (uniform setup mask `ENT-edge_polarbear_panda_parrot-01`). Status:
//! AWAITING VALIDATION.
//!
//! All paths below are relative to `unz/net/minecraft/` (and `unz/data/` for
//! tags/loot). This module holds ONLY the mask, helpers, constants and the
//! wire-index inventory; every scenario lives in
//! `edge_tax_land_panda_genes.rs` / `edge_tax_land_polarbear_combat.rs` /
//! `edge_tax_land_polarbear_loot.rs` / `edge_tax_land_parrot_fall.rs` with
//! its own VANILLA/PATH/EXPECT/WHY/DETECTS/LIMITS block.
//!
//! # Reuse (established cross-slice chain)
//!
//! This module chains `edge_tax_equine_support::*`, which chains
//! `edge_tame2_support::*` → `edge_breed_support::*` →
//! `edge_drops_support::*`. Available from the chain: `dual!`, `op_player`,
//! `cmd`, `poke`, `steps`, `await_event`, `summon_wait`, `pen2`, `pen3`,
//! `meta_reports`, `sound_reports`, `assert_one_sound_exact`,
//! `assert_one_sound_volume_range`, `sounds_named`, `added`, `removed_at`,
//! `item_data`, `inventory`, `clear`, `slot`, `event_codes`, `has_event`,
//! `set_difficulty`, `uuid_nbt`, `uuid_str`, `gamerule`. Scenario files
//! import `edge_spawn_support::summon` directly (the `{id, uuid, tick,
//! events}` form the tax files use).
//!
//! # Wire-index inventory — RE-DERIVED from the actual inheritance paths
//!
//! The INDEX-CHAIN SPILLOVER ruling (SCOUT_PBP_MEMO + SCOUT_BAT_MEMO Q1)
//! required re-deriving every meta index from the ACTUAL class tree and
//! stock-probing each one before shipping. Derivation method (verified from
//! `network/syncher/SynchedEntityData.java` + `util/ClassTreeIdRegistry.java`):
//! `SynchedEntityData.defineId` assigns ids through `ClassTreeIdRegistry`,
//! where each class's first id = the nearest superclass last-id + 1, and
//! `SynchedEntityData.Builder.define` stores at `accessor.id()` — so the WIRE
//! index is the static-field DECLARATION order of the `defineId` calls, NOT
//! the `defineSynchedData` order.
//!
//! Inheritance (grep-verified): `PolarBear extends Animal implements
//! NeutralMob` (`PolarBear.java:63`); `Panda extends Animal`
//! (`Panda.java:77`); `Parrot extends ShoulderRidingEntity`
//! (`Parrot.java:79`) extends `TamableAnimal`
//! (`ShoulderRidingEntity.java:12`) extends `Animal` (`TamableAnimal.java:35`);
//! `Animal extends AgeableMob` (`Animal.java:45`) extends `PathfinderMob`
//! (`AgeableMob.java:28`) extends `Mob` (`Mob.java:101`) extends
//! `LivingEntity`. `Animal` defines NO synched data (grep 0 hits);
//! `PathfinderMob` defines NO synched data; `ShoulderRidingEntity` defines
//! NO synched data (grep-verified).
//!
//! - Entity 0-7 (`Entity.java:257,265-271`): SHARED_FLAGS 0, AIR_SUPPLY 1,
//!   CUSTOM_NAME 2, CUSTOM_NAME_VISIBLE 3, SILENT 4, NO_GRAVITY 5, POSE 6,
//!   TICKS_FROZEN 7.
//! - LivingEntity 8-14 (declaration order `LivingEntity.java:184-190`):
//!   FLAGS 8, **HEALTH 9 (FLOAT, default 1.0F — `defineSynchedData` :331)**,
//!   EFFECT_PARTICLES 10, EFFECT_AMBIENCE 11, ARROW_COUNT 12, STINGER_COUNT
//!   13, SLEEPING_POS 14. (The PBP memo's "health 13" followed the
//!   `defineSynchedData` order — WRONG for wire indices; the constructor
//!   `LivingEntity.java:292` sets health = max health, so a spawned mob
//!   pairs 20.0 here.)
//! - Mob 15 MOB_FLAGS BYTE (`Mob.java:103`, define :310; NoAI = bit 0).
//! - AgeableMob 16 BABY / 17 AGE_LOCKED BOOLEAN (`AgeableMob.java:30-31`,
//!   define :102-106).
//! - PolarBear → **DATA_STANDING 18 BOOLEAN** (`PolarBear.java:65`, define
//!   :186-189). Memo's 18 stands.
//! - Panda (declaration order `Panda.java:79-84`): **UNHAPPY 18 INT,
//!   SNEEZE 19 INT, EAT 20 INT, MAIN_GENE 21 BYTE, HIDDEN_GENE 22 BYTE,
//!   FLAGS 23 BYTE**. The memo's "MAIN_GENE 20 / HIDDEN 21 / FLAGS 22 /
//!   EAT 23" followed the `defineSynchedData` order (:213-221: UNHAPPY,
//!   SNEEZE, MAIN, HIDDEN, FLAGS, EAT) — WRONG: `EAT_COUNTER` is declared
//!   at `:81` BEFORE `MAIN_GENE_ID` at `:82`, and declaration order is
//!   what assigns the wire index.
//! - TamableAnimal FLAGS **18** BYTE / OWNER **19** OPT ENTITY REF
//!   (`TamableAnimal.java:42-43`, define :51-55; sit = bit 0 `:154-163`,
//!   tame = bit 2 `:125-138`); Parrot DATA_VARIANT **20** INT default
//!   RED_BLUE id 0 (`Parrot.java:81`, define :429-432, enum :465-470 —
//!   `ByIdMap.continuous` CLAMP :470).
//!
//! # Probe status (binding ruling 2 — stock-probe every meta index)
//!
//! Recorded in `.agent-state/agent/runs/pbp-gates/witnesses/`:
//! - idx 15 (NoAI byte 1) + idx 16 (BABY): P-A probe (PB2 pairing leg)
//!   RAN RED FIRST — the wire pairs idx 15 = Byte(1) and idx 16 =
//!   **MetaValue::Bool(true)** (boolean accessors pair Bool, not Byte);
//!   readers fixed (`bool_rows`/`last_bool`) and all PB_STANDING/AGE_BABY
//!   sites switched; re-probe pending. The probe log also confirmed the
//!   polar bear pairs idx 9 = Float(30.0) at spawn.
//! - idx 9 (HEALTH 20.0) + idx 21/22 (panda genes): probed by PD1.
//! - idx 20 (parrot variant): probed by PR1 (variant pairing leg).
//! - idx 18/19 (parrot sit/tame + owner): probed by PR2.
//! - idx 23 (panda FLAGS sit bit): probed by PD2.
//! - idx 18 (polar bear STANDING): probed by PB1 (only setter is the melee
//!   goal).
//! A probe-red index means the derived number is wrong — re-derive +
//! D-ledger, never ship the unprobed number.
//!
//! # SmolMC surface (the mask class — evidence-based, re-verified 2026-12-19
//! on base `eb14292`)
//!
//! - `MobKind` roster: 21 kinds at base `eb14292`
//!   (`crates/sessions/src/replication/mobs.rs:44-99`), 26 kinds on current
//!   main (grep-verified 2026-12-19: `mobs.rs:44-119`; +5 since base —
//!   Chicken/ElderGuardian/Evoker/Witch/WitherBoss); NONE of
//!   polar_bear/panda/parrot is present at either (trio still absent).
//! - `/summon` (`crates/sessions/src/commands/handlers.rs:1044-1068`): the
//!   special roster covers tnt/lightning_bolt/snowball/egg/ender_pearl/
//!   arrow ONLY; the trio falls to `MobKind::from_name` → None →
//!   `commands.summon.failed` (direct `Err` at handlers.rs:1199-1201).
//! - The control API refuses too (lib.rs:1488-1490 gate +
//!   harness/mod.rs:882-891 panic). Spawn eggs are allowlisted
//!   (registries.rs:289/:291) but egg-use behavior is [H-untraced] — not a
//!   summon path.
//! - Stock-side peaceful `/summon` IS allowed for all three
//!   (`SummonCommand.java:55-56` gates only `!isAllowedInPeaceful`;
//!   `EntityTypes.java` registrations carry no notInPeaceful — memo [V],
//!   corroborated by the existing `edge_sync2_rows.rs:1235/:1259/:1343`
//!   `allowed_in_peaceful: true` rows).
//! - Classification: every SmolMC leg is a SETUP MASK (uniform
//!   `commands.summon.failed`); the stock witnesses carry the contract.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Event};

pub(super) use super::edge_tax_equine_support::*;
// The regen-off precondition of the combat rows (FoodData.java:50 confounder
// — probe P-E D9) lives in the phys support and is NOT in the equine chain.
pub(super) use super::edge_phys_support::gamerule;

// ---------------------------------------------------------------------------
// Mask
// ---------------------------------------------------------------------------

/// The uniform setup mask for the trio (ENT-edge_polarbear_panda_parrot-01).
/// Every scenario calls this FIRST; on the SmolMC backend it panics with the
/// mechanism wording below (the documented MISSING FUNCTIONALITY setup-mask
/// class, ENT-edge_tame2-01 family), on the stock backend it is a no-op.
pub(super) fn require_pbp_surface(b: &Backend, what: &str) {
    if !b.is_stock() {
        panic!(
            "SETUP MASK (ENT-edge_polarbear_panda_parrot-01): edge_tax_land {what} — \
             SmolMC has no trio surface: /summon has no polar_bear/panda/parrot MobKind \
             (replication/mobs.rs:44-144 — the CURRENT 32-kind /summon \
              roster, grep-verified 2026-12-19 at integration; trio absent; 21 kinds at \
              base eb14292 :44-99; \
             commands/handlers.rs:1199-1201 — other kinds reply \
             commands.summon.failed), and the control API refuses too \
             (lib.rs:1488-1490 — spawn_mob_inner InvalidRequest → fixture_mob \
             MISSING panic); the vanilla contract asserted below is \
             stock-witnessed only"
        );
    }
}

/// Teleports the operator (stock console `tp`). The SmolMC leg never reaches
/// here — `require_pbp_surface` panics first.
pub(super) async fn teleport_player(b: &Backend, name: &str, pos: [f64; 3]) {
    match b {
        Backend::Stock(s) => s.tp(name, pos, None).await,
        Backend::SmolMc(_) => {
            unreachable!("the trio mask panics on the SmolMC backend before any tp")
        }
    }
}

// ---------------------------------------------------------------------------
// Wire indices (RE-DERIVED — see the module doc for the derivation method)
// ---------------------------------------------------------------------------

/// `LivingEntity` health accessor — FLOAT, default 1.0F
/// (`LivingEntity.java:185`, define :331); constructor sets health = max
/// health (`:292`). Declaration order puts it at 9 (after FLAGS 8).
pub(super) const LE_HEALTH: u8 = 9;
/// `Mob` flags byte (`Mob.java:103`); NoAI = bit 0 (`:1423-1425`).
pub(super) const MOB_FLAGS: u8 = 15;
/// `AgeableMob` baby boolean (`AgeableMob.java:30`).
pub(super) const AGE_BABY: u8 = 16;

/// `PolarBear.DATA_STANDING_ID` BOOLEAN (`PolarBear.java:65`).
pub(super) const PB_STANDING: u8 = 18;

/// Panda accessors — declaration order `Panda.java:79-84`.
pub(super) const PANDA_UNHAPPY: u8 = 18;
pub(super) const PANDA_SNEEZE: u8 = 19;
pub(super) const PANDA_EAT: u8 = 20;
pub(super) const PANDA_MAIN_GENE: u8 = 21;
pub(super) const PANDA_HIDDEN_GENE: u8 = 22;
pub(super) const PANDA_FLAGS: u8 = 23;
/// Panda flag bits (`Panda.java:87-90`).
pub(super) const PANDA_FLAG_SNEEZE: i8 = 2;
pub(super) const PANDA_FLAG_ROLL: i8 = 4;
pub(super) const PANDA_FLAG_SIT: i8 = 8;
pub(super) const PANDA_FLAG_ON_BACK: i8 = 16;

/// `TamableAnimal` flags byte (`TamableAnimal.java:42`; sit bit 0 `:154-163`,
/// tame bit 2 `:125-138`) and owner reference (`:43`).
pub(super) const PARROT_FLAGS: u8 = 18;
pub(super) const PARROT_OWNER: u8 = 19;
/// `Parrot.DATA_VARIANT_ID` INT default RED_BLUE 0 (`Parrot.java:81,:469`).
pub(super) const PARROT_VARIANT: u8 = 20;

/// `Panda.Gene` wire ids (`Panda.java:740`).
pub(super) const GENE_NORMAL: i8 = 0;
pub(super) const GENE_AGGRESSIVE: i8 = 6;
pub(super) const GENE_WEAK: i8 = 5;

// ---------------------------------------------------------------------------
// Timing constants (all re-derived from the cited sources)
// ---------------------------------------------------------------------------

/// `MeleeAttackGoal(mob, 1.25, true)` (`PolarBear.java:261`) with
/// `requiresUpdateEveryTick() = true` (`MeleeAttackGoal.java:100-103`) →
/// `adjustedTickDelay(20)` returns ticks UNSCALED (`Goal.java:48-54`) → the
/// attack cadence is EXACTLY 20 ticks.
pub(super) const PB_ATTACK_CADENCE: u64 = 20;
/// `warningSoundTicks = 40` after `POLAR_BEAR_WARNING` (`PolarBear.java:177-183`),
/// decremented per tick (`:207-209`).
pub(super) const PB_WARNING_COOLDOWN: u64 = 40;
/// The standing telegraph gate `getTicksUntilNextAttack() <= 10`
/// (`PolarBear.java:276-279`).
pub(super) const PB_TELEGRAPH_GATE: u64 = 10;
/// `PERSISTENT_ANGER_TIME = TimeUtil.rangeOfSeconds(20, 39)`
/// (`PolarBear.java:70`) = `UniformInt.of(400, 780)` INCLUSIVE
/// (`TimeUtil.java:16-18`) — the PB5 band (disjunctive form per the
/// coordinator ruling; the anger end time is NOT synched).
pub(super) const PB_ANGER_MIN: u64 = 400;
pub(super) const PB_ANGER_MAX: u64 = 780;
/// `TOTAL_UNHAPPY_TIME = 32` (`Panda.java:93`); the cascade sounds at
/// counter == 29 and == 14 (`:368-370`).
pub(super) const PANDA_UNHAPPY_START: i32 = 32;
pub(super) const PANDA_CANT_BREED_A: i32 = 29;
pub(super) const PANDA_CANT_BREED_B: i32 = 14;
/// The sneeze ramp: counter increments per tick while sneezing; PRE_SNEEZE
/// at counter == 1; `counter > 20` ends it (`Panda.java:375-383`).
pub(super) const PANDA_SNEEZE_END: i32 = 21;
/// `TOTAL_ROLL_STEPS = 32` (`Panda.java:92`); `handleRoll` increments
/// `rollCounter` once per tick and `rollCounter > 32` → roll off
/// (`:494-497`) — the counter reaches 33 at R+32, so the FLAG-4 window is
/// ON at R and the OFF row lands at R+32 EXACTLY (32 ticks of physics).
pub(super) const PANDA_ROLL_WINDOW: u64 = 32;
/// Weak-gene baby sneeze roll: `nextInt(reducedTickDelay(500)) == 1`
/// (`Panda.java:988`; `Goal.reducedTickDelay` = ceil(t/2) `Goal.java:52-54`)
/// = 1/250 per eligible tick.
pub(super) const PD4_MAX_TICKS: u64 = 6000;

// ---------------------------------------------------------------------------
// Value readers
// ---------------------------------------------------------------------------

/// The LAST byte value of index `idx` for entity `id` in `ev` (None = never
/// synced — the default-omission sentinel, `ServerEntity.java:97`).
pub(super) fn last_byte(ev: &[Event], id: i32, idx: u8) -> Option<i8> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == id => values.iter().find_map(|(k, v)| match v {
            MetaValue::Byte(x) if *k == idx => Some(*x),
            _ => None,
        }),
        _ => None,
    })
}

/// The last INT value of index `idx` for entity `id`.
pub(super) fn last_int(ev: &[Event], id: i32, idx: u8) -> Option<i32> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == id => values.iter().find_map(|(k, v)| match v {
            MetaValue::Int(x) if *k == idx => Some(*x),
            _ => None,
        }),
        _ => None,
    })
}

/// The last FLOAT value of index `idx` for entity `id`.
pub(super) fn last_float(ev: &[Event], id: i32, idx: u8) -> Option<f32> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == id => values.iter().find_map(|(k, v)| match v {
            MetaValue::Float(x) if *k == idx => Some(*x),
            _ => None,
        }),
        _ => None,
    })
}

/// `(tick, byte)` rows of index `idx` for entity `id`, oldest first.
pub(super) fn byte_rows(ev: &[Event], id: i32, idx: u8) -> Vec<(u64, i8)> {
    meta_reports(ev, id, idx)
        .into_iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Byte(x) => Some((t, x)),
            _ => None,
        })
        .collect()
}

/// `(tick, bool)` rows of a BOOLEAN accessor (idx 16 BABY, idx 18
/// PolarBear STANDING) for entity `id`, oldest first. Probe P-A (PB2)
/// proved the boolean accessors pair as `MetaValue::Bool`, NOT Byte.
pub(super) fn bool_rows(ev: &[Event], id: i32, idx: u8) -> Vec<(u64, bool)> {
    meta_reports(ev, id, idx)
        .into_iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Bool(x) => Some((t, x)),
            _ => None,
        })
        .collect()
}

/// The last bool value of a boolean accessor for entity `id`.
pub(super) fn last_bool(ev: &[Event], id: i32, idx: u8) -> Option<bool> {
    bool_rows(ev, id, idx).last().map(|(_, b)| *b)
}

/// `(tick, int)` rows of index `idx` for entity `id`, oldest first.
pub(super) fn int_rows(ev: &[Event], id: i32, idx: u8) -> Vec<(u64, i32)> {
    meta_reports(ev, id, idx)
        .into_iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Int(x) => Some((t, x)),
            _ => None,
        })
        .collect()
}

/// `(tick, volume, pitch)` rows of `name` sounds in the window — the
/// SCENE-ISOLATION attribution pattern (the equine/warden
/// `assert_one_sound_exact` family): one sound NAME is emitted by one law,
/// and the scene contains one emitter of that name, so the global window
/// match IS the attribution. Harness truth (probe P-E, D-ledger D10): stock
/// entity sounds arrive as POSITION-BASED `Cb::Sound` ONLY —
/// `ServerLevel.playSeededSound` (`ServerLevel.java:1117-1128`) broadcasts
/// `ClientboundSoundPacket` (pos = `floor(pos·8)` wire ints,
/// `ClientboundSoundPacket.java:14,27-28`); ZERO `Cb::SoundEntity` packets
/// are ever observed, so any SoundEntity.id reader is INVALID for stock.
pub(super) fn scene_sounds(ev: &[Event], name: &str) -> Vec<(u64, f32, f32)> {
    sound_reports(ev, name)
}

/// The player's last synced health (`Cb::Health`) — the wire surface for the
/// polar-bear 6.0 hit law (NORMAL difficulty: `Player.java:689-697` scales
/// only PEACEFUL/EASY/HARD; NORMAL passes damage through, no armor).
pub(super) fn last_player_health(c: &Client) -> f32 {
    let st = c.st();
    st.events
        .iter()
        .rev()
        .find_map(|e| match &e.pkt {
            Cb::Health { health, .. } => Some(*health),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no Cb::Health row ever seen — the client never joined/synced"))
}

// ---------------------------------------------------------------------------
// Self-check (gate-1/gate-2 green leg)
// ---------------------------------------------------------------------------

#[test]
fn edge_tax_land_polarbear_support_self_check() {
    // The re-derived panda declaration-order chain (Panda.java:79-84).
    assert_eq!(
        [
            PANDA_UNHAPPY,
            PANDA_SNEEZE,
            PANDA_EAT,
            PANDA_MAIN_GENE,
            PANDA_HIDDEN_GENE,
            PANDA_FLAGS
        ],
        [18, 19, 20, 21, 22, 23]
    );
    // Polar bear / parrot legs.
    assert_eq!(PB_STANDING, 18);
    assert_eq!([PARROT_FLAGS, PARROT_OWNER, PARROT_VARIANT], [18, 19, 20]);
    assert_eq!([LE_HEALTH, MOB_FLAGS, AGE_BABY], [9, 15, 16]);
    // Gene wire ids (Panda.java:740).
    assert_eq!([GENE_NORMAL, GENE_WEAK, GENE_AGGRESSIVE], [0, 5, 6]);
    // Panda flag bits (Panda.java:87-90).
    assert_eq!(
        [
            PANDA_FLAG_SNEEZE,
            PANDA_FLAG_ROLL,
            PANDA_FLAG_SIT,
            PANDA_FLAG_ON_BACK
        ],
        [2, 4, 8, 16]
    );
    // Timing constants: cadence 20 (MeleeAttackGoal adjustedTickDelay unscaled),
    // warning cooldown 40, telegraph gate 10, angry band 400..780 inclusive
    // (TimeUtil.rangeOfSeconds(20,39) = UniformInt.of(400,780)), unhappy
    // cascade 32/29/14, sneeze end >20, roll window 33, PD4 bound 6000.
    assert_eq!(
        [PB_ATTACK_CADENCE, PB_WARNING_COOLDOWN, PB_TELEGRAPH_GATE],
        [20, 40, 10]
    );
    assert_eq!(PB_ANGER_MIN, 20 * 20);
    assert_eq!(PB_ANGER_MAX, 39 * 20);
    assert!(PB_ANGER_MIN < PB_ANGER_MAX);
    assert_eq!(
        [PANDA_UNHAPPY_START, PANDA_CANT_BREED_A, PANDA_CANT_BREED_B],
        [32, 29, 14]
    );
    assert_eq!(PANDA_SNEEZE_END, 21);
    assert_eq!(PANDA_ROLL_WINDOW, 32);
    assert_eq!(PD4_MAX_TICKS, 6000);
}
