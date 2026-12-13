//! `edge_drops2` D14: the equipment-drop path of 26.3 — what the mob-death
//! loot pipeline does with the equipment slots. Awaiting validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/LivingEntity.java` `dropAllDeathLoot` 1649-1659:
//!   `shouldDropLoot(level)` (592-594: `!isBaby() && mob_drops`) gates
//!   `dropFromLootTable` 1687-1713 (the ENTITY loot table — the 109-table
//!   oracle is OWNED by `edge_loot2`, cited there, never re-pinned) AND
//!   `dropCustomDeathLoot`; then `dropEquipment(level)` — which is EMPTY in
//!   26.3 (`LivingEntity.java:1661`: `protected void dropEquipment(final
//!   ServerLevel level) {}`; only `Player.dropEquipment` 559 and a few
//!   special mobs override it — none in the six-species summonable roster)
//!   — and `dropExperience` 1663-1668.
//! - THE mob equipment path is `world/entity/Mob.java` `dropCustomDeathLoot`
//!   968-1004: per `EquipmentSlot.VALUES` slot (8 slots —
//!   `EquipmentSlot.java:14,17`): `dropChance = dropChances.byEquipment(slot)`
//!   (default `0.085F` for EVERY slot — `DropChances.java:11,44-50`),
//!   skipped at 0.0 (978); `preserve = isPreserved(slot)` (chance > 1.0 —
//!   `DropChances.java:52-54`); a living source may modify the chance
//!   (989); the drop needs `!itemStack.isEmpty() &&
//!   !PREVENT_EQUIPMENT_DROP && (killedByPlayer || preserve) &&
//!   random.nextFloat() < dropChance` (993 — `nextFloat in [0,1)`,
//!   `RandomSource.nextFloat` — so chance 1.0 ALWAYS drops and 0.0 NEVER);
//!   a non-preserved damageable item is damaged
//!   `max - nextInt(1 + nextInt(max(max-3, 1)))` (994-996 -> range
//!   `[4, max]`, support self-check); `spawnAtLocation` (998 — exact victim
//!   position, 10-tick pickup delay, `Entity.java:2430-2436`) + the slot is
//!   cleared (999).
//! - `killedByPlayer` = `lastHurtByPlayerMemoryTime > 0`
//!   (`LivingEntity.dropAllDeathLoot` 1650) — set by a player hit, never by
//!   `/kill` (`genericKill`, no entity).
//! - `Mob.pickUpItem` 574-587 equips through
//!   `setItemSlotAndDropWhenKilled` 622-625 -> `setGuaranteedDrop` 672-674
//!   -> `DropChances.withGuaranteedDrop` -> chance 2.0 (PRESERVED) — a mob
//!   that picked an item up drops it even on a `/kill`.
//!
//! DEDUP (cited, NOT re-asserted):
//! - `edge_spawn_nbt.rs::equipment_tag_pairs_set_equipment` pins the
//!   equipment NBT -> slot wire pairing; `drop_chances_under_kill_command`
//!   pins `/kill` dropping ONLY the preserved 2.0 item (undamaged, exact
//!   position); `drop_chances_under_player_kill` pins chance 1.0 dropping
//!   with the `[4,250]` damage roll and chance 0.0 never dropping — for the
//!   MAINHAND slot only. This slice adds: the four-slot iteration
//!   (E1), the default-0.085 statistical band (E2, stock-only), and the
//!   pickup -> guaranteed-drop interaction (E3, with the D18 rows in
//!   `edge_drops2_griefing.rs`).
//! - The entity loot tables themselves (zombie.json pools etc.):
//!   `edge_loot2_matrix.rs` A2/A8 — cited, never re-pinned.
use super::edge_drops2_support::{equip_damage_range, total_of};
use super::edge_loot2_support::{spread_positions, sword_kill};
use super::edge_spawn_support::{Env, dropped_items, ok, setup, summon, wait_events};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;

/// The E1 zombie (proven punch-adjacent spot, `edge_spawn_nbt`).
const Z_POS: [f64; 3] = [2.5, 64.0, 2.5];

