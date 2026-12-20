//! `entities::edge_tax_boss_wither_support` — shared fixtures, the
//! area-local boss-bar wire decoder and observation helpers for the
//! `edge_tax_boss_wither_*` slice: the Wither boss lifecycle on stock
//! vanilla 26.3 (boss-bar ADD/progress/REMOVE, the 220-tick spawn charge
//! with its invulnerability gate and end-of-charge explosion, the skull
//! volley, effect immunity, hurt-triggered block destruction and the
//! custom nether-star drop + 50-XP split). Status: **Awaiting validation**.
//!
//! # U10 unmask note (2026-12-20) — the roster premise is STALE
//!
//! The former uniform mask — "the Wither is NOT in the SmolMC `MobKind`
//! roster (`replication/mobs.rs` — cow/pig/sheep/zombie/skeleton/creeper),
//! so every scenario fails at its first `summon`/ritual-`setblock` with the
//! uniform `commands.summon.failed` SETUP panic" — is STALE: the CURRENT
//! roster is 39 kinds and `WitherBoss` IS rostered (replication/mobs.rs:145
//! `WitherBoss`, `from_name` :191 "wither", hostile :456; attribute rows
//! :339/:430/:517). `/summon minecraft:wither` SUCCEEDS on SmolMC
//! (commands/handlers.rs:1482 `summon` → `WorldOp::SpawnMob`; the peaceful
//! refusal :1509-1511 cannot fire — `DEFAULT_DIFFICULTY` = 1 easy,
//! gamerules.rs:186), so the 8 summon-based rows EXECUTE unmasked and their
//! reds are genuine defect reports (MISSING: boss bar, volley AI,
//! powered-arrow gate, mob effect target, block destruction, nether-star
//! drop, mob XP orbs — per-row evidence in the area doc). The 3
//! ritual-based rows stay SETUP-BLOCKED on the ABSENT ritual surface (no
//! `WitherSkullBlock.checkSpawn` equivalent — the U2 ruling: never-execute
//! rows are mask territory): [`require_ritual_surface`] re-masks them with
//! the precise mechanism (stock no-op). The STOCK witnesses carry the
//! contract (the established edge_breed2 / edge_raid pattern).
//!
//! Wire-index mechanism (U3 precedent): declaration-order ids via
//! `ClassTreeIdRegistry.define` (unz util/ClassTreeIdRegistry.java:41-47).
//! The Wither chain re-derived at this build: Entity 0-7 (8 ids),
//! LivingEntity 8-14 (7 ids, HEALTH = 9 FLOAT), Mob 15 (MOB_FLAGS BYTE),
//! PathfinderMob/Monster 0, WitherBoss 16-19 (26.3 adds DATA_TARGET_A/B/C
//! INT + DATA_ID_INV INT, WitherBoss.java:65-69). The rows' health-row
//! legs filter `MetaValue::Float` (index 9); the drop legs read
//! ItemEntity/ExperienceOrb DATA_ITEM/DATA_VALUE (own chains, index 8).
//!
//! # Expectation sources (only `unz/`; line numbers from this build)
//!
//! - `world/entity/boss/wither/WitherBoss.java`:
//!   - :87-89 boss event `ServerBossEvent(insecureUUID, getDisplayName(),
//!     BossBarColor.PURPLE, BossBarOverlay.PROGRESS)` +
//!     `setDarkenScreen(true)` — the ONLY property set (music/fog stay
//!     false). `BossEvent` constructor progress default 1.0F
//!     (`world/BossEvent.java:27`).
//!   - :372-375 `startSeenByPlayer` → `bossEvent.addPlayer` → the ADD
//!     packet carries the CURRENT progress/color/overlay/flags
//!     (`server/level/ServerBossEvent.java` `addPlayer`; wire
//!     `network/protocol/game/ClientboundBossEventPacket.java`: UUID, op
//!     varint 0 ADD / 1 REMOVE / 2 UPDATE_PROGRESS / 3 UPDATE_NAME /
//!     4 UPDATE_STYLE / 5 UPDATE_PROPERTIES; ADD = name component, f32
//!     progress, color enum, overlay enum, flags byte bit0 darken, bit1
//!     music, bit2 fog — `ClientboundBossEventPacket.java:78-94,151-180`).
//!     Colors: PINK 0, BLUE 1, RED 2, GREEN 3, YELLOW 4, PURPLE 5, WHITE 6;
//!     overlays PROGRESS 0, NOTCHED_6 1, NOTCHED_10 2, NOTCHED_12 3,
//!     NOTCHED_20 4 (`world/BossEvent.java` enums). PURPLE=5, PROGRESS=0,
//!     flags=1 (darken only).
//!   - :354 normal path: `bossEvent.setProgress(getHealth()/getMaxHealth())`
//!     EVERY server tick (`ServerBossEvent.setProgress` broadcasts only on
//!     change); :257-270 charge path: while `invulnerableTicks > 0`,
//!     `i = invulnerableTicks - 1`, `setProgress(1.0F - (float)i/220.0F)`,
//!     and at `i <= 0` the end-of-charge explosion
//!     `level.explode(this, x, eyeY, z, 7.0F, false,
//!     Level.ExplosionInteraction.MOB)` (:261) + `globalLevelEvent(1023)`
//!     (:263). NOTE: this 7.0 explosion is the SPAWN-CHARGE explosion, NOT
//!     a death explosion — `WitherBoss` has no `die` override and no death
//!     explosion exists in this source.
//!   - :362-366 `makeInvulnerable()`: `setInvulnerableTicks(220)`
//!     (`INVULNERABLE_TICKS = 220`, :70), `bossEvent.setProgress(0.0F)`,
//!     `setHealth(getMaxHealth()/3.0F)` = 100.0 (MAX_HEALTH 300, :520).
//!     ONLY caller: `world/level/block/WitherSkullBlock.java:68` — the
//!     three-skulls-on-soul-sand ritual (`checkSpawn` :51-84: pattern
//!     `"^^^"/"###"/"~#~"`, base tag `wither_summon_base_blocks` =
//!     soul_sand/soul_soil — `data/minecraft/tags/block/
//!     wither_summon_base_blocks.json`; requires `pos.getY() >= minY` and
//!     difficulty != PEACEFUL). `/summon minecraft:wither` does NOT call it
//!     (the only production caller is the block) → a summoned Wither has
//!     `invulnerableTicks = 0` (:121 default), full 300 HP and NO charge.
//!   - :458-492 `hurtServer` gates: `isInvulnerableTo` false; damage type
//!     in `wither_immune_to` tag (= drown only —
//!     `data/minecraft/tags/damage_type/wither_immune_to.json`) or source
//!     entity is a WitherBoss → false; `invulnerableTicks > 0` and source
//!     not in `bypasses_invulnerability` (= out_of_world, generic_kill —
//!     `data/minecraft/tags/damage_type/bypasses_invulnerability.json`) →
//!     false; `isPowered()` (health ≤ maxHealth/2 = 150, :547-549) and
//!     direct entity is AbstractArrow/WindCharge → false; source entity in
//!     `wither_friends` → false; else `destroyBlocksTick = 20` (:478-480)
//!     + `idleHeadUpdates[i] += 3` + `super.hurtServer`.
//!   - :326-348 block destruction: `destroyBlocksTick` counts down from 20
//!     (set on every successful hurt); at 0 with `MOB_GRIEFING` true
//!     (default — `world/level/gamerules/GameRules.java:56`) destroys
//!     `canDestroy` blocks (`!isAir && !WITHER_IMMUNE` — the block tag
//!     `wither_immune.json` holds 15 blocks: barrier/bedrock/end_portal/
//!     end_portal_frame/end_gateway/command_block×3/structure_block/jigsaw/
//!     moving_piston/light/reinforced_deepslate/test_block/test_instance_block;
//!     validator U10 F1 fold — the wither_rose-ONLY tag is `wither_immune_to`,
//!     the TYPE's `immuneTo` at `EntityTypes.java:344`, a different mechanism)
//!     in the box
//!     `[x±(floor(bbWidth/2)+1), y..y+floor(bbHeight), z±same]`.
//!   - :495-503 `dropCustomDeathLoot`: `spawnAtLocation(Items.NETHER_STAR)`
//!     — `Entity.spawnAtLocation(level, ItemLike)` (:2422-2424) uses offset
//!     0.0 → the star ItemEntity spawns EXACTLY at the Wither's position;
//!     `setExtendedLifetime()` sets `age = -6000`
//!     (`world/entity/item/ItemEntity.java:443-445` → 12000-tick lifetime).
//!     The loot table `entities/wither` has EMPTY pools
//!     (`unz/data/minecraft/loot_table/entities/wither.json`) — the star is
//!     purely custom (the empty-file fact is already pinned by
//!     `edge_loot2_rows.rs` `path: "entities/wither", pools: &[]`; this
//!     slice pins the RUNTIME drop, not the file).
//!   - XP: `LivingEntity.dropExperience` (:1663-1668) requires
//!     `lastHurtByPlayerMemoryTime > 0` (set to 100 by
//!     `resolvePlayerResponsibleForDamage` :1480-1484 inside `hurtServer`
//!     when `source.getEntity() instanceof Player` — i.e. `/damage ... by
//!     <player>`) && `shouldDropExperience()` (!isBaby, :588-590) &&
//!     `MOB_DROPS` gamerule (default true, `GameRules.java:54`). Amount:
//!     `xpReward = 50` (`WitherBoss.java:92`) → `Mob.getBaseExperienceReward`
//!     (`Mob.java:346-367`: no equipment → exactly 50) →
//!     `EnchantmentHelper.processMobExperience` (:125-136: killer without
//!     the relevant enchantments → unchanged) → `ExperienceOrb.award`
//!     (`world/entity/ExperienceOrb.java:206-220`): split by
//!     `getExperienceValue` (:357-359) → 50 = 37 + 7 + 3 + 3 → FOUR orbs;
//!     `tryMergeToExisting` cannot merge them (sequential spawn ids differ
//!     by 1-3, `canMerge` requires `(id diff) % 40 == 0`, :244-246). Orb
//!     value rides the synched `DATA_VALUE` (INT serializer, :33/:97-99).
//!   - :506-512 `checkDespawn`: PEACEFUL && !allowedInPeaceful → discard;
//!     Wither is `.notInPeaceful()` (`EntityTypes.java:344`) → discarded on
//!     peaceful; otherwise `noActionTime = 0` (never despawns).
//!   - :515-517 `addEffect` returns false UNCONDITIONALLY (no effect can
//!     ever attach); :562-564 `canBeAffected`: WITHER effect → false.
//!   - :107 `RangedAttackGoal(this, 1.0, 40, 20.0F)`: min == max == 40 →
//!     with a target within 20 blocks and LOS the centre head fires every
//!     40 ticks (`RangedAttackGoal.tick`: first usable tick sets
//!     `attackTime = floor(lerp(dist/20, 40, 40)) = 40`, fires when it
//!     reaches 0). :425-455 `performRangedAttack`: centre head 0 at the
//!     target's eye position, `dangerous` only for head 0 with a 0.1% roll;
//!     side heads fire at their alternative targets
//!     (:277-318: target re-pick when out of range/LOS, idle shots at
//!     random points on NORMAL/HARD after 16+ idle ticks). Head geometry
//!     (:383-409): head 0 = `(x, y + 3.0*scale, z)`; head 1/2 =
//!     `(x ± cos(yBodyRot+180°)*1.3*scale, y + 2.2*scale, z ± sin(...))`.
//!   - `world/entity/projectile/hurtingprojectile/WitherSkull.java`:
//!     :58-97 `onHitEntity`: owner is LivingEntity → `witherSkull` damage
//!     8.0F (:70); owner healed 5.0F if the victim died (:75); on a
//!     successful hit the victim gets WITHER amplifier 1, 10 s on NORMAL
//!     (200 ticks) / 40 s on HARD (:82-94; EASY/PEACEFUL: none) via the
//!     3-arg `MobEffectInstance` (ambient false, visible/showIcon true →
//!     wire flags 14 — `MobEffectInstance.java:52-59`,
//!     `ClientboundUpdateMobEffectPacket` flags bit0 ambient/bit1 visible/
//!     bit2 showIcon/bit3 blend; the blend bit comes from `ServerPlayer.java:
//!     1853` `onEffectAdded` → blend=true — validator U10 F2 fold). :100-107 `onHit`: every impact also
//!     explodes with power 1.0F, `ExplosionInteraction.MOB`, then discards.
//!   - `server/level/ServerLevel.explode` (:1277-1317): `MOB` interaction →
//!     block destruction ONLY with `mob_griefing` true, drop decay per
//!     `mob_explosion_drop_decay` (default true, `GameRules.java:55`) →
//!     `DESTROY_WITH_DECAY`; `ClientboundExplodePacket` to every player
//!     within 64 blocks (center, radius r, block count, knockback,
//!     particles, sound). Entity damage from the explosion applies
//!     regardless of the interaction (damage type `explosion` —
//!     `unz/data/minecraft/damage_type/explosion.json`, scaling always).
//!   - `server/commands/DamageCommand.java`: `/damage <t> <a>` uses
//!     `damageSources().generic()`; `/damage <t> <a> <type> by <e>` builds
//!     `new DamageSource(type, entity)` → the `by` form credits a player
//!     killer (sets `lastHurtByPlayerMemoryTime = 100`); a blocked
//!     `hurtServer` throws `commands.damage.invulnerable`
//!     (`generic` is NOT in `bypasses_invulnerability`, and IS in
//!     `bypasses_armor` — `data/minecraft/tags/damage_type/
//!     bypasses_armor.json` — so the full amount lands).
//!   - Boss-bar name: `WitherBoss` has no custom name → `getName()` =
//!     `type.getDescription()` = `Component.translatable("entity." +
//!     registry id)` = `"entity.minecraft.wither"` (`Entity.java:3255-3263`,
//!     `EntityType.java:251-257,525-527`).
//!
//! # Dedup (existing coverage — NOT repeated here)
//!
//! - `attr_base_matrix.rs:250-253` (+ `attr_base_rows.rs`,
//!   `attributes_matrix.rs`): Wither attributes (300 HP / 0.6 speed /
//!   armor 4 / follow range 40) are already pinned.
//! - `edge_loot2_rows.rs` (`entities/wither` empty pools): the loot-table
//!   FILE is pinned; this slice adds the runtime star drop only.
//! - `edge_persist_stock.rs`: the WITHER-EFFECT damage cadence persistence
//!   witness (cow) — a different surface.
//! - `edge_spawn_summon.rs`: wither_SKELETON only — no Wither-boss summon
//!   coverage existed before this slice.
//!
//! # Limits
//!
//! Single-RNG outcomes are never asserted (head-idle shot timing draws,
//! skull flight variance, the exact boss UUID). The blue-Wither (powered)
//! arrow-immunity branch (`WitherBoss.java:467-472`) IS covered by
//! `edge_tax_boss_wither_combat::sc_wither_powered_ignores_player_arrows`
//! (frozen summons + `out::use_item`/`player_action` firing — the combat
//! slice's pattern); note a wither SKULL is NOT covered by the gate
//! (`AbstractHurtingProjectile extends Projectile`, `:21`).

