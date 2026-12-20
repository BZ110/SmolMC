//! `entities::edge_tax_boss_dragon_support` — shared fixtures and
//! observation helpers for the `edge_tax_boss_dragon_*` slice: the Ender
//! Dragon MINIMAL fight slice reachable from the flat overworld
//! (`smolmc-flat`, `reference_server.py` world). Status: **Awaiting
//! validation**.
//!
//! # Feasibility trace (what the flat overworld proves reachable)
//!
//! `/summon minecraft:ender_dragon` has NO dimension gate:
//! `server/commands/SummonCommand.java` `createEntity` only checks
//! `Level.isInSpawnableBounds` and peaceful (`commands.summon.failed.
//! peaceful`); `EntityType.Builder` defaults `allowedInPeaceful = true`
//! (`world/entity/EntityType.java:528`) and the ENDER_DRAGON registration
//! (`world/entity/EntityTypes.java:215`, MobCategory.MONSTER, fireImmune,
//! sized 16x8, clientTrackingRange 10) does not call `notInPeaceful()`. The
//! dragon's lazy `dragonFight` lookup
//! (`world/entity/boss/enderdragon/EnderDragon.java:163-174`) binds only
//! when `serverLevel.getDragonFight() != null && uuid matches` — and
//! `dragonFight` is created ONLY for dimensions with
//! `dimensionType().hasEnderDragonFight()` (`server/level/ServerLevel.java:270-273`,
//! the End). In the overworld `dragonFight` stays NULL forever, which is
//! exactly what makes the following paths reachable and deterministic:
//!
//! - Phase starts HOVERING (`EnderDragonPhaseManager` ctor sets HOVERING,
//!   `phases/EnderDragonPhaseManager.java:16-19`; DATA_PHASE default
//!   `HOVERING.getId()` = 10, `EnderDragon.java:149`). Phase ids from
//!   `phases/EnderDragonPhase.java` creation order: HOLDING_PATTERN 0,
//!   STRAFE_PLAYER 1, LANDING_APPROACH 2, LANDING 3, TAKEOFF 4,
//!   SITTING_FLAMING 5, SITTING_SCANNING 6, SITTING_ATTACKING 7,
//!   CHARGING_PLAYER 8, DYING 9, HOVERING 10.
//! - `DragonHoverPhase.isSitting()` returns TRUE
//!   (`phases/DragonHoverPhase.java:26-29`) — a freshly summoned overworld
//!   dragon is "sitting".
//! - Damage gate (`EnderDragon.java:484-512` `hurt(level, part, src, dmg)`):
//!   DYING phase → false; non-head/neck part → `dmg/4 + min(dmg, 1)`;
//!   `dmg < 0.01` → false; only `src.getEntity() instanceof Player` OR
//!   `src.is(DamageTypeTags.ALWAYS_HURTS_ENDER_DRAGONS)` applies damage
//!   (`reallyHurt`), but the method still returns TRUE when dmg >= 0.01
//!   without applying it. `hurtServer` routes through the BODY part
//!   (`:514-517`). ALWAYS_HURTS_ENDER_DRAGONS = `#minecraft:is_explosion`
//!   (`unz/data/minecraft/tags/damage_type/always_hurts_ender_dragons.json`)
//!   which contains fireworks/explosion/player_explosion/
//!   bad_respawn_point (`.../is_explosion.json`).
//! - Sitting-damage accumulation (`:500-505`): while sitting, each applied
//!   hit adds `healthBefore - health` to `sittingDamageReceived`; when that
//!   exceeds `0.25 * maxHealth` = 50.0 (STRICT `>`, `:502`,
//!   SITTING_ALLOWED_DAMAGE_PERCENTAGE 0.25 `:63`) the phase becomes
//!   TAKEOFF (`phases/DragonTakeoffPhase.java` — `isSitting()` false via
//!   `AbstractDragonPhaseInstance.java:23-26`).
//! - Killing blow (`:524-530` `handleKillingBlow`): only when NOT sitting —
//!   `setHealth(1)` + DYING phase; the base `dead` flag is never set
//!   (override does not call super, `LivingEntity.java:1618-1620`).
//! - Death by damage while sitting: `LivingEntity.hurtServer` death branch
//!   (`LivingEntity.java:1331-1341`) → `die(source)` (`:1581-1615`) →
//!   `handleKillingBlow` (no-op while sitting) → `gameEvent(ENTITY_DIE)` +
//!   loot + `broadcastEntityEvent(3)` — the CLIENT-visible death signal is
//!   the EntityEvent status 3 packet, NOT a game-event packet
//!   (`ClientboundGameEventPacket.Type` ids are 0-13 only; ENTITY_DIE is
//!   id 16 in the listener registry,
//!   `world/level/gameevent/GameEvent.java:33`,
//!   DEFAULT_NOTIFICATION_RADIUS 16 `:76`).
//! - `tickDeath` (`:551-615`) runs from `LivingEntity.baseTick` while
//!   `isDeadOrDying()` (health <= 0, `LivingEntity.java:476-478`,
//!   `:1245-1247`): `dragonDeathTime++`; at == 1 `globalLevelEvent(1028,
//!   blockPosition, 0)` (gated by `GLOBAL_SOUND_EVENTS`, default true,
//!   `ServerLevel.java:1145-1152`, players within 32 blocks); `xpCount` =
//!   500 because `dragonFight == null` (the 12000 branch `:567-569` needs
//!   a fight); orbs at `dragonDeathTime > 150 && %5 == 0 && MOB_DROPS`
//!   award `floor(500 * 0.08)` = 40 (ticks 155,160,...,200 → 10 awards),
//!   then at >= 200 award `floor(500 * 0.2)` = 100, `remove(KILLED)`.
//!   Splitting (`world/entity/ExperienceOrb.java:210-219` +
//!   `getExperienceValue :357-359`): 40 → 37+3 (two orbs), 100 → 73+17+7+3
//!   (four orbs). `tryMergeToExisting`/`scanForMerges` can MERGE orbs
//!   (id%40 + value match) and the merge bumps the PRIVATE `count` field
//!   (`:45,232,249`) WITHOUT re-syncing `DATA_VALUE` — so the WIRE orb sum
//!   can fall below 500 (gate-3 observed 497). The authoritative XP total
//!   is what the player GAINS on collection: `playerTouch` →
//!   `giveExperiencePoints` per count unit (`:300-318`;
//!   `Player.java:1487-1491`). During the death sequence the fixture keeps
//!   the player 12 blocks away (no attraction, `ExperienceOrb.java:167`);
//!   the lethal scenario teleports in at the end to collect every orb.
//! - DYING phase server tick (`phases/DragonDeathPhase.java:37-53`): target
//!   = heightmap podium `EnderDragonFight.getPodiumLocation(fightOrigin)`;
//!   `fightOrigin` = BlockPos.ZERO in the overworld (`EnderDragon.java:95`,
//!   `END_PODIUM_LOCATION = BlockPos.ZERO`
//!   `world/level/dimension/end/EnderDragonFight.java:83,145-147`); keeps
//!   health 1 while `100 <= distSq <= 22500` and no collision, else sets 0.
//!   A dragon summoned >150 blocks from the origin podium dies on the first
//!   DYING tick; one summoned nearer flies toward the podium.
//! - `/kill` → `EnderDragon.kill` override (`:540-548`): immediate
//!   `remove(KILLED)` + `gameEvent(ENTITY_DIE)` (listener event, not a
//!   client packet) — NO `tickDeath`, NO EntityEvent 3, NO LevelEvent 1028,
//!   NO XP orbs.
//! - Crystals: `/summon minecraft:end_crystal` (registration
//!   `EntityTypes.java:217`, MISC, noLootTable, sized 2x2).
//!   `EnderDragon.checkCrystals` (`:373-401`): `nearestCrystal` re-scans
//!   with `random.nextInt(10) == 0` (10%/tick RNG) over
//!   `getBoundingBox().inflate(32)`; while `nearestCrystal != null &&
//!   !removed && tickCount % 10 == 0 && health < maxHealth` → `setHealth(+1)`.
//!   `EndCrystal.hurtServer` (`EndCrystal.java:87-105`): any non-dragon,
//!   non-invulnerable source removes it and explodes
//!   `(6.0F, false, ExplosionInteraction.BLOCK)` unless the source is
//!   already IS_EXPLOSION; `onDestroyedBy` only forwards to the fight
//!   (null in the overworld → the dragon's `onCrystalDestroyed` head-damage
//!   path `EnderDragon.java:901-916` is End-only and excluded).
//!   `EndCrystal.tick` (`:53-67`) places fire ONLY when
//!   `serverLevel.getDragonFight() != null` → overworld exclusion.
//! - Effects: `EnderDragon.addEffect` returns false unconditionally
//!   (`:936-938`) → `EffectCommands.giveEffect` tracker sees zero non-zero
//!   results → `throwIfZero` throws `commands.effect.give.failed`
//!   (`server/commands/EffectCommands.java:29,74-91`,
//!   `CommandResponseTracker.java:105-110`).
//! - NO boss bar: `EnderDragon` has no `ServerBossEvent` anywhere in its
//!   source (grep of `world/entity/boss/enderdragon/*.java` — only
//!   `EnderDragonFight.init` creates one, End-only).
//! - Knockback: `EnderDragon.knockback` override ignores knockback while
//!   sitting (`:532-537`); the wing/neck `knockBack`/`hurt` contact damage
//!   (`:403-442`, called from `aiStep :291-296` when `!wasHurtRecently`)
//!   only deals its 5.0/10.0 damage when the phase is NOT sitting — the
//!   overworld sitting window makes it push-only, and post-takeoff flight
//!   geometry is RNG-dependent → excluded (see LIMITS).
//! - Sound: growl (`aiStep :157-160`) and flap (`onFlap :139-143`) are
//!   `isClientSide()`-only → never sent by the server → excluded.
//!
//! # Excluded branches (source-backed reasons)
//!
//! - `EnderDragonFight` binding and everything fight-driven (crystal
//!   respawn/portal/egg, `dragonUUID` match, 12000 XP, boss music/fog,
//!   `onCrystalDestroyed`): need `ServerLevel.getDragonFight() != null`
//!   (End-only, `ServerLevel.java:270-273`).
//! - LANDING/SITTING_*/CHARGING_PLAYER/STRAFE_PLAYER/LANDING_APPROACH
//!   phases and `HOLDING_PATTERN` patrol: entered only via
//!   `EnderDragonFight.updateDragon` or TAKEOFF→HOLDING_PATTERN transition
//!   whose flight path is RNG-dependent (`DragonTakeoffPhase.doServerTick`
//!   → `findClosestNode`/`findPath` over the 24-node graph with
//!   `random.nextFloat()*20` y-offsets) — not bounded-deterministically
//!   observable in the overworld.
//! - `checkDespawn` empty override (`:836-837`): would need the despawn
//!   machinery + a multi-thousand-tick window; low value, skipped.
//! - Movement/flap physics (`aiStep :176-260`): zero-packet species
//!   (already pinned by `attr_base_matrix.rs:82,448-459,682,707` — do not
//!   repeat), flight is RNG-dependent.
//! - Save-data keys `DragonPhase`/`DragonDeathTime`/
//!   `sitting_damage_received` (`:818-834`): persistence area, not this
//!   slice.
//!
//! # Dedup (existing coverage — NOT repeated here)
//!
//! - `attr_base_matrix.rs:268-270,448-459`: dragon attributes (200 HP, no
//!   attack_damage) + the zero-packet movement-sync note.
//! - `edge_proj3_stock.rs:823`: dragon-FIREBALL AreaEffectCloud SPAWN only.
//! - `edge_sync2_rows.rs:495`, `edge_evt_catalog.rs`: dragon-fireball rows.
//!
//! # Limits
//!
//! - UNMASK U11 (2026-12-20, base `0e4e320`): the dragon IS in the current
//!   39-kind `MobKind` roster (`replication/mobs.rs:123-126` variant,
//!   `from_name` :203, hostile :461; max_health 200 :364-365), so
//!   `/summon minecraft:ender_dragon` SUCCEEDS on SmolMC (refusal for
//!   unknown kinds is `commands.summon.failed` `commands/handlers.rs:1505-1507`;
//!   peaceful refusal :1509-1511 — default difficulty 1 = EASY,
//!   `gamerules.rs:185`, does not trigger). The old uniform
//!   `commands.summon.failed` setup mask (2026-12-15 D1) is RETIRED: the
//!   emergent `summon()`-helper mask self-lifts with zero test-body change
//!   (U1 precedent). What remains on the SmolMC side:
//!   - mechanic-absent rows stay DEFECT RED (contract carried; e.g. the
//!     DATA_PHASE/sitting-threshold/death-sequence/crystal-heal mechanics
//!     have no SmolMC implementation — grep-verified absent at the pin);
//!   - three rows are SETUP-BLOCKED on an absent surface and carry U2
//!     re-masks (stock no-ops, assertions untouched): `dragon_dying_phase_
//!     gates_damage` (CELL_FAR 80.5 > the 48-block harness tracking window)
//!     and `dragon_crystal_out_of_range_no_heal` (CRYSTAL_FAR 60.5 > 48) via
//!     [`require_dragon_far_tracking_window`], and
//!     `dragon_crystal_destruction_explodes_and_hurts_dragon` (the EN_CRYSTAL
//!     gap: `/damage` cannot target a crystal — [`require_crystal_damage_targeting`]).
//!   The STOCK witnesses carry the contract for all 13 rows.
//! - Single-RNG outcomes are never asserted: crystal `nearestCrystal`
//!   discovery (10%/tick), orb merge counts (`scanForMerges`), takeoff
//!   flight paths. Bounded windows + invariants only.
//! - Explosion damage from a destroyed crystal is not exactly derivable
//!   (Exposure ray-trace through the dragon's 16x8 body) — only the strict
//!   decrease invariant is asserted there.

