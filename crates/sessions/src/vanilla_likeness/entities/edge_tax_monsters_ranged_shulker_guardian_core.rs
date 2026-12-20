//! `edge_tax_monsters_ranged_shulker_guardian_core` — the SHULKER + GUARDIAN
//! slice scenarios (T1 shulker state wire/lifecycle/arrow-immunity/ambient +
//! T2 guardian ambient dichotomy, elder `killed_by_player` loot gate and the
//! elder 1200-tick effect cadence). Status: AWAITING VALIDATION (every case;
//! the stock witnesses carry the contract). U8 UNMASK WAVE (2026-12-20, base
//! ecbdab1): the uniform summon mask was EMERGENT (the shared summon
//! helper's success-reply precondition) and SELF-DISSOLVED — all three
//! kinds are LIVE at the 39-kind roster, so every row now executes to its
//! first absent production surface (see the support mask inventory and the
//! area doc's per-row outcomes). Zero assertion change (comment-only wave).
//!
//! All expectations come from `unz/net/minecraft/world/entity/monster/
//! Shulker.java`, `Guardian.java`, `ElderGuardian.java`,
//! `world/entity/projectile/arrow/AbstractArrow.java`, `Mob.java`,
//! `LivingEntity.java`, `server/level/ServerEntity.java` and the loot tables
//! / tags under `unz/data/`; citations inline and in the support header.

use super::edge_spawn_support::summon;
use super::edge_tax_monsters_ranged_shulker_guardian_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const OP_SH: &str = "TaxSh1";
const OP_GU: &str = "TaxGu1";

dual!(
    sc_shulker_summon_nbt_face_peek_color_sync_wire_indices /
    stock_shulker_summon_nbt_face_peek_color_sync_wire_indices =>
        shulker_summon_nbt_face_peek_color_sync_wire_indices();
    sc_shulker_aggro_opens_shoots_closes_with_synched_peek_and_bullet /
    stock_shulker_aggro_opens_shoots_closes_with_synched_peek_and_bullet =>
        shulker_aggro_opens_shoots_closes_with_synched_peek_and_bullet();
    sc_shulker_closed_immune_to_arrow_open_takes_two_damage /
    stock_shulker_closed_immune_to_arrow_open_takes_two_damage =>
        shulker_closed_immune_to_arrow_open_takes_two_damage();
    sc_shulker_first_ambient_suppressed_when_closed_plays_when_open /
    stock_shulker_first_ambient_suppressed_when_closed_plays_when_open =>
        shulker_first_ambient_suppressed_when_closed_plays_when_open();
    sc_shulker_kill_drops_one_shell_stack_or_none_and_no_xp /
    stock_shulker_kill_drops_one_shell_stack_or_none_and_no_xp =>
        shulker_kill_drops_one_shell_stack_or_none_and_no_xp();
    sc_guardian_first_ambient_is_land_variant_on_dry_land /
    stock_guardian_first_ambient_is_land_variant_on_dry_land =>
        guardian_first_ambient_is_land_variant_on_dry_land();
    sc_guardian_ambient_is_water_variant_in_water /
    stock_guardian_ambient_is_water_variant_in_water =>
        guardian_ambient_is_water_variant_in_water();
    sc_elder_guardian_player_kill_drops_wet_sponge_kill_drops_none /
    stock_elder_guardian_player_kill_drops_wet_sponge_kill_drops_none =>
        elder_guardian_player_kill_drops_wet_sponge_kill_drops_none();
    sc_elder_guardian_emits_effect_and_minning_fatigue_once_per_1200_ticks /
    stock_elder_guardian_emits_effect_and_minning_fatigue_once_per_1200_ticks =>
        elder_guardian_emits_effect_and_minning_fatigue_once_per_1200_ticks();
);

// ---------------------------------------------------------------------------
// Local helpers (area-local; the chain has no positional-sound attribution)
// ---------------------------------------------------------------------------

/// `entity.<name>` sounds emitted from the STATIC position `cell`.
///
/// Entity sounds are POSITIONAL in this build: `Entity.playSound`
/// (`Entity.java:1604-1607`) calls `level().playSound(null, getX(),
/// getY(), getZ(), ...)` — there is NO `ClientboundSoundEntityPacket` for
/// `makeSound` (live gate-3 probe: the shulker hurt/open sounds arrived as
/// `Cb::Sound`, ids 1475/1476). The wire ints are `floor(pos·8)`
/// (`ClientboundSoundPacket.java:14` `LOCATION_ACCURACY = 8.0F`, `:27-28`),
/// so attribution is by (sound id, truncated position). Every cell in this
/// slice is an exact multiple of 1/8 (`.5`/`.0` coordinates) and the mobs
/// are static (shulkers: `getDeltaMovement` = ZERO `Shulker.java:332-334`
/// + NoAI; the gate-3 log shows zero-delta MoveEntity rows), so the
/// truncation is exact; the 1/8 margin covers any fractional drift.
fn entity_sounds(
    ev: &[crate::vanilla_likeness::harness::Event],
    name: &str,
    cell: [f64; 3],
) -> Vec<(u64, f32, f32)> {
    sounds_named(ev, name)
        .into_iter()
        .filter_map(|(t, pkt)| match pkt {
            Cb::Sound {
                pos, volume, pitch, ..
            } if (0..3).all(|k| (f64::from(pos[k]) / 8.0 - cell[k]).abs() < 0.13) => {
                Some((t, volume, pitch))
            }
            _ => None,
        })
        .collect()
}

/// DATA_8 (ItemEntity.DATA_ITEM / ExperienceOrb-free) stacks of item entity
/// `id` as (tick, NUMERIC item registry id, count) — numeric identity per
/// the enderman-slice R4 lesson.
fn item_stacks(ev: &[crate::vanilla_likeness::harness::Event], id: i32) -> Vec<(u64, i32, i32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == id => {
                values.iter().find_map(|(k, v)| match v {
                    MetaValue::Stack(s) if *k == DATA_8 => Some((e.tick, s.item, s.count)),
                    _ => None,
                })
            }
            _ => None,
        })
        .collect()
}

/// `/damage <targets> <amount> minecraft:generic by <op>` — the
/// `DamageCommand.register` `by` form (source entity = op; reply
/// `commands.damage.success`; same pattern the enderman slice uses).
fn damage_by(op: &str, kind: &str, amount: f64) -> String {
    format!("damage @e[type=minecraft:{kind},limit=1] {amount} minecraft:generic by {op}")
}

// ---------------------------------------------------------------------------
// S1 — shulker synched-data wire (16/17/18)
// ---------------------------------------------------------------------------

