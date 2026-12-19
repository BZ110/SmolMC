//! `edge_mobcombat` shared support — the G12 MOB-COMBAT DIFFICULTY family
//! (coverage ledger Tier-3: AI F19 difficulty core + its consumers F2 zombie
//! fire-ignite band, F4 zombie reinforcements, F18 home restriction).
//! Awaiting validation.
//!
//! This file holds ONLY fixtures, observers and bounded waits. Every expected
//! value in the slice files is derived from `unz/` there, line by line.
//!
//! ## Vanilla sources this support encodes (paths relative to `unz/`)
//! - `net/minecraft/world/entity/monster/zombie/Zombie.java` `hurtServer`
//!   (:246-295): the reinforcement block; `doHurtTarget` (:297-310): the
//!   fire-ignite roll; `randomizeReinforcementsChance` (:521-523).
//! - `net/minecraft/world/DifficultyInstance.java` `calculateDifficulty`
//!   (:41-59): fresh-world effective difficulty = `base.id · 0.75` exactly
//!   (globalScale 0 while the overworld clock < 72000; the moon term is
//!   clamped to `[0, globalScale]` = 0; the local inhabited-time term is
//!   ~1e-4 at test scale) — see the area doc for the full derivation.
//! - `net/minecraft/world/entity/Entity.java` (:582-592): fire damage 1.0
//!   whenever `remainingFireTicks % 20 == 0` (and not in lava), source
//!   `damageSources().onFire()` (causingEntity = the burning entity itself);
//!   (:603) `setSharedFlagOnFire(remainingFireTicks > 0)` every server tick;
//!   (:685-694) `igniteForSeconds` = `floor(s·20)` ticks, applied with
//!   max-semantics (`if (remaining < ticks) set(ticks)`).
//! - `net/minecraft/world/entity/LivingEntity.java` `getDamageAfterMagicAbsorb`
//!   (:2034-2058): resistance `absorb = 25 − (amplifier+1)·5`,
//!   `damage = max(damage·absorb/25, 0)` — amplifier 3 leaves ×0.2, so a
//!   HARD zombie's 4.5 (`3.0·3/2`, `Player.java:697-699`) lands as 0.9 > 0
//!   and the player survives long windows with natural regeneration on top.
//! - `net/minecraft/server/network/ServerGamePacketListenerImpl.java`
//!   (:2080-2091): `handleAttack` — 3.0-block attack buffer
//!   (`isWithinAttackRange(..., 3.0D)`), no aim check. The F4 trigger is a
//!   PLAYER MELEE hit (attack packets), not `/damage`: SmolMC command
//!   selectors resolve against PLAYERS ONLY (`commands/selector.rs:1-8`),
//!   so a `/damage`-on-mob fixture is unconstructible there (observed
//!   `argument.entity.notfound.entity`, run mobcombat_smol1).
//! - `net/minecraft/server/commands/AttributeCommand.java` (:117-155):
//!   `base get` / `base set` success keys
//!   `commands.attribute.base_value.{get,set}.success`.
//! - `net/minecraft/server/commands/EffectCommands.java` (:33):
//!   `commands.effect.give.success.single`.
//! - `net/minecraft/world/entity/Mob.java` (:1305-1319): `isWithinHome` —
//!   `homeRadius == -1 ? true : homePosition.distSqr(pos) < radius²`
//!   (STRICT less-than; the boundary `distSqr == radius²` is OUTSIDE).
//!
//! ## SmolMC surface facts used here (trigger knowledge only — never values)
//! - `/difficulty` exists and is consumed (`crates/sessions/src/commands/
//!   gamerule.rs:153-217`; scaling at `gamerules.rs:249-256`,
//!   `replication/mobs.rs:1121`, `replication/combat.rs:923`) — the F1
//!   difficulty leg is implemented and already covered by
//!   `combat/edge_mobs_zombie.rs` / `edge_mobs_skeleton.rs` (cited, not
//!   re-pinned).
//! - `/attribute` does NOT exist on SmolMC (no `HANDLERS` entry,
//!   `commands/mod.rs:352-418`; the committed reds
//!   `world::commands_matrix::attribute_base_get_and_set_syncs_max_health`
//!   are the documented MISSING family, `areas/entities-attr_base.md`).
//!   Every stock-only pin here is therefore branched on `b.is_stock()` and
//!   the assertion bodies are identical on both backends.
//! - Summon NBT is parsed for `Motion` (and the creeper fuse) ONLY
//!   (`commands/handlers.rs:1044-1068` `summoned()`) — `Fire`, `home_radius`,
//!   `home_pos` are silently dropped (G7 / ENT-LIFE-01 family). The F2
//!   SmolMC leg therefore ignites with a fire-aspect sword instead, and the
//!   F18 SmolMC legs are documented SETUP MASKS.
//! - Fire Aspect is implemented with the vanilla duration
//!   (`crates/sessions/src/enchant.rs:122-128` `fire_aspect_ticks` =
//!   `linear(4,4)·20` = 80 ticks at level 1, matching
//!   `unz/data/minecraft/enchantment/fire_aspect.json` `ignite` linear
//!   base 4.0 s; ignite applied at `replication/combat.rs:1958` →
//!   `replication/mobs.rs:671-678` `ignite_mob`).
//! - Resistance is implemented with the vanilla formula
//!   (`vanilla_likeness/survival/effects.rs:418-423`, amp 0 → ×20/25).
//! - Mob fire state syncs through the shared-flags byte
//!   (`replication/mobs.rs:837-846` `entity_shared_flags(id, 0x01/0x00)`),
//!   i.e. the same `Cb::EntityData` idx-0 bit-0x01 channel the harness
//!   already decodes (see `entities/ent_stock_witness_arrows.rs:639-680`).
//!
//! ## Dedup (cite, never re-pin)
//! - F1 mob-melee difficulty scaling: `combat/edge_mobs_zombie.rs`
//!   (`zombie_first_hit`: EASY 2.5 / NORMAL 3.0 / HARD 4.5 + swing +
//!   attribution), `combat/edge_mobs_skeleton.rs` (arrow scaling,
//!   uncertainty `14 − 4·difficulty`, spawn-fixed interval),
//!   `entities/edge_proj3_stock.rs:977-990` (EASY-scaling pin note).
//! - F9 undead sun-burn / fire immunity: `entities/ai.rs`
//!   `zombie_and_skeleton_burn_in_direct_daylight`,
//!   `entities/lifecycle_deep.rs:854` `cow_summoned_with_fire_nbt_burns_for_8_ticks_of_damage`
//!   (baseline FAILED — read for the save-data path only),
//!   `entities/attributes_matrix.rs:377-386` (lava/fire immunity ×8).
//! - F17 mob item pickup: `entities/edge_drops2_griefing.rs` D18
//!   (`Mob.aiStep:505-534` canPickUpLoot ∧ alive ∧ MOB_GRIEFING).
//! - F3 zombie→villager conversion: `entities/edge_conv_*` +
//!   `entities/vehicles_villagers.rs:539`.
//! - C18/C19 zombie door breaking (HARD + mobGriefing):
//!   `entities/edge_ai_goals2_*`.
//! - Peaceful: hostile-summon rejection `world/commands_deep.rs:555-588`,
//!   `entities/edge_spawn_summon.rs:182`; peaceful despawn
//!   `entities/lifecycle_deep.rs` / `entities/mobs_deep.rs` (B10).
//! - Gamerule existence/default/roundtrip: `world/gamerules_catalog.rs`
//!   (`spawn_mobs` :800-812, `mob_griefing` :560-573).
//! - ChangeDifficulty persistence across restart:
//!   `world/edge_wres_rst_level.rs:141-201`, `world/edge_dims_level.rs:143`.
//! - Fresh-world effective-difficulty derivations already recorded:
//!   `entities/edge_patrol_support.rs:34-43` (groupSize = ceil(eff)+1),
//!   `entities/mobs_deep.rs:1187-1188` (husk hunger `140·(int)eff`,
//!   husk unspawnable = masked).

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Event, last_difficulty};

