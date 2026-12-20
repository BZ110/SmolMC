//! `edge_loot2` behavioural scenarios (scout row I1): death-loot contracts
//! the `loot_xp_matrix.rs` 9-species wire matrix does NOT pin, driven through
//! the real servers and asserted against the `edge_loot2_rows.rs` oracle
//! (generated from `unz/data/minecraft/loot_table/entities/*.json`).
//!
//! Families covered here:
//! - COUNT-DISTRIBUTION bounds for the three SmolMC hostiles whose hardcoded
//!   drops in `replication/mobs.rs:173-175` cannot express the vanilla
//!   `set_count` uniform ranges (zombie/skeleton/creeper floor 0, caps 2):
//!   48 per-round charged sword kills over spread positions, one event
//!   window per round (portable vehicle — the `@e[type=...]` kill selector is
//!   a KNOWN MISSING SmolMC path; statistical bands, never one RNG outcome);
//! - the `killed_by_player` gate pair (breeze: `/kill` drops nothing vs a
//!   player kill drops 1..=2 rods — deterministic, both directions);
//! - looting APPLICATION with a deterministic floor (breeze + Looting III:
//!   count in [4,8] — impossible without the enchantment; closes the
//!   `combat/edge_enchant_items.rs` LIMITS "a missing Looting bonus passes
//!   these rows" for a non-vacuous bound) and the statistical cow variant;
//! - the baby-pig gate (`shouldDropLoot`/`shouldDropExperience` =
//!   `!isBaby()`, an Animal — LivingEntity.java:588-594) with an adult
//!   control proving the window is non-vacuous, and the MONSTER override
//!   counterpart: a baby zombie drops zombie.json loot + the baby-scaled
//!   12 XP (Monster.java:121-128; Zombie.java:179-186) — the first-run
//!   stock witness proved a zero-drop expectation is WRONG for monsters;
//! - `random_chance_with_enchanted_bonus` band (shulker 50%: 3..=17 of 20);
//! - the sheep colour→wool alternatives mapping on death (red dye -> red_wool).
//!
//! DEDUP: `loot_xp_matrix.rs` pins the 9-species per-kill ranges, the
//! fall-death gated negatives, the baby-COW gate and the equipment-XP bonus;
//! `combat/edge_enchant_items.rs` pins Fire Aspect smelting and the Looting
//! cow BOUNDS ([1,3+L]/[0,2+L] single kill — vacuously true without looting);
//! `edge_spawn_nbt.rs::drop_chances_under_*` pins equipment drop chances;
//! `edge_drops_items.rs` pins /kill loot spawn mechanics and the cow no-orb
//! negative; `edge_spawn_kill.rs` pins /kill removal packets. None of those
//! facts is re-asserted here; the citations in each doc block say what is
//! complementary.
//!
//! RNG discipline: every statistical assertion is a binomial band with a
//! documented per-kill probability and a failure probability < 0.1% on the
//! vanilla side; the SmolMC side fails deterministically (the hardcoded drops
//! cannot produce the asserted vanilla outcomes at any seed).
//!
//! Status: Awaiting validation. Designed reds stay red — they are defect
//! reports, never weakened or ignored.

use super::edge_drops_support::place;
use super::edge_loot2_support::{
    assert_baby, await_batch_deaths, equip_enchanted, item_count, kill_all, orb_count,
    orb_xp_total, spread_positions, sword_kill, sword_kill_rounds, wool_meta,
};
use super::edge_spawn_support::{
    Env, OP, dropped_items, dual, hold, ok, setup, slot36, summon, summon_batch,
};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, out};

/// 48 kills per distribution row: per-kill P(count=0) = P(count=2) = 1/3 for
/// the uniform [0,2] set_count; Binomial(48, 1/3) has mean 16, std 3.266;
/// P(X <= 4) = 0.00516% EXACT per statistic (four statistics in the skeleton
/// row: union bound ≈ 0.021%).
const DIST_N: usize = 48;
/// Band floor for the distribution rows (see DIST_N).
const DIST_BAND: usize = 5;

// ============================================================================
// 1-3. Count-distribution rows: zombie / skeleton / creeper.
// ============================================================================

