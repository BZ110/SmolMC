//! `edge_mobcombat` F2 — the zombie fire-ignite band on hit, a direct
//! consumer of the F19 continuous effective difficulty. Awaiting validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/monster/zombie/Zombie.java` `doHurtTarget` (:297-310):
//!   after `super.doHurtTarget` returned true (the swing actually hurt),
//!   `float difficulty = level.getCurrentDifficultyAt(pos).getEffectiveDifficulty()`;
//!   if `getMainHandItem().isEmpty() && isOnFire() && random.nextFloat() <
//!   difficulty * 0.3F` then `target.igniteForSeconds((float)(2 * (int) difficulty))`.
//!   The `(int)` cast TRUNCATES: fresh-world effective difficulties
//!   EASY 0.75 / NORMAL 1.5 / HARD 2.25 (derivation below) give ignite
//!   seconds 0 / 2 / 4 → fire ticks 0 / 40 / 80.
//! - `world/DifficultyInstance.java` `calculateDifficulty` (:41-59) with
//!   `ServerLevel.getCurrentDifficultyAt` (:708-719): on a fresh test world
//!   `totalGameTime` (the OVERWORLD CLOCK totalTicks, `Level.java:683-685` —
//!   monotonic since world start, NOT the day time) is a few hundred ticks,
//!   so `globalScale = clamp((t − 72000)/1440000, 0, 1)·0.25 = 0`; the moon
//!   term `clamp(moon·0.25, 0, globalScale) = 0`; the local inhabited-time
//!   term is `inhabitedTime/3600000·(hard?1:0.75) ≈ 1e-4` at test scale.
//!   Hence `effectiveDifficulty = base.id · 0.75` exactly at test scale:
//!   EASY 0.75, NORMAL 1.5, HARD 2.25, PEACEFUL 0 (:43-45).
//!   Per-hit ignite probability `eff·0.3`: EASY 0.225 (but 0 s of fire),
//!   NORMAL 0.45, HARD 0.675.
//! - `world/entity/Entity.java` `igniteForSeconds` (:685-687) =
//!   `igniteForTicks(floor(s·20))`; `igniteForTicks` (:689-694) applies
//!   MAX-semantics (`if (remaining < ticks) set(ticks)`) — so
//!   `igniteForSeconds(0.0)` is a guaranteed NO-OP on a non-burning target:
//!   the EASY roll is unobservable by construction, and re-ignites only
//!   extend. `LivingEntity.igniteForTicks` (:4342-4343) scales by
//!   `BURNING_TIME` (default 1.0, `Attributes.java:21`).
//! - `world/entity/Entity.java` (:582-592): while `remainingFireTicks > 0`
//!   and not fire-immune, the victim takes `hurtServer(damageSources().onFire(),
//!   1.0F)` exactly when `remainingFireTicks % 20 == 0` (and not in lava),
//!   then decrements once per tick. A fresh 80-tick ignite therefore yields
//!   EXACTLY 4 on_fire damage events (fireTicks 80/60/40/20) and a fresh
//!   40-tick ignite EXACTLY 2 (40/20) — deterministic per-episode counts,
//!   the sharp duration discriminator below. The source's causingEntity is
//!   the burning entity ITSELF, so `on_fire` (`data/minecraft/damage_type/
//!   on_fire.json` = `when_caused_by_living_non_player`) does NOT scale
//!   through `Player.hurtServer` (:689-700) when the victim is the player:
//!   1.0 flat on every difficulty.
//! - `world/entity/Entity.java` (:603): `setSharedFlagOnFire(remainingFireTicks
//!   > 0)` every server tick → entity-data idx 0 bit 0x01 transitions on the
//!   wire (the `ent_stock_witness_arrows.rs:639-680` channel; a player's own
//!   EntityData — health idx 9 included — is sent to that player, which is
//!   how the existing health assertions read it).
//!
//! PATH: ZombieAttackGoal tick → `Mob.doHurtTarget` (:1493-1518, ATTACK_DAMAGE
//!   attr 3.0 `Zombie.createAttributes:136`, empty hand → `mob_attack` source
//!   cause=direct=zombie) → `Player.hurtServer` (difficulty scaling — the F1
//!   leg, covered by `combat/edge_mobs_zombie.rs`, cited not re-pinned) →
//!   returns true → `Zombie.doHurtTarget` ignite roll → `Player.igniteForSeconds`
//!   → per-tick fire damage + shared-flag sync → DamageEvent(on_fire) +
//!   EntityData idx0 to the victim.
//!
//! EXPECT: HARD ≥ 4 on_fire DamageEvents to the player (one full 80-tick
//!   episode is guaranteed by max-semantics), none beyond burn_expiry+65;
//!   NORMAL ≥ 2 (one full 40-tick episode), none beyond burn_expiry+25;
//!   EASY exactly 0 (igniteForSeconds(0) is a no-op) while ≥ 3 zombie melee
//!   hits prove the roll opportunity occurred. HARD/NORMAL additionally show
//!   fire-flag ON transitions and a final OFF bounded by the same expiry.
//! WHY: the ≥4/≥2/0 counts are deterministic given ≥1 successful roll
//!   (`fireTicks % 20 == 0` cadence); the expiry bounds reject over-long
//!   fire (a wrong coefficient, a missing `(int)` truncation, or a missing
//!   `2·` factor); the EASY zero-row rejects an implementation that ignores
//!   the truncation-to-zero; probability bounds are disclosed in LIMITS.
//! DETECTS: no ignite roll; wrong band direction; missing truncation (EASY
//!   would show 15-tick fire → ≥1 event); over-long fire; ignite attributed
//!   to the wrong victim; difficulty-scaled fire damage on the player.
//! LIMITS: per-hit rolls are RNG — P(no ignite in the whole window): HARD
//!   ≈ 0.325^10 ≈ 1.3e-5 (≈10 roll opportunities inside a 240-tick burn at
//!   one zombie hit per 20 ticks), NORMAL ≈ 0.55^14 ≈ 2.4e-4 (14
//!   opportunities in 320 ticks); a miss would surface as the ≥4/≥2 count
//!   failure and be re-run (documented flake protocol). The zombie survives
//!   its own burn fixture: Fire:240 costs 12×1.0 = 12 (8 HP left), Fire:320
//!   costs 16 (4 HP left) — mob fire damage never scales (`Player.hurtServer`
//!   is the only scaling site). Stock sets the burn via summon NBT `{Fire:n}`
//!   (`Entity.java:2342`; the SummonCommand NBT variant skips finalizeSpawn —
//!   `SummonCommand.java:38-45` — so empty hands are guaranteed); SmolMC
//!   ignores summon NBT (`commands/handlers.rs:1044-1068`) so its leg ignites
//!   with a fire-aspect sword (80-tick vanilla duration, `fire_aspect.json`
//!   ignite linear(4,4) s, `enchant.rs:122-128`) — a documented fixture
//!   divergence with identical assertions. Player survival: resistance amp 3
//!   (×0.2 → 0.9 per HARD hit, `LivingEntity.java:2038-2044`) + natural
//!   regeneration; the player never attacks on stock, and lands exactly one
//!   sword strike on SmolMC (the ignite fixture).

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::{Client, fmt_events};