use super::edge_spawn_support::{Env, NIGHT, OP, ok, setup, wait_events};

/// The only hostile roster member this slice needs (`crates/sessions/src/
/// replication/mobs.rs:44-99` MobKind roster includes zombie; stock summons
/// any type).
pub(super) const ZOMBIE: &str = "zombie";

/// Zombie summon spot: 3 blocks from `HOME` on +x (the `edge_mobs_zombie`
/// convention), inside the x≤14 fixture bound (ENT-edge_ride2-02 terrain
/// edits fail at x≥32; nothing here edits terrain, but keeping fixtures
/// shallow keeps chunk-load and light assumptions uniform).
pub(super) const ZOMBIE_POS: [f64; 3] = [3.5, 64.0, 0.5];

/// Gap between F4 melee rounds. The victim's damage window
/// (`LivingEntity.java:1293-1307`; the cooldown decrements every tick for
/// non-players, :472-473) rejects `damage <= lastHurt` only while
/// `damageCooldownTime > 10`; a successful hurt sets the cooldown to 20, so
/// 11 ticks guarantees `cooldown == 9 <= 10` and every round is a fresh
/// full-damage `hurtServer` (the only entry into the reinforcement block).
pub(super) const ROUND_GAP_TICKS: u64 = 11;

/// The shared scene: night survival scene, victim at HOME with resistance,
/// caller-controlled natural-spawn gamerule posture. `natural: true` keeps
/// `spawn_mobs`/`spawn_monsters` at their vanilla defaults on stock
/// (required for the reinforcement rows: `isSpawningMonsters` = SPAWN_MOBS ∧
/// SPAWN_MONSTERS, `ServerLevel.java:1924-1926`, `GameRules.java:72-73`);
/// the `.0`-coordinate attribution keeps natural spawns from contaminating
/// those rows (`NaturalSpawner.java:194-195,271` always place at `x+0.5,
/// z+0.5`). `natural: false` makes stock run `gamerule spawn_mobs false`
/// (no natural monster interference for F2/F18).
pub(super) async fn scene(b: &Backend, natural: bool) -> Client {
    let c = setup(
        b,
        Env {
            natural,
            time: NIGHT,
            creative: false,
        },
    )
    .await;
    grant_resistance(b, &c).await;
    c
}

