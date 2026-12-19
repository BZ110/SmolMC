//! `entities::edge_raid_support` — shared fixtures, observation helpers and
//! the source-derived expectation tables for the `edge_raid_*` slice: the
//! raid family (Bad Omen → Raid Omen → `createOrExtendRaid` → wave machine →
//! boss bar → victory/loss → HERO OF THE VILLAGE, the ominous bottle and the
//! raid persistence surface). Status: **Awaiting validation**.
//!
//! # Why most SmolMC runs of this slice are designed reds
//!
//! SmolMC has NO raid production code: the `raids` gamerule exists
//! (`gamerules.rs` `Raids = b("raids", true)`), the omen effects exist as
//! effect-state names (`effects.rs` `BadOmen`/`RaidOmen`, registry lists in
//! `commands/registries.rs`), `ominous_bottle` exists in the item registry
//! lists and the `ominous_bottle_amplifier` component name exists in
//! `protocol-777/src/components.rs`, and the boss-bar wire encoders exist
//! (`protocol-777/src/ui.rs` `boss_event_*`) — but they are only driven by
//! the explicit `/bossbar` command (world slice territory). There is no
//! `Raid`/`Raids` module, no illager/villager `MobKind`
//! (`replication/mobs.rs:44-99` — 21-kind roster, no illager/villager
//! kinds),
//! no POI/village system and no consumable item-use path (`replication/
//! combat.rs` `Action::Use` handles buckets/armor only). Every raid scenario
//! therefore fails on SmolMC at its first unsupported precondition; the
//! STOCK witnesses carry the contract (the established edge_breed2 /
//! edge_sounds pattern). `/raid` itself is NOT COVERABLE on either backend:
//! `commands/Commands.java:283-285` registers `RaidCommand` only under
//! `SharedConstants.DEBUG_DEV_COMMANDS || SharedConstants.IS_RUNNING_IN_IDE`
//! (both off on a dedicated server; `SharedConstants.java:103`).
//!
//! # Expectation sources (only `unz/`; line numbers from this build)
//!
//! - `world/entity/raid/Raids.java` `createOrExtendRaid` (:116-163):
//!   spectator → null; `GameRules.RAIDS` false → null; environment
//!   attribute `gameplay/can_start_raid` false → null (default true,
//!   `world/attribute/EnvironmentAttributes.java:49`); else village POIs
//!   (`PoiTypeTags.VILLAGE`, `IS_OCCUPIED`) within 64 of the omen position;
//!   center = `BlockPos.containing(mean(POI positions))` when any, else the
//!   omen position; `getOrCreateRaid` = `level.getRaidAt(center)` (an ACTIVE
//!   raid whose center is within `VALID_RAID_RADIUS_SQR` = 9216,
//!   `Raid.java:119-121`, `ServerLevel.java:1620-1622`) or a new
//!   `Raid(center, difficulty)`; a not-started, unlisted raid is listed with
//!   `getUniqueId()` = `++nextId` (nextId starts at 1, :47/:175-177, so the
//!   first raid id is 2); `absorbRaidOmen` runs while `!started ||
//!   raidOmenLevel < maxRaidOmenLevel` (5, :251-253).
//! - `world/entity/raid/Raids.java` `tick` (:87-110): every level tick,
//!   `gamerule raids false` → `raid.stop()`; stopped raids leave the map.
//!   Called from `ServerLevel.tick` ("raid" profiler phase, :381-384) BEFORE
//!   the entity phase (:406+), so a raid created during an entity tick has
//!   its first `Raid.tick` on the NEXT server tick.
//! - `world/entity/raid/Raid.java` constructor (:141-150): boss bar
//!   `ServerBossEvent(insecureUUID, translatable("event.minecraft.raid"),
//!   BossBarColor.RED, BossBarOverlay.NOTCHED_10)`, `raidCooldownTicks =
//!   300`, progress 0.0F, status ONGOING, active true, `numGroups =
//!   getNumGroups(difficulty)` (:835-856: PEACEFUL 0, EASY 3, NORMAL 5,
//!   HARD 7 — fixed at construction).
//! - `Raid.tick` ONGOING branch (:286-425): peaceful → `stop()`; chunk
//!   unload pauses (`active = hasChunkAt(center)` + `setVisible`); village
//!   loss re-centers to the nearest village section (cube radius 2) and then
//!   `groupsSpawned > 0` → LOSS else `stop()`; `ticksActive >= 48000` →
//!   `stop()`; between waves (`raidersAlive == 0 && hasMoreWaves()`):
//!   cooldown > 0 → spawn-position search every 5th tick, `updatePlayers`
//!   at cooldown 300 or `% 20 == 0` (raid ticks 1, 21, …, 281), decrement,
//!   `setProgress(clamp((300 - cooldown)/300))` → raid tick k carries
//!   progress k/300 (k = 1..300, f32); cooldown == 0 && groupsSpawned > 0 →
//!   reset to 300 + base name + return; every `ticksActive % 20 == 0`:
//!   `updatePlayers` + `updateRaiders` + name: alive ≤ 2 →
//!   `translatable("event.minecraft.raid.raiders_remaining", alive)` else
//!   base; spawn loop `shouldSpawnGroup()` (:658-660: cooldown == 0 &&
//!   (groupsSpawned < numGroups || bonus) && alive == 0) → `spawnGroup` +
//!   one `RAID_HORN` sound per group; the countdown branch does NOT return,
//!   so a wave spawns ON the tick its cooldown hits 0: wave 1 lands at
//!   ADD_tick+299 (raid tick 300), and after a reset at R (first raid tick
//!   with zero raiders alive and `groupsSpawned > 0` — the else-if at
//!   :346-349, guarded by `groupsSpawned > 0` so wave 1 can pass) the next
//!   wave lands at R+300 = (last-death tick)+301. Victory (:399-425):
//!   `isStarted && !hasMoreWaves && alive == 0` → `postRaidTicks` increments
//!   while < 40, else VICTORY + every hero (LivingEntity, non-spectator) gets
//!   `HERO_OF_THE_VILLAGE` 48000 ticks amplifier `raidOmenLevel - 1`
//!   (ambient false, visible false, showIcon true) + ServerPlayer `RAID_WIN`
//!   stat/trigger. Celebration (:428-444): `celebrationTicks` ≥ 600 →
//!   `stop()`; every 20th: `updatePlayers` + visible + victory: progress
//!   0.0F + name `event.minecraft.raid.victory.full`; loss: name
//!   `event.minecraft.raid.defeat.full` (names/progress broadcast only on
//!   change — `ServerBossEvent.setProgress/setName`).
//! - `Raid.spawnGroup` (:552-616) + `RaiderType` (:1044-1068): spawn order
//!   VINDICATOR, EVOKER, PILLAGER, WITCH, RAVAGER; per wave w and type:
//!   `spawnsPerWaveBeforeBonus[w]` (bonus wave indexes `[numGroups]`) +
//!   `getPotentialBonusSpawns` (:797-829): VINDICATOR/PILLAGER easy
//!   `nextInt(2)`→(>0 ? `nextInt(b+1)` : 0) ⇒ {0,1}, normal 1 ⇒ {0,1}, hard
//!   2 ⇒ {0,1,2}; EVOKER 0; WITCH easy || w ≤ 2 || w == 4 ⇒ 0 else
//!   `nextInt(2)` ⇒ {0,1}; RAVAGER (!easy && bonus) ⇒ `nextInt(2)` ⇒ {0,1}
//!   else 0. Leader: first `canBeLeader()` raider (Ravager/Witch false —
//!   `Ravager.java:365-367`, `Witch.java:255-257`; `PatrollingMonster.java:62-64`
//!   default true) → `setPatrolLeader(true)` + `setLeader` (:775-779): HEAD =
//!   ominous banner instance (`getBannerComponentPatch` :689-698 — white
//!   `Items.BANNER` with 8 patterns, item id `banner`) + drop chance 2.0.
//!   Ravager riders (:581-599): each RAVAGER of group 5 (== numGroups
//!   NORMAL) gets a PILLAGER rider; groups ≥ 7 (numGroups HARD): first
//!   RAVAGER an EVOKER, later ones a VINDICATOR; riders join the raid
//!   (counted, health added). Base health: pillager/vindicator/evoker 24.0
//!   (`Pillager.java:85-87`, `Vindicator.java:93-95`, `Evoker.java:76-78`),
//!   witch 26.0 (`Witch.java:108-110`), ravager 100.0 (`Ravager.java:109-111`);
//!   no difficulty health scaling exists in the spawn path.
//! - `Raid.joinRaid`/`addWaveMob` (:618-635, :743-773): join sets raid/wave/
//!   canJoin/ticksOutsideRaid; `!exists && pos != null` positions,
//!   `finalizeSpawn(EVENT)`, `applyRaidBuffs`, `addFreshEntityWithPassengers`;
//!   `addWaveMob(updateHealth = true)` adds `getHealth()` to `totalHealth`
//!   and calls `updateBossbar` (progress = livingHealth/totalHealth clamped,
//!   :637-639). `Raider.aiStep` (`Raider.java:89-117`): a canJoinRaid raider
//!   without a raid joins the raid at its block position when
//!   `gameTime % 20 == 0` and `Raids.canJoinRaid` (alive && canJoinRaid &&
//!   noActionTime ≤ 2400 — `Raids.java:112-114`); summoned raiders get
//!   `canJoinRaid = true` (`Raider.finalizeSpawn` :294-297, non-witch or
//!   non-natural). `Raider.die` (:125-146): patrol leader → removeLeader;
//!   PLAYER killer → `addHeroOfTheVillage(killer)`; `removeFromRaid(false)`.
//!   `Raider.hurtServer` (:285-291) refreshes the bar on damage.
//! - `world/effect/BadOmenMobEffect.java` (:15-35): every tick, a
//!   ServerPlayer (non-spectator, difficulty ≠ PEACEFUL) standing in a
//!   village (`ServerLevel.isVillage` = `sectionsToVillage ≤ 1`,
//!   `ServerLevel.java:1600-1610`, POI-based — `PoiManager.isVillageCenter`
//!   :195-203: a section with an OCCUPIED `PoiTypeTags.VILLAGE` POI; the bed
//!   HEAD part registers the HOME POI — `PoiTypes.java:45-50,108` — and the
//!   `village` tag includes `minecraft:home` — `data/minecraft/tags/
//!   point_of_interest_type/village.json`) with no raid or omen level < 5:
//!   `addEffect(RAID_OMEN, 600, sameAmplifier)` + `setRaidOmenPosition` +
//!   return false. The `iterator.remove()` that follows (`tickEffects`
//!   :883-885) then throws a ConcurrentModificationException — the
//!   addEffect put modified the keySet mid-iteration — and the `catch` at
//!   :891-892 swallows it, so Bad Omen SURVIVES that tick with no REMOVE
//!   packet; the NEXT tick's second conversion hits the existing (already
//!   ticked-down) Raid Omen through `MobEffectInstance.update` :125-128 →
//!   UPDATE packet, after which the removal finally succeeds →
//!   `onEffectsRemoved` → REMOVE packet (`ServerPlayer` :1869-1878). Full
//!   contract in `edge_raid_omen`.
//! - `world/effect/RaidOmenMobEffect.java` (:15-35): ticks only at remaining
//!   duration 1; with an omen position → `createOrExtendRaid(player, pos)` +
//!   clear position + effect ends; without one → the effect just expires and
//!   NO raid is created.
//! - `world/item/component/OminousBottleAmplifier.java`: value 0..4
//!   (`ExtraCodecs.intRange(0, 4)`), `EFFECT_DURATION = 120000`,
//!   `onConsume` → `BAD_OMEN` 120000 ticks amplifier=value (ambient false,
//!   visible false, showIcon true). `Items.java:1968`: default component
//!   `OminousBottleAmplifier(0)`. `Consumables.java:18`:
//!   `defaultDrink()` (1.6 s = 32 ticks, DRINK, GENERIC_DRINK —
//!   `Consumables.java:36-38`) + `soundAfterConsume(OMINOUS_BOTTLE_DISPOSE
//!   = "item.ominous_bottle.dispose")` = a `PlaySoundConsumeEffect`
//!   (`consume_effects/PlaySoundConsumeEffect.java` :27-30: player sound
//!   source, volume 1.0, pitch 1.0, at `user.blockPosition()` — and
//!   `Level.playSound(BlockPos)` :364-366 adds +0.5 on every axis before
//!   the wire encoding). Completion order within one tick
//!   (`ServerPlayer.completeUsingItem` :1774-1780 sends EntityEvent 9
//!   FIRST, then `Consumable.onConsume` :59-80: omen effect (+ its
//!   soundOnAdded — `MobEffect.onEffectAdded` :102-106 plays the effect's
//!   application sound at the EXACT entity position via `Entity.playSound`
//!   :1604-1608), dispose sound, game event, `stack.consume(1)` — survival
//!   loses the bottle, creative keeps it — `ItemStack.consume` :1177-1182).
//!   OBSERVED DIVERGENCE: the source also derives an `entity.generic.drink`
//!   sound during use and at completion (`ItemStack.onUseTick` :1192-1197 +
//!   `Consumable.onConsume` :62 → `emitParticlesAndSounds` :96-119 — vol
//!   0.5, pitch [0.9, 1.0)), but the running reference server sent ZERO
//!   drink-sound packets in 3/3 observed completions (full windows) — the
//!   witnesses assert the running server (see `edge_raid_bottle`).
//! - `ClientboundUpdateMobEffectPacket` wire: entity, effect holder,
//!   amplifier, duration, flags byte (bit0 ambient, bit1 visible,
//!   bit2 showIcon, bit3 blend — `ServerPlayer.onEffectAdded` blend=true,
//!   `onEffectUpdated` blend=false). BAD_OMEN from a bottle
//!   (`OminousBottleAmplifier.onConsume`: the 6-arg constructor
//!   `(false, false, true)`): flags 4|8 = 12; converted RAID_OMEN (the
//!   3-arg constructor delegates to `(false, true)` → visible=true,
//!   showIcon=visible=true — `MobEffectInstance.java:53-59`): flags
//!   2|4|8 = 14; HERO_OF_THE_VILLAGE on victory (6-arg `(false, false,
//!   true)`): flags 4|8 = 12; `/effect give` (5-arg with particles=true):
//!   flags 14 (the survival area's contract).
//! - `ClientboundBossEventPacket` wire (`network/protocol/game/
//!   ClientboundBossEventPacket.java`): UUID, op varint (0 ADD name+progress+
//!   color+overlay+flags / 1 REMOVE / 2 progress f32 / 3 name / 4 style /
//!   5 properties); `BossEvent.java` enums: colors PINK 0, BLUE 1, RED 2,
//!   GREEN 3, YELLOW 4, PURPLE 5, WHITE 6; overlays PROGRESS 0, NOTCHED_6 1,
//!   NOTCHED_10 2, NOTCHED_12 3, NOTCHED_20 4.
//! - `Raid.playSound` (:530-550): `RAID_HORN` = "event.raid.horn"
//!   (`SoundEvents.java:1337`), `SoundSource.NEUTRAL` (6), position 13
//!   blocks from each player toward the spawn center (wire `(int)(coord*8)`
//!   truncation ⇒ ≤ 1/8 block per axis), y = player y, volume 64.0F,
//!   pitch 1.0F, seeded (the seed is random — never asserted).
//! - Persistence: `Raider.addAdditionalSaveData`/`readAdditionalSaveData`
//!   (`Raider.java:200-238`): `Wave`, `CanJoinRaid`, `RaidId`; on load the
//!   raider re-joins via `addWaveMob(..., false)` (health NOT re-added —
//!   `totalHealth` comes from the raid codec). `Raids` is SavedData
//!   (`RAID_FILE_ID "raids"`, `Raids.java:35-45`) with the `Raid.MAP_CODEC`
//!   fields (:73-98: started, active, ticks_active, raid_omen_level,
//!   groups_spawned, cooldown_ticks, post_raid_ticks, total_health,
//!   group_count, status, center, heroes_of_the_village). A reloaded raid
//!   builds a NEW `ServerBossEvent` (private constructor :152-167 — progress
//!   stays the `BossEvent` default 1.0F until `updateBossbar` changes it), so
//!   the post-restart ADD carries progress = livingHealth/totalHealth (1.0
//!   for undamaged full-health raiders), unlike a fresh raid's 0.0.
//!
//! # Village fixture geometry (stock-proven by `world::edge_wres_misc_raids`)
//!
//! Bed foot `(3, 64, 3)` + head `(3, 64, 4)` (facing south); the HEAD is the
//! HOME POI. Adult villager at `(5.5, 64, 4.5)` claims the bed through the
//! `AcquirePoi` core behavior (SCAN_RANGE 48, jitter ≤ 20 ticks —
//! `AcquirePoi.java:30,57-58`) and broadcasts EntityEvent 14 on acquisition;
//! the fixture waits for that event before the omen step. The player stands
//! at `HOME` `(0.5, 64, 0.5)` — the same 16³ section as the bed, so
//! `isVillage(playerPos)` holds. After the claim the fixture walls the
//! villager in (stone ring x∈{4..6}, z∈{3..5}, y∈{64,65} minus the villager
//! cell) so no later scenario step can be disturbed by raider-villager
//! combat; raider exposure per wave is short by design (each wave is cleared
//! within ~15 ticks of its spawn, and the 300-tick countdowns run with zero
//! raiders alive), so the wall is belt-and-braces rather than a correctness
//! requirement. `Villager.die` releases all POI tickets
//! (`Villager.java:625-634`), which would destroy the village mid-scenario.
//!
//! # Limits
//!
//! Single-RNG outcomes are never asserted (spawn positions, bonus-roll draws
//! inside their disclosed ranges, horn seed, the exact raid UUID). Bounded
//! ranges/windows are used instead, each with its source derivation. The
//! `/raid` command, raid timeouts (48000 ticks), the chunk-unload pause and
//! the ravager-rider waves (5/7 — NORMAL/HARD full runs) are documented
//! exclusions in the area doc.