use super::edge_drops_support::place;
use super::edge_loot2_support::equip_enchanted;
use super::edge_mobcombat_support::*;
use super::edge_spawn_support::{HOME, OP, dual, summon};

/// Stock-leg burn fixtures (NBT `Fire` shorts — `Entity.java:2252` saves a
/// short, :2342 loads `getShortOr`). Sized so the zombie survives its own
/// burn: 12/16/12 fire-damage events × 1.0 vs 20 HP.
const FIRE_HARD: i32 = 240;
const FIRE_NORMAL: i32 = 320;
const FIRE_EASY: i32 = 240;

/// The SmolMC leg's fire-aspect burn (vanilla duration: `fire_aspect.json`
/// ignite linear base 4.0 s → `Entity.igniteForSeconds(4.0)` → 80 ticks;
/// SmolMC mirrors it, `enchant.rs:122-128`).
const SMOLMC_FIRE_TICKS: u64 = 80;

#[derive(Clone, Copy, PartialEq)]
enum Row {
    /// HARD: eff 2.25 → p 0.675, 4 s fire (80 ticks), ≥4 events/episode.
    Hard,
    /// NORMAL: eff 1.5 → p 0.45, 2 s fire (40 ticks), ≥2 events/episode.
    Normal,
    /// EASY (dedicated-server default): eff 0.75 → p 0.225 but
    /// `(int)0.75 = 0` → `igniteForSeconds(0)` no-op → ZERO events.
    Easy,
}