/// Resistance amplifier 3 for the victim: `(3+1)·5 = 20` of 25 absorbed →
/// ×0.2 (`LivingEntity.java:2038-2044`). A HARD zombie's 4.5 lands as 0.9 > 0,
/// which matters for F2: `Zombie.doHurtTarget` only rolls the ignite chance
/// when `super.doHurtTarget` returned true, i.e. the attack actually hurt.
/// Duration 9999 s covers every window in this slice.
pub(super) async fn grant_resistance(b: &Backend, c: &Client) {
    ok(
        b,
        c,
        &format!("effect give {OP} minecraft:resistance 9999 3"),
        "commands.effect.give.success.single",
    )
    .await;
}

/// STOCK-ONLY victim health insurance (assertion-invisible: no row in this
/// slice asserts a player health VALUE). Two survival risks it removes:
/// (1) F4 reinforcements that spawn ADD attackers — with k extra zombies the
///     melee-round window could exceed 20 HP of incoming damage; (2) the long
///     F2 NORMAL window (~520 ticks) approaches 20 HP against one HARD
///     zombie even with resistance. Fix: `max_health` base 10000
///     (`AttributeCommand.java:149-155` stores the raw value — the effective
///     max clamps to the attribute range 1024 on read,
///     `Attributes.java:34` + `RangedAttribute.sanitizeValue`) then one
///     `instant_health` hit (amplifier 10 ⇒ `4 << 10 = 4096` heal,
///     `HealOrHarmMobEffect.applyInstantaneousEffect`) fills to the new max
///     (`EffectCommands.java:33`). SmolMC has NO
///     `/attribute` handler (`commands/mod.rs:352-418`) — its legs rely on
///     the resistance + short attacker count and are unaffected by this
///     fixture (documented in the area doc).
pub(super) async fn stock_health_insurance(b: &Backend, c: &Client) {
    if !b.is_stock() {
        return;
    }
    ok(
        b,
        c,
        &format!("attribute {OP} minecraft:max_health base set 10000"),
        "commands.attribute.base_value.set.success",
    )
    .await;
    ok(
        b,
        c,
        &format!("effect give {OP} minecraft:instant_health 1 10"),
        "commands.effect.give.success.single",
    )
    .await;
}

/// `minecraft:damage_type` registry id from the client-synced registry
/// (pattern: `lifecycle_deep.rs:99-103`; both backends sync registries at
/// join).
pub(super) fn damage_type_id(c: &Client, entry: &str) -> i32 {
    c.st()
        .registry_index("minecraft:damage_type", entry)
        .unwrap_or_else(|| panic!("synced minecraft:damage_type registry missing {entry}"))
}

/// Ticks of `DamageEvent(victim, ty, ..)` packets, oldest first.
pub(super) fn damage_hits(ev: &[Event], victim: i32, ty: i32) -> Vec<u64> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::DamageEvent {
                id, source_type, ..
            } if id == victim && source_type == ty => Some(e.tick),
            _ => None,
        })
        .collect()
}

/// Ticks of zombie-melee `DamageEvent`s on `victim` attributed to `zid`
/// (`cause == direct == zid`: an empty-handed zombie's source is
/// `mob_attack` with direct = cause = the zombie — `Mob.doHurtTarget:1494-1499`
/// + the verified `edge_mobs_zombie.rs` attribution pattern).
pub(super) fn zombie_melee_hits(ev: &[Event], victim: i32, ty: i32, zid: i32) -> Vec<u64> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::DamageEvent {
                id,
                source_type,
                cause,
                direct,
                ..
            } if id == victim && source_type == ty && cause == zid && direct == zid => Some(e.tick),
            _ => None,
        })
        .collect()
}

/// Shared-flags ONFIRE transitions (entity-data idx 0, bit 0x01 —
/// `Entity.java:603` `setSharedFlagOnFire`; the harness decodes
/// `Cb::EntityData` values verbatim, the `ent_stock_witness_arrows.rs`
/// pattern). Returns `(tick, on)` in arrival order.
pub(super) fn fire_flags(ev: &[Event], eid: i32) -> Vec<(u64, bool)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == eid => {
                values.iter().find_map(|(k, v)| match (k, v) {
                    (0, MetaValue::Byte(b)) => Some((e.tick, *b & 0x01 != 0)),
                    _ => None,
                })
            }
            _ => None,
        })
        .collect()
}

