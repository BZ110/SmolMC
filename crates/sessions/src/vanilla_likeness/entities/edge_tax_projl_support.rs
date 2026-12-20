//! `edge_tax_projl` support — the ENT-edge_projl-01 setup mask (CLOUD family
//! ONLY), the probe-gated wire-index inventory, the row readers, the
//! registration macros and the pure self-check. Law rows live in
//! `edge_tax_projl_trident.rs` / `_spectral.rs` / `_bottle.rs` / `_cloud.rs`,
//! probe lineage in `edge_tax_projl_probe.rs`. Status: AWAITING VALIDATION.
//!
//! All paths below are relative to `unz/net/minecraft/` unless marked.
//!
//! # Reachability (re-verified against integration main `725da6f`)
//!
//! SmolMC has NO surface for any of the four families:
//! - `summoned()` (`commands/handlers.rs:1224-1251+`) covers the
//!   world-simulated projectiles tnt / lightning_bolt / snowball / egg /
//!   ender_pearl / arrow / small_fireball / wither_skull / evoker_fangs —
//!   NOT trident / spectral_arrow / experience_bottle / area_effect_cloud
//!   (the coordinator annotation's "8+" roster re-grepped at this base).
//! - The `MobKind` roster (`replication/mobs.rs:44+`) and `from_name`
//!   (`:175-219`) contain none of the four kinds → `/summon <kind>` replies
//!   `commands.summon.failed` (`commands/handlers.rs:1321` finish_summon
//!   failure path; the control-path refusal `:1446`), and the control API
//!   refuses too (`spawn_mob_inner` → `InvalidRequest`, `lib.rs:1366/:1391`).
//! - Stock side: all four ARE summonable — `EntityTypes.java:158/:220/:317/
//!   :334` register them with the default `Builder.of` chain (no
//!   `.noSummon()`; `EntityType.java:608` is the opt-out) and
//!   `allowedInPeaceful = true` (`EntityType.java:528`); the peaceful gate
//!   (`SummonCommand.java:53-55`) never trips for them.
//!
//! # Mask treatment (binding ruling 2 — SPLIT per row family)
//!
//! - **CLOUD rows** carry the uniform ENT-edge_projl-01 mask
//!   ([`require_cloud_surface`]): stock-only witnesses; the SmolMC side of
//!   the dual panics with the mask token (gate-2 reds).
//! - **TRIDENT/SPECTRAL/BOTTLE rows** are TRUE duals where the law is
//!   item-reachable (T2 player-thrown trident, X1 bottle `use`), and
//!   stock-only `#[ignore]` witnesses where the law needs the summon
//!   surface (T1 summoned-pickup surface, S1 NBT `Duration` ladder). No
//!   mask is applied to them: a SmolMC red on a true dual is a defect
//!   report (memo Q5), never something to mask.
//!
//! # Wire-index inventory (declaration order of `SynchedEntityData.defineId`;
//! PROBE-GATED per the carried Q1 ruling — probe evidence in
//! `.agent-state/agent/runs/projl-gates/witnesses/`)
//!
//! - Entity 0-7 (`Entity.java:257` + `:265-271` — eight `defineId`s),
//!   LivingEntity 8-14 (`LivingEntity.java:184-190` — seven), Mob 15
//!   (`Mob.java:103` — one). `Projectile` and `ThrowableProjectile` define
//!   NO synched data (grep-verified).
//! - `AbstractArrow extends Projectile` (`AbstractArrow.java:56`):
//!   ID_FLAGS **8** BYTE (`:67`), PIERCE_LEVEL **9** BYTE (`:68`),
//!   IN_GROUND **10** BOOLEAN (`:69`; defined `:144-146`).
//! - `ThrownTrident extends AbstractArrow` adds ID_LOYALTY **11** BYTE
//!   (`ThrownTrident.java:34`, defined `:60`) and ID_FOIL **12** BOOLEAN
//!   (`:35`, defined `:61`).
//! - `ThrowableItemProjectile extends ThrowableProjectile`
//!   (`ThrowableItemProjectile.java:17`): DATA_ITEM_STACK **8**
//!   ITEM_STACK (`:19`).
//! - `ExperienceOrb extends Entity`: DATA_VALUE **8** INT
//!   (`ExperienceOrb.java:33`).
//! - `AreaEffectCloud extends Entity` (`AreaEffectCloud.java:33`):
//!   DATA_RADIUS **8** FLOAT (`:36`, default 3.0 `:87`), DATA_WAITING
//!   **9** BOOLEAN (`:37`, default false `:88`), DATA_PARTICLE **10**
//!   PARTICLE (`:38`, default ENTITY_EFFECT color −1 `:53/:89`).
//! - BOOLEAN accessors pair as `MetaValue::Bool` (trio D7 law) — never
//!   `MetaValue::Byte`; the readers below enforce the discipline.
//!
//! # Exclusions (mechanism wording)
//!
//! - SpectralArrow tick particles (`SpectralArrow.java:37-38`): guarded by
//!   `level().isClientSide()` — no server packet path.
//! - AEC client particles (`AreaEffectCloud.java:175-213` `clientTick`):
//!   client-only branch.
//! - Bottle shatter direction (`ThrownExperienceBottle.java:53-58` →
//!   `ExperienceOrb.java:52-73`): the orb initial motion is random ±0.1
//!   per axis with a dot-flip against the rough direction — not cleanly
//!   wire-observable (memo X-L4 do-not-author).
//! - Trident riptide/spin (`TridentItem.java:100-138`): item-use branch,
//!   combat/item lane owns.
//! - Drowned throw + difficulty scaling: combat lane
//!   (`combat/edge_mobcfg_hostiles.rs:201-244`) — cite, do not re-author.
//! - Spawn-egg paths: none exist for these four kinds
//!   (`registries.rs` grep per the scout memo §2).

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Event, fmt_events};

