//! `edge_tax_monsters_ranged_enderman_core` — the ENDERMAN slice scenarios
//! (T1): the anger/calm synched-data contract, the `/summon` carried-block
//! wire surface, the carried-block death drop, the water-sensitivity drown
//! hit + water flight, the non-living-damage teleport bounds, the aggro
//! towards-teleport bound and the first-ambient scream/plain dichotomy.
//! Status: AWAITING VALIDATION (every case; the stock witnesses carry the
//! contract — SmolMC cannot create an enderman, see the support mask
//! inventory).
//!
//! All expectations come from `unz/net/minecraft/world/entity/monster/
//! Enderman.java`, `NeutralMob.java`, `Mob.java`, `LivingEntity.java` and
//! the loot table / tags under `unz/data/`; citations inline and in the
//! support module header.

use super::edge_spawn_support::summon;
use super::edge_tax_monsters_ranged_enderman_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const OP_ER: &str = "TaxEr1";

/// Operator cell (8 blocks east of the enderman cell in the anger rows).
const OP_POS: [f64; 3] = [8.5, 64.0, 8.5];
/// Enderman cell for the short-window rows.
const EM_POS: [f64; 3] = [10.5, 64.0, 8.5];
/// Water cell for the drown row (golem-row pattern).
const WATER_POS: [f64; 3] = [10.5, 64.0, 10.5];
/// Pen cell for the long-window rows (enderman pinned; operator 13 blocks
/// east — inside the 16-block ambient range, outside any melee reach).
const PEN_CELL: [i32; 3] = [10, 64, 8];
const PEN_OP: [f64; 3] = [23.5, 64.0, 8.5];
/// Teleport-towards row: operator 20 blocks east (> 16 = the
/// `distanceToSqr > 256` gate, `Enderman.java:630`).
const TOWARDS_OP: [f64; 3] = [30.5, 64.0, 8.5];

/// `/damage <target> <amount> <type> by <player>` — the
/// `DamageCommand.register` form (`server/commands/DamageCommand.java:27-48`;
/// the `by` branch builds `new DamageSource(type, entity)` at `:33-35`)
/// whose `source.getEntity()` is the player, so `hurtServer`
/// (`Enderman.java:396`) takes the LivingEntity branch (no random teleport
/// on the hit) and the damage path records the attacker
/// (`LivingEntity.java:1309,1469-1477`). Reply key:
/// `commands.damage.success` (`DamageCommand.java:43`).
fn damage_by(op: &str) -> String {
    format!("damage @e[type=minecraft:enderman,limit=1] 1.0 minecraft:generic by {op}")
}

dual!(
    sc_enderman_hurt_by_player_angers_creepy_before_stared_at /
    stock_enderman_hurt_by_player_angers_creepy_before_stared_at =>
        enderman_hurt_by_player_angers_creepy_before_stared_at();
    sc_enderman_creative_calm_resets_creepy_and_stared /
    stock_enderman_creative_calm_resets_creepy_and_stared =>
        enderman_creative_calm_resets_creepy_and_stared();
    sc_enderman_summon_nbt_carried_block_syncs_index_16 /
    stock_enderman_summon_nbt_carried_block_syncs_index_16 =>
        enderman_summon_nbt_carried_block_syncs_index_16();
    sc_enderman_kill_drops_only_carried_block_and_pearls_max_one /
    stock_enderman_kill_drops_only_carried_block_and_pearls_max_one =>
        enderman_kill_drops_only_carried_block_and_pearls_max_one();
    sc_enderman_water_drown_hit_then_flees_water /
    stock_enderman_water_drown_hit_then_flees_water =>
        enderman_water_drown_hit_then_flees_water();
    sc_enderman_generic_damage_applies_and_teleport_stays_in_bounds /
    stock_enderman_generic_damage_applies_and_teleport_stays_in_bounds =>
        enderman_generic_damage_applies_and_teleport_stays_in_bounds();
    sc_enderman_anger_teleports_towards_player_within_bound /
    stock_enderman_anger_teleports_towards_player_within_bound =>
        enderman_anger_teleports_towards_player_within_bound();
    sc_enderman_first_ambient_is_scream_when_angry /
    stock_enderman_first_ambient_is_scream_when_angry =>
        enderman_first_ambient_is_scream_when_angry();
    sc_enderman_first_ambient_is_plain_when_calm /
    stock_enderman_first_ambient_is_plain_when_calm =>
        enderman_first_ambient_is_plain_when_calm();
);

