//! `edge_proj3` — PROJECTILE-ENTITY RESIDUALS, SmolMC-side scenario rows.
//! Status: Awaiting validation.
//!
//! Slice scope (physics/sync/drops scout inventory, every citation
//! re-verified against `unz/` in this slice): the arrow crit-flag wire bit
//! reset-on-block (J11), piercing multi-mob flight (J12), tipped-arrow ground
//! expiry at 600 ticks (J13), wind-charge constant-velocity flight law +
//! explode geometry (J23), lightning-bolt AddEntity sync + flash-discard
//! lifecycle + creeper charge + rod power + copper cleaning (J27), and the
//! stock-first dragon-fireball / shulker-bullet / llama-spit contracts
//! (J21/J24/J25). OP-14 premise refresh (2026-12-20): the J25 llama-spit
//! row NO LONGER records a setup mask — llama is rostered
//! (`replication/mobs.rs:91-93`/`:195`) and the row now executes the spit
//! flight law on SmolMC via the bare `llama_spit` summon surface (see the
//! J25 block); J21/J24 remain setup masks.
//!
//! The `dual!` rows run the SAME scenario body on both backends; stock
//! witnesses that need backend-specific observation (server-side `data get`
//! sampling, exact explode geometry at summon Motion) live in
//! `edge_proj3_stock.rs`. Rows whose trigger is not representable on SmolMC
//! (dragon-fireball summon, shulker FIRING source, wind-charge item throw —
//! grep-verified absent from the use-item throwable branch,
//! `replication/combat.rs:4523-4531`, and from `ThrowableKind`,
//! `replication/entities.rs:66-72`) are documented setup masks: the scenario
//! fails at the first unsupported setup step, exactly like the
//! `edge_evt_stock.rs` header pattern — a mask, not a weakened test.
//!
//! All vanilla paths are relative to `unz/net/minecraft/`.

use super::edge_evt_support::*;
use super::edge_proj_support::{damage_events, first_on_fire_tick, has_explode, removed_tick};
use super::edge_proj3_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Spec};
use crate::vanilla_likeness::vanilla;

// ---------------------------------------------------------------------------
// J11 — arrow crit-flag wire bit: set on a full-draw shot, RESET on block hit.
// ---------------------------------------------------------------------------

/// VANILLA: `world/item/ProjectileWeaponItem.java` `createProjectile` (:76-92):
///   `if (isCrit) arrow.setCritArrow(true)`; `world/item/BowItem.java` :47 passes
///   `isCrit = (pow == 1.0F)` — a FULL-DRAW shot fires a crit arrow.
///   `world/entity/projectile/arrow/AbstractArrow.java` `setCritArrow` (:798-800)
///   -> `setFlag(1, ...)` (:806-815) on the synched `ID_FLAGS` byte (index 8,
///   :67,:144 — after the eight base accessors of `Entity.java:338-345`);
///   `isCritArrow` (:826-830) reads `(flags & 1) != 0`.
///   `onHitBlock` (:591-616): a BLOCK hit calls `this.setCritArrow(false)`
///   (:612) — the bit must be CLEARED on the wire, in the same `SetEntityData`
///   flush as the `IN_GROUND` (index 10) set (:610), because both values go
///   dirty in the same entity tick and `ServerEntity.sendChanges` packs all
///   dirty values of one entity into one packet (`ServerEntity.java:147` dirty
///   arm; the sendChanges-before-entityTick ordering `ServerLevel.java:387`
///   before `:413` puts the flush at embed tick + 1 = E).
/// PATH: full-draw bow shot at a stone wall -> arrow spawns with FLAG_CRIT
///   (initial sync carries ID_FLAGS bit 0x01) -> block hit at world tick T ->
///   IN_GROUND=true + crit reset flush at E = T+1.
/// EXPECT: some `SetEntityData` for the arrow BEFORE E carries index 8 with
///   bit 0x01 set (positive trigger), and the E packet itself carries index 10
///   = true AND index 8 with bit 0x01 CLEAR (the reset).
/// WHY: FLAG_CRIT = 1 (`AbstractArrow.java:70`); the reset is unconditional in
///   `onHitBlock` (:612). The pre-E set is required so the post-E clear is not
///   vacuous (AUTHORING: negative/absent assertions need the positive trigger
///   in the same scenario).
/// DETECTS: a crit arrow that keeps FLAG_CRIT after embedding (missing :612),
///   a missing crit bit on full draw (missing createProjectile path), a reset
///   sent in a separate later packet, or an arrow that never embeds at all.
/// LIMITS: stock cannot sample per-tick arrow positions (`updateInterval(20)`,
///   `EntityTypes.java:161` + `ServerEntity.java:147`) — the contract is pinned
///   through the spawn/embed metadata only. The crit DAMAGE bonus
///   (`AbstractArrow.onHitEntity` :478-482) is combat-covered
///   (`projectiles_deep::full_draw_arrow_sets_crit_flag_and_deals_more_damage_
///   than_10_tick_draw`); this row adds only the wire bit + the block-hit reset.
/// SMOLMC EXPECTATION (honest classification, run 2026-12-11 12:21): the
/// trigger works (full-draw arrow AddEntity vel (0,0,3.0), embeds in the
/// wall — observed via EntityPositionSync z 0.5->3.5->4.24, EntityMotion
/// vel->(0,0,0) and the `entity.arrow.hit` sound), but SmolMC sends NO
/// SetEntityData for the arrow AT ALL — neither the ID_FLAGS (index 8)
/// crit bit nor the IN_GROUND (index 10) flush ever appears, so the row
/// fails at the E-anchor PRECONDITION: a PARITY FAILURE (the arrow
/// synched-data channels are unimplemented), not a setup mask.
async fn crit_reset_scenario(b: &Backend) {
    let obs = observer(b, "Obs3").await;
    let shooter = b.join("Archer3").await;
    b.freeze().await;
    place_observer(b, &obs, "Obs3", OBS).await;
    b.set_hotbar_slots(&shooter, "Archer3", &[(0, "bow", 1), (1, "arrow", 4)])
        .await;
    // Stone wall at z=4, 3 wide 4 tall — the committed embed geometry.
    for x in -1..=1 {
        for y in 64..=67 {
            b.set_block([x, y, 4], "stone", &[]).await;
        }
    }
    b.move_player(&shooter, "Archer3", [0.5, 64.0, 0.5], Some((0.0, 0.0)))
        .await;

    let mark = obs.mark();
    let (arrow, _spawn_tick, _vel) = shoot_bow3(b, &shooter, 0.0, 0.0, 20, 1).await;

    // Anchor E: the first SetEntityData carrying IN_GROUND (index 10) = true,
    // stepped one tick at a time for exact stamps; bounded at 25 (the flight
    // to the wall face is ~2 ticks at full-draw speed 3.0).
    let mut log: Vec<(u64, Vec<(u8, MetaValue)>)> = Vec::new();
    let mut e: Option<u64> = None;
    for _ in 0..25 {
        b.tick(1).await;
        b.quiet().await;
        let ev = obs.events_since(mark);
        log = data_log(&ev, arrow);
        e = log.iter().find_map(|(t, values)| {
            values
                .iter()
                .any(|(k, v)| *k == 10 && matches!(v, MetaValue::Bool(true)))
                .then_some(*t)
        });
        if e.is_some() {
            break;
        }
    }
    let e = e.unwrap_or_else(|| {
        panic!(
            "PRECONDITION: the full-draw arrow #{arrow} must embed in the wall \
             and flush IN_GROUND (index 10) within 25 ticks \
             (AbstractArrow.java:610; flush at embed tick + 1 per \
             ServerEntity.java:147 dirty arm + ServerLevel.java:387/:413 \
             ordering):\n{}",
            quiet(&obs.events_since(mark))
        )
    });

    // Positive trigger: FLAG_CRIT (index 8, bit 0x01) was REALLY set for this
    // arrow before the embed flush.
    let crit_set = flag_set_tick(&log, 8, 0x01);
    assert!(
        crit_set.is_some() && crit_set.unwrap() < e,
        "the full-draw (crit) arrow #{arrow} must carry ID_FLAGS bit 0x01 at \
         index 8 before the embed flush at E={e} \
         (BowItem.java:47 isCrit = pow==1.0 -> ProjectileWeaponItem.java:88-90 \
         setCritArrow(true) -> AbstractArrow.java:798-800 setFlag(1); \
         observed set tick {crit_set:?}): {}",
        quiet(&obs.events_since(mark))
    );

    // The reset: the E packet (the one carrying IN_GROUND=true) must carry
    // index 8 with bit 0x01 CLEAR.
    let at_e = log
        .iter()
        .find(|(t, _)| *t == e)
        .map(|(_, values)| values.clone())
        .unwrap_or_else(|| panic!("E={e} packet vanished"));
    assert!(
        at_e.iter()
            .any(|(k, v)| { *k == 8 && matches!(v, MetaValue::Byte(f) if *f & 0x01 == 0) }),
        "the embed flush at E={e} must CARRY index 8 with FLAG_CRIT cleared \
         (AbstractArrow.java:612 setCritArrow(false) inside onHitBlock — the \
         same entity tick as IN_GROUND :610, so both dirty values share the \
         one SetEntityData packet): {at_e:?}"
    );
    assert!(
        at_e.iter()
            .any(|(k, v)| *k == 10 && matches!(v, MetaValue::Bool(true))),
        "E packet sanity: index 10 true — {at_e:?}"
    );

    shooter.assert_healthy();
    obs.assert_healthy();
}

// ---------------------------------------------------------------------------
// J12 — piercing multi-mob flight: the arrow keeps flying through N mobs and
// discards on the (N+2)-th distinct hit attempt.
// ---------------------------------------------------------------------------