/// AEC DATA_RADIUS (probe-gated): FLOAT, `Mth.clamp(radius, 0, 32)` on set
/// (`AreaEffectCloud.java:36/:92-97`; MAX_RADIUS 32 `:39`).
pub(super) const AEC_RADIUS: u8 = 8;
/// AEC DATA_WAITING (probe-gated): BOOLEAN — pairs as `MetaValue::Bool`.
pub(super) const AEC_WAITING: u8 = 9;
/// AEC DATA_PARTICLE (probe-gated): PARTICLE serializer.
pub(super) const AEC_PARTICLE: u8 = 10;
/// AbstractArrow IN_GROUND (probe-gated): BOOLEAN (`AbstractArrow.java:69`).
pub(super) const ARROW_IN_GROUND: u8 = 10;
/// ThrownTrident ID_LOYALTY (probe-gated): BYTE (`ThrownTrident.java:34`).
pub(super) const TRIDENT_LOYALTY: u8 = 11;
/// ThrownTrident ID_FOIL (probe-gated): BOOLEAN (`ThrownTrident.java:35`).
pub(super) const TRIDENT_FOIL: u8 = 12;
/// ThrowableItemProjectile DATA_ITEM_STACK (probe-gated): ITEM_STACK
/// (`ThrowableItemProjectile.java:19`).
pub(super) const BOTTLE_ITEM: u8 = 8;
/// ExperienceOrb DATA_VALUE (probe-gated): INT (`ExperienceOrb.java:33`).
pub(super) const ORB_VALUE: u8 = 8;
/// `LevelEvent.java:63` `PARTICLES_SPELL_POTION_SPLASH` — the unconditional
/// shatter event (`ThrownExperienceBottle.java:46`).
pub(super) const EV_POTION_SPLASH_PARTICLES: i32 = 2002;
/// `LevelEvent.java:53` `SOUND_SPELL_POTION_SPLASH` — the shatter sound
/// event, iff `!isSilent()` (`ThrownExperienceBottle.java:47-49`).
pub(super) const EV_POTION_SPLASH_SOUND: i32 = 1053;
/// The shatter particle data: `-13083194` as i32
/// (`ThrownExperienceBottle.java:46`; `0xFF385DC6` as i32 — the self-check
/// pins the conversion).
pub(super) const SPLASH_DATA: i32 = -13083194;
/// AEC application cycle (`AreaEffectCloud.java:35`
/// `TIME_BETWEEN_APPLICATIONS = 5`, gate `:239`).
pub(super) const TIME_BETWEEN_APPLICATIONS: u64 = 5;
/// AEC default wait time (`AreaEffectCloud.java:51/:72`) — the WAITING
/// window is `tickCount < waitTime` (`:220`).
pub(super) const DEFAULT_WAIT_TIME: u64 = 20;
/// AEC minimal radius — below it the cloud discards
/// (`AreaEffectCloud.java:45/:231-234`).
pub(super) const MINIMAL_RADIUS: f32 = 0.5;
/// Greedy XP ladder, `ExperienceOrb.getExperienceValue`
/// (`ExperienceOrb.java:357-358`).
pub(super) fn experience_value(max: i32) -> i32 {
    if max >= 2477 {
        2477
    } else if max >= 1237 {
        1237
    } else if max >= 617 {
        617
    } else if max >= 307 {
        307
    } else if max >= 149 {
        149
    } else if max >= 73 {
        73
    } else if max >= 37 {
        37
    } else if max >= 17 {
        17
    } else if max >= 7 {
        7
    } else if max >= 3 {
        3
    } else {
        1
    }
}

