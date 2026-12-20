//! `edge_tax_golem` support — the GOLEM family (snow / iron / copper
//! behaviour traces, wire indices and the SmolMC mask inventory). Status:
//! AWAITING VALIDATION.
//!
//! All paths are relative to `unz/net/minecraft/` (and `unz/data/` for tags)
//! unless marked `unz/data`. This module holds ONLY helpers + constants + the
//! wire-shape inventory; every scenario lives in `edge_tax_golem_snow.rs`,
//! `edge_tax_golem_iron.rs` and `edge_tax_golem_copper.rs` with its own
//! VANILLA/PATH/EXPECT/WHY/DETECTS/LIMITS block.
//!
//! # Reuse (established cross-slice chain)
//!
//! `edge_tax_golem_support` chains `edge_tax_equine_support::*`, which chains
//! `edge_tame2_support::*` → `edge_breed_support::*` → `edge_drops_support::*`
//! (the same chain the other tax families use). Available from the chain:
//! `dual!` (one SmolMC test + one `#[ignore]`d stock witness per scenario),
//! `op_player`, `cmd`, `poke` (interact packet), `steps`, `await_event`,
//! `meta_reports`, `sound_reports`, `assert_one_sound_exact`,
//! `assert_one_sound_volume_range`, `sounds_named`, `added`, `item_data`,
//! `inventory`, `clear`, `slot`. The scenario files import
//! `edge_spawn_support::summon` directly (the `{id, uuid, tick, feedback,
//! events}` form the tax files use).
//!
//! # Wire-index inventory (declaration order — `SynchedEntityData.defineId`
//! # assigns ids through the class tree; re-verified from source 2026-12-16)
//!
//! - Entity 0-7 (SHARED_FLAGS 0, AIR_SUPPLY 1, CUSTOM_NAME 2,
//!   CUSTOM_NAME_VISIBLE 3, SILENT 4, NO_GRAVITY 5, POSE 6, TICKS_FROZEN 7 —
//!   `Entity.java:257,265-271`).
//! - LivingEntity 8-14 in STATIC DECLARATION order (`LivingEntity.java
//!   :184-190` — `SynchedEntityData.defineId` assigns the wire id from the
//!   per-class `ID_REGISTRY` counter at static-initialisation time, and the
//!   `Builder` indexes `itemsById[accessor.id()]`
//!   (`network/syncher/SynchedEntityData.java:31,230-245`): flags 8,
//!   HEALTH **9**, particles 10, ambience 11, arrow 12, stinger 13,
//!   sleeping 14. The `defineSynchedData` CALL order (`:325-333`) differs
//!   (health sixth) but does NOT set the wire id — the live stock probe
//!   (local probe log, t25
//!   `EntityData { id: <golem>, values: [(9, Float(3.0))] }` after one drown
//!   tick) confirms FLOAT health at index **9**. NOTE: the committed
//!   `edge_tax_land_allay_support.rs` inventory claims "health 13" — that
//!   claim is WRONG for this build (its own accessors 16/17 are unaffected:
//!   the LivingEntity block spans the same seven ids either way); reported
//!   to the coordinator, not edited here.
//! - Mob 15 (`Mob.DATA_MOB_FLAGS_ID`, `Mob.java:103,308-310`).
//! - `AbstractGolem` / `PathfinderMob` define NO synched data
//!   (`AbstractGolem.java` whole-file, `PathfinderMob.java` whole-file —
//!   grep-verified `defineId` absent).
//! - `SnowGolem.DATA_PUMPKIN_ID` **16** (`SnowGolem.java:49,73-76`: BYTE,
//!   default `(byte) 16` = PUMPKIN_FLAG bit 4, `:50`).
//! - `IronGolem.DATA_FLAGS_ID` **16** (`IronGolem.java:55,87-90`: BYTE,
//!   default 0; bit 0 = PlayerCreated, `:298-311`).
//! - `CopperGolem.DATA_WEATHER_STATE` **16** and `COPPER_GOLEM_STATE` **17**
//!   (`CopperGolem.java:77-78,161-165`).
//!
//! # Harness codec gap (INFRA — blocks two copper surfaces, patch proposed)
//!
//! `CopperGolem`'s two accessors use the custom serializers
//! `WEATHERING_COPPER_STATE` and `COPPER_GOLEM_STATE`
//! (`EntityDataSerializers.WEATHERING_COPPER_STATE / .COPPER_GOLEM_STATE`,
//! `CopperGolem.java:77-78`). Both enums are `ByteBufCodecs.idMapper`
//! VarInts (`WeatheringCopper.WeatherState.STREAM_CODEC`
//! `world/level/block/WeatheringCopper.java:84`;
//! `CopperGolemState.STREAM_CODEC`
//! `world/entity/animal/golem/CopperGolemState.java:20`). The shared
//! harness `read_meta` (`harness/packets.rs:964-1026`) has NO match arm for
//! either name (they ARE in the serializer registry,
//! `generated/ids.rs:7413-7414`), so any `SetEntityData` carrying them fails
//! with `harness has no codec for entity data WEATHERING_COPPER_STATE`
//! (recorded in `decode_errors`; `assert_healthy` fails). A freshly summoned
//! copper golem syncs NOTHING initially (both accessors sit on their define
//! defaults UNAFFECTED/IDLE and `ServerEntity.sendPairingData` ships only
//! non-default values), so rows that never flip these accessors are safe;
//! the lightning de-oxidation row (`CopperGolem.thunderHit:459-473` forces
//! `entityData.set(..., true)`) and the transport-state rows are BLOCKED by
//! this gap. Minimal isolated patch (NOT applied — suite owner review):
//! add to `read_meta`
//! `"COPPER_GOLEM_STATE" | "WEATHERING_COPPER_STATE" => MetaValue::Int(r.varint()?),`
//! saved as `docs/vanilla-likeness/areas/entities-edge_tax_golem-harness.patch`.
//!
//! # SmolMC surface (mask inventory — re-verified 2026-12-20, UNMASK U1)
//!
//! - `MobKind` = 39 kinds (`crates/sessions/src/replication/mobs.rs:44-172`,
//!   `from_name` :175-219). `snow_golem`/`copper_golem` remain ABSENT → the
//!   family mask STANDS for those legs (mechanism: `from_name` miss →
//!   `commands.summon.failed`).
//! - **iron_golem leg UNMASKED (UNMASK U1, 2026-12-20)**: `MobKind::IronGolem`
//!   is rostered (:66, hostile `is_hostile` :451; `from_name` "iron_golem"
//!   :185) and `/summon` succeeds — dispatch `handlers.rs summon()` :1472-1525,
//!   refusal :1495-1497, peaceful gate :1499-1501 (`difficulty()==0` only;
//!   fixture default EASY=1, `gamerules.rs:185 DEFAULT_DIFFICULTY`, so the
//!   hostile kind is NOT refused), NoAI NBT parsed :1500. The uniform mask
//!   was emergent (the shared `summon` helper's `ok()` precondition panic);
//!   unmasking needed no test-body change. U1 dual-flip outcome: both iron
//!   legs stay RED as genuine defects — IG-01 ingot-heal/repair MISSING
//!   (`IronGolem.mobInteract` :268-287 unmodelled; repair sound never
//!   observed), IG-02 crackiness damage-sound MISSING (`IronGolem.hurtServer`
//!   :212-225 unmodelled; health syncs but `entity.iron_golem.damage` rows
//!   are [] at every crossing) — area doc carries the contracts; stock
//!   witnesses re-verified exact first (2/2 `1 passed`, threads=1).
//! - Classification: the SNOW + COPPER SmolMC legs remain SETUP MASKS
//!   (uniform `commands.summon.failed` at the shared `summon` precondition —
//!   kinds absent from the roster; the copper row is additionally INFRA-
//!   blocked by the harness codec gap above); the IRON legs are unmasked and
//!   defect-red; the stock witnesses carry the executed contract.
//!
//! # Source-backed exclusions (traced, NOT authored)
//!
//! - Iron golem flower offer (`OfferFlowerGoal.canUse`
//!   `world/entity/ai/goal/OfferFlowerGoal.java:32-41`: `isBrightOutside()`
//!   AND `getRandom().nextInt(8000) != 0` → ~1/8000 per goal-check tick):
//!   unbounded RNG with no useful invariant — a bounded window large enough
//!   to be non-flaky (>30k ticks) exceeds the stock step budget, and a small
//!   window would be a conditional pass. Excluded per AUTHORING §3
//!   ("unbounded RNG without useful invariant").
//! - Iron golem persistent-anger EXPIRY (`IronGolem.aiStep:121-124` →
//!   `NeutralMob.updatePersistentAnger(level, true)`
//!   `world/entity/NeutralMob.java:63-79`: with `stayAngryIfTargetPresent
//!   = true` the timer RESTARTS EVERY TICK while a target exists
//!   (`:75-78`), so the expiry branch is unreachable while targeting; the
//!   reachable clears (creative/spectator/peaceful `:93-97`, player death
//!   `:143-151`) are generic player-state mechanics, not golem behaviour.
//!   Persistence across restart (`readPersistentAngerSaveData:39-57`) has no
//!   harness restart facility. Excluded.
//! - Copper golem oxidation progress (`updateWeathering`
//!   `CopperGolem.java:267-289`: first transition ≥ 504000–552000 ticks,
//!   `:66-67,270`) — outside any bounded window; statue conversion
//!   (`canTurnToStatue:291-293`: `random.nextFloat() <= 0.0058F` per tick,
//!   only while OXIDIZED) — per-tick RNG without a guaranteed invariant.
//!   Both excluded; the lightning de-oxidation is INFRA-blocked (above).
//! - Snow golem melt (`aiStep:100-103` via
//!   `EnvironmentAttributes.SNOW_GOLEM_MELTS`
//!   `world/attribute/EnvironmentAttributes.java:60`: default FALSE; set true
//!   only by desert-like biomes `data/worldgen/biome/OverworldBiomes.java
//!   :188,275,306` and the nether dimension type
//!   `data/worldgen/DimensionTypes.java:39`) — the flat test world is a
//!   single non-desert biome; no biome override surface exists. Excluded.