/// VANILLA: `server/commands/DamageCommand.java:27-48` `/damage ... by
/// <player>` builds `new DamageSource(type, entity)`; `hurtServer`
/// (`Enderman.java:395-398`) takes the LivingEntity branch (no random
/// teleport); `LivingEntity.hurtServer` `resolveMobResponsibleForDamage`
/// (`LivingEntity.java:1309,1469-1477`) → `setLastHurtByMob(player)` —
/// timestamp = the enderman's `tickCount` (`:655-658`) — then
/// `HurtByTargetGoal` (`Enderman.java:106`) sets the target →
/// `Enderman.setTarget` (`:121-138`) flips `DATA_CREEPY` (wire 17) true.
/// `DATA_STARED_AT` (wire 18) flips LATER: `updatePersistentAnger`
/// (`Enderman.aiStep:227`) records `persistentAngerTarget` on a following
/// tick, then `EndermanLookForPlayerGoal` (priority 1) `canUse` turns true
/// via `isAngryAt` and its `start()` (`:574-578`) calls
/// `setBeingStaredAt` — taking over the TARGET flag from the running
/// HurtByTargetGoal (observed live: CREEPY at damage+1, STARED_AT at
/// damage+3, `scratchpad/entities/logs/probe-latedamage.log`).
/// PATH: operator `/damage ... 1.0 minecraft:generic by <op>` AFTER the
/// enderman has ticked (a same-tick damage stores timestamp 0, equal to
/// `HurtByTargetGoal`'s initial `timestamp` field, so `canUse` would stay
/// false forever — `LivingEntity.java:655-658`; live probe) →
/// SetEntityData(17 true) → goal handoff → SetEntityData(18 true).
/// EXPECT: within 70 ticks of the command: a `Bool true` at index 17, a
/// `Bool true` at index 18, tick(17) ≤ tick(18); health 40.0 → 39.0
/// (`createAttributes` MAX_HEALTH 40.0, `:116-118`; 1.0 damage).
/// WHY: the ordering is forced by the anger-target bootstrap: `setTarget`
/// happens on the damage tick, the goal handoff needs
/// `persistentAngerTarget` recorded first (one tick later at the earliest).
/// DETECTS: missing CREEPY sync on aggro, STARED_AT set by the same call
/// (wrong ordering), damage not applied, wrong wire indices.
/// LIMITS: the enderman may melee the operator later (outside the 12-tick
/// window); NoAI is NOT used because the target goals must tick
/// (`LivingEntity.java:3261,3317` gate `serverAiStep` on `isEffectiveAi`).
async fn enderman_hurt_by_player_angers_creepy_before_stared_at(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_ER, OP_POS).await;
    let em = summon(b, &a, "enderman", EM_POS, "").await;
    steps(b, 5).await;
    let m = a.mark();
    cmd(b, &a, &damage_by(OP_ER), "commands.damage.success").await;
    let ev = await_event(b, &a, m, 70, "CREEPY(17) and STARED_AT(18) true", |ev| {
        bool_reports(ev, em.id, IDX_CREEPY).iter().any(|(_, v)| *v)
            && bool_reports(ev, em.id, IDX_STARED_AT)
                .iter()
                .any(|(_, v)| *v)
    })
    .await;
    let creepy = bool_reports(&ev, em.id, IDX_CREEPY)
        .into_iter()
        .find(|(_, v)| *v)
        .expect("predicate proved CREEPY true")
        .0;
    let stared = bool_reports(&ev, em.id, IDX_STARED_AT)
        .into_iter()
        .find(|(_, v)| *v)
        .expect("predicate proved STARED_AT true")
        .0;
    assert!(
        creepy <= stared,
        "vanilla: CREEPY flips at setTarget on the damage tick, STARED_AT \
         only at the later goal handoff (Enderman.java:130-135 vs :574-578 \
         + the persistentAngerTarget bootstrap): CREEPY tick {creepy} > \
         STARED_AT tick {stared}\n{}",
        fmt_events(&ev)
    );
    steps(b, 2).await;
    assert_eq!(
        meta_float(&a, em.id, IDX_HEALTH),
        Some(39.0),
        "vanilla: /damage 1.0 leaves 39.0 of the 40.0 max health \
         (Enderman.java:116-118)"
    );
    a.assert_healthy();
}

/// VANILLA: `NeutralMob.updatePersistentAnger` (`world/entity/NeutralMob.java`,
/// called every tick server-side from `Enderman.aiStep:227` with
/// `stayAngryIfTargetPresent = true`): while a target is present it
/// re-samples `startPersistentAngerTimer()` (`Enderman.java:149-151`,
/// `PERSISTENT_ANGER_TIME = TimeUtil.rangeOfSeconds(20, 39) =
/// UniformInt.of(400, 780)`, `util/TimeUtil.java:17-19`) EVERY tick, so the
/// anger never expires while the target lives; the target persists through
/// `TargetGoal.canContinueToUse` (follow range, `TargetGoal.java:42-72`;
/// after the goal handoff the continuing goal is
/// `EndermanLookForPlayerGoal`, whose `isAngryAt` stays true because
/// `updatePersistentAnger` re-records `persistentAngerTarget` every tick).
/// The player turning CREATIVE hits the `player.isCreative()` branch →
/// `stopBeingAngry()` → `setTarget(null)` → `Enderman.setTarget`
/// (`:125-129`) clears BOTH `DATA_CREEPY` (17) and `DATA_STARED_AT` (18).
/// PATH: operator Resistance V + aggro via `/damage ... by <op>` (after
/// ticking — see R1) → CREEPY true → 420 survival ticks (still true — the
/// negative half; the enderman melee-s the Resistance-V operator harmlessly)
/// → `gamemode creative` → next `aiStep` (≤ 3 ticks) →
/// SetEntityData(17 false, 18 false).
/// EXPECT: CREEPY true at 420 survival ticks; both indices false within 3
/// ticks of the gamemode change.
/// WHY: a one-shot 400–780-t implementation would show CREEPY false
/// somewhere in [400, 780]; the per-tick re-sample makes 420 survival
/// ticks provably still angry, and creative is the only deterministic
/// calm trigger that does not move the target out of range. The
/// enderman stays within the follow range 64 the whole time (2 blocks at
/// the start; knockback keeps it well inside).
/// DETECTS: anger timer expiring despite a live target (wrong
/// re-sample), calm not clearing CREEPY/STARED_AT, wrong indices.
/// LIMITS: the [400,780] range itself is not wire-observable
/// (`persistentAngerEndTime` never synced) — only the still-angry
/// invariant at 420 ticks is asserted. NO stone pen is used: the 3-high
/// pen blocks line of sight, and the live probe (`probe-calm-full.log`)
/// showed LOS-blocked aggro delaying CREEPY to damage+50 and expiring at
/// +350 (`TargetGoal.canContinueToUse` unseenTicks through pen walls) —
/// inside the 420 window. Instead the operator takes Resistance V
/// (`effect_to`, `EffectCommands` amp 4 → 100% reduction) so the
/// melee-ing enderman cannot kill the player (`NeutralMob.playerDied`
/// forgiveness would otherwise break the window), and the goal handoff
/// keeps the target via `continueAggroTargetConditions`
/// (ignoreLineOfSight, `Enderman.java:555`).
async fn enderman_creative_calm_resets_creepy_and_stared(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_ER, OP_POS).await;
    effect_to(b, &a, OP_ER, "resistance", 100000, 4).await;
    let em = summon(b, &a, "enderman", EM_POS, "").await;
    steps(b, 5).await;
    let m = a.mark();
    cmd(b, &a, &damage_by(OP_ER), "commands.damage.success").await;
    let ev = await_event(b, &a, m, 70, "CREEPY(17) true after aggro", |ev| {
        bool_reports(ev, em.id, IDX_CREEPY).iter().any(|(_, v)| *v)
    })
    .await;
    assert!(
        bool_reports(&ev, em.id, IDX_CREEPY).iter().any(|(_, v)| *v),
        "setup: aggro must set CREEPY:\n{}",
        fmt_events(&ev)
    );
    bulk_steps(b, 420, 50).await;
    assert_eq!(
        meta_bool(&a, em.id, IDX_CREEPY),
        Some(true),
        "vanilla: updatePersistentAnger re-samples the [400,780]-tick anger \
         timer EVERY tick while the target is present (Enderman.aiStep:227 \
         → NeutralMob.updatePersistentAnger stayAngryIfTargetPresent=true), \
         so CREEPY(17) must still be true 420 survival ticks after aggro"
    );
    let m2 = a.mark();
    set_creative(b, &a).await;
    let ev2 = await_event(b, &a, m2, 3, "CREEPY(17)+STARED_AT(18) false", |ev| {
        bool_reports(ev, em.id, IDX_CREEPY).iter().any(|(_, v)| !*v)
            && bool_reports(ev, em.id, IDX_STARED_AT)
                .iter()
                .any(|(_, v)| !*v)
    })
    .await;
    assert!(
        bool_reports(&ev2, em.id, IDX_CREEPY)
            .iter()
            .any(|(_, v)| !*v)
            && bool_reports(&ev2, em.id, IDX_STARED_AT)
                .iter()
                .any(|(_, v)| !*v),
        "vanilla: creative → stopBeingAngry → setTarget(null) clears both \
         flags (Enderman.java:125-129):\n{}",
        fmt_events(&ev2)
    );
    a.assert_healthy();
}