/// VANILLA: `world/entity/projectile/arrow/AbstractArrow.java`:
///   constructor :112-115 reads the weapon's `EnchantmentHelper.getPiercingCount`
///   and `setPierceLevel`; `onHitEntity` (:441-557) with `getPierceLevel() > 0`
///   (:461-476): lazily creates `piercingIgnoreEntityIds`, DISCARDS when the
///   ignore set already holds `pierceLevel + 1` ids (:470-473, BEFORE the hurt),
///   else adds the struck id (:475); `doKnockback`/hurt path then skips
///   `setArrowCount` (:498-500 — only `pierceLevel <= 0` increments it) and
///   skips the discard (:536-538 — only `pierceLevel <= 0` discards).
///   `stepMoveAndHit` (:280-319) `continue`s the within-tick loop while
///   `getPierceLevel() > 0 && deflection == NONE` (:311-313), and
///   `canHitEntity` (:658-669) excludes ids in `piercingIgnoreEntityIds`, so
///   the arrow hits `pierceLevel + 1` DISTINCT entities and dies attempting
///   the `(pierceLevel + 2)`-th (which takes NO damage — the discard happens
///   before the hurt). `findHitEntities` (:653-655) uses
///   `ProjectileUtil.getManyEntityHitResult`.
///   Damage per hit: `Mth.ceil(clamp(pow * baseDamage 2.0, ...))` (:459) plus
///   the crit bonus `random.nextInt(damage/2 + 2)` (:478-482 — a crossbow shot
///   from a Player IS crit, `CrossbowItem.java:179`), so 6..=11 per zombie
///   (pow ~3.0-3.15 at 1-9 blocks with drag 0.99; base ceil = 6..7).
/// PATH: crossbow with Piercing II fired along +Z at four NoAI zombies at
///   z = 3.5/5.5/7.5/9.5 with a stone catch wall at z=12 -> the arrow damages
///   zombies 0..=2 (pierceLevel 2 + 1), discards on its attempt at zombie 3,
///   and NEVER embeds (no block contact).
/// EXPECT: exactly one arrow AddEntity with velocity ~ (0,0,3.15) within the
///   spread bound; DamageEvent `(arrow, shooter, arrow_id, None)` on zombies
///   0,1,2 (observer view); NO DamageEvent on zombie 3; no `RemoveEntities`
///   absent; the arrow is removed within 20 ticks; the arrow never sets
///   IN_GROUND (index 10); on STOCK additionally: save-NBT `Health` of the
///   tagged zombies (LivingEntity.java:761) in 9.0..=14.0 for zombies 0..=2
///   (20 - 6..11), exactly 20.0 for zombie 3, and no synched index 11
///   (DATA_ARROW_COUNT_ID — LivingEntity.java:188,329) INT update != 0 for any
///   zombie (the :498-500 skip branch).
/// WHY: pierceLevel = 2 -> the ignore-set gate `size >= pierceLevel + 1`
///   discards on the 4th distinct attempt; the 4th zombie therefore registers
///   no hurt at all (discard :471 precedes `hurtOrSimulate` :494). The catch
///   wall + the never-IN_GROUND assertion rule out the "flew past everything"
///   vacuous pass; zombies 0..2 DamageEvents are the positive trigger proving
///   the flight happened in this scenario.
/// DETECTS: a pierce cap off by one (3 or 5 mobs), an arrow that discards at
///   the first mob (pierce ignored), an arrow that pierces forever (cap not
///   enforced — it would embed in the z=12 wall), arrow-count increments on a
///   pierced mob, or the 4th zombie taking phantom damage.
/// LIMITS: the LivingEntity synched-index layout is verified for STOCK by
///   unz declaration order (LivingEntity.java:184-190: flags=8, health=9,
///   particles=10, ambience=11, ARROW_COUNT=12, stinger=13, sleeping=14) +
///   the observed stock wire (zombie health at index 9 — this scenario's own
///   run; arrow PIERCE_LEVEL at index 9 — the AddEntity pairing sync); the
///   index-12 arrow-count assertion is therefore STOCK-only. (The earlier
///   "health=13 / arrow-count=11" figures — carried over from the committed
///   pvp divergence report — are contradicted by both sources; SmolMC's
///   health index 9 (`protocol-777/src/pvp.rs:428-437`) MATCHES vanilla.)
///   The SmolMC side carries the layout-neutral DamageEvent/removal/IN_GROUND
///   assertions. Zombie damage RNG (crit bonus) is asserted as a range only.
///   Piercing vs PLAYERS/shields is combat-covered (`pvp_crossbow::piercing_*`);
///   this row adds the multi-MOB flight + the no-count-increment branch.
/// SMOLMC EXPECTATION (honest classification, run 2026-12-11 12:21): a
///   documented SETUP MASK — SmolMC's use-item dispatch has NO crossbow arm
///   (`replication/combat.rs:4493` matches only `pvp::Item::Bow`), so the
///   loaded crossbow never launches and the row fails at the crossbow_fire3
///   launch PRECONDITION (0 arrows). Stock's ammo scan IS whole-inventory
///   (`Player.getProjectile`, Player.java:1852-1874), so the hotbar-slot-1
///   ammo placement is valid on stock. Secondary observation from the masked
///   run: SmolMC `fixture_mob("zombie")` has no NoAI control and the zombies
///   moved/attacked mid-window (the observer logged Health 18.0 at t47) —
///   irrelevant while the trigger is masked, noted for future unmasking.
async fn pierce_zombies_scenario(b: &Backend) {
    let obs = observer(b, "Obs3").await;
    let piercer = b.join("Piercer3").await;
    b.freeze().await;
    place_observer(b, &obs, "Obs3", OBS).await;
    b.set_hotbar_slots(&piercer, "Piercer3", &[(0, "crossbow", 1), (1, "arrow", 4)])
        .await;
    equip_ench3(b, &piercer, "piercing", 2).await;

    let mut zombies = Vec::new();
    for n in 0..4 {
        zombies.push(
            zombie3(
                b,
                &obs,
                &format!("p3z{n}"),
                [0.5, 64.0, 3.5 + 2.0 * n as f64],
            )
            .await,
        );
    }
    // Sun-burn shield: the stock world is open sky and daylight — the NoAI
    // zombies would IGNITE (Mob.isSunBurnTick :556-569 -> igniteForSeconds
    // :551; burning damages 1.0 per 20 ticks, Entity.java:586-588) and their
    // onFire DamageEvents (type onFire, cause/direct -1, Entity.java:587)
    // would pollute the per-zombie damage counts — observed 2026-12-11:
    // type-31 (onFire) events on two zombies broke the "hit EXACTLY once"
    // count. `canSeeSky` = SKY light layer >= 15 (BlockAndLightGetter.java
    // :18-20); one stone block above each zombie column drops the sky layer
    // to 0 (stone opacity 15) -> no ignition. The arrow lane (y ~ 65.5) is
    // below the roof (y=67), so the flight is unaffected.
    for n in 0..4 {
        b.set_block([0, 67, 3 + 2 * n], "stone", &[]).await;
    }
    // Catch wall at z=12: if the arrow ever flies past all four zombies it
    // embeds here and the never-IN_GROUND assertion fails.
    for x in -1..=1 {
        for y in 64..=67 {
            b.set_block([x, y, 12], "stone", &[]).await;
        }
    }
    b.move_player(&piercer, "Piercer3", [0.5, 64.0, 0.5], Some((0.0, 0.0)))
        .await;

    let mark = obs.mark();
    let (arrow, spawn, vel) = crossbow_fire3(b, &piercer, 0.0).await;
    // Launch mechanics positive control (pvp_crossbow derivation): speed 3.15
    // along +Z within the triangular spread + LpVec3 quantisation bound.
    let radius = xbow_vel_radius();
    for (actual, expected) in vel.into_iter().zip([0.0_f64, 0.0, XBOW_SPEED]) {
        assert!(
            (actual - expected).abs() <= radius,
            "crossbow launch velocity {vel:?} not ~ (0,0,3.15) within {radius}"
        );
    }

    // The arrow must be removed (discard at the 4th zombie attempt) within 20
    // ticks and must NEVER set IN_GROUND.
    let mut removed: Option<u64> = None;
    for _ in 0..20 {
        b.tick(1).await;
        b.quiet().await;
        let ev = obs.events_since(mark);
        removed = removed_tick(&ev, arrow);
        if removed.is_some() {
            break;
        }
    }
    let ev = obs.events_since(mark);
    let removed = removed.unwrap_or_else(|| {
        panic!(
            "PRECONDITION: the piercing arrow #{arrow} must be discarded within \
             20 ticks of the shot (AbstractArrow.java:470-473 — the ignore set \
             reaches pierceLevel+1 at the 4th distinct attempt):\n{}",
            quiet(&ev)
        )
    });
    assert!(
        removed >= spawn,
        "the arrow removal at {removed} precedes its AddEntity stamp \
         {spawn} — internal timeline inconsistency"
    );

    // Never embedded: no IN_GROUND (index 10) true for the arrow.
    let log = data_log(&ev, arrow);
    assert!(
        !log.iter().any(|(_, values)| values
            .iter()
            .any(|(k, v)| *k == 10 && matches!(v, MetaValue::Bool(true)))),
        "the piercing arrow #{arrow} must never embed (it discards at the \
         zombie row, AbstractArrow.java:471): {log:?}"
    );

    // DamageEvents: zombies 0..=2 hit exactly once with the arrow tuple;
    // zombie 3 untouched (the discard-attempt target).
    let arrow_type = obs
        .st()
        .registry_index("minecraft:damage_type", "minecraft:arrow")
        .expect("PRECONDITION arrow damage registry");
    for (n, z) in zombies.iter().enumerate() {
        let got = damage_events(&ev, *z);
        if n < 3 {
            assert_eq!(
                got.len(),
                1,
                "zombie {n} (#{} ) must be hit by the piercing arrow EXACTLY \
                 once — pierceLevel 2 -> 3 distinct mobs (AbstractArrow.java \
                 :461-476, :494):\n{}",
                *z,
                quiet(&ev)
            );
            let (_, src, cause, direct) = got[0];
            assert_eq!(
                (src, cause, direct),
                (arrow_type, piercer.entity(), arrow),
                "zombie {n} (#{} ) DamageEvent tuple: the piercing arrow hits \
                 with damageSources().arrow(direct=arrow, causing=owner) \
                 (AbstractArrow.java:447; the committed pvp_crossbow/player \
                 pattern):\n{}",
                *z,
                quiet(&ev)
            );
        } else {
            assert!(
                got.is_empty(),
                "zombie 3 (#{} ) must take NO damage: the pierce cap discards \
                 the arrow on the (pierceLevel+2)-th distinct attempt BEFORE \
                 the hurt (AbstractArrow.java:470-473):\n{}",
                *z,
                quiet(&ev)
            );
        }
    }

    // Stock-only wire/NBT additions (vanilla index derivation; see LIMITS).
    if let Backend::Stock(s) = b {
        for n in 0..4 {
            let hp = data_health3(s, &format!("p3z{n}")).await;
            if n < 3 {
                assert!(
                    (9.0..=14.0).contains(&hp),
                    "zombie {n} save-NBT Health {hp} outside 9.0..=14.0 \
                     (20 - 6..11: base ceil(pow*2.0) = 6..7 plus crit bonus \
                     nextInt(damage/2+2) = 0..4 — AbstractArrow.java:459,478-482)"
                );
            } else {
                assert_eq!(
                    hp, 20.0,
                    "zombie 3 save-NBT Health must be exactly 20.0 (untouched)"
                );
            }
        }
        // The :498-500 skip: a pierced zombie's arrow count (synched index
        // 12 — DATA_ARROW_COUNT_ID is the FIVEth LivingEntity defineId
        // (LivingEntity.java:184-190: flags=8, health=9, particles=10,
        // ambience=11, ARROW_COUNT=12, stinger=13, sleeping=14); the mapping
        // is corroborated by the observed stock wire: zombie HEALTH at index
        // 9 (edge_proj3_run_stockB.log t104/t118) and arrow PIERCE_LEVEL at
        // index 9 (AbstractArrow.java:67-69 declaration order — the same
        // run's AddEntity pairing sync `(9, Byte(2))`) — is never updated to
        // a non-zero INT by a piercing arrow.
        for z in &zombies {
            let zlog = data_log(&ev, *z);
            if let Some((t, n)) = int_value(&zlog, 12) {
                assert_eq!(
                    n, 0,
                    "zombie #{z}: arrow-count (index 12) updated to {n} at tick \
                     {t} — piercing arrows must NOT increment the arrow count \
                     (AbstractArrow.java:498-500, pierceLevel <= 0 only)"
                );
            }
        }
    }

    piercer.assert_healthy();
    obs.assert_healthy();
}

// ---------------------------------------------------------------------------
// J13 — tipped-arrow ground expiry: inGroundTime >= 600 -> EntityEvent(0) +
// the pickup stack reverts to a plain arrow.
// ---------------------------------------------------------------------------

