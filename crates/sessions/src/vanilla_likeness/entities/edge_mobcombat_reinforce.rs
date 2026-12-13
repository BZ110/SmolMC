//! `edge_mobcombat` F4 — zombie reinforcements on hurt (hard-only, gated by
//! the SPAWN_REINFORCEMENTS_CHANCE attribute and `isSpawningMonsters`), with
//! the F19 gamerule dependencies (`spawn_mobs` ∧ `spawn_monsters`) surfaced
//! as deterministic negative rows. Awaiting validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/monster/zombie/Zombie.java` `hurtServer` (:246-295):
//!   after `super.hurtServer` returned true, the reinforcement block runs
//!   when ALL of:
//!   (1) `target != null` — `getTarget()`, else `source.getEntity() instanceof
//!       LivingEntity`; the shipped trigger is a PLAYER melee hit, so the
//!       fallback leg is itself satisfied (cause = player) — the rows still
//!       wait for the first zombie melee hit as in-scenario evidence of the
//!       acquired-target path;
//!       zombie melee hit as in-scenario evidence);
//!   (2) `level.getDifficulty() == Difficulty.HARD` — the BASE enum, not
//!       `isHard()`/effective difficulty (`world/Difficulty.java:14`:
//!       PEACEFUL 0 / EASY 1 / NORMAL 2 / HARD 3);
//!   (3) `random.nextFloat() < getAttributeValue(Attributes.SPAWN_REINFORCEMENTS_CHANCE)`;
//!   (4) `level.isSpawningMonsters()` — `ServerLevel.java:1924-1926`:
//!       `SPAWN_MOBS ∧ SPAWN_MONSTERS` (`GameRules.java:72-73`; note the 26.3
//!       names — the older `doMobSpawning`/`spawningReinforcements` ids do
//!       not exist in this build).
//!   On success: up to `REINFORCEMENT_ATTEMPTS = 50` candidate positions
//!   `(floor(x)+dx, floor(y)+dy, floor(z)+dz)` with each offset
//!   `Mth.nextInt(random, 7, 40) · Mth.nextInt(random, -1, 1)` (both
//!   inclusive — `Mth.java:140-142`), each requiring
//!   `SpawnPlacements.isSpawnPositionOk` + `checkSpawnRules(REINFORCEMENT)`,
//!   `!hasNearbyAlivePlayer(x,y,z,7.0)`, `isUnobstructed`, `noCollision` and
//!   no liquid in the AABB (:275-283). The FIRST success: `setPos((double) xt,
//!   (double) yt, (double) zt)` — INTEGRAL coordinates (:274) — then
//!   `setTarget(target)`, `finalizeSpawn(..., REINFORCEMENT, null)`,
//!   `addFreshEntityWithPassengers`, and the charge modifiers: the CALLER's
//!   chance loses 0.05 permanently (`REINFORCEMENT_CALLER_CHARGE_ID`,
//!   :279-284) and the CALLEE gains −0.05 (`ZOMBIE_REINFORCEMENT_CALLEE_CHARGE`,
//!   :77/:285). Both attributes are non-syncable (`Attributes.java:43`), so
//!   the charge decay is NOT wire-observable — documented as uncovered.
//! - The chance attribute: registry default 0.0, range [0,1]
//!   (`Attributes.java:43`); a zombie WITHOUT the NBT-summon path gets
//!   `randomizeReinforcementsChance()` at finalizeSpawn:
//!   `setBaseValue(random.nextDouble() * 0.10000000149011612)`
//!   (`Zombie.java:521-523`, called from `handleAttributes:501`) — uniform
//!   [0, 0.1). The NBT summon variant skips finalizeSpawn
//!   (`SummonCommand.java:38-45`, `finalize=false`), leaving 0.0. These rows
//!   summon WITHOUT NBT (finalize runs) and then pin the base via
//!   `/attribute ... base set 1.0` (stock) so every hurt executes the 50-
//!   attempt loop deterministically; `base get` read-back witnesses the pin.
//!   SmolMC has NO `/attribute` handler (`commands/mod.rs:352-418` HANDLERS;
//!   the committed reds `world::commands_matrix::attribute_base_*` are the
//!   documented MISSING family) — its legs run unpinned and assert the same
//!   vanilla contract.
//! - Flat-profile feasibility of the 50 attempts (all derived): the zombie
//!   stands on grass (y63, surface y64); candidate y = 64 requires the y
//!   offset sign roll 0 (P=1/3 per attempt, `Mth.nextInt(-1,1)`); ±[7,40]
//!   y-offsets land in the void (y24..57, no ground) or open air (y71..104)
//!   and fail `SpawnPlacementTypes.ON_GROUND.isSpawnPositionOk` (:28-40:
//!   valid spawn block below, empty position+above, world border). Light:
//!   `Monster.isDarkEnoughToSpawn` (:87-102) at night — SKY layer 15 passes
//!   `> rand(32)` with P=17/32; block-light limit 0
//!   (`data/minecraft/dimension_type/overworld.json`
//!   `monster_spawn_block_light_limit: 0`) passes on the open surface; the
//!   raw brightness max(block 0, sky 15 − skyDarken 11) = 4
//!   (`Level.java:524` skyDarken = 15 − SKY_LIGHT_LEVEL; night value 4.0 =
//!   15·0.26667, `Timelines.java:30,61-63`) passes `≤ uniform[0,7]` with
//!   P=1/2. `hasNearbyAlivePlayer(·,7.0)` excludes candidates near the
//!   player (≈half). Estimated P(a candidate passes) ≈ 0.04-0.05 → per-hurt
//!   P(spawn) over 50 attempts ≈ 0.87-0.92; over 15 pinned rounds the
//!   disclosed miss bound is ≈ 0.13^15 ≈ 5e-14 even at the pessimistic end
//!   (measured P is re-witnessed by the stock run).
//! - Natural-spawn attribution: `NaturalSpawner.java:194-195,271` always
//!   place natural mobs at `x+0.5, z+0.5` (half-integral), while a
//!   reinforcement AddEntity is exactly integral at y=64 — the rows'
//!   `reinforcement_adds` signature, so the `natural: true` scene (spawn
//!   gamerules at defaults, as the gate requires) cannot contaminate it.
//! - Trigger: PLAYER MELEE HITS (attack packets), not `/damage`. The first
//!   design used `/damage @e[...]` (`DamageCommand.java:27-46` →
//!   `hurtServer(generic)`), but SmolMC resolves `@e`/`type=` against PLAYERS
//!   ONLY — "SmolMC keeps no selectable non-player entity directory for
//!   commands yet" (`crates/sessions/src/commands/selector.rs:1-8`) — so the
//!   command could never target a mob there (observed:
//!   `argument.entity.notfound.entity`, run mobcombat_smol1). Melee hits are
//!   backend-uniform: each landed hit is a `hurtServer` entry whose DamageSource
//!   `cause` IS the player — a LivingEntity — which independently satisfies the
//!   gate's `source.getEntity() instanceof LivingEntity` target fallback
//!   (`Zombie.java:250-253`), on top of the acquisition wait below. Hit
//!   landing is proven per row by `player_attack` DamageEvents (cause = the
//!   player) counted against the round budget. The 11-tick round gap clears
//!   the victim damage window (`LivingEntity.java:1293-1307`; the cooldown
//!   decrements every tick for non-players, :472-473, so 20 → 9 ≤ 10 at the
//!   next round); bare-hand damage
//!   ≈ 0.984/hit after the zombie's ARMOR 2.0 (realArmor clamp 0.2·A,
//!   `CombatRules.java:20-52`; the 7.0→6.888 witness is
//!   `lifecycle_deep.rs:671`), so 15 rounds cost ≈ 14.8 of the zombie's 20 HP
//!   and the negative rows 10. The bare-hand premise needs one fixture step:
//!   SmolMC rig players join with a DEFAULT KIT (`Inventory::default`
//!   `crates/sessions/src/inventory.rs:208-217`: IronSword in the main
//!   hand — 6.0 base ⇒ 5.904/hit after armor, which killed the zombie by
//!   round 4 in run mobcombat_smol2diag2), so every row runs `/clear`
//!   first (backend-uniform; stock players are already empty and reply
//!   `clear.failed.single`, which the helper accepts).
//!
//! PATH: player attack packet → `handleAttack` (3.0-block buffer,
//!   `ServerGamePacketListenerImpl.java:2080-2091`, no aim check) →
//!   `Zombie.hurtServer` → super (LivingEntity window + armor) →
//!   gate (1)-(4) → 50-attempt positional search →
//!   `addFreshEntityWithPassengers` → AddEntity (+ SetEquipment/UpdateAttributes
//!   pairing for the new zombie) to trackers.
//!
//! EXPECT: HARD + pinned 1.0 + rules default: ≥1 integral-coordinate
//!   y=64.0 zombie AddEntity (id ≠ the original) within 15 rounds. EASY /
//!   NORMAL / `spawn_monsters false` / `spawn_mobs false` / pinned 0.0:
//!   EXACTLY ZERO such AddEntities while every melee round LANDED
//!   (player_attack DamageEvents == the round budget) and the zombie landed
//!   ≥1 melee hit on the player before the rounds (the trigger evidence for
//!   the negative rows).
//! WHY: gates (2)-(4) are boolean short-circuits before any RNG; the pinned
//!   attribute removes the [0,0.1) roll uncertainty on stock; the integral
//!   vs half-integral coordinate signature makes the positive attribution
//!   deterministic against natural spawns; the per-row landed-hit count keeps
//!   every negative row non-vacuous (the trigger demonstrably fired).
//! DETECTS: reinforcements without the HARD gate; ignoring the attribute;
//!   ignoring either gamerule; firing on a targetless hurt; wrong spawn
//!   coordinates (e.g. half-integral like natural spawns); a hurt that never
//!   reaches the block (window-suppressed rounds would fail the success
//!   replies).
//! LIMITS: the per-candidate probability chain above is an ESTIMATE from the
//!   source gates (light RNG per attempt included) — the stock run is the
//!   witness; a miss would surface as the ≥1 failure and be re-run per the
//!   documented flake protocol. The 0.625% leader-zombie roll
//!   (`handleAttributes:508-517`, `specialMul·0.05` = 0.125·0.05 on a fresh
//!   HARD world) adds a permanent +[0.5,0.75) chance modifier that a
//!   `base set 0.0` pin does NOT remove — the R6 row probes the zombie's
//!   first synced health (>20 ⇒ leader ⇒ documented re-run). The caller
//!   charge decay (−0.05/hurt, non-syncable) and the callee modifier are not
//!   wire-observable — uncovered, documented. Reinforcement baby/jockey
//!   rolls (5%) do not change the kind or the coordinate signature.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, out};