/// VANILLA: `server/commands/SummonCommand.java:45-46` — the NBT form of
/// `/summon` passes `finalize = FALSE` to `spawnEntity` (the no-NBT forms
/// pass `true`, `:42-44`); `createEntity` (`:50-62`) applies the NBT via
/// `EntityType.loadEntityRecursive` either way, and
/// `Enderman.readAdditionalSaveData` (`Enderman.java:205-211`) reads
/// `carriedBlockState` via `BlockState.CODEC` into `setCarriedBlock`
/// (`:358-360`) → `DATA_CARRY_STATE` (wire 16, OPTIONAL_BLOCK_STATE:
/// `VarInt` block id, 0 = empty — `EntityDataSerializers.java:73-89`
/// encodes `Block.getId(state)`).
/// `BlockState.CODEC` (`world/level/block/state/BlockState.java:11-18`) is
/// `either(BLOCK.byNameCodec(), FULL_CODEC).xmap(...)` — a DEFAULT block
/// state encodes as the plain block NAME STRING (the live probe
/// `probe-enderman.log` R3 run showed the compound `{Name:...}` form is
/// NOT read: NoAI from the same compound applied, carriedBlockState did
/// not).
/// PATH: `/summon minecraft:enderman ... {NoAI:1b,carriedBlockState:
/// "minecraft:dirt"}` → AddEntity at the snapped position → SetEntityData
/// with index 16 = the dirt block id.
/// EXPECT: index 16 present with a NON-ZERO VarInt (the empty-Optional
/// marker 0 rejected), and the AddEntity position exactly the summon
/// position (`SummonCommand` snaps to pos). The EXACT runtime block id is
/// an **UNRESOLVED ORACLE GAP — NOT approved coverage**: the unz
/// declaration order (`Blocks.java:85-94`: air, stone, granite,
/// polished-granite, diorite, polished-diorite, andesite,
/// polished-andesite, grass-block, dirt → dirt = 9 zero-based) and the
/// generated datagen table agree on 9, but the live server's wire value
/// is 10 (gate-3 R4/R3 probe: `left: 10, right: 9`) — the runtime
/// `BuiltInRegistries.BLOCK` insertion order carries one entry before
/// dirt that the static derivations do not reproduce; blocks are not part
/// of the join-time synced registries, so the discrepancy is unresolved
/// (area doc: Harness issues). Index presence + non-empty encoding stay
/// exact.
/// WHY: the index derivation (ClassTreeIdRegistry chain: Mob 15 → Enderman
/// 16/17/18 in JLS declaration order) is in the support header; the
/// non-zero check rejects the empty-Optional encoding.
/// DETECTS: carried-block NBT ignored, wrong wire index, empty encoding,
/// position snap wrong.
/// LIMITS: NoAI is used because no goal is needed; the exact block-id
/// equality is NOT asserted (oracle gap above — do not read this row as
/// covering the id).
async fn enderman_summon_nbt_carried_block_syncs_index_16(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_ER, OP_POS).await;
    let m = a.mark();
    let em = summon(
        b,
        &a,
        "enderman",
        EM_POS,
        "{NoAI:1b,carriedBlockState:\"minecraft:dirt\"}",
    )
    .await;
    let ev = await_event(b, &a, m, 5, "CARRY_STATE(16) synced", |ev| {
        ev.iter().any(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == em.id => values
                .iter()
                .any(|(k, v)| *k == IDX_CARRY_STATE && matches!(v, MetaValue::OptBlockState(_))),
            _ => false,
        })
    })
    .await;
    let got = ev.iter().find_map(|e| match &e.pkt {
        Cb::EntityData { id, values } if *id == em.id => values.iter().find_map(|(k, v)| {
            if *k == IDX_CARRY_STATE {
                match v {
                    MetaValue::OptBlockState(x) => Some(*x),
                    other => panic!(
                        "vanilla: index 16 is OPTIONAL_BLOCK_STATE \
                         (EntityDataSerializers.java:73-89), got {other:?}"
                    ),
                }
            } else {
                None
            }
        }),
        _ => None,
    });
    let bid = got.expect("predicate proved index 16 present");
    assert_ne!(
        bid, 0,
        "vanilla: a carried block encodes as the block id, 0 is the \
         empty-Optional marker (EntityDataSerializers.java:76-79)"
    );
    assert_eq!(
        pos_of(&a, em.id),
        Some(EM_POS),
        "vanilla: SummonCommand snaps the entity to the summon position"
    );
    a.assert_healthy();
}