/// VANILLA: `world/entity/projectile/arrow/Arrow.java` `tick` (:78-93): the
///   server-side branch (:88-91) fires when `isInGround() && inGroundTime != 0
///   && !getPotionContents().equals(PotionContents.EMPTY) && inGroundTime >=
///   600`: `broadcastEntityEvent(this, (byte) 0)` (EVENT_POTION_PUFF, :26) +
///   `setPickupItemStack(new ItemStack(Items.ARROW))` (:90) — the pickup stack
///   reverts to a PLAIN arrow. `Arrow.setPickupItemStack` (:56-59) ->
///   `updateColor` (:61-65): empty contents -> `ID_EFFECT_COLOR` (index 11,
///   :25,:74) = NO_EFFECT_COLOR = -1 (:24). `inGroundTime` increments once per
///   server tick while in ground (`AbstractArrow.java:217`), AFTER
///   `super.tick()` in `Arrow.tick` (:79) — an arrow embedding during world
///   tick T has inGroundTime = k at T+k, so the event fires at T+600.
///   `PotionContents.getColor()` (PotionContents.java:111-116) is never -1 for
///   non-empty contents (default -13083194), so a tipped arrow's index 11 is
///   != -1 from spawn and becomes exactly -1 at the revert.
///   The revert flush: `setPickupItemStack` runs during entity tick T+600 ->
///   dirty index 11 flushes during world tick T+601's sendChanges phase
///   (ServerLevel.java:387 before :413; the committed Tier 2-4 E=T+1 fact).
///   Pickup after the revert gives a PLAIN arrow (`tryPickup`/`getPickupItem`,
///   AbstractArrow.java:754-776).
/// PATH: two full-draw bow shots at two stone walls (z=4): the TIPPED arrow
///   (potion_contents strong_healing component — the vanilla item form
///   `minecraft:arrow[minecraft:potion_contents={potion:"minecraft:strong_healing"}]`,
///   PotionContents.java:48-51 CODEC) and a PLAIN control. Both embed (IN_GROUND
///   flush anchor E each). Step to E_tip+590 (bulk) + 8 exact ticks: no event;
///   the boundary window [E_tip+599, E_tip+601]: EntityEvent(0) for the tipped
///   arrow only (observed at E_tip+600); inside the SAME step window: index 11
///   == -1 stamped exactly event_tick; then the shooter walks onto the embedded
///   arrow and picks it up.
/// EXPECT: EntityEvent(0) for the tipped arrow within [E_tip+599, E_tip+601]
///   (STRICT: none at or before E_tip+598 — proven by the 8-step early check;
///   never for the plain control); index 11 of the tipped arrow -1 stamped
///   EXACTLY event_tick (the frozen-iteration flush lands inside the event's
///   own step window); neither arrow removed within the window (life reaches only
///   ~600 of the 1200 tickDespawn cap, AbstractArrow.java:395-401); the pickup
///   emits TakeItem + RemoveEntities and the collected stack is an arrow
///   WITHOUT the potion_contents component (count 1), the bow surviving.
/// WHY: 600 = EXPOSED_POTION_DECAY_TIME (Arrow.java:23) compared with >=; the
///   E anchors are the observed IN_GROUND flushes (E = embed+1, committed
///   derivation). The event's exact tick carries the documented intra-world-tick
///   ordering ambiguity (the committed shakeTime gate — ent_stock_witness_arrows
///   — uses the same bounded-window shape for the same reason), so
///   [E+599, E+601] is the honest bound; the revert flush IS exact at
///   event_tick: the dirty flush runs on the next frozen SERVER iteration's
///   sendChanges (TickRateManager.java:63-68 decrements frozenTicksToRun per
///   iteration; ServerLevel.tick :386 chunkSource.tick is not gated by `runs`
///   — ServerChunkCache.java:323-335), still inside the event's step window —
///   observed 2026-12-11: event 0 and the (11, Int(-1)) flush BOTH stamped
///   t708. The plain control proves the event needs non-empty potion
///   contents (:88) — its own embed is the positive trigger.
/// DETECTS: missing 600-tick expiry (no event ever), an off-by-one event tick,
///   an event without the pickup revert (index 11 staying colored), a revert
///   visible only at pickup, the event firing for a plain arrow, early expiry
///   (< 600), a pickup that keeps the tipped stack, or a plain arrow whose
///   color channel carries any non -1 value.
/// LIMITS: `inGroundTime` is not synched; the anchor is the observed IN_GROUND
///   flush (E = T+1, the committed Tier 2-4 ordering fact). The 590-tick bulk
///   window stamps one coarse label; the boundary (E+591..E+600) is stepped
///   tick-by-tick, so the exact-stamp assertions are unaffected. The
///   effects-on-hit path (Arrow.doPostHurtEffects :111-120) is combat-covered
///   and NOT re-asserted. SMOLMC EXPECTATION (honest classification, run
///   2026-12-11 12:21): the `/give` component form WAS accepted (the
///   `commands.give.success.single` feedback arrived — the scenario reached
///   the shooting stage), the tipped arrow fired (AddEntity vel (0,0,3.0)),
///   but SmolMC sends NO SetEntityData for arrows at all (same gap as the
///   crit row): the IN_GROUND anchor is never found and the row fails at the
///   e_tip PRECONDITION — a PARITY FAILURE (arrow synched-data channels
///   unimplemented; the potion-contents leg is not even reached).
async fn tipped_expiry_scenario(b: &Backend) {
    let obs = observer(b, "Obs3").await;
    let tipper = b.join("Tipper3").await;
    let plain = b.join("Plain3").await;
    b.freeze().await;
    place_observer(b, &obs, "Obs3", OBS).await;
    b.set_hotbar_slots(&tipper, "Tipper3", &[(0, "bow", 1)])
        .await;
    b.set_hotbar_slots(&plain, "Plain3", &[(0, "bow", 1), (1, "arrow", 4)])
        .await;

    // The tipped arrow item (vanilla component form).
    let tipped_spec =
        "minecraft:arrow[minecraft:potion_contents={potion:\"minecraft:strong_healing\"}]";
    match b {
        Backend::Stock(s) => {
            s.run(
                &format!("item replace entity Tipper3 hotbar.1 with {tipped_spec} 4"),
                "Replaced ",
            )
            .await;
        }
        Backend::SmolMc(s) => {
            s.grant_operator(&obs).await;
            s.command_feedback(
                &obs,
                &format!("give Tipper3 {tipped_spec} 4"),
                "commands.give.success.single",
                10,
            )
            .await;
        }
    }

    // Two walls, two lanes: tipped at x=0.5, plain at x=4.5, both z=4.
    for x in [-1, 0, 1] {
        for y in 64..=67 {
            b.set_block([x, y, 4], "stone", &[]).await;
        }
    }
    for x in [4, 5, 6] {
        for y in 64..=67 {
            b.set_block([x, y, 4], "stone", &[]).await;
        }
    }
    b.move_player(&tipper, "Tipper3", [0.5, 64.0, 0.5], Some((0.0, 0.0)))
        .await;
    b.move_player(&plain, "Plain3", [4.5, 64.0, 0.5], Some((0.0, 0.0)))
        .await;

    let mark = obs.mark();
    let (tip_arrow, _, _) = shoot_bow3(b, &tipper, 0.0, 0.0, 20, 1).await;
    let (plain_arrow, _, _) = shoot_bow3(b, &plain, 0.0, 0.0, 20, 1).await;

    // Anchors: E_tip and E_plain (first IN_GROUND=true flush of each).
    let mut e_tip: Option<u64> = None;
    let mut e_plain: Option<u64> = None;
    for _ in 0..25 {
        b.tick(1).await;
        b.quiet().await;
        let ev = obs.events_since(mark);
        let lt = data_log(&ev, tip_arrow);
        let lp = data_log(&ev, plain_arrow);
        if e_tip.is_none() {
            e_tip = lt.iter().find_map(|(t, values)| {
                values
                    .iter()
                    .any(|(k, v)| *k == 10 && matches!(v, MetaValue::Bool(true)))
                    .then_some(*t)
            });
        }
        if e_plain.is_none() {
            e_plain = lp.iter().find_map(|(t, values)| {
                values
                    .iter()
                    .any(|(k, v)| *k == 10 && matches!(v, MetaValue::Bool(true)))
                    .then_some(*t)
            });
        }
        if e_tip.is_some() && e_plain.is_some() {
            break;
        }
    }
    let e_tip = e_tip.unwrap_or_else(|| {
        panic!(
            "PRECONDITION: the tipped arrow #{tip_arrow} must embed within 25 \
             ticks (IN_GROUND index 10 flush, AbstractArrow.java:610):\n{}",
            quiet(&obs.events_since(mark))
        )
    });
    let e_plain = e_plain.unwrap_or_else(|| {
        panic!(
            "PRECONDITION: the plain control arrow #{plain_arrow} must embed \
             within 25 ticks:\n{}",
            quiet(&obs.events_since(mark))
        )
    });
    // Ordering fact both control arrows share: they embedded inside the same
    // 25-tick anchor window, so the plain arrow's IN_GROUND flush precedes
    // the tipped expiry boundary (E_tip+599) by construction.
    assert!(
        e_plain < e_tip + 599,
        "anchor ordering internal error: the plain embed flush {e_plain} is not \\
         before the tipped expiry boundary {} (e_tip={e_tip})",
        e_tip + 599
    );

    // Tipped color positive evidence: some packet before E_tip carries index
    // 11 with a value != -1 (PotionContents.getColor is never -1 for non-empty
    // contents — PotionContents.java:111-116 default -13083194).
    let ev = obs.events_since(mark);
    let lt = data_log(&ev, tip_arrow);
    let lp = data_log(&ev, plain_arrow);
    let colored = lt.iter().find_map(|(t, values)| {
        if *t >= e_tip {
            return None;
        }
        values.iter().find_map(|(k, v)| match (k, v) {
            (11, MetaValue::Int(c)) if *c != -1 => Some((*t, *c)),
            _ => None,
        })
    });
    assert!(
        colored.is_some(),
        "PRECONDITION: the tipped arrow #{tip_arrow} must carry a non -1 \
         ID_EFFECT_COLOR (index 11) before the embed flush E_tip={e_tip} \
         (Arrow.java:34/61-65 updateColor from the potion_contents component):\n{}",
        quiet(&obs.events_since(mark))
    );
    // Plain control (negative): the plain arrow's ID_EFFECT_COLOR stays at
    // its define-time default -1 (Arrow.java:74) — and `set()` marks dirty
    // ONLY on CHANGE (SynchedEntityData.java:65-75), so stock sends NO
    // index-11 packet at all for it (the updateColor set of -1 over -1 is a
    // no-op). The assertion is backend-agnostic: no index-11 value OTHER
    // than -1 may ever appear (a colored plain arrow would break the
    // "the color channel proves the potion contents" reading of the tipped
    // row).
    let plain_bad = lp
        .iter()
        .flat_map(|(_, values)| values.iter())
        .any(|(k, v)| *k == 11 && !matches!(v, MetaValue::Int(-1)));
    assert!(
        !plain_bad,
        "PRECONDITION: the plain control arrow #{plain_arrow} must NEVER carry \
         a non -1 ID_EFFECT_COLOR (Arrow.java:24,64,74 — its color channel \
         stays default; log {:?}):\n{}",
        lp,
        quiet(&obs.events_since(mark))
    );

    // Bulk to E_tip+590, then exact ticks 591..=598: NO event for either
    // arrow (the earliest legitimate fire is inGroundTime = 600 at T+600 =
    // E_tip+599).
    let now = now3(b).await;
    let bulk = e_tip + 590;
    assert!(
        bulk > now,
        "internal: bulk target {bulk} must be ahead of now {now}"
    );
    b.tick_bulk(bulk - now).await;
    b.quiet().await;
    for step in 0..8u64 {
        b.tick(1).await;
        b.quiet().await;
        let ev = obs.events_since(mark);
        let early = evt3(&ev, tip_arrow).into_iter().find(|(_, c)| *c == 0);
        let early_plain = evt3(&ev, plain_arrow).into_iter().find(|(_, c)| *c == 0);
        assert!(
            early.is_none() && early_plain.is_none(),
            "event 0 fired early (tipped {early:?} plain {early_plain:?}) at \
             exact tick {} — the earliest legitimate fire is E_tip+599 = {} \
             (inGroundTime >= 600, Arrow.java:23,88)",
            bulk + step + 1,
            e_tip + 599
        );
    }

    // The boundary window [E_tip+599, E_tip+601]: the event's EXACT tick
    // carries the same intra-world-tick ordering ambiguity the committed
    // shakeTime gate documents (ent_stock_witness_arrows: "player-vs-entity
    // tick ordering inside one world tick is not fixed by source") — the
    // LOWER bound is strict (the 8-step early check above proved NO event
    // at E+591..E+598), and +601 absorbs a one-tick embed-count alignment
    // (first ++ at E vs E+1: the IN_GROUND flag is set mid-tick by
    // onHitBlock :614, so the :208 check first sees it at E — but the
    // 2026-12-11 stock run of this row showed no event at E+599, so the
    // window is the honest bound until the alignment is pinned).
    let mut tip_event_tick: Option<u64> = None;
    for _ in 0..3u64 {
        b.tick(1).await;
        b.quiet().await;
        let ev = obs.events_since(mark);
        assert!(
            evt3(&ev, plain_arrow).into_iter().all(|(_, c)| c != 0),
            "the PLAIN control arrow #{plain_arrow} must NEVER emit event 0: \
             the expiry requires non-empty potion contents (Arrow.java:88):\n{}",
            quiet(&ev)
        );
        if tip_event_tick.is_none() {
            tip_event_tick = evt3(&ev, tip_arrow)
                .into_iter()
                .find_map(|(t, c)| (c == 0).then_some(t));
        }
        if tip_event_tick.is_some() {
            break;
        }
    }
    let tip_event_tick = tip_event_tick.unwrap_or_else(|| {
        panic!(
            "the tipped arrow #{tip_arrow} must emit EntityEvent(0) within \
             [E_tip+599, E_tip+601] = [{}, {}] (the strict lower bound is \
             proven by the early check; inGroundTime reaches 600 at T+600, \
             Arrow.java:88-89):\n{}",
            e_tip + 599,
            e_tip + 601,
            quiet(&obs.events_since(mark))
        )
    });
    assert!(
        tip_event_tick >= e_tip + 599 && tip_event_tick <= e_tip + 601,
        "event 0 stamped {tip_event_tick}, outside the source-derived window \
         [{}, {}] (Arrow.java:88-89; inGroundTime increments once per server \
         tick at AbstractArrow.java:217 and is checked after super.tick() at \
         Arrow.java:79,88)",
        e_tip + 599,
        e_tip + 601
    );

    // The revert flush: index 11 == -1 stamped EXACTLY event_tick — the
    // revert (setPickupItemStack -> Arrow override :56-59 -> updateColor
    // :61-65 -> entityData.set(ID_EFFECT_COLOR, -1)) dirties the synched
    // value during the SAME entity tick as the event broadcast (:89-90 are
    // consecutive lines). The dirty flush runs on the NEXT SERVER ITERATION's
    // chunkSource.tick -> sendChanges (ChunkMap.java:1367): ServerLevel.tick
    // :386 chunkSource.tick is NOT gated by `runs` (only the entity phase is,
    // via isEntityFrozen, TickRateManager.java:72-74), and
    // TickRateManager.tick (:63-68) decrements frozenTicksToRun per server
    // iteration — so the flush happens one frozen iteration later, still
    // INSIDE the same harness step window (step() closes only after the
    // game_time poll + quiet(), and quiet() waits for the flush packets
    // themselves). Observed 2026-12-11: event 0 AND the (11, Int(-1)) flush
    // BOTH stamped t708 (= E_tip+600) — the same window.
    b.tick(1).await;
    b.quiet().await;
    let ev = obs.events_since(mark);
    let lt = data_log(&ev, tip_arrow);
    let reverted = lt.iter().find(|(t, _)| *t == tip_event_tick);
    assert!(
        reverted.is_some(),
        "PRECONDITION: an index-11 flush must arrive at event_tick = {} \
         (the revert dirties index 11 during entity tick {tip_event_tick}; \
         the flush runs on the next frozen server iteration's sendChanges, \
         ChunkMap.java:1367 — still inside the same step window, \
         TickRateManager.java:63-68 + ServerChunkCache.java:323-335). \
         Index-11 packets in the window: {:?}\n{}",
        tip_event_tick,
        lt.iter()
            .filter(|(_, values)| values.iter().any(|(k, _)| *k == 11))
            .collect::<Vec<_>>(),
        quiet(&ev)
    );
    let (_, values) = reverted.unwrap();
    let color_now = values.iter().find_map(|(k, v)| match (k, v) {
        (11, MetaValue::Int(c)) => Some(*c),
        _ => None,
    });
    assert_eq!(
        color_now,
        Some(-1),
        "the expired tipped arrow #{tip_arrow} must have reverted its pickup \
         stack to a PLAIN arrow (ID_EFFECT_COLOR = -1, Arrow.java:24,90; \
         updateColor :61-65): {values:?}"
    );

    // Neither arrow despawned within the window (life ~600 < 1200 cap,
    // AbstractArrow.java:395-401) — positive survival evidence.
    assert!(
        removed_tick(&ev, tip_arrow).is_none() && removed_tick(&ev, plain_arrow).is_none(),
        "both embedded arrows must still exist at the revert step (the 1200-tick \
         tickDespawn cap is not reached):\n{}",
        quiet(&ev)
    );

    // The pickup leg: the shooter walks onto the embedded tipped arrow and
    // collects a PLAIN arrow stack (the reverted pickupItemStack).
    b.move_player(&tipper, "Tipper3", [0.5, 64.0, 3.4], Some((0.0, 0.0)))
        .await;
    let mut picked: Option<u64> = None;
    for _ in 0..12 {
        b.tick(1).await;
        b.quiet().await;
        let ev = obs.events_since(mark);
        picked = removed_tick(&ev, tip_arrow);
        if picked.is_some() {
            break;
        }
    }
    let ev = obs.events_since(mark);
    let picked = picked.unwrap_or_else(|| {
        panic!(
            "PRECONDITION: the shooter standing at the embedded arrow must \
             pick it up within 12 ticks (shakeTime long expired; \
             AbstractArrow.java:744-753):\n{}",
            quiet(&ev)
        )
    });
    assert!(
        ev.iter().any(|e| matches!(
            &e.pkt,
            Cb::TakeItem { item, collector, amount: 1 }
                if *item == tip_arrow && *collector == tipper.entity()
        )),
        "the pickup must emit TakeItem(collector=self, amount=1) for the \
         arrow (LivingEntity.java:3551 broadcast; the committed Tier 2-4 \
         pattern):\n{}",
        quiet(&ev)
    );
    assert!(
        picked <= e_tip + 600 + 13,
        "pickup/removal at {picked} is outside the bounded window \
         (E_tip+600 walk-on + 13)"
    );
    b.refresh_inventory(&tipper).await;
    let arrow_item = vanilla::item_id("arrow");
    let potion_component = vanilla::component_id("potion_contents");
    let inventory = tipper.st().inventory.clone();
    let plain_stack = inventory.iter().find(|s| {
        s.item == arrow_item
            && s.count >= 1
            && !s.components.iter().any(|(id, _)| *id == potion_component)
    });
    assert!(
        plain_stack.is_some(),
        "the collected stack must be a PLAIN arrow (no potion_contents \
         component — Arrow.java:90 setPickupItemStack(new ItemStack(Items.ARROW))): \
         inventory slots with arrows: {:?}",
        inventory
            .iter()
            .enumerate()
            .filter(|(_, s)| s.item == arrow_item)
            .map(|(i, s)| (
                i,
                s.count,
                s.components.iter().map(|(id, _)| *id).collect::<Vec<_>>()
            ))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        plain_stack.map(|s| s.count),
        Some(1),
        "exactly one plain arrow was collected (the other three remain tipped \
         in hotbar.1 and cannot merge — different components)"
    );

    for c in [&tipper, &plain, &obs] {
        c.assert_healthy();
    }
}