use super::edge_drops_support::cmd;
use super::edge_spawn_support::{Env, setup, step_until, uuid_string};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::stock::StockOptions;
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

// ---------------------------------------------------------------------------
// Source-derived expectation tables
// ---------------------------------------------------------------------------

/// `Raid.RaiderType` declaration order (`Raid.java:885-897`) — the order
/// `spawnGroup` iterates, hence the leader priority.
pub(super) const RAIDER_ORDER: [&str; 5] = ["vindicator", "evoker", "pillager", "witch", "ravager"];

/// `Raid.RaiderType.spawnsPerWaveBeforeBonus` (`Raid.java:887`), indexed by
/// wave number 1..=7; index `numGroups` is the bonus-wave count.
pub(super) fn spawns_per_wave(kind: &str) -> [i32; 8] {
    match kind {
        "vindicator" => [0, 0, 2, 0, 1, 4, 2, 5],
        "evoker" => [0, 0, 0, 0, 0, 1, 1, 2],
        "pillager" => [0, 4, 3, 3, 4, 4, 4, 2],
        "witch" => [0, 0, 0, 0, 3, 0, 0, 1],
        "ravager" => [0, 0, 0, 1, 0, 1, 0, 2],
        _ => panic!("edge_raid_support: no spawn table for {kind}"),
    }
}