use super::edge_drops_support::cmd;
use super::edge_spawn_support::{Env, setup, step_until, uuid_string};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, Stack, out};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;

// ---------------------------------------------------------------------------
// Source-derived constants
// ---------------------------------------------------------------------------

/// `WitherBoss.java:87` — `BossEvent.BossBarColor.PURPLE` (ordinal 5,
/// `BossEvent.java` enum order PINK 0 … WHITE 6).
pub(super) const COLOR_PURPLE: i32 = 5;
/// `BossEvent.BossBarOverlay.PROGRESS` (ordinal 0).
pub(super) const OVERLAY_PROGRESS: i32 = 0;
/// ADD flags: darkenScreen true (:88), music/fog false →
/// `ClientboundBossEventPacket.encodeProperties` bit0 = 1.
pub(super) const FLAGS_DARKEN: u8 = 1;
/// `INVULNERABLE_TICKS = 220` (`WitherBoss.java:70`).
pub(super) const INVULN_TICKS: f32 = 220.0;
/// `makeInvulnerable` health = maxHealth/3 = 100.0 (`WitherBoss.java:365`,
/// MAX_HEALTH 300 at :520).
pub(super) const CHARGE_HEALTH: f32 = 100.0;
/// `xpReward = 50` (`WitherBoss.java:92`) → `ExperienceOrb.getExperienceValue`
/// split 37 + 7 + 3 + 3 (`ExperienceOrb.java:357-359`, :210-219).
pub(super) const XP_ORBS: [i32; 4] = [37, 7, 3, 3];