use super::edge_drops_support::clear;
use super::edge_mobcombat_support::*;
use super::edge_spawn_support::{OP, dual, ok, show, summon};

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// HARD, chance pinned to 1.0 (stock): the positive row.
    HardPinned,
    /// EASY default, pinned: the enum-gate negative.
    EasyPinned,
    /// NORMAL, pinned: the enum-gate negative.
    NormalPinned,
    /// HARD, pinned, `gamerule spawn_monsters false`: the isSpawningMonsters
    /// leg-2 negative.
    SpawnMonstersOff,
    /// HARD, pinned, `gamerule spawn_mobs false`: the isSpawningMonsters
    /// leg-1 negative.
    SpawnMobsOff,
    /// HARD, chance pinned to 0.0: the attribute-consumption negative
    /// (proves the gate reads the attribute at hurt time).
    ChanceZero,
}

impl Mode {
    fn difficulty(&self) -> Option<(&'static str, u8)> {
        match self {
            Mode::HardPinned | Mode::SpawnMonstersOff | Mode::SpawnMobsOff | Mode::ChanceZero => {
                Some(("hard", 3))
            }
            Mode::NormalPinned => Some(("normal", 2)),
            Mode::EasyPinned => Some(("easy", 1)),
        }
    }
    fn pin(&self) -> Option<&'static str> {
        match self {
            Mode::ChanceZero => Some("0.0"),
            Mode::HardPinned
            | Mode::EasyPinned
            | Mode::NormalPinned
            | Mode::SpawnMonstersOff
            | Mode::SpawnMobsOff => Some("1.0"),
        }
    }
    /// The gate this row exercises, named in every failure message.
    fn gate(&self) -> &'static str {
        match self {
            Mode::HardPinned => "none blocked (the positive row)",
            Mode::EasyPinned => "the HARD enum gate (Zombie.java:256)",
            Mode::NormalPinned => "the HARD enum gate (Zombie.java:256)",
            Mode::SpawnMonstersOff => {
                "isSpawningMonsters: SPAWN_MONSTERS false (ServerLevel.java:1924-1926)"
            }
            Mode::SpawnMobsOff => {
                "isSpawningMonsters: SPAWN_MOBS false (ServerLevel.java:1924-1926)"
            }
            Mode::ChanceZero => {
                "the chance roll: base 0.0 makes nextFloat() < 0.0 impossible (Zombie.java:257)"
            }
        }
    }
}