use super::edge_drops_support::cmd;
use super::edge_spawn_support::{Env, setup, step_until};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;

// ---------------------------------------------------------------------------
// Source-derived constants (citations in the module doc above)
// ---------------------------------------------------------------------------

/// `EnderDragonPhase.java` creation order ids.
pub(super) const PHASE_HOLDING_PATTERN: i32 = 0;
pub(super) const PHASE_TAKEOFF: i32 = 4;
pub(super) const PHASE_DYING: i32 = 9;
pub(super) const PHASE_HOVERING: i32 = 10;

/// `EnderDragon.DATA_PHASE` wire index: Entity defines 8 accessors
/// (`world/entity/Entity.java:338-345`, indices 0-7), LivingEntity 7
/// (`LivingEntity.java` defineSynchedData, 8-14; health = index 9 as pinned
/// by `pairing.rs`), Mob 1 (`Mob.java:310`, index 15), EnderDragon 1
/// (`EnderDragon.java:147-150`, index 16). Class-tree order follows static
/// init order (`util/ClassTreeIdRegistry.java` `define`).
pub(super) const DATA_HEALTH: u8 = 9;
pub(super) const DATA_PHASE: u8 = 16;
/// `ExperienceOrb.DATA_VALUE` is the first accessor after Entity's eight
/// (`edge_drops_support.rs` DATA_8).
pub(super) const DATA_ORB_VALUE: u8 = 8;

