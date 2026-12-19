//! `edge_drops2` D17/D18: the `mob_griefing` gates that touch dropped
//! items and the mob item-pickup path. Awaiting validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/level/gamerules/GameRules.java:56`:
//!   `MOB_GRIEFING = registerBoolean("mob_griefing", MOBS, true)`.
//! - THE TNT GATE (negative — griefing does NOT gate TNT item destruction):
//!   `server/level/ServerLevel.java` `explode` 1281-1299: the TNT
//!   interaction maps to `getDestroyType(TNT_EXPLOSION_DROP_DECAY)`
//!   (1291-1293) -> `DESTROY` (rule default FALSE, `GameRules.java:81`)
//!   or `DESTROY_WITH_DECAY` (rule ON); both affect block-like entities
//!   (`Explosion:78`) — NEITHER consults `mob_griefing` (only the MOB interaction at
//!   1288-1290 does: griefing off -> `BlockInteraction.KEEP`).
//!   `world/level/ServerExplosion.java` `shouldAffectBlocklikeEntities`
//!   343-348: with griefing OFF the result is
//!   `blockInteraction.shouldAffectBlocklikeEntities() && isNotWindCharge`
//!   — `DESTROY*` carry `true` (`Explosion.java:78-88`), so a TNT blast
//!   still affects items with griefing off. `ItemEntity.hurtServer`
//!   303-321: the mob-damage gate `!MOB_GRIEFING && source.getEntity()
//!   instanceof Mob` is INERT for TNT — the damage source's entity is the
//!   `PrimedTnt` (`Explosion.getDefaultDamageSource` ->
//!   `damageSources().explosion(source, indirect)`, `Explosion.java:14-16`;
//!   `PrimedTnt extends Entity`, NOT a `Mob`).
//! - THE CREEPER GATE (positive — griefing DOES gate mob-blast item
//!   destruction): `world/entity/monster/Creeper.java` `explodeCreeper`
//!   237-244: `level.explode(..., Level.ExplosionInteraction.MOB)` with
//!   `explosionRadius` 3 (default, `Creeper.java:122`); MOB interaction +
//!   griefing OFF -> `BlockInteraction.KEEP` (`ServerLevel.java:1288-1290`)
//!   -> `shouldAffectBlocklikeEntities` false -> `ItemEntity.ignoreExplosion`
//!   324-326 true -> the item is spared AND no blocks break. Griefing ON
//!   (default) -> `DESTROY_WITH_DECAY` -> items in the falloff ARE hit.
//!   The swell itself needs no AI: `Creeper.tick` 130-156 swells an
//!   `ignited` creeper every tick (`isIgnited() -> setSwellDir(1)`),
//!   exploding at `swell >= maxSwell` (Fuse default 30) — the
//!   `NoAI:1b,ignited:1b` summon is the deterministic vehicle
//!   (`edge_breed_transform.rs` proves the [t0+29, t0+33] Explode band).
//! - THE PICKUP GATE: `world/entity/Mob.java` `aiStep` 505-534:
//!   `canPickUpLoot()` (NBT `CanPickUpLoot`, default FALSE —
//!   `Mob.java:140,152,447`) AND alive AND `MOB_GRIEFING` (518); per item
//!   within `getBoundingBox().inflate(ITEM_PICKUP_REACH = (1,0,1))`
//!   (108,519-520,570-572): `!isRemoved && !item.isEmpty &&
//!   !hasPickUpDelay() && wantsToPickUp` (526) -> `pickUpItem` 574-587
//!   equips via `equipItemIfPossible` and `take` sends
//!   `ClientboundTakeItemEntityPacket(itemId, mobId, amount)`
//!   (`LivingEntity.java:3549-3551`); the item entity is discarded when the
//!   stack empties (582-584). `Zombie.wantsToPickUp` 413-414 rejects only
//!   `GLOW_INK_SAC`. The loop runs in `LivingEntity.tick` 2953-2955
//!   UNCONDITIONALLY (NoAI gates the goal selector, not `aiStep`).
//! - PIGLIN: `world/entity/monster/piglin/Piglin.java` `wantsToPickUp`
//!   364-365 ANDs `MOB_GRIEFING && canPickUpLoot && PiglinAi.wantsToPickup`
//!   (the rule check is redundant with `Mob.aiStep:518` — the loop never
//!   runs with the rule off); `PiglinAi.wantsToPickup` 397-409: a LOVED
//!   item (`#minecraft:piglin_loved` — `golden_sword` IS in
//!   `unz/data/minecraft/tags/item/piglin_loved.json`) needs
//!   `isNotHoldingLovedItemInOffHand && hasSpace`
//!   (`Piglin.canAddToInventory` 126-128 = inventory space);
//!   `PiglinAi.pickUpItem` 256-282: `take(itemEntity, 1)` +
//!   `removeOneItemFromItemEntity` (discard at 292-296+) then, loved ->
//!   `holdInOffhand` 284-290 -> `Piglin.holdInOffHand` 355-361 ->
//!   `setItemSlotAndDropWhenKilled(OFFHAND, item)` — the OFF HAND, wire
//!   slot 1 (`EquipmentSlot.java:14`: OFFHAND ordinal 1).
//!
//! DEDUP (cited, NOT re-asserted):
//! - TNT item destruction geometry (7.2/7.25 falloff, netherite dies to
//!   blasts): `edge_drops_life.rs` (griefing ON, default) — the G1 row here
//!   varies the GRIEFING RULE at a fixed 1.0-block geometry via a REACHABLE
//!   Q-drop item (the only item-entity creation path SmolMC has:
//!   `/summon minecraft:item` is MISSING, ENT-edge_drops-01).
//! - Creeper blast geometry (powered radius 6.0, swell band, sound):
//!   `edge_breed_transform.rs` — G2/G3 pin the UNPOWERED radius 3.0 + the
//!   griefing-gated item/block outcomes.
//! - `/kill @e[type=...]` selector mechanics: `edge_spawn_kill.rs` /
//!   `edge_sync` (the selector itself is a KNOWN MISSING SmolMC path,
//!   ENT-edge_sync-02 family — the stock side of every row below is where
//!   it works).
//! - The pickup -> guaranteed-drop loot consequence:
//!   `edge_drops2_equipment.rs` E3.
//! - The full `MOB_GRIEFING` consumer inventory (43 source sites) with the
//!   in-slice/out-of-slice classification: the area doc
//!   `entities-edge_drops2.md` gate table.
use super::edge_drops_support::{
    added, place, removed_at, step, summon as dsummon, takes_of, view_pos, wait,
};
use super::edge_spawn_support::{Env, OP, ok, setup, summon as ssummon, wait_events};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::vanilla;