impl Row {
    fn name(&self) -> &'static str {
        match self {
            Row::Hard => "hard",
            Row::Normal => "normal",
            Row::Easy => "easy",
        }
    }
    fn id(&self) -> u8 {
        match self {
            Row::Hard => 3,
            Row::Normal => 2,
            Row::Easy => 1,
        }
    }
    /// Zombie burn length in ticks (stock NBT / SmolMC fire aspect differ
    /// only in source; the assertion math is identical).
    fn burn_ticks(&self) -> u64 {
        match self {
            Row::Hard => FIRE_HARD as u64,
            Row::Normal => FIRE_NORMAL as u64,
            Row::Easy => FIRE_EASY as u64,
        }
    }
    /// Deterministic per-episode on_fire damage-event floor
    /// (`fireTicks % 20 == 0` cadence, `Entity.java:586-588`).
    fn min_events(&self) -> usize {
        match self {
            Row::Hard => 4,
            Row::Normal => 2,
            Row::Easy => 0,
        }
    }
    /// Last-allowed on_fire tick offset from burn expiry: last ignition ≤
    /// expiry (the zombie must still be burning to roll), each episode's
    /// last damage ≤ ignition+61 (HARD) / +21 (NORMAL); +4 tick-order margin.
    fn bound(&self) -> u64 {
        match self {
            Row::Hard => 65,
            Row::Normal => 25,
            Row::Easy => 25,
        }
    }
    /// Last-allowed shared-flag OFF offset from burn expiry: OFF at
    /// ignition+79/+80 (HARD) / +39/+40 (NORMAL), ignition <= expiry+1
    /// (last attack while burning), +3 tick-order/packet margin.
    fn flag_bound(&self) -> u64 {
        match self {
            Row::Hard => 85,
            Row::Normal => 45,
            Row::Easy => 45,
        }
    }
}

/// The shared F2 scene: night, natural spawning off (stock `spawn_mobs
/// false`), victim at HOME with resistance, difficulty pinned, zombie
/// burning 3 blocks away (stock NBT) / ignited by one fire-aspect strike
/// (SmolMC). Returns (client, zombie id, burn-expiry tick, mark before the
/// fixture).
async fn ignite_scene(b: &Backend, row: Row) -> (Client, i32, u64, usize) {
    let c = scene(b, false).await;
    // EASY rows must NOT run `/difficulty easy` (same-value failure,
    // commands.gamerule.rs:212-217 / vanilla DifficultyCommand); EASY (id 1)
    // is the dedicated-server default (DedicatedServerProperties.java:125),
    // witnessed on stock through the join-time ChangeDifficulty.
    set_difficulty(b, &c, row.name(), row.id()).await;
    let mark0 = c.mark();
    let zid;
    let burn_expiry;
    if b.is_stock() {
        stock_health_insurance(b, &c).await;
        let s = summon(
            b,
            &c,
            ZOMBIE,
            ZOMBIE_POS,
            &format!("{{Fire:{}, PersistenceRequired:1b}}", row.burn_ticks()),
        )
        .await;
        zid = s.id;
        burn_expiry = s.tick + row.burn_ticks();
        // Fixture proof: the NBT Fire must surface as the zombie's shared
        // FLAGS_ONFIRE bit within two entity ticks (Entity.java:603).
        b.tick(2).await;
        let flagged = fire_flags(&c.events_since(mark0), zid)
            .iter()
            .any(|(_, on)| *on);
        assert!(
            flagged,
            "PRECONDITION: the summon-NBT zombie must carry FLAG_ONFIRE \
             (Fire:{} NBT loaded at Entity.java:2342, flag synced Entity.java:603):\n{}",
            row.burn_ticks(),
            fmt_events(&c.events_since(mark0))
        );
    } else {
        // SmolMC ignores summon NBT (handlers.rs:1044-1068): ignite with the
        // fire-aspect sword at 2.5 blocks, one approach + one strike.
        equip_enchanted(b, &c, OP, "iron_sword", &[("fire_aspect", 1)]).await;
        let s = summon(b, &c, ZOMBIE, [2.5, 64.0, 0.5], "{PersistenceRequired:1b}").await;
        zid = s.id;
        let zp = {
            let st = c.st();
            st.entities
                .get(&zid)
                .map(|e| e.pos)
                .unwrap_or_else(|| panic!("PRECONDITION: zombie #{zid} tracked after summon"))
        };
        b.move_player(&c, OP, [zp[0] - 1.0, 64.0, zp[2]], Some((0.0, 0.0)))
            .await;
        let m = c.mark();
        c.send_all(vec![out::attack(zid), out::client_tick_end()]);
        b.tick(2).await;
        let flag_on = fire_flags(&c.events_since(m), zid)
            .into_iter()
            .find(|(_, on)| *on)
            .map(|(t, _)| t);
        let flag_on = flag_on.unwrap_or_else(|| {
            panic!(
                "PRECONDITION MISSING FUNCTIONALITY: the fire-aspect strike must ignite \
                 the zombie (FLAG_ONFIRE; fire_aspect_ticks = 80, enchant.rs:122-128, \
                 ignite applied replication/combat.rs:1958 → mobs.rs:671-678):\n{}",
                fmt_events(&c.events_since(mark0))
            )
        });
        burn_expiry = flag_on + SMOLMC_FIRE_TICKS;
        // Back to HOME so both legs measure the window from one anchor.
        b.move_player(&c, OP, HOME, Some((0.0, 0.0))).await;
    }
    (c, zid, burn_expiry, mark0)
}