/// VANILLA: module docs (the per-slot loop over `EquipmentSlot.VALUES` with
///   chance 1.0 in four slots: every occupied slot drops, undamaged-slot
///   exclusion aside, each with its own `[4, max]` damage roll).
/// SETUP: a NoAI 0.5-HP zombie holding iron sword (mainhand), shield
///   (offhand), iron boots (feet) and iron helmet (head), all four slots at
///   `drop_chances` 1.0; a charged player sword kill (player credit).
/// EXPECT: exactly four equipment item entities — one per slot — each
///   count 1, each AT the zombie's exact position, with damages inside
///   `[4,250]` (sword), `[4,336]` (shield), `[4,195]` (boots), `[4,165]`
///   (helmet); any further drops are a subset of the zombie.json
///   player-kill set (rotten_flesh + the armed rare pool
///   iron_ingot/carrot/potato).
/// WHY: chance 1.0 passes `nextFloat() < 1.0` for every seed
///   (`nextFloat in [0,1)`), so the four-drop outcome is deterministic; the
///   damage bands are `Mob.java:994-996` worst-case algebra
///   (`equip_damage_range`), the position from `spawnAtLocation` (exact
///   victim position, NoAI victims do not move on stock). The armor maxima
///   are registry-derived: `Items.java:1355` `humanoidArmor(IRON, ...)` ->
///   `Item.java:550-551` -> `ArmorType.java:22-24` (unit x multiplier) ->
///   `ArmorMaterials.java:13` (IRON multiplier 15): helmet 11x15 = 165,
///   boots 13x15 = 195. REVISION: the first stock run
///   (`drops2_stock1.log`) failed here with an observed boots roll of 103
///   against a WRONG `[4,65]` expectation — 65 is LEATHER boots (13x5),
///   the wrong-material trap; the expectation was corrected to source
///   truth (195/165), never weakened (103 is inside [4,195]).
/// DETECTS: a slot iteration that stops at mainhand, a chance read as
///   preserved/0, a missing damage roll, drops at the wrong position.
/// LIMITS: SmolMC ignores ALL mob NBT (`commands/handlers.rs` SpawnMob
///   without nbt — LXM-05 family) AND its hardcoded `mobs.rs:173` drops have
///   no equipment concept at all, so its side is a DESIGNED RED at the drop
///   assertion (after the summon + kill preconditions pass) — the equipment
///   drop path is MISSING there, doubly masked.
async fn sc_four_slot_equipment_drops(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let nbt = concat!(
        "{NoAI:1b,Health:0.5f,",
        "equipment:{mainhand:{id:\"minecraft:iron_sword\",count:1},",
        "offhand:{id:\"minecraft:shield\",count:1},",
        "feet:{id:\"minecraft:iron_boots\",count:1},",
        "head:{id:\"minecraft:iron_helmet\",count:1}},",
        "drop_chances:{mainhand:1.0f,offhand:1.0f,feet:1.0f,head:1.0f}}",
    );
    let z = summon(b, &c, "zombie", Z_POS, nbt).await;
    let m = c.mark();
    sword_kill(b, &c, z.id, 6).await;
    b.tick(3).await;
    let ev = c.events_since(m);
    let items = dropped_items(&ev);
    let expected = [
        ("iron_sword", 250),
        ("shield", 336),
        ("iron_boots", 195),
        ("iron_helmet", 165),
    ];
    for (name, max) in expected {
        let found: Vec<_> = items.iter().filter(|(_, _, s)| s.name() == name).collect();
        assert_eq!(
            found.len(),
            1,
            "vanilla: exactly one {name} must drop (chance 1.0 in its slot, \
             Mob.java:993 `nextFloat() < 1.0` always passes): found {} in \
             {items:?}\n{}",
            found.len(),
            fmt_events(&ev)
        );
        let (_, pos, s) = found[0];
        for k in 0..3 {
            assert!(
                (pos[k] - Z_POS[k]).abs() <= super::edge_drops_support::DELTA,
                "vanilla: the {name} drop must sit at the zombie's position \
                 ({Z_POS:?}, Entity.spawnAtLocation 2430-2436); got {pos:?}"
            );
        }
        assert_eq!(s.count, 1, "{name} count");
        let dmg = s
            .damage()
            .unwrap_or_else(|| panic!("vanilla: the {name} drop must carry a damage roll (Mob.java:994-996: non-preserved damageable)"));
        let (lo, hi) = equip_damage_range(max);
        assert!(
            (lo..=hi).contains(&dmg),
            "vanilla: the {name} damage roll {dmg} is outside [{lo},{hi}] \
             (Mob.java:995 `max - nextInt(1 + nextInt(max(max-3,1)))`)"
        );
    }
    // Everything else must be vanilla-legal zombie.json loot.
    let allowed = ["rotten_flesh", "iron_ingot", "carrot", "potato"];
    for (_, _, s) in &items {
        assert!(
            expected.iter().any(|(n, _)| *n == s.name()) || allowed.contains(&s.name()),
            "unexpected drop {} x{} (zombie.json player-kill set only):\n{}",
            s.name(),
            s.count,
            fmt_events(&ev)
        );
    }
    c.assert_healthy();
}