use crate::vanilla_likeness::harness::Event;
use crate::vanilla_likeness::harness::packets::Cb;

pub(super) use super::edge_tax_equine_support::*;

/// `IronGolem.IRON_INGOT_HEAL_AMOUNT` = 25 (`IronGolem.java:56`, used by
/// `mobInteract:276 heal(25.0F)`).
pub(super) const IRON_INGOT_HEAL: f32 = 25.0;

/// `IronGolem.MAX_HEALTH` = 100 (`IronGolem.createAttributes:93`).
pub(super) const IRON_MAX_HEALTH: f32 = 100.0;

/// `SnowGolem.MAX_HEALTH` = 4 (`SnowGolem.createAttributes:68-70`).
pub(super) const SNOW_MAX_HEALTH: f32 = 4.0;

/// `CopperGolem.MAX_HEALTH` = 12 (`CopperGolem.createAttributes:102-104`).
pub(super) const COPPER_MAX_HEALTH: f32 = 12.0;

/// `SnowGolem.DATA_PUMPKIN_ID` wire index (16 — the inventory above;
/// `SnowGolem.java:49,75`). BYTE; default `(byte) 16` (PUMPKIN_FLAG bit 4).
pub(super) const IDX_SNOW_PUMPKIN: u8 = 16;

/// `IronGolem.DATA_FLAGS_ID` wire index (16 — `IronGolem.java:55,89`).
/// BYTE; bit 0 = PlayerCreated (`:298-311`). Default 0 (omitted at pairing).
pub(super) const IDX_IRON_FLAGS: u8 = 16;