// ---------------------------------------------------------------------------
// Boss-bar observation (area-local decoder)
// ---------------------------------------------------------------------------

/// One decoded `ClientboundBossEventPacket` (harness `Cb::BossEvent`).
/// Wire layout cited to `ClientboundBossEventPacket.java:72-76` (UUID, op
/// varint, op payload) and `:151-180` (ADD: name component, f32 progress,
/// color enum, overlay enum, flags byte). The Wither bar's name is the
/// simple translatable `entity.minecraft.wither` (no composite `extra`).
#[derive(Clone, Debug)]
pub(super) struct BossHit {
    pub tick: u64,
    pub id: [u8; 16],
    /// 0 ADD, 1 REMOVE, 2 UPDATE_PROGRESS, 3 UPDATE_NAME, 4 UPDATE_STYLE,
    /// 5 UPDATE_PROPERTIES (`ClientboundBossEventPacket.OperationType`).
    pub op: i32,
    /// `translate` key of the name component, when present.
    pub name_key: Option<String>,
    pub progress: Option<f32>,
    pub color: Option<i32>,
    pub overlay: Option<i32>,
    pub flags: Option<u8>,
}

pub(super) fn boss_hits(ev: &[Event]) -> Vec<BossHit> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::BossEvent {
                id,
                op,
                name,
                progress,
                color,
                overlay,
                flags,
            } => Some(BossHit {
                tick: e.tick,
                id: *id,
                op: *op,
                name_key: name
                    .as_ref()
                    .and_then(|t| t.translate_key().map(str::to_string)),
                progress: *progress,
                color: *color,
                overlay: *overlay,
                flags: *flags,
            }),
            _ => None,
        })
        .collect()
}