/// VANILLA: `LivingEntity.dropAllDeathLoot` (`world/entity/LivingEntity.java
/// :1648-1659`): `shouldDropLoot` (`:592-594` = `!isBaby && MOB_DROPS`,
/// default true) gates `dropFromLootTable` + `dropCustomDeathLoot`. The
/// loot table `unz/data/minecraft/loot_table/entities/enderman.json` has NO
/// `killed_by_player` condition in this build: 1 roll of `minecraft:
/// ender_pearl`, `set_count uniform(0, 1)` + `enchanted_count_increase`
/// looting (0 without looting) → every OBSERVED pearl stack is exactly 1
/// and a kill may legally drop 0. `Enderman.dropCustomDeathLoot`
/// (`Enderman.java:337-354`) drops `carryingBlock.getDrops(params)` only
/// when `getCarriedBlock() != null` — a carried DIRT block's drops are the
/// `Items.DIRT` stack (`Items.java:127`
/// `registerBlock(BlockItemIds.DIRT, Blocks.DIRT)`), a DIFFERENT item from
/// `Items.GRASS_BLOCK` (`Items.java:126`) — the row asserts the numeric
/// registry id (`vanilla::item_id`, wire-verified: dirt = 55) AND the
/// registry name, so a grass-block drop (id 54) is rejected by identity,
/// not by a display-name fuzzy match (support self-check pins the
/// distinction). `/kill` execution: `KillCommand.java:33-44`
/// (`entity.kill(level)` + `RESPONSE_KILL` feedback; reply key
/// `commands.kill.success.multiple` for 2 targets).
/// PATH: two NoAI endermen (the carrier summoned with `carriedBlockState:
/// "minecraft:dirt"` — the name-string form of `BlockState.CODEC`,
/// `BlockState.java:11-18`; the NBT `/summon` form passes
/// `finalize = false`, `SummonCommand.java:45-46`) →
/// `/kill @e[type=minecraft:enderman]` → 2× RemoveEntities + ItemEntity
/// AddEntity/SetEntityData(DATA_ITEM 8).
/// EXPECT: both removals within 30 ticks (`deathTime` 20 before discard,
/// `LivingEntity.java:580-581`); exactly ONE dirt ItemEntity (id ==
/// `vanilla::item_id("minecraft:dirt")`, name "dirt", count 1) within 2.0
/// of the carrier; every pearl stack count == 1 (id == pearl's registry
/// id); at most 2 pearls.
/// WHY: the two-enderman design makes the dirt assertion non-vacuous (a
/// plain enderman must NOT produce a dirt drop); the pearl count==1
/// constraint is exact for looting 0 (uniform(0,1) max 1); item identity
/// is the registry id + name pair, per Items.java:126-127.
/// DETECTS: carried block dropped by the plain enderman, a wrong-item
/// drop (grass-block etc.), pearl count > 1, missing removals.
/// LIMITS: a 0-pearl outcome is legal vanilla (P = 1/2 per kill without
/// looting), so the pearl checks only constrain stacks that appear; the
/// window keeps the drops before any pickup could occur; XP orbs are NOT
/// dropped by /kill (no killer → `dropExperience` gate
/// `LivingEntity.java:1663-1667`).
async fn enderman_kill_drops_only_carried_block_and_pearls_max_one(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_ER, OP_POS).await;
    let carrier = summon(
        b,
        &a,
        "enderman",
        [10.5, 64.0, 8.5],
        "{NoAI:1b,carriedBlockState:\"minecraft:dirt\"}",
    )
    .await;
    let plain = summon(b, &a, "enderman", [14.5, 64.0, 8.5], "{NoAI:1b}").await;
    let m = a.mark();
    cmd(
        b,
        &a,
        "kill @e[type=minecraft:enderman]",
        "commands.kill.success.multiple",
    )
    .await;
    let ev = await_event(b, &a, m, 30, "both RemoveEntities", |ev| {
        removed_at(ev, carrier.id).is_some() && removed_at(ev, plain.id).is_some()
    })
    .await;
    assert!(
        removed_at(&ev, carrier.id).is_some() && removed_at(&ev, plain.id).is_some(),
        "vanilla: /kill removes both endermen (RemoveEntities):\n{}",
        fmt_events(&ev)
    );
    let item_kind = vanilla::entity_type("item");
    let dirt_id = vanilla::item_id("minecraft:dirt");
    let pearl_id = vanilla::item_id("minecraft:ender_pearl");
    let mut dirt: Vec<(i32, [f64; 3], i32)> = Vec::new();
    let mut pearls: Vec<i32> = Vec::new();
    for e in &ev {
        if let Cb::AddEntity { id, kind, pos, .. } = e.pkt.clone() {
            if kind == item_kind {
                // Area-local identity reader: the DATA_ITEM(8) stack's
                // NUMERIC registry id + count (Items.java:126-127 identity;
                // the support self-check pins dirt != grass-block).
                let stack = ev
                    .iter()
                    .rev()
                    .find_map(|e2| match &e2.pkt {
                        Cb::EntityData { id: i, values } if *i == id => {
                            values.iter().find_map(|(_, v)| match v {
                                MetaValue::Stack(s) => Some(s.clone()),
                                _ => None,
                            })
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| {
                        panic!(
                            "item entity {id} must sync DATA_ITEM(8):\n{}",
                            fmt_events(&ev)
                        )
                    });
                if stack.item == dirt_id {
                    assert_eq!(
                        stack.count, 1,
                        "vanilla: dirt drops as a single item \
                         (Block.getDrops, Items.java:127), got {}",
                        stack.count
                    );
                    dirt.push((id, pos, stack.count));
                } else if stack.item == pearl_id {
                    assert_eq!(
                        stack.count, 1,
                        "vanilla: ender_pearl set_count uniform(0,1) with \
                         looting 0 → an observed pearl stack is exactly 1, \
                         got {}",
                        stack.count
                    );
                    pearls.push(id);
                } else {
                    panic!(
                        "vanilla: enderman death drops only ender_pearl (loot \
                         table) + the carried block's drops \
                         (Enderman.java:337-354); got item {} ({})",
                        stack.item,
                        vanilla::item_name(stack.item)
                    );
                }
            }
        }
    }
    assert_eq!(
        dirt.len(),
        1,
        "vanilla: only the CARRIER enderman drops its carried dirt \
         (Enderman.java:339-354 needs getCarriedBlock() != null; the plain \
         one drops nothing custom): got {dirt:?}\n{}",
        fmt_events(&ev)
    );
    assert!(
        horiz(dirt[0].1, [10.5, 64.0, 8.5]) < 2.0,
        "vanilla: the dirt must drop at the CARRIER's position \
         (spawnAtLocation, Enderman.java:352), got {:?}",
        dirt[0].1
    );
    assert_eq!(dirt[0].2, 1, "vanilla: dirt drops as a single item");
    assert!(
        pearls.len() <= 2,
        "vanilla: at most one pearl per kill (2 kills), got {:?}",
        pearls
    );
    a.assert_healthy();
}

/// VANILLA: `Enderman.isSensitiveToWater()` = true
/// (`world/entity/monster/Enderman.java:234-236`); `LivingEntity.aiStep`
/// (server-side, every tick): `isSensitiveToWater() && isInWaterOrRain()`
/// → `hurtServer(damageSources().drown(), 1.0F)` (`LivingEntity.java:3358-3360`).
/// The drown source has NO entity, so `hurtServer`'s non-living-entity
/// branch ALSO applies: `super.hurtServer` (1.0 damage) then
/// `random.nextInt(10) != 0` → `teleport()` (`Enderman.java:395-398`) —
/// the enderman usually FLEES the water with probability 9/10 per
/// accepted hit (live probe `probe-enderman.log` R5 run: first hit at t25
/// came with EntityEvent 46 + LevelEvent 2018 + a position jump out of
/// the water). NO GUARANTEED sustained cadence exists for an enderman
/// (unlike the golem slice, which has no teleport branch): flight usually
/// leaves the water and no re-hit is guaranteed — but IMPOSSIBILITY IS
/// NOT ESTABLISHED either: consecutive `nextInt(10)` draws can both be 0
/// and `repeatedlyTryToTeleport()` (`Enderman.java:310-318`) can exhaust
/// its 64 attempts without moving, leaving the enderman in the water for
/// a subsequent accepted hit. The row therefore asserts the first
/// deterministic hit + the conditional flight signature, and the
/// multi-hit cadence stays unasserted (area doc: not-yet-covered).
/// PATH: NoAI enderman at the water cell → aiStep → first accepted drown
/// hit (cooldown gate `LivingEntity.java:1292-1307`, `bypasses_cooldown.json`
/// empty) → SetEntityData(health 39.0) + DamageEvent(source_type drown) +
/// (9/10) flee teleport observables.
/// EXPECT: dry control (3 ticks: no health row at all); then health 39.0
/// with a `minecraft:drown` DamageEvent within 12 ticks; IF the client
/// position then changes by more than 1.0, the events since the mark carry
/// the teleport signature (EntityEvent 46 — `checkPositionAndTeleport`
/// broadcast, `LivingEntity.java:3960-3964` — or LevelEvent 2018 —
/// `Enderman.teleport`, `:289-295`).
/// WHY: 1.0F per accepted hit (40.0 → 39.0 exact); the drown source is
/// pinned through the synced damage-type registry, not guessed.
/// DETECTS: missing water sensitivity, wrong damage type, health drift,
/// flee teleport without its observables.
/// LIMITS: the flight fires with probability 9/10 per accepted hit (a 1/10
/// stay-in-water outcome is legal vanilla) — the signature check is
/// conditional on an observed move; no GUARANTEED multi-hit cadence
/// exists (flight usually leaves the water), but impossibility is not
/// established (consecutive 0-draws / exhausted 64-attempt retries can
/// keep the enderman in water — `Enderman.java:310-318`).
async fn enderman_water_drown_hit_then_flees_water(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_ER, OP_POS).await;
    let em = summon(b, &a, "enderman", WATER_POS, "{NoAI:1b}").await;
    let m0 = a.mark();
    steps(b, 3).await;
    let dry = meta_reports(&a.events_since(m0), em.id, IDX_HEALTH);
    assert!(
        dry.is_empty(),
        "vanilla: a dry NoAI enderman takes NO damage (isSensitiveToWater \
         needs water/rain, LivingEntity.java:3358-3360), got {dry:?}"
    );
    cmd(
        b,
        &a,
        "setblock 10 64 10 water",
        "commands.setblock.success",
    )
    .await;
    let before = pos_of(&a, em.id).expect("enderman tracked after summon");
    let m = a.mark();
    let ev = await_event(b, &a, m, 12, "first accepted drown hit (39.0)", |ev| {
        meta_reports(ev, em.id, IDX_HEALTH)
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Float(f) if *f == 39.0))
    })
    .await;
    let drown = damage_type_id(&a, "minecraft:drown");
    assert!(
        ev.iter().any(
            |e| matches!(e.pkt, Cb::DamageEvent { id, source_type, .. } if id == em.id && source_type == drown)
        ),
        "vanilla: the accepted hit must be a minecraft:drown DamageEvent \
         (LivingEntity.java:3358-3360):\n{}",
        fmt_events(&ev)
    );
    steps(b, 3).await;
    let after = pos_of(&a, em.id).expect("enderman still tracked");
    if horiz(after, before) > TELEPORT_SHIFT_MIN
        || (after[1] - before[1]).abs() > TELEPORT_SHIFT_MIN
    {
        let all = a.events_since(m);
        assert!(
            all.iter().any(
                |e| matches!(e.pkt, Cb::EntityEvent { id, event } if id == em.id && event == 46)
            ) || all
                .iter()
                .any(|e| matches!(e.pkt, Cb::LevelEvent { kind: 2018, .. })),
            "vanilla: a water-flee teleport emits EntityEvent 46 \
             (checkPositionAndTeleport, LivingEntity.java:3960-3964) or \
             LevelEvent 2018 (Enderman.teleport, :289-295):\n{}",
            fmt_events(&all)
        );
    }
    a.assert_healthy();
}