/// `Raid.getNumGroups` (`Raid.java:835-856`).
pub(super) fn num_groups(difficulty: &str) -> i32 {
    match difficulty {
        "peaceful" => 0,
        "easy" => 3,
        "normal" => 5,
        "hard" => 7,
        _ => panic!("edge_raid_support: no numGroups for {difficulty}"),
    }
}

/// Base max health of each raider type (no difficulty scaling in the spawn
/// path — see the module header).
pub(super) fn raider_health(kind: &str) -> f32 {
    match kind {
        "vindicator" | "evoker" | "pillager" => 24.0,
        "witch" => 26.0,
        "ravager" => 100.0,
        _ => panic!("edge_raid_support: no health for {kind}"),
    }
}

/// The countdown progress of raid tick k (1..=300): `k/300` in f32, exactly
/// the Java expression `(float) (300 - cooldown) / 300.0F` with the int
/// difference cast to float (`Raid.java:344`). IEEE-754 single division of
/// the same two values — bit-equal on both sides, no tolerance.
pub(super) fn countdown_progress(k: u64) -> f32 {
    (k as f32) / 300.0f32
}

// ---------------------------------------------------------------------------
// Shared scenario helpers
// ---------------------------------------------------------------------------

/// The stock-only escape hatch for the timing machinery that runs AFTER the
/// village fixture (SmolMC never gets there — the fixture's villager summon
/// fails first with the uniform SETUP mask). Panics with the mask reason.
pub(super) fn stock_only<'a>(
    b: &'a Backend,
    what: &str,
) -> &'a crate::vanilla_likeness::harness::stock::Stock {
    match b {
        Backend::Stock(s) => s,
        Backend::SmolMc(_) => panic!(
            "MISSING FUNCTIONALITY: edge_raid {what} — SmolMC has no \
             raid/village surface (the village fixture's villager summon \
             fails first); this stock-only timing branch is unreachable \
             there"
        ),
    }
}