/// The single ADD hit in `ev` (exactly one expected); every bar packet must
/// share the same UUID.
pub(super) fn single_add(ev: &[Event]) -> (u64, BossHit) {
    let hits = boss_hits(ev);
    let adds: Vec<&BossHit> = hits.iter().filter(|h| h.op == 0).collect();
    assert_eq!(
        adds.len(),
        1,
        "PRECONDITION: exactly one boss-bar ADD in the window:\n{}",
        fmt_events(ev)
    );
    for h in &hits {
        assert_eq!(
            h.id, adds[0].id,
            "all boss-bar packets must share the Wither bar UUID"
        );
    }
    let a = adds[0].clone();
    (a.tick, a)
}

// ---------------------------------------------------------------------------
// Wither fixture
// ---------------------------------------------------------------------------

/// A spawned Wither as observed by the client.
#[derive(Clone, Debug)]
pub(super) struct WitherInfo {
    pub tick: u64,
    pub id: i32,
    pub uuid: [u8; 16],
    pub pos: [f64; 3],
}

/// Every AddEntity of `kind` in `ev`, in arrival order.
pub(super) fn added(ev: &[Event], kind: &str) -> Vec<(u64, i32, [u8; 16], [f64; 3])> {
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

/// The selector naming exactly one Wither (for `/damage`, `/effect`).
pub(super) fn wither_sel() -> String {
    "@e[type=minecraft:wither,limit=1]".to_string()
}

/// Joins the operator and applies `env` through the shared `setup`, then
/// pins the difficulty to NORMAL on STOCK. The ritual spawn requires
/// difficulty != PEACEFUL (`WitherSkullBlock.java:55`), the WITHER effect
/// durations asserted in the volley scenario are NORMAL's (10 s = 200
/// ticks, `WitherSkull.java:85-89`), and `checkDespawn` discards the
/// notInPeaceful Wither on peaceful (`WitherBoss.java:506-512`,
/// `EntityTypes.java:344`). On SmolMC the difficulty step is a NO-OP: the
/// world runs `DEFAULT_DIFFICULTY` = 1 easy (gamerules.rs:186). U10 note:
/// the 8 summon-based rows now EXECUTE (the Wither is rostered) and their
/// reds come from absent production mechanics, not from this fixture; the
/// volley row's NORMAL-only effect duration (200 t) would additionally
/// diverge on easy (vanilla applies NO wither effect on EASY,
/// `WitherSkull.java:82-94`) — moot because the row fails at the absent
/// volley AI first (recorded in the area doc).
pub(super) async fn wither_setup(b: &Backend, env: Env) -> Client {
    let c = setup(b, env).await;
    if let Backend::Stock(s) = b {
        s.difficulty("normal").await;
        b.quiet().await;
    }
    c
}

/// `/summon minecraft:wither [pos] [nbt]` + AddEntity wait. U10: the
/// summon SUCCEEDS on SmolMC (WitherBoss is rostered — mobs.rs:145/:191;
/// handlers.rs:1482 `summon` → `WorldOp::SpawnMob`). `nbt` (e.g.
/// `{NoAI:1b,NoGravity:1b}`) is appended verbatim — `SummonCommand` applies
/// it to the spawned entity (`Mob.java:438-439` writes/reads the `NoAI`
/// tag; `NoGravity` is the standard entity tag); SmolMC parses both
/// (`commands/handlers.rs` no_ai/no_gravity NBT readers :927/:935, wired at
/// `summon` :1524-1525).
pub(super) async fn summon_wither_n(
    b: &Backend,
    c: &Client,
    pos: [f64; 3],
    nbt: &str,
) -> WitherInfo {
    let mark = c.mark();
    cmd(
        b,
        c,
        &format!(
            "summon minecraft:wither {} {} {}{}",
            pos[0],
            pos[1],
            pos[2],
            if nbt.is_empty() {
                String::new()
            } else {
                format!(" {nbt}")
            }
        ),
        "commands.summon.success",
    )
    .await;
    let want = vanilla::entity_type("wither");
    step_until(b, c, mark, 20, "wither AddEntity", |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind: k, .. } if k == want))
    })
    .await;
    let ev = c.events_since(mark);
    let (t, id, uuid, p) = added(&ev, "wither")
        .into_iter()
        .next()
        .expect("summon: wither AddEntity");
    WitherInfo {
        tick: t,
        id,
        uuid,
        pos: p,
    }
}