/// VANILLA: `Enderman.hurtServer` (`world/entity/monster/Enderman.java
/// :367-404`): a `minecraft:generic` `/damage` WITHOUT `by` has
/// `source.getEntity() == null` (`DamageCommand.java:27-31`
/// `damageSources().generic()`), so the `:396` branch runs:
/// `super.hurtServer` applies the damage, then `random.nextInt(10) != 0`
/// (probability 9/10 per hit, `:396-398`) teleports via `teleport()`
/// (`:252-262`): target `x ± (rand-0.5)·64` → |dx|,|dz| < 32;
/// `y + (nextInt(64)-32)` → dy ∈ [-32, 31]; gated by
/// `LivingEntity.randomTeleport` (`:3928-3947`) +
/// `checkPositionAndTeleport` (`:3950-3975`: destination block not in
/// `BlockTags.ENDERMAN_DOES_NOT_TELEPORT_TO`; `noCollision` and no liquid
/// in the AABB, `:3955-3959`) + `canRandomlyTeleportTo`
/// (`Enderman.java:303-308`: block below the destination is not WATER).
/// PATH: NoAI enderman → THREE `/damage @e[...] 4.0` calls (2-arg generic
/// form, `DamageCommand.java:27-29`), spaced 21 ticks by the damage
/// cooldown gate (`LivingEntity.java:1292-1307`) → SetEntityData(health
/// 36.0/32.0/28.0) + DamageEvent per hit + (9/10 per hit) teleport.
/// EXPECT: each hit leaves the exact health (36.0, 32.0, 28.0) with a
/// DamageEvent; EVERY observed displacement > 1.0 satisfies |dx| < 32+ε,
/// |dz| < 32+ε, -32-ε ≤ dy ≤ 31+ε and lands on a non-water cell without
/// water below; AND at least one displacement is observed across the
/// three triggers (instrumented: the run prints each displacement).
/// WHY: 40.0 − 4.0k exact (float, no armor); the bounds are the exact
/// Java sample ranges (`(rand-0.5)·64` ∈ [-32,32), `nextInt(64)-32` ∈
/// [-32,31]); ε = 1/4096 delta resolution (`VecDeltaCodec.encode`,
/// support `DELTA`). Each hit carries a source-derived 9/10 teleport-attempt
/// probability (`nextInt(10) != 0`); the three-trigger set is a BOUNDED
/// EMPIRICAL trigger set — a failure probability for the at-least-one check
/// is NOT source-derived (a successful random teleport changes position and
/// does not establish independence or success of subsequent draws).
/// DETECTS: damage not applied, teleport beyond the sampled ranges,
/// teleport into/over water (gate ignored), teleport branch never
/// exercised (the at-least-one check).
/// LIMITS: per-hit teleport probability 9/10 (source-derived,
/// `nextInt(10) != 0`); the at-least-one check rests on three bounded
/// triggers — disclosed, not forced, and not backed by a source-derived
/// probability; the water-gate check covers the
/// destination cell and the cell below it only (flat world: no other
/// liquid exists to test).
async fn enderman_generic_damage_applies_and_teleport_stays_in_bounds(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_ER, OP_POS).await;
    let em = summon(b, &a, "enderman", EM_POS, "{NoAI:1b}").await;
    let mut prev = pos_of(&a, em.id).expect("enderman tracked after summon");
    let mut moved_any = false;
    for (hp, last) in [(36.0f32, false), (32.0, false), (28.0, true)] {
        let m = a.mark();
        cmd(
            b,
            &a,
            "damage @e[type=minecraft:enderman,limit=1] 4.0",
            "commands.damage.success",
        )
        .await;
        let ev = await_event(b, &a, m, 5, &format!("health {hp}"), |ev| {
            meta_reports(ev, em.id, IDX_HEALTH)
                .iter()
                .any(|(_, v)| matches!(v, MetaValue::Float(f) if *f == hp))
        })
        .await;
        assert!(
            ev.iter()
                .any(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == em.id)),
            "vanilla: generic damage applies a DamageEvent \
             (Enderman.java:395 super.hurtServer):\n{}",
            fmt_events(&ev)
        );
        assert_eq!(
            meta_float(&a, em.id, IDX_HEALTH),
            Some(hp),
            "vanilla: /damage 4.0 per hit leaves the exact health (Enderman.java:116-118)"
        );
        steps(b, 3).await;
        let now = pos_of(&a, em.id).expect("enderman still tracked");
        let d = [now[0] - prev[0], now[1] - prev[1], now[2] - prev[2]];
        let disp = horiz(now, prev).max(d[1].abs());
        println!(
            "R6-TELEPORT-CHECK: hit health {hp}: displacement {disp:.4} \
             (prev {prev:?} now {now:?})"
        );
        if disp > TELEPORT_SHIFT_MIN {
            moved_any = true;
            let eps = DELTA;
            assert!(
                d[0].abs() < TELEPORT_HALF + eps && d[2].abs() < TELEPORT_HALF + eps,
                "vanilla: teleport dx/dz ∈ [-32, 32) (Enderman.java:254,256), \
                 got dx={:?} dz={:?}",
                d[0],
                d[2]
            );
            assert!(
                d[1] >= TELEPORT_Y_MIN - eps && d[1] <= TELEPORT_Y_MAX + eps,
                "vanilla: teleport dy ∈ [-32, 31] (Enderman.java:255), \
                 got dy={:?}",
                d[1]
            );
            let cell = [
                now[0].floor() as i32,
                now[1].floor() as i32,
                now[2].floor() as i32,
            ];
            let dest = a.st().block(cell);
            let below = a.st().block([cell[0], cell[1] - 1, cell[2]]);
            assert_ne!(
                dest,
                Some(vanilla::default_state("minecraft:water")),
                "vanilla: the destination must not be water \
                 (containsAnyLiquid, LivingEntity.java:3955-3959)"
            );
            assert_ne!(
                below,
                Some(vanilla::default_state("minecraft:water")),
                "vanilla: canRandomlyTeleportTo rejects water below the \
                 destination (Enderman.java:303-308)"
            );
        }
        prev = now;
        if !last {
            steps(b, 21).await;
        }
    }
    assert!(
        moved_any,
        "vanilla: each non-living /damage hit teleports with probability \
         9/10 (Enderman.java:396-398, nextInt(10) != 0) — three bounded \
         triggers displaced the enderman NOT AT ALL; the teleport bounds \
         branch was never exercised"
    );
    a.assert_healthy();
}