/// The raid bar's ADD hit inside `ev` (exactly one expected), with its tick.
/// Every bar packet must share the raid bar's UUID.
pub(super) fn single_add(ev: &[Event]) -> (u64, BossHit) {
    let hits = boss_hits(ev);
    let adds: Vec<&BossHit> = hits.iter().filter(|h| h.op == 0).collect();
    assert_eq!(
        adds.len(),
        1,
        "PRECONDITION: exactly one raid boss-bar ADD in the window:\n{}",
        fmt_events(ev)
    );
    for h in &hits {
        assert_eq!(
            h.id, adds[0].id,
            "all boss-bar packets must share the raid bar UUID"
        );
    }
    let a = adds[0].clone();
    (a.tick, a)
}

/// Every AddEntity of the five raid kinds at exactly tick `t` inside `ev`.
pub(super) fn raiders_at(ev: &[Event], t: u64) -> Vec<RaiderAdd> {
    raider_adds(ev, &RAIDER_ORDER)
        .into_iter()
        .filter(|r| r.tick == t)
        .collect()
}

// ---------------------------------------------------------------------------
// Village fixture
// ---------------------------------------------------------------------------

pub(super) const BED_FOOT: [i32; 3] = [3, 64, 3];
pub(super) const BED_HEAD: [i32; 3] = [3, 64, 4];
pub(super) const VILLAGER_POS: [f64; 3] = [5.5, 64.0, 4.5];