/// VANILLA: module docs (the pickup -> `setItemSlotAndDropWhenKilled` ->
///   `setGuaranteedDrop` 2.0 -> PRESERVED chain: a picked-up item drops even
///   on a `/kill`, undamaged).
/// SETUP: a NoAI zombie with `CanPickUpLoot:1b` and an iron sword item at
///   its position; wait for the pickup (D18 P1 proves the mechanics:
///   TakeItemEntity + SetEquipment mainhand + the item entity's removal);
///   then `/kill @e[type=minecraft:zombie]`.
/// EXPECT: after the kill, exactly one iron_sword item entity at the
///   zombie's position, count 1, NO damage roll (chance 2.0 is preserved —
///   `Mob.java:994` skips the damage for preserved items).
/// WHY: `Mob.pickUpItem` -> `equipItemIfPossible` ->
///   `setItemSlotAndDropWhenKilled(MAINHAND, sword)` (Mob.java:613,622-625)
///   sets the slot chance to 2.0 (`DropChances.withGuaranteedDrop`), which
///   is `> 1.0` = preserved (`DropChances.java:52-54`), and preserved items
///   drop under `(killedByPlayer || preserve)` even for `genericKill`.
/// DETECTS: the guaranteed-drop link broken (picked-up item lost on /kill),
///   the preserved item damaged, the pickup itself not happening.
/// LIMITS: SmolMC fails at the item-summon setup gate
///   (ENT-edge_drops-01) — and even with NBT support it has no pickup logic
///   at all (no `canPickUpLoot` consumer in `replication/mobs.rs`), so the
///   row is stock evidence; the SmolMC absence is recorded in the area doc.
async fn sc_picked_up_sword_drops_on_kill(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let z = summon(b, &c, "zombie", Z_POS, "{NoAI:1b,CanPickUpLoot:1b}").await;
    let m = c.mark();
    let (_, iid, _, _) = super::edge_drops_support::summon(
        b,
        &c,
        "item",
        Z_POS,
        "{Item:{id:\"minecraft:iron_sword\",count:1}}",
    )
    .await;
    // The pickup itself (bounded). STOCK TIME IS FROZEN by the rig setup
    // (`b.freeze()`): the pickup needs the zombie's aiStep TICK, so the
    // window must STEP (`edge_drops_support::wait` advances `tick step 1`
    // per poll on stock) — the quiet-polling `wait_events` never sees it
    // (the first stock run `drops2_stock1.log` proved this: 40 quiet
    // periods, zero TakeItemEntity; the probe `drops2_probe1.log` with
    // stepping saw take+equip+discard on the FIRST aiStep tick). The
    // predicate requires all three observations together; a missing
    // pickup fails HERE with the scene dump, before the drop phase can
    // mask it.
    super::edge_drops_support::wait(b, &c, m, 10, "the zombie taking the sword", |ev| {
        super::edge_drops_support::takes_of(ev, iid)
            .iter()
            .any(|(_, _, collector, _)| *collector == z.id)
            && super::edge_spawn_support::equipment(ev, z.id)
                .iter()
                .any(|(slot, name)| *slot == 0 && name == "iron_sword")
            && super::edge_drops_support::removed_at(ev, iid).is_some()
    })
    .await;
    let m2 = c.mark();
    ok(
        b,
        &c,
        "kill @e[type=minecraft:zombie]",
        "commands.kill.success.single",
    )
    .await;
    let ev = wait_events(
        b,
        &c,
        m2,
        10,
        "the guaranteed sword drop after the /kill",
        |ev| total_of(ev, "iron_sword") >= 1,
    )
    .await;
    let found: Vec<_> = dropped_items(&ev)
        .into_iter()
        .filter(|(_, _, s)| s.name() == "iron_sword")
        .collect();
    assert_eq!(
        found.len(),
        1,
        "vanilla: the picked-up sword must drop on a /kill (guaranteed \
         drop = preserved 2.0, DropChances.withGuaranteedDrop): found {} \
         {}\n{}",
        found.len(),
        format!("{found:?}"),
        fmt_events(&ev)
    );
    let (_, pos, s) = &found[0];
    for k in 0..3 {
        assert!(
            (pos[k] - Z_POS[k]).abs() <= super::edge_drops_support::DELTA,
            "vanilla: the guaranteed drop sits at the zombie's position \
             ({Z_POS:?}); got {pos:?}"
        );
    }
    assert_eq!(s.count, 1, "sword count");
    assert_eq!(
        s.damage(),
        None,
        "vanilla: a preserved item (chance 2.0 > 1.0) keeps its damage — \
         Mob.java:994 damages only NON-preserved items"
    );
    c.assert_healthy();
}