/// VANILLA: `unz/data/minecraft/loot_table/entities/zombie.json` pool 0:
///   `rotten_flesh`, `set_count` uniform [0,2] INCLUSIVE
///   (`providers/number/ints/UniformGenerator.java:19-21` ->
///   `util/Mth.java:140-141`) + `enchanted_count_increase` looting [0,1]
///   (no enchantment here => level == 0 early return, unchanged,
///   `EnchantedCountIncreaseFunction.java:75-77`), rolls 1, UNGATED; a zero
///   count spawns NO entity (`Entity.spawnAtLocation` returns null for an
///   empty stack, `Entity.java:2430-2433`). A charged player sword hit routes
///   through `Player.attack` -> `die` -> `dropAllDeathLoot`
///   (`LivingEntity.java:1649-1660`): the ungated pool 0 rolls, and player
///   credit ARMS the gated rare pool 2 (2.5% unenchanted,
///   `random_chance_with_enchanted_bonus` level 0), so iron_ingot/carrot/
///   potato are vanilla-legal tolerances; the disc pool 3 stays dark —
///   `music_disc_lava_chicken` (`zombie.json:138-166`) needs a BABY zombie
///   RIDING a chicken (killed_by_player + this is_baby + vehicle
///   entity_type=chicken); the `#minecraft:skeletons` ATTACKER gate is the
///   CREEPER disc pool (`creeper.json:32-48`), not this one.
/// PATH: summon 48 NoAI zombies on a spread grid -> one round per zombie:
///   charged sharpness-V netherite sword kill, settle, ONE event window for
///   that round. The sword vehicle is portable: the `@e[type=...]` kill
///   selector is a KNOWN MISSING SmolMC path (ENT-edge_sync-02/
///   ENT-edge_drops-02). Attribution is per ROUND, not per position —
///   SmolMC ignores NoAI (its summon handler parses no NBT) so a victim can
///   wander before it dies, and the per-round window keeps the count exact
///   at any drift (the rounds also bound each victim's lifetime to ~90
///   ticks).
/// EXPECT: over 48 kills: drops subset of {rotten_flesh, iron_ingot, carrot,
///   potato}, rotten_flesh count <= 2 per kill, at least 5 kills dropped ZERO
///   rotten flesh and at least 5 dropped exactly 2. SmolMC's
///   `replication/mobs.rs:173` drops `1 + rng[0] % 2` (1..=2) at EVERY death
///   — the zero-floor red is deterministic on SmolMC at any seed.
/// WHY: Binomial(48, 1/3) bands (DIST_N/DIST_BAND docs): vanilla-side failure
///   probability ~ 0.0103% (two statistics x 0.00516%); SmolMC-side failure
///   of the floor assertion is
///   probability 1 (it can never drop 0).
/// DETECTS: a hardcoded floor of 1 (SmolMC today), counts above the uniform
///   cap, drops outside the table's item set, loot that never spawns.
/// LIMITS: creative rig — SmolMC excludes non-survival players from mob
///   targeting (`replication/mobs.rs:790-800`: `game.mode != 0` is not a
///   target) and stock NoAI creepers cannot swell (swell is goal-driven,
///   `SwellGoal.java:18-23`), so neither backend can trigger an explosion
///   here; wander drift on SmolMC is absorbed by the per-round attribution.
async fn sc_zombie_dist(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    // Charged-sword arithmetic (grounded): the ATTACK_DAMAGE attribute =
    // player base 1.0 (Player.java:210 createAttributes adds
    // Attributes.ATTACK_DAMAGE 1.0D) + the sword's ADD_VALUE modifier
    // attackDamageBaseline 3.0 + attackDamageBonus 4.0: Items.java:1327
    // `.sword(ToolMaterial.NETHERITE, 3.0F, -2.4F)` — 3.0F is the
    // attackDamageBaseline argument (Item.java:538 `sword(material,
    // attackDamageBaseline, attackSpeedBaseline)`; -2.4F is the attack
    // speed baseline), and ToolMaterial.createSwordAttributes combines
    // `attackDamageBaseline + this.attackDamageBonus`
    // (ToolMaterial.java:50-51; the NETHERITE bonus 4.0F is the record's
    // 4th component, ToolMaterial.java:20,28) => 1.0 + 3.0 + 4.0 = 8.0;
    // sharpness V adds Linear(1.0, 0.5).calculate(5) =
    // 1.0 + 0.5 * (5 - 1) = 3.0 (Enchantments.java:160
    // perLevel(1.0F, 0.5F); LevelBasedValue.java:122-131 Linear.calculate =
    // base + perLevelAboveFirst * (level - 1)); a fully charged hit scales
    // the base by 0.2 + 1^2*0.8 = 1.0 and the enchant portion by scale 1.0
    // (Player.java:924-927,1168-1171) => 11.0 per swing. A 20 HP zombie
    // dies in two swings (22 >= 20); max_hits=3 leaves one spare.
    equip_enchanted(b, &c, OP, "netherite_sword", &[("sharpness", 5)]).await;
    let positions = spread_positions(DIST_N);
    let rounds = sword_kill_rounds(b, &c, "zombie", &positions, 3).await;
    assert_eq!(rounds.len(), DIST_N, "one summon+kill round per position");
    let mut zero = 0usize;
    let mut two = 0usize;
    for (ri, ev) in rounds.iter().enumerate() {
        let items = dropped_items(ev);
        for (_, _, stack) in &items {
            let name = stack.name();
            assert!(
                name == "rotten_flesh"
                    || name == "iron_ingot"
                    || name == "carrot"
                    || name == "potato",
                "zombie.json allows rotten_flesh (pool0) plus the rare-pool \
                 items on a player kill (pool2); kill {ri} dropped {name} x{}",
                stack.count
            );
            if name == "rotten_flesh" {
                assert!(
                    stack.count <= 2,
                    "zombie rotten_flesh {} above the uniform cap 2 (zombie.json pool0 set_count [0,2])",
                    stack.count
                );
            }
        }
        let flesh: i32 = items
            .iter()
            .filter(|(_, _, s)| s.name() == "rotten_flesh")
            .map(|(_, _, s)| s.count)
            .sum();
        if flesh == 0 {
            zero += 1;
        }
        if flesh == 2 {
            two += 1;
        }
    }
    let ctx = format!("zero-drop kills: {zero}, two-drop kills: {two}");
    assert!(
        zero >= DIST_BAND,
        "vanilla zombie.json pool0 set_count uniform [0,2] gives P(count=0)=1/3 \
         per kill: over {DIST_N} kills (Binomial mean 16) at least {DIST_BAND} \
         kills must drop NO rotten flesh — SmolMC's mobs.rs:173 always drops \
         1..=2; {ctx}"
    );
    assert!(
        two >= DIST_BAND,
        "vanilla zombie.json pool0 gives P(count=2)=1/3 per kill: over {DIST_N} \
         kills at least {DIST_BAND} kills must drop exactly 2; {ctx}"
    );
    c.assert_healthy();
}

/// VANILLA: `unz/data/minecraft/loot_table/entities/skeleton.json`: pool 0
///   `arrow` uniform [0,2] + looting, pool 1 `bone` uniform [0,2] + looting,
///   both rolls 1 and UNGATED — each pool independently spawns 0..=2 of its
///   item (zero => no entity, `Entity.java:2430-2433`).
/// PATH: as the zombie row (per-round charged sword kills, per-round windows;
///   skeleton.json has no player-gated pool, so the drop set is exactly
///   {arrow, bone}).
/// EXPECT: over 48 kills: drops subset of {arrow, bone}, each per-kill count
///   <= 2, and >= 5 kills dropped zero arrows, >= 5 dropped two arrows, >= 5
///   dropped zero bones, >= 5 dropped two bones. SmolMC's
///   `replication/mobs.rs:174` drops exactly one Bone + one Arrow at every
///   death — all four band assertions are deterministic reds there.
/// WHY: four Binomial(48, 1/3) bands; union-bound vanilla-side failure
///   ~ 0.021% (four statistics x 0.00516%; see DIST_N).
/// DETECTS: fixed 1/1 drops (SmolMC today), counts above cap, unexpected
///   items.
/// LIMITS: as the zombie row.
async fn sc_skeleton_dist(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    equip_enchanted(b, &c, OP, "netherite_sword", &[("sharpness", 5)]).await;
    let positions = spread_positions(DIST_N);
    let rounds = sword_kill_rounds(b, &c, "skeleton", &positions, 3).await;
    assert_eq!(rounds.len(), DIST_N, "one summon+kill round per position");
    let mut bone0 = 0usize;
    let mut bone2 = 0usize;
    let mut arrow0 = 0usize;
    let mut arrow2 = 0usize;
    for (ri, ev) in rounds.iter().enumerate() {
        let items = dropped_items(ev);
        for (_, _, stack) in &items {
            let name = stack.name();
            assert!(
                name == "arrow" || name == "bone",
                "skeleton.json allows only arrow/bone; kill {ri} dropped {name} x{}",
                stack.count
            );
            assert!(
                stack.count <= 2,
                "skeleton {name} {} above the uniform cap 2 (skeleton.json pools 0/1)",
                stack.count
            );
        }
        let sum_of = |want: &str| -> i32 {
            items
                .iter()
                .filter(|(_, _, s)| s.name() == want)
                .map(|(_, _, s)| s.count)
                .sum()
        };
        let (bone, arrow) = (sum_of("bone"), sum_of("arrow"));
        if bone == 0 {
            bone0 += 1;
        }
        if bone == 2 {
            bone2 += 1;
        }
        if arrow == 0 {
            arrow0 += 1;
        }
        if arrow == 2 {
            arrow2 += 1;
        }
    }
    let ctx = format!("bone0={bone0} bone2={bone2} arrow0={arrow0} arrow2={arrow2}");
    assert!(
        bone0 >= DIST_BAND,
        "vanilla skeleton.json pool1 bone uniform [0,2]: P(bone=0)=1/3 per kill — \
         at least {DIST_BAND} of {DIST_N} kills must drop NO bone; SmolMC's \
         mobs.rs:174 always drops exactly 1; {ctx}"
    );
    assert!(
        bone2 >= DIST_BAND,
        "vanilla skeleton.json pool1: P(bone=2)=1/3 — at least {DIST_BAND} of \
         {DIST_N} kills must drop exactly 2 bones; {ctx}"
    );
    assert!(
        arrow0 >= DIST_BAND,
        "vanilla skeleton.json pool0 arrow uniform [0,2]: P(arrow=0)=1/3 — at \
         least {DIST_BAND} of {DIST_N} kills must drop NO arrow; {ctx}"
    );
    assert!(
        arrow2 >= DIST_BAND,
        "vanilla skeleton.json pool0: P(arrow=2)=1/3 — at least {DIST_BAND} of \
         {DIST_N} kills must drop exactly 2 arrows; {ctx}"
    );
    c.assert_healthy();
}