/// VANILLA: `Shulker.defineSynchedData` (`world/entity/monster/
/// Shulker.java:147-152`) defines `DATA_ATTACH_FACE_ID` (DIRECTION, wire
/// 16), `DATA_PEEK_ID` (BYTE, 17), `DATA_COLOR_ID` (BYTE, 18) after the
/// Mob chain (index derivation in the support header). Defaults:
/// `DEFAULT_ATTACH_FACE = Direction.DOWN` (`:87` → 3D data value 0,
/// `Direction.java:34`), `DEFAULT_PEEK = 0` (`:86`), `DEFAULT_COLOR =
/// NO_COLOR = 16` (`:81`). `/summon` NBT `AttachFace`/`Peek`/`Color` are
/// read by `readAdditionalSaveData` (`:164-169`) — `AttachFace` via
/// `Direction.LEGACY_ID_CODEC` (a BYTE tag, `Direction.java:41-44`),
/// `Peek`/`Color` via `getByteOr`. `SummonCommand.createEntity` →
/// `EntityType.loadEntityRecursive` applies the NBT before the first tick.
/// PATH: operator `setblock 20 64 9 stone` (the NORTH neighbour cell — the
/// attachment surface `Shulker.tick` `:182-184` re-checks every tick), then
/// `/summon minecraft:shulker` twice (default + NBT
/// `{AttachFace:2b,Peek:100b,Color:4b}`), both NoAI so no goal can move
/// the raw values → SetEntityData/AddEntity carries 16/17/18.
/// EXPECT: default shulker: NO rows at 16/17/18 (every value equals its
/// default — pairing syncs non-default values only); NBT shulker:
/// `Direction(2)` (NORTH) at 16, `Byte(100)` at 17, `Byte(4)` at 18 —
/// exact, unanimated (raw values), and the positive control that the
/// window observes synched data at all.
/// WHY: the wire value of a DIRECTION is `get3DDataValue` (`Direction.java
/// :39` idMapper); NO_COLOR 16 is the sentinel for "no variant"
/// (`Shulker.java:81,598-602` `getColor` maps 16 → null). NoAI pins the
/// values: `ShulkerPeekGoal` (`:727-730`) would re-sample peek with
/// p=1/20 per tick otherwise.
/// DETECTS: wrong wire indices, wrong default face/color, NBT not applied
/// at summon, peek/color byte encoding drift.
/// LIMITS: NoAI shulkers cannot exercise goals — the goal-driven peek
/// surface is the lifecycle row (S2).
async fn shulker_summon_nbt_face_peek_color_sync_wire_indices(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_SH, OP_FAR).await;
    // NORTH attachment only survives with an actual attachable surface to
    // the north: `Shulker.tick` (`Shulker.java:182-184`) re-checks
    // `canStayAt(blockPosition, attachFace)` every tick and calls
    // `findNewAttachment()` (`:200-208`) — with no wall, the mid-air NBT
    // shulker falls back to the floor attachment DOWN (round-2 probe: the
    // raw `AttachFace:2b` arrived as `Direction(0)`). A stone block at the
    // north neighbour cell keeps `canStayAt(NORTH)` true
    // (`:382-395`: standable south face + no collision).
    cmd(
        b,
        &a,
        "setblock 20 64 9 minecraft:stone",
        "commands.setblock.success",
    )
    .await;
    let d = summon(
        b,
        &a,
        "shulker",
        SHUL_CELL,
        "{NoAI:1b,PersistenceRequired:1b}",
    )
    .await;
    let n = summon(
        b,
        &a,
        "shulker",
        SHUL_CELL_B,
        "{NoAI:1b,PersistenceRequired:1b,AttachFace:2b,Peek:100b,Color:4b}",
    )
    .await;
    steps(b, 2).await;
    // Only NON-default values sync at pairing: `ServerEntity` stores
    // `getNonDefaultValues()` (`ServerEntity.java:97,340-341`) — the
    // default shulker's face/peek/color ARE the defaults (DOWN/0/16), so
    // NO rows exist for them; the NBT shulker's non-default values are
    // the positive control that the observation mechanism works in this
    // window (the enderman-slice R3 pattern: non-default carried block
    // observed at index 16).
    for (idx, what) in [
        (IDX_SHULKER_ATTACH_FACE, "attach face"),
        (IDX_SHULKER_PEEK, "peek"),
        (IDX_SHULKER_COLOR, "color"),
    ] {
        assert_eq!(
            meta(&a, d.id, idx),
            None,
            "vanilla: the default shulker's {what} equals its default, so \
             pairing syncs NOTHING at that index (ServerEntity.java:97 \
             getNonDefaultValues) — a row would mean a wrong default"
        );
    }
    assert_eq!(
        meta(&a, n.id, IDX_SHULKER_ATTACH_FACE),
        Some(MetaValue::Direction(2)),
        "vanilla: the NBT shulker's attach face is wire index 16 as \
         Direction(get3DDataValue)=2=NORTH (Shulker.java:76,149,166 + \
         Direction.java:34,39)"
    );
    assert_eq!(
        meta(&a, n.id, IDX_SHULKER_PEEK),
        Some(MetaValue::Byte(100)),
        "vanilla: the NBT shulker's raw peek is wire index 17 = 100 \
         (Shulker.java:77,150,167)"
    );
    assert_eq!(
        meta(&a, n.id, IDX_SHULKER_COLOR),
        Some(MetaValue::Byte(4)),
        "vanilla: the NBT shulker's color is wire index 18 = 4 \
         (Shulker.java:78,151,168)"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// S2 — aggro → OPEN → SHOOT → CLOSE lifecycle
// ---------------------------------------------------------------------------

/// VANILLA: `HurtByTargetGoal` (targetSelector priority 1, `Shulker.java:108`)
/// sets the target on `/damage ... by <op>` (deterministic — no RNG gate);
/// `ShulkerAttackGoal` (goal priority 4, `:659-716`) `canUse` = target alive
/// + difficulty != PEACEFUL (`:670-674`) → `start()` (`:677-680`):
/// `attackTime = 20` + `setRawPeekAmount(100)` → `:526-540`: removes the
/// covered-armor modifier, plays `entity.shulker.open` (vol 1, pitch 1,
/// `:534`) and syncs peek (wire 17) = 100. `tick()` (`:693-715`): with
/// `distanceToSqr < 400` and `attackTime <= 0` (~21 ticks after start) it
/// fires a `ShulkerBullet` (`:705` addFreshEntity) + `entity.shulker.shoot`
/// (`:706`, vol 2.0, pitch `random·0.2+1.0 ∈ [0.8,1.2)`). Moving the target
/// to `distanceToSqr >= 400` trips `:708-709` `setTarget(null)` → the goal's
/// `canContinueToUse` (= `canUse`, `Goal.java:17-19`) goes false → `stop()`
/// (`:683-685`): `setRawPeekAmount(0)` → covered-armor modifier added (+20,
/// `:75,528-532`), `entity.shulker.close` played, peek (17) = 0. The
/// aggro hit itself lands on a CLOSED shulker (`:142-144`
/// `getHurtSound` → `entity.shulker.hurt_closed` when raw peek == 0) and a
/// default-summoned closed shulker carries NO armor modifier (the modifier
/// is only ever added by `setRawPeekAmount(0)`, `:529-531` — `readAdditionalSaveData`
/// `:164-169` sets the raw value without it), so the 1.0 aggro hit deals
/// full damage: 30.0 → 29.0 (`createAttributes` `:154-156`).
/// PATH: op 14 blocks east (OP_S2 — outside the 8-block `LookAtPlayerGoal`
/// LOOK lock that blocks the attack goal, inside the 16-block sound range
/// and the 20-block shoot branch) → `/damage 1.0 by op` (after 1 step — the
/// same-tick timestamp trap, enderman-slice R1) → health 29.0 +
/// hurt_closed + DamageEvent(generic) + OPEN (peek 100 + open sound, same
/// window — `goalSelector` ticks right after `targetSelector` in one
/// `aiStep`, `Mob.java:795-808`, so `start()` lands at the aggro tick or
/// +1) → SHOOT (bullet AddEntity + shoot sound) → `tp` op 34 blocks east
/// (outside the 32-block re-target search) → CLOSE (peek 0 wire).
/// EXPECT: health exactly 29.0 after the aggro hit with one
/// `minecraft:generic` DamageEvent and one `entity.shulker.hurt_closed`
/// from the shulker; peek 100 + `entity.shulker.open` within the 6-tick
/// aggro window; ≥1 `shulker_bullet` AddEntity + `entity.shulker.shoot`
/// within 30 ticks of the hit; peek 0 within 5 ticks of the tp.
/// WHY: the aggro damage is deterministic (no armor: 30−1 = 29 exact);
/// the peek wire values are the RAW synced bytes (`:539`), not the
/// animated `currentPeekAmount`; the shoot window covers `attackTime = 20`
/// plus the goal-start latency; the close follows the distance branch
/// within 2 ticks of the tp (goal stop happens in the same tick the target
/// is cleared).
/// DETECTS: missing peek sync on open/close, missing open/close/shoot
/// sounds, missing bullet on aggro, the attack goal not stopping at the
/// 20-block distance branch, armor wrongly applied to a freshly summoned
/// closed shulker.
/// LIMITS: the bullet's flight/hit is covered by `edge_proj3_*` +
/// `combat/edge_residual_mobs` (dedup) — only its AddEntity is asserted;
/// the +20 covered-armor damage reduction after CLOSE is NOT asserted:
/// `ShulkerPeekGoal` (`:727-730`) can re-open the shulker with p=1/20 per
/// tick while the target is null, and attribute modifiers have no
/// on-change wire surface (`ServerEntity.sendChanges` `:100-137` syncs
/// synched data only; attributes sync at pairing `:332-352`) — any
/// post-close measurement window is probabilistic (see area doc, oracle
/// gap OG-SG-1). The op may take the bullet's hit (harmless; not asserted).
/// The vol-1 `entity.shulker.close` sound is NOT asserted: its 16-block
/// broadcast range vs the >= 20-block target-clear distance make it
/// unobservable at every legal observer position (see OP_S2_CLOSE). The
/// aggro geometry itself is load-bearing: at <= 8 blocks the priority-1
/// `LookAtPlayerGoal` locks `Flag.LOOK` and the priority-4 attack goal
/// cannot replace it (`WrappedGoal.canBeReplacedBy`: `4 < 1` false) — the
/// round-2 probe at 3 blocks took the hurt hit but NEVER opened (live
/// confirmation of the lock).
async fn shulker_aggro_opens_shoots_closes_with_synched_peek_and_bullet(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_SH, OP_S2).await;
    let s = summon(b, &a, "shulker", SHUL_CELL, "{PersistenceRequired:1b}").await;
    steps(b, 1).await;
    let m1 = a.mark();
    cmd(
        b,
        &a,
        &damage_by(OP_SH, "shulker", 1.0),
        "commands.damage.success",
    )
    .await;
    steps(b, 5).await;
    let ev1 = a.events_since(m1);
    assert_eq!(
        meta_float(&a, s.id, IDX_HEALTH),
        Some(SHULKER_MAX_HEALTH - 1.0),
        "vanilla: the aggro hit deals FULL 1.0 (a freshly summoned closed \
         shulker has no covered-armor modifier — it is only added by \
         setRawPeekAmount(0), Shulker.java:529-531): 30.0 → 29.0"
    );
    let generic = damage_type_id(&a, "minecraft:generic");
    assert!(
        ev1.iter().any(
            |e| matches!(e.pkt, Cb::DamageEvent { id, source_type, .. } if id == s.id && source_type == generic)
        ),
        "vanilla: the aggro hit broadcasts a generic DamageEvent:\n{}",
        fmt_events(&ev1)
    );
    assert!(
        !entity_sounds(&ev1, "entity.shulker.hurt_closed", SHUL_CELL).is_empty(),
        "vanilla: a CLOSED shulker (raw peek 0) hurts with \
         entity.shulker.hurt_closed (Shulker.java:142-144):\n{}",
        fmt_events(&ev1)
    );
    // OPEN fires at the aggro tick or +1 (goalSelector ticks right after
    // targetSelector in the same aiStep) — inside the m1 window.
    assert!(
        byte_reports(&ev1, s.id, IDX_SHULKER_PEEK)
            .iter()
            .any(|(_, v)| *v == 100),
        "vanilla: ShulkerAttackGoal.start sets raw peek 100 (Shulker.java:679 \
         + :539) — no peek-100 row in the aggro window:\n{}",
        fmt_events(&ev1)
    );
    assert!(
        !entity_sounds(&ev1, "entity.shulker.open", SHUL_CELL).is_empty(),
        "vanilla: opening plays entity.shulker.open (Shulker.java:534):\n{}",
        fmt_events(&ev1)
    );
    let m3 = a.mark();
    let bullet_kind = vanilla::entity_type("shulker_bullet");
    let ev3 = await_event(
        b,
        &a,
        m3,
        30,
        "bullet AddEntity + shoot sound (SHOOT)",
        |ev| {
            !added(ev, bullet_kind).is_empty()
                && !entity_sounds(ev, "entity.shulker.shoot", SHUL_CELL).is_empty()
        },
    )
    .await;
    assert!(
        added(&ev3, bullet_kind)
            .iter()
            .any(|(_, id, _, _)| *id != s.id),
        "vanilla: the attack goal fires a ShulkerBullet (Shulker.java:705):\n{}",
        fmt_events(&ev3)
    );
    place(b, &a, OP_SH, OP_S2_CLOSE).await;
    let m4 = a.mark();
    // CLOSE surface = the peek-0 WIRE row only: the vol-1 close sound has a
    // 16-block broadcast range (`SoundEvent.getRange` `:40-42`) while the
    // target-clear branch needs >= 20 blocks — the close sound is
    // geometrically unobservable at any legal observer distance (a second
    // observer <= 16 would sit inside the 32-block re-target search and
    // re-open the shulker within the await — non-deterministic). The 34-block
    // observer is outside both ranges, so the CLOSE window is deterministic.
    let _ev4 = await_event(b, &a, m4, 5, "peek 0 (CLOSE)", |ev| {
        byte_reports(ev, s.id, IDX_SHULKER_PEEK)
            .iter()
            .any(|(_, v)| *v == 0)
    })
    .await;
    assert_eq!(
        meta_float(&a, s.id, IDX_HEALTH),
        Some(SHULKER_MAX_HEALTH - 1.0),
        "vanilla: no further damage between the aggro hit and CLOSE (the \
         bullet may hit the OP, not the shulker)"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// S3 — closed arrow immunity vs open full damage
// ---------------------------------------------------------------------------

/// VANILLA: `Shulker.hurtServer` (`Shulker.java:449-457`): when
/// `isClosed()` (raw peek == 0, `:475-477`) and `source.getDirectEntity()`
/// is an `AbstractArrow`, the hit returns FALSE — no damage, no hurt sound,
/// no DamageEvent. An OPEN shulker takes the full path. Summoned arrow
/// (no owner, no weapon): `AbstractArrow.onHitEntity`
/// (`world/entity/projectile/arrow/AbstractArrow.java:440-494`):
/// `damage = ceil(clamp(pow·baseDamage))`, `baseDamage` default 2.0
/// (`:695`), `pow = (float)|deltaMovement|` at impact; not a crit arrow
/// (`:478` `isCritArrow()` false without a player owner+crit). Physics per
/// tick (`:255-273`): move+hit FIRST, then `applyInertia(getAirDrag()
/// = 0.99F)` (`:279-282`), then `applyGravity(getDefaultGravity() = 0.05)`
/// (`:356-359`). A horizontal summon motion (-1,0,0) from 2.5 blocks out
/// crosses the closed shulker's 1×1×1 hitbox (`makeBoundingBox`
/// `Shulker.java:212-217` → `getProgressAabb(1, UP, physPeek(0)=0, ...)`
/// `:278-289` = the unit cube at the shulker position) at tick 3 with
/// `|v| = sqrt(0.99² + 0.05²·(1+0.99)²)·... ≈ 0.985 ∈ (0.75, 1.0]` →
/// `ceil(2·0.985) = 2` exactly (the bound holds for ANY impact at ticks
/// ≤ 4, so the damage is deterministic without sampling).
/// PATH: two NoAI shulkers (closed `Peek:0` default / open `Peek:50b`),
/// one identical arrow each 2.5 blocks west→east aimed at the box centre
/// height.
/// EXPECT: closed: ZERO health rows, ZERO DamageEvents, ZERO hurt sounds
/// from it within 12 ticks, while the arrow's tracked position reaches the
/// box surface (min x ≤ 11.0 + 1/4096 — positive trigger evidence) and the
/// arrow is NOT removed; open: health exactly 28.0 (30−2), one
/// `minecraft:arrow` DamageEvent (cause = direct = the arrow), one
/// `entity.shulker.hurt` from it (open → `Shulker.java:142-144`).
/// WHY: 2.0 = the derived ceil damage (above); 28.0 is exact integer
/// health (no armor: NoAI + NBT peek never touches the modifier); the
/// arrow geometry is identical for both cells (same motion, same box
/// height), so the pair isolates the immunity branch.
/// DETECTS: arrow immunity missing on closed shulkers, applied to open
/// ones, wrong damage magnitude, wrong DamageEvent type, the immunity
/// branch eating non-arrow sources.
/// LIMITS: the arrow's post-hit state (stuck/discard) is not asserted;
/// `ShulkerBullet` (not an AbstractArrow) does NOT trip the immunity
/// branch — out of scope (combat coverage).
async fn shulker_closed_immune_to_arrow_open_takes_two_damage(b: &Backend) {
    b.freeze().await;
    // 5 blocks from BOTH shulker cells: the open shulker's hurt sound
    // (vol 1, range 16) must be audible for the positive side, and the
    // closed-side zero-sound negative is then non-vacuous (a hurt sound
    // from SHUL_CELL would be heard too). At OP_FAR (30 blocks) the round-2
    // probe took the 28.0 hit but the hurt sound never reached the observer.
    let a = op_player(b, OP_SH, OP_SHUL_AMB).await;
    let closed = summon(
        b,
        &a,
        "shulker",
        SHUL_CELL,
        "{NoAI:1b,PersistenceRequired:1b}",
    )
    .await;
    let open = summon(
        b,
        &a,
        "shulker",
        SHUL_CELL_B,
        "{NoAI:1b,PersistenceRequired:1b,Peek:50b}",
    )
    .await;
    // Mark BEFORE the arrow summons: both impacts (arrow tick 3 each,
    // commands interleave between ticks) must land inside the window so
    // the closed-side negative is non-vacuous.
    let m = a.mark();
    let motion = "{Motion:[-1.0d,0.0d,0.0d]}";
    let arr_c = summon(b, &a, "arrow", [13.5, 64.5, 10.5], motion).await;
    let arr_o = summon(b, &a, "arrow", [23.5, 64.5, 10.5], motion).await;
    steps(b, 12).await;
    let ev = a.events_since(m);
    // Closed shulker: immunity — no health row, no DamageEvent, no hurt sound.
    let health_rows = meta_reports(&ev, closed.id, IDX_HEALTH);
    assert!(
        health_rows.is_empty(),
        "vanilla: a CLOSED shulker is immune to arrows (Shulker.java:452-456 \
         returns false before super.hurtServer): no health row expected, \
         got {health_rows:?}"
    );
    let arrow_ty = damage_type_id(&a, "minecraft:arrow");
    assert!(
        !ev.iter().any(
            |e| matches!(e.pkt, Cb::DamageEvent { id, source_type, .. } if id == closed.id && source_type == arrow_ty)
        ),
        "vanilla: no arrow DamageEvent for the closed shulker:\n{}",
        fmt_events(&ev)
    );
    assert!(
        entity_sounds(&ev, "entity.shulker.hurt_closed", SHUL_CELL).is_empty()
            && entity_sounds(&ev, "entity.shulker.hurt", SHUL_CELL).is_empty(),
        "vanilla: the immune hit produces no hurt sound (hurtServer returns \
         before the sound path, Shulker.java:452-456 + \
         LivingEntity.java:1341):\n{}",
        fmt_events(&ev)
    );
    // Positive trigger evidence: the arrow actually reached the box surface.
    let track_c = track(&ev, arr_c.id, [13.5, 64.5, 10.5]);
    let min_x = track_c.iter().map(|(_, p)| p[0]).fold(f64::MAX, f64::min);
    assert!(
        min_x <= 11.0 + DELTA,
        "vanilla: the arrow must reach the closed shulker's hitbox surface \
         (box x ∈ [10,11]) for the immunity branch to be the operative \
         one — min tracked x {min_x} (positive-trigger control)"
    );
    assert!(
        removed_at(&ev, arr_c.id).is_none(),
        "vanilla: the immune hit does not consume the arrow (hurtOrSimulate \
         false, AbstractArrow.java:494):\n{}",
        fmt_events(&ev)
    );
    // Open shulker: full damage, exactly 2.0 (derived above).
    assert_eq!(
        meta_float(&a, open.id, IDX_HEALTH),
        Some(SHULKER_MAX_HEALTH - 2.0),
        "vanilla: the open shulker takes the derived ceil(2·0.985) = 2 \
         arrow damage: 30.0 → 28.0 (AbstractArrow.java:459 + :695)"
    );
    assert!(
        ev.iter().any(
            |e| matches!(e.pkt, Cb::DamageEvent { id, source_type, cause, direct, .. }
                if id == open.id && source_type == arrow_ty && cause == arr_o.id && direct == arr_o.id)
        ),
        "vanilla: the open shulker's hit broadcasts an arrow DamageEvent \
         with cause = direct = the arrow (AbstractArrow.java:447 \
         damageSources().arrow(this, owner==null ? this)):\n{}",
        fmt_events(&ev)
    );
    assert!(
        !entity_sounds(&ev, "entity.shulker.hurt", SHUL_CELL_B).is_empty(),
        "vanilla: an OPEN shulker hurts with entity.shulker.hurt \
         (Shulker.java:142-144):\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// S4 — shulker ambient dichotomy (closed suppresses, open plays)
// ---------------------------------------------------------------------------

/// VANILLA: `Shulker.playAmbientSound` (`Shulker.java:128-134`):
/// `if (!this.isClosed()) super.playAmbientSound();` — a CLOSED shulker
/// (raw peek 0) NEVER plays its ambient; an open one does. The ambient
/// engine is `Mob.baseTick` (`Mob.java:322-331`): `ambientSoundTime`
/// starts 0 and the first ambient of a fresh entity is guaranteed by tick
/// 1001 (`nextInt(1000) < ambientSoundTime++` is always true at value
/// 1000); the sound event is `SHULKER_AMBIENT` = `entity.shulker.ambient`
/// (`Shulker.java:124-126`, `SoundEvents.java:1446`).
/// PATH: two NoAI shulkers (closed default / open `Peek:50b`), one 1010-tick
/// window (NoAI pins the raw peek values — no goal interference).
/// EXPECT: ≥1 `entity.shulker.ambient` from the OPEN shulker within 1010
/// ticks and ZERO from the CLOSED one over the SAME window (strict
/// dichotomy).
/// WHY: the first-ambient guarantee (1001) bounds the wait without
/// sampling the RNG; the suppression branch is unconditional on the raw
/// peek value.
/// DETECTS: ambient played while closed, ambient missing while open,
/// wrong sound event, peek suppression leaking to other sounds.
/// LIMITS: NoAI + NBT peek pins the state; goal-driven peek cycles are the
/// lifecycle row's surface.
async fn shulker_first_ambient_suppressed_when_closed_plays_when_open(b: &Backend) {
    b.freeze().await;
    // 5 blocks from BOTH shulker cells — inside the 16-block sound range
    // (`SoundEvent.getRange`): at OP_FAR (30 blocks) the round-2 probe saw
    // NO ambient packet at all (the open shulker's ambient never reached
    // the observer). Positional attribution keeps the closed/open counts
    // disjoint even with naturally spawned mobs in the window.
    let a = op_player(b, OP_SH, OP_SHUL_AMB).await;
    let _closed = summon(
        b,
        &a,
        "shulker",
        SHUL_CELL,
        "{NoAI:1b,PersistenceRequired:1b}",
    )
    .await;
    let _open = summon(
        b,
        &a,
        "shulker",
        SHUL_CELL_B,
        "{NoAI:1b,PersistenceRequired:1b,Peek:50b}",
    )
    .await;
    let m = a.mark();
    let ev = await_event(b, &a, m, AMBIENT_WINDOW, "an open-shulker ambient", |ev| {
        !entity_sounds(ev, "entity.shulker.ambient", SHUL_CELL_B).is_empty()
    })
    .await;
    assert!(
        entity_sounds(&ev, "entity.shulker.ambient", SHUL_CELL).is_empty(),
        "vanilla: a CLOSED shulker plays NO ambient (Shulker.java:128-134 \
         isClosed() gate) — got {:?} from the closed shulker:\n{}",
        entity_sounds(&ev, "entity.shulker.ambient", SHUL_CELL),
        fmt_events(&ev)
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// S5 — shulker kill loot (shell p=0.5 invariant + no XP on /kill)
// ---------------------------------------------------------------------------

/// VANILLA: loot table `unz/data/minecraft/loot_table/entities/shulker.json`:
/// one pool, 1 roll, condition `random_chance_with_enchanted_bonus`
/// (unenchanted chance 0.5), entry `minecraft:shulker_shell` → per death the
/// shell count is 0 or 1 (no looting); NO `killed_by_player` condition in
/// this build, so `/kill` rolls it (`LivingEntity.java:1648-1659`
/// `dropAllDeathLoot` gated by `shouldDropLoot`). XP: `/kill` has no killer
/// → `dropExperience` gate (`LivingEntity.java:1663-1667`, enderman-slice
/// pattern) → no experience orb. Death sound: `SHULKER_DEATH` =
/// `entity.shulker.death` (`Shulker.java:136-139`, played by
/// `LivingEntity.java:1334-1338`).
/// PATH: NoAI shulker → `/kill @e[type=minecraft:shulker,limit=1]` →
/// death (pose DYING + EntityEvent 3, `LivingEntity.java:1611-1613`) →
/// removal at `deathTime >= 20` (`LivingEntity.tickDeath`
/// `LivingEntity.java:579-586`: EntityEvent 60 + `remove(KILLED)`) +
/// (0.5) one ItemEntity + death sound.
/// EXPECT: every observed `shulker_shell` stack has NUMERIC item id ==
/// `vanilla::item_id("minecraft:shulker_shell")` and count exactly 1; at
/// most one such stack; ZERO experience-orb AddEntities; ≥1
/// `entity.shulker.death` from the shulker.
/// WHY: the pool rolls once with `set_count`-free entries → a shell stack
/// can only be 1; the 0-outcome is legal vanilla (p = 0.5 per kill —
/// disclosed, not asserted either way); numeric identity per the
/// enderman-slice R4 lesson.
/// DETECTS: shell stacks > 1, wrong item identity, XP orbs on /kill,
/// missing death sound, the loot pool not rolling at all when a shell IS
/// observed (paired with the identity assertion).
/// LIMITS: the 0-outcome (p=0.5) means the row cannot distinguish
/// "no shell rolled" from "loot broken" on a single kill — the observed
/// stack constraints + the death sound + the removal are the invariants;
/// repeated kills would raise confidence but each kill re-rolls.
async fn shulker_kill_drops_one_shell_stack_or_none_and_no_xp(b: &Backend) {
    b.freeze().await;
    // 5 blocks from SHUL_CELL: the vol-1 death sound is inside the 16-block
    // broadcast range (OP_FAR at 30 blocks would never observe it).
    let a = op_player(b, OP_SH, OP_SHUL_AMB).await;
    let s = summon(
        b,
        &a,
        "shulker",
        SHUL_CELL,
        "{NoAI:1b,PersistenceRequired:1b}",
    )
    .await;
    let m = a.mark();
    cmd(
        b,
        &a,
        "kill @e[type=minecraft:shulker,limit=1]",
        "commands.kill.success.single",
    )
    .await;
    let _ev = await_event(
        b,
        &a,
        m,
        30,
        "the shulker removal (deathTime >= 20, LivingEntity.tickDeath)",
        |ev| removed_at(ev, s.id).is_some(),
    )
    .await;
    steps(b, 3).await;
    let ev = a.events_since(m);
    assert!(
        removed_at(&ev, s.id).is_some(),
        "vanilla: /kill removes the shulker (KillCommand.java:33-44):\n{}",
        fmt_events(&ev)
    );
    let shell = vanilla::item_id("minecraft:shulker_shell");
    // Dedupe by ITEM-ENTITY id: one loot roll spawns ONE ItemEntity, but its
    // DATA_8 stack can sync more than once (pairing snapshot + a later
    // sendChanges) — the round-2 probe saw two DATA_8 packets for the single
    // drop. The vanilla invariant is per-ENTITY (at most one shell stack).
    let mut shells: Vec<(i32, u64, i32)> = Vec::new();
    for e in &ev {
        if let Cb::EntityData { id, values } = &e.pkt {
            if let Some((_, item, count)) = values.iter().find_map(|(k, v)| match v {
                MetaValue::Stack(st) if *k == DATA_8 => Some((e.tick, st.item, st.count)),
                _ => None,
            }) {
                if item == shell && !shells.iter().any(|(i, _, _)| i == id) {
                    shells.push((*id, e.tick, count));
                }
            }
        }
    }
    assert!(
        shells.len() <= 1,
        "vanilla: the shulker loot pool rolls once with one shell entry \
         (shulker.json) — at most one shell stack, got {shells:?}"
    );
    for (_, _, count) in &shells {
        assert_eq!(
            *count, 1,
            "vanilla: a shell stack is exactly 1 (the pool entry has no \
             count modifier, shulker.json): got {count}"
        );
    }
    assert!(
        !ev.iter().any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == vanilla::entity_type("experience_orb"))),
        "vanilla: /kill has no killer → no experience orb drops \
         (LivingEntity.java:1663-1667 dropExperience gate):\n{}",
        fmt_events(&ev)
    );
    assert!(
        !entity_sounds(&ev, "entity.shulker.death", SHUL_CELL).is_empty(),
        "vanilla: the death plays entity.shulker.death (Shulker.java:136-139 \
         + LivingEntity.java:1334-1338):\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// G1/G2 — guardian ambient land/water dichotomy
// ---------------------------------------------------------------------------

/// VANILLA: `Guardian.getAmbientSound` (`world/entity/monster/
/// Guardian.java:161-164`): `isInWater() ? GUARDIAN_AMBIENT :
/// GUARDIAN_AMBIENT_LAND` = `entity.guardian.ambient` vs
/// `entity.guardian.ambient_land` (`SoundEvents.java:767-768`). The
/// ambient engine guarantees the FIRST ambient by tick 1001
/// (`Mob.java:322-331`, support header). `getAmbientSoundInterval` = 160
/// (`Guardian.java:156-159`) only affects the post-hurt reset, not the
/// first-ambient bound.
/// PATH: NoAI guardian on dry land (10.5, 64, 10.5), 1010-tick window.
/// EXPECT: ≥1 `entity.guardian.ambient_land` from it and ZERO
/// `entity.guardian.ambient` over the same window (strict dichotomy).
/// WHY: the dry-land branch is unconditional; the 1001-tick guarantee
/// bounds the wait.
/// DETECTS: water sound on land, missing land ambient, wrong indices.
/// LIMITS: NoAI pins position (no stroll goal); the hop in `aiStep`
/// (`Guardian.java:258-265`) does not change `isInWater()`.
async fn guardian_first_ambient_is_land_variant_on_dry_land(b: &Backend) {
    b.freeze().await;
    // 6 blocks from GUARD_CELL — inside the 16-block sound range (the
    // round-2 probe at OP_FAR/30 blocks observed NO ambient packet at all).
    let a = op_player(b, OP_GU, OP_GU_LAND).await;
    let _g = summon(
        b,
        &a,
        "guardian",
        GUARD_CELL,
        "{NoAI:1b,PersistenceRequired:1b}",
    )
    .await;
    let m = a.mark();
    // Entity sounds are positional with NO entity attribution available
    // for a hopping guardian (the land hop moves it — `Guardian.java:258-265`),
    // so the count is id-only: the two variants are MUTUALLY EXCLUSIVE per
    // isInWater() (`Guardian.java:161-164`) — observing the LAND variant is
    // itself the positive evidence the guardian was dry, so the water count
    // must be zero. Single-guardian window = single emitter.
    let ev = await_event(b, &a, m, AMBIENT_WINDOW, "a guardian land ambient", |ev| {
        !sounds_named(ev, "entity.guardian.ambient_land").is_empty()
    })
    .await;
    assert!(
        sounds_named(&ev, "entity.guardian.ambient").is_empty(),
        "vanilla: a DRY-LAND guardian plays entity.guardian.ambient_land, \
         NOT entity.guardian.ambient (Guardian.java:161-164) — got water \
         ambients {:?}:\n{}",
        sounds_named(&ev, "entity.guardian.ambient"),
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: same engine, water branch: `Guardian.getAmbientSound`
/// (`Guardian.java:161-164`) `isInWater()` → `entity.guardian.ambient`.
/// `isInWater()` is the block-at-body-position fluid check (the water
/// source at the guardian's own cell); `aiStep` `:258-259` keeps the air
/// supply at 300 in water (no drown interference).
/// PATH: NoAI guardian at (20.5, 64, 20.5) with `setblock 20 64 20 water`
/// (a single water source at body level), 1010-tick window.
/// EXPECT: ≥1 `entity.guardian.ambient` from it and ZERO
/// `entity.guardian.ambient_land` over the same window.
/// WHY: the water branch is unconditional while the body is in water; the
/// 1001-tick guarantee bounds the wait.
/// DETECTS: land sound in water, missing water ambient.
/// LIMITS: one water source (no flow needed — the body block alone
/// decides `isInWater()`); NoAI keeps the guardian from swimming out.
async fn guardian_ambient_is_water_variant_in_water(b: &Backend) {
    b.freeze().await;
    // 6 blocks from GUARD_WATER_CELL, no water at the observer cell (the
    // round-2 probe at OP_FAR/30 blocks observed NO ambient packet at all).
    let a = op_player(b, OP_GU, OP_GU_WATER).await;
    let _g = summon(
        b,
        &a,
        "guardian",
        GUARD_WATER_CELL,
        "{NoAI:1b,PersistenceRequired:1b}",
    )
    .await;
    cmd(
        b,
        &a,
        "setblock 20 64 20 water",
        "commands.setblock.success",
    )
    .await;
    let m = a.mark();
    // Id-only as in the land row: the water variant's arrival is the
    // positive evidence isInWater() held, and the mutually exclusive
    // land variant count must be zero (single emitter per window).
    let ev = await_event(b, &a, m, AMBIENT_WINDOW, "a guardian water ambient", |ev| {
        !sounds_named(ev, "entity.guardian.ambient").is_empty()
    })
    .await;
    assert!(
        sounds_named(&ev, "entity.guardian.ambient_land").is_empty(),
        "vanilla: a guardian IN WATER plays entity.guardian.ambient, NOT \
         entity.guardian.ambient_land (Guardian.java:161-164) — got land \
         ambients {:?}:\n{}",
        sounds_named(&ev, "entity.guardian.ambient_land"),
        fmt_events(&ev)
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// G3 — elder guardian killed_by_player loot gate
// ---------------------------------------------------------------------------

/// VANILLA: loot table `unz/data/minecraft/loot_table/entities/
/// elder_guardian.json`: the `wet_sponge` pool is gated ONLY by
/// `minecraft:killed_by_player` (no RNG condition) → a PLAYER kill always
/// drops exactly one wet sponge; `/kill` (no killer — the `genericKill`
/// source carries no player, `KillCommand.java:33-44`) never does. The
/// shard pool (`set_count uniform(0,2)` + looting increase = 0 here) gives
/// one stack of 0..2; the `empty`(4)/`tide_armor_trim_smithing_template`(1)
/// pool is unconditional (p=1/5 — only stack constraints are assertable);
/// the fishing-fish pool needs `killed_by_player` + 2.5% (RNG — not
/// asserted). `killed_by_player` reads the loot-context killer = the
/// damage source's entity — `/damage ... by <op>` sets it
/// (`DamageCommand.java:27-48`).
/// PATH: elder A (NoAI) player-killed via `/damage 200 minecraft:generic
/// by <op>` (health 80, `ElderGuardian.java:36-38`); elder B (NoAI)
/// `/kill`ed.
/// EXPECT: after A: ≥1 ItemEntity with NUMERIC id == wet_sponge, count 1;
/// every shard stack count ≤ 2 and every template stack count ≤ 1; after
/// B's removal: ZERO wet-sponge ItemEntities. Both kills produce their
/// RemoveEntities (the kills actually happened).
/// WHY: the wet sponge is the only deterministic pool entry in this
/// table; the `killed_by_player` gate is the contract under test (present
/// for a player kill, absent for `/kill`); numeric identity per R4.
/// DETECTS: wet sponge dropped without a player killer, missing on a
/// player kill, shard stacks > 2, template stacks > 1.
/// LIMITS: the 2.5% fish pool and the 1/5 template pool are sampled —
/// only stack constraints are asserted; the shard 0-outcome is legal
/// (uniform 0..2).
async fn elder_guardian_player_kill_drops_wet_sponge_kill_drops_none(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_GU, OP_FAR).await;
    let e1 = summon(
        b,
        &a,
        "elder_guardian",
        [10.5, 64.0, 20.5],
        "{NoAI:1b,PersistenceRequired:1b}",
    )
    .await;
    let m1 = a.mark();
    cmd(
        b,
        &a,
        &damage_by(OP_GU, "elder_guardian", 200.0),
        "commands.damage.success",
    )
    .await;
    let _ev1 = await_event(
        b,
        &a,
        m1,
        30,
        "elder A removal (player kill; deathTime >= 20)",
        |ev| removed_at(ev, e1.id).is_some(),
    )
    .await;
    steps(b, 3).await;
    let ev1 = a.events_since(m1);
    let sponge = vanilla::item_id("minecraft:wet_sponge");
    // Collect the ItemEntity AddEntities, then their DATA_8 stacks.
    let mut sponge_hits: Vec<(u64, i32)> = Vec::new();
    for e in &ev1 {
        if let Cb::AddEntity { id, kind, .. } = &e.pkt {
            if *kind == vanilla::entity_type("item") {
                for (t, item, count) in item_stacks(&ev1, *id) {
                    if item == sponge {
                        sponge_hits.push((t, count));
                    }
                }
            }
        }
    }
    assert!(
        !sponge_hits.is_empty(),
        "vanilla: a PLAYER kill of an elder guardian ALWAYS drops a wet \
         sponge (elder_guardian.json killed_by_player-only pool):\n{}",
        fmt_events(&ev1)
    );
    for (_, count) in &sponge_hits {
        assert_eq!(*count, 1, "vanilla: the wet-sponge stack is exactly 1");
    }
    let shard = vanilla::item_id("minecraft:prismarine_shard");
    let template = vanilla::item_id("minecraft:tide_armor_trim_smithing_template");
    for e in &ev1 {
        if let Cb::AddEntity { id, kind, .. } = &e.pkt {
            if *kind == vanilla::entity_type("item") {
                for (_, item, count) in item_stacks(&ev1, *id) {
                    assert!(
                        item != shard || count <= 2,
                        "vanilla: shard stacks are uniform(0,2) without \
                         looting (elder_guardian.json): got {count}"
                    );
                    assert!(
                        item != template || count <= 1,
                        "vanilla: the template pool rolls one item (1/5):\n{}",
                        fmt_events(&ev1)
                    );
                }
            }
        }
    }
    // Elder B: /kill (no killer) → no wet sponge.
    let e2 = summon(
        b,
        &a,
        "elder_guardian",
        [20.5, 64.0, 20.5],
        "{NoAI:1b,PersistenceRequired:1b}",
    )
    .await;
    let m2 = a.mark();
    cmd(
        b,
        &a,
        "kill @e[type=minecraft:elder_guardian,limit=1]",
        "commands.kill.success.single",
    )
    .await;
    let _ev2 = await_event(
        b,
        &a,
        m2,
        30,
        "elder B removal (/kill; deathTime >= 20)",
        |ev| removed_at(ev, e2.id).is_some(),
    )
    .await;
    steps(b, 3).await;
    let ev2 = a.events_since(m2);
    let mut sponge_after = Vec::new();
    for e in &ev2 {
        if let Cb::AddEntity { id, kind, .. } = &e.pkt {
            if *kind == vanilla::entity_type("item") {
                for (_, item, _) in item_stacks(&ev2, *id) {
                    if item == sponge {
                        sponge_after.push(*id);
                    }
                }
            }
        }
    }
    assert!(
        sponge_after.is_empty(),
        "vanilla: /kill has no player killer → the killed_by_player pool \
         must NOT drop a wet sponge (elder_guardian.json):\n{}",
        fmt_events(&ev2)
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// G4 — elder guardian 1200-tick effect cadence
// ---------------------------------------------------------------------------

/// VANILLA: `ElderGuardian.customServerAiStep` (`world/entity/monster/
/// ElderGuardian.java:66-84`): every tick, `super.customServerAiStep`
/// (no-op — `Monster` does not override) then, when
/// `(tickCount + getId()) % 1200 == 0`: `MobEffectUtil.addEffectToPlayersAround`
/// (`world/effect/MobEffectUtil.java:56-66`: survival, non-allied, within
/// 50) applies `MINING_FATIGUE` duration 6000 amplifier 2 (`:24-27`
/// constants) and each affected player's connection receives
/// `ClientboundGameEventPacket(GUARDIAN_ELDER_EFFECT, isSilent ? 0 : 1)`
/// — the packet type id is 10 (`ClientboundGameEventPacket.java:23`).
/// THE AI GATE IS LOAD-BEARING: `customServerAiStep` runs inside
/// `Mob.serverAiStep` (`Mob.java:813`), and `serverAiStep` itself is gated
/// by `isEffectiveAi` (`LivingEntity.java:3261`; `Mob.isEffectiveAi` =
/// `super && !isNoAi`, `Mob.java:1418-1419`) — a NoAI elder NEVER ticks
/// the cadence (the round-2 NoAI probe timed out at 1210 ticks). The elder
/// must therefore be AI-enabled.
/// THE CONTAINMENT MUST BE DETERMINISTIC: the land hop (`Guardian.java:
/// 257-264`: `if (isInWater()) setAirSupply(300) else if (onGround())
/// setDeltaMovement(getDeltaMovement().add(random±0.4, +0.5, random±0.4))`)
/// makes an AI elder a ballistic random walker — the round-3 diagnostic
/// (id 2) showed 947 MoveEntity packets and the elder leaving the
/// observer's tracker (~t≈950, `removed=true`) BEFORE its t=1198 firing →
/// no GameEvent. Static enclosures must be SEALED: a water block lets the
/// elder swim out (`WaterBoundPathNavigation`, `Guardian.java:92-94`);
/// open-top stone rings (2- and 3-high) each let it escape at least once
/// under suite conditions (the hop ADDS to the current delta, so the
/// ~1.56-block jump clearance is marginal and the stroll target keeps
/// shoving it). The FIX is a fully sealed box: 3-high walls PLUS a y=67
/// ceiling over the 1x1 cell — no gap anywhere; the elder (0.85 tall)
/// cannot clear the walls (jump ~1.56) nor reach the ceiling (head max
/// ~66.4). Per-tick `/tp` pinning was tried first but the `@e[type=...]`
/// selector answered `argument.entity.notfound.entity` on the first pin
/// (timing-sensitive: the same pattern works 20 ticks after summon in
/// `world/edge_wres_dbg_events.rs:108`) — the sealed box needs no
/// selector and no per-tick traffic.
/// PATH: op survival at (18.5, 64, 20.5) (8 blocks from the cell — the
/// distance the round-5 telemetry run verified), five `fill` commands
/// (walls y=64-66 + ceiling y=67; `commands.fill.success`,
/// `FillCommand.java:147`), AI elder at (10.5, 64, 20.5), 1210-tick window.
/// EXPECT: exactly ONE `Cb::GameEvent { event: 10, param: 1.0 }` within
/// the window and ≥1 `UpdateMobEffect` for the op with effect ==
/// `minecraft:mining_fatigue`, amplifier 2, duration ∈ [5990, 6010].
/// WHY: the firing set is `{t : (t + id) % 1200 == 0}` — for ANY runtime
/// id in [0, 1200) exactly one member lies in a ≥1210-server-tick window
/// (id-bounded invariant, no id guess); param 1.0 because the elder is not
/// silent; the duration bound covers the add-packet timing.
/// DETECTS: missing elder effect packet, missing Mining Fatigue III,
/// wrong amplifier, a second firing inside the window, the cadence keyed
/// to wall time instead of the entity tick.
/// LIMITS: the effect's mining-speed consequence is client-side (not
/// asserted); the contained elder's in-place hopping is not asserted; the
/// fill commands' block counts are not asserted (only the success key).
async fn elder_guardian_emits_effect_and_minning_fatigue_once_per_1200_ticks(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_GU, [18.5, 64.0, 20.5]).await;
    // SEALED containment box (trap 15): a 3-high wall ring PLUS a ceiling —
    // the ring's only structural gap was the open top. Interior cell
    // (10, 64-66, 20) stays air; the elder (0.85 tall) cannot clear the
    // 3-high walls (jump ~1.56) nor reach the y=67 ceiling (head max
    // ~66.4). Per-tick `/tp` pinning was the first candidate but the
    // `@e[type=...]` selector answered `argument.entity.notfound.entity`
    // on the first pin (a 20-tick-delayed allay precedent in
    // `world/edge_wres_dbg_events.rs:108` works — timing-sensitive, left
    // unresolved); the sealed box needs no selector and no per-tick traffic.
    for fill in [
        "fill 9 64 19 9 66 21 minecraft:stone",
        "fill 11 64 19 11 66 21 minecraft:stone",
        "fill 10 64 19 10 66 19 minecraft:stone",
        "fill 10 64 21 10 66 21 minecraft:stone",
        "fill 9 67 19 11 67 21 minecraft:stone",
    ] {
        cmd(b, &a, fill, "commands.fill.success").await;
    }
    let _e = summon(
        b,
        &a,
        "elder_guardian",
        [10.5, 64.0, 20.5],
        "{PersistenceRequired:1b}",
    )
    .await;
    let m = a.mark();
    let ev = await_event(b, &a, m, 1210, "the elder effect GameEvent", |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::GameEvent { event: 10, param } if param == 1.0))
    })
    .await;
    let effects: Vec<&Cb> = ev
        .iter()
        .filter(|e| matches!(e.pkt, Cb::UpdateMobEffect { .. }))
        .map(|e| &e.pkt)
        .collect();
    let mf = vanilla::mob_effect("minecraft:mining_fatigue");
    let mine_hits: Vec<_> = effects
        .iter()
        .filter_map(|p| match p {
            Cb::UpdateMobEffect {
                id,
                effect,
                amplifier,
                duration,
                ..
            } if *id == a.entity() && *effect == mf && *amplifier == 2 => Some(*duration),
            _ => None,
        })
        .collect();
    assert!(
        !mine_hits.is_empty(),
        "vanilla: the elder effect applies Mining Fatigue III (amplifier 2, \
         6000 ticks, ElderGuardian.java:74-79 + MobEffectUtil.java:56-66) \
         to the op within 50 — no UpdateMobEffect seen:\n{}",
        fmt_events(&ev)
    );
    for d in &mine_hits {
        assert!(
            (5990..=6010).contains(d),
            "vanilla: the applied duration is 6000 (ElderGuardian.java:26): \
             got {d}"
        );
    }
    let game_events: Vec<f32> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::GameEvent { event: 10, param } => Some(param),
            _ => None,
        })
        .collect();
    assert_eq!(
        game_events.len(),
        1,
        "vanilla: (tickCount + getId()) % 1200 == 0 fires at most once per \
         1200 ticks (ElderGuardian.java:71) — got {} GameEvent(10) packets \
         in a 1210-tick window:\n{}",
        game_events.len(),
        fmt_events(&ev)
    );
    a.assert_healthy();
}