/// VANILLA: `EndermanLookForPlayerGoal.tick`
/// (`world/entity/monster/Enderman.java:610-638`): with the target set
/// (HurtByTargetGoal from `/damage ... by <op>`, `:106`) and
/// `target.distanceToSqr > 256` (> 16 blocks, `:630`), once
/// `teleportTime++ >= adjustedTickDelay(30)` (= 15, `Goal.java:48-54` —
/// halved; the goal does not require every-tick updates) it calls
/// `teleportTowards(target)` (`:264-274`): destination
/// `x + (rand-0.5)·8 - dir.x·16` etc. — a horizontal shift of `16 ∓ 4`
/// toward the player, gated by the same `randomTeleport` machinery. The
/// asserted bound is derived below from the displacement envelope + lateral
/// spread (d < sqrt(8.0012² + 4²) ≈ 8.945 → ≤ 8.95 at the displacement
/// tick).
/// PATH: 2-high stone ring around the enderman (step height 1.0 < 2 →
/// MeleeAttackGoal cannot path out; the ray operator-eyes 65.62 →
/// enderman-eyes 66.55 passes over the ring top 66.0 at the ring column,
/// so LOS stays clear and the LOS-delayed aggro of a 3-high pen does not
/// apply) + operator 20 blocks east → `/damage ... by <op>` (after
/// ticking — see R1) → goal handoff → attempts once `teleportTime ≥ 15`
/// (per-attempt success ≈ 1/2 on flat: the sampled y lands in air half
/// the time) → the assertion is taken AT the displacement tick (the
/// first observed horizontal displacement > 1.0; the ring blocks
/// walking, so only teleports can move the enderman before it).
/// EXPECT: within 200 per-tick steps, a horizontal displacement > 1.0
/// occurs, and AT that tick the horizontal distance to the operator is
/// ≤ 8.95.
/// WHY: the bound is derived from the ACTUAL displacement formula
/// (`Enderman.java:269,271`) + the fixture geometry — enderman
/// [10.5, 64, 8.5], operator [30.5, 64, 8.5], `y(0.5)` = 64 + 2.9·0.5 =
/// 65.45 (`Entity.java:4177-4179`), operator eye 65.62 → dir ≈
/// (-0.99993, -0.0085, 0) → xx = 10.5 + [-4, 4) + 15.9988 ∈
/// [22.4988, 30.4988), zz = 8.5 + [-4, 4) → horizontal distance <
/// sqrt(8.0012² + 4²) ≈ 8.945, + 1/4096 margin → 8.95. The ring keeps
/// the pre-teleport distance at 20 (walk blocked). P(no success in ~180
/// attempts) < 2^-170 — a justified distribution, not an assumed
/// outcome.
/// DETECTS: towards-teleport missing, overshooting past the displacement
/// bound, teleporting AWAY from the target (inverted dir sign — an
/// away-teleport lands at ≈ 28-36 blocks, far outside 8.95).
/// LIMITS: per-attempt success ≈ 1/2 (sampled y above ground), so the
/// 200-tick window is distribution-justified (P(zero) < 2^-170); the
/// enderman escapes the ring on success, but the assertion is taken AT
/// the teleport tick, before any stroll can add drift. The ring is stone
/// — NOT in `enderman_holdable`
/// (`unz/data/minecraft/tags/block/enderman_holdable.json`) — so
/// `EndermanTakeBlockGoal` cannot take it.
async fn enderman_anger_teleports_towards_player_within_bound(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_ER, TOWARDS_OP).await;
    stone_ring2(b, &a, [10, 64, 8]).await;
    let em = summon(b, &a, "enderman", [10.5, 64.0, 8.5], "").await;
    let start = pos_of(&a, em.id).expect("enderman tracked after summon");
    assert!(
        horiz(start, TOWARDS_OP) > 16.0,
        "setup: the operator must start beyond the 16-block gate"
    );
    steps(b, 5).await;
    cmd(b, &a, &damage_by(OP_ER), "commands.damage.success").await;
    let mut prev = start;
    let mut teleported = false;
    for _ in 0..200 {
        b.tick(1).await;
        let Some(now) = pos_of(&a, em.id) else { break };
        let shift = horiz(now, prev);
        prev = now;
        if shift > TELEPORT_SHIFT_MIN {
            let d = horiz(now, TOWARDS_OP);
            assert!(
                d <= TOWARDS_BOUND,
                "vanilla: a towards-teleport lands the target at horizontal \
                 distance < sqrt(8.0012² + 4²) ≈ 8.945 (displacement \
                 formula, Enderman.java:269,271 + fixture geometry — see \
                 the WHY block), got {d:.4}"
            );
            teleported = true;
            break;
        }
    }
    assert!(
        teleported,
        "vanilla: an angered enderman > 16 blocks from its target attempts \
         teleportTowards every tick after the 15-tick delay \
         (Enderman.java:630-632); no displacement > {TELEPORT_SHIFT_MIN} \
         seen in 200 ticks (P(all ~180 attempts fail) < 2^-170)"
    );
    a.assert_healthy();
}