/// VANILLA: `unz/data/minecraft/loot_table/entities/creeper.json` pool 0:
///   `gunpowder` uniform [0,2] + looting, rolls 1, UNGATED; pool 1 (the
///   skeleton-attacker music-disc tag) stays dark under a player swing (it
///   needs a `#minecraft:skeletons` ATTACKER entity). Zero count => no
///   entity (`Entity.java:2430-2433`).
/// PATH: as the zombie row. No explosion can occur on either backend: stock
///   NoAI creepers never swell (swell is goal-driven, `SwellGoal.java:18-23`
///   requires a target; `Creeper.tick` only advances an existing swellDir or
///   ignition, `Creeper.java:130-153`), and SmolMC excludes creative players
///   from mob targeting (`replication/mobs.rs:790-800`).
/// EXPECT: over 48 kills: drops subset of {gunpowder}, count <= 2 per kill,
///   >= 5 zero-drop kills and >= 5 two-drop kills, and no Explode packet.
///   SmolMC's `replication/mobs.rs:175` drops exactly one Gunpowder at every
///   death — both band assertions are deterministic reds there.
/// WHY: Binomial(48, 1/3) bands (~ 0.0103% vanilla-side failure: two
///   statistics x 0.00516%; see DIST_N).
/// DETECTS: fixed 1 drop (SmolMC today), above-cap counts, an exploding
///   creeper masking the loot window.
/// LIMITS: as the zombie row.
async fn sc_creeper_dist(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    equip_enchanted(b, &c, OP, "netherite_sword", &[("sharpness", 5)]).await;
    let positions = spread_positions(DIST_N);
    let rounds = sword_kill_rounds(b, &c, "creeper", &positions, 3).await;
    assert_eq!(rounds.len(), DIST_N, "one summon+kill round per position");
    let mut zero = 0usize;
    let mut two = 0usize;
    for (ri, ev) in rounds.iter().enumerate() {
        assert!(
            !ev.iter().any(|e| matches!(e.pkt, Cb::Explode { .. })),
            "no creeper may explode (NoAI on stock, creative rig on SmolMC) \
             at kill {ri}:\n{}",
            fmt_events(ev)
        );
        let items = dropped_items(ev);
        for (_, _, stack) in &items {
            assert_eq!(
                stack.name(),
                "gunpowder",
                "creeper.json pool0 only allows gunpowder; kill {ri} dropped {} x{}",
                stack.name(),
                stack.count
            );
            assert!(
                stack.count <= 2,
                "creeper gunpowder {} above the uniform cap 2 (creeper.json pool0)",
                stack.count
            );
        }
        let powder: i32 = items
            .iter()
            .filter(|(_, _, s)| s.name() == "gunpowder")
            .map(|(_, _, s)| s.count)
            .sum();
        if powder == 0 {
            zero += 1;
        }
        if powder == 2 {
            two += 1;
        }
    }
    let ctx = format!("zero-drop kills: {zero}, two-drop kills: {two}");
    assert!(
        zero >= DIST_BAND,
        "vanilla creeper.json pool0 gunpowder uniform [0,2]: P(0)=1/3 per kill — \
         at least {DIST_BAND} of {DIST_N} kills must drop NOTHING; SmolMC's \
         mobs.rs:175 always drops exactly 1; {ctx}"
    );
    assert!(
        two >= DIST_BAND,
        "vanilla creeper.json pool0: P(2)=1/3 — at least {DIST_BAND} of {DIST_N} \
         kills must drop exactly 2; {ctx}"
    );
    c.assert_healthy();
}

// ============================================================================
// 4-5. breeze: the killed_by_player gate pair + the looting floor.
// ============================================================================