/// `EnderDragon.java:126-128` MAX_HEALTH 200.0.
pub(super) const MAX_HEALTH: f32 = 200.0;
/// SITTING_ALLOWED_DAMAGE_PERCENTAGE 0.25 (`EnderDragon.java:63`) * 200.
pub(super) const SITTING_THRESHOLD: f32 = 50.0;
/// `tickDeath` xpCount for `dragonFight == null` (`EnderDragon.java:565-569`).
pub(super) const DEATH_XP_TOTAL: i32 = 500;
/// `globalLevelEvent(1028, ...)` at `dragonDeathTime == 1` (`:578-580`).
pub(super) const LEVEL_EVENT_DRAGON_DEATH: i32 = 1028;
/// `broadcastEntityEvent(this, (byte) 3)` in `LivingEntity.die`
/// (`LivingEntity.java:1611`).
pub(super) const ENTITY_EVENT_DYING: i32 = 3;

/// Fixture cell: 12 blocks from spawn — outside the 8-block orb attraction
/// radius (`ExperienceOrb.java:167`), inside the 32-block level-event
/// radius (`ServerLevel.java:1150`) and the tracking range.
pub(super) const CELL: [f64; 3] = [12.5, 64.0, 0.5];
/// Cell far enough that the DYING-phase target (`distSq >= 22500` →
/// immediate health 0) stays out of the way while the dragon is still
/// tracked (clientTrackingRange 10 chunks).
pub(super) const CELL_FAR: [f64; 3] = [80.5, 64.0, 0.5];