/// The charge-phase progress of charge tick k (1..=220): exactly the Java
/// expression `1.0F - (float) i / 220.0F` with `i = 220 - k`
/// (`WitherBoss.java:258-259`). IEEE-754 single operations on the same
/// values — bit-equal, no tolerance.
pub(super) fn charge_progress(k: u64) -> f32 {
    1.0f32 - ((220.0f32 - k as f32) / 220.0f32)
}

/// The ritual fixture via the PLACEMENT path (validator E1 refutation,
/// verified from source): the soul-sand T-base is pre-placed with
/// `setblock` (the base needs no `setPlacedBy`), 3 wither skulls are
/// equipped, and the three skulls are placed with `use_item_on` on the TOP
/// faces of the base columns — `ServerboundUseItemOnPacket` →
/// `BlockItem.useOn` → `place` → `setPlacedBy` (`BlockItem.java:45,57,85`;
/// `Items.WITHER_SKELETON_SKULL` is a `StandingAndWallBlockItem`,
/// `Items.java:1693-1695`) → `WitherSkullBlock.checkSpawn` (:39,51-84)
/// fires on the THIRD skull and spawns the charged Wither
/// (`makeInvulnerable()` :68). Geometry (player at HOME `(0.5, 64, 0.5)`,
/// farthest click ≤ 3.7 blocks — inside the interaction reach): the classic
/// floating-arm shape — pedestal soul sand `(3,64,0)` on the ground, arm
/// row `(2,65,0) (3,65,0) (4,65,0)` floating on the pedestal, skulls
/// placed on the arm tops (pattern rows `"^^^"` at y=66, `"###"` at y=65,
/// `"~#~"` at y=64 with AIR flanks `(2,64,0)/(4,64,0)` and the pedestal
/// centre `(3,64,0)` — the `~` predicate is strict `isAir`,
/// `WitherSkullBlock.java:84`, so a ground-level arm row CANNOT match).
/// Face 1 = UP, cursor `[0.5, 1.0, 0.5]` = the face centre in
/// block-local coordinates (the `survival/beds.rs:17-23` pattern). The
/// Wither's spawn position is read from the AddEntity (the pattern anchor
/// arithmetic is not asserted).
///
/// Tick model for the charge ramp: the placement handler runs between
/// ticks (packet handling, like commands — `MinecraftServer.java:929-930`
/// drain), so the wither exists before tick P starts: the ChunkMap
/// tracking pass (`ServerLevel.java:386-387`, BEFORE the entity phase
/// :406) pairs it → AddEntity + `startSeenByPlayer` → boss ADD carrying
/// `makeInvulnerable`'s 0.0; the SAME tick's entity phase runs the first
/// `customServerAiStep` → UPDATE_PROGRESS(1/220). Charge tick k carries
/// k/220 at tick P+k (the entity phase skips the spawn tick: `entityTickList`
/// membership lands via `onTickingStart` at `ServerLevel.java:2052-2055`,
/// flushed by `entityManager.tick` (:443, AFTER the entity phase :406)).
///
/// Returns the observed Wither and the event-window mark taken before the
/// first `setblock`.
pub(super) async fn ritual_wither_placed(b: &Backend, c: &Client) -> (WitherInfo, usize) {
    use super::edge_drops_support::inventory;
    use super::edge_spawn_support::OP;
    let base: [[i32; 3]; 4] = [[3, 64, 0], [2, 65, 0], [3, 65, 0], [4, 65, 0]];
    let mark = c.mark();
    for pos in base {
        cmd(
            b,
            c,
            &format!(
                "setblock {} {} {} minecraft:soul_sand",
                pos[0], pos[1], pos[2]
            ),
            "commands.setblock.success",
        )
        .await;
    }
    // Equip 3 skulls in hotbar slot 0 (held slot defaults to 0).
    inventory(b, c, OP, &[(0, "wither_skeleton_skull", 3)]).await;
    // Place the three skulls on the base columns; the third triggers
    // checkSpawn synchronously in its setPlacedBy.
    let clicked: [[i32; 3]; 3] = [[2, 65, 0], [3, 65, 0], [4, 65, 0]];
    for (i, pos) in clicked.iter().enumerate() {
        c.send(crate::vanilla_likeness::harness::packets::out::use_item_on(
            0,
            *pos,
            1,
            [0.5, 1.0, 0.5],
            false,
            (i + 1) as i32,
        ));
    }
    let want = vanilla::entity_type("wither");
    step_until(
        b,
        c,
        mark,
        20,
        "ritual wither AddEntity (placement)",
        |ev| {
            ev.iter()
                .any(|e| matches!(e.pkt, Cb::AddEntity { kind: k, .. } if k == want))
        },
    )
    .await;
    let ev = c.events_since(mark);
    let (t, id, uuid, p) = added(&ev, "wither")
        .into_iter()
        .next()
        .expect("ritual: wither AddEntity");
    (
        WitherInfo {
            tick: t,
            id,
            uuid,
            pos: p,
        },
        mark,
    )
}