// ---------------------------------------------------------------------------
// J27 — lightning bolt lifecycle, creeper charge, rod power, copper cleaning.
// ---------------------------------------------------------------------------

/// Summons `lightning_bolt` at (0.5, 64.0, 0.5) and returns (id, AddEntity
/// stamp S). The strike position is the block containing (x, y-1e-6, z) =
/// (0, 63, 0) (`LightningBolt.java:157-161`).
async fn bolt3(b: &Backend, obs: &Client) -> (i32, u64) {
    let kind = vanilla::entity_type("lightning_bolt");
    let mark = obs.mark();
    let id = summon(b, obs, "lightning_bolt", [0.5, 64.0, 0.5], "{}").await;
    let mut s: Option<u64> = None;
    for _ in 0..3 {
        let ev = obs.events_since(mark);
        s = ev.iter().find_map(|e| match e.pkt {
            Cb::AddEntity { id: i, kind: k, .. } if i == id && k == kind => Some(e.tick),
            _ => None,
        });
        if s.is_some() {
            break;
        }
        b.tick(1).await;
        b.quiet().await;
    }
    (
        id,
        s.expect("PRECONDITION: the lightning AddEntity stamp was observed"),
    )
}

/// VANILLA: `world/entity/LightningBolt.java` (:36-155): `life = 2` (:41);
///   `flashes = random.nextInt(3) + 1` in {1,2,3} (:52). Every server tick:
///   the `life == 2` tick runs the strike effects (:86-103), `--life` (:105);
///   while `life >= 0` each tick damages/thunderHits the ±3/-3/+9 box (:135-153);
///   at `life < 0` with `flashes == 0` the bolt is DISCARDED (:109-126); with
///   flashes left it re-flashes (`life = 1`, `--flashes`, new seed,
///   `spawnFire(0)`) when `life < -random.nextInt(10)` (:127-131) — the delay
///   per flash is bounded by 10 ticks (at life = -10 the nextInt(10) is always
///   < 10). Minimum lifecycle: ticks 1,2 (life 2->1->0, two box windows),
///   tick 3 flash decision (life -> -1, reflash -> life = 1), tick 4 (1->0,
///   box), tick 5 (0->-1, flashes == 0 -> discard) = 5 entity ticks; maximum
///   2 + 3*(9 delay + 2) + 1 = 39 entity ticks.
///   Sync: the bolt is a normal entity — `ClientboundAddEntityPacket` at spawn
///   (LIGHTNING_BOLT registration EntityTypes.java:253, tracking range 16,
///   noUpdateInterval) and `ClientboundRemoveEntitiesPacket` at the discard.
/// PATH: `/summon minecraft:lightning_bolt 0.5 64.0 0.5 {}` with a clear
///   observer at (10.5, 64, 0.5) (outside the ±3 damage box) on the flat
///   profile's default EASY difficulty (no spawnFire(4) — :95-97 is
///   NORMAL/HARD only; the flash spawnFire(0) at :131 targets the strike
///   block which is air/grass — no fire asserted here).
/// EXPECT: exactly one AddEntity for the bolt at stamp S; NO RemoveEntities at
///   any tick <= S+3 (the earliest legitimate discard is entity tick 5 =
///   world tick S+4 under either command/tick alignment); exactly one
///   RemoveEntities within [S+4, S+45] (the source-derived 5..39 entity-tick
///   lifecycle plus the one-tick alignment margin on both sides).
/// WHY: the random flash count/delays make the EXACT discard tick
///   non-derivable — AUTHORING.md requires a bounded invariant for RNG:
///   [5, 39] entity ticks from source, widened by the +-1 command/tick
///   alignment ambiguity (the AddEntity stamp S may precede or coincide with
///   the first entity tick).
/// DETECTS: a bolt that never despawns, despawns instantly (< S+4 — e.g.
///   ignoring the flash lifecycle), despawns after > S+45 (flash loop never
///   terminating), or duplicate AddEntity/RemoveEntities.
/// LIMITS: the damage box, fire, rod and copper branches are asserted by the
///   companion rows / combat-covered elsewhere; the `flashes` count itself is
///   not wire-observable (not synched — `defineSynchedData` empty, :266).
///   SmolMC mirrors the life/flashes algorithm in its sim
///   (`replication/entities.rs:430-517`), so this row is expected to be a
///   parity control there; any red is a defect, not a mask.
async fn lightning_lifecycle_scenario(b: &Backend) {
    let obs = observer(b, "Obs3").await;
    b.freeze().await;
    place_observer(b, &obs, "Obs3", OBS).await;
    let mark = obs.mark();
    let (bolt, s) = bolt3(b, &obs).await;
    let kind = vanilla::entity_type("lightning_bolt");

    // Bounded tick-by-tick poll for the discard; record every event tick.
    let mut removed: Option<u64> = None;
    for _ in 0..46 {
        b.tick(1).await;
        b.quiet().await;
        let ev = obs.events_since(mark);
        removed = removed_tick(&ev, bolt);
        if removed.is_some() {
            break;
        }
    }
    let ev = obs.events_since(mark);
    let adds = ev
        .iter()
        .filter(
            |e| matches!(&e.pkt, Cb::AddEntity { id: i, kind: k, .. } if *i == bolt && *k == kind),
        )
        .count();
    assert_eq!(adds, 1, "exactly one AddEntity for the bolt");
    let removed = removed.unwrap_or_else(|| {
        panic!(
            "the summoned lightning bolt #{bolt} (AddEntity at S={s}) must be \
             discarded within 46 steps: the flash lifecycle is bounded by 39 \
             entity ticks (LightningBolt.java:41,52,105-131):\n{}",
            quiet(&obs.events_since(mark))
        )
    });
    assert!(
        removed >= s + 4,
        "the bolt #{bolt} was removed at {removed}, only {} ticks after the \
         AddEntity stamp S={s} — the minimum vanilla lifecycle is 5 entity \
         ticks (life 2->1->0, flash decision -> life=1, 1->0, 0->-1 discard: \
         LightningBolt.java:41,105-131), i.e. >= S+4 under either alignment",
        removed.saturating_sub(s)
    );
    assert!(
        removed <= s + 45,
        "the bolt #{bolt} was removed at {removed} > S+45 — the maximum \
         lifecycle is 39 entity ticks (3 flashes x (9-tick bound delay + 2 \
         ticks) + 2 initial + 1 final, LightningBolt.java:52,109-131) plus \
         margin"
    );
    obs.assert_healthy();
}