/// VANILLA: module docs (the DEFAULT per-slot chance: 0.085 for every slot
///   — `DropChances.DEFAULT_EQUIPMENT_DROP_CHANCE`, `DropChances.java:11` —
///   rolled per kill as `random.nextFloat() < 0.085`).
/// SETUP: 48 rounds on the `edge_loot2` spread grid: a NoAI 0.5-HP zombie
///   holding an iron sword with NO `drop_chances` tag (the default map),
///   one charged player sword kill per round, one event window per round.
/// EXPECT: the total number of iron_sword equipment drops across the 48
///   kills is <= 12; every drop sits at its round's zombie position.
/// WHY: Binomial(48, 0.085) has mean 4.08; the one-sided band fails the
///   vanilla side only with P(X >= 13) = 0.0135% (support self-check). The
///   band catches "default read as 1.0" (48 drops) and "as 0.5" (~24
///   expected, > 12 with overwhelming probability); a hypothetical
///   "default = 0.25" backend (~12 expected) fails only ~50% per run —
///   disclosed, the row pins the 0.085 neighborhood, not every hypothetical
///   value.
/// DETECTS: the default chance ignored high (always/likely dropping),
///   drops at the wrong position, the per-slot default map not applied.
/// LIMITS: STOCK-ONLY WITNESS (a bare `#[ignore]` test, the
///   `protocol/stock_reference.rs` pattern — NOT a `dual!` row): on SmolMC
///   the assertion would pass VACUOUSLY (no equipment drop exists at all —
///   `mobs.rs:140-177` has no equipment concept), which AUTHORING.md
///   forbids padding; the SmolMC equipment gap is carried by E1's designed
///   red instead. The row also cannot see "default = 0" (zero drops passes
///   a <= 12 band) — disclosed; the constant's source is
///   `DropChances.java:11`.
async fn sc_default_drop_chance_band_stock(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    // The portable sword vehicle (no enchantments needed: a charged
    // netherite strike is 8.0 >= the 0.5-HP zombies' entire health).
    super::edge_spawn_support::hold(b, &c, "netherite_sword", 1).await;
    let positions = spread_positions(48);
    let nbt = concat!(
        "{NoAI:1b,Health:0.5f,",
        "equipment:{mainhand:{id:\"minecraft:iron_sword\",count:1}}}",
    );
    let mut swords = 0usize;
    for (ri, p) in positions.iter().enumerate() {
        let m = c.mark();
        let z = summon(b, &c, "zombie", *p, nbt).await;
        sword_kill(b, &c, z.id, 3).await;
        b.tick(3).await;
        let ev = c.events_since(m);
        let drops: Vec<_> = dropped_items(&ev)
            .into_iter()
            .filter(|(_, _, s)| s.name() == "iron_sword")
            .collect();
        for (_, pos, _) in &drops {
            for k in 0..3 {
                assert!(
                    (pos[k] - p[k]).abs() <= super::edge_drops_support::DELTA,
                    "round {ri}: the sword drop must sit at the zombie's \
                     position ({p:?}); got {pos:?}"
                );
            }
        }
        swords += drops.len();
    }
    assert!(
        swords <= 12,
        "vanilla: the default equipment drop chance is 0.085 per slot \
         (DropChances.java:11; Mob.java:993 nextFloat() < chance) — 48 \
         default-chance kills dropped {swords} iron swords (> 12 = \
         P(Binom(48,0.085) >= 13) = 0.0135% vanilla-side flake; a 1.0 \
         default would drop 48)"
    );
    c.assert_healthy();
}

#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_default_drop_chance_band_48_kills() {
    let b = Backend::stock("smolmc-flat").await;
    sc_default_drop_chance_band_stock(&b).await;
}

use super::edge_spawn_support::dual;
dual! {
    four_slot_equipment_drops_on_player_kill => sc_four_slot_equipment_drops();
    picked_up_sword_drops_guaranteed_on_kill => sc_picked_up_sword_drops_on_kill();
}