/// VANILLA: `Mob.baseTick` (`world/entity/Mob.java:322-331`) plays the
/// ambient of a fresh entity by tick 1001 at the latest (`ambientSoundTime`
/// starts 0, `:128`; at value 1000 `nextInt(1000) < 1000` is always true;
/// observed first ambient at t71, `probe-ambient.log`); a hurt resets it to
/// -80 (`:336-342` + `getAmbientSoundInterval` 80, `:313-315` — not
/// overridden by Enderman/Monster) → guaranteed by hurt-tick + 1081.
/// `Enderman.getAmbientSound` (`Enderman.java:322-324`):
/// `isCreepy() ? ENDERMAN_SCREAM : ENDERMAN_AMBIENT` — a strict dichotomy
/// per anger state. Broadcast range: `SoundEvent.getRange(1.0)` = 16
/// (`sounds/SoundEvent.java:40-42`, variable-range registration
/// `SoundEvents.java:594,597` + `ServerLevel.playSeededSound` →
/// `PlayerList.broadcast` with `getRange(volume)`,
/// `server/level/ServerLevel.java:1117-1127`, `PlayerList.java:670-685`).
/// PATH: penned enderman + `/damage ... by <op>` (CREEPY true within the
/// window) → first ambient within 1081 ticks of the hurt →
/// `entity.enderman.scream` at volume 1.0 pitch 1.0 (`makeSound` →
/// `playSound(sound, getSoundVolume()=1.0, getVoicePitch()=1.0)`,
/// `LivingEntity.java:1561-1564`).
/// EXPECT: ≥ 1 `entity.enderman.scream` and ZERO
/// `entity.enderman.ambient` within 1200 ticks.
/// WHY: while CREEPY is true, `getAmbientSound` can ONLY return SCREAM —
/// the zero-ambient half is a strict invariant, not a distribution. The
/// one-tick CREEPY-false window of the goal handoff (damage+2..+4) cannot
/// coincide with an ambient (earliest possible ambient is hurt+82).
/// DETECTS: missing scream, ambient leaking while angry, wrong sound
/// volume/pitch, missing anger trigger.
/// LIMITS: bulk steps stamp the whole batch at its end tick (stock
/// `tick step N`), so only presence is checked, not the exact ambient
/// tick; the enderman is penned 13 blocks from the operator (inside the
/// 16-block sound range, out of melee reach); the stone pen is not in
/// `enderman_holdable` so no wall can be taken.
async fn enderman_first_ambient_is_scream_when_angry(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_ER, PEN_OP).await;
    stone_pen(b, &a, PEN_CELL).await;
    let em = summon(b, &a, "enderman", [10.5, 64.0, 8.5], "").await;
    steps(b, 5).await;
    let m = a.mark();
    cmd(b, &a, &damage_by(OP_ER), "commands.damage.success").await;
    let ev0 = await_event(b, &a, m, 70, "CREEPY(17) true (anger triggered)", |ev| {
        bool_reports(ev, em.id, IDX_CREEPY).iter().any(|(_, v)| *v)
    })
    .await;
    assert!(
        bool_reports(&ev0, em.id, IDX_CREEPY)
            .iter()
            .any(|(_, v)| *v),
        "setup: the damage-by-player must set CREEPY before the ambient \
         window:\n{}",
        fmt_events(&ev0)
    );
    let m2 = a.mark();
    let _ = await_event_bulk(b, &a, m2, 1200, 50, "entity.enderman.scream", |ev| {
        sounds_named(ev, "entity.enderman.scream").len() >= 1
    })
    .await;
    let all = a.events_since(m2);
    assert!(
        sounds_named(&all, "entity.enderman.scream").len() >= 1,
        "vanilla: an angry enderman's first ambient (≤ hurt+1081) is \
         entity.enderman.scream (Enderman.java:322-324, Mob.java:322-331)"
    );
    assert!(
        sounds_named(&all, "entity.enderman.ambient").is_empty(),
        "vanilla: while isCreepy() the ambient sound can ONLY be \
         entity.enderman.scream (Enderman.java:322-324):\n{}",
        fmt_events(&all)
    );
    a.assert_healthy();
}