// ---------------------------------------------------------------------------
// Observation helpers
// ---------------------------------------------------------------------------

/// A spawned dragon as observed by the client.
#[derive(Clone, Debug)]
pub(super) struct DragonInfo {
    pub tick: u64,
    pub id: i32,
    pub uuid: [u8; 16],
    pub pos: [f64; 3],
}

/// The AddEntity of `kind` in `ev` (exactly one expected for a fresh
/// scenario), with its arrival tick.
pub(super) fn added_of(ev: &[Event], kind: &str) -> Vec<(u64, i32, [u8; 16], [f64; 3])> {
    let want = vanilla::entity_type(kind);
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::AddEntity {
                id,
                uuid,
                kind: k,
                pos,
                ..
            } if *k == want => Some((e.tick, *id, *uuid, *pos)),
            _ => None,
        })
        .collect()
}

/// Ticks of every `RemoveEntities` packet naming `id`.
pub(super) fn remove_ticks(ev: &[Event], id: i32) -> Vec<u64> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::RemoveEntities { ids } if ids.contains(&id) => Some(e.tick),
            _ => None,
        })
        .collect()
}

/// Every synched-data row `(tick, index, value)` for entity `id`.
pub(super) fn data_rows(ev: &[Event], id: i32) -> Vec<(u64, u8, MetaValue)> {
    ev.iter()
        .flat_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == id => values
                .iter()
                .map(|(k, v)| (e.tick, *k, v.clone()))
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        })
        .collect()
}