/// EntityEvent 14 — `Villager.onPoiAcquisitionEvent` (the world-slice
/// fixture waits for the same signal).
pub(super) const POI_ACQUIRED_EVENT: i8 = 14;

/// Joins `name`, applies [`Env`] through the shared `setup`, then builds the
/// village: bed foot/head, adult villager, the EntityEvent-14 claim wait and
/// the protective wall. Returns the client (the caller keeps the omen/raid
/// steps). The bed geometry and the claim wait follow
/// `world::edge_wres_misc_raids` (stock-proven); the wall is this slice's
/// addition (module header, "Village fixture geometry").
pub(super) async fn village(b: &Backend, _name: &str, env: Env) -> Client {
    let c = setup(b, env).await;
    // Bed: foot then head (both `setblock` successes are asserted replies).
    cmd(
        b,
        &c,
        &format!(
            "setblock {} {} {} minecraft:white_bed[facing=south,part=foot]",
            BED_FOOT[0], BED_FOOT[1], BED_FOOT[2]
        ),
        "commands.setblock.success",
    )
    .await;
    cmd(
        b,
        &c,
        &format!(
            "setblock {} {} {} minecraft:white_bed[facing=south,part=head]",
            BED_HEAD[0], BED_HEAD[1], BED_HEAD[2]
        ),
        "commands.setblock.success",
    )
    .await;
    let mark = c.mark();
    cmd(
        b,
        &c,
        &format!(
            "summon minecraft:villager {} {} {}",
            VILLAGER_POS[0], VILLAGER_POS[1], VILLAGER_POS[2]
        ),
        "commands.summon.success",
    )
    .await;
    let want_villager = vanilla::entity_type("villager");
    // Frozen stock: the pairing and the villager brain both need ticks, so
    // every event wait here steps (SmolMC: virtual ticks).
    step_until(b, &c, mark, 600, "villager AddEntity", |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind: k, .. } if k == want_villager))
    })
    .await;
    let ev = c.events_since(mark);
    let villager = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind: k, .. } if k == want_villager => Some(id),
            _ => None,
        })
        .expect("village: villager AddEntity");
    // The claim itself: EntityEvent 14 from the villager (bounded 600 like
    // the world fixture; typically ~21-40 ticks).
    step_until(
        b,
        &c,
        mark,
        600,
        "PRECONDITION: villager claims the bed (EntityEvent 14)",
        |ev| {
            ev.iter().any(|e| {
                matches!(e.pkt, Cb::EntityEvent { id, event }
                    if id == villager && event == POI_ACQUIRED_EVENT)
            })
        },
    )
    .await;
    // Protective wall (see the module header). Four `fill` commands leave the
    // villager cell (5, 64, 4) open.
    let wall: [([i32; 3], [i32; 3]); 4] = [
        ([4, 64, 3], [6, 65, 3]),
        ([4, 64, 5], [6, 65, 5]),
        ([4, 64, 4], [4, 65, 4]),
        ([6, 64, 4], [6, 65, 4]),
    ];
    for (lo, hi) in wall {
        stock_fill(b, &c, lo, hi).await;
    }
    b.quiet().await;
    c
}