/// The greedy chunk multiset `awardWithDirection` spawns for `amount`
/// (`ExperienceOrb.java:210-220`: greedy `getExperienceValue` chunks).
pub(super) fn xp_chunks(amount: i32) -> Vec<i32> {
    let mut left = amount;
    let mut chunks = Vec::new();
    while left > 0 {
        let v = experience_value(left);
        left -= v;
        chunks.push(v);
    }
    chunks
}

/// The uniform setup mask (ENT-edge_projl-01) — CLOUD family only.
pub(super) fn require_cloud_surface(b: &Backend, what: &str) {
    if !b.is_stock() {
        panic!(
            "SETUP MASK (ENT-edge_projl-01): edge_tax_projl {what} — SmolMC has \
             no AreaEffectCloud surface: /summon has no area_effect_cloud MobKind \
             (replication/mobs.rs roster; commands/handlers.rs:1321 — other kinds \
             reply commands.summon.failed), the control API refuses too, and no \
             SmolMC producer exists (dragon-fireball path is stock-side); the \
             vanilla contract asserted below is stock-witnessed only"
        );
    }
}

/// All `SetEntityData` reports of ONE index for one entity: (tick, value).
pub(super) fn meta_rows(ev: &[Event], id: i32, index: u8) -> Vec<(u64, MetaValue)> {
    super::edge_tax_equine_support::meta_reports(ev, id, index)
}

/// `UpdateMobEffect` packets for `id` in `events`: (effect, amplifier,
/// duration) — the same decode as `combat/pvp_support.rs:295-305`
/// (harness `Cb::UpdateMobEffect`, `harness/packets.rs:1979-1985`; vanilla
/// `ClientboundUpdateMobEffectPacket`). Local copy: the combat helper is
/// `pub(super)`-private to the combat module.
pub(super) fn effect_updates(events: &[Event], id: i32) -> Vec<(i32, i32, i32)> {
    events
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::UpdateMobEffect {
                id: target,
                effect,
                amplifier,
                duration,
                ..
            } if target == id => Some((effect, amplifier, duration)),
            _ => None,
        })
        .collect()
}

/// Entities of a type added in `events` (id, uuid, position) — re-export of
/// the persist-support reader (`edge_persist_support.rs:374-395`).
pub(super) fn added_of_kind(ev: &[Event], kind: i32) -> Vec<super::edge_persist_support::Added> {
    super::edge_persist_support::added_of_kind(ev, kind)
}

/// LevelEvent packets of `kind`: (tick, pos, data, global) — re-export of
/// the goals2 reader (`edge_ai_goals2_support.rs:442-455`).
pub(super) fn level_events(ev: &[Event], kind: i32) -> Vec<(u64, [i32; 3], i32, bool)> {
    super::edge_ai_goals2_support::level_events_full(ev, kind)
        .into_iter()
        .map(|(t, _seq, pos, data, global)| (t, pos, data, global))
        .collect()
}

/// First RemoveEntities tick for `id` (`edge_drops_support.rs:286-292`).
pub(super) use super::edge_drops_support::removed_at;
/// TakeItemEntity packets: (tick, item id, collector id, amount)
/// (`edge_drops_support.rs:294+`).
pub(super) use super::edge_drops_support::takes;