/// Health rows (`DATA_HEALTH`, Float) for the dragon, in arrival order.
pub(super) fn health_rows(ev: &[Event], id: i32) -> Vec<(u64, f32)> {
    data_rows(ev, id)
        .into_iter()
        .filter(|(_, k, v)| *k == DATA_HEALTH && matches!(v, MetaValue::Float(_)))
        .map(|(t, _, v)| match v {
            MetaValue::Float(f) => (t, f),
            _ => unreachable!(),
        })
        .collect()
}

/// DATA_PHASE rows (Int) for the dragon, in arrival order.
pub(super) fn phase_rows(ev: &[Event], id: i32) -> Vec<(u64, i32)> {
    data_rows(ev, id)
        .into_iter()
        .filter(|(_, k, v)| *k == DATA_PHASE && matches!(v, MetaValue::Int(_)))
        .map(|(t, _, v)| match v {
            MetaValue::Int(i) => (t, i),
            _ => unreachable!(),
        })
        .collect()
}

/// `EntityEvent` rows for `id` (`Cb::EntityEvent { id, event }`).
pub(super) fn entity_event_rows(ev: &[Event], id: i32) -> Vec<(u64, i8)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityEvent { id: i, event } if *i == id => Some((e.tick, *event)),
            _ => None,
        })
        .collect()
}