/// Stock console `fill`; on SmolMC the raid fixtures never get this far (the
/// villager summon above fails first), so this panics with the mask reason.
async fn stock_fill(b: &Backend, c: &Client, lo: [i32; 3], hi: [i32; 3]) {
    let _ = c;
    match b {
        Backend::Stock(s) => {
            s.fill(lo, hi, "minecraft:stone").await;
        }
        Backend::SmolMc(_) => {
            panic!(
                "MISSING FUNCTIONALITY: edge_raid wall fill — SmolMC has no \
                 raid/village surface to protect (the fixture's villager \
                 summon already failed on this backend)"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Omen chain drivers
// ---------------------------------------------------------------------------

/// Steps `n` ticks and lets the packets settle (negative-window driver:
/// after this, `events_since(mark)` covers exactly those `n` ticks plus the
/// command replies that interleaved).
pub(super) async fn step_window(b: &Backend, _c: &Client, n: u64) {
    b.tick(n).await;
    b.quiet().await;
}

/// Sets the difficulty on both backends (stock console `difficulty <level>`,
/// SmolMC control gate `Service::set_difficulty`).
pub(super) async fn set_difficulty(b: &Backend, c: &Client, name: &str, level: &str, id: u8) {
    match b {
        Backend::Stock(s) => {
            s.difficulty(level).await;
        }
        Backend::SmolMc(s) => {
            s.set_difficulty(c, name, id).await;
        }
    }
}

/// Gives `minecraft:bad_omen {secs}s {amp}` and waits for the in-village
/// conversion: a `raid_omen` UpdateMobEffect AND a `bad_omen` RemoveMobEffect
/// on the player. The conversion is the TWO-TICK CME contract (module doc of
/// `edge_raid_omen`): the ADD(raid_omen, flags 14) lands on tick T while the
/// keySet-iterator removal throws CME (swallowed — Bad Omen survives); tick
/// T+1 emits UPDATE(raid_omen, flags 6, duration refreshed to 600) and then
/// the REMOVE(bad_omen). Callers asserting exact conversion rows must expect
/// both update rows. Returns the events of the wait window (the caller
/// re-reads them from its own mark). Source:
/// `BadOmenMobEffect.applyEffectTick` (module header).
pub(super) async fn bad_omen_converts(b: &Backend, c: &Client, secs: i32, amp: i32) -> Vec<Event> {
    let raid_omen = vanilla::mob_effect("raid_omen");
    let bad_omen = vanilla::mob_effect("bad_omen");
    let me = c.entity();
    let mark = c.mark();
    cmd(
        b,
        c,
        &format!("effect give @s minecraft:bad_omen {secs} {amp}"),
        "commands.effect.give.success.single",
    )
    .await;
    step_until(
        b,
        &c,
        mark,
        60,
        "PRECONDITION: Bad Omen in a village converts to Raid Omen",
        |ev| {
            let updated = effect_updates(ev, me, raid_omen);
            let removed = effect_removals(ev, me, bad_omen);
            !updated.is_empty() && !removed.is_empty()
        },
    )
    .await;
    c.events_since(mark)
}

/// Shortens the (converted) Raid Omen to one second (20 ticks — the minimum
/// `/effect give` duration) so its expiry runs `createOrExtendRaid` at a known
/// point (~step tick 20: `MobEffectInstance.tickServer` counts down every
/// tick, `RaidOmenMobEffect` ticks only at duration 1, null-vs-set position
/// decides raid vs removal), then waits for the raid boss-bar ADD. The mark is
/// taken BEFORE the clear/give commands (the raid can start before the command
/// replies — the world-slice trap). Returns `(mark, conversion events)`.
pub(super) async fn start_raid_via_omen(b: &Backend, c: &Client, amp: i32) -> (usize, Vec<Event>) {
    let conv = bad_omen_converts(b, c, 30, amp).await;
    let mark = c.mark();
    cmd(
        b,
        c,
        "effect clear @s minecraft:raid_omen",
        "commands.effect.clear.specific.success.single",
    )
    .await;
    cmd(
        b,
        c,
        &format!("effect give @s minecraft:raid_omen 1 {amp}"),
        "commands.effect.give.success.single",
    )
    .await;
    // The omen ends (removal) and the raid starts: wait for the bar ADD.
    // Frozen stock: the omen expiry and the raid's first tick both need
    // steps.
    step_until(b, &c, mark, 200, "raid boss bar ADD", |ev| {
        boss_hits(ev).iter().any(|h| h.op == 0)
    })
    .await;
    (mark, conv)
}

// ---------------------------------------------------------------------------
// Boss-bar observation
// ---------------------------------------------------------------------------

/// One decoded `ClientboundBossEventPacket` (harness `Cb::BossEvent`).
///
/// Name components: the wire form is `ComponentSerialization.CODEC`
/// (`network/chat/ComponentSerialization.java:70-86`): a compound whose
/// contents keys sit at the TOP level (`translate`, …) and whose siblings
/// ride in `extra` (a list). A whole component that collapses to a plain
/// string is sent as a bare string (decoded as `Nbt::String`, no keys).
/// The raid's `raiders_remaining` name is a COMPOSITE —
/// `RAID_NAME_COMPONENT.copy().append(" - ").append(translatable(
/// "event.minecraft.raid.raiders_remaining", alive))` (`Raid.java:355-357`)
/// — so its top-level `translate` key stays `event.minecraft.raid` and the
/// count lives in `extra[1].with[0]`.
#[derive(Clone, Debug)]
pub(super) struct BossHit {
    pub tick: u64,
    pub id: [u8; 16],
    /// 0 ADD, 1 REMOVE, 2 UPDATE_PROGRESS, 3 UPDATE_NAME, 4 UPDATE_STYLE,
    /// 5 UPDATE_PROPERTIES (`ClientboundBossEventPacket.OperationType`).
    pub op: i32,
    /// `translate` key of the TOP-LEVEL contents, when present.
    pub name_key: Option<String>,
    /// Single int argument of a top-level translatable `with` list.
    pub name_with: Option<i64>,
    /// `(translate key, single int with-arg)` pairs found inside `extra`
    /// (the composite sibling list).
    pub extra_ints: Vec<(String, i64)>,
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
                name_with: name.as_ref().and_then(|t| top_level_int_arg(&t.0)),
                extra_ints: name
                    .as_ref()
                    .map(|t| extra_int_args(&t.0))
                    .unwrap_or_default(),
                progress: *progress,
                color: *color,
                overlay: *overlay,
                flags: *flags,
            }),
            _ => None,
        })
        .collect()
}