/// VANILLA: `unz/data/minecraft/loot_table/entities/breeze.json` — ONE pool,
///   gated `killed_by_player`
///   (`predicates/LootItemKilledByPlayerCondition.java:26-28`: the context
///   must carry LAST_DAMAGE_PLAYER, set ONLY when
///   `lastHurtByPlayerMemoryTime > 0 && getLastHurtByPlayer() != null`,
///   `LivingEntity.dropFromLootTable` LivingEntity.java:1701-1714), entry
///   `breeze_rod` set_count uniform [1,2] + looting [1,2] (no enchantment
///   here), rolls 1. `/kill` routes through `genericKill` with NO entity
///   (`LivingEntity.java:319-322`) => the gate is dark => the breeze drops
///   NOTHING. A charged player kill sets the memory => the gate fires => the
///   rod spawns with count in [1,2] (`Entity.spawnAtLocation` offset 0,
///   `Entity.java:2430-2440`).
/// PATH: (A) summon NoAI breeze -> `/kill` -> death event but zero item
///   entities; (B) control: equip a sharpness-V netherite sword (11 damage,
///   `combat/edge_enchant_items.rs` KILLER precedent), charged-strike the
///   second breeze (30 HP, `world/entity/monster/breeze/Breeze.java:66`) ->
///   exactly one breeze_rod, count in [1,2], nothing else.
/// EXPECT: (A) death observed, `item_count == 0`; (B) one breeze_rod x(1..=2)
///   and no other item. Both halves deterministic — no RNG band.
/// WHY: (A) is the negative with its positive trigger (the death event proves
///   the kill ran in that window); (B) proves the window catches breeze drops
///   at all, so (A)'s emptiness is not vacuous.
/// DETECTS: a gated pool firing without player credit, a missing gate, an
///   out-of-range rod count, loot windows that silently observe nothing.
/// LIMITS: SmolMC cannot `/summon breeze` (the 21-kind `replication/mobs.rs:44-99`
///   MobKinds, `handlers.rs:1199-1201` + `from_name` :102-127) — its side of this dual
///   fails at the first summon precondition and is recorded as a MISSING
///   setup mask, never weakened. The rig is CREATIVE: breeze is a RANGED
///   hostile and a survival player next to it takes wind-charge hits during
///   the sword rounds; creative players are never mob targets on either
///   backend (`Player.canBeSeenAsEnemy` via `abilities.invulnerable`,
///   `Player.java:722-723` / `replication/mobs.rs:790-800`), and the
///   `killed_by_player` gate contract is gamemode-independent.
async fn sc_breeze_gate(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    // (A) /kill: no player credit -> the only pool must stay dark.
    let breeze = summon(b, &c, "breeze", [8.5, 64.0, 0.5], "{NoAI:1b}").await;
    let m = c.mark();
    ok(
        b,
        &c,
        "kill @e[type=minecraft:breeze]",
        "commands.kill.success.single",
    )
    .await;
    let ev = await_batch_deaths(b, &c, m, &[breeze.id], "the /killed breeze").await;
    assert_eq!(
        item_count(&ev),
        0,
        "breeze.json's ONLY pool is gated killed_by_player and /kill carries no \
         player credit (genericKill, LivingEntity.java:319-322): a /killed \
         breeze must drop NOTHING:\n{}",
        fmt_events(&ev)
    );
    // (B) control: the same window must CATCH a player-kill drop.
    equip_enchanted(b, &c, OP, "netherite_sword", &[("sharpness", 5)]).await;
    let breeze2 = summon(b, &c, "breeze", [-8.5, 64.0, 0.5], "{NoAI:1b}").await;
    let m2 = c.mark();
    sword_kill(b, &c, breeze2.id, 4).await;
    b.tick(3).await;
    let ev2 = c.events_since(m2);
    let items = dropped_items(&ev2);
    let rods: Vec<_> = items
        .iter()
        .filter(|(_, _, s)| s.name() == "breeze_rod")
        .collect();
    assert_eq!(
        items.len(),
        rods.len(),
        "only breeze_rod may drop (breeze.json has one pool): {items:?}"
    );
    assert_eq!(
        rods.len(),
        1,
        "the killed_by_player gate fired: exactly one breeze_rod entity \
         (rolls 1, single entry):\n{}",
        fmt_events(&ev2)
    );
    assert!(
        (1..=2).contains(&rods[0].2.count),
        "breeze_rod count {} outside the uniform [1,2] (breeze.json set_count)",
        rods[0].2.count
    );
    c.assert_healthy();
}

/// VANILLA: `unz/data/minecraft/loot_table/entities/breeze.json` pool 0:
///   `set_count` uniform [1,2] THEN `enchanted_count_increase`
///   (`enchantment: minecraft:looting`, `count` uniform [1.0,2.0], no limit).
///   `EnchantedCountIncreaseFunction.run` (:68-88; `hasLimit` is :64-66):
///   level = the killer's
///   looting level; addition = `Math.round(level * U[1,2))` -> for Looting
///   III: round(3 * [1,2)) in {3,4,5,6}; `ItemStack.grow` adds it. Total
///   count in [1+3, 2+6] = [4,8] — and ANY count <= 3 proves the enchantment
///   was ignored.
/// PATH: equip netherite sword with sharpness V + looting III (component
///   syntax read back from the authoritative inventory, see
///   `edge_loot2_support::equip_enchanted`), charged-strike a summoned NoAI
///   breeze (30 HP / 11 dmg = 3 swings).
/// EXPECT: exactly one breeze_rod entity with count in [4,8]; nothing else.
/// WHY: fully deterministic — the bounds hold for EVERY seed (the addition is
///   rounded into {3..6} whatever the float draw); a missing-looting
///   implementation yields <= 2 and fails.
/// DETECTS: looting ignored (SmolMC today for every species — `mobs.rs:140`
///   takes no weapon argument), looting applied from the wrong entity, a
///   wrong multiplier or rounding, an off-by-one in the provider range.
/// LIMITS: SmolMC cannot summon a breeze (setup mask, as the gate pair); on
///   stock the sword must be in the selected hotbar slot (the equip helper
///   selects slot 0 and reads the enchantment component back). Creative rig
///   for the same ranged-hostile safety as the gate pair; the looting count
///   contract is gamemode-independent.
async fn sc_breeze_looting(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    equip_enchanted(
        b,
        &c,
        OP,
        "netherite_sword",
        &[("sharpness", 5), ("looting", 3)],
    )
    .await;
    let breeze = summon(b, &c, "breeze", [8.5, 64.0, 0.5], "{NoAI:1b}").await;
    let m = c.mark();
    sword_kill(b, &c, breeze.id, 4).await;
    b.tick(3).await;
    let ev = c.events_since(m);
    let items = dropped_items(&ev);
    let rods: Vec<_> = items
        .iter()
        .filter(|(_, _, s)| s.name() == "breeze_rod")
        .collect();
    assert_eq!(
        items.len(),
        rods.len(),
        "only breeze_rod may drop (breeze.json has one pool): {items:?}"
    );
    assert_eq!(
        rods.len(),
        1,
        "exactly one breeze_rod entity:\n{}",
        fmt_events(&ev)
    );
    assert!(
        (4..=8).contains(&rods[0].2.count),
        "Looting III breeze_rod count {} outside [4,8]: base uniform [1,2] + \
         round(3 * U[1,2)) in {{3..6}} (breeze.json, \
         EnchantedCountIncreaseFunction.java:79,81); <= 3 means the looting \
         modifier was ignored",
        rods[0].2.count
    );
    c.assert_healthy();
}

// ============================================================================
// 6-7. Baby gates with an adult control.
// ============================================================================

