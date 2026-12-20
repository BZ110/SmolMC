//! `edge_tax_monsters_blaze_core` — the BLAZE slice scenarios (S1 flags wire
//! pairing, S2 charge cycle + 3-fireball volley, S3 melee `doHurtTarget`,
//! S4 hover impulse, S5 slow-fall damping, S6 water sensitivity, S7 death
//! loot + XP split, S8 ambient/hurt sounds). Status: AWAITING VALIDATION
//! (every case; the stock witnesses carry the contract). UNMASKED 2026-12-20
//! (U5 wave): the blaze IS summonable on SmolMC (39-kind roster,
//! `replication/mobs.rs:208`) — the former emergent summon mask is retired
//! and every row executes its real assertions; blaze mechanics absent from
//! production surface as genuine defect reds (per-row outcomes in the area doc).
//!
//! All expectations come from `unz/net/minecraft/world/entity/monster/
//! Blaze.java`, `world/entity/Mob.java`, `LivingEntity.java`, `Entity.java`,
//! `world/entity/projectile/hurtingprojectile/{Fireball,SmallFireball,
//! AbstractHurtingProjectile}.java`, `world/entity/ExperienceOrb.java`,
//! `server/level/ServerLevel.java`, `server/level/ServerEntity.java`,
//! `util/RandomSource.java`, `util/ClassTreeIdRegistry.java` and the damage
//! type / loot table data under `unz/data/`; citations inline and in the
//! support header.

use super::edge_spawn_support::summon;
use super::edge_tax_monsters_blaze_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const OP_BZ: &str = "TaxBz1";

dual!(
    sc_blaze_summon_flags_wire_pairing_default_nosync_silent_and_health_controls /
    stock_blaze_summon_flags_wire_pairing_default_nosync_silent_and_health_controls =>
        blaze_summon_flags_wire_pairing_default_nosync_silent_and_health_controls();
    sc_blaze_charge_cycle_three_fireballs_1018_and_wire_flags /
    stock_blaze_charge_cycle_three_fireballs_1018_and_wire_flags =>
        blaze_charge_cycle_three_fireballs_1018_and_wire_flags();
    sc_blaze_melee_within_four_dos_hurt_target_six_damage /
    stock_blaze_melee_within_four_dos_hurt_target_six_damage =>
        blaze_melee_within_four_dos_hurt_target_six_damage();
    sc_blaze_hover_impulse_moves_up_toward_high_target /
    stock_blaze_hover_impulse_moves_up_toward_high_target =>
        blaze_hover_impulse_moves_up_toward_high_target();
    sc_blaze_slow_fall_damps_to_derived_terminal_velocity /
    stock_blaze_slow_fall_damps_to_derived_terminal_velocity =>
        blaze_slow_fall_damps_to_derived_terminal_velocity();
    sc_blaze_water_sensitivity_deals_one_drown_damage_per_cooldown_hit /
    stock_blaze_water_sensitivity_deals_one_drown_damage_per_cooldown_hit =>
        blaze_water_sensitivity_deals_one_drown_damage_per_cooldown_hit();
    sc_blaze_player_kill_drops_rod_and_splits_ten_xp_kill_drops_none /
    stock_blaze_player_kill_drops_rod_and_splits_ten_xp_kill_drops_none =>
        blaze_player_kill_drops_rod_and_splits_ten_xp_kill_drops_none();
    sc_blaze_ambient_and_hurt_sounds_positional /
    stock_blaze_ambient_and_hurt_sounds_positional =>
        blaze_ambient_and_hurt_sounds_positional();
);

// ---------------------------------------------------------------------------
// Local helpers (area-local; the chain has no positional-sound attribution)
// ---------------------------------------------------------------------------

/// `entity.<name>` sounds emitted from the STATIC position `cell` (the
/// shulker-slice `entity_sounds` pattern): `Cb::Sound.pos` holds the
/// `floor(pos·8)` wire ints (`ClientboundSoundPacket.java:14,27-28`), so
/// attribution is by (sound id, truncated position) with a 1/8 margin.
fn entity_sounds(ev: &[Event], name: &str, cell: [f64; 3]) -> Vec<(u64, f32, f32)> {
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

/// DATA_8 (ItemEntity.DATA_ITEM) stacks of item entity `id` as
/// (tick, NUMERIC item registry id, count) — numeric identity per the
/// enderman-slice R4 lesson (the shulker-slice `item_stacks` pattern).
fn item_stacks(ev: &[Event], id: i32) -> Vec<(u64, i32, i32)> {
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
/// `commands.damage.success`; the shulker-slice `damage_by` pattern).
fn damage_by(op: &str, kind: &str, amount: f64) -> String {
    format!("damage @e[type=minecraft:{kind},limit=1] {amount} minecraft:generic by {op}")
}

/// `Cb::MoveEntity` delta rows of entity `id` as (tick, delta) — delta
/// quantisation 1/4096 (`VecDeltaCodec.java:12,20-22`).
fn move_delta_rows(ev: &[Event], id: i32) -> Vec<(u64, [i16; 3])> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::MoveEntity {
                id: i,
                delta: Some(d),
                ..
            } if *i == id => Some((e.tick, *d)),
            _ => None,
        })
        .collect()
}

/// `/difficulty normal` (NORMAL id 2) — pins the `Player.hurtServer`
/// difficulty scaling (`Player.java:689-701`, gated by
/// `DamageSource.scalesWithDifficulty()` = the damage type's
/// `scaling: when_caused_by_living_non_player`) to the identity: `mob_attack`
/// stays 6.0 and the water-sensitivity `drown` stays 1.0. The dedicated
/// default is EASY (`DedicatedServerProperties.java:125` — harness doc),
/// which scales `mob_attack` to `min(6/2+1, 6) = 4.0` (live-verified: the
/// round-1 S3 window shows 20.0 → 16.0 on the default).
async fn set_difficulty_normal(b: &Backend, c: &Client) {
    match b {
        Backend::SmolMc(s) => s.set_difficulty(c, "normal", 2).await,
        Backend::Stock(s) => s.difficulty("normal").await,
    }
}

/// Fire resistance on the op — the S2/S4 volley fixture. `minecraft:fireball`
/// is IN the IS_FIRE tag (`unz/data/minecraft/tags/damage_type/is_fire.json`),
/// so `LivingEntity.hurtServer` returns false at its
/// `IS_FIRE && FIRE_RESISTANCE` gate (`LivingEntity.java:1258-1260`) BEFORE
/// any damage, knockback, or DamageEvent broadcast — the fireballs cannot
/// perturb the asserted op state (they still spawn, fly, and their AddEntity
/// rows pair with the 1018 level events, which are the asserted surface).
/// `SmallFireball.onHitEntity` restores the pre-hit fire ticks when
/// `hurtServer` fails (`SmallFireball.java:44-47`), so no lingering fire.
async fn give_fire_resistance(b: &Backend, c: &Client, name: &str) {
    match b {
        Backend::SmolMc(s) => s.fixture_effect(c, "fire_resistance", 0, 200).await,
        Backend::Stock(s) => {
            s.run(
                &format!("effect give {name} minecraft:fire_resistance 10 0"),
                "Applied effect",
            )
            .await;
        }
    }
}

// ---------------------------------------------------------------------------
// S1 — flags wire pairing (default no-sync + silent/health positive controls)
// ---------------------------------------------------------------------------