/// Kills the Wither through a generic_kill-equivalent path (no player
/// credit — the loot row's leg-2 contract). Stock: the console `kill
/// <uuid>` (full damage path; `generic_kill` bypasses any invulnerability).
/// SmolMC (U10 fixture adaptation — there is no console): the client
/// `/kill @e[type=minecraft:wither,limit=1]` — the same `KillCommand`
/// surface. `WorldOp::KillMobs` → `kill_mobs_of_kind` →
/// `hurt_mob(id, f32::MAX, false, now, None, ...)` (mobs.rs:1839-1855):
/// no attribution = no player credit = no XP orbs (vanilla generic_kill
/// semantics). LIMITS: the selector's `limit`/`sort` are NOT honoured for
/// mob targets (the fallback matches the KIND — combat.rs:29-46 /
/// mobs.rs:1840-1847), so this kills EVERY living Wither, not one by UUID;
/// the success reply falls back to the player count when only mobs matched
/// (handlers.rs:672-676): with no player target the reply is
/// `commands.kill.success.multiple` even for one Wither (vanilla counts
/// mobs and replies .single) — a fixture-side observation, recorded for
/// the suite owner.
pub(super) async fn kill_wither(b: &Backend, c: &Client, uuid: [u8; 16]) {
    let u = uuid_string(uuid);
    match b {
        Backend::Stock(s) => {
            s.run(&format!("kill {u}"), "Killed").await;
        }
        Backend::SmolMc(_) => {
            cmd(
                b,
                c,
                "kill @e[type=minecraft:wither,limit=1]",
                "commands.kill.success.multiple",
            )
            .await;
        }
    }
}