/// VANILLA: `LivingEntity.shouldDropLoot` = `!isBaby() && MOB_DROPS` and
///   `shouldDropExperience` = `!isBaby()` (`LivingEntity.java:588-594`);
///   `dropAllDeathLoot` skips BOTH the loot table and the custom drops for a
///   baby (`LivingEntity.java:1649-1660`), and `dropExperience` awards orbs
///   only with player credit (`:1663-1668`). A summoned baby pig
///   (`Age < 0` -> `AgeableMob.setAge`, `AgeableMob.java:175-184`; the NBT
///   summon runs `finalize = false`, `SummonCommand.java:46`, so nothing
///   randomises the pre-state) drops NOTHING and spawns NO orb even when the
///   killing blow is a player sword hit (full player credit).
/// PATH: equip the sharpness-V netherite sword -> adult control pig at
///   [8.5,64,0.5] -> charged sword kill -> >= 1 porkchop (pig.json pool0
///   uniform [1,3], guaranteed; SmolMC's mobs.rs:157-164 Porkchop 1..=3 also
///   satisfies the control) — the window catches pig drops; baby pig
///   (`{Age:-10000,NoAI:1b}`, baby flag index 16 = 1 verified from its
///   pairing data) at [-8.5,64,0.5] -> sword kill. The sword vehicle is
///   portable: the `@e[type=...]` kill selector is a KNOWN MISSING SmolMC
///   path (ENT-edge_sync-02/ENT-edge_drops-02), so a /kill control would
///   never reach the baby gate on that backend.
/// EXPECT: control: >= 1 item entity. Baby: death event present, ZERO item
///   entities, ZERO experience orbs.
/// WHY: the baby assertion is deterministic (a gate, not a distribution);
///   the control removes the vacuity risk of an empty window.
/// DETECTS: baby loot/orbs leaking (missing `!isBaby()` gate), a window that
///   observes nothing, `Age` NBT ignored (the SmolMC mask — its side fails
///   the baby-flag precondition, recorded as MISSING, never weakened).
/// LIMITS: `loot_xp_matrix::baby_cow_killed_drops_no_loot_and_no_experience`
///   pins the same gate for a BREED baby cow (breeding missing there); this
///   row pins it for the NBT-summonable pig with the flag read from the wire.
async fn sc_baby_pig(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    // Charged sword kills are the portable vehicle on BOTH backends (the
    // `@e[type=...]` kill selector is a KNOWN MISSING SmolMC path); one
    // sharpness-V netherite swing lands 11.0 (8.0 base + 3.0, see the zombie
    // row arithmetic), killing the 10 HP pig (Pig.java:98) in one hit —
    // max_hits=3 leaves two spare.
    equip_enchanted(b, &c, OP, "netherite_sword", &[("sharpness", 5)]).await;
    // Control: an adult pig MUST drop (proves the window catches pig drops).
    let adult = summon(b, &c, "pig", [8.5, 64.0, 0.5], "{NoAI:1b}").await;
    let m = c.mark();
    sword_kill(b, &c, adult.id, 3).await;
    let ev = await_batch_deaths(b, &c, m, &[adult.id], "the control pig").await;
    let items = dropped_items(&ev);
    assert!(
        !items.is_empty(),
        "PRECONDITION: the adult control pig must drop porkchop (pig.json pool0 \
         uniform [1,3] is guaranteed >= 1) — without it the baby negative below \
         is vacuous:\n{}",
        fmt_events(&ev)
    );
    assert!(
        items.iter().all(|(_, _, s)| s.name() == "porkchop"),
        "pig.json drops only porkchop: {items:?}"
    );
    // The baby.
    let baby = summon(b, &c, "pig", [-8.5, 64.0, 0.5], "{Age:-10000,NoAI:1b}").await;
    // Settle before the metadata read (edge_conv trap 12: packets following
    // the awaited AddEntity may not be pumped yet); Age -10000 keeps the
    // baby flag stable for ~10000 ageing ticks (AgeableMob.aiStep).
    b.tick(2).await;
    assert_baby(&c.events_since(0), baby.id, "baby pig");
    let m3 = c.mark();
    sword_kill(b, &c, baby.id, 3).await;
    let ev3 = await_batch_deaths(b, &c, m3, &[baby.id], "the baby pig").await;
    assert_eq!(
        item_count(&ev3),
        0,
        "a baby pig drops NOTHING (shouldDropLoot = !isBaby(), \
         LivingEntity.java:592-594; pig.json pool0 never rolls):\n{}",
        fmt_events(&ev3)
    );
    assert_eq!(
        orb_count(&ev3),
        0,
        "a player-killed baby pig spawns no orb (shouldDropExperience = \
         !isBaby(), LivingEntity.java:588-594,1663-1668):\n{}",
        fmt_events(&ev3)
    );
    c.assert_healthy();
}