/// VANILLA: `Blaze.defineSynchedData` (`world/entity/monster/Blaze.java
/// :61-64`) defines `DATA_FLAGS_ID` (BYTE, wire 16 — derivation in the
/// support header) with default `(byte) 0` (`:63`); charged is bit 0
/// (`:135-149`). Pairing syncs NON-DEFAULT synched values only
/// (`ServerEntity.java:97,340-341` `getNonDefaultValues` — shulker-slice
/// trap 9). Summon NBT `Silent:1b` is read by `Entity.readAdditionalSaveData`
/// (`Entity.java:2358` `setSilent(input.getBooleanOr("Silent", false))`) →
/// `DATA_SILENT` (wire 4, declaration order `Entity.java:268`); a fresh
/// `LivingEntity` constructor sets `setHealth(getMaxHealth())`
/// (`LivingEntity.java:292`) → HEALTH (wire 9) = 20.0 (MAX_HEALTH default,
/// `Attributes.java:34`; NO override in the Blaze/Monster/PathfinderMob/Mob
/// chain — `Blaze.createAttributes` `:56-58` adds only ATTACK_DAMAGE /
/// MOVEMENT_SPEED / FOLLOW_RANGE). `NoAI:1b` (`Mob.java:459`) makes
/// `isEffectiveAi` false → `serverAiStep` never runs (`LivingEntity.java
/// :3260-3263`) → no goal can ever set the charged bit, pinning the default.
/// PATH: op at OP_FAR (30 blocks east — even if acquisition fired, NoAI pins
/// everything), `/summon minecraft:blaze` `{NoAI:1b,PersistenceRequired:1b,
/// Silent:1b}`, 2 steps.
/// EXPECT: NO row at index 16 (charged == default 0 → pairing silent there);
/// index 4 == `Bool(true)` (the silent positive control — the observation
/// mechanism works in this window); index 9 == `Float(20.0)` (health control).
/// WHY: the wire value of the flags byte is the raw synced byte
/// (`Blaze.java:148` `entityData.set`); 20.0 is the constructor health, not
/// an attribute-matrix value (that surface is deduplicated to
/// `attr_base_rows`/`attributes_matrix`).
/// DETECTS: a wrong flags wire index (a row would appear at the wrong index
/// or the default would sync), NBT `Silent` not applied, fresh-health
/// initialisation drift, pairing syncing default values.
/// LIMITS: NoAI pins the raw values — the goal-driven charged surface is S2.
async fn blaze_summon_flags_wire_pairing_default_nosync_silent_and_health_controls(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_BZ, OP_FAR).await;
    let s = summon(
        b,
        &a,
        "blaze",
        BLAZE_CELL,
        "{NoAI:1b,PersistenceRequired:1b,Silent:1b}",
    )
    .await;
    steps(b, 2).await;
    assert_eq!(
        meta(&a, s.id, IDX_BLAZE_FLAGS),
        None,
        "vanilla: a freshly summoned blaze's charged flag equals its default \
         byte 0 (Blaze.java:34,63), so pairing syncs NOTHING at index 16 \
         (ServerEntity.java:97 getNonDefaultValues) — a row would mean a \
         wrong default or a wrong wire index"
    );
    assert_eq!(
        meta(&a, s.id, IDX_SILENT),
        Some(MetaValue::Bool(true)),
        "vanilla: Silent:1b is applied at Entity.java:2358 and DATA_SILENT \
         is wire 4 (Entity.java:268 declaration order) — the positive \
         control that this window observes synched data at all"
    );
    assert_eq!(
        meta_float(&a, s.id, IDX_HEALTH),
        Some(BLAZE_MAX_HEALTH),
        "vanilla: a fresh LivingEntity constructor sets health to max \
         (LivingEntity.java:292; MAX_HEALTH default 20.0, Attributes.java:34, \
         no override in the Blaze chain) and pairs it as non-default at \
         index 9"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// S2 — charge cycle + 3-fireball volley + wire flags
// ---------------------------------------------------------------------------

/// VANILLA: `NearestAttackableTargetGoal` (target priority 2,
/// `Blaze.java:53`, `mustSee=true` — acquisition needs LOS; range =
/// FOLLOW_RANGE 48 — `NearestAttackableTargetGoal.java:23-24,40` +
/// `Blaze.java:57`) acquires the op. `BlazeAttackGoal` (goal priority 4,
/// MOVE+LOOK `:160`) `canUse` = target alive + `canAttack` (`:164-168`;
/// `LivingEntity.java:989-991` — the op is SURVIVAL, `canBeSeenAsEnemy`
/// `Player.java:722-724` = !invulnerable-ability, so it IS targetable; a
/// CREATIVE op would NOT be — round-1 live: the creative op never drew a
/// charge). `Mob.serverAiStep` runs the FULL goal/target tick only when
/// `(tickCount + id) % 2 == 0 || tickCount <= 1` (`Mob.java:791-808`) —
/// goal START is parity-bounded (window); once running,
/// `BlazeAttackGoal.requiresUpdateEveryTick() = true` (`Blaze.java:180-183`)
/// keeps its `tick()` on EVERY server tick (`GoalSelector.java:142-144`
/// `forceTickAllRunningGoals || requiresUpdateEveryTick`), so the cadence
/// below is exact SERVER-TICK arithmetic. Cycle (ranged branch
/// `4 <= d² < 2304` + LOS `:213`): first goal tick → `attackTime = 60` +
/// `setCharged(true)` (`:219-222` → wire 16 = 1); +60/+66/+72 → `attackStep`
/// 2/3/4, `attackTime = 6` (`:223-224`) + ONE `SmallFireball` each
/// (`:231-244`; spawn pos = `(blaze.x, blaze.getY(0.5) + 0.5, blaze.z)`
/// `:242` = `(10.5, 72.4, 10.5)` — pillar-top y 71 + 0.9 (`Entity.java
/// :4177-4179`, sized(0.6,1.8) `EntityTypes.java:177`) + 0.5; constructor
/// snapTo the shooter `AbstractHurtingProjectile.java:43-47`; the aim noise
/// `triangle(xd/zd, 2.297·sqd)` `:239` is RNG — never asserted); + ONE
/// `levelEvent(1018, blaze.blockPosition())` each gated `!isSilent`
/// (`:234-236`; `LevelEvent.java:20`; broadcast 64 blocks
/// `ServerLevel.java:1173-1185`); +78 → `attackTime = 100`, `attackStep = 0`,
/// `setCharged(false)` (`:225-229` → wire 16 = 0). The blaze is STATIONARY:
/// the ranged branch is LOOK-only (`:247` `setLookAt`; `setWantedPosition`
/// exists only in the melee/`lastSeen<5` branches `:210,250`) and the hover
/// impulse is pinned OFF by the 7-block height gap (support header: op eyeY
/// 65.53 ≤ blaze eyeY 72.53 − 6.391 worst-case offset → the condition is
/// false for ANY draw). The attack goal holds MOVE+LOOK at priority 4 →
/// challengers 5/7/8 cannot replace it (`WrappedGoal.canBeReplacedBy`:
/// challenger.priority < holder.priority false — shulker-slice trap-12
/// mechanism, inverted priority).
/// PATH: `fill 10 64 10 10 70 10` (blaze pillar, top block y 70) → op at
/// OP_VOLLEY (ground, 14 blocks east — inside the 48 acquisition + 64
/// level-event broadcast), SURVIVAL + fire resistance (`minecraft:fireball`
/// is in the IS_FIRE tag → `LivingEntity.hurtServer` returns false at its
/// `IS_FIRE && FIRE_RESISTANCE` gate `:1258-1260` before damage/knockback/
/// DamageEvent; `SmallFireball.onHitEntity` restores the pre-hit fire ticks
/// on failure `:44-47`) → `/summon minecraft:blaze` at BLAZE_PILLAR_TOP.
/// EXPECT: wire 16 = `Byte(1)` within 45t of summon; EXACTLY three
/// `small_fireball` AddEntity rows at EXACTLY (10.5, 72.4, 10.5), ticks
/// charge+60, +66, +72 (intervals 60/6/6 exact — server ticks); EXACTLY three
/// `Cb::LevelEvent{1018}` at the SAME ticks at block (10, 71, 10); wire 16 =
/// `Byte(0)` at fb3+6; op healthy (the FR fixture).
/// WHY: the 60/6/6/6 cadence is pure goal arithmetic — the `--attackTime`
/// decrement (`:188`) runs BEFORE the `<= 0` check in the same tick, so the
/// attackTime values ARE the exact intervals (round-2 live: 60); the
/// spawn position is the constructor snapTo + the `:242` y-only override;
/// 1018 pairs 1:1 with the fireballs (`:234-236` fires before the spawn loop
/// in the same tick).
/// DETECTS: wrong charge wire index/value, missing or extra fireball, wrong
/// volley length, missing/mis-positioned level event, charged not reset, the
/// goal moving the blaze (spawn-pos drift), aim-noise assertions (none).
/// LIMITS: fireball FLIGHT/impact damage is deduplicated to
/// `combat/edge_mobcfg_hostiles.rs::blaze_small_fireball_easy` +
/// `entities/edge_proj_smolmc.rs` (the FR fixture: impact cannot perturb op
/// state here); the goal-start tick itself is parity-bounded (window, not
/// exact); the `stop()`-triggered uncharge (target loss) is not driven — the
/// cycle's own `:228` uncharge is the asserted surface.
async fn blaze_charge_cycle_three_fireballs_1018_and_wire_flags(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_BZ, OP_VOLLEY).await;
    cmd(
        b,
        &a,
        "fill 10 64 10 10 70 10 minecraft:stone",
        "commands.fill.success",
    )
    .await;
    give_fire_resistance(b, &a, OP_BZ).await;
    let s = summon(b, &a, "blaze", BLAZE_PILLAR_TOP, "{PersistenceRequired:1b}").await;
    let fireball_kind = vanilla::entity_type("small_fireball");
    let m0 = a.mark();
    // Charge start — parity-bounded window (Mob.java:791-808).
    let ev0 = await_event(b, &a, m0, 45, "blaze charged flag (wire 16 = 1)", |ev| {
        byte_reports(ev, s.id, IDX_BLAZE_FLAGS)
            .iter()
            .any(|(_, v)| *v == FLAG_CHARGED)
    })
    .await;
    let charge_tick = byte_reports(&ev0, s.id, IDX_BLAZE_FLAGS)
        .into_iter()
        .find(|(_, v)| *v == FLAG_CHARGED)
        .expect("predicate matched: a Byte(1) row exists")
        .0;
    // Volley completion — fb3 at charge+72, uncharge at charge+78 (window 90).
    let m1 = a.mark();
    let ev1 = await_event(
        b,
        &a,
        m1,
        90,
        "three-fireball volley + uncharge (wire 16 = 0)",
        |ev| {
            added(ev, fireball_kind).len() >= 3
                && byte_reports(ev, s.id, IDX_BLAZE_FLAGS)
                    .iter()
                    .any(|(_, v)| *v == 0)
        },
    )
    .await;
    let fbs = added(&ev1, fireball_kind);
    assert_eq!(
        fbs.len(),
        3,
        "vanilla: the cycle fires EXACTLY three SmallFireballs (attackStep \
         2/3/4, Blaze.java:223-244) inside the window — got {}:\n{}",
        fbs.len(),
        fmt_events(&ev1)
    );
    let (t1, t2, t3) = (fbs[0].0, fbs[1].0, fbs[2].0);
    assert_eq!(
        t1 - charge_tick,
        60,
        "vanilla: fireball 1 lands 60 server ticks after the charge — the \
         `--attackTime` decrement runs BEFORE the `<= 0` check in the same \
         tick (Blaze.java:188 + :219-224: attackTime 60 set at the charge \
         tick, so the step-2 increment fires at charge+60; round-2 live: \
         exactly 60)"
    );
    assert_eq!(
        t2 - t1,
        6,
        "vanilla: fireballs are 6 server ticks apart (attackTime 6, \
         Blaze.java:224 — decrement-before-check, same off-by-one as above)"
    );
    assert_eq!(
        t3 - t2,
        6,
        "vanilla: fireballs are 6 server ticks apart (attackTime 6, \
         Blaze.java:224)"
    );
    for (_, id, pos, _) in &fbs {
        // The blaze's collision-epsilon settle on the pillar top (~2.4e-8,
        // round-3 live: 72.39999997615814) propagates into getY(0.5)+0.5 —
        // a 1e-6 tolerance covers it; x/z are exact in practice.
        let expect = [
            BLAZE_PILLAR_TOP[0],
            BLAZE_PILLAR_TOP[1] + 1.4,
            BLAZE_PILLAR_TOP[2],
        ];
        assert!(
            (0..3).all(|k| (pos[k] - expect[k]).abs() < 1e-6),
            "vanilla: every fireball spawns at (blaze.x, blaze.getY(0.5)+0.5, \
             blaze.z) = (10.5, 72.4, 10.5) ± 1e-6 (collision-epsilon settle) \
             (Blaze.java:242 + EntityTypes.java:177 sized(0.6,1.8) + \
             Entity.java:4177-4179) — entity {id}, got {pos:?}"
        );
    }
    let les = level_events(&ev1, LEVEL_EVENT_BLAZE_FIREBALL);
    assert_eq!(
        les.len(),
        3,
        "vanilla: ONE levelEvent 1018 (SOUND_BLAZE_FIREBALL, LevelEvent.java:20; \
         Blaze.java:234-236, !isSilent) per fireball — got {}:\n{}",
        les.len(),
        fmt_events(&ev1)
    );
    for (lt, lpos) in &les {
        assert!(
            [t1, t2, t3].contains(lt),
            "vanilla: levelEvent 1018 shares the fireball's tick (Blaze.java:234-243 \
             fires before addFreshEntity in the same tick) — event at {lt}, \
             fireballs at {t1}/{t2}/{t3}"
        );
        assert_eq!(
            *lpos,
            [
                BLAZE_PILLAR_TOP[0] as i32,
                BLAZE_PILLAR_TOP[1] as i32,
                BLAZE_PILLAR_TOP[2] as i32
            ],
            "vanilla: levelEvent 1018 is at blaze.blockPosition() (Blaze.java:235)"
        );
    }
    let uncharge = byte_reports(&ev1, s.id, IDX_BLAZE_FLAGS)
        .into_iter()
        .find(|(_, v)| *v == 0)
        .expect("predicate matched: a Byte(0) row exists");
    assert_eq!(
        uncharge.0 - t3,
        6,
        "vanilla: the uncharge (attackStep 5 branch, Blaze.java:225-229) lands \
         exactly 6 ticks after fireball 3 (decrement-before-check)"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// S3 — melee within d² < 4 → doHurtTarget 6.0 (NORMAL difficulty)
// ---------------------------------------------------------------------------

/// VANILLA: `BlazeAttackGoal.tick` (`Blaze.java:187-212`): `distanceToSqr <
/// 4.0` (`:202`) + LOS (`:192,203-205`) + `attackTime <= 0` → `attackTime =
/// 20` (`:208`) + `doHurtTarget(serverLevel, target)` (`:209`).
/// `Mob.doHurtTarget` (`Mob.java:1494-1502`): `dmg = ATTACK_DAMAGE` 6.0
/// (`Blaze.java:57`); no weapon → `attacker.createDamageSource()` =
/// `damageSources().mobAttack` (`ItemStack.java:1227-1236` →
/// `LivingEntity.java:4394-4396`) → type `minecraft:mob_attack`
/// (`scaling: when_caused_by_living_non_player` —
/// `unz/data/minecraft/damage_type/mob_attack.json`); `Player.hurtServer`
/// scales it (`Player.java:689-701`): EASY `min(6/2+1, 6) = 4.0`, NORMAL
/// 6.0, HARD 9.0 — the dedicated default is EASY
/// (`DedicatedServerProperties.java:125`; round-1 live: 20.0 → 16.0) → the
/// scenario PINS `/difficulty normal` → 20.0 − 6.0 = 14.0 exact. The hit
/// KNOCKS the op back (`LivingEntity.dealDefaultKnockback` `:1380-1395`,
/// `knockback(0.4, …)`; `mob_attack` not in `no_knockback.json`) — round-1
/// live: op vel [0.218, 0.275] — so the op lands OUTSIDE the melee gate
/// (d² ≥ 4) and the ranged charge cycle starts (first fireball ≈ hit+80
/// server ticks — charge at hit+20 then +60 — outside this window). Next
/// melee hit earliest at +20 (`attackTime = 20`, `:208` + `:188`
/// decrement-before-check).
/// PATH: op at OP_MELEE (1.5 blocks east, d² = 2.25 < 4, LOS clear),
/// `/summon minecraft:blaze` `{PersistenceRequired:1b}`, `/difficulty
/// normal`, 45t window.
/// EXPECT: op HEALTH (wire 9) `Float(14.0)` row within 45t; EXACTLY ONE
/// `Cb::DamageEvent{id: op, source_type: mob_attack}` in the window and
/// still exactly one 15 ticks later (re-hit floor +21; first fireball
/// ≈ +61).
/// WHY: 14.0 is exact under NORMAL (no scaling, no armor, no absorption);
/// the DamageEvent COUNT is regen-independent (the op regenerates 14 → ~19
/// on its spawn saturation 5 — round-1 live — so health-VALUE persistence
/// asserts are deliberately absent); the +15 sub-window is strictly inside
/// the +21 re-hit floor.
/// DETECTS: missing `doHurtTarget`, wrong damage (EASY 4.0 → 16.0 ≠ 14.0;
/// fireball 5.0 → 15.0 ≠ 14.0 AND type `fireball` ≠ `mob_attack` — both
/// asserted surfaces disagree), the melee gate not applied (volley instead),
/// the attack cadence collapsing below 20 ticks, double hits.
/// LIMITS: no position assertion (the knockback is real); the fireball
/// volley surface is S2's; `assert_healthy` is deliberately absent (regen in
/// flight at window end).
async fn blaze_melee_within_four_dos_hurt_target_six_damage(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_BZ, OP_MELEE).await;
    let _s = summon(b, &a, "blaze", BLAZE_CELL, "{PersistenceRequired:1b}").await;
    set_difficulty_normal(b, &a).await;
    let op_id = {
        let st = a.st();
        st.entity
    };
    let hurt = 14.0_f32; // 20.0 − 6.0 (derived above, NORMAL)
    let mob_attack = damage_type_id(&a, "minecraft:mob_attack");
    let m0 = a.mark();
    let ev = await_event(b, &a, m0, 45, "melee hit (op health 20.0 → 14.0)", |ev| {
        ev.iter().any(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == op_id => values.iter().any(|(k, v)| {
                *k == IDX_HEALTH && matches!(v, MetaValue::Float(f) if (*f - hurt).abs() < 1e-6)
            }),
            _ => false,
        })
    })
    .await;
    assert_eq!(
        ev.iter()
            .filter(|e| matches!(
                &e.pkt,
                Cb::DamageEvent { id, source_type, .. }
                    if *id == op_id && *source_type == mob_attack
            ))
            .count(),
        1,
        "vanilla: EXACTLY ONE mob_attack DamageEvent — the melee hit (Mob.java:1497 \
         + ItemStack.java:1236 + LivingEntity.java:4394-4396); the first fireball \
         is ≈ hit+61 server ticks (charge cycle) and the re-hit floor is +21:\n{}",
        fmt_events(&ev)
    );
    steps(b, 15).await;
    let ev2 = a.events_since(m0);
    assert_eq!(
        ev2.iter()
            .filter(|e| matches!(
                &e.pkt,
                Cb::DamageEvent { id, source_type, .. }
                    if *id == op_id && *source_type == mob_attack
            ))
            .count(),
        1,
        "vanilla: no second mob_attack hit within 15 ticks of the first — the \
         re-hit floor is +21 (Blaze.java:208 attackTime = 20, :188 decrement)"
    );
}