/// The SETUP mask of the 3 ritual-based rows (U10 re-mask, U2 ruling).
/// The ritual spawn surface is ABSENT on SmolMC: there is no
/// `WitherSkullBlock.checkSpawn` equivalent (unz
/// `world/level/block/WitherSkullBlock.java:39,51-84`; `makeInvulnerable`
/// 's ONLY production caller is :68) — the ritual's `setblock`/
/// `use_item_on` placements ACK but never materialize the skull blocks
/// (BlockUpdate state 0 = air; the W2 defect, area doc) and never spawn
/// the charged Wither, so the rows NEVER EXECUTE their assertions — mask
/// territory (never execute on an absent surface). Stock: no-op, the rows
/// run the vanilla contract.
pub(super) fn require_ritual_surface(b: &Backend, what: &str) {
    if !b.is_stock() {
        panic!(
            "SETUP MASK (ENT-edge_wither-01, ritual-fixture-dependent): \
             edge_tax_boss_wither {what} — the three-skull ritual surface is \
             ABSENT on SmolMC: no WitherSkullBlock.checkSpawn equivalent (the \
             setblock/use_item_on placements ACK without materializing the \
             skull blocks — BlockUpdate state 0 air — and no charged Wither \
             ever spawns; makeInvulnerable's only production caller is \
             WitherSkullBlock.java:68). The row never executes (U2 ruling: \
             setup-blocked on an absent surface = mask); the vanilla contract \
             asserted below is stock-witnessed only"
        );
    }
}

/// `/damage <wither> <amount> minecraft:generic by @s` — player-credited
/// damage (sets `lastHurtByPlayerMemoryTime = 100`); requires the success
/// reply. For a charge-phase Wither this must FAIL with
/// `commands.damage.invulnerable` instead (callers pass that key).
pub(super) async fn damage_wither_by_player(b: &Backend, c: &Client, amount: f32, key: &str) {
    cmd(
        b,
        c,
        &format!("damage {} {} minecraft:generic by @s", wither_sel(), amount),
        key,
    )
    .await;
}

/// Like [`cmd`], but the expected key may arrive EITHER as a translatable
/// (`translate_key() == key`, the success-reply form) OR as a bare string
/// component (`plain() == key`). The bare-string form is a harness-level
/// OBSERVATION of the stock failure replies: `EffectCommands.java:29`
/// `ERROR_GIVE_FAILED` is a `SimpleCommandExceptionType`, and the observed
/// `commands.effect.give.failed` reply decodes with `translate_key() ==
/// None` and `plain()` equal to the key (gate-3 evidence), while success
/// replies decode as translatable compounds.
pub(super) async fn cmd_reply_either(b: &Backend, c: &Client, command: &str, key: &str) {
    let mark = c.mark();
    c.send(out::chat_command(command));
    match b {
        Backend::SmolMc(s) => {
            s.settle().await;
            s.until(c, 10, &format!("reply to `/{command}`"), |st| {
                st.events[mark..].iter().any(|e| {
                    matches!(&e.pkt, Cb::SystemChat { text, overlay: false }
                        if text.translate_key().is_some() || !text.plain().is_empty())
                })
            })
            .await;
        }
        Backend::Stock(s) => {
            for _ in 0..60 {
                s.quiet().await;
                let hit = c.events_since(mark).iter().any(|e| {
                    matches!(&e.pkt, Cb::SystemChat { text, overlay: false }
                        if text.translate_key().map(|k| k == key).unwrap_or(false)
                            || text.plain() == key)
                });
                if hit {
                    break;
                }
            }
        }
    }
    let ev = c.events_since(mark);
    let ok = ev.iter().any(|e| {
        matches!(&e.pkt, Cb::SystemChat { text, overlay: false }
            if text.translate_key().map(|k| k == key).unwrap_or(false)
                || text.plain() == key)
    });
    assert!(
        ok,
        "SETUP `/{command}`: vanilla replies `{key}` (translatable OR bare \
         string), no matching reply found:\n{}",
        fmt_events(&ev)
    );
}

// ---------------------------------------------------------------------------
// Other observation helpers
// ---------------------------------------------------------------------------

/// `(tick, source_type, cause, direct)` of every DamageEvent for `victim`.
pub(super) fn damage_events(ev: &[Event], victim: i32) -> Vec<(u64, i32, i32, i32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::DamageEvent {
                id,
                source_type,
                cause,
                direct,
                ..
            } if *id == victim => Some((e.tick, *source_type, *cause, *direct)),
            _ => None,
        })
        .collect()
}

/// `(tick, center, radius)` of every Explode packet.
pub(super) fn explodes(ev: &[Event]) -> Vec<(u64, [f64; 3], f32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Explode { center, radius, .. } => Some((e.tick, *center, *radius)),
            _ => None,
        })
        .collect()
}

/// `(tick, amplifier, duration, flags)` of every UpdateMobEffect for
/// `entity`/`effect`.
pub(super) fn effect_updates(ev: &[Event], entity: i32, effect: i32) -> Vec<(u64, i32, i32, u8)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::UpdateMobEffect {
                id,
                effect: f,
                amplifier,
                duration,
                flags,
            } if *id == entity && *f == effect => Some((e.tick, *amplifier, *duration, *flags)),
            _ => None,
        })
        .collect()
}

/// Ticks of every RemoveMobEffect for `entity`/`effect`.
pub(super) fn effect_removals(ev: &[Event], entity: i32, effect: i32) -> Vec<u64> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::RemoveMobEffect { id, effect: f } if *id == entity && *f == effect => Some(e.tick),
            _ => None,
        })
        .collect()
}