/// ExperienceOrb AddEntity values in `ev` (DATA_ORB_VALUE Int from the
/// pairing data row that follows each AddEntity).
pub(super) fn orb_values(ev: &[Event]) -> Vec<(u64, i32, i32)> {
    let want = vanilla::entity_type("experience_orb");
    let mut out = Vec::new();
    for (tick, id) in ev.iter().filter_map(|e| match &e.pkt {
        Cb::AddEntity { id, kind: k, .. } if *k == want => Some((e.tick, *id)),
        _ => None,
    }) {
        let v = data_rows(ev, id)
            .into_iter()
            .find(|(_, k, _)| *k == DATA_ORB_VALUE)
            .and_then(|(_, _, v)| match v {
                MetaValue::Int(i) => Some(i),
                _ => None,
            });
        if let Some(v) = v {
            out.push((tick, id, v));
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Fixture
// ---------------------------------------------------------------------------

/// Daytime survival setup (the dragon has no sun-burn interaction — it is
/// `fireImmune`, `EntityTypes.java:215` — but daytime keeps undead from
/// burning around the fixture and matches `Spec::survival()`).
pub(super) fn env() -> Env {
    Env {
        natural: false,
        time: 1000,
        creative: false,
    }
}

/// Joins the operator and applies [`env`]. No difficulty pinning: the
/// dragon registration does not call `notInPeaceful()`
/// (`EntityTypes.java:215`, `EntityType.java:528`), so summoning succeeds
/// at every difficulty (unlike the Wither slice).
pub(super) async fn dragon_setup(b: &Backend) -> Client {
    setup(b, env()).await
}

/// U2 setup mask (UNMASK U11): the far-cell rows. The harness fixture pins
/// `service.settings.view_distance = 3` (`harness/mod.rs:523`), so the
/// entity tracker (`replication.rs` `tracks_entity` :81-93 =
/// `min(MOB_TRACKING_CHUNKS*16, view*16)` = `min(160, 48)` = 48 blocks,
/// `replication.rs:71`) never replicates an entity beyond it: `CELL_FAR`
/// 80.5 / `CRYSTAL_FAR` 60.5 blocks from HOME `(0.5, 64.0, 0.5)`
/// (`edge_spawn_support.rs:41-43`) never pair an AddEntity, so the
/// `summon` helper's bounded wait fails — BLOCKED AT SETUP, never a
/// behavioral verdict (U5 blaze S5 precedent, same formula; stock runs
/// the vanilla default `view-distance=10` → 128 ≥ 80, replicating fine).
/// This is a harness-fixture limit (INFRA), NOT a production tracking
/// defect — at `view_distance >= 6` the 48-block window grows past 80.
/// Per the U2 ruling (setup-blocked rows are mask territory) the SmolMC
/// side is re-masked here; the assertions are untouched and
/// stock-witnessed.
pub(super) fn require_dragon_far_tracking_window(b: &Backend, what: &str) {
    if !b.is_stock() {
        panic!(
            "SETUP MASK (ENT-edge_dragon-u11, far-cell tracking window): \
             edge_tax_boss_dragon {what} — the far geometry exceeds the \
             harness entity-tracking window (view_distance = 3 -> 48 \
             blocks, harness/mod.rs:523; replication.rs tracks_entity \
             min(160,48)=48 < 80/60), so the summon AddEntity never pairs \
             and the row never executes; stock witnesses carry the \
             contract (vanilla default view-distance=10 replicates)"
        );
    }
}

/// U2 setup mask (UNMASK U11, EN_CRYSTAL gap): the crystal-destruction
/// row's action is `/damage @e[type=minecraft:end_crystal,limit=1] 1`,
/// which SmolMC CANNOT issue against a crystal: `/damage` target
/// resolution for mobs (`commands/combat.rs` `selector_mob` :29-46)
/// resolves `Filter::Type` via `MobKind::from_name` ONLY, and
/// `end_crystal` is a `Summoned::EndCrystal` special
/// (`commands/handlers.rs:1361-1363`), absent from the 39-kind roster;
/// the control API routes only SmallFireball/WitherSkull/EvokerFangs
/// (`lib.rs` `spawn_mob_configured` :1504-1506) — no end_crystal path.
/// The crystal summons and simulates fine; only the damage TARGETING
/// surface is absent, so the row never executes on SmolMC — BLOCKED AT
/// SETUP (U2 ruling). Stock witnesses carry the contract
/// (`EndCrystal.hurtServer` removal + explosion, `EndCrystal.java:87-105`).
pub(super) fn require_crystal_damage_targeting(b: &Backend, what: &str) {
    if !b.is_stock() {
        panic!(
            "SETUP MASK (ENT-edge_dragon-u11, EN_CRYSTAL /damage targeting \
             gap): edge_tax_boss_dragon {what} — /damage mob-target \
             resolution is MobKind-only (commands/combat.rs selector_mob \
             :29-46) and end_crystal is a Summoned special outside the \
             roster (commands/handlers.rs:1361-1363); the control API \
             routes only 3 projectile types (lib.rs:1504-1506), so the \
             row's action is not issuable on SmolMC and the row never \
             executes; stock witnesses carry the contract"
        );
    }
}

/// `/summon minecraft:<kind> <pos>` + AddEntity wait; returns the first
/// observed specimen. Since UNMASK U11 both `ender_dragon` (MobKind roster,
/// `mobs.rs:123-126/:203`) and `end_crystal` (`summoned()` surface,
/// `commands/handlers.rs:1361-1363`) summon successfully on SmolMC; the
/// AddEntity wait still enforces the 48-block harness tracking window
/// (U2 re-mask territory beyond it — see [`require_dragon_far_tracking_window`]).
pub(super) async fn summon(b: &Backend, c: &Client, kind: &str, pos: [f64; 3]) -> DragonInfo {
    let mark = c.mark();
    cmd(
        b,
        c,
        &format!("summon minecraft:{kind} {} {} {}", pos[0], pos[1], pos[2]),
        "commands.summon.success",
    )
    .await;
    let want = vanilla::entity_type(kind);
    step_until(b, c, mark, 20, &format!("{kind} AddEntity"), |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind: k, .. } if k == want))
    })
    .await;
    let ev = c.events_since(mark);
    let (t, id, uuid, p) = added_of(&ev, kind)
        .into_iter()
        .next()
        .expect(&format!("summon: {kind} AddEntity"));
    DragonInfo {
        tick: t,
        id,
        uuid,
        pos: p,
    }
}