// ---------------------------------------------------------------------------
// S4 — hover impulse toward a high target
// ---------------------------------------------------------------------------

/// VANILLA: `Blaze.customServerAiStep` (`Blaze.java:111-128`), called EVERY
/// server tick from `Mob.serverAiStep` (`Mob.java:812-813` — OUTSIDE the
/// goal-parity gate): every 100 ticks `allowedHeightOffset =
/// random.triangle(0.5, 6.891)` (`:113-116` — open interval (−6.391,
/// 7.391), `RandomSource.java:62-64`); with a target whose `getEyeY() >
/// getEyeY() + allowedHeightOffset` and `canAttack` (`:120`), the blaze adds
/// `(0.3 − vy)·0.3` to vy and sets `needsSync` (`:121-124` → MoveEntity
/// rows). vy recursion per tick: hover impulse → `v_h = 0.7·v + 0.09`;
/// `travelInAir` gravity 0.08 (`Attributes.java:29`) then verticalFriction
/// 0.98 (`LivingEntity.java:2629-2633`) → `v' = 0.686·v + 0.0098` → fixed
/// point `v* = 0.0098/0.314 = 0.031210…` (monotone convergence from
/// v₁ = 0.0098). LIVE-VERIFIED (round-1 S3 diagnostic): the blaze vy
/// sequence 0.0098 → 0.0165 → 0.0211 → … → 0.0311 matches the recursion
/// term-for-term. WIRE DISPLACEMENT (round-4 diag correction, same
/// mechanism as S5): the MoveEntity delta carries the CUSTOM-STEP output
/// (pre-`travelInAir`) — for hover that is the impulse `0.7·v_end(t−1) +
/// 0.09`, converging to `0.7·v* + 0.09 = 0.111847` → wire delta 458/4096
/// (the round-4 failing row 453 = mid-convergence v ≈ 0.0294). GEOMETRY
/// (support header): blaze on the pillar top (eyeY 72.53), op on the 3×3
/// platform at y = 84 (eyeY 85.53) → hover holds while blaze y < 76.61 for
/// ANY offset draw (worst case +7.391) — a 5.61-block margin ≥ the 5.03-block
/// rise of the 45-tick analysis window AT THE WIRE RATE (45·0.1118); the
/// velocity-fixed-point rate (0.0312) would have been 3.5× too small
/// (round-4 lesson). Without hover the blaze cannot rise (the ranged attack
/// branch is LOOK-only `:247`; the MOVE challengers are goal-flag-blocked,
/// `Blaze.java:160` priority 4).
/// PATH: `fill 10 64 10 10 70 10` (blaze pillar) + `fill 23 83 9 25 83 11`
/// (op 3×3 platform, top surface 84) → `place` op at OP_HOVER (24.5, 84,
/// 10.5) → SURVIVAL + fire resistance (the d² = 365 ranged branch fires a
/// volley; the FR fixture makes impact inert — `is_fire` tag ∋ fireball +
/// `LivingEntity.hurtServer` `:1258-1260`) → `/summon minecraft:blaze` at
/// BLAZE_PILLAR_TOP `{PersistenceRequired:1b}`.
/// EXPECT: within 120t: ≥ 40 MoveEntity rows with delta_y > 0 (rising — the
/// positive proof the impulse fired), EVERY non-zero delta_y > 0 inside the
/// first 45 ticks, and the CONVERGED band delta_y ∈ [454, 462] (wire
/// displacement 0.7·v*+0.09 = 0.111847 → 458.13 ± quantisation) for ≥ 12
/// of the rise rows 25..45; reconstructed y (`track` from the AddEntity
/// cell) ends above 73.5.
/// WHY: the band is the deterministic wire asymptote of the hover+gravity
/// recursion (exact Java double semantics replicated in Rust; the velocity
/// fixed point was live-verified in round 1, the wire form in round 4);
/// rows 1..24 are excluded because convergence from v₁ = 0.0098 needs ~24
/// rows to reach ≥ 457 (the round-4 row-7 value 453 shows the mid-
/// convergence range); the quantised wire delta adds ≤ 1/8192 per row
/// (`VecDeltaCodec.java:12,20-22`).
/// DETECTS: hover absent (zero rising rows — the blaze stays at y = 71),
/// wrong impulse coefficient (the wire asymptote moves off 458 — outside
/// the band; no gravity converges elsewhere), needsSync not set (no
/// MoveEntity rows at all), hover firing without a high target (the S5 row
/// is the no-target control; the S2 geometry is the low-target control).
/// LIMITS: the offset draw is RNG — the geometry margin covers its worst
/// case at the WIRE rise rate instead of asserting the draw; the volley's
/// fireballs are not asserted here (S2 owns that surface); the pillars are
/// preconditions only.
async fn blaze_hover_impulse_moves_up_toward_high_target(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_BZ, OP_VOLLEY).await;
    cmd(
        b,
        &a,
        "fill 10 64 10 10 70 10 minecraft:stone",
        "commands.fill.success",
    )
    .await;
    cmd(
        b,
        &a,
        "fill 23 83 9 25 83 11 minecraft:stone",
        "commands.fill.success",
    )
    .await;
    place(b, &a, OP_BZ, OP_HOVER).await;
    give_fire_resistance(b, &a, OP_BZ).await;
    let s = summon(b, &a, "blaze", BLAZE_PILLAR_TOP, "{PersistenceRequired:1b}").await;
    let m0 = a.mark();
    let ev = await_event(b, &a, m0, 120, "blaze rising (hover impulse)", |ev| {
        move_delta_rows(ev, s.id)
            .iter()
            .filter(|(_, d)| d[1] > 0)
            .count()
            >= 40
    })
    .await;
    // The spawn-sync zero-delta row carries no velocity information —
    // filtered (the same trap S5 documents).
    let rows: Vec<(u64, [i16; 3])> = move_delta_rows(&ev, s.id)
        .into_iter()
        .filter(|(_, d)| *d != [0, 0, 0])
        .collect();
    let window_start = rows.first().map(|(t, _)| *t).unwrap_or(0);
    // Every non-zero row inside the first 45 ticks of rise is positive: the
    // hover condition holds every tick for ANY offset draw (geometry
    // derivation above — worst-case margin 5.61 ≥ 45·0.1118 = 5.03).
    for (_, dy) in rows.iter().filter(|(t, _)| *t <= window_start + 45) {
        assert!(
            dy[1] > 0,
            "vanilla: with the op's eye line above blazeEyeY + 7.391 (worst \
             case offset), hover fires EVERY tick of the first 45 — a \
             non-positive delta would mean the impulse never fired"
        );
    }
    let rising: Vec<(u64, i16)> = rows
        .iter()
        .filter(|(_, d)| d[1] > 0)
        .map(|(t, d)| (*t, d[1]))
        .collect();
    assert!(
        rising.len() >= 40,
        "vanilla: the hover impulse (Blaze.java:121-124) makes the blaze \
         rise — ≥ 40 rising MoveEntity rows within the window, got {}:\n{}",
        rising.len(),
        fmt_events(&ev)
    );
    // Converged band: rise rows 25..45 of the window. Convergence from
    // v₁ = 0.0098 reaches ≥ 457/4096 by row ~25 (0.686²³ ≈ 7e-4 of the
    // velocity gap); row 7 was live-observed at 453 (mid-convergence).
    let band: Vec<i16> = rising
        .iter()
        .skip(24)
        .filter(|(t, _)| *t <= window_start + 45)
        .take(21)
        .map(|(_, dy)| *dy)
        .collect();
    assert!(
        band.len() >= 12,
        "vanilla: ≥ 12 converged rising rows inside the 45-tick analysis \
         window, got {}",
        band.len()
    );
    for dy in &band {
        assert!(
            *dy >= 454 && *dy <= 462,
            "vanilla: the converged hover WIRE displacement is the impulse \
             output 0.7·v* + 0.09 = 0.111847 → 458/4096 (Blaze.java:123 + \
             Attributes.java:29 gravity + LivingEntity.java:2633 \
             verticalFriction 0.98; the velocity fixed point 0.031210 was \
             live-verified in round 1, the wire form in round 4) ± 1/8192 \
             quantisation — got delta {dy} ({:.6})",
            f64::from(*dy) / 4096.0
        );
    }
    let tracked = track(&ev, s.id, BLAZE_PILLAR_TOP);
    let final_y = tracked
        .last()
        .map(|(_, p)| p[1])
        .unwrap_or(BLAZE_PILLAR_TOP[1]);
    assert!(
        final_y > 73.5,
        "vanilla: the reconstructed blaze y rises above 73.5 (hover lift at \
         the wire rate ≈ 0.1118/tick × ~40 rows ≈ +4.5, Blaze.java:121-124; \
         track() rebuilds from the AddEntity cell)"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// S5 — slow-fall damping to the derived terminal velocity
// ---------------------------------------------------------------------------

/// VANILLA: `Blaze.aiStep` (`Blaze.java:87-90`): `!onGround() && vy < 0` →
/// `setDeltaMovement(vy·0.6)` — SERVER-side, no `isClientSide` gate (the
/// burn/particle block `:92-100` IS client-gated and excluded). Then
/// `travelInAir` gravity 0.08 (`Attributes.java:29`) + verticalFriction 0.98
/// (`LivingEntity.java:2629-2633`) → the stored-velocity recursion
/// `v' = (0.6v − 0.08)·0.98 = 0.588v − 0.0784` → velocity terminal
/// `v* = −0.0784/0.412 = −0.190292…` (round-3 live: the EntityMotion
/// sequence −0.0784 → −0.1245 → … → −0.1901 matches the recursion
/// term-for-term). WIRE DISPLACEMENT (round-3 diag correction): the
/// MoveEntity delta converges to `0.6·v* = −0.11417` (−468/4096; the
/// round-3 diag observed −467/4096, within 1/4096 quantisation slack) — the
/// damping scales the displacement every tick, so the wire-visible terminal
/// fall speed is `0.6·(−0.0784/0.412)`; an UNDAMPED mob's wire delta would
/// sit at −0.19 (excluded by the band below). Damping applies BEFORE gravity
/// each tick (`Blaze.aiStep` runs the damping, then `super.aiStep()` at
/// `:102` → `LivingEntity.aiStep` → `travelInAir`).
/// PATH: `/summon minecraft:blaze 10.5 70 10.5` (in the air — no NBT needed;
/// `SummonCommand` places at the command coordinates), op 60 blocks east
/// (OP_FALL — OUTSIDE the 48-block acquisition range, so the blaze has NO
/// target: no hover, no volley — the pure-fall control S4 needs). 45-tick
/// window (reconstructed y ends ≈ 67 — still airborne; the round-3 diag
/// shows no landing through t47; the landing fall damage is out of scope).
/// EXPECT: ≥ 20 MoveEntity rows with NON-ZERO delta (the spawn-sync zero
/// row is filtered — it carries no velocity information), ALL delta_y < 0
/// (falling), reconstructed y strictly decreasing and ending in (66.5,
/// 70.0), and the last 5 rows in the terminal band delta_y/4096 ∈
/// [−0.1150, −0.1132].
/// WHY: the band is the derived wire displacement 0.6·v* = −0.11417 ±
/// 1/8192 quantisation + slack; convergence of the velocity to within
/// 0.0005 of v* happens by tick ~11 (0.588¹¹ ≈ 0.0026 of the gap), so the
/// last 5 rows of a 45-tick window are converged; strict decrease is exact
/// (every v < 0 after tick 1).
/// DETECTS: missing damping (wire terminal −0.19 → the band fails by ~1.7×
/// AND the velocity recursion diverges), damping applied to xz or with a
/// wrong factor (wrong band), the fall stopping (hover leaking without a
/// target), position rows absent.
/// LIMITS: the landing itself (fall damage, `checkFallDamage`) is outside
/// the window by design; the blaze is fire-immune but that is irrelevant
/// here (no fire/lava in the path).
async fn blaze_slow_fall_damps_to_derived_terminal_velocity(b: &Backend) {
    require_blaze_fall_tracking_window(b, "S5 slow-fall damping");
    b.freeze().await;
    let a = op_player(b, OP_BZ, OP_FALL).await;
    let s = summon(
        b,
        &a,
        "blaze",
        [10.5, 70.0, 10.5],
        "{PersistenceRequired:1b}",
    )
    .await;
    let m0 = a.mark();
    let ev = await_event(b, &a, m0, 45, "blaze falling (damped)", |ev| {
        move_delta_rows(ev, s.id)
            .iter()
            .filter(|(_, d)| *d != [0, 0, 0])
            .count()
            >= 20
    })
    .await;
    let rows: Vec<(u64, [i16; 3])> = move_delta_rows(&ev, s.id)
        .into_iter()
        .filter(|(_, d)| *d != [0, 0, 0])
        .collect();
    assert!(
        rows.len() >= 20,
        "vanilla: a falling blaze emits ≥ 20 non-zero MoveEntity rows in 35 \
         ticks, got {}:\n{}",
        rows.len(),
        fmt_events(&ev)
    );
    for (_, dy) in &rows {
        assert!(
            dy[1] < 0,
            "vanilla: every delta of the fall is negative (vy < 0 from tick \
             1; Blaze.java:88-90 damping only scales a negative vy) — got {dy:?}"
        );
    }
    // Rebuild y from the FILTERED rows only: the shared `track()` also folds
    // in the spawn-sync zero row and any EntityPositionSync/TeleportEntity
    // re-send, which can repeat a position (round-2 live failure: two equal
    // rows at t26). The filtered accumulation is exact for a pure vertical
    // damped fall (every |vy| ≥ 0.0098 quantises to |dy| ≥ 40 — never zero).
    let mut p = [10.5_f64, 70.0, 10.5];
    let mut tracked: Vec<(u64, [f64; 3])> = Vec::new();
    for (t, d) in &rows {
        for k in 0..3 {
            p[k] += f64::from(d[k]) / 4096.0;
        }
        tracked.push((*t, p));
    }
    let mut prev = f64::MAX;
    for (t, p) in &tracked {
        assert!(
            p[1] < prev,
            "vanilla: reconstructed y strictly decreases every row (gravity \
             0.08 per tick, LivingEntity.java:2621) — row at {t}: {} >= {prev}:\n{}",
            p[1],
            fmt_events(&ev[ev.len().saturating_sub(40)..])
        );
        prev = p[1];
    }
    let final_y = tracked.last().map(|(_, p)| p[1]).unwrap_or(70.0);
    assert!(
        final_y > 66.5 && final_y < 70.0,
        "vanilla: after 45 damped ticks the blaze is still airborne at y \
         ≈ 67 (wire terminal 0.6·v* = −0.114/tick; 70 − Σv ≈ 67; round-3 \
         diag: no landing through t47) — got {final_y}"
    );
    let tail: Vec<i16> = rows
        .iter()
        .skip(rows.len() - 5)
        .map(|(_, d)| d[1])
        .collect();
    assert_eq!(tail.len(), 5);
    for dy in &tail {
        let v = f64::from(*dy) / 4096.0;
        assert!(
            v >= -0.1150 && v <= -0.1132,
            "vanilla: the wire terminal fall delta is 0.6·(−0.0784/0.412) = \
             −0.11417 (Blaze.java:88-90 vy·0.6 displacement scaling + \
             Attributes.java:29 gravity 0.08 + LivingEntity.java:2633 \
             friction 0.98; round-3 diag: −467/4096 converged within \
             1/4096 slack) ± 1/8192 \
             quantisation — got {v} (delta {dy})"
        );
    }
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// S6 — water sensitivity: 1.0 drown damage per COOLDOWN CYCLE (10t)
// ---------------------------------------------------------------------------

/// VANILLA: `Blaze.isSensitiveToWater` (`Blaze.java:106-108`) returns true;
/// `LivingEntity.aiStep` (`LivingEntity.java:3357-3361`, server-only block):
/// `isSensitiveToWater() && isInWaterOrRain()` → `hurtServer(serverLevel,
/// damageSources().drown(), 1.0F)` — the check runs at the END of `aiStep`,
/// every entity tick, AI-state-independent (the S6 blaze is NoAI). The
/// damage lands on the BLAZE (a `LivingEntity`, not a `Player`): the
/// difficulty scaling exists ONLY in `Player.hurtServer` (`:689-701`, gated
/// by `DamageSource.scalesWithDifficulty()` —
/// `unz/data/minecraft/damage_type/drown.json` scales
/// `when_caused_by_living_non_player`), and `LivingEntity.hurtServer`
/// (`:1254-1330`) has NO scaling gate — so the 1.0 damage is difficulty-
/// invariant here. The DAMAGE COOLDOWN gates the cadence
/// (`LivingEntity.hurtServer :1293-1306`): the
/// first hit sets `damageCooldownTime = 20` + `lastHurt = 1.0`; while
/// `cooldown > 10` and `!BYPASSES_COOLDOWN` (the tag is EMPTY —
/// `unz/data/minecraft/tags/damage_type/bypasses_cooldown.json`), equal
/// damage returns false; `baseTick` decrements the cooldown once per tick
/// (`:472-474`) → the next accepted hit lands when the cooldown reaches 10
/// → hits at t0, t0+10, t0+20, … (round-1 live: the first hit at
/// setblock+1, exactly one hit in a 6-tick window). Health steps 20.0 →
/// 19.0 → 18.0 → 17.0 (death at 0 after 20 hits — far outside the window).
/// PATH: `/summon minecraft:blaze` `{NoAI:1b,PersistenceRequired:1b}` at
/// BLAZE_WATER_CELL, then `setblock 10 64 20 minecraft:water` (the blaze's
/// body cell) → 25-tick window.
/// EXPECT: ≥ 2 health rows, the first `Float(19.0)` within 3t of the
/// setblock, consecutive rows stepping DOWN by exactly 1.0 with tick gaps
/// ∈ [9, 12] (the 10-tick cooldown cadence ± the parity of the baseTick/
/// aiStep ordering), and ≥ 2 `Cb::DamageEvent{id: blaze, source_type:
/// drown}` rows in the window.
/// WHY: 1.0 per hit is the literal damage argument (`LivingEntity.java
/// :3359`); the 10-tick cadence is the derived cooldown arithmetic
/// (:1293-1306 + :472-474 + the empty BYPASSES_COOLDOWN tag); the [9, 12]
/// gap band covers the ±1 ordering slack between the cooldown decrement and
/// the water check within a tick.
/// DETECTS: missing water sensitivity (no damage rows — the blaze would
/// survive water unharmed), wrong damage amount (a 2.0/hit burn would give
/// 2.0 steps), per-tick damage (gaps of 1 — the cooldown is real), wrong
/// damage type (generic instead of drown), damage only on rain (the fixture
/// is water, not weather).
/// LIMITS: the death sequence (20 hits ≈ 200 ticks) is outside the 25-tick
/// window by design; `isInRain` is not fixture-driven (the water block alone
/// drives the branch).
async fn blaze_water_sensitivity_deals_one_drown_damage_per_cooldown_hit(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_BZ, OP_WATER).await;
    let s = summon(
        b,
        &a,
        "blaze",
        BLAZE_WATER_CELL,
        "{NoAI:1b,PersistenceRequired:1b}",
    )
    .await;
    let m0 = a.mark();
    cmd(
        b,
        &a,
        "setblock 10 64 20 minecraft:water",
        "commands.setblock.success",
    )
    .await;
    steps(b, 25).await;
    let ev = a.events_since(m0);
    let healths: Vec<(u64, f32)> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == s.id => values.iter().find_map(|(k, v)| {
                if *k == IDX_HEALTH {
                    match v {
                        MetaValue::Float(f) => Some((e.tick, *f)),
                        _ => None,
                    }
                } else {
                    None
                }
            }),
            _ => None,
        })
        .collect();
    assert!(
        !healths.is_empty(),
        "vanilla: water sensitivity (Blaze.java:106-108 → LivingEntity.java\n\
         :3357-3361) deals 1.0 drown damage — NO health row means the blaze \
         ignores water:\n{}",
        fmt_events(&ev)
    );
    assert!(
        healths.len() >= 2,
        "vanilla: ≥ 2 health rows within the 25-tick window (the cooldown \
         cadence is ~10 ticks — LivingEntity.java:1293-1306), got {}:\n{}",
        healths.len(),
        fmt_events(&ev)
    );
    let setblock_tick = ev
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::BlockUpdate { pos, .. } if *pos == [10, 64, 20] => Some(e.tick),
            _ => None,
        })
        .expect("the setblock BlockUpdate row is in the window");
    assert!(
        healths[0].0 <= setblock_tick + 3 && (healths[0].1 - 19.0).abs() < 1e-6,
        "vanilla: the FIRST hit lands within 3 ticks of the water block and \
         steps health 20.0 → 19.0 (LivingEntity.java:3359 damage 1.0F) — got \
         tick {} (setblock {setblock_tick}) health {}",
        healths[0].0,
        healths[0].1
    );
    for w in healths.windows(2) {
        let (gap, step) = (w[1].0 as i64 - w[0].0 as i64, w[0].1 - w[1].1);
        assert!(
            (9..=12).contains(&gap),
            "vanilla: consecutive drown hits are ~10 ticks apart (the damage \
             cooldown: LivingEntity.java:1293-1306 + :472-474, empty \
             BYPASSES_COOLDOWN tag) — gap {gap}"
        );
        assert!(
            (step - 1.0).abs() < 1e-6,
            "vanilla: each accepted hit steps health by EXACTLY 1.0 \
             (LivingEntity.java:3359) — got {step}"
        );
    }
    let drown = damage_type_id(&a, "minecraft:drown");
    let dmg_events = ev
        .iter()
        .filter(|e| {
            matches!(
                e.pkt,
                Cb::DamageEvent { id, source_type, .. } if id == s.id && source_type == drown
            )
        })
        .count();
    assert!(
        dmg_events >= 2,
        "vanilla: every accepted hit broadcasts a DamageEvent of type drown \
         (LivingEntity.java:3359 + unz/data/minecraft/damage_type/drown.json) \
         — got {dmg_events}:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// S7 — player-kill loot: rod (p=1/2) + deterministic 7+3 XP split; /kill none
// ---------------------------------------------------------------------------

/// VANILLA: loot (`unz/data/minecraft/loot_table/entities/blaze.json`): one
/// pool, condition `minecraft:killed_by_player`, rolls 1, single entry
/// `minecraft:blaze_rod` with `set_count uniform(0,1)` +
/// `enchanted_count_increase` (looting 0 → +0) → the rod stack is EXACTLY 1
/// when the uniform draw is 1 and NOTHING when it is 0 (a count-0 stack drops
/// no item entity) — p = 1/2 each; the static table inventory already lives
/// in `entities/edge_loot2_rows.rs` (dedup) — this row adds the RUNTIME drop.
/// XP: `Blaze.java:42` `xpReward = 10` (overriding `Monster.java:34`'s 5;
/// `Monster.shouldDropExperience` `:121-123` true); player kill →
/// `LivingEntity.dropExperience` (`:1663-1667`: `lastHurtByPlayerMemoryTime >
/// 0` + shouldDropExperience + MOB_DROPS) → `ExperienceOrb.award(level, pos,
/// 10)` → `awardWithDirection` (`ExperienceOrb.java:210-220`) splits
/// DETERMINISTICALLY via `getExperienceValue` (`:357-359`):
/// `getExperienceValue(10) = 7` (10 ≥ 7, < 17) then
/// `getExperienceValue(3) = 3` → EXACTLY two orbs (values 7 then 3; no merge
/// target exists at a fresh kill position — `tryMergeToExisting` `:222-235`
/// needs a pre-existing orb in a 1×1×1 box). Orb motion is RNG
/// (`ExperienceOrb.java:56-63`) — positions never asserted. Death removal:
/// `LivingEntity.tickDeath` (`:579-586`) broadcasts EntityEvent 60 +
/// removes at deathTime ≥ 20 (shulker-slice trap 10). `/kill`
/// (`KillCommand.java:33-44`): no killer → `lastHurtByPlayerMemoryTime == 0`
/// → no orbs AND the `killed_by_player` pool condition fails → no rod.
/// PATH: op 5 blocks east of BLAZE_KILL_CELL (inside the 16-block death-sound
/// range), `/damage @e[type=minecraft:blaze,limit=1] 100 minecraft:generic by
/// <op>` (200 > 20 max health → death by the op), 30-tick window (removal ≤
/// 20 ticks after the death tick); second blaze for the `/kill` negative.
/// EXPECT: rod — either NO blaze_rod item entity or EXACTLY one with DATA_8
/// count == 1 (never a count ≠ 1 stack); EXACTLY two `experience_orb`
/// AddEntity rows; `entity.blaze.death` ≥ 1 attributed to the cell; removal
/// ≤ 30t; `/kill` blaze: ZERO rods, ZERO orbs.
/// WHY: the split {7, 3} is a pure function of 10 (`ExperienceOrb.java
/// :357-359` thresholds) — exact, no RNG; the rod's 0/1 outcome is disclosed
/// as p = 1/2 (the row constrains every OBSERVED stack, never claims the
/// draw); the death-sound attribution uses the static-cell `floor(pos·8)`
/// form (trap 8).
/// DETECTS: missing rod drop, rod stack count ≠ 1, missing XP orbs, a single
/// 10-orb (wrong split function), orbs on `/kill` (gate inversion), the rod
/// on `/kill` (condition inversion), slow removal (deathTime < 20).
/// LIMITS: the rod's sampled 0-vs-1 outcome is NOT asserted either way
/// (p = 1/2 — AUTHORING randomness rule); orb pickup by the op is not
/// prevented (5 blocks — pickup radius 1... the op does not move; orbs need
/// the op within ~1.5 blocks + `takeXpDelay` — none in a 30-tick static
/// window; disclosed); XP orb VALUES are not wire-asserted (orb count is
/// synched data — the split function is asserted via the orb COUNT and the
/// source derivation, not a second wire read).
async fn blaze_player_kill_drops_rod_and_splits_ten_xp_kill_drops_none(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_BZ, OP_KILL).await;
    let rod = vanilla::item_id("blaze_rod");
    let orb = vanilla::entity_type("experience_orb");
    let s = summon(b, &a, "blaze", BLAZE_KILL_CELL, "{PersistenceRequired:1b}").await;
    let m0 = a.mark();
    cmd(
        b,
        &a,
        &damage_by(OP_BZ, "blaze", 100.0),
        "commands.damage.success",
    )
    .await;
    steps(b, 30).await;
    let ev = a.events_since(m0);
    // Rod: at most one item entity, and every observed rod stack == 1.
    let item_ids: Vec<i32> = added(&ev, vanilla::entity_type("item"))
        .into_iter()
        .map(|(_, id, _, _)| id)
        .collect();
    assert!(
        item_ids.len() <= 1,
        "vanilla: the blaze loot pool holds ONE entry (blaze.json rolls 1) — \
         at most one item entity, got {item_ids:?}"
    );
    for id in &item_ids {
        let stacks = item_stacks(&ev, *id);
        assert!(
            !stacks.is_empty(),
            "vanilla: the dropped item entity syncs its DATA_8 stack"
        );
        for (_, item, count) in &stacks {
            if *item == rod {
                assert_eq!(
                    *count, 1,
                    "vanilla: a blaze_rod drop is EXACTLY one rod (set_count \
                     uniform(0,1) → 1 when drawn; blaze.json) — got count {count}"
                );
            } else {
                panic!(
                    "vanilla: blaze.json drops ONLY blaze_rod — got item {item} \
                     (id {id})"
                );
            }
        }
    }
    // XP: EXACTLY two orbs (the deterministic 7+3 split of 10).
    let orbs = added(&ev, orb);
    assert_eq!(
        orbs.len(),
        2,
        "vanilla: xpReward 10 (Blaze.java:42) awards EXACTLY two ExperienceOrb \
         entities — the deterministic getExperienceValue split 7 + 3 \
         (ExperienceOrb.java:210-220,357-359) — got {}:\n{}",
        orbs.len(),
        fmt_events(&ev)
    );
    // Death sound + removal.
    assert!(
        !entity_sounds(&ev, "entity.blaze.death", BLAZE_KILL_CELL).is_empty(),
        "vanilla: a player-killed blaze plays entity.blaze.death (Blaze.java
         :77-79 via LivingEntity.die → makeSound; observer 5 blocks ≤ 16 \
         range):\n{}",
        fmt_events(&ev)
    );
    let rem = removed_at(&ev, s.id);
    assert!(
        rem.is_some(),
        "vanilla: the dead blaze is removed (tickDeath, deathTime ≥ 20 — \
         LivingEntity.java:579-586) within the 30-tick window"
    );
    // /kill negative: no killer → no rod (pool condition) and no orbs
    // (dropExperience gate).
    let k = summon(
        b,
        &a,
        "blaze",
        [20.5, 64.0, 30.5],
        "{PersistenceRequired:1b}",
    )
    .await;
    let m1 = a.mark();
    cmd(
        b,
        &a,
        &format!("kill @e[type=minecraft:blaze,limit=1]"),
        "commands.kill.success.single",
    )
    .await;
    steps(b, 30).await;
    let ev2 = a.events_since(m1);
    assert!(
        added(&ev2, vanilla::entity_type("item")).is_empty(),
        "vanilla: /kill has NO killer → the killed_by_player pool condition \
         fails (blaze.json) → NO rod:\n{}",
        fmt_events(&ev2)
    );
    assert!(
        added(&ev2, orb).is_empty(),
        "vanilla: /kill has NO killer → lastHurtByPlayerMemoryTime == 0 → \
         dropExperience gate fails (LivingEntity.java:1663-1667) → NO orbs:\n{}",
        fmt_events(&ev2)
    );
    assert!(
        removed_at(&ev2, k.id).is_some(),
        "vanilla: the /kill'd blaze is removed within the window"
    );
    let _ = rem;
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// S8 — ambient + hurt sounds (positional attribution)
// ---------------------------------------------------------------------------