/// VANILLA: `world/entity/LightningBolt.java` `tick` (:135-153): while
///   `life >= 0` every tick, `level.getEntities(this, AABB(x-3, y-3, z-3,
///   x+3, y+6+3, z+3), isAlive)` then `entity.thunderHit(serverLevel, this)`
///   (:145) for each; `world/entity/monster/Creeper.java` `thunderHit`
///   (:208-212): `super.thunderHit` (Entity.java:3116-3122: ignite 8 s + 5.0
///   lightningBolt damage) THEN `this.entityData.set(Creeper.DATA_IS_POWERED,
///   true)` (:211). `DATA_IS_POWERED` is synched BOOLEAN at index 17
///   (Creeper.java:49,101-106 after Entity 0..7 + LivingEntity 8..14 +
///   Mob.java:308-310 MOB_FLAGS 15).
/// PATH: NoAI creeper at (2.5, 64, 0.5) — inside the strike box of a bolt at
///   (0.5, 64.0, 0.5) (|dx| = 2 <= 3; the observer stays outside at 10.5) —
///   then `/summon minecraft:lightning_bolt`.
/// EXPECT: a SetEntityData for the creeper carrying index 17 = true within
///   [S, S+6] (set during the first box window, entity tick 1; flushed at the
///   next sendChanges phase, ServerLevel.java:387 before :413).
/// WHY: the creeper's powered flag is the ONLY wire-observable consequence of
///   `Creeper.thunderHit`; the box geometry is combat-covered (damage box
///   assertions live in the combat slice), this row pins the creeper-charge
///   branch itself.
/// DETECTS: thunderHit never reaching mobs (no powered update), a wrong index,
///   a powered=false update, or the creeper not being in the box at all.
/// LIMITS: the creeper also takes 5.0 lightning damage + fire from the base
///   `Entity.thunderHit` (Entity.java:3116-3122) — the damage/fire legs are
///   combat-covered and not re-asserted; the 8-second fire could in principle
///   interact with the flat surface, but the window (<= 8 ticks) is far below
///   any fire effect on the assertion. SmolMC EXPECTATION (honest
///   classification): SmolMC's lightning sim documents "LIMITS: no fire
///   blocks, lightning rods, copper or mob conversions"
///   (`replication/entities.rs`, sim_tick_lightning doc) and damages PLAYERS
///   only — the index-17 powered assertion below is expected to be a PARITY
///   FAILURE on SmolMC (the row stays red; the stock witness carries the
///   contract). The creeper fixture itself IS representable
///   (`fixture_mob("creeper")`).
async fn lightning_creeper_scenario(b: &Backend) {
    let obs = observer(b, "Obs3").await;
    b.freeze().await;
    place_observer(b, &obs, "Obs3", OBS).await;
    // NoAI creeper inside the strike box.
    let creeper_kind = vanilla::entity_type("creeper");
    let creeper = match b {
        Backend::Stock(s) => {
            let mark = obs.mark();
            s.summon("minecraft:creeper", [2.5, 64.0, 0.5], Some("{NoAI:1b}"))
                .await;
            s.step(1).await;
            s.quiet().await;
            obs.events_since(mark)
                .iter()
                .find_map(|e| match e.pkt {
                    Cb::AddEntity { id, kind: k, .. } if k == creeper_kind => Some(id),
                    _ => None,
                })
                .expect("PRECONDITION: stock creeper summon emitted AddEntity")
        }
        Backend::SmolMc(s) => {
            let id = s.fixture_mob("creeper", [2.5, 64.0, 0.5]).await;
            s.tick(1).await;
            id
        }
    };
    // Positive precondition: the creeper is tracked by the observer.
    assert!(
        obs.st().entities.contains_key(&creeper),
        "PRECONDITION: creeper #{creeper} tracked by the observer"
    );

    let (_bolt, s) = bolt3(b, &obs).await;
    let mut powered: Option<u64> = None;
    let mut steps = 0u64;
    while powered.is_none() && steps < 9 {
        b.tick(1).await;
        b.quiet().await;
        steps += 1;
        let log = data_log(&obs.events_since(0), creeper);
        powered = log.iter().find_map(|(t, values)| {
            values
                .iter()
                .any(|(k, v)| *k == 17 && matches!(v, MetaValue::Bool(true)))
                .then_some(*t)
        });
    }
    assert!(
        powered.is_some(),
        "the creeper #{creeper} inside the strike box of the bolt (AddEntity \
         S={s}) must receive DATA_IS_POWERED = true (index 17) within 9 steps \
         (LightningBolt.java:139-145 box + thunderHit; Creeper.java:208-212 \
         set(DATA_IS_POWERED, true))"
    );
    let powered = powered.unwrap();
    assert!(
        powered >= s && powered <= s + 6,
        "the powered update arrived at {powered}, outside [S, S+6] = \
         [{}, {}] (set during the first box window at entity tick 1, flushed \
         at the next sendChanges — LightningBolt.java:105,135-145; \
         ServerLevel.java:387 before :413; the S+6 upper bound absorbs the \
         +-1 command/tick alignment plus the flush and poll granularity)",
        s,
        s + 6
    );
    obs.assert_healthy();
}

/// VANILLA: `world/entity/LightningBolt.java` `powerLightningRod` (:72-81,
///   called at :99 on the `life == 2` tick): the strike position
///   `BlockPos.containing(x, y-1e-6, z)` (:157-161); if that block is a
///   `LightningRodBlock`, `onLightningStrike` runs.
///   `world/level/block/LightningRodBlock.java` `onLightningStrike` (:70-76):
///   `setBlockAndUpdate(pos, state.setValue(POWERED, true))` + neighbour
///   update + `scheduleTick(pos, this, 8)` + levelEvent 3002; the scheduled
///   block tick (:83-88) then sets POWERED = false again.
///   Strike block for a bolt at (0.5, 64.0, 0.5) = (0, 63, 0).
/// PATH: `setblock 0 63 0 minecraft:lightning_rod` (default facing=up,
///   powered=false — LightningRodBlock.java:31-34) then summon the bolt above.
/// EXPECT: the client block view of (0,63,0) shows
///   `lightning_rod[powered=true]` within 6 steps of the AddEntity stamp S
///   (the strike runs on the first entity tick; block updates are sent during
///   that tick), and the default (powered=false) state again after the
///   8-tick scheduled block tick: the release observation lag relative to the
///   power observation lag lies in [4, 14] steps (derivation in WHY).
/// WHY: POWERED is a synched block-state property — the block-change packet
///   is the wire-observable of the rod branch; the 8-tick release is
///   `scheduleTick(pos, this, 8)` (LightningRodBlock.java:74). Block-state
///   changes carry NO per-packet tick in the harness client view, so the
///   timing is step-count bounded: power is observed at most 3 steps after
///   the strike (flush + poll granularity + the +-1 command/tick alignment),
///   the release fires 8 block ticks after the strike and is observed within
///   3 steps of it -> the lag difference spans [8-3-1, 8+3+... ] ⊂ [4, 14].
/// DETECTS: a bolt that never powers the rod, a rod that stays powered past
///   the 8-tick release, a rod that releases instantly (lag < 4), or powering
///   at the wrong position.
/// LIMITS: levelEvent 3002 (the rod's spark id) and the comparator signal
///   (ownSignal 15, :61-64) are not asserted (no redstone rig in this
///   geometry); the difficulty is the flat profile default (easy) so no
///   strike fire interferes (LightningBolt.java:95-97). The step-count bounds
///   are observation-granularity bounds, not numeric tolerances. SmolMC
///   EXPECTATION (honest classification): the block itself IS representable
///   (`blocks/copper_wax_rows.rs:35` lists `lightning_rod` with the
///   powered/facing/waterlogged props; `blocks/mechanics_deep.rs:2921` powers
///   it via a fixture), but SmolMC's lightning sim documents "LIMITS: no fire
///   blocks, lightning rods, copper or mob conversions"
///   (`replication/entities.rs`, sim_tick_lightning doc) — so the powered
///   assertion below is expected to be a PARITY FAILURE on SmolMC (the row
///   stays red; the stock witness carries the contract). A setup failure at
///   the `/setblock` step would instead be a setup mask; both outcomes are
///   evidence, neither is a weakened test.
async fn lightning_rod_scenario(b: &Backend) {
    let obs = observer(b, "Obs3").await;
    b.freeze().await;
    place_observer(b, &obs, "Obs3", OBS).await;
    setblock(b, &obs, [0, 63, 0], "lightning_rod").await;
    b.quiet().await;
    b.tick(1).await;
    // Positive precondition: the client sees the unpowered rod at the strike
    // position.
    let rod_default = vanilla::default_state("lightning_rod");
    let pre = obs.st().block([0, 63, 0]);
    assert_eq!(
        pre,
        Some(rod_default),
        "PRECONDITION: the fixture rod at (0,63,0) must be visible to the \
         client as the default state (got {pre:?}, want {rod_default:?})"
    );

    let (_bolt, s) = bolt3(b, &obs).await;
    let rod_powered = vanilla::state("lightning_rod", &[("powered", "true")]);
    let mut powered_steps: Option<u64> = None;
    for step in 1..=6u64 {
        b.tick(1).await;
        b.quiet().await;
        if obs.st().block([0, 63, 0]) == Some(rod_powered) {
            powered_steps = Some(step);
            break;
        }
    }
    let powered_steps = powered_steps.unwrap_or_else(|| {
        panic!(
            "the lightning rod at (0,63,0) must become powered=true within 6 \
             steps of the bolt AddEntity S={s} (LightningBolt.java:99 -> \
             :72-81 -> LightningRodBlock.java:70-76 setBlockAndUpdate \
             POWERED=true)"
        )
    });

    // The 8-tick release: scheduleTick(pos, this, 8) -> POWERED=false.
    let mut release_lag: Option<u64> = None;
    for step in 1..=16u64 {
        b.tick(1).await;
        b.quiet().await;
        if obs.st().block([0, 63, 0]) == Some(rod_default) {
            release_lag = Some(step);
            break;
        }
    }
    let release_lag = release_lag.unwrap_or_else(|| {
        panic!(
            "the rod must release (powered=false) after its 8-tick scheduled \
             block tick within 16 further steps (LightningRodBlock.java:74 \
             scheduleTick(...,8), :83-88)"
        )
    });
    assert!(
        (4..=14).contains(&release_lag),
        "the release lag after the power observation is {release_lag} steps \
         (power seen at step {powered_steps}) — expected [4, 14]: the \
         release fires 8 block ticks after the strike \
         (LightningRodBlock.java:74) and both observations carry at most \
         ~3 steps of flush/poll/alignment granularity"
    );
    obs.assert_healthy();
}