/// `/damage <sel> <amount> <type> by @s` — a PLAYER-sourced DamageSource
/// (`server/commands/DamageCommand.java` `by` branch:
/// `new DamageSource(type, entity)`), which passes the
/// `source.getEntity() instanceof Player` gate (`EnderDragon.java:496`).
pub(super) async fn damage_by_player(b: &Backend, c: &Client, sel: &str, amount: f32) {
    cmd(
        b,
        c,
        &format!("damage {sel} {amount} minecraft:mob_attack by @s"),
        "commands.damage.success",
    )
    .await;
}

/// `/damage <sel> <amount>` with NO `by` → `damageSources().generic()`
/// (no source entity) — the dragon must NOT take damage from it
/// (`EnderDragon.java:496` gate) but the command still reports success
/// because `hurt` returns true for dmg >= 0.01 (`:493-509`).
pub(super) async fn damage_no_source(b: &Backend, c: &Client, sel: &str, amount: f32) {
    cmd(
        b,
        c,
        &format!("damage {sel} {amount}"),
        "commands.damage.success",
    )
    .await;
}

/// The dragon selector naming exactly one dragon.
pub(super) fn dragon_sel() -> String {
    "@e[type=minecraft:ender_dragon,limit=1]".to_string()
}

/// Fails the test listing the observed health/phase rows when the expected
/// single row is absent.
pub(super) fn require_row<'a>(rows: &'a [(u64, f32)], what: &str, ev: &[Event]) -> &'a (u64, f32) {
    rows.first()
        .unwrap_or_else(|| panic!("EXPECTED {what}; no such row:\n{}", fmt_events(ev)))
}