/// Positive-row melee budget: 15 rounds × (approach + attack + 11 ticks) —
/// ≈14.8 HP of bare-hand damage keeps the zombie alive (5.2 HP left), and
/// the stock health insurance + resistance keep the player alive through the
/// zombie's counter-attacks and any reinforcement they add.
const ROUNDS_POS: usize = 15;
/// Negative-row budget: 10 rounds ≈ 9.8 HP — the deterministic gates need no
/// more hurt entries, and the count is itself the non-vacuity evidence.
const ROUNDS_NEG: usize = 10;

async fn sc_reinforce(b: &Backend, mode: Mode) {
    // natural: true — the gate needs BOTH spawn gamerules at their defaults
    // (or explicitly false for the two rule rows); the integral-coordinate
    // signature keeps natural spawns out of the assertions.
    let c = scene(b, true).await;
    // BARE-HAND FIXTURE: SmolMC rig players join with a DEFAULT KIT
    // (`Inventory::default`: IronSword in the main hand —
    // `crates/sessions/src/inventory.rs:208-217`, slots[36] with
    // selected=0 ⇒ `main()`), which lands 6.0·0.984 = 5.904 per hit and
    // kills the zombie by round 4 (observed: run mobcombat_smol2diag2).
    // `/clear` (edge_drops_support::clear; accepts `clear.failed.single`
    // for the already-empty stock players) makes both backends bare-hand,
    // matching the ≈0.984/hit survival arithmetic below.
    clear(b, &c, OP).await;
    if let Some((name, id)) = mode.difficulty() {
        set_difficulty(b, &c, name, id).await;
    }
    let mark0 = c.mark();

    // Summon WITHOUT NBT: the stock finalize path runs
    // `randomizeReinforcementsChance` (Zombie.java:501,521-523) so the
    // attribute exists exactly as a naturally spawned zombie would have it,
    // before the pin overwrites the base.
    let s = summon(b, &c, ZOMBIE, ZOMBIE_POS, "").await;
    let zid = s.id;

    if b.is_stock() {
        // Reinforcements that spawn ADD attackers — the melee-round window
        // must not be able to kill the victim regardless of spawn count.
        stock_health_insurance(b, &c).await;
        // Leader probe (R6 only): a leader carries MAX_HEALTH +[1,4)·100%
        // and setHealth(max) (Zombie.java:508-517) — its first synced health
        // (entity-data idx 9) is > 20, and its permanent +[0.5,0.75) chance
        // modifier would defeat a 0.0 pin.
        if mode == Mode::ChanceZero {
            b.tick(2).await;
            if let Some(h) = first_health(&c.events_since(mark0), zid) {
                assert!(
                    h <= 20.0001,
                    "PRECONDITION: the R6 zombie must NOT be a leader (health {h} > 20 \
                     ⇒ Zombie.handleAttributes:508-517 leader roll, 0.625% on a fresh \
                     HARD world — its permanent +[0.5,0.75) chance modifier defeats the \
                     0.0 pin; documented re-run):\n{}",
                    show(&[s.feedback.clone()])
                );
            }
        }
        // Pin the chance attribute and witness the pin with a `base get`
        // read-back (AttributeCommand.java:117-155).
        let sel = "@e[type=minecraft:zombie,limit=1,sort=nearest]";
        let pin = mode.pin().expect("every mode pins");
        ok(
            b,
            &c,
            &format!("attribute {sel} minecraft:spawn_reinforcements base set {pin}"),
            "commands.attribute.base_value.set.success",
        )
        .await;
        let (text, _) = ok(
            b,
            &c,
            &format!("attribute {sel} minecraft:spawn_reinforcements base get"),
            "commands.attribute.base_value.get.success",
        )
        .await;
        let shown = show(&[text]);
        assert!(
            shown.contains(pin),
            "PRECONDITION: the pinned chance base must read back {pin}; got {shown}"
        );
    }

    // The rule negatives flip AFTER the pin so the only difference from the
    // positive row is the gamerule itself.
    match mode {
        Mode::SpawnMonstersOff => {
            ok(
                b,
                &c,
                "gamerule spawn_monsters false",
                "commands.gamerule.set",
            )
            .await;
        }
        Mode::SpawnMobsOff => {
            ok(b, &c, "gamerule spawn_mobs false", "commands.gamerule.set").await;
        }
        _ => {}
    }

    // Trigger evidence #1: the zombie acquires the player and swings —
    // `target != null` (gate 1) demonstrably holds for every later hurt.
    let mob_attack = damage_type_id(&c, "minecraft:mob_attack");
    let me = c.entity();
    b.until(
        &c,
        300,
        "the zombie's first melee hit on the player",
        move |st| !zombie_melee_hits(&st.events[mark0..], me, mob_attack, zid).is_empty(),
    )
    .await;

    // Trigger evidence #2: every melee round must LAND — a `player_attack`
    // DamageEvent on the zombie with cause = the player, counted against the
    // round budget (an out-of-reach or window-suppressed hit produces no
    // event; `hurtServer` never runs and the gate is never entered).
    let player_attack = damage_type_id(&c, "minecraft:player_attack");
    let rounds = if mode == Mode::HardPinned {
        ROUNDS_POS
    } else {
        ROUNDS_NEG
    };
    for _ in 0..rounds {
        // Re-approach from the zombie's fresh synced position (the
        // charged_strike geometry of edge_loot2_support:174-199: 1.0 block
        // west, always the player's current y).
        // NOTE: the diagnostic dump must run AFTER the `st` guard's scope —
        // `events_since` locks ClientState and the harness deadlock guard
        // (harness/mod.rs:108-117) panics on a re-entrant lock.
        let tracked = {
            let st = c.st();
            st.entities.get(&zid).map(|e| e.pos)
        };
        let zp = match tracked {
            Some(p) => p,
            None => {
                let ev = c.events_since(mark0);
                panic!(
                    "PRECONDITION: zombie #{zid} tracked before a melee round \
                     (DIAGNOSTIC DUMP):\n{}",
                    fmt_all(&ev)
                );
            }
        };
        // The player's OWN y, never the zombie's (edge_loot2_support
        // charged_strike rationale): the strike knocks the zombie airborne,
        // and chasing its y would leave the player mid-air with a false
        // on-ground report against the movement validation. The rig player
        // stays grounded on the y64 surface plane throughout.
        let py = c.st().position.map_or(zp[1], |pp| pp[1]);
        b.move_player(&c, OP, [zp[0] - 1.0, py, zp[2]], Some((0.0, 0.0)))
            .await;
        c.send_all(vec![out::attack(zid), out::client_tick_end()]);
        b.tick(ROUND_GAP_TICKS).await;
    }
    b.quiet().await;
    let ev = c.events_since(mark0);
    let landed = ev
        .iter()
        .filter(|e| {
            matches!(
                &e.pkt,
                Cb::DamageEvent { id, source_type, cause, .. }
                    if *id == zid && *source_type == player_attack && *cause == me
            )
        })
        .count();
    assert_eq!(
        landed,
        rounds,
        "vanilla: every one of the {rounds} melee rounds must land — {rounds} \
         player_attack DamageEvents on the zombie #{zid} with cause = the player \
         (each is a hurtServer entry, Zombie.java:246); got {landed} — an \
         out-of-reach attack or a damage-window suppression (11-tick gap vs \
         cooldown 20, LivingEntity.java:1293-1307) would show here:\n{}",
        fmt_all(&ev)
    );
    let adds = reinforcement_adds(&ev, vanilla_zombie_kind(), zid);

    if mode == Mode::HardPinned {
        assert!(
            !adds.is_empty(),
            "vanilla HARD: {rounds} landed melee hits with chance pinned \
             to 1.0 and both spawn gamerules at their defaults must run the \
             50-attempt positional search per hurt (Zombie.java:256-295) and \
             materialise ≥1 reinforcement — an AddEntity of a zombie at \
             INTEGRAL x/z and y=64.0 (setPos of int candidates, :267-274; \
             natural spawns are always half-integral, NaturalSpawner.java:194-195) \
             other than the original #{zid}; got none:\n{}",
            fmt_all(&ev)
        );
    } else {
        assert!(
            adds.is_empty(),
            "vanilla {}: {} landed hits must NOT produce a reinforcement; \
             got {} integral-coordinate zombie AddEntity row(s) {:?}:\n{}",
            mode.gate(),
            rounds,
            adds.len(),
            adds,
            fmt_all(&ev)
        );
    }

    // Scene persistence: the original zombie survived the round budget and
    // is still tracked.
    assert!(
        c.st().entities.contains_key(&zid),
        "PRECONDITION: the original zombie #{zid} must still be tracked after \
         {rounds} bare-hand rounds (≈{} HP lost to armor-reduced 1.0 hits):\n{}",
        (rounds as i32) - (rounds as i32) / 16,
        fmt_all(&ev)
    );
    c.assert_healthy();
}

/// `vanilla::entity_type("zombie")` kept in one place so every row pins the
/// same registry id.
fn vanilla_zombie_kind() -> i32 {
    crate::vanilla_likeness::vanilla::entity_type(ZOMBIE)
}

/// Full event dump for failure messages (re-exported through the support
/// module's fmt_events import).
fn fmt_all(ev: &[crate::vanilla_likeness::harness::Event]) -> String {
    crate::vanilla_likeness::harness::fmt_events(ev)
}

dual! {
    damaged_zombie_on_hard_spawns_a_reinforcement => sc_reinforce(Mode::HardPinned);
    no_reinforcements_on_easy_despite_ten_hits => sc_reinforce(Mode::EasyPinned);
    no_reinforcements_on_normal_despite_ten_hits => sc_reinforce(Mode::NormalPinned);
    spawn_monsters_gamerule_blocks_reinforcements => sc_reinforce(Mode::SpawnMonstersOff);
    spawn_mobs_gamerule_blocks_reinforcements => sc_reinforce(Mode::SpawnMobsOff);
    zero_reinforcement_chance_attribute_blocks_spawns => sc_reinforce(Mode::ChanceZero);
}