/// VANILLA: `Zombie.readAdditionalSaveData` `IsBaby` -> `setBaby`
///   (`Zombie.java:378-384` -> `Zombie.setBaby`, `Zombie.java:187-199`:
///   `Zombie.DATA_BABY_ID` — the flag `Zombie.isBaby()` reads,
///   `Zombie.java:174-176`). THE KEY FACT: the LivingEntity `!isBaby()`
///   gates do NOT apply to monsters — `Monster.shouldDropLoot` =
///   `MOB_DROPS` only (`Monster.java:126-128`) and
///   `Monster.shouldDropExperience` = `true` (`Monster.java:121-123`); the
///   baby pig row (row 6, an Animal) is the true `!isBaby()`-gate witness.
///   A player-killed BABY zombie therefore drops zombie.json loot (pool 0
///   `rotten_flesh` uniform [0,2] ungated; pool 2 rare killed_by_player 2.5%
///   -> iron_ingot/carrot/potato tolerances) AND the BABY-SCALED XP: the
///   Monster constructor sets `xpReward = 5` (`Monster.java:34`) and
///   `Zombie.getBaseExperienceReward` multiplies by 2.5 for babies
///   (`Zombie.java:179-186`) -> int(5 * 2.5) = 12; `ExperienceOrb.award`
///   splits 12 into orbs [7,3,1,1] (`ExperienceOrb.java:210-219`,
///   `:357-359`) — an adult would award 5. The adult control is a BATCH of
///   8 zombies (a single pool 0 roll can be 0, P=1/3): >= 1 rotten_flesh
///   over the 8 kills proves the window catches zombie drops —
///   P(all 8 dark) = (1/3)^8 ~ 0.015%.
/// PATH: 8 adult NoAI zombies on the spread grid -> one charged sword-kill
///   round each (portable vehicle; the `@e[type=...]` selector is a KNOWN
///   MISSING SmolMC path) -> >= 1 rotten_flesh across the 8 windows; baby
///   zombie (`{IsBaby:1b,NoAI:1b}`, baby flag from its pairing data) ->
///   sword kill -> items subset of {rotten_flesh, iron_ingot, carrot,
///   potato} with rotten_flesh <= 2, and the orb total EXACTLY 12.
/// EXPECT: control: >= 1 rotten_flesh, drops subset of {rotten_flesh,
///   iron_ingot, carrot, potato}. Baby: death event, zombie.json drop set,
///   orb total 12 (the baby-scaled XP — the load-bearing assertion).
/// WHY: deterministic — the Monster overrides are class facts, the pool 0
///   cap is the set_count bound, and 12 = int(5 * 2.5) is exact (the orb
///   SUM is merge-invariant).
/// DETECTS: the LivingEntity gates wrongly applied to monsters (the row's
///   own first-run finding: a zero-drop expectation FAILED on vanilla),
///   looting-shaped pool 0 above the cap, non-zombie drops, the baby XP
///   scaling ignored (12 vs 5), `IsBaby` ignored (the SmolMC mask — its
///   side fails the baby-flag precondition, recorded as MISSING, never
///   weakened).
/// LIMITS: the zombie disc pool 3 stays dark (it needs a baby chicken-jockey
///   zombie — `zombie.json:138-166`: killed_by_player + this is_baby +
///   vehicle entity_type=chicken; no summoned victim here rides a chicken);
///   `loot_xp_matrix` pins the fall-death zombie negative). The
///   rig is CREATIVE because the control victims are HOSTILE: a survival
///   player standing one block away for the ~90-tick kill rounds gets melee'd
///   every second (`replication/mobs.rs:922` dist <= 1.7, 1 s cooldown) and
///   DIES mid-row (observed: `death.attack.mob` during the control phase);
///   creative players are never mob targets on EITHER backend
///   (`Player.canBeSeenAsEnemy` false via `abilities.invulnerable`,
///   `Player.java:722-723` / `replication/mobs.rs:790-800` game.mode != 0),
///   and the drop contracts asserted here are gamemode-independent.
async fn sc_baby_zombie(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    const CTRL: usize = 8;
    equip_enchanted(b, &c, OP, "netherite_sword", &[("sharpness", 5)]).await;
    let positions = spread_positions(CTRL);
    let rounds = sword_kill_rounds(b, &c, "zombie", &positions, 3).await;
    assert_eq!(
        rounds.len(),
        CTRL,
        "one summon+kill round per control zombie"
    );
    let mut flesh_total: i32 = 0;
    for (ri, ev) in rounds.iter().enumerate() {
        let items = dropped_items(ev);
        for (_, _, stack) in &items {
            let name = stack.name();
            assert!(
                name == "rotten_flesh"
                    || name == "iron_ingot"
                    || name == "carrot"
                    || name == "potato",
                "player-credit zombie drops: rotten_flesh + rare-pool items \
                 only; kill {ri} dropped {name} x{}",
                stack.count
            );
        }
        flesh_total += items
            .iter()
            .filter(|(_, _, s)| s.name() == "rotten_flesh")
            .map(|(_, _, s)| s.count)
            .sum::<i32>();
    }
    assert!(
        flesh_total >= 1,
        "PRECONDITION: over {CTRL} adult control kills at least one must drop \
         rotten_flesh (zombie.json pool0 uniform [0,2]; P(all dark) = \
         (1/3)^{CTRL} ~ 0.015%) — without it the baby rows below are \
         vacuous: rotten_flesh total {flesh_total}"
    );
    let baby = summon(b, &c, "zombie", [8.5, 64.0, 0.5], "{IsBaby:1b,NoAI:1b}").await;
    // Settle before the metadata read (edge_conv trap 12).
    b.tick(2).await;
    assert_baby(&c.events_since(0), baby.id, "baby zombie");
    let m3 = c.mark();
    sword_kill(b, &c, baby.id, 3).await;
    let ev3 = await_batch_deaths(b, &c, m3, &[baby.id], "the baby zombie").await;
    // Monster-override semantics: NOT the pig's zero-drop gate — the
    // LivingEntity !isBaby() gates do NOT apply to monsters (row docstring).
    let items = dropped_items(&ev3);
    for (_, _, stack) in &items {
        let name = stack.name();
        assert!(
            name == "rotten_flesh" || name == "iron_ingot" || name == "carrot" || name == "potato",
            "player-credit zombie drops: rotten_flesh + rare-pool items only; \
             the baby kill got {name} x{}:\n{}",
            stack.count,
            fmt_events(&ev3)
        );
        if name == "rotten_flesh" {
            assert!(
                stack.count <= 2,
                "zombie rotten_flesh {} above the uniform cap 2 (zombie.json pool0 set_count [0,2]):\n{}",
                stack.count,
                fmt_events(&ev3)
            );
        }
    }
    assert_eq!(
        orb_xp_total(&ev3),
        12,
        "a player-killed BABY zombie awards the baby-scaled reward: Monster's \
         constructor sets xpReward 5 (Monster.java:34) and Zombie's override \
         multiplies it by 2.5 for babies -> int(5 * 2.5) = 12 \
         (Zombie.java:179-186); the award splits 12 into orbs [7,3,1,1] \
         (ExperienceOrb.java:357-359, sum is merge-invariant). The gates that \
         let it drop are Monster's overrides — shouldDropLoot = MOB_DROPS \
         only (Monster.java:126-128), shouldDropExperience = true \
         (Monster.java:121-123) — NOT the LivingEntity !isBaby() gates. An \
         ADULT would award 5, so this also pins the baby state:\n{}",
        fmt_events(&ev3)
    );
    c.assert_healthy();
}

// ============================================================================
// 8. Looting application on a cow (statistical, closes the edge_enchant
//    LIMITS "a missing Looting bonus passes these rows").
// ============================================================================