/// LivingEntity HEALTH wire index (9 — the declaration-order inventory
/// above; `LivingEntity.java:185` + `SynchedEntityData.java:31,230-245`;
/// live stock probe `probe-water.log`). FLOAT serializer → `MetaValue::Float`.
pub(super) const IDX_HEALTH: u8 = 9;

/// `EquipmentSlot.SADDLE` wire id = 7 (`EquipmentSlot.java:14` — the enum's
/// `id` field; `CopperGolem.EQUIPMENT_SLOT_ANTENNA = SADDLE`,
/// `CopperGolem.java:88`). Equipment rows arrive as
/// `Cb::Equipment { id, slots: Vec<(u8, Stack)> }`.
pub(super) const EQUIP_ANTENNA: u8 = 7;

/// The command-side slot index for an entity's SADDLE/antenna slot:
/// `SlotRanges.java:52` registers `"saddle"` as
/// `EquipmentSlot.SADDLE.getIndex(106)` = 106 + index 0 = **106** — the
/// `/item replace entity <target> saddle with <item>` setup surface.
pub(super) const SLOT_ANTENNA: &str = "saddle";

/// `CopperGolem` honeycomb-wax level-event id: `levelEvent(this, 3003, pos,
/// 0)` (`CopperGolem.java:238`).
pub(super) const LEVEL_EVENT_WAX: i32 = 3003;