/// VANILLA: same ambient machinery as the scream row, calm side: with no
/// target `isCreepy()` is false (`Enderman.java:125-129,418-420`; the
/// default `DATA_CREEPY` false, `:144`) → `getAmbientSound` returns
/// `ENDERMAN_AMBIENT` only. No hurt → no reset → first ambient guaranteed
/// by tick 1001 of the entity's life (observed t71, `probe-ambient.log`).
/// PATH: penned NoAI enderman (no goals needed) → bulk 1100 ticks →
/// `entity.enderman.ambient` at volume 1.0 pitch 1.0.
/// EXPECT: ≥ 1 `entity.enderman.ambient` and ZERO
/// `entity.enderman.scream` within 1100 ticks; no removal (alive, within
/// the 44-block despawn range at 13 blocks).
/// WHY: the zero-scream half is strict (calm enderman can only sound
/// plain); 1001 < 1100 covers the guarantee with margin.
/// DETECTS: missing ambient, scream leaking while calm, wrong
/// volume/pitch, early despawn.
/// LIMITS: bulk-stamp granularity (presence only); NoAI is safe here
/// because no goal state is involved; the operator stands 13 blocks east
/// (sound range 16).
async fn enderman_first_ambient_is_plain_when_calm(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_ER, PEN_OP).await;
    stone_pen(b, &a, PEN_CELL).await;
    let em = summon(b, &a, "enderman", [10.5, 64.0, 8.5], "{NoAI:1b}").await;
    let m = a.mark();
    let _ = await_event_bulk(b, &a, m, 1100, 50, "entity.enderman.ambient", |ev| {
        sounds_named(ev, "entity.enderman.ambient").len() >= 1
    })
    .await;
    let all = a.events_since(m);
    assert!(
        sounds_named(&all, "entity.enderman.ambient").len() >= 1,
        "vanilla: a calm enderman's first ambient (≤ tick 1001) is \
         entity.enderman.ambient (Enderman.java:322-324, Mob.java:322-331)"
    );
    assert!(
        sounds_named(&all, "entity.enderman.scream").is_empty(),
        "vanilla: while !isCreepy() the ambient sound can ONLY be \
         entity.enderman.ambient (Enderman.java:322-324):\n{}",
        fmt_events(&all)
    );
    assert!(
        removed_at(&all, em.id).is_none(),
        "vanilla: the enderman stays (13 blocks < the 44-block despawn \
         range; no damage): removals found"
    );
    a.assert_healthy();
}