/// VANILLA: `unz/data/minecraft/loot_table/entities/cow.json`: pool 1 beef
///   set_count uniform [1,3] INCLUSIVE (`Mth.java:140-142` nextInt) then
///   `enchanted_count_increase` looting with count uniform [0.0,1.0]
///   (`EnchantedCountIncreaseFunction.java:79`: addition = level *
///   count.getFloat; `:81`: grow(Math.round(addition)); `Mth.java:144-146`
///   nextFloat is HALF-OPEN [min,max)) — Looting III: a = round(3*u),
///   u ~ U[0,1) -> a in {0,1,2,3} with P = [1/6,1/3,1/3,1/6] (interval
///   widths 0.5/3, 1/3, 1/3, 0.5/3); pool 0 leather uniform [0,2] + the
///   same looting -> [0,5]. The addition reads the ATTACKING_ENTITY's
///   held-item looting level (`:69-77`), so a main-hand Looting III sword
///   raises the per-kill beef ceiling to 6.
/// PATH: equip netherite sword sharpness V + looting III (read-back
///   verified), then 20 summon+kill ROUNDS on the spread grid (the proven
///   per-round vehicle; a charged strike lands 11.0 — see the zombie-row
///   arithmetic — so the 10-HP cow (`AbstractCow.java:60`) dies in one
///   swing), one event window per round.
/// EXPECT: every round: items subset of {beef, leather} (no smelting: night
///   rig, no Fire Aspect), beef in [1,6], leather in [0,5]; and at least 3
///   of the 20 kills show beef >= 4 (only the looting addition can produce
///   that).
/// WHY: the EXACT per-kill distribution: beef = b + a with b ~ U{1,2,3}
///   (each 1/3, inclusive nextInt) and a ~ [1/6,1/3,1/3,1/6] on {0,1,2,3}
///   (round(3*u) over the half-open u), INDEPENDENT — beef 1..6 =
///   1/18, 1/6, 5/18, 5/18, 1/6, 1/18 (sums to 1) — so
///   P(beef >= 4) = (1/3)[P(a>=3) + P(a>=2) + P(a>=1)] = (1/3)(1/6 + 1/2 +
///   5/6) = 1/2 EXACTLY (idealized continuous model — and lattice-verified:
///   the runtime nextFloat is the 2^-24 lattice (BitRandomSource.java:50-53
///   default, inherited by LegacyRandomSource; XoroshiroRandomSource.java:
///   90-92 identical), and the +/-1.99e-8 boundary deviations at u=1/6 and
///   u=5/6 cancel pairwise around the exact u=0.5 lattice point, so 1/2
///   holds exactly there too). Band N=20, raised>=3: P(fail) = P(Binom(20,1/2)
///   <= 2) = (1 + 20 + 190)/2^20 = 211/2^20 ≈ 0.0201% < 0.1% (the shulker
///   row's sound shape). On SmolMC (`mobs.rs:144-156`, no weapon argument)
///   beef is ALWAYS <= 3 — the raised-count assertion is a deterministic
///   red there (raised = 0 < 3 at any seed).
///   `combat/edge_enchant_items.rs::looting_3_cow_bounds` pins only the
///   single-kill BOUNDS ([1,6]), which a no-looting implementation passes
///   vacuously; this row pins that looting ACTUALLY applies.
/// DETECTS: looting ignored, applied from the off hand, double-applied, or
///   added to the minimum instead of the stack.
/// LIMITS: statistical band — the exact binomial arithmetic above. AUTHORING
///   NOTE: the first pass had P(beef>=4) wrong (5/6 is P(a>=1), NOT
///   P(beef>=4)) and a 10.94% vanilla flake at N=6/raised>=2; the gate-1
///   review caught it and the numbers were re-derived from unz/ and the band
///   re-shaped BEFORE staging. Not burning (night rig, no Fire Aspect) so no
///   smelting confound; equipment drops are not part of cow.json (the
///   summoned cows carry none).
async fn sc_looting_cow(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    equip_enchanted(
        b,
        &c,
        OP,
        "netherite_sword",
        &[("sharpness", 5), ("looting", 3)],
    )
    .await;
    // N = 20 with the raised>=3 band: P(fail) = P(Binom(20, 1/2) <= 2) =
    // 211/2^20 ≈ 0.0201% (the WHY block's derivation). spread_positions(20)
    // fits the 4x12 grid (>= 8 blocks from HOME) and the per-round vehicle
    // keeps every cow's lifetime short, exactly as in the distribution rows.
    const N: usize = 20;
    let positions = spread_positions(N);
    let rounds = sword_kill_rounds(b, &c, "cow", &positions, 3).await;
    assert_eq!(rounds.len(), N, "one summon+kill round per cow");
    let mut raised = 0usize;
    for (ri, ev) in rounds.iter().enumerate() {
        let items = dropped_items(ev);
        assert!(
            items
                .iter()
                .all(|(_, _, s)| s.name() == "beef" || s.name() == "leather"),
            "cow kill {ri} dropped unexpected items (no smelting here): {items:?}"
        );
        let beef: i32 = items
            .iter()
            .filter(|(_, _, s)| s.name() == "beef")
            .map(|(_, _, s)| s.count)
            .sum();
        let leather: i32 = items
            .iter()
            .filter(|(_, _, s)| s.name() == "leather")
            .map(|(_, _, s)| s.count)
            .sum();
        assert!(
            (1..=6).contains(&beef),
            "cow {ri}: Looting III beef {beef} outside [1,6] (cow.json pool1 \
             [1,3] + round(3*U[0,1)) <= 3)"
        );
        assert!(
            (0..=5).contains(&leather),
            "cow {ri}: Looting III leather {leather} outside [0,5] (cow.json pool0 \
             [0,2] + looting)"
        );
        if beef >= 4 {
            raised += 1;
        }
    }
    assert!(
        raised >= 3,
        "vanilla Looting III raises beef above the unenchanted cap of 3 in \
         {N} kills with P(beef >= 4) = 1/2 EXACTLY per kill (lattice-verified: \
         the 2^-24-lattice deviations cancel pairwise, BitRandomSource.java: \
         50-53) (beef = b + a: \
         b ~ U{{1,2,3}} each 1/3 — Mth.nextInt inclusive, Mth.java:140-142 — \
         and a = round(3*U[0,1)) in {{0,1,2,3}} with P = [1/6,1/3,1/3,1/6], \
         Mth.nextFloat half-open Mth.java:144-146 + \
         EnchantedCountIncreaseFunction.java:79,81; so P(beef>=4) = \
         (1/3)[P(a>=3)+P(a>=2)+P(a>=1)] = (1/3)(1/6+1/2+5/6) = 1/2): at least \
         3 of {N} must show beef >= 4; P(miss) = P(Binom({N},1/2) <= 2) = \
         211/2^20 ≈ 0.0201% < 0.1%; observed {raised} — a looting-ignoring \
         implementation (SmolMC mobs.rs:144-156) never can (beef <= 3 always, \
         so raised = 0 deterministically)"
    );
    c.assert_healthy();
}

// ============================================================================
// 9. shulker: the random_chance_with_enchanted_bonus band.
// ============================================================================

/// VANILLA: `unz/data/minecraft/loot_table/entities/shulker.json` — ONE pool,
///   condition `random_chance_with_enchanted_bonus`
///   (`unenchanted_chance: 0.5`, `enchanted_chance: linear(0.5625,
///   0.0625)`, enchantment looting;
///   `predicates/LootItemRandomChanceWithEnchantedBonusCondition.java:35-49`:
///   level 0 (no looting sword, no attacker enchantment) -> chance = 0.5,
///   `context.getRandom().nextFloat() < 0.5`); entry `shulker_shell` with no
///   set_count -> stack count 1. `/kill` carries no looting attacker, so every
///   kill is an independent Bernoulli(0.5) draw.
/// PATH: 20 NoAI shulkers on the spread grid -> one batch `/kill` -> count
///   the shulker_shell entities.
/// EXPECT: every shell stack has count 1, no other item drops, and the shell
///   total is in [3, 17] — Binomial(20, 0.5): P(X <= 2) = P(X >= 18) =
///   211/2^20 ≈ 0.02%, so the two-sided failure probability is ≈ 0.04%.
/// WHY: a band, never a fixed count — the roll is RNG by design; the band is
///   the guarantee vanilla makes (and the only falsifiable one at this N).
/// DETECTS: the pool always firing, never firing, wrong shell count, a
///   looting-scaled chance leaking without looting.
/// LIMITS: U8 unmask (2026-12-20, base ecbdab1): the shulker IS summonable
///   at the 39-kind roster (`replication/mobs.rs:97/:196`; `/summon`
///   `commands/handlers.rs:1482+`), so this row executes on SmolMC — the
///   former "cannot summon a shulker" setup mask was EMERGENT (the shared
///   summon helper's success-reply precondition) and self-dissolved with
///   zero assertion change. `{NoAI:1b}` is parsed (handlers.rs `no_ai`
///   :927, SpawnMob field :1524); the per-row outcome is recorded in the
///   area doc (the shulker loot table is not modeled in production —
///   `mobs.rs:670`);
///   the rig is CREATIVE so the 20 ranged hostiles never target the player
///   on stock while the /kill batch runs (`Player.canBeSeenAsEnemy` /
///   `replication/mobs.rs:790-800`);
///   the LOOTING-scaled branch (0.5625 + 0.0625*(L-1),
///   LevelBasedValue.java:129-131) is data-covered by the matrix rows, not
///   witnessed here (it would need 20 looting kills per band).
async fn sc_shulker_band(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    const N: usize = 20;
    let positions = spread_positions(N);
    let ids = summon_batch(b, &c, "shulker", &positions, "{NoAI:1b}").await;
    assert_eq!(ids.len(), N);
    let m = c.mark();
    kill_all(b, &c, "shulker", N).await;
    let ev = await_batch_deaths(b, &c, m, &ids, "20 shulkers").await;
    let items = dropped_items(&ev);
    for (_, _, s) in &items {
        assert_eq!(
            s.name(),
            "shulker_shell",
            "shulker.json's only pool drops shulker_shell: got {}",
            s.name()
        );
        assert_eq!(s.count, 1, "the shell entry has no set_count: stack 1");
    }
    let shells = items.len();
    assert!(
        (3..=17).contains(&shells),
        "vanilla shulker.json pool fires with p=0.5 per kill (unenchanted): \
         over {N} kills the Binomial(20, 0.5) band [3,17] holds with \
         probability ≈ 99.96%; observed {shells} shells — an always/never \
         firing pool or a wrong chance fails here"
    );
    c.assert_healthy();
}