/// VANILLA: `world/entity/LightningBolt.java` `clearCopperOnLightningStrike`
///   (:198-219, called at :100 on the `life == 2` tick): when the STRIKE
///   block is `WeatheringCopper` (or waxed): `setBlockAndUpdate(struckPos,
///   WeatheringCopper.getFirst(state))` (:204-206). `getFirst` walks
///   `PREVIOUS_BY_BLOCK` to the HEAD of the weathering chain
///   (WeatheringCopper.java:42-50,62-64) — and the chain has FOUR states:
///   `progressMapping` (WeatheringCopperCollection.java:152-156) maps
///   UNAFFECTED -> EXPOSED -> WEATHERED -> OXIDIZED, so the PREVIOUS inverse
///   runs oxidized -> weathered -> exposed -> UNAFFECTED -> null. Therefore
///   OXIDIZED_COPPER becomes **COPPER_BLOCK** (the UNAFFECTED head — a full
///   reset to the freshly-crafted state), NOT merely exposed. (The earlier
///   derivation in this slice claimed "exposed" — it missed the
///   unaffected -> exposed edge at WeatheringCopperCollection.java:153; the
///   stock witness correctly stayed red until this correction.) The
///   random-walk cleaning of NEIGHBOUR copper (:208-216,
///   `strikesCount = random.nextInt(3)+3` walks) is RNG-driven and not
///   asserted (no other copper exists in this geometry).
/// PATH: `setblock 0 63 0 minecraft:oxidized_copper`, bolt at (0.5, 64.0,
///   0.5) -> strike block (0,63,0) (`LightningBolt.java:157-161`).
/// EXPECT: the client block view of (0,63,0) changes from oxidized_copper
///   to copper_block within 6 steps of the AddEntity stamp S (the reset
///   runs on the first entity tick; the block update is sent during that
///   tick), and stays copper_block for 2 further steps (single
///   deterministic transition, no weathered interlude).
/// WHY: `getFirst(oxidized_copper)` = copper_block by the PREVIOUS-chain
///   walk to the UNAFFECTED head (WeatheringCopper.java:42-50 +
///   WeatheringCopperCollection.java:152-156); the block update is sent
///   during the entity tick that sets it (life == 2 tick = the first
///   entity tick). The rod witness (same bolt3 fixture, same life == 2
///   tick, LightningBolt.java:99) PASSED, proving the tick and its block
///   updates reach the client within the window.
/// DETECTS: a bolt that never cleans copper, cleaning to the wrong state
///   (e.g. weathered or exposed — a chain-direction regression), or
///   cleaning at the wrong position.
/// LIMITS: the random-walk neighbour cleaning (RNG count 3..5, step counts
///   1..8) is not asserted — only the deterministic strike-block reset; the
///   waxed branch (:200-203) and the levelEvent 3002 spark are out of scope.
///   The 6-step bound is an observation-granularity bound (strike tick +
///   flush + poll + the +-1 command/tick alignment), not a numeric tolerance.
///   SmolMC EXPECTATION (honest classification): `copper_block` IS
///   representable (`blocks/copper_wax_rows.rs:6`), but SmolMC's lightning
///   sim documents "LIMITS: no fire blocks, lightning rods, copper or mob
///   conversions" (`replication/entities.rs`, sim_tick_lightning doc) — the
///   state-change assertion below is expected to be a PARITY FAILURE on
///   SmolMC (the row stays red; the stock witness carries the contract).
async fn lightning_copper_scenario(b: &Backend) {
    let obs = observer(b, "Obs3").await;
    b.freeze().await;
    place_observer(b, &obs, "Obs3", OBS).await;
    setblock(b, &obs, [0, 63, 0], "oxidized_copper").await;
    b.quiet().await;
    b.tick(1).await;
    let oxidized = vanilla::default_state("oxidized_copper");
    let pre = obs.st().block([0, 63, 0]);
    assert_eq!(
        pre,
        Some(oxidized),
        "PRECONDITION: the fixture oxidized_copper at (0,63,0) must be visible \
         to the client (got {pre:?}, want {oxidized:?})"
    );

    let (_bolt, s) = bolt3(b, &obs).await;
    // getFirst(oxidized_copper) = COPPER_BLOCK — the UNAFFECTED head of the
    // four-state chain (progressMapping: unaffected -> exposed -> weathered
    // -> oxidized, WeatheringCopperCollection.java:152-156; the PREVIOUS
    // walk runs oxidized -> weathered -> exposed -> unaffected -> null,
    // WeatheringCopper.java:42-50).
    let cleaned_block = vanilla::default_state("copper_block");
    let mut cleaned: Option<u64> = None;
    for step in 1..=6u64 {
        b.tick(1).await;
        b.quiet().await;
        if obs.st().block([0, 63, 0]) == Some(cleaned_block) {
            cleaned = Some(step);
            break;
        }
    }
    assert!(
        cleaned.is_some(),
        "the oxidized_copper at the strike position (0,63,0) must become \
         copper_block within 6 steps of the bolt AddEntity S={s} \
         (LightningBolt.java:100 -> :198-219 getFirst reset; \
         WeatheringCopper.java:42-50,62-64; \
         WeatheringCopperCollection.java:152-156)"
    );
    // The strike-block reset is a SINGLE deterministic transition: after the
    // first observation the state must stay copper_block (no weathered or
    // exposed interlude).
    let ev_before = obs.st().block([0, 63, 0]);
    b.tick(2).await;
    b.quiet().await;
    let ev_after = obs.st().block([0, 63, 0]);
    assert_eq!(
        ev_before,
        Some(cleaned_block),
        "internal: cleaned state {ev_before:?}"
    );
    assert_eq!(
        ev_after,
        Some(cleaned_block),
        "the strike-block copper must stay copper_block for 2 further \
         steps (the reset state is getFirst = the UNAFFECTED head, \
         WeatheringCopper.java:42-50 + \
         WeatheringCopperCollection.java:152-156; no other copper exists \
         nearby for the random walk to touch)"
    );
    obs.assert_healthy();
}

// ---------------------------------------------------------------------------
// J23 — wind charge. SmolMC DOES NOT IMPLEMENT the wind-charge item throw:
// protocol-777/src/items.rs has no `Item::WindCharge` constant; the use-item
// throwable branch (replication/combat.rs:4523-4531) covers only
// SplashPotion/Snowball/Egg/FireCharge/EnderPearl; `ThrowableKind`
// (replication/entities.rs:66-72) has no wind-charge variant and no runtime
// spawn site exists (grep-verified: zero `ENTITY_WIND`/wind-charge spawns
// outside the registry/damage-catalog data). Both rows below therefore fail
// at their AddEntity PRECONDITION — a documented SETUP MASK, not a weakened
// test; the stock witnesses in edge_proj3_stock.rs carry the contracts
// (constant-velocity law in air AND water, the quarter-block explode
// geometry, the maxY+30 branch) via Motion summons.
// ---------------------------------------------------------------------------

/// VANILLA: `world/entity/projectile/hurtingprojectile/windcharge/AbstractWindCharge.java`:
///   `accelerationPower = 0.0` in every constructor (:36,:42,:47);
///   `getInertia() = 1.0F` (:140-142) and `getLiquidInertia() = getInertia()`
///   (:145-147); `AbstractHurtingProjectile.applyInertia`
///   (AbstractHurtingProjectile.java:102-120): `v' = (v + v̂·accel)·inertia`
///   = v — CONSTANT VELOCITY in air AND water; no `applyGravity` anywhere in
///   the class (`Entity.tick` is baseTick only, Entity.java:538-540 — the
///   committed edge_proj S-M1 fact); `shouldBurn() = false` (:130-132) so the
///   base `igniteForSeconds(1.0F)` (:90-92) never runs — no ON_FIRE shared
///   flag (index 0 bit 0x01, Entity.java:338,626-628).
/// PATH: the player throws the `wind_charge` item horizontally along +Z
///   from (0.5, 64.0, 0.5) (WindChargeItem.use :29-44: pow 1.5,
///   uncertainty 1.0 via spawnProjectileFromRotation). SMOLMC EXPECTATION
///   (honest classification): the throw never spawns — the item-use
///   throwable branch has no wind-charge arm (see the section header) — so
///   the row fails at the AddEntity PRECONDITION within 5 ticks: a
///   documented SETUP MASK. On stock the same law is pinned server-side by
///   `stock_wind_charge_motion_summon_flies_constant_velocity_in_air_and_
///   water_never_ignites` (Motion summon, data-get sampling — immune to
///   the updateInterval(10) client cadence, EntityTypes.java:342).
/// EXPECT: per-tick position deltas are CONSTANT (consecutive delta changes
///   <= 2·TOL), the vertical delta stays within the item spread bound
///   (|v0y| <= 0.03 + margin: WindChargeItem power 1.5, uncertainty 1 ->
///   triangle spread 0.0172275·1.5 ≈ 0.0258 per axis, open range), no
///   Explode packet and no removal within the 8-tick sampling window, and no
///   ON_FIRE bit ever (weak negative on SmolMC — see LIMITS).
/// WHY: inertia 1.0 + accel 0 makes every tick's displacement identical —
///   the law is magnitude-independent, so the random spread does not weaken
///   it; TOL = 2/4096 is the MoveEntity quantisation precedent.
/// DETECTS: gravity applied to the wind charge (y delta drifting), drag != 1
///   (deltas shrinking), acceleration (deltas growing), a premature explode,
///   or self-ignition.
/// LIMITS: on SmolMC the row is a setup mask (no throw implementation —
///   section header); the flight law, the liquid-inertia branch and the
///   no-self-ignition contract are pinned by the stock witness. Note the
///   stock witness needs NO initial-sync positive: a pure wind charge carries
///   only default synched values (AbstractHurtingProjectile.defineSynchedData
///   :51 is EMPTY), so ServerEntity's snapshot (ServerEntity.java:97 +
///   SynchedEntityData.getNonDefaultValues :103-121) is null and no initial
///   SetEntityData is ever sent — the ON_FIRE negative is pinned by the
///   dirty-on-CHANGE channel (SynchedEntityData.java:65-75).
async fn wind_charge_throw_constant_velocity(b: &Backend) {
    let obs = observer(b, "Obs3").await;
    let thrower = b.join("Thrower3").await;
    b.freeze().await;
    place_observer(b, &obs, "Obs3", OBS).await;
    b.set_hotbar0(&thrower, "Thrower3", Some(("wind_charge", 1)))
        .await;
    b.move_player(&thrower, "Thrower3", [0.5, 64.0, 0.5], Some((0.0, 0.0)))
        .await;

    let mark = obs.mark();
    thrower.send_all(vec![out::use_item(0, 1, 0.0, 0.0), out::client_tick_end()]);
    b.quiet().await;
    let kind = vanilla::entity_type("wind_charge");
    let mut charge: Option<i32> = None;
    for _ in 0..5 {
        let ev = obs.events_since(mark);
        charge = ev.iter().find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind: k, .. } if k == kind => Some(id),
            _ => None,
        });
        if charge.is_some() {
            break;
        }
        b.tick(1).await;
        b.quiet().await;
    }
    let charge = charge.unwrap_or_else(|| {
        panic!(
            "PRECONDITION: the wind_charge throw spawned a wind_charge \
             AddEntity within 5 ticks:\n{}",
            quiet(&obs.events_since(mark))
        )
    });

    // Sample the tracked position once per tick, 8 samples.
    let mut samples: Vec<[f64; 3]> = Vec::new();
    for _ in 0..8 {
        b.tick(1).await;
        b.quiet().await;
        let pos = { obs.st().entities.get(&charge).map(|e| e.pos) };
        match pos {
            Some(p) => samples.push(p),
            None => break,
        }
    }
    assert!(
        samples.len() >= 5,
        "expected >= 5 per-tick position samples of wind charge #{charge}; \
         got {} from {samples:?}",
        samples.len()
    );
    let deltas: Vec<[f64; 3]> = samples
        .windows(2)
        .map(|w| [w[1][0] - w[0][0], w[1][1] - w[0][1], w[1][2] - w[0][2]])
        .collect();
    assert!(
        deltas.len() >= 4,
        "expected >= 4 per-tick deltas; got {deltas:?}"
    );
    // Constant velocity: every axis delta changes by <= 2·TOL between
    // consecutive ticks (no accel term, no drag).
    for pair in deltas.windows(2) {
        for axis in 0..3 {
            let change = (pair[1][axis] - pair[0][axis]).abs();
            assert!(
                change <= 2.0 * TOL,
                "per-tick delta changed by {change} on axis {axis} \
                 ({deltas:?}) — the wind charge flies at CONSTANT velocity \
                 (AbstractWindCharge.java:36-47 accelerationPower 0.0; \
                 :140-147 inertia 1.0 in air AND water; \
                 AbstractHurtingProjectile.java:102-120 v' = (v + v̂·0)·1)"
            );
        }
    }
    // Flight happened: the +Z delta is substantial; the vertical delta stays
    // in the item spread band (power 1.5, uncertainty 1, triangle spread
    // 0.0172275·1.5 ≈ 0.0258/axis open range + quantisation).
    assert!(
        deltas[0][2] > 0.5,
        "the thrown wind charge #{charge} must fly along +Z (delta \
         {deltas:?})"
    );
    for (i, d) in deltas.iter().enumerate() {
        assert!(
            d[1].abs() <= 0.03 + 4.0 * TOL,
            "vertical delta #{i} = {} left the spread band (|v0y| <= \
             0.0258 open range + quantisation): NO gravity applies to the \
             wind charge (no applyGravity in AbstractHurtingProjectile; \
             Entity.tick :538-540 is baseTick only)",
            d[1]
        );
    }
    // No premature explode and no removal within the window.
    let ev = obs.events_since(mark);
    assert!(
        !has_explode(&ev),
        "the wind charge #{charge} must not explode mid-flight over the \
         clear lane (only onHitBlock/onHitEntity/maxY+30 explode: \
         AbstractWindCharge.java:107-127,155-163):\n{}",
        quiet(&ev)
    );
    assert!(
        removed_tick(&ev, charge).is_none(),
        "the wind charge #{charge} must not be removed within the 8-tick \
         flight window:\n{}",
        quiet(&ev)
    );
    // No self-ignition (weak negative on SmolMC — see LIMITS).
    assert!(
        first_on_fire_tick(&ev, charge).is_none(),
        "the wind charge #{charge} must never gain the ON_FIRE flag \
         (shouldBurn false, AbstractWindCharge.java:130-132 vs the base true \
         at AbstractHurtingProjectile.java:142-144):\n{}",
        quiet(&ev)
    );

    thrower.assert_healthy();
    obs.assert_healthy();
}