/// VANILLA: ambient — `Mob.baseTick` (`Mob.java:322-331`):
/// `random.nextInt(1000) < ambientSoundTime++` with `ambientSoundTime`
/// starting 0 (`:128`); `playAmbientSound` (`:317-319`) →
/// `makeSound(getAmbientSound())` → `Blaze.getAmbientSound`
/// (`Blaze.java:67-69`) = `entity.blaze.ambient` (`SoundEvents.java:199`).
/// The check is in `baseTick` — NOT AI-gated (a NoAI blaze still ambients).
/// Hurt — `LivingEntity.hurtServer` → `playHurtSound` (`Mob.java:336-338`
/// resets the ambient timer then super) → `Blaze.getHurtSound`
/// (`Blaze.java:72-74`) = `entity.blaze.hurt` (`SoundEvents.java:202`). Both
/// are POSITIONAL (`Entity.playSound` `Entity.java:1604-1607`; wire ints
/// `floor(pos·8)` — shulker-slice trap 8) and vol-1 → 16-block broadcast
/// (`SoundEvent.java:40-42`). Pitch is RANDOM ∈ [0.8, 1.2) for non-babies
/// (`LivingEntity.getVoicePitch` — shulker-slice trap 8) → range only.
/// WINDOW: `AMBIENT_BLAZE_WINDOW` = 300 — the derived miss probability
/// `Π(1 − t/1000)` ≈ `exp(−45.15)` ≈ 2.7e-20 (support header); strictly
/// stronger than the 1001/1010 first-ambient form.
/// PATH: two NoAI blazes 5 blocks from the shared observer (cell A ambient,
/// cell B hurt); phase 1 damages cell B (`/damage ... by op` — unambiguous
/// with one blaze alive), phase 2 summons cell A and runs the ambient window
/// (cell A's ambient attributed by position; cell B's would attribute to a
/// different cell).
/// EXPECT: phase 1 — `entity.blaze.hurt` ≥ 1 at cell B + health row 19.0
/// (20.0 − 1.0 generic) within 5t; phase 2 — `entity.blaze.ambient` ≥ 1 at
/// cell A within 300t, every row vol 1.0 and pitch ∈ [0.8, 1.2).
/// WHY: the hurt damage is 1.0 (`damage_by` amount); the ambient guarantee
/// is the derived window bound; positional attribution is exact for static
/// NoAI blazes at 1/8-multiple cells.
/// DETECTS: missing ambient/hurt sounds, wrong sound ids (e.g. BLAZE_BURN —
/// client-gated, never sent), positional drift (wrong-cell attribution),
/// pitch outside the derived range, ambient firing while the entity is dead.
/// LIMITS: the ambient window is probabilistic (disclosed — 2.7e-20 miss);
/// hurt resets the ambient timer (`Mob.java:337`) — the phases are ordered
/// so the reset only delays cell A's first ambient within the window.
async fn blaze_ambient_and_hurt_sounds_positional(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_BZ, OP_SOUND).await;
    // Phase 1 — hurt sound + health row on cell B.
    let hb = summon(
        b,
        &a,
        "blaze",
        BLAZE_SOUND_CELL_B,
        "{NoAI:1b,PersistenceRequired:1b}",
    )
    .await;
    let m0 = a.mark();
    cmd(
        b,
        &a,
        &damage_by(OP_BZ, "blaze", 1.0),
        "commands.damage.success",
    )
    .await;
    steps(b, 5).await;
    let ev1 = a.events_since(m0);
    assert!(
        !entity_sounds(&ev1, "entity.blaze.hurt", BLAZE_SOUND_CELL_B).is_empty(),
        "vanilla: a damaged blaze plays entity.blaze.hurt (Blaze.java:72-74 \
         via Mob.playHurtSound :336-338; observer 5 blocks ≤ 16):\n{}",
        fmt_events(&ev1)
    );
    assert_eq!(
        meta_float(&a, hb.id, IDX_HEALTH),
        Some(BLAZE_MAX_HEALTH - 1.0),
        "vanilla: the 1.0 generic hit leaves 19.0 (20.0 max health)"
    );
    // Phase 2 — ambient window on cell A (fresh mark AFTER the phase-1 hurt
    // reset so the window is clean).
    let ha = summon(
        b,
        &a,
        "blaze",
        BLAZE_SOUND_CELL_A,
        "{NoAI:1b,PersistenceRequired:1b}",
    )
    .await;
    let m1 = a.mark();
    let ev2 = await_event(
        b,
        &a,
        m1,
        AMBIENT_BLAZE_WINDOW,
        "blaze ambient sound (entity.blaze.ambient at cell A)",
        |ev| !entity_sounds(ev, "entity.blaze.ambient", BLAZE_SOUND_CELL_A).is_empty(),
    )
    .await;
    let rows = entity_sounds(&ev2, "entity.blaze.ambient", BLAZE_SOUND_CELL_A);
    assert!(
        !rows.is_empty(),
        "vanilla: the first ambient of a fresh blaze is guaranteed within \
         {AMBIENT_BLAZE_WINDOW} ticks (Mob.java:322-331 derivation) — got none \
         at cell A (entity {}):\n{}",
        ha.id,
        fmt_events(&ev2)
    );
    for (_, volume, pitch) in &rows {
        assert!(
            (*volume - 1.0).abs() < 1e-6,
            "vanilla: entity.blaze.ambient plays at volume 1.0 (makeSound → \
             getSoundVolume default — LivingEntity.java:1561-1566)"
        );
        assert!(
            (0.8..1.2).contains(pitch),
            "vanilla: the voice pitch of a non-baby is random ∈ [0.8, 1.2) \
             (LivingEntity.getVoicePitch — shulker-slice trap 8) — got {pitch}"
        );
    }
    a.assert_healthy();
}