/// Stock-only witness registration (no SmolMC counterpart exists — the
/// entity is not SmolMC-summonable). Same `#[ignore]` contract as the
/// suite's bare stock witnesses (`entities/edge_persist2_stock.rs:493-494`).
macro_rules! stock_witness {
    ($($(#[$m:meta])* $name:ident => $scenario:ident ( $($arg:expr),* );)*) => {$(
        $(#[$m])*
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $name() {
            let b = Backend::stock("smolmc-flat").await;
            $scenario(&b $(, $arg)*).await;
        }
    )*};
}
pub(super) use stock_witness;

/// True-dual / masked-dual registration: the SmolMC test and the ignored
/// stock witness share one scenario body (the `edge_ride_support.rs:66`
/// pair shape).
macro_rules! projl_dual {
    ($($(#[$m:meta])* $smol:ident / $stock:ident => $scenario:ident ( $($arg:expr),* );)*) => {$(
        $(#[$m])*
        #[tokio::test(start_paused = true)]
        async fn $smol() {
            let b = Backend::smolmc(crate::vanilla_likeness::harness::Spec::survival()).await;
            $scenario(&b $(, $arg)*).await;
        }
        $(#[$m])*
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            $scenario(&b $(, $arg)*).await;
        }
    )*};
}
pub(super) use projl_dual;

/// Pure self-check (runs on BOTH backends — no server): the index-chain
/// arithmetic, the shatter-data conversion, the C1 float ladder and the
/// XP chunking laws.
#[test]
fn edge_tax_projl_support_self_check() {
    // Index chain: Entity 8 + LivingEntity 7 + Mob 1 = 16; the arrow chain
    // (Entity -> Projectile -> AbstractArrow; Projectile/ThrowableProjectile
    // define nothing) puts ID_FLAGS/PIERCE_LEVEL/IN_GROUND at 8/9/10 and
    // the trident additions at 11/12. AEC (Entity only) 8/9/10; bottle
    // item 8; orb value 8.
    let entity_base: usize = 8; // Entity.java:257/:265-271 — eight defineIds
    assert_eq!(entity_base + 2, ARROW_IN_GROUND as usize); // FLAGS 8, PIERCE 9, IN_GROUND 10
    assert_eq!(ARROW_IN_GROUND as usize + 1, TRIDENT_LOYALTY as usize); // ThrownTrident.java:34
    assert_eq!(TRIDENT_LOYALTY as usize + 1, TRIDENT_FOIL as usize); // :35
    assert_eq!(BOTTLE_ITEM as usize, entity_base); // ThrowableItemProjectile.java:19
    assert_eq!(ORB_VALUE as usize, entity_base); // ExperienceOrb.java:33
    assert_eq!(AEC_RADIUS as usize, entity_base); // AreaEffectCloud.java:36
    assert_eq!(AEC_RADIUS as usize + 2, AEC_PARTICLE as usize); // :38
    // Shatter data: -13083194 == 0xFF385DC6 narrowed to i32.
    assert_eq!(SPLASH_DATA, 0xFF385DC6u32 as i32);
    // C1 ladder (f32 IEEE — identical semantics to Java float, the wire
    // carries the exact f32; VERIFIED by direct f32 computation): 1.0 +
    // (-0.1) five times gives [0.9 (3f666666), 0.79999995 (3f4ccccc),
    // 0.6999999 (3f333332), 0.5999999 (3f199998), 0.4999999 (3efffffd)] —
    // the FIRST FOUR survive the strict `<` gate (>= 0.5), the FIFTH
    // (0.4999999) is below it and discards.
    let mut r = 1.0f32;
    let mut ladder = Vec::new();
    for _ in 0..4 {
        r += -0.1f32;
        assert!(
            r >= MINIMAL_RADIUS,
            "ladder step {r} must survive the < 0.5 gate"
        );
        ladder.push(r);
    }
    assert_eq!(
        ladder.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        vec![0x3F666666, 0x3F4CCCCC, 0x3F333332, 0x3F199998],
        "the surviving ladder bits are exact (application 1 IS 0.9f32)"
    );
    let fifth = r + -0.1f32;
    assert!(
        fifth < MINIMAL_RADIUS,
        "the fifth application discards: {fifth}"
    );
    assert_eq!(fifth.to_bits(), 0x3EFFFFFD);
    // XP chunking for the bottle amount law 3 + nextInt(5) + nextInt(5)
    // (ThrownExperienceBottle.java:51) — support [3,12], chunks only from
    // {1,3,7}, count in [1,4].
    for n in 3..=12 {
        let chunks = xp_chunks(n);
        let sum: i32 = chunks.iter().sum();
        assert_eq!(sum, n, "greedy chunks of {n} must sum to {n}: {chunks:?}");
        assert!(
            chunks.iter().all(|&v| v == 1 || v == 3 || v == 7),
            "chunk values of {n} outside {{1,3,7}}: {chunks:?}"
        );
        assert!(
            (1..=4).contains(&chunks.len()),
            "chunk count of {n} outside [1,4]: {chunks:?}"
        );
    }
    assert_eq!(xp_chunks(3), vec![3]);
    assert_eq!(xp_chunks(6), vec![3, 3]);
    assert_eq!(xp_chunks(12), vec![7, 3, 1, 1]);
    // The fmt_events/Event imports stay exercised by every law row that
    // uses this support module; keep them referenced so the file compiles
    // standalone.
    let _: fn(&[Event]) -> String = fmt_events;
}