/// The blast-scene item cell (NoGravity, never pickable): 1.0 above the
/// ground and 2.0 north of the creeper centre (3.5, 64.0, 0.5) —
/// d = sqrt(1 + 4) = 2.236, dist 0.373 of the power-3 doubleRadius 6 ->
/// damage ~22.4 (support self-check).
const BLAST_ITEM: [f64; 3] = [3.5, 65.0, 2.5];
/// The unpowered, NoAI, ignited creeper centre.
const CREEPER: [f64; 3] = [3.5, 64.0, 0.5];

/// VANILLA: module docs (TNT interaction `DESTROY_WITH_DECAY` regardless
///   of `mob_griefing`; the mob-damage gate inert because `PrimedTnt` is
///   not a `Mob`).
/// SETUP (the REACHABLE scene — no `/summon minecraft:item` needed): an
///   operator in survival Q-drops one stone (40-tick pickup delay,
///   `LivingEntity.createItemStackToDrop:3683`), waits for it to settle,
///   moves 10 blocks away (two 5-block hops — the SmolMC inbound movement
///   validation rejects >10-block single packets), then summons a fuse-1
///   NoGravity TNT 1.0 block from the settled item position.
///   `gamerule mob_griefing false` is set BEFORE the drop.
/// EXPECT: the item is removed on the explosion tick — griefing off does
///   NOT spare items from TNT.
/// WHY: the geometry gives damage ~46.9 vs health 5 (support self-check);
///   the Q-drop item is the ONLY item entity SmolMC can create, so this row
///   is the reachable witness of the blast-vs-item interaction on both
///   backends.
/// DETECTS: a backend that gates TNT item destruction on `mob_griefing`
///   (the rule must not appear in the TNT path at all), items ignoring
///   explosions entirely.
/// LIMITS: on SmolMC the row is a DESIGNED RED at the final assertion —
///   `sim_explode_radius` (`replication/entities.rs:1548+`) breaks blocks
///   and hits players but never touches item entities, so the explosion
///   happens (TNT removed, crater) and the item survives: the blast-vs-item
///   interaction is MISSING on a reachable path. The gamerule command
///   itself works there (`commands/gamerule.rs:145-148`, stored but
///   consumed only by the creeper block path, `mobs.rs:1025-1026`).
async fn sc_tnt_griefing_off_qdrop(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    ok(
        b,
        &c,
        "gamerule mob_griefing false",
        "commands.gamerule.set",
    )
    .await;
    super::edge_spawn_support::hold(b, &c, "stone", 1).await;
    // Q-drop (the projectiles_deep.rs:897-903 pattern).
    let m = c.mark();
    c.send_all(vec![
        out::player_action(out::DROP_ITEM, [0; 3], 0, 0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    let item_kind = vanilla::entity_type("item");
    let ev = wait_events(b, &c, m, 10, "the Q-dropped stone", |ev| {
        !added(ev, item_kind).is_empty()
    })
    .await;
    let iid = added(&ev, item_kind)[0].1;
    // Settle: flight <= 14 ticks (items/entity.rs lava row), margin 25.
    step(b, 25).await;
    let pos = view_pos(&c, iid)
        .unwrap_or_else(|| panic!("the Q-dropped item #{iid} must be tracked after settling"));
    for k in 0..3 {
        assert!(
            (pos[k] - [0.5, 64.0, 0.5][k]).abs() <= 5.0,
            "PRECONDITION: the item settled unexpectedly far from the drop \
             point: {pos:?}"
        );
    }
    // Move the player 10 blocks away (two safe hops) — out of the blast
    // (dist >= 10.5 -> vanilla dist > 1, SmolMC dist > 8) and out of the
    // pickup area.
    place(b, &c, OP, [0.5, 64.0, -4.5]).await;
    place(b, &c, OP, [0.5, 64.0, -9.5]).await;
    // TNT 1.0 block from the settled item (between the item and the +z
    // side; the player is at -z, >= 10.5 blocks away).
    let tnt_pos = [pos[0], pos[1], pos[2] - 1.0];
    let m2 = c.mark();
    let (_, tnt, _, _) = dsummon(b, &c, "tnt", tnt_pos, "{fuse:1s,NoGravity:1b}").await;
    let ev2 = wait(b, &c, m2, 8, "the TNT explosion", |ev| {
        removed_at(ev, tnt).is_some()
    })
    .await;
    let boom = removed_at(&ev2, tnt).unwrap();
    let all = c.events_since(m);
    assert!(
        removed_at(&all, tnt).is_some(),
        "PRECONDITION: the TNT must explode in this window:\n{}",
        fmt_events(&all)
    );
    assert_eq!(
        removed_at(&all, iid),
        Some(boom),
        "vanilla: with `mob_griefing false` a TNT blast STILL destroys the \
         item 1.0 block away — the TNT interaction maps to \
         DESTROY_WITH_DECAY without consulting the rule \
         (ServerLevel.explode:1291-1293), `shouldAffectBlocklikeEntities` \
         stays true for `DESTROY*` interactions \
         (ServerExplosion.java:343-348), and the hurtServer mob gate is \
         inert because the damage source entity is the PrimedTnt, not a \
         Mob (ItemEntity.java:306). The explosion demonstrably happened \
         (the TNT was removed at tick {boom}); on SmolMC the item surviving \
         here is the MISSING blast-vs-item interaction:\n{}",
        fmt_events(&all)
    );
    c.assert_healthy();
}

/// The shared creeper-blast scene: item + NoAI ignited creeper, wait for
/// the blast, assert the unpowered blast geometry. Returns the client, the
/// scene mark, the boom tick and the item id.
async fn creeper_blast_scene(
    b: &Backend,
    griefing_off: bool,
) -> (crate::vanilla_likeness::harness::Client, usize, u64, i32) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    if griefing_off {
        ok(
            b,
            &c,
            "gamerule mob_griefing false",
            "commands.gamerule.set",
        )
        .await;
    }
    let m = c.mark();
    let (_, iid, _, _) = dsummon(
        b,
        &c,
        "item",
        BLAST_ITEM,
        "{Item:{id:\"minecraft:stone\",count:1},NoGravity:1b,PickupDelay:32767s}",
    )
    .await;
    let cr = ssummon(b, &c, "creeper", CREEPER, "{NoAI:1b,ignited:1b}").await;
    let ev = wait(b, &c, m, 45, "the creeper blast", |ev| {
        removed_at(ev, cr.id).is_some()
    })
    .await;
    let boom = removed_at(&ev, cr.id).unwrap();
    // The blast geometry: one Explode packet, unpowered radius 3.0, centred
    // on the creeper (Creeper.explodeCreeper:237-244 passes getX/getY/getZ;
    // the radius field is 2x the explosionRadius — edge_breed_transform
    // observed 6.0 for a POWERED creeper, so 3.0 pins the unpowered one).
    let explodes: Vec<&Cb> = ev
        .iter()
        .filter(|e| matches!(e.pkt, Cb::Explode { .. }))
        .map(|e| &e.pkt)
        .collect();
    assert_eq!(
        explodes.len(),
        1,
        "PRECONDITION: exactly one Explode packet (the blast): found {}\n{}",
        explodes.len(),
        fmt_events(&ev)
    );
    match explodes[0] {
        Cb::Explode { center, radius, .. } => {
            assert!(
                (*radius - 3.0).abs() < 1e-4,
                "vanilla: an unpowered creeper blast has radius field 3.0 \
                 (explosionRadius 3, Creeper.java:122,240-244); got {radius}"
            );
            let dx = center[0] - CREEPER[0];
            let dy = center[1] - CREEPER[1];
            let dz = center[2] - CREEPER[2];
            assert!(
                dx * dx + dy * dy + dz * dz < 0.01,
                "vanilla: the blast centres on the creeper ({CREEPER:?}); \
                 got {center:?}"
            );
        }
        _ => unreachable!(),
    }
    (c, m, boom, iid)
}

/// VANILLA: module docs (MOB interaction + griefing OFF -> KEEP: items are
///   spared by `ignoreExplosion` and NO blocks break).
/// SETUP: the blast scene with `mob_griefing false`.
/// EXPECT: the stone item (2.236 blocks from the centre, damage ~22.4 if
///   it were hit) is STILL present 5 ticks after the blast, and the window
///   holds NO block-change packet at all (the KEEP interaction breaks
///   nothing).
/// WHY: the blast demonstrably happened (one Explode packet, radius 3.0,
///   centred on the creeper; the creeper removed) — the item's survival is
///   the gate, not a missing blast. The rig player at HOME stands 3.0
///   blocks from the centre — INSIDE the blast (dist 0.5) — and the
///   CREATIVE rig absorbs it (`Player.hurtServer:681-682`: `abilities.
///   invulnerable` refuses any type outside `#bypasses_invulnerability`,
///   which lists only out_of_world and generic_kill).
/// DETECTS: a backend that destroys items (or blocks) with griefing off.
/// LIMITS: the SmolMC side cannot construct the scene — the item summon is
///   the ENT-edge_drops-01 gate — so this row is stock evidence; the
///   SmolMC creeper path consumes the rule for BLOCKS only
///   (`mobs.rs:1025-1026`), which the G1 documentation cross-references.
async fn sc_creeper_blast_griefing_off(b: &Backend) {
    let (c, m, _boom, iid) = creeper_blast_scene(b, true).await;
    step(b, 5).await;
    let all = c.events_since(m);
    assert_eq!(
        removed_at(&all, iid),
        None,
        "vanilla: with `mob_griefing false` the creeper blast is \
         BlockInteraction.KEEP (ServerLevel.explode:1288-1290) -> \
         shouldAffectBlocklikeEntities false -> the item ignores the \
         explosion (ItemEntity.ignoreExplosion:324-326):\n{}",
        fmt_events(&all)
    );
    // The KEEP interaction breaks no blocks: neither single-block updates
    // nor bulk section updates may appear in the whole scene window.
    let block_changes = all
        .iter()
        .filter(|e| matches!(e.pkt, Cb::BlockUpdate { .. } | Cb::SectionBlocks { .. }))
        .count();
    assert_eq!(
        block_changes,
        0,
        "vanilla: KEEP breaks no blocks — the blast window holds \
         {block_changes} block-change packets:\n{}",
        fmt_events(&all)
    );
    c.assert_healthy();
}

/// VANILLA: module docs (MOB interaction + griefing ON (default) ->
///   DESTROY_WITH_DECAY: items in the falloff ARE hit).
/// SETUP: the blast scene with the default rule.
/// EXPECT: the stone item is removed on the blast tick itself
///   (`level.explode` is synchronous — `edge_breed_transform.rs` trap note).
/// WHY: damage ~22.4 vs health 5 at d = 2.236 (support self-check); the
///   same geometry that griefing OFF spares is destroyed here — the pair
///   (this row + the row above) pins the rule as the ONLY difference. The
///   player's own exposure is absorbed by the creative rig (see the G2
///   row's WHY).
/// DETECTS: mob blasts never touching items, a wrong blast radius for the
///   unpowered creeper.
/// LIMITS: the SmolMC side fails at the item-summon setup gate
///   (ENT-edge_drops-01). SmolMC's reachable blast-item gap is carried by
///   the G1 Q-drop row (TNT) and recorded in the area doc.
async fn sc_creeper_blast_griefing_on(b: &Backend) {
    let (c, m, boom, iid) = creeper_blast_scene(b, false).await;
    let all = c.events_since(m);
    assert_eq!(
        removed_at(&all, iid),
        Some(boom),
        "vanilla: with the default `mob_griefing true` the creeper blast \
         (ExplosionInteraction.MOB, Creeper.java:244) destroys the item \
         2.236 blocks away (damage ~22.4 vs health 5) on the blast tick \
         itself:\n{}",
        fmt_events(&all)
    );
    c.assert_healthy();
}

/// VANILLA: module docs (the pickup gate: `CanPickUpLoot:1b` + griefing on
///   -> the first `aiStep` takes the sword into the mainhand).
/// SETUP: a NoAI zombie with `CanPickUpLoot:1b` and an iron sword item 1
///   block north (inside `inflate(1,0,1)` of the zombie box).
/// EXPECT: within 10 ticks — exactly one TakeItemEntity(item, zombie, 1),
///   a SetEquipment pairing the zombie's slot 0 (MAINHAND) with
///   iron_sword, and the item entity removed (all on the first aiStep).
/// WHY: `Mob.aiStep:517-530` runs unconditionally in `LivingEntity.tick`
///   2953-2955 (NoAI gates goals, not aiStep); the item at the same block
///   is inside the inflated reach; `wantsToPickUp` (base
///   `canHoldItem` = true; the Zombie override rejects only glow ink sacs);
///   `pickUpItem` -> `equipItemIfPossible` (empty mainhand -> replace) ->
///   `take` -> `ClientboundTakeItemEntityPacket` -> the stack empties ->
///   `discard`.
/// DETECTS: pickup never happening, the wrong collector id, the wrong slot,
///   the item surviving.
/// LIMITS: SmolMC fails at the item-summon setup gate (ENT-edge_drops-01);
///   it ALSO has no pickup logic at all (no `canPickUpLoot` consumer in
///   `replication/mobs.rs`) and drops the NBT — recorded in the area doc.
async fn sc_looting_zombie_picks_up_sword(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let z = ssummon(
        b,
        &c,
        "zombie",
        [2.5, 64.0, 4.5],
        "{NoAI:1b,CanPickUpLoot:1b}",
    )
    .await;
    let m = c.mark();
    let (_, iid, _, _) = dsummon(
        b,
        &c,
        "item",
        [2.5, 64.0, 3.5],
        "{Item:{id:\"minecraft:iron_sword\",count:1}}",
    )
    .await;
    // STOCK TIME IS FROZEN by the rig setup (`b.freeze()`): the pickup
    // needs the zombie's aiStep TICK, so the window must STEP
    // (`wait` advances `tick step 1` per poll on stock); the quiet-polling
    // `wait_events` never sees it (first stock run `drops2_stock1.log`:
    // 40 quiet periods, zero TakeItemEntity; probe `drops2_probe1.log`
    // with stepping: take+equip+discard on the FIRST aiStep tick).
    let ev = wait(b, &c, m, 10, "the zombie picking up the sword", |ev| {
        takes_of(ev, iid)
            .iter()
            .any(|(_, _, collector, amount)| *collector == z.id && *amount == 1)
            && super::edge_spawn_support::equipment(ev, z.id)
                .iter()
                .any(|(slot, name)| *slot == 0 && name == "iron_sword")
            && removed_at(ev, iid).is_some()
    })
    .await;
    let tk = takes_of(&ev, iid);
    assert_eq!(
        tk.iter().filter(|(_, item, _, _)| *item == iid).count(),
        1,
        "vanilla: exactly one TakeItemEntity for the sword (one aiStep \
         pass, amount 1):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(tk[0].3, 1, "TakeItemEntity amount (the whole stack)");
    let eq = super::edge_spawn_support::equipment(&ev, z.id);
    assert!(
        eq.iter()
            .any(|(slot, name)| *slot == 0 && name == "iron_sword"),
        "vanilla: the sword lands in the MAINHAND (slot 0, \
         Mob.equipItemIfPossible:589-620): {eq:?}\n{}",
        fmt_events(&ev)
    );
    assert!(
        removed_at(&ev, iid).is_some(),
        "vanilla: the item entity is discarded once the stack empties \
         (Mob.pickUpItem:582-584):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: module docs (the gate's negative: `CanPickUpLoot` defaults to
///   FALSE — `Mob.java:140,152` — so no pickup happens even with the item
///   in reach).
/// SETUP: a plain NoAI zombie (no `CanPickUpLoot` tag) and the same sword
///   item 1 block north; 20 ticks (double the pickup window).
/// EXPECT: no TakeItemEntity for the item, the item still present, and no
///   equipment pairing on the zombie.
/// WHY: the positive trigger held in this very scene — the item exists, is
///   inside the inflated reach, has no pickup delay — and the gate
///   (`Mob.aiStep:518`) still refused: only the flag differs from the row
///   above.
/// DETECTS: pickup ignoring `CanPickUpLoot`, the flag defaulting true.
/// LIMITS: SmolMC fails at the item-summon setup gate (ENT-edge_drops-01).
async fn sc_plain_zombie_never_picks_up_sword(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let z = ssummon(b, &c, "zombie", [2.5, 64.0, 4.5], "{NoAI:1b}").await;
    let m = c.mark();
    let (_, iid, _, _) = dsummon(
        b,
        &c,
        "item",
        [2.5, 64.0, 3.5],
        "{Item:{id:\"minecraft:iron_sword\",count:1}}",
    )
    .await;
    // Positive trigger evidence: both entities exist at the known spots.
    let ev = c.events_since(m);
    assert!(
        added(&ev, vanilla::entity_type("item"))
            .iter()
            .any(|(_, id, _, _)| *id == iid),
        "PRECONDITION: the sword item must exist in this scene:\n{}",
        fmt_events(&ev)
    );
    step(b, 20).await;
    let ev = c.events_since(m);
    assert!(
        takes_of(&ev, iid).is_empty(),
        "vanilla: a zombie WITHOUT CanPickUpLoot (default false, \
         Mob.java:152) must not pick the sword up (Mob.aiStep:518 gate):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        removed_at(&ev, iid),
        None,
        "vanilla: the sword item must still be on the ground:\n{}",
        fmt_events(&ev)
    );
    let eq = super::edge_spawn_support::equipment(&ev, z.id);
    assert!(
        eq.iter().all(|(_, name)| name != "iron_sword"),
        "vanilla: the zombie's mainhand must stay empty: {eq:?}"
    );
    c.assert_healthy();
}

/// VANILLA: module docs (the piglin branch: `Piglin.wantsToPickUp` ANDs
///   the rule + the flag + `PiglinAi.wantsToPickup`; a LOVED item goes to
///   the OFF HAND with a guaranteed drop).
/// SETUP: a NoAI piglin with `CanPickUpLoot:1b` and a GOLDEN SWORD item 1
///   block north (`#minecraft:piglin_loved` member).
/// EXPECT: within 10 ticks — TakeItemEntity(item, piglin, 1), a
///   SetEquipment pairing slot 1 (OFFHAND) with golden_sword, and the item
///   entity removed.
/// WHY: `PiglinAi.wantsToPickup:397-409` — loved item ->
///   `isNotHoldingLovedItemInOffHand` (offhand empty) && `hasSpace`
///   (`Piglin.canAddToInventory:126-128`, empty inventory) ->
///   `Piglin.pickUpItem:389-392` -> `PiglinAi.pickUpItem:256-282`:
///   `take(itemEntity, 1)` + `removeOneItemFromItemEntity` (discard) +
///   loved -> `holdInOffhand` -> `setItemSlotAndDropWhenKilled(OFFHAND)` —
///   wire slot 1 (`EquipmentSlot.java:14`).
/// DETECTS: the piglin pickup predicate ignored, the loved item landing in
///   the mainhand, the piglin refusing gold.
/// LIMITS: SmolMC cannot summon a piglin at all (21-kind roster,
///   `replication/mobs.rs:44-99` — no piglin) — the row fails at the FIRST summon
///   (`commands.summon.failed`, the documented roster mask); the piglin's
///   own rule check (`Piglin.java:365`) is redundant with `Mob.aiStep:518`
///   (the loop never runs with the rule off) — noted, not separately
///   witnessed.
async fn sc_piglin_holds_golden_sword_in_offhand(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let p = ssummon(
        b,
        &c,
        "piglin",
        [2.5, 64.0, 4.5],
        "{NoAI:1b,CanPickUpLoot:1b}",
    )
    .await;
    let m = c.mark();
    let (_, iid, _, _) = dsummon(
        b,
        &c,
        "item",
        [2.5, 64.0, 3.5],
        "{Item:{id:\"minecraft:golden_sword\",count:1}}",
    )
    .await;
    // STOCK TIME IS FROZEN by the rig setup (`b.freeze()`): the pickup
    // needs the piglin's aiStep TICK, so the window must STEP (`wait`
    // advances `tick step 1` per poll on stock); the quiet-polling
    // `wait_events` never sees it (first stock run `drops2_stock1.log`:
    // 40 quiet periods, zero TakeItemEntity; probe `drops2_probe1.log`
    // with stepping: the same zombie-side chain fires on the first tick).
    let ev = wait(
        b,
        &c,
        m,
        10,
        "the piglin picking up the golden sword",
        |ev| {
            takes_of(ev, iid)
                .iter()
                .any(|(_, _, collector, amount)| *collector == p.id && *amount == 1)
                && super::edge_spawn_support::equipment(ev, p.id)
                    .iter()
                    .any(|(slot, name)| *slot == 1 && name == "golden_sword")
                && removed_at(ev, iid).is_some()
        },
    )
    .await;
    let tk = takes_of(&ev, iid);
    assert_eq!(
        tk.iter().filter(|(_, item, _, _)| *item == iid).count(),
        1,
        "vanilla: exactly one TakeItemEntity for the golden sword:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(tk[0].3, 1, "TakeItemEntity amount");
    let eq = super::edge_spawn_support::equipment(&ev, p.id);
    assert!(
        eq.iter()
            .any(|(slot, name)| *slot == 1 && name == "golden_sword"),
        "vanilla: a piglin holds a LOVED item in the OFF HAND (slot 1, \
         PiglinAi.pickUpItem:269-272 -> holdInOffHand:284-290): {eq:?}\n{}",
        fmt_events(&ev)
    );
    assert!(
        removed_at(&ev, iid).is_some(),
        "vanilla: the item entity is discarded (PiglinAi.\
         removeOneItemFromItemEntity:292-296+):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

use super::edge_spawn_support::dual;
dual! {
    tnt_destroys_qdropped_item_with_griefing_off => sc_tnt_griefing_off_qdrop();
    creeper_blast_sparing_item_with_griefing_off => sc_creeper_blast_griefing_off();
    creeper_blast_destroying_item_with_griefing_on => sc_creeper_blast_griefing_on();
    looting_zombie_picks_up_sword => sc_looting_zombie_picks_up_sword();
    plain_zombie_never_picks_up_sword => sc_plain_zombie_never_picks_up_sword();
    piglin_holds_golden_sword_in_offhand => sc_piglin_holds_golden_sword_in_offhand();
}