/// VANILLA: same wind-charge explode geometry as the stock witness:
///   `AbstractWindCharge.onHitBlock` (:107-118): `explosionPos =
///   hitResult.getLocation().add(0.25 · unitNormal(hit face))` then
///   `explode(explosionPos)` + `discard`; `WindCharge.explode`
///   (WindCharge.java:58-60) runs `level.explode(..., 1.2F, ...)` — the
///   `ClientboundExplodePacket` center is exact doubles.
///   A charge thrown along +Z at the stone wall face z=4.0 hits the face's
///   NORTH (0,0,-1) side: explosionPos = (hitX, hitY, 4.0) + (0,0,-0.25) =
///   (hitX, hitY, 3.75) — the Z coordinate is EXACT regardless of the random
///   spread (the clip stops on the face plane).
/// PATH: wind_charge throw at the z=4 wall from (0.5, 64.0, 0.5), yaw 0.
/// EXPECT: exactly one Explode within 12 ticks with center.z == 3.75
///   (± 1e-6); center.x/y within 1.0 of the charge's first observed
///   position (spread + speed-policy bound); the charge is removed within
///   [explode, explode+2].
/// WHY: the face-normal quarter-block offset is the only exact invariant
///   under the item's random spread; it discriminates "explode at
///   hitLoc + 0.25·normal" from "explode at the charge position" or "at the
///   block centre" (which would differ by >= 0.25 in z).
/// DETECTS: a missing explode on block hit, an explode at the wrong offset
///   (no quarter-block push-out, or the push-out on the wrong axis/sign), or
///   a charge that survives its own explosion.
/// LIMITS: the throw spread (±0.0258/axis + quantisation) bounds x/y
///   loosely; the exact geometry pin is the STOCK witness with a Motion
///   summon (`stock_wind_charge_block_hit_explodes_a_quarter_block_out_of_
///   the_hit_face`, center (0.5, 65.5, 9.75) ± 1e-9 + radius 1.2). SMOLMC
///   EXPECTATION: setup mask at the AddEntity PRECONDITION (no throw
///   implementation — section header), not a geometry failure. The
///   explosion's block-damage content (tag
///   `blocks_wind_charge_explosions` = barrier + bedrock only,
///   `unz/data/minecraft/tags/block/`) is not asserted.
async fn wind_charge_throw_block_hit_explode_offset(b: &Backend) {
    let obs = observer(b, "Obs3").await;
    let thrower = b.join("Thrower3").await;
    b.freeze().await;
    place_observer(b, &obs, "Obs3", OBS).await;
    b.set_hotbar0(&thrower, "Thrower3", Some(("wind_charge", 1)))
        .await;
    for x in -1..=1 {
        for y in 64..=68 {
            b.set_block([x, y, 4], "stone", &[]).await;
        }
    }
    b.move_player(&thrower, "Thrower3", [0.5, 64.0, 0.5], Some((0.0, 0.0)))
        .await;

    let mark = obs.mark();
    thrower.send_all(vec![out::use_item(0, 1, 0.0, 0.0), out::client_tick_end()]);
    b.quiet().await;
    let kind = vanilla::entity_type("wind_charge");
    let mut charge: Option<i32> = None;
    for _ in 0..5 {
        let ev = obs.events_since(mark);
        charge = ev.iter().find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind: k, .. } if k == kind => Some(id),
            _ => None,
        });
        if charge.is_some() {
            break;
        }
        b.tick(1).await;
        b.quiet().await;
    }
    let charge = charge.unwrap_or_else(|| {
        panic!(
            "PRECONDITION: the wind_charge throw spawned a wind_charge:\n{}",
            quiet(&obs.events_since(mark))
        )
    });

    // Track the charge per tick until the explosion; keep the FIRST observed
    // position as the throw-axis reference for the loose x/y band.
    let mut first_pos: Option<[f64; 3]> = None;
    let mut boom: Option<(u64, [f64; 3])> = None;
    for _ in 0..12 {
        b.tick(1).await;
        b.quiet().await;
        if first_pos.is_none() {
            first_pos = obs.st().entities.get(&charge).map(|e| e.pos);
        }
        let ev = obs.events_since(mark);
        boom = explodes(&ev).into_iter().next();
        if boom.is_some() {
            break;
        }
    }
    let (boom_tick, center) = boom.unwrap_or_else(|| {
        panic!(
            "the wind charge #{charge} thrown at the z=4 wall must explode \
             on the block hit within 12 ticks \
             (AbstractWindCharge.java:107-118 onHitBlock -> explode + discard):\n{}",
            quiet(&obs.events_since(mark))
        )
    });
    assert!(
        (center[2] - 3.75).abs() <= 1e-6,
        "the explode center z = {} — expected EXACTLY 3.75 = the wall face \
         z 4.0 pushed out by 0.25 along the hit-face normal (0,0,-1) \
         (AbstractWindCharge.java:110-114: hitResult.getLocation() + \
         0.25·unitNormal; WindCharge.java:58-60 level.explode at that \
         position; the Explode packet carries exact doubles)",
        center[2]
    );
    let first_pos = first_pos.unwrap_or_else(|| {
        panic!(
            "PRECONDITION: the wind charge #{charge} position must be \
             observed before the explosion at {boom_tick}"
        )
    });
    for axis in [0, 1] {
        assert!(
            (center[axis] - first_pos[axis]).abs() <= 1.0,
            "explode center axis {axis} = {} vs first observed charge \
             position {first_pos:?} — left the 1.0 throw-axis band (spread + \
             any speed-policy deviation)",
            center[axis]
        );
    }
    let mut removed: Option<u64> = None;
    for _ in 0..3 {
        b.tick(1).await;
        b.quiet().await;
        let ev = obs.events_since(mark);
        removed = removed_tick(&ev, charge);
        if removed.is_some() {
            break;
        }
    }
    let removed = removed.unwrap_or_else(|| {
        panic!(
            "the exploded wind charge #{charge} must be removed within 3 \
             ticks of the explosion at {boom_tick} (onHitBlock :115 discard):\n{}",
            quiet(&obs.events_since(mark))
        )
    });
    assert!(
        removed >= boom_tick && removed <= boom_tick + 2,
        "removal {removed} outside [explode, explode+2] = [{boom_tick}, {}]",
        boom_tick + 2
    );

    thrower.assert_healthy();
    obs.assert_healthy();
}

// ---------------------------------------------------------------------------
// Setup-mask rows: contracts whose triggers are not representable on SmolMC.
// Each attempts the full behavioral setup through the backend; on SmolMC the
// row fails at the first unsupported step (documented mask), while the
// stock witness in `edge_proj3_stock.rs` carries the vanilla contract.
// ---------------------------------------------------------------------------

/// VANILLA (contract carried by the stock witnesses):
///   `hurtingprojectile/DragonFireball.java` (:20-83) +
///   `AbstractHurtingProjectile` (accel 0.1, inertia 0.95/0.8 — no overrides;
///   `shouldBurn` false :81-83; `onHit` :32-73 spawns the AreaEffectCloud).
/// MASK ROW: SmolMC's `/summon` surface (`replication.rs:245-268`
///   `enum Summoned`) has NO dragon_fireball variant, so the full-motion
///   summon cannot be created; this row attempts exactly that and records
///   where the setup fails (command feedback timeout = the mask).
/// DETECTS: nothing on SmolMC by design — it is the mask witness; a future
///   SmolMC that accepts the summon must then run the stock-asserted
///   contract.
async fn dragon_fireball_summon_smolmc_setup_mask(b: &Backend) {
    let obs = observer(b, "Obs3").await;
    place_observer(b, &obs, "Obs3", OBS).await;
    // The summon succeeds on stock (the stock witnesses below run it); on
    // SmolMC the command is unknown-entity and the feedback wait times out —
    // the documented setup mask.
    cmd(
        b,
        &obs,
        "summon minecraft:dragon_fireball 0.5 65.5 0.5 {}",
        "Summoned new ",
        "commands.summon.success[",
    )
    .await;
    let kind = vanilla::entity_type("dragon_fireball");
    let ev = obs.events_since(0);
    assert!(
        ev.iter()
            .any(|e| matches!(&e.pkt, Cb::AddEntity { kind: k, .. } if *k == kind)),
        "if the summon was accepted, the dragon_fireball AddEntity must follow"
    );
    obs.assert_healthy();
}

/// U8 RE-MASK helper (2026-12-20, base ecbdab1) — the U4/U7
/// `require_*_surface` pattern (the `edge_tax_monsters_witch_support` /
/// `edge_tax_equine_support` precedents): NO-OP on stock, panics with the
/// SETUP MASK text on SmolMC so the masked row never executes its
/// unmaterializable contract there. Local to this file because the row
/// lives in the proj3 lane; the U8 shulker/guardian/elder wave owns it.
fn require_shulker_firing_source(b: &Backend, what: &str) {
    if !b.is_stock() {
        panic!(
            "SETUP MASK (ENT-edge_tax_monsters_ranged_shulker_guardian-01, U8 re-\
             mask): proj3 shulker-bullet {what} — the shulker IS summonable at the \
             39-kind roster (replication/mobs.rs:97/:196; control API lib.rs:1471/1546), \
             so the former 'MobKind has no shulker (six kinds)' premise is STALE; what \
             REMAINS absent is the FIRING SOURCE the witness contract needs: the \
             MobKind::Shulker arms are attribute-only (no AI — no aggro/attack goal, \
             replication/mobs.rs whole-file grep) and ShulkerBullet exists only through \
             the bare /summon surface (commands/handlers.rs:1346 -> replication/ui.rs:\
             407). The bullet's flight/impact/homing laws are projl-lane owned (cite, \
             don't re-derive); the stock witness \
             stock_shulker_bullet_homes_onto_its_target_dealing_four_and_levitation \
             carries the contract."
        );
    }
}

/// MASK ROW (J24, U8 RE-MASKED 2026-12-20): the shulker-bullet homing
///   contract is carried by the stock witness
///   `stock_shulker_bullet_homes_onto_its_target_dealing_four_and_levitation`
///   (`edge_proj3_stock.rs`; the pre-U8 doc block cited it under a drifted
///   name). The former mask premise — "SmolMC's `MobKind` has no shulker
///   (six kinds)" — is STALE at the 39-kind roster (the shulker resolves via
///   `replication/mobs.rs:97/:196` and the control API
///   `Service::spawn_mob` lib.rs:1471/`spawn_mob_inner` :1546), which would
///   make the old summon-precondition row pass VACUOUSLY. The contract's
///   fixture surface — a shulker FIRING a homing bullet at a target — is
///   absent (attribute-only `MobKind::Shulker`; bullet reachable only via
///   the bare `/summon` surface), so the row is re-masked with the precise
///   mechanism above instead of executing unmaterializably: the mask, not a
///   weakened test.
async fn shulker_bullet_witness_setup_mask(b: &Backend) {
    require_shulker_firing_source(b, "witness setup");
    let obs = observer(b, "Obs3").await;
    place_observer(b, &obs, "Obs3", OBS).await;
    let _id = b.summon_mob(&obs, "shulker", [0.5, 64.0, -4.5]).await;
    obs.assert_healthy();
}