// ============================================================================
// 10. The sheep colour -> wool alternatives mapping on death.
// ============================================================================

/// VANILLA: `unz/data/minecraft/loot_table/entities/sheep.json` pool 0 mutton
///   uniform [1,2] (+ furnace_smelt — dark here: not burning, no smelt
///   enchantment — and looting — dark: unenchanted sword), rolls 1, UNGATED;
///   pool 1 `alternatives` with 16 `loot_table` children, each gated
///   `entity_properties(this: components minecraft:sheep/color == <colour>
///   + type_specific/sheep {sheared: false})` -> `entities/sheep/<colour>`
///   which drops exactly one `<colour>_wool` (no set_count -> count 1;
///   `sheep/red.json`). Dyeing sets the `minecraft:sheep/color` component
///   (`Sheep.java` interact path — the sync byte is metadata index 18, the
///   `sheep_dye_matrix` read); RED = DyeColor id 14
///   (`world/item/DyeColor.java:33`).
/// PATH: summon NoAI sheep, stand within interact reach, hold red_dye,
///   interact (consumption + component set, read back: index 18 == 14, dye
///   count 3 -> 2), then a charged sword kill (portable vehicle: the
///   `@e[type=...]` kill selector is a KNOWN MISSING SmolMC path,
///   ENT-edge_sync-02/ENT-edge_drops-02). Sheep have 8 HP (`Sheep.java:111`),
///   so one 11.0-damage charged swing kills.
/// EXPECT: exactly two item entities: one mutton with count in [1,2] and one
///   red_wool with count 1; nothing else.
/// WHY: deterministic — the alternatives child match is a component test,
///   not a roll; both pools roll exactly once.
/// DETECTS: wrong wool colour after dyeing, the alternatives gate matching
///   the sheared state wrongly, a missing wool pool, mutton outside [1,2].
/// LIMITS: `sheep_dye_matrix.rs` pins the dye SYNC (metadata + consumption);
///   this row pins the DEATH DROP mapping it enables, and `loot_xp_matrix`
///   pins the undyed WHITE sheep row — the dyed-colour death drop is
///   complementary. SmolMC's hardcoded `mobs.rs:165-172` +
///   the coat-wool push at `:741-743` should satisfy this (item 250+14 =
///   264 = red_wool in its registry) — a wrong colour there is a DISCREPANCY
///   red, never weakened.
async fn sc_dyed_sheep(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let sheep = summon(b, &c, "sheep", [8.5, 64.0, 0.5], "{NoAI:1b}").await;
    place(b, &c, OP, [7.5, 64.0, 0.5]).await;
    assert_eq!(
        wool_meta(&c, sheep.id),
        0,
        "PRECONDITION: white unsheared sheep (metadata index 18 default)"
    );
    hold(b, &c, "red_dye", 3).await;
    c.send(out::interact(sheep.id, 0, [0.0, 0.5, 0.0], false));
    b.quiet().await;
    b.tick(2).await;
    b.refresh_inventory(&c).await;
    assert_eq!(
        wool_meta(&c, sheep.id),
        14,
        "PRECONDITION: the dye set the sheep colour component to RED = 14 \
         (DyeColor.java:33; sync byte index 18)"
    );
    let (hot_name, hot_count) = slot36(b, &c).await;
    assert_eq!(
        (hot_name.as_str(), hot_count),
        ("red_dye", 2),
        "PRECONDITION: one red_dye consumed by the dyeing"
    );
    equip_enchanted(b, &c, OP, "netherite_sword", &[("sharpness", 5)]).await;
    let m = c.mark();
    sword_kill(b, &c, sheep.id, 3).await;
    let ev = await_batch_deaths(b, &c, m, &[sheep.id], "the dyed sheep").await;
    let items = dropped_items(&ev);
    let wool: Vec<_> = items
        .iter()
        .filter(|(_, _, s)| s.name() == "red_wool")
        .collect();
    let mutton: Vec<_> = items
        .iter()
        .filter(|(_, _, s)| s.name() == "mutton")
        .collect();
    assert_eq!(
        items.len(),
        wool.len() + mutton.len(),
        "sheep.json drops only mutton + the matched colour wool: {items:?}"
    );
    assert_eq!(
        wool.len(),
        1,
        "the red alternatives child must drop exactly one red_wool \
         (sheep/red.json, no set_count):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(wool[0].2.count, 1, "red_wool stack count 1");
    assert_eq!(
        mutton.len(),
        1,
        "pool0 rolls mutton once:\n{}",
        fmt_events(&ev)
    );
    assert!(
        (1..=2).contains(&mutton[0].2.count),
        "mutton count {} outside the uniform [1,2] (sheep.json pool0)",
        mutton[0].2.count
    );
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// Registration
// ---------------------------------------------------------------------------

dual! {
    zombie_kill_batch_rotten_flesh_distribution_matches_uniform_0_to_2 => sc_zombie_dist();
    skeleton_kill_batch_bone_and_arrow_distributions_match_uniform_0_to_2 => sc_skeleton_dist();
    creeper_kill_batch_gunpowder_distribution_matches_uniform_0_to_2 => sc_creeper_dist();
    breeze_killed_by_player_gate_pair_dark_under_kill_and_fired_under_player => sc_breeze_gate();
    breeze_killed_with_looting_iii_drops_4_to_8_rods => sc_breeze_looting();
    baby_pig_drops_nothing_and_an_adult_control_does => sc_baby_pig();
    baby_zombie_monster_override_drops_loot_and_baby_scaled_xp => sc_baby_zombie();
    looting_iii_cow_statistically_raises_beef_above_three => sc_looting_cow();
    shulker_shell_half_chance_band_over_20_kills => sc_shulker_band();
    dyed_red_sheep_drops_red_wool_and_mutton => sc_dyed_sheep();
}