/// First health (entity-data idx 9, FLOAT) for `eid`, if any arrived. Used
/// as the leader-zombie precondition probe: a leader
/// (`Zombie.handleAttributes:508-517`, roll `specialMul·0.05` = 0.625% on a
/// fresh HARD world) gets `MAX_HEALTH` +[1,4)·100% and `setHealth(getMaxHealth())`,
/// so its first synced health is > 20 and its reinforcement chance carries a
/// permanent +[0.5,0.75) modifier that a `base set 0.0` pin would NOT remove.
pub(super) fn first_health(ev: &[Event], eid: i32) -> Option<f32> {
    ev.iter().find_map(|e| match &e.pkt {
        Cb::EntityData { id, values } if *id == eid => values.iter().find_map(|(k, v)| match v {
            MetaValue::Float(h) if *k == 9 => Some(*h),
            _ => None,
        }),
        _ => None,
    })
}

/// AddEntity rows for `kind` whose position is the reinforcement signature:
/// integer x/z and y == 64.0. Derivation: `Zombie.hurtServer:264-266`
/// builds `xt/yt/zt` as INTs (`Mth.floor` of the zombie's position plus
/// `Mth.nextInt(random, 7, 40) · Mth.nextInt(random, -1, 1)` offsets, both
/// inclusive — `Mth.java:140-142`) and calls `setPos((double) xt, ...)`
/// (:274) — so a reinforcement's AddEntity position is exactly integral.
/// Natural spawns are always half-integral: `NaturalSpawner.java:194-195`
/// and `:271` place the entity at `x + 0.5, z + 0.5`. On the flat profile
/// only y = 64 candidates survive the ground/empty gates (`SpawnPlacementTypes`
/// ON_GROUND :28-40: valid spawn block below, empty position and above;
/// bedrock y60, dirt 61-62, grass 63 — the ±[7,40] y-offsets from y64 land
/// in the void or open air and fail), so y == 64.0 is part of the signature.
pub(super) fn reinforcement_adds(
    ev: &[Event],
    kind: i32,
    exclude: i32,
) -> Vec<(u64, i32, [f64; 3])> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity {
                id, kind: k, pos, ..
            } if k == kind
                && id != exclude
                && pos[1] == 64.0
                && pos[0].fract() == 0.0
                && pos[2].fract() == 0.0 =>
            {
                Some((e.tick, id, pos))
            }
            _ => None,
        })
        .collect()
}

/// Waits (bounded) for the first zombie→player melee hit and returns its
/// tick. This is the in-scenario positive evidence that the zombie acquired
/// the player as a target (`TargetGoal.canAttack` passed — for F18 rows the
/// home gate is exactly what is under test, so this wait is the gate's
/// positive leg) and that `MeleeAttackGoal` ran `doHurtTarget`.
/// Sets the difficulty through the player command and proves it with the
/// `ChangeDifficulty(id)` packet (`MinecraftServer.setDifficulty` →
/// `sendDifficultyUpdate`; SmolMC mirrors both, `commands/gamerule.rs:165-184`).
/// EASY rows must NOT run the command: a same-value `/difficulty easy` fails
/// with `commands.difficulty.failure` (vanilla `DifficultyCommand`, mirrored
/// at `commands/gamerule.rs:212-217`), and EASY (id 1) is the dedicated-server
/// default (`server/dedicated/DedicatedServerProperties.java:125`). On stock
/// the EASY default is additionally witnessed through the join-time
/// ChangeDifficulty; SmolMC does not send one at join (documented protocol
/// gap — the `combat/edge_mobs_support.rs:112-119` note), so the SmolMC EASY
/// leg relies on the same vanilla default (`properties.rs:44,526` = easy)
/// without a packet assertion.
pub(super) async fn set_difficulty(b: &Backend, c: &Client, name: &str, id: u8) {
    if name == "easy" {
        if b.is_stock() {
            assert_eq!(
                c.observed_difficulty(),
                Some(1),
                "PRECONDITION: a joining player receives ChangeDifficulty(EASY = 1) \
                 (DedicatedServerProperties.java:125 default)"
            );
        }
        return;
    }
    let m = c.mark();
    ok(
        b,
        c,
        &format!("difficulty {name}"),
        "commands.difficulty.success",
    )
    .await;
    wait_events(
        b,
        c,
        m,
        10,
        &format!("ChangeDifficulty({id}) after /difficulty {name}"),
        |ev| last_difficulty(ev) == Some(id),
    )
    .await;
}