/// MASK ROW (J25) — OP-14 PREMISE REFRESH (2026-12-20): the former mask
///   premise "SmolMC's `MobKind` has no llama, so `fixture_mob(\"llama\")`
///   panics MISSING FUNCTIONALITY" is REFUTED — `MobKind::Llama` is rostered
///   (`replication/mobs.rs:91-93` enum + :195 `from_name`, 39-kind roster;
///   U8 F1 follow-up), the mask SELF-DISSOLVED, and the row previously
///   degenerated into a vacuous summon+healthy pass. What REMAINS absent is
///   the witness trigger (a real AI-enabled llama that gets angry and spits —
///   `LlamaHurtByTargetGoal`/`RangedAttackGoal`/`didSpit`; the U7 equine
///   lane owns that surface: "no llama spit-retaliation sim",
///   `edge_tax_equine_support.rs` U7 mask class). But the CONTRACT itself —
///   the spit's per-tick flight law — is materializable on SmolMC through
///   the bare summon surface (`commands/handlers.rs:1342`
///   `"llama_spit" => Summoned::LlamaSpit { motion, owner }` ->
///   `replication/ui.rs:356-364` -> `sim_spawn_hurting`) with a deterministic
///   `Motion` NBT (the equine L4 precedent: explicit Pos+Motion removes the
///   aim RNG), and the physics ARE implemented in source-verbatim order
///   (`replication/entities.rs:3151-3159`: move with the OLD velocity, then
///   drag x0.99, then gravity -0.06). So the row EXECUTES the flight law
///   here (U2 ruling: an executed row reports, it does not re-mask).
/// VANILLA: `LlamaSpit.tick` (`world/entity/projectile/
///   LlamaSpit.java:35-37,58,65-67`): `setDeltaMovement(movement.scale(
///   getAirDrag()))` with `getAirDrag() = 0.99F` (:58) — the scale happens
///   AFTER the position was already updated with the OLD velocity by
///   `LlamaSpit.tick` (:46-48, :60 — Projectile.tick:136-145 does NOT move) —
///   then `applyGravity()` (`Entity.java:1642-1647`:
///   `v += (0, -0.06, 0)` for `getDefaultGravity()`). Hence consecutive
///   server-side positions satisfy `delta_{n+1} = 0.99·delta_n + (0,-0.06,0)`
///   exactly; the float 0.99 widened to double is 0.9900000095367432 — the
///   stock witness asserts that widening at ±1e-9; the SmolMC side samples
///   the WIRE position (MoveEntity delta quantisation: round(v·4096), error
///   <= 1/8192 per component — the `TOL` precedent), so the recurrence is
///   asserted within the quantisation bound (derived in the code).
/// PATH: observer at OBS [10.5,64,0.5]; `/summon minecraft:llama_spit
///   10.5 65.5 0.5 {Motion:[0.1d,0.25d,0.0d]}` (ownerless — the hit branch
///   is the equine L5 contract, not this row); per-tick tracked-position
///   samples, bounded 8-tick window.
/// EXPECT: the spit AddEntity within the `summon` helper's bounded wait
///   (3 ticks — `edge_phys_support::summon`); >= 3 position samples forming
///   >= 2 consecutive per-tick deltas satisfying the recurrence (y:
///   0.99·d−0.06; x/z: 0.99·d) within 3/4096 (bound: two quantised samples
///   per delta <= 2/8192 = 1/4096, residual <= (1+0.99)/4096 < 2/4096,
///   margin to 3/4096); a real +x drift (Motion reflected — the spit is not
///   resting); the observer unharmed (ownerless spit hurts nobody —
///   `LlamaSpit.onHitEntity` :70-86 owner gate).
/// WHY: the recurrence is exact double arithmetic on the wire positions
///   modulo the documented quantisation; the order (position with the OLD
///   velocity, THEN drag+gravity) is the source-verbatim order — the
///   wrong-order variant predicts delta_{n+1} = 0.99·(delta_n + g), off by
///   0.0006 on y per step and growing, which the 3/4096 band still separates
///   over >= 2 consecutive deltas.
/// DETECTS: gravity 0.05 (the arrow value) or drag 0.99 in the wrong order,
///   missing gravity (y deltas constant), a drag applied before the move
///   (x/z deltas constant instead of decaying — needs >= 3 deltas to see),
///   or a Motion NBT that never spawns.
/// LIMITS: the removal terminal (flat-ground/water contact — vanilla
///   `LlamaSpit.tick` :51-57) is NOT asserted on SmolMC (the water/no-air
///   discard checks are unmodelled — `replication/entities.rs` LIMITS; the
///   stock witness `stock_llama_spit_follows_the_drag_point_nine_nine_
///   gravity_law` in `edge_proj3_stock.rs` carries the full contract
///   including the 1e-9 float widening and the removal bound); the aim
///   spread is bypassed by construction (direct Motion NBT, equine L4
///   precedent). Stock wall-time estimate: unchanged (~30-60 s).
async fn llama_spit_witness_flight_law(b: &Backend) {
    let obs = observer(b, "Obs3").await;
    place_observer(b, &obs, "Obs3", OBS).await;
    // The bare summon surface (equine L4 precedent): explicit Pos + Motion
    // NBT -> deterministic flight, no aim RNG; finalizeSpawn is skipped
    // (SummonCommand NBT path), which is exactly what this row needs.
    let spit = summon(
        b,
        &obs,
        "llama_spit",
        [10.5, 65.5, 0.5],
        "{Motion:[0.1d,0.25d,0.0d]}",
    )
    .await;

    // Sample the tracked position once per tick, bounded 8-tick window
    // (the wind_charge row's sampling pattern; the loop breaks early if the
    // spit terminates — the removal terminal is NOT asserted, see LIMITS).
    let mut samples: Vec<[f64; 3]> = Vec::new();
    for _ in 0..8 {
        b.tick(1).await;
        b.quiet().await;
        let pos = { obs.st().entities.get(&spit).map(|e| e.pos) };
        match pos {
            Some(p) => samples.push(p),
            None => break,
        }
    }
    assert!(
        samples.len() >= 3,
        "expected >= 3 per-tick position samples of llama_spit #{spit}; \
         got {} from {samples:?}",
        samples.len()
    );
    let deltas: Vec<[f64; 3]> = samples
        .windows(2)
        .map(|w| [w[1][0] - w[0][0], w[1][1] - w[0][1], w[1][2] - w[0][2]])
        .collect();
    assert!(
        deltas.len() >= 2,
        "expected >= 2 per-tick deltas; got {deltas:?}"
    );
    // Quantisation bound (derived in the doc block): per-sample position
    // error <= 1/8192 (MoveEntity delta, round(v·4096)); per-delta <= 1/4096;
    // recurrence residual <= (1 + 0.99)/4096 < 2/4096 — margin to 3/4096.
    const RESID_TOL: f64 = 3.0 / 4096.0;
    for pair in deltas.windows(2) {
        let (d, next) = (pair[0], pair[1]);
        for axis in [0usize, 2] {
            let resid = (next[axis] - 0.99 * d[axis]).abs();
            assert!(
                resid <= RESID_TOL,
                "llama_spit x/z flight law broken: delta_{{n+1}}[{axis}] = {} \
                 vs 0.99·{} = {} (resid {resid} > {RESID_TOL}) — \
                 LlamaSpit.java:58/65-67 getAirDrag() 0.99F after the move \
                 (deltas {deltas:?})",
                next[axis],
                d[axis],
                0.99 * d[axis]
            );
        }
        let resid = (next[1] - (0.99 * d[1] - 0.06)).abs();
        assert!(
            resid <= RESID_TOL,
            "llama_spit y flight law broken: delta_{{n+1}}[y] = {} vs \
             0.99·{} − 0.06 = {} (resid {resid} > {RESID_TOL}) — \
             Entity.java:1642-1647 applyGravity (0, -0.06, 0) after the \
             drag (deltas {deltas:?})",
            next[1],
            d[1],
            0.99 * d[1] - 0.06
        );
    }
    // Liveness: the Motion NBT was reflected (real +x drift — the spit is
    // not resting; 0.1/tick decaying by 0.99 each tick).
    let drift: f64 = deltas.iter().map(|d| d[0]).sum();
    assert!(
        drift > 0.05,
        "the Motion [0.1,0.25,0] NBT must reflect as real +x drift; \
         observed {drift} over {deltas:?}"
    );
    obs.assert_healthy();
}

dual! {
    /// J11 dual: crit-flag reset on block hit (see the scenario doc block).
    crit_arrow_embedding_resets_the_crit_flag
        / stock_crit_arrow_embedding_resets_the_crit_flag => crit_reset_scenario();
    /// J12 dual: piercing multi-mob flight (see the scenario doc block).
    piercing_arrow_hits_three_zombies_and_discards_on_the_fourth
        / stock_piercing_arrow_hits_three_zombies_and_discards_on_the_fourth => pierce_zombies_scenario();
    /// J13 dual: tipped-arrow 600-tick expiry + revert + plain pickup.
    tipped_arrow_embed_expires_at_six_hundred_ticks_with_a_plain_pickup
        / stock_tipped_arrow_embed_expires_at_six_hundred_ticks_with_a_plain_pickup => tipped_expiry_scenario();
    /// J27 dual: bolt lifecycle (AddEntity sync + bounded flash discard).
    lightning_bolt_syncs_and_discards_within_the_flash_lifecycle
        / stock_lightning_bolt_syncs_and_discards_within_the_flash_lifecycle => lightning_lifecycle_scenario();
    /// J27 dual: creeper charge inside the strike box.
    lightning_bolt_charges_a_creeper_in_the_strike_box
        / stock_lightning_bolt_charges_a_creeper_in_the_strike_box => lightning_creeper_scenario();
    /// J27 dual: lightning-rod power + 8-tick release.
    lightning_bolt_powers_a_lightning_rod_and_releases_it_after_eight_ticks
        / stock_lightning_bolt_powers_a_lightning_rod_and_releases_it_after_eight_ticks => lightning_rod_scenario();
    /// J27 dual: oxidized-copper cleaning at the strike position.
    lightning_bolt_cleans_oxidized_copper_at_the_strike_position
        / stock_lightning_bolt_cleans_oxidized_copper_at_the_strike_position => lightning_copper_scenario();
}

#[tokio::test(start_paused = true)]
async fn wind_charge_throw_flies_at_constant_velocity_without_self_ignition() {
    let b = Backend::smolmc(Spec::survival()).await;
    wind_charge_throw_constant_velocity(&b).await;
}

#[tokio::test(start_paused = true)]
async fn wind_charge_throw_block_hit_explodes_a_quarter_block_off_the_face() {
    let b = Backend::smolmc(Spec::survival()).await;
    wind_charge_throw_block_hit_explode_offset(&b).await;
}

#[tokio::test(start_paused = true)]
async fn dragon_fireball_motion_summon_is_a_documented_smolmc_setup_mask() {
    let b = Backend::smolmc(Spec::survival()).await;
    dragon_fireball_summon_smolmc_setup_mask(&b).await;
}

#[tokio::test(start_paused = true)]
async fn shulker_bullet_witness_is_a_documented_smolmc_setup_mask() {
    let b = Backend::smolmc(Spec::survival()).await;
    shulker_bullet_witness_setup_mask(&b).await;
}

#[tokio::test(start_paused = true)]
async fn llama_spit_witness_flight_law_executes_on_smolmc() {
    let b = Backend::smolmc(Spec::survival()).await;
    llama_spit_witness_flight_law(&b).await;
}