/// `CopperGolem` axe-scrape level-event id on the waxed branch:
/// `levelEvent(this, 3004, this.blockPosition(), 0)` (`CopperGolem.java:245`).
pub(super) const LEVEL_EVENT_SCRAPE_WAXED: i32 = 3004;

/// `CopperGolem` axe-scrape level-event id on the de-oxidising branch:
/// `levelEvent(this, 3005, ...)` (`CopperGolem.java:255`).
pub(super) const LEVEL_EVENT_SCRAPE_DEOX: i32 = 3005;

/// `IronGolem.PERSISTENT_ANGER_TIME` = `TimeUtil.rangeOfSeconds(20, 39)`
/// (`IronGolem.java:60`; `util/TimeUtil.java:16-18` → `UniformInt.of(400,
/// 780)` ticks). Documented for the anger exclusion; not asserted (the
/// restarts-every-tick branch makes expiry unreachable while targeting).
pub(super) const ANGER_MIN_TICKS: u64 = 400;
pub(super) const ANGER_MAX_TICKS: u64 = 780;

/// `CopperGolem.WEATHERING_TICK_FROM/TO` = 504000/552000
/// (`CopperGolem.java:66-67`) — the first oxidation wait; documented for the
/// oxidation exclusion.
pub(super) const WEATHERING_MIN_TICKS: u64 = 504_000;
pub(super) const WEATHERING_MAX_TICKS: u64 = 552_000;

/// All `Cb::LevelEvent` rows of one event id: (tick, pos). Area-local reader
/// (the chain has no level-event helper). `Cb::LevelEvent { kind, pos, data,
/// global }` — `harness/packets.rs:1210-1215`.
pub(super) fn level_events(ev: &[Event], kind: i32) -> Vec<(u64, [i32; 3])> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::LevelEvent { kind: k, pos, .. } if k == kind => Some((e.tick, pos)),
            _ => None,
        })
        .collect()
}

/// The LAST equipment row of entity `id` naming the ANTENNA slot (7), or
/// `None` when the slot never synced. Mirrors the allay `equip_slot` reader
/// (area-local copy — the allay helper is private to its slice). An empty
/// stack decodes to `Stack` count 0, so a cleared antenna reads `Some(empty)`.
pub(super) fn antenna_slot(
    ev: &[Event],
    id: i32,
) -> Option<crate::vanilla_likeness::harness::packets::Stack> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::Equipment { id: i, slots } if *i == id => slots
            .iter()
            .find(|(s, _)| *s == EQUIP_ANTENNA)
            .map(|(_, st)| st.clone()),
        _ => None,
    })
}

/// Self-check: the wire indices and slot constants the scenarios assert.
#[test]
fn edge_tax_golem_support_self_check() {
    // SnowGolem pumpkin / IronGolem flags: the first accessor after
    // Entity(0-7)+LivingEntity(8-14)+Mob(15).
    assert_eq!((IDX_SNOW_PUMPKIN, IDX_IRON_FLAGS), (16, 16));
    // LivingEntity HEALTH (declaration order, NOT define-call order).
    assert_eq!(IDX_HEALTH, 9);
    // EquipmentSlot.SADDLE wire id and the /item replace slot index.
    assert_eq!(EQUIP_ANTENNA, 7);
    assert_eq!(SLOT_ANTENNA, "saddle");
    // The three copper level-event ids (CopperGolem.java:238,245,255).
    assert_eq!(
        (
            LEVEL_EVENT_WAX,
            LEVEL_EVENT_SCRAPE_WAXED,
            LEVEL_EVENT_SCRAPE_DEOX
        ),
        (3003, 3004, 3005)
    );
    // IronGolem.IRON_INGOT_HEAL_AMOUNT and the three max-health attributes.
    assert_eq!(IRON_INGOT_HEAL, 25.0);
    assert_eq!(
        (IRON_MAX_HEALTH, SNOW_MAX_HEALTH, COPPER_MAX_HEALTH),
        (100.0, 4.0, 12.0)
    );
}