/// The single int argument of a component's TOP-LEVEL `with` list, when it
/// is a translatable with exactly one int.
fn top_level_int_arg(t: &crate::vanilla_likeness::harness::codec::Nbt) -> Option<i64> {
    let with = t.get("with")?;
    let crate::vanilla_likeness::harness::codec::Nbt::List(args) = with else {
        return None;
    };
    if args.len() != 1 {
        return None;
    }
    int_of(&args[0])
}

/// Every `(translate key, single int with-arg)` pair among the component's
/// `extra` siblings (one level deep — the raid names use exactly one
/// composite level).
fn extra_int_args(t: &crate::vanilla_likeness::harness::codec::Nbt) -> Vec<(String, i64)> {
    use crate::vanilla_likeness::harness::codec::Nbt;
    let Some(Nbt::List(sibs)) = t.get("extra") else {
        return Vec::new();
    };
    sibs.iter()
        .filter_map(|sib| {
            let key = sib.get("translate")?.as_str()?.to_string();
            let with = sib.get("with")?;
            let Nbt::List(args) = with else {
                return None;
            };
            if args.len() != 1 {
                return None;
            }
            Some((key, int_of(&args[0])?))
        })
        .collect()
}

fn int_of(n: &crate::vanilla_likeness::harness::codec::Nbt) -> Option<i64> {
    match n {
        crate::vanilla_likeness::harness::codec::Nbt::Int(i) => Some(*i as i64),
        crate::vanilla_likeness::harness::codec::Nbt::Long(i) => Some(*i),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Effect observation
// ---------------------------------------------------------------------------

/// `(tick, amplifier, duration, flags)` of every UpdateMobEffect for
/// `entity`/`effect` in `ev`.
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

/// Ticks of every RemoveMobEffect for `entity`/`effect` in `ev`.
pub(super) fn effect_removals(ev: &[Event], entity: i32, effect: i32) -> Vec<u64> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::RemoveMobEffect { id, effect: f } if *id == entity && *f == effect => Some(e.tick),
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Raider observation
// ---------------------------------------------------------------------------

/// One wave-spawned (or summoned) raider AddEntity.
#[derive(Clone, Debug)]
pub(super) struct RaiderAdd {
    pub tick: u64,
    pub id: i32,
    pub uuid: [u8; 16],
    pub kind: String,
    pub pos: [f64; 3],
}

/// Every AddEntity of a raid kind in `ev`, in arrival order.
pub(super) fn raider_adds(ev: &[Event], kinds: &[&str]) -> Vec<RaiderAdd> {
    let want: Vec<i32> = kinds.iter().map(|k| vanilla::entity_type(k)).collect();
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::AddEntity {
                id,
                uuid,
                kind,
                pos,
                ..
            } if want.contains(kind) => Some(RaiderAdd {
                tick: e.tick,
                id: *id,
                uuid: *uuid,
                kind: vanilla::entity_type_name(*kind).to_string(),
                pos: *pos,
            }),
            _ => None,
        })
        .collect()
}

/// Ticks of RemoveEntities packets that contain `id` (deaths/removals).
pub(super) fn remove_ticks(ev: &[Event], id: i32) -> Vec<u64> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::RemoveEntities { ids } if ids.contains(&id) => Some(e.tick),
            _ => None,
        })
        .collect()
}