/// `(tick, index, value)` of every INT entity-data entry for `id`.
pub(super) fn entity_data_ints(ev: &[Event], id: i32) -> Vec<(u64, u8, i32)> {
    let mut out = Vec::new();
    for e in ev {
        if let Cb::EntityData { id: d, values } = &e.pkt {
            if *d == id {
                for (idx, v) in values {
                    if let MetaValue::Int(i) = v {
                        out.push((e.tick, *idx, *i));
                    }
                }
            }
        }
    }
    out
}

/// ItemStack meta entries for `id` (all of them, with ticks).
pub(super) fn item_stacks(ev: &[Event], id: i32) -> Vec<(u64, Stack)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id: d, values } if *d == id => Some(
                values
                    .iter()
                    .filter_map(|(_, v)| match v {
                        MetaValue::Stack(s) => Some((e.tick, s.clone())),
                        _ => None,
                    })
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        })
        .flatten()
        .collect()
}

/// The protocol damage-type id of `minecraft:<name>` from the client's
/// synced registry (same pattern as `combat/edge_proj_support.rs`
/// `damage_type` — area-local copy; shared files are never touched).
pub(super) fn damage_type_id(c: &Client, name: &str) -> i32 {
    c.st()
        .registry_index("minecraft:damage_type", &format!("minecraft:{name}"))
        .unwrap_or_else(|| panic!("damage_type registry lacks minecraft:{name}"))
}

/// Reconstructed position of the Wither at `tick`: the AddEntity position
/// replayed against the observed position packets in tick/event order —
/// `MoveEntity` Some(delta) adds `delta/4096` (`VecDeltaCodec.java:12,20-22`
/// `TRUNCATION_STEPS = 4096`, `Math.round(input * 4096)`; per-packet
/// rounding ≤ 1/8192), and `EntityPositionSync` RESETS to the absolute
/// position. Both forms are real for the Wither: `createMovePacket`
/// (`ServerEntity.java:265-281`) falls back to
/// `ClientboundEntityPositionSyncPacket` whenever `tryEncode` returns null
/// (oversized/full-precision deltas), and `dontTrackDeltas()`
/// (`EntityTypes.java:344` → `ChunkMap.java:1288` → `ServerEntity.java:89`)
/// only gates the motion-packet block (`ServerEntity.java:197-208`), not
/// the position packets — gate-3 C4 logs show delta packets for the Wither,
/// so BOTH paths are handled (validator P1).
pub(super) fn wither_pos_at(ev: &[Event], w: &WitherInfo, tick: u64) -> [f64; 3] {
    let mut p = w.pos;
    for e in ev {
        if e.tick > tick {
            continue;
        }
        match &e.pkt {
            Cb::MoveEntity {
                id, delta: Some(d), ..
            } if *id == w.id => {
                p[0] += d[0] as f64 / 4096.0;
                p[1] += d[1] as f64 / 4096.0;
                p[2] += d[2] as f64 / 4096.0;
            }
            Cb::EntityPositionSync { id, pos, .. } if *id == w.id => {
                p = *pos;
            }
            _ => {}
        }
    }
    p
}

/// The nine head positions (rotation-agnostic: 8 directions on the side
/// ring at radius 1.3, y+2.2, plus the centre head at y+3.0) around `p`
/// (`WitherBoss.java:383-409`; the 8-point ring covers any yBodyRot within
/// ~0.51 blocks, far inside the caller's tolerance).
pub(super) fn head_candidates(p: [f64; 3]) -> [(f64, f64, f64); 9] {
    let r = 1.3 * std::f64::consts::FRAC_1_SQRT_2;
    [
        (p[0], p[1] + 3.0, p[2]),
        (p[0] - 1.3, p[1] + 2.2, p[2]),
        (p[0] + 1.3, p[1] + 2.2, p[2]),
        (p[0], p[1] + 2.2, p[2] - 1.3),
        (p[0], p[1] + 2.2, p[2] + 1.3),
        (p[0] - r, p[1] + 2.2, p[2] - r),
        (p[0] + r, p[1] + 2.2, p[2] - r),
        (p[0] - r, p[1] + 2.2, p[2] + r),
        (p[0] + r, p[1] + 2.2, p[2] + r),
    ]
}

/// Summon without NBT (the common case).
pub(super) async fn summon_wither(b: &Backend, c: &Client, pos: [f64; 3]) -> WitherInfo {
    summon_wither_n(b, c, pos, "").await
}

/// Aim (yaw, pitch) in degrees from `from` (eye position) to `to`, in the
/// client's yaw/pitch convention (`out::use_item`'s float fields): the
/// movement direction is (-sin(yaw), ., cos(yaw)); pitch negative = up.
pub(super) fn aim_deg(from: [f64; 3], to: [f64; 3]) -> (f32, f32) {
    let dx = to[0] - from[0];
    let dz = to[2] - from[2];
    let dy = to[1] - from[1];
    let yaw = (-dx).atan2(dz).to_degrees();
    let pitch = (-dy).atan2((dx * dx + dz * dz).sqrt()).to_degrees();
    (yaw as f32, pitch as f32)
}