/// VANILLA: see module doc — `Zombie.doHurtTarget:297-310` ignite band on
/// the fresh-world effective difficulty `base·0.75` (`DifficultyInstance.java:41-59`).
/// EXPECT: HARD → ≥4 on_fire DamageEvents to the player (one guaranteed
///   80-tick episode: damage at fireTicks 80/60/40/20), none beyond
///   burn_expiry+65; ≥3 zombie melee hits (roll opportunities); fire-flag
///   ON observed; final OFF ≤ burn_expiry+82.
/// DETECTS: no roll, wrong coefficient, missing truncation, over-long fire,
///   wrong victim, difficulty-scaled fire damage.
/// LIMITS: RNG disclosed in the module doc (P(miss) ≈ 1.3e-5); stock burn
///   via `{Fire:240}` NBT, SmolMC via one fire-aspect strike; the zombie
///   ends at 8 HP (12 fire events × 1.0).
async fn sc_ignite_hard(b: &Backend) {
    ignite_row(b, Row::Hard).await;
}

/// VANILLA: as above for NORMAL — eff 1.5 → p 0.45, `(int)1.5 = 1` → 2 s
///   (40 ticks) → ≥2 events per episode, none beyond burn_expiry+25,
///   final OFF ≤ burn_expiry+42.
/// DETECTS: as above; the NORMAL-vs-HARD event floor split (2 vs 4) pins
///   the `(int)` truncation of 1.5 vs 2.25.
/// LIMITS: P(miss) ≈ 0.55^14 ≈ 2.4e-4; stock burn `{Fire:320}` (zombie ends
///   at 4 HP); SmolMC fire-aspect leg identical.
async fn sc_ignite_normal(b: &Backend) {
    ignite_row(b, Row::Normal).await;
}

/// VANILLA: as above for EASY — eff 0.75 → p 0.225 per hit, but
///   `(int)0.75 = 0` → `igniteForSeconds(0.0)` → `igniteForTicks(0)` →
///   `if (remaining < 0)` never fires (`Entity.java:689-693`) → the roll is
///   a guaranteed NO-OP: ZERO on_fire events and ZERO flag ONs however many
///   hits land.
/// DETECTS: an implementation that ignores the truncation (EASY would show
///   15-tick fire → ≥1 event), or one that ignores the roll gate entirely
///   in the other direction (the ≥3-hit positive evidence keeps the row
///   non-vacuous: the attack trigger demonstrably fired).
/// LIMITS: deterministic (no RNG sensitivity — zero is the only possible
///   vanilla outcome); stock burn `{Fire:240}`; SmolMC fire-aspect leg:
///   its 80-tick sword ignite also yields zero PLAYER fire on a faithful
///   port (same truncation), so the row is green-on-SmolMC only while the
///   missing roll is masked by the same zero — see the area doc.
async fn sc_ignite_easy(b: &Backend) {
    ignite_row(b, Row::Easy).await;
}