/// Kills one raider by UUID through the stock console (`/kill <uuid>` —
/// `KillCommand` + `EntitySelectorParser.parseNameOrUUID` sets
/// `includesEntities = true` for a UUID, `EntitySelectorParser.java:309-331`,
/// so the selector resolves the mob by `level.getEntity(uuid)`). The kill
/// goes through the FULL damage path: `LivingEntity.kill` (:319-322) calls
/// `hurtServer(level, damageSources().genericKill(), Float.MAX_VALUE)` →
/// `Raider.hurtServer` (:285-291: `updateBossbar` BEFORE the damage lands) →
/// `die()` at command time, between world ticks → `Raider.die` (:125-146:
/// patrol-leader cleanup, PLAYER-killer hero credit — `genericKill` has no
/// entity, so no hero credit here — `removeFromRaid(level, raider, false)` →
/// `updateBossbar`). The raid state (and the boss-bar progress packet for
/// the lost health) is therefore already updated when this returns. The
/// `RemoveEntities` broadcast comes 20 ticks later: the death animation
/// `LivingEntity.tickDeath` (:579-586) counts `deathTime` up in the entity
/// phase and removes at `>= 20` (synchronous untrack: `setRemoved` →
/// `PersistentEntitySectionManager.onRemove` → `ChunkMap.removeEntity`
/// :1312) — callers derive timings from the observed packets, not from this
/// return. On SmolMC this is unreachable in the raid scenarios (the village
/// fixture fails first); the panic names the mask.
pub(super) async fn kill_uuid(b: &Backend, c: &Client, uuid: [u8; 16]) {
    let u = uuid_string(uuid);
    match b {
        Backend::Stock(s) => {
            s.run(&format!("kill {u}"), "Killed").await;
        }
        Backend::SmolMc(_) => {
            panic!(
                "MISSING FUNCTIONALITY: edge_raid kill_uuid — SmolMC has no \
                 raid to kill members of (no raid production code; the \
                 village fixture's villager summon fails first)"
            );
        }
    }
    let _ = c;
}

// ---------------------------------------------------------------------------
// Game mode helper
// ---------------------------------------------------------------------------

/// Creative mode for the operator (raiders never target an invulnerable
/// player — `Player.canBeSeenAsEnemy` `Player.java:722-724`).
pub(super) async fn creative(b: &Backend, c: &Client, name: &str) {
    match b {
        Backend::Stock(s) => {
            s.gamemode("creative", name).await;
            s.step(1).await;
        }
        Backend::SmolMc(s) => {
            s.fixture_game_mode(c, 1).await;
        }
    }
}

// ---------------------------------------------------------------------------
// Restart rig (persistence witness)
// ---------------------------------------------------------------------------

static SEQ: AtomicU64 = AtomicU64::new(1);

/// A temporary SmolMC save directory, removed on drop (the world slice's
/// `edge_dims_support::SaveDir` pattern, area-local copy).
pub(super) struct SaveDir(pub PathBuf);
impl SaveDir {
    pub fn new(tag: &str) -> Self {
        let n = SEQ.fetch_add(1, Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "smolmc_vl_edge_raid_{tag}_{}_{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp save dir");
        Self(dir)
    }
}
impl Drop for SaveDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A backend that can be restarted on the same world (the world slice's
/// `edge_wres_rst_support::Rr` pattern, area-local copy): stock restarts the
/// process on the same work directory (`Stock::restart` — `stop` saves level
/// data and SavedData such as `raids`, then a new process loads it; the new
/// process is frozen again before any join); SmolMC checkpoints the world
/// save, restarts and rejoins.
pub(super) struct RaidRr {
    b: Option<Backend>,
    save: Option<(std::sync::Arc<crate::world_save::WorldSave>, SaveDir)>,
}

impl RaidRr {
    pub async fn smolmc(tag: &str) -> Self {
        let dir = SaveDir::new(tag);
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        s.service.enable_control().expect("enable_control");
        Self {
            b: Some(Backend::SmolMc(s)),
            save: Some((save, dir)),
        }
    }

    pub async fn stock() -> Self {
        let b = Backend::stock_with("smolmc-flat", StockOptions::default()).await;
        b.freeze().await;
        Self {
            b: Some(b),
            save: None,
        }
    }

    pub fn b(&self) -> &Backend {
        self.b.as_ref().expect("backend")
    }

    pub async fn join(&self, name: &str) -> Client {
        let c = self.b().join(name).await;
        crate::vanilla_likeness::harness::backend::Backend::until(
            self.b(),
            &c,
            200,
            "client loaded (first chunk batch)",
            |st| st.loaded_sent,
        )
        .await;
        c
    }

    /// Restarts on the same world and rejoins `names` in order (the
    /// pre-restart clients are dropped first).
    pub async fn restart(&mut self, clients: Vec<Client>, names: &[&str]) -> Vec<Client> {
        match self.b.as_mut().expect("backend") {
            Backend::Stock(s) => {
                drop(clients);
                s.restart().await;
                s.freeze().await;
            }
            Backend::SmolMc(_) => {
                let Some(Backend::SmolMc(s)) = self.b.take() else {
                    unreachable!()
                };
                let (save, dir) = self.save.take().expect("SmolMC save");
                save.checkpoint(&s.service)
                    .await
                    .expect("PRECONDITION: SmolMC world save checkpoint");
                drop(clients);
                s.shutdown().await;
                drop(save);
                let (s2, save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
                s2.service.enable_control().expect("enable_control");
                self.save = Some((save2, dir));
                self.b = Some(Backend::SmolMc(s2));
            }
        }
        let mut out = Vec::new();
        for name in names {
            out.push(self.join(name).await);
        }
        out
    }
}