/// Shared scene runner: scene → observer for the flag channel → first-hit
/// anchor → window → exact assertions.
///
/// The fire-flag witness comes from a SECOND client: `ChunkMap.TrackedEntity.
/// updatePlayer` skips self (`player != this.entity`), and a player's own
/// vitals travel through the dedicated `ClientboundSetHealthPacket`
/// (`ServerPlayer.java:775`) — so the victim's shared-flags byte (idx 0,
/// bit 0x01, `Entity.java:603`) is only delivered to OTHER tracking players
/// (pairing + dirty sync, `ServerEntity.sendPairingData:341` /
/// `sendChanges`). The observer stands 9 blocks away (nearest-target rule
/// keeps the zombie on the victim: 3 < 9 blocks).
async fn ignite_row(b: &Backend, row: Row) {
    // The observer joins BEFORE the scene so the stock backend follows the
    // established join-before-freeze order (REFERENCE.md time model) — and
    // moves to its final post IMMEDIATELY, BEFORE the summon: stock players
    // spawn at (0.5, 64.0, 0.5) (= HOME; the reference-server world spawn,
    // e.g. the login line witness at harness/stock.rs:1522), and the
    // observer joins FIRST — an acquisition roll (5-tick cadence) before
    // its move would face a PERFECT distance tie with the victim that the
    // join-order tie-break hands to the OBSERVER (`getNearestPlayer` keeps
    // the first-found best), locking the zombie onto the wrong player
    // (observed: the hard/normal first-hit timeouts of run
    // mobcombat_stock1; EASY passed only because no roll fired inside the
    // 2-tick precondition window). At [-8.5, 64.0, 0.5] the observer is 12
    // blocks from the zombie vs the victim's 3 — strictly nearest — and
    // still tracks the victim for the flag channel (9 blocks apart).
    // The move uses `place` (edge_drops_support), NOT `move_player`:
    // move_player's stock path is tp + `tick step 1`, and `tick step` is
    // REJECTED before `tick freeze` ("Unable to step the game - the game
    // must be frozen first" — observed: the mobcombat_stock2 ENV panics,
    // every ignite row timing out at the pre-scene step). `place` is
    // tp + quiet + a matching client position packet — no step, so it
    // works pre-freeze — the same no-step primitive loot2's `approach`
    // builds on.
    let obs = b.join("MobCombatObs").await;
    place(b, &obs, "MobCombatObs", [-8.5, 64.0, 0.5]).await;
    let (c, zid, burn_expiry, mark0) = ignite_scene(b, row).await;
    let obs_mark = obs.mark();
    let on_fire = damage_type_id(&c, "minecraft:on_fire");
    let mob_attack = damage_type_id(&c, "minecraft:mob_attack");
    let me = c.entity();

    // Bounded wait for the FIRST zombie→player melee hit: the in-scenario
    // positive evidence that the zombie acquired the target and
    // `doHurtTarget` ran (for the EASY row this is what makes the zero-row
    // non-vacuous).
    b.until(
        &c,
        300,
        "the zombie's first melee hit on the player",
        move |st| !zombie_melee_hits(&st.events[mark0..], me, mob_attack, zid).is_empty(),
    )
    .await;
    let first_hit = {
        let ev = c.events_since(mark0);
        zombie_melee_hits(&ev, me, mob_attack, zid)
            .into_iter()
            .next()
            .expect("the until() predicate just matched — the hit must be in the stream")
    };

    // Window past burn expiry + margin (first_hit ≥ summon ⇒ covering
    // burn_expiry + 100 always; stock wall-clock bounded by the step count).
    b.tick(row.burn_ticks() + 100).await;
    let ev = c.events_since(mark0);
    let obs_ev = obs.events_since(obs_mark);
    let attacks = zombie_melee_hits(&ev, me, mob_attack, zid);
    let onfire = damage_hits(&ev, me, on_fire);
    // The victim's shared-flags byte is delivered to OTHER tracking players
    // only (ChunkMap TrackedEntity.updatePlayer skips self; vitals ride the
    // dedicated SetHealth packet) — read from the observer's stream.
    let flags = fire_flags(&obs_ev, me);
    let last_attack = *attacks
        .last()
        .expect("PRECONDITION: at least one zombie melee hit inside the window");

    // Positive evidence of the trigger: the zombie demonstrably swung at
    // the player many times inside the burn window (≥3 with huge margin:
    // one hit per 20 ticks over ≥60 ticks of burn).
    assert!(
        attacks.len() >= 3,
        "vanilla: the burning zombie must have ≥3 melee hits on the player inside \
         the window (roll opportunities for Zombie.doHurtTarget:297-310); got {} — \
         first hit {}, last {}\n{}",
        attacks.len(),
        first_hit,
        last_attack,
        fmt_events(&ev)
    );

    let bound = burn_expiry + row.bound();
    let late: Vec<u64> = onfire.iter().copied().filter(|t| *t > bound).collect();
    if row == Row::Easy {
        // Deterministic zero: igniteForSeconds(0) is a no-op.
        assert!(
            onfire.is_empty(),
            "vanilla EASY: effectiveDifficulty 0.75 → (int) truncates to 0 → \
             igniteForSeconds(0.0) must NOT light the player (Entity.java:689-693 \
             max-semantics; Zombie.java:297-310), yet {} on_fire events arrived \
             (bound would be {}):\n{}",
            onfire.len(),
            bound,
            fmt_events(&ev)
        );
        let sets = flags.iter().filter(|(_, on)| *on).count();
        assert_eq!(
            sets,
            0,
            "vanilla EASY: the victim's FLAG_ONFIRE must never be set as seen by \
             the observer (zero-second ignite); got {sets} ON transitions:\n{}",
            fmt_events(&obs_ev)
        );
    } else {
        let min = row.min_events();
        assert!(
            onfire.len() >= min,
            "vanilla {}: at least one successful ignite starts a FULL {}-tick \
             episode whose fireTicks cadence (80/60/40/20 → %20==0, \
             Entity.java:586-588) guarantees ≥{} on_fire DamageEvents of 1.0 to \
             the player; got {} (first-hit anchor {}):\n{}",
            row.name(),
            if row == Row::Hard { 80 } else { 40 },
            min,
            onfire.len(),
            first_hit,
            fmt_events(&ev)
        );
        assert!(
            late.is_empty(),
            "vanilla {}: no on_fire event may arrive later than burn_expiry+{} \
             (last ignition ≤ burn_expiry; episode damage ends ≤ ignition+{}; \
             +4 tick-order margin). Late events {:?} (expiry {}):\n{}",
            row.name(),
            row.bound(),
            if row == Row::Hard { 61 } else { 21 },
            late,
            burn_expiry,
            fmt_events(&ev)
        );
        // Fire-flag channel (read from the OBSERVER: the victim's own
        // shared flags are never delivered to the victim — TrackedEntity.
        // updatePlayer skips self): the idx-0 bit-0x01 ON transition is the
        // direct ignite evidence, and the final OFF must arrive inside the
        // window (guaranteed: OFF <= ignition+80 <= burn_expiry+81 < window
        // end) and not outrun the expiry bound.
        let sets = flags.iter().filter(|(_, on)| *on).count();
        assert!(
            sets >= 1,
            "vanilla {}: the victim's FLAG_ONFIRE must be set at least once as \
             seen by the observer (direct ignite evidence, entity-data idx 0 \
             bit 0x01, Entity.java:603; observer channel: ServerEntity pairing \
             + dirty sync):\n{}",
            row.name(),
            fmt_events(&obs_ev)
        );
        let last_off = flags
            .iter()
            .rev()
            .find(|(_, on)| !*on)
            .map(|(t, _)| *t)
            .unwrap_or_else(|| {
                panic!(
                    "vanilla {}: the fire must EXTINGUISH inside the window — the \
                     observer never saw the victim's FLAG_ONFIRE go OFF (last ON \
                     at ignition; OFF = ignition+79/80 HARD, +39/40 NORMAL, all \
                     <= burn_expiry+81 < window end):\n{}",
                    row.name(),
                    fmt_events(&obs_ev)
                )
            });
        assert!(
            last_off <= burn_expiry + row.flag_bound(),
            "vanilla {}: the final FLAG_ONFIRE OFF must land by \
             burn_expiry+{} (ignition+79/80 HARD, +39/40 NORMAL, ignition <= \
             expiry+1, +3 margin); got {last_off} vs expiry {}:\n{}",
            row.name(),
            row.flag_bound(),
            burn_expiry,
            fmt_events(&obs_ev)
        );
    }

    // Scene persistence: the zombie survived its own burn fixture and is
    // still tracked (positive control against a silently dead scene).
    assert!(
        c.st().entities.contains_key(&zid),
        "PRECONDITION: the zombie must still be tracked at the window end \
         (burn fixture costs {} HP of fire damage; nothing else damages it):\n{}",
        row.burn_ticks() / 20,
        fmt_events(&c.events_since(mark0))
    );
    c.assert_healthy();
    obs.assert_healthy();
}

dual! {
    burning_zombie_melee_hit_ignites_the_player_on_hard => sc_ignite_hard();
    burning_zombie_melee_hit_ignites_the_player_on_normal => sc_ignite_normal();
    burning_zombie_melee_hit_never_ignites_the_player_on_easy => sc_ignite_easy();
}
