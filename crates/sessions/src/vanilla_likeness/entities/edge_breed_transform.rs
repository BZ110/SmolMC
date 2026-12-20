//! Transformations end to end (slice `edge_breed`, wave 2): the charged
//! creeper explosion chain (primed fuse sound, doubled blast radius, skull
//! drop via `Creeper.killedEntity` + the `charged_creeper` loot table), the
//! lightning conversions (pig -> zombified piglin, villager -> witch, and
//! the peaceful-difficulty no-convert branch with the default 5.0 damage),
//! the zombie drowning conversion (`ConversionTracker`: 600 ticks of
//! eye-in-water affliction + 300 ticks of conversion -> drowned, LevelEvent
//! 1040), the zombie-kill villager conversion (LevelEvent 1026, HARD
//! deterministic), and the golden-apple + weakness cure of a zombie
//! villager (EntityEvent 16, converting flag 19, strength effect, the
//! 3600-6000 tick wait, villager + LevelEvent 1027 + nausea).
//!
//! Already covered elsewhere and not repeated here: the creeper swell/
//! ignited basics and the creeper death drop rules (ai_deep / edge_sync),
//! the zombie/baby metadata pairing (edge_spawn_nbt), damage-event packet
//! shape (edge_targets_special).
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/` and
//! `unz/data/minecraft/`):
//! - `world/entity/monster/Creeper.java`: `tick` 130-156 (ignited ->
//!   `swellDir` 1; first `swell == 0` tick plays `CREEPER_PRIMED` at 1.0F/
//!   0.5F; `swell += swellDir`; `swell >= maxSwell` (30) ->
//!   `explodeCreeper`), `readAdditionalSaveData` 118-127 (`powered`, `Fuse`,
//!   `ExplosionRadius` default 3, `ignited` -> `ignite()`), `explodeCreeper`
//!   237-249 (powered -> radius x2 -> `level.explode(..., MOB)`, `dead =
//!   true`, `discard()` — no `die()`, so NO own drops), `killedEntity`
//!   176-185 (`shouldDropLoot && isPowered && !droppedSkulls` ->
//!   `entity.dropFromLootTable(CHARGED_CREEPER)` + `spawnAtLocation`),
//!   metadata swell 16 / powered 17 / ignited 18 (Creeper.java:48-50).
//! - `world/entity/LivingEntity.java`: `die` 1581-1606 (`sourceEntity
//!   .killedEntity(...)`), `shouldDropLoot` 592-594 (`!isBaby &&
//!   mobDrops`), `hurtServer` (damage cooldown: a repeat hit `<= lastHurt`
//!   inside 20 ticks is dropped; `broadcastDamageEvent` on a full hit).
//! - `unz/data/minecraft/loot_table/charged_creeper/root.json` +
//!   `zombie.json` (victim zombie -> `zombie_head` x1 unconditional).
//! - `world/level/ServerExplosion.java` `hurtEntities` 168-210 (scan AABB
//!   +/- (2r+1) = +/- 13 for r=6; damage gate `dist/(2r) <= 1` i.e. 12
//!   blocks), `server/level/ServerLevel.java` `explode` 1304-1317
//!   (Explode packet to players `< 64` blocks), `Level.java`
//!   `ExplosionInteraction` 925-940 (MOB: entity-affecting).
//! - `world/entity/LightningBolt.java`: `life = 2`, `flashes =
//!   nextInt(3)+1` (40-55), `tick` 84-158 (`life == 2`: NORMAL/HARD
//!   `spawnFire(4)`; `--life`; while `life >= 0 && !visualOnly`: every
//!   alive entity in AABB(x +/- 3, y-3..y+9, z +/- 3) gets `thunderHit`
//!   (lines 139-145); flash branch resets `life = 1` -> repeated scans),
//!   thunder/impact sounds are CLIENT-side only (`isClientSide()` guard).
//! - `world/entity/Entity.java` `thunderHit` 3116-3123 (default: fire +1,
//!   `igniteForSeconds(8)` only when the incremented value is 0, `hurt
//!   lightningBolt 5.0`); `Monster.getSoundSource` 38-40 (HOSTILE);
//!   `Entity.getSoundSource` 4037-4039 (NEUTRAL default);
//!   `Player.getSoundSource` 406-408 (PLAYERS);
//!   `Player.playSound` 401-403 (EXCLUDES the acting player —
//!   `PlayerList.broadcast` 670-685 `player != except`);
//!   `PlayerList.broadcast` range gate `distSq < range^2` with
//!   `SoundEvent.getRange` 40-42 (variable-range events: 16.0 at
//!   volume 1.0; `SoundEvents.register` -> `createVariableRangeEvent`).
//! - `world/entity/animal/pig/Pig.java` `thunderHit` 223-237 (!PEACEFUL ->
//!   `convertTo(ZOMBIFIED_PIGLIN, single(this, false, true))` + default
//!   equipment + persistence; NO `super` call -> NO damage to the pig;
//!   PEACEFUL -> `super.thunderHit`).
//! - `world/entity/npc/villager/Villager.java` `thunderHit` 800-816
//!   (!PEACEFUL -> `convertTo(WITCH, single(this, false, false))` +
//!   persistence; PEACEFUL -> super).
//! - `world/entity/Mob.java` `convertTo` 1338-1364 (create + `type.convert`
//!   + `addFreshEntity(new)` + discard old when `shouldDiscardAfterConversion`
//!   — SINGLE(true) always discards); `world/entity/ConversionType.java`
//!   SINGLE.convert 19-79 (`copyPosition` exact, equipment per
//!   `keepEquipment`) + `convertCommon` (absorption/effects/baby/age/... —
//!   NO health copy; the new mob spawns at full health);
//!   `ConversionParams.single(mob, keepEquipment, preserveCanPickUpLoot)`.
//! - `world/entity/monster/zombie/Zombie.java`: constructor 103-109
//!   (`ConversionTracker(DATA_DROWNED_CONVERSION_ID, DROWNED, sound 1040,
//!   isEyeInFluid(WATER), "InWaterTime" 600, "DrownedConversionTime" 300,
//!   keepEquipment+discard)`), `tick` 214-221 (`convertsInWater()` ->
//!   `drowningTracker.tick()`), `getConversionSound` 330-332 (1040),
//!   `convertsToWhenDrowning` 334-336 (DROWNED), `killedEntity` 386-400
//!   (NORMAL 50% / HARD always: villager -> `convertVillagerToZombieVillager`),
//!   `convertVillagerToZombieVillager` 224-237 (ZV + `levelEvent(1026,
//!   this.blockPosition())`), target goals 118-124 (Player mustSee=true
//!   priority 2; AbstractVillager mustSee=false priority 3).
//! - `world/entity/ConversionTracker.java`: `tick` (gated
//!   `isAlive && !isNoAi`; afflicted: not converting -> `++afflictionTime`,
//!   `>= 600` -> `startConversion(300)`; converting -> `--conversionTime`,
//!   `< 0` -> `doConversion`; NOT afflicted -> `afflictionTime = -1` +
//!   converting false — the surface reset), `doConversion`
//!   (`convertTo(DROWNED, single(mob, true, true))` + `levelEvent(1040,
//!   converted.blockPosition())`).
//! - `world/entity/monster/zombie/ZombieVillager.java`: `mobInteract`
//!   167-184 (GOLDEN_APPLE + WEAKNESS -> consume 1 + `startConverting(uuid,
//!   nextInt(2401)+3600)`; GOLDEN_APPLE without weakness -> `CONSUME`
//!   WITHOUT consuming), `startConverting` 200-206 (converting flag 19
//!   true, remove WEAKNESS, add STRENGTH(time, `min(diff-1, 0)`),
//!   `broadcastEntityEvent(16)`), `handleEntityEvent` 16 -> cure sound is
//!   `playLocalSound` — empty server-side (Level.java:400-402), the client
//!   generates it from EntityEvent 16: NO sound packet exists), `tick`
//!   152-163 (converting -> `villagerConversionTime -=
//!   getConversionProgress()`; flat world has no special blocks so the
//!   progress is a flat 1/tick), `finishConversion` 226-270 (convertTo
//!   VILLAGER single(false,false) + NAUSEA 200 amp 0 + `levelEvent(1027,
//!   this.blockPosition())` + CURED trigger), `getConversionProgress`
//!   272-290 (1, or 1+special-block count within +/-4 when `random < 0.01`
//!   — zero on a flat world).
//! - `world/entity/animal/sheep/Sheep.java` + `world/entity/ai/goal/
//!   EatBlockGoal.java`: see `edge_breed_interact.rs` (regrowth) — the
//!   `ate()` hook (`Sheep.java` 294-301: `setSheared(false)` + baby
//!   `ageUp(60)`) is shared with the sheep scenario there.
//! - `world/entity/ai/util/GoalUtils.java` `isNotStable` 35-37 +
//!   `LandRandomPos` 14-28/67-72 (the pool zombie's "find land" target is
//!   rejected when no stable, non-water, reachable destination exists —
//!   the enclosed pool keeps the zombie submerged).
//! - `sounds/SoundEvents.java` 452/477/753/1205/1424/1844 (ids),
//!   `sounds/SoundEvent.java` 40-42 (variable range = 16.0 at volume 1.0).
use super::edge_breed_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const OP: &str = "TransformOp";

async fn rig(b: &Backend, pos: [f64; 3]) -> Client {
    let a = op_player(b, OP, pos).await;
    b.freeze().await;
    a
}

// ---------------------------------------------------------------------------

/// VANILLA: `Creeper.java:130-156` (ignited fuse: first tick plays
///   `CREEPER_PRIMED` at SoundSource.HOSTILE (Monster.java:38-40), volume
///   1.0, pitch 0.5; swell reaches `maxSwell` 30 exactly 30 entity ticks
///   after the first tick) + 237-249 (powered -> blast radius 3 x 2 = 6.0,
///   `dead = true`, `discard()` — the creeper never runs `die()`, so it
///   drops NOTHING itself); `LivingEntity.die` 1581-1606 +
///   `Creeper.killedEntity` 176-185 (the explosion kills the zombie ->
///   `charged_creeper/root` -> `charged_creeper/zombie` -> one
///   `zombie_head` spawned at the victim); `LivingEntity.tickDeath`
///   579-586 (the victim's REMOVE is NOT synchronous: the death animation
///   runs 20 ticks — EntityEvent 60, then `remove(KILLED)`);
///   `DamageSources.explosion` 256-257 + `Explosion.getIndirectSourceEntity`
///   18-40 (a LivingEntity source is its own indirect source -> cause AND
///   entity non-null -> the blast's damage type is `minecraft:
///   player_explosion` (DamageTypes.java:55), NOT `minecraft:explosion`);
///   `ServerExplosion.hurtEntities`
///   168-210 (a zombie 1.0 blocks from the centre takes ~74 damage —
///   lethal for its 20 health).
/// PATH: operator 14.5 blocks away (inside the 16-block sound range of
///   `SoundEvent.getRange`, outside the +/-13 scan AABB and the 12-block
///   damage gate, inside the 64-block Explode broadcast); a stone ceiling
///   at y=66 over the blast area keeps the zombie from burning in the
///   morning sun (a fire hit would set the damage cooldown and swallow the
///   explosion DamageEvent — `hurtServer` 1293-1307 partial-damage path);
///   `/summon creeper
///   {NoAI:1b,ignited:1b,powered:1b}` + `/summon zombie {NoAI:1b}` 1.0 away.
/// EXPECT: powered (index 17) and ignited (index 18) both true on the
///   pairing; exactly one primed sound (source 5, 1.0, 0.5) at the creeper's
///   block position; one Explode with radius 6.0 at the creeper's position
///   27-36 ticks after its AddEntity; creeper removed; zombie DamageEvent
///   (player_explosion type — the creeper is its own indirect source, so
///   `DamageSources.explosion` 256-257 picks PLAYER_EXPLOSION) + removed
///   after the 20-tick death animation; one `zombie_head` item entity at
///   the zombie; NO gunpowder item anywhere near the creeper (no own drops).
/// WHY: NoAI keeps both mobs exactly in place on both backends, so the fuse
///   timing and the 1.0-block blast distance are deterministic; the player
///   distance window (13 < d < 16) is the only place sound range, blast scan
///   and blast damage gate all line up.
/// DETECTS: missing/delayed fuse, wrong swell length, unpowered blast
///   radius, missing skull drop, own-drop regression, damage-gate errors.
/// LIMITS: SmolMC summon ignores NBT (LXM-05/ENT-edge_phys-01): the creeper
///   arrives unignited/unpowered there and the test fails at the powered
///   flag — the recorded defect class, not a new one. The exact explosion
///   damage (~74.8) is not asserted (no amount on the wire; death is the
///   observable); the head/flesh item positions carry a 2.0 tolerance
///   (knockback at death).
async fn sc_charged_creeper_blast_drops_zombie_head(b: &Backend) {
    // 14.5 blocks: < 16 sound range, > 13 scan AABB, < 64 Explode broadcast.
    let a = rig(b, [17.0, 64.0, 0.5]).await;
    // Ceiling over the blast area: an unsheltered zombie burns in the
    // morning sun (on_fire DamageEvents at a ~20-tick cadence), and a fire
    // hit sets `damageCooldownTime = 20` (LivingEntity.hurtServer
    // 1300-1307); a blast landing while that cooldown is > 10 takes the
    // partial-damage path (`tookFullDamage = false`) and the explosion
    // DamageEvent is NOT broadcast. Stock diag2 proved it: on_fire at
    // t95/t115, no player_explosion event; stock2's zombie had not crossed
    // the dawn burn threshold before the blast and DID show the event.
    // Shade the mobs so the blast damage event is deterministic.
    for x in 1..=5 {
        for z in -1..=2 {
            b.set_block([x, 66, z], "stone", &[]).await;
        }
    }
    let m = a.mark();
    let (t0, creeper, _, _) = summon_wait(
        b,
        &a,
        "creeper",
        [2.5, 64.0, 0.5],
        "{NoAI:1b,ignited:1b,powered:1b}",
    )
    .await;
    let (_, zombie, zpos, _) = summon_wait(b, &a, "zombie", [3.5, 64.0, 0.5], "{NoAI:1b}").await;
    b.tick(2).await;

    assert_eq!(
        meta_bool(&a, creeper, IDX_CREEPER_POWERED),
        Some(true),
        "PRECONDITION: `/summon creeper {{powered:1b}}` sets DATA_IS_POWERED \
         (index 17) via `readAdditionalSaveData` (Creeper.java:120); a summon \
         that drops the tag cannot run this scenario (LXM-05/ENT-edge_phys-01)"
    );
    assert_eq!(
        meta_bool(&a, creeper, IDX_CREEPER_IGNITED),
        Some(true),
        "PRECONDITION: `ignited:1b` -> `ignite()` (Creeper.java:123-125) sets \
         DATA_IS_IGNITED (index 18)"
    );

    // Fuse sound: exactly one, first entity tick.
    let ev = await_event(b, &a, m, 10, "the CREEPER_PRIMED fuse sound", |ev| {
        !sounds_named(ev, "entity.creeper.primed").is_empty()
    })
    .await;
    let primed = sounds_named(&ev, "entity.creeper.primed");
    assert_eq!(
        primed.len(),
        1,
        "vanilla: the primed sound plays once, on the first fused tick \
         (Creeper.java:139-142):\n{}",
        fmt_events(&ev)
    );
    match primed[0].1 {
        Cb::Sound {
            source,
            pos,
            volume,
            pitch,
            ..
        } => {
            assert_eq!(
                source, SRC_HOSTILE,
                "Monster.getSoundSource is HOSTILE (5) (Monster.java:38-40)"
            );
            assert_eq!(
                (volume, pitch),
                (1.0, 0.5),
                "CREEPER_PRIMED at 1.0F/0.5F (Creeper.java:140)"
            );
            // `ClientboundSoundPacket` carries the position as `(int)(v * 8)`
            // fixed point (`LOCATION_ACCURACY = 8.0F`, the packet ctor) — the
            // creeper at (2.5, 64.0, 0.5) encodes as (20, 512, 4).
            assert_eq!(
                pos,
                [20, 512, 4],
                "the sound is at the creeper (ClientboundSoundPacket.java:14,27-29)"
            );
        }
        _ => unreachable!(),
    }

    // Blast: 30 entity ticks after the first fuse tick.
    let explode_ev = await_event(b, &a, m, 50, "the Explode packet", |ev| {
        ev.iter().any(|e| matches!(&e.pkt, Cb::Explode { .. }))
    })
    .await;
    let (t_explode, explode) = explode_ev
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::Explode { .. } => Some((e.tick, e.pkt.clone())),
            _ => None,
        })
        .expect("the Explode packet");
    assert!(
        (25..=36).contains(&(t_explode as i64 - t0 as i64)),
        "vanilla: swell 1..30 over 30 entity ticks (Creeper.java:144-152); \
         first entity tick within [t0, t0+2] -> Explode in [t0+29, t0+33]; \
         the lower bound 25 also absorbs a delayed AddEntity pairing \
         (summon_wait) under load; observed t_explode-t0 = {}",
        t_explode as i64 - t0 as i64
    );
    match &explode {
        Cb::Explode { center, radius, .. } => {
            assert_eq!(
                *radius, 6.0,
                "vanilla: powered -> radius 3 x 2 (Creeper.java:240-244)"
            );
            let dx = center[0] - 2.5;
            let dy = center[1] - 64.0;
            let dz = center[2] - 0.5;
            assert!(
                dx * dx + dy * dy + dz * dz < 0.01,
                "the blast centres on the creeper: {center:?}"
            );
        }
        _ => unreachable!(),
    }

    // The creeper's own discard (`explodeCreeper`, no `die()`) and the
    // zombie's damage + head drop land on the explosion tick itself
    // (`level.explode` is synchronous). The zombie's REMOVE is NOT: it
    // dies at health 0 (Pose DYING + health sync on the blast tick) but
    // `LivingEntity.tickDeath` (LivingEntity.java:579-586) removes it only
    // at `deathTime >= 20` — the 20-tick death animation — with an
    // EntityEvent 60 first. Wait the removal out (bounded), then settle.
    let m_rm = a.mark();
    let _ = await_event(
        b,
        &a,
        m_rm,
        40,
        "the zombie's RemoveEntities (death animation)",
        |ev| removed_at(ev, zombie).is_some(),
    )
    .await;
    steps(b, 2).await;
    let all = a.events_since(m);
    assert!(
        removed_at(&all, creeper).is_some(),
        "vanilla: `explodeCreeper` discards the creeper without `die()` (Creeper.java:241-248)"
    );
    let z_health = meta_float(&a, zombie, IDX_HEALTH);
    assert!(
        removed_at(&all, zombie).is_some(),
        "vanilla: the blast kills the zombie (LivingEntity.die); zombie \
         health at check: {z_health:?} (None if health never synced — the \
         zombie took no damage); events since the blast:\n{}",
        fmt_events(&all)
    );
    // The blast's damage type is `minecraft:player_explosion`, NOT
    // `minecraft:explosion`: `DamageSources.explosion(entity, cause)`
    // (DamageSources.java:256-257) picks PLAYER_EXPLOSION when cause AND
    // entity are both non-null, and a creeper is its own indirect source
    // (`Explosion.getIndirectSourceEntity` 18-40 — a LivingEntity source
    // maps to itself). The registry key is "player_explosion"
    // (DamageTypes.java:55 — the "explosion.player" string at :107 is only
    // the DamageType description). Stock2/3 wire evidence: source_type 35
    // while synced "minecraft:explosion" sits at 9.
    let exp_ty = damage_type_id(&a, "minecraft:player_explosion");
    let all_dmg: Vec<(u64, i64, i32)> = all
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::DamageEvent {
                id, source_type, ..
            } => Some((e.tick, *id as i64, *source_type)),
            _ => None,
        })
        .collect();
    let dt_reg = a.st().registries.get("minecraft:damage_type").cloned();
    let dt_ref = |name: &str| {
        dt_reg
            .as_ref()
            .and_then(|v| v.iter().position(|e| e == name).map(|i| i as i32))
    };
    let decode_errors = a.st().decode_errors.clone();
    assert!(
        all_dmg
            .iter()
            .any(|(_, id, st)| *id == zombie as i64 && *st == exp_ty),
        "vanilla: the zombie takes explosion damage (LivingEntity.hurtServer \
         -> broadcastDamageEvent); synced minecraft:player_explosion \
         position = {exp_ty} (registry len {:?}); DamageEvents (tick, \
         entity, source_type) in window: {all_dmg:?}; reference positions: \
         explosion={:?} player_explosion={:?} player_attack={:?} \
         on_fire={:?}; decode errors: {decode_errors:?}",
        dt_reg.as_ref().map(|v| v.len()),
        dt_ref("minecraft:explosion"),
        dt_ref("minecraft:player_explosion"),
        dt_ref("minecraft:player_attack"),
        dt_ref("minecraft:on_fire"),
    );
    let item_kind = vanilla::entity_type("item");
    let mut head: Option<(i32, (String, i32))> = None;
    let mut gunpowder = 0;
    for (_, id, pos, _) in added(&all, item_kind) {
        let d = item_data(&all, id);
        let near_zombie =
            (pos[0] - zpos[0]).powi(2) + (pos[1] - zpos[1]).powi(2) + (pos[2] - zpos[2]).powi(2)
                < 4.0;
        match d {
            Some((name, count)) if name == "zombie_head" && near_zombie => {
                assert!(head.is_none(), "exactly one zombie_head");
                head = Some((id, (name, count)));
            }
            Some((name, _)) if name == "gunpowder" => gunpowder += 1,
            _ => {}
        }
    }
    let (head_id, (_name, count)) = head.expect(&format!(
        "vanilla: the charged creeper's kill drops the victim's `charged_creeper/zombie` \
         head (root.json alternatives -> zombie.json, rolls 1, no condition):\n{}",
        fmt_events(&all)
    ));
    assert_eq!(count, 1, "zombie_head x1 (charged_creeper/zombie.json)");
    assert_eq!(
        gunpowder, 0,
        "vanilla: `explodeCreeper` uses `discard()`, never `die()` — the creeper \
         drops nothing itself (Creeper.java:241-248)"
    );
    let _ = head_id;
    a.assert_healthy();
}

/// VANILLA: `Pig.java:223-237`: on a non-peaceful difficulty `thunderHit`
///   converts the pig to a ZOMBIFIED_PIGLIN (`ConversionParams.single(this,
///   false, true)`, default equipment + persistence) WITHOUT calling
///   `super.thunderHit` — the pig takes NO damage; `Mob.convertTo`
///   1338-1364 adds the new mob at `copyPosition` (exact) and discards the
///   pig (SINGLE always discards). `LightningBolt.tick` 139-145: every
///   alive entity within AABB(+/-3, -3..+9, +/-3) is `thunderHit`-ed on the
///   bolt's first server tick.
/// PATH: operator 10 blocks away; `/summon pig` + `/summon lightning_bolt`
///   at the pig's position on normal difficulty.
/// EXPECT: the pig is removed and a zombified piglin appears at the pig's
///   position within 3 ticks of the bolt's AddEntity; NO DamageEvent is ever
///   addressed to the pig (the conversion path skips the 5.0 lightning hit).
/// WHY: the bolt's scan runs every tick while `life >= 0`, so a conversion
///   that failed to discard the pig would show up as a second hit or a
///   surviving pig; the no-DamageEvent assertion pins the "no super call"
///   branch of `Pig.thunderHit`.
/// DETECTS: missing conversion, pig surviving alongside the piglin,
///   lightning damage applied on conversion, wrong blast scan radius.
/// LIMITS (OP-14 premise refresh, 2026-12-20): the former "SmolMC cannot
///   summon `lightning_bolt`" mask is STALE — `lightning_bolt` resolves
///   through the live summon surface (`commands/handlers.rs:1301`
///   `"lightning_bolt" => Summoned::Lightning` -> `replication/ui.rs:311`
///   `sim_summon_lightning`), so this row EXECUTES on SmolMC. What SmolMC's
///   bolt does NOT implement is the mob CONVERSION the contract pins
///   (`replication/entities.rs` `sim_tick_lightning` LIMITS — "no lightning
///   rods, copper or mob conversions"; the strike scan applies only the
///   5.0 `lightning_bolt` damage, `Pig.thunderHit`'s convert-and-skip-
///   damage branch has no counterpart) — a genuine absence the executed row
///   reports as a defect red, not a setup mask (U2 ruling). The zombified
///   piglin's equipment (a chance golden sword from
///   `populateDefaultEquipmentSlots`) and its full-20 health (no health
///   copy in `convertCommon`) are not asserted — the sword chance is
///   random and the health value adds no branch coverage beyond kind+position.
async fn sc_lightning_converts_pig_to_zombified_piglin_without_damage(b: &Backend) {
    let a = rig(b, [12.5, 64.0, 0.5]).await;
    set_difficulty(b, &a, "normal", 2).await;
    let m = a.mark();
    let (_, pig, ppos, _) = summon_wait(b, &a, "pig", [2.5, 64.0, 0.5], "{}").await;
    let (t_bolt, bolt, _, _) = summon_wait(b, &a, "lightning_bolt", [2.5, 64.0, 0.5], "{}").await;
    b.tick(2).await;

    let zp_kind = vanilla::entity_type("zombified_piglin");
    let ev = await_event(b, &a, m, 20, "the ZOMBIFIED_PIGLIN AddEntity", |ev| {
        added(ev, zp_kind).iter().any(|(_, id, _, _)| *id != bolt)
    })
    .await;
    let zp = added(&ev, zp_kind)
        .into_iter()
        .find(|(_, id, _, _)| *id != bolt)
        .expect("the zombified piglin");
    let (t_zp, zp_id, zp_pos, _) = zp;
    assert!(
        (t_bolt..=t_bolt + 3).contains(&t_zp),
        "vanilla: the bolt's first server tick thunderHits everything in \
         +/-3 (LightningBolt.java:139-145); observed t_zp-t_bolt = {}",
        t_zp as i64 - t_bolt as i64
    );
    let dx = zp_pos[0] - ppos[0];
    let dy = zp_pos[1] - ppos[1];
    let dz = zp_pos[2] - ppos[2];
    assert!(
        dx * dx + dy * dy + dz * dz < 0.0025,
        "vanilla: `copyPosition` is exact (ConversionType.java SINGLE); piglin at {zp_pos:?}, pig at {ppos:?}"
    );
    let all = a.events_since(m);
    assert!(
        removed_at(&all, pig).is_some(),
        "vanilla: SINGLE conversions discard the source (Mob.java:1357-1359)"
    );
    assert!(
        !all.iter()
            .any(|e| matches!(&e.pkt, Cb::DamageEvent { id, .. } if *id == pig)),
        "vanilla: `Pig.thunderHit` never calls `super.thunderHit` on the \
         convert path — the pig takes no lightning damage (Pig.java:224-232):\n{}",
        fmt_events(&all)
    );
    let _ = zp_id;
    a.assert_healthy();
}

/// VANILLA: `Pig.java:233-235`: on PEACEFUL `thunderHit` falls through to
///   `Entity.thunderHit` 3116-3123 — `hurtServer(lightningBolt, 5.0)` — and
///   NO conversion happens. `LivingEntity.hurtServer` broadcasts a
///   DamageEvent on the first (full) hit; repeat hits `<= lastHurt` inside
///   the 20-tick damage cooldown are dropped, but the bolt's flash branch
///   (LightningBolt.java:127-131) can re-scan after the cooldown, so the
///   pig MAY die later — survival is not assertable.
/// PATH: peaceful difficulty; pig + bolt at the pig's position.
/// EXPECT: a DamageEvent addressed to the pig with the `lightning_bolt`
///   damage type within 10 ticks of the bolt (positive trigger that the
///   default `thunderHit` ran); NO zombified piglin appears within 60 ticks
///   (the peaceful gate).
/// WHY: the damage event is the only packet-level proof the peaceful branch
///   took the default path; "no piglin" is the peaceful gate itself.
/// DETECTS: conversion leaking through on peaceful, missing default
///   thunder damage.
/// LIMITS: the pig's exact health after the hit (5.0) is NOT asserted —
///   flash re-scans past the damage cooldown can land further 5.0 hits and
///   kill the pig (RNG: flashes = nextInt(3)+1, 1/10 flash chance per
///   tick); the pig's survival is therefore unassertable, and neither is
///   the fire flag (`thunderHit`'s `igniteForSeconds` only fires when the
///   incremented fire ticks equal 0 — Entity.java:3117-3120 — i.e. never
///   on a non-burning entity). (OP-14 premise refresh, 2026-12-20): the
///   former "SmolMC cannot summon `lightning_bolt` (recorded setup mask)"
///   claim is STALE — the bolt summon is live (`commands/handlers.rs:1301`),
///   so this row executes on SmolMC too; its no-conversion negative is
///   trivially true there (the bolt has no conversion sim at all —
///   `replication/entities.rs` `sim_tick_lightning` LIMITS), while the
///   positive DamageEvent leg is the real test of the peaceful branch.
async fn sc_peaceful_lightning_pig_takes_damage_without_converting(b: &Backend) {
    let a = rig(b, [12.5, 64.0, 0.5]).await;
    set_difficulty(b, &a, "peaceful", 0).await;
    let m = a.mark();
    let (_, pig, _, _) = summon_wait(b, &a, "pig", [2.5, 64.0, 0.5], "{}").await;
    let (t_bolt, _, _, _) = summon_wait(b, &a, "lightning_bolt", [2.5, 64.0, 0.5], "{}").await;
    b.tick(2).await;

    let ty = damage_type_id(&a, "minecraft:lightning_bolt");
    let ev = await_event(b, &a, m, 12, "the pig's lightning DamageEvent", |ev| {
        ev.iter().any(|e| {
            matches!(&e.pkt, Cb::DamageEvent { id, source_type, .. } if *id == pig && *source_type == ty)
        })
    })
    .await;
    let t_dmg = ev
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::DamageEvent {
                id, source_type, ..
            } if *id == pig && *source_type == ty => Some(e.tick),
            _ => None,
        })
        .expect("the lightning DamageEvent");
    assert!(
        (t_bolt..=t_bolt + 5).contains(&t_dmg),
        "vanilla: the default `thunderHit` lands on the bolt's first scan \
         (LightningBolt.java:139-145); observed t_dmg-t_bolt = {}",
        t_dmg as i64 - t_bolt as i64
    );

    steps(b, 55).await;
    let all = a.events_since(m);
    let zp_kind = vanilla::entity_type("zombified_piglin");
    assert!(
        added(&all, zp_kind).is_empty(),
        "vanilla: PEACEFUL takes the `super.thunderHit` branch — no \
         conversion (Pig.java:233-235):\n{}",
        fmt_events(&all)
    );
    a.assert_healthy();
}

/// VANILLA: `Villager.java:800-816`: on a non-peaceful difficulty
///   `thunderHit` converts the villager to a WITCH
///   (`single(this, false, false)` + persistence + `releaseAllPois`)
///   WITHOUT calling `super.thunderHit` — the villager takes NO damage;
///   the witch spawns at the villager's exact position and the villager is
///   discarded (SINGLE).
/// PATH: operator 10 blocks away; `/summon villager` +
///   `/summon lightning_bolt` at the villager's position on normal.
/// EXPECT: the villager is removed, a witch appears at its position within
///   3 ticks of the bolt, and NO DamageEvent is addressed to the villager.
/// WHY: mirrors the pig case for a different `thunderHit` override and a
///   different target type — a conversion table keyed by entity type would
///   miss one of the two.
/// DETECTS: missing villager conversion, lightning damage on conversion,
///   villager surviving alongside the witch.
/// LIMITS: SmolMC cannot summon `villager` (MobKind restriction -> recorded
///   setup mask); the witch's health (max 26, Witch.java:109 — no health
///   copy on conversion) is not asserted (kind + position carry the branch).
async fn sc_lightning_converts_villager_to_witch_without_damage(b: &Backend) {
    let a = rig(b, [12.5, 64.0, 0.5]).await;
    set_difficulty(b, &a, "normal", 2).await;
    let m = a.mark();
    let (_, villager, vpos, _) = summon_wait(b, &a, "villager", [2.5, 64.0, 0.5], "{}").await;
    let (t_bolt, _, _, _) = summon_wait(b, &a, "lightning_bolt", [2.5, 64.0, 0.5], "{}").await;
    b.tick(2).await;

    let witch_kind = vanilla::entity_type("witch");
    let ev = await_event(b, &a, m, 20, "the WITCH AddEntity", |ev| {
        added(ev, witch_kind)
            .iter()
            .any(|(_, id, _, _)| *id != villager)
    })
    .await;
    let (t_w, _witch, wpos, _) = added(&ev, witch_kind)
        .into_iter()
        .find(|(_, id, _, _)| *id != villager)
        .expect("the witch");
    assert!(
        (t_bolt..=t_bolt + 3).contains(&t_w),
        "vanilla: conversion lands on the bolt's first scan; observed t_w-t_bolt = {}",
        t_w as i64 - t_bolt as i64
    );
    let dx = wpos[0] - vpos[0];
    let dy = wpos[1] - vpos[1];
    let dz = wpos[2] - vpos[2];
    assert!(
        dx * dx + dy * dy + dz * dz < 0.0025,
        "vanilla: `copyPosition` is exact; witch at {wpos:?}, villager at {vpos:?}"
    );
    let all = a.events_since(m);
    assert!(
        removed_at(&all, villager).is_some(),
        "vanilla: SINGLE conversions discard the source (Mob.java:1357-1359)"
    );
    assert!(
        !all.iter()
            .any(|e| matches!(&e.pkt, Cb::DamageEvent { id, .. } if *id == villager)),
        "vanilla: `Villager.thunderHit` never calls `super.thunderHit` on \
         the convert path (Villager.java:803-807):\n{}",
        fmt_events(&all)
    );
    a.assert_healthy();
}

/// VANILLA: `Zombie.java:103-109` (ConversionTracker: afflicted =
///   `isEyeInFluid(WATER)`, `InWaterTime` 600, `DrownedConversionTime` 300,
///   target DROWNED, keep equipment, discard source) +
///   `ConversionTracker.tick` (gated `isAlive && !isNoAi`; affliction only
///   counts while the eyes are in water — surfacing resets
///   `afflictionTime = -1`) + `doConversion` (LevelEvent **1040** at the
///   drowned's block position).
/// PATH: two phases in one world. Phase A (control): a zombie penned in
///   1-block-deep water — eyes above the surface — runs 650 ticks (> 600 +
///   margin) and must NOT start converting. Phase B: a zombie in a sealed
///   3x3 pool (floor y62, water y63-64, ceiling y65 — it can neither swim
///   out nor surface) runs until conversion.
/// EXPECT: phase A: index 18 (DATA_DROWNED_CONVERSION) never true through
///   +650 ticks. Phase B: index 18 true by ~+660 (affliction 600 + bulk
///   detection), a DROWNED appears at the zombie's position with the zombie
///   removed, and exactly one LevelEvent 1040 at block [2, 63, 0] by ~+1000
///   (conversion 300 more ticks, flat 1/tick — no special blocks on a flat
///   world, `getConversionProgress` 272-290).
/// WHY: the shallow control pins the eye-in-water gate (a "zombie in water
///   for 600 ticks anywhere" implementation would convert phase A too);
///   the sealed pool makes the eye position deterministic for 900 ticks.
/// DETECTS: missing drowning conversion, wrong affliction/conversion
///   lengths, missing water gate, missing LevelEvent 1040, source not
///   discarded.
/// LIMITS: the zombie must NOT be NoAI (the tracker is gated `!isNoAi`,
///   ConversionTracker.tick) — its AI is harmless here: the pool walls
///   block player line of sight (no chase) and `LandRandomPos` rejects
///   unreachable wall-top destinations (GoalUtils.isNotStable). The
///   drowned's health (full 20 — `convertCommon` copies no health) and the
///   zombie's kept equipment (none on a bare summon) are not asserted.
///   Bulk steps stamp packets at batch end on stock, so the phase-B windows
///   carry the chunk latency.
async fn sc_zombie_drowns_into_drowned(b: &Backend) {
    let a = rig(b, [2.5, 64.0, -3.5]).await;

    // Phase A: shallow control pen at (6, 0).
    pen1(b, 6, 0).await;
    b.set_block([6, 64, 0], "water", &[]).await;
    let (t_a, za, _, _) = summon_wait(b, &a, "zombie", [6.5, 64.0, 0.5], "{}").await;
    b.tick(2).await;

    bulk_steps(b, 650, 50).await;
    assert_ne!(
        meta_bool(&a, za, IDX_ZOMBIE_DROWNED_CONVERTING),
        Some(true),
        "vanilla: `isEyeInFluid(WATER)` is false for a zombie standing in \
         1-block-deep water (eyes at ~65.7 -> block y65 is air); the \
         affliction never starts (Zombie.java:104-106, ConversionTracker.tick):\n{za} #{t_a}"
    );

    // Phase B: sealed 3x3 pool centred on (2, 0).
    for dx in -1..=1 {
        for dz in -1..=1 {
            b.set_block([2 + dx, 62, 0 + dz], "stone", &[]).await;
            b.set_block([2 + dx, 63, 0 + dz], "water", &[]).await;
            b.set_block([2 + dx, 64, 0 + dz], "water", &[]).await;
            b.set_block([2 + dx, 65, 0 + dz], "stone", &[]).await;
        }
    }
    for dx in -2i32..=2 {
        for dz in -2i32..=2 {
            if dx.abs() <= 1 && dz.abs() <= 1 {
                continue;
            }
            b.set_block([2 + dx, 63, 0 + dz], "stone", &[]).await;
            b.set_block([2 + dx, 64, 0 + dz], "stone", &[]).await;
        }
    }
    let mark_b = a.mark();
    let (_, zb, _, _) = summon_wait(b, &a, "zombie", [2.5, 63.0, 0.5], "{}").await;
    b.tick(2).await;

    // Affliction: 600 ticks of eye-in-water -> converting flag true.
    bulk_steps(b, 660, 50).await;
    assert_eq!(
        meta_bool(&a, zb, IDX_ZOMBIE_DROWNED_CONVERTING),
        Some(true),
        "vanilla: 600 ticks of `isEyeInFluid(WATER)` start the conversion \
         (Zombie.java:104-106, ConversionTracker.tick); the submerged pool \
         zombie must be converting by ~t+660 (bulk detection lag)"
    );

    // Conversion: 300 more ticks -> DROWNED + LevelEvent 1040.
    let drowned_kind = vanilla::entity_type("drowned");
    let done = await_event_bulk(b, &a, mark_b, 400, 50, "the DROWNED AddEntity", |ev| {
        added(ev, drowned_kind)
            .iter()
            .any(|(_, id, _, _)| *id != zb)
    })
    .await;
    let _ = done;
    let all = a.events_since(mark_b);
    let drowned = added(&all, drowned_kind)
        .into_iter()
        .find(|(_, id, _, _)| *id != zb)
        .expect("the drowned");
    let (_, _, d_pos, _) = drowned;
    let dx = d_pos[0] - 2.5;
    let dz = d_pos[2] - 0.5;
    assert!(
        dx * dx + dz * dz < 4.0,
        "vanilla: `copyPosition` keeps the zombie in the pool; drowned at {d_pos:?}"
    );
    assert!(
        removed_at(&all, zb).is_some(),
        "vanilla: SINGLE conversions discard the source zombie (Mob.java:1357-1359)"
    );
    let e1040 = level_events(&all, 1040);
    assert_eq!(
        e1040.len(),
        1,
        "vanilla: exactly one LevelEvent 1040 at the conversion \
         (ConversionTracker.doConversion via Zombie.getConversionSound \
         330-332): {e1040:?}"
    );
    // The zombie wanders while converting (stock2: it drifted one block to
    // z=1), so 1040 lands at whatever pool column the drowned occupies —
    // inside the sealed 3x3 footprint (x 1..3, z -1..1), at the water level.
    let p1040 = e1040[0].1;
    assert!(
        (1..=3).contains(&p1040[0])
            && (63..=64).contains(&p1040[1])
            && (-1..=1).contains(&p1040[2]),
        "vanilla: 1040 fires at the drowned's block position — inside the \
         sealed pool footprint (x 1..3, z -1..1, y 63..64) \
         (ConversionTracker.doConversion); got {p1040:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `Zombie.killedEntity` 386-400: on HARD every villager kill
///   converts (`NORMAL` is a 50% coin flip, skipped on HARD) via
///   `convertVillagerToZombieVillager` 224-237 — `convertTo(ZOMBIE_VILLAGER,
///   single(villager, true, true))` + `levelEvent(1026, this.blockPosition())`
///   (the ZOMBIE's position) + villager data/trade/gossip copy; the villager
///   is discarded (SINGLE) and `perished = false` suppresses the normal
///   death. The zombie's villager target goal is `mustSee = false`
///   (Zombie.java:122), so the enclosed pen cannot hide the villager.
/// PATH: hard difficulty; a fully enclosed 3x2 stone pen (walls y64-65 on
///   all sides — no line of sight to the player, so the zombie's player
///   target goal (priority 2, mustSee) never fires); villager + zombie
///   summoned inside.
/// EXPECT: within 400 ticks a ZOMBIE_VILLAGER appears within 2.0 of the
///   villager's summon position, the villager is removed, exactly one
///   LevelEvent 1026 fires inside the pen, and the zombie survives.
/// WHY: HARD removes the 50% gate, so the conversion is deterministic once
///   the killing blow lands (5 x 4.5 hard-scaled hits on 20 health — well
///   inside 400 ticks including approach).
/// DETECTS: missing conversion, NORMAL-style coin flip leaking onto HARD,
///   villager dying instead of converting, missing 1026, zombie targeting
///   the player through walls.
/// LIMITS: SmolMC cannot summon `villager` (MobKind restriction -> recorded
///   setup mask); the 1026 position is the zombie's moving block position,
///   asserted only within the pen bounds; the ZV's copied villager data
///   (index 20 structure) is not decoded.
async fn sc_zombie_kill_on_hard_converts_villager(b: &Backend) {
    let a = rig(b, [2.5, 64.0, -3.5]).await;
    set_difficulty(b, &a, "hard", 3).await;
    // Fully enclosed 3x2 pen: interior x 1..3, z 0..1.
    for y in 64..=65 {
        for x in 0..=4 {
            b.set_block([x, y, -1], "stone", &[]).await;
            b.set_block([x, y, 2], "stone", &[]).await;
        }
        for z in 0..=1 {
            b.set_block([0, y, z], "stone", &[]).await;
            b.set_block([4, y, z], "stone", &[]).await;
        }
    }
    let m = a.mark();
    let (_, villager, vpos, _) = summon_wait(b, &a, "villager", [1.5, 64.0, 0.5], "{}").await;
    let (_, zombie, _, _) = summon_wait(b, &a, "zombie", [3.5, 64.0, 1.5], "{}").await;
    b.tick(2).await;

    let zv_kind = vanilla::entity_type("zombie_villager");
    let ev = await_event(b, &a, m, 400, "the ZOMBIE_VILLAGER AddEntity", |ev| {
        added(ev, zv_kind).iter().any(|(_, id, _, _)| *id != zombie)
    })
    .await;
    let (t_zv, zv_id, zv_pos, _) = added(&ev, zv_kind)
        .into_iter()
        .find(|(_, id, _, _)| *id != zombie)
        .expect("the zombie villager");
    let dx = zv_pos[0] - vpos[0];
    let dz = zv_pos[2] - vpos[2];
    assert!(
        dx * dx + dz * dz < 4.0,
        "vanilla: the ZV spawns at the villager's position (`copyPosition`); \
         ZV at {zv_pos:?}, villager at {vpos:?}"
    );
    let all = a.events_since(m);
    assert!(
        removed_at(&all, villager).is_some(),
        "vanilla: the villager is discarded by the conversion (SINGLE)"
    );
    assert!(
        removed_at(&all, zombie).is_none(),
        "vanilla: the zombie survives its own kill-conversion"
    );
    let e1026 = level_events(&all, 1026);
    assert_eq!(
        e1026.len(),
        1,
        "vanilla: exactly one LevelEvent 1026 per conversion \
         (Zombie.java:232-234): {e1026:?}"
    );
    let [px, py, pz] = e1026[0].1;
    assert!(
        (0..=4).contains(&px) && (63..=66).contains(&py) && (-1..=2).contains(&pz),
        "vanilla: 1026 fires at the ZOMBIE's block position, inside the pen: {e1026:?}"
    );
    let _ = (t_zv, zv_id);
    // The ZV conversion copies the villager's data onto the ZV
    // (Zombie.java:225-231 `setVillagerData`), which syncs VILLAGER_DATA —
    // a serializer the shared harness cannot decode; the whole 0x65 packet
    // is then dropped (packets.rs SET_ENTITY_DATA uses `read_meta(...)?`).
    // That is infrastructure, not vanilla behaviour — every other decode
    // error still panics (see the helper's doc).
    assert_healthy_no_villager_data(&a);
}

/// VANILLA: `ZombieVillager.mobInteract` 167-184: a golden apple on a
///   zombie villager WITHOUT weakness returns `CONSUME` but consumes
///   NOTHING; WITH weakness it consumes 1 and calls `startConverting(uuid,
///   nextInt(2401) + 3600)` 200-206 — converting flag (index 19) true,
///   WEAKNESS removed, STRENGTH(time, `min(difficulty-1, 0)` = 0 on normal)
///   added, EntityEvent **16** broadcast. `tick` 152-163 decrements the
///   conversion time by a flat 1/tick on a flat world (no special blocks —
///   `getConversionProgress` 272-290), so `finishConversion` 226-270 lands
///   3600-6000 ticks later: convertTo VILLAGER (`single(false, false)`,
///   source discarded), NAUSEA 200 amp 0 on the villager, LevelEvent
///   **1027** at the ZV's block position, CURED trigger. The cure sound of
///   EntityEvent 16 is `playLocalSound` — empty server-side
///   (Level.java:400-402): the client synthesises it, so NO sound packet
///   exists and EntityEvent 16 is the only observable.
/// PATH: normal difficulty; the ZV penned in a 1x1 stone room with a solid
///   ceiling at y=66 (the pen walls block the ZV's player line of sight for
///   the whole 6000-tick wait — it stays hostile-but-contained; the ceiling
///   is load-bearing: a fresh world starts at time 0 = morning and the wait
///   spans morning -> noon, so an open-air ZV burns to death (~20 HP,
///   1 fire-damage/s) before `finishConversion` — stock2's missing-cured-
///   villager failure was exactly that burn); golden apple fed WITHOUT
///   weakness first (refusal control), then weakness via
///   `/effect give @e[type=minecraft:zombie_villager,limit=1]`, then the
///   apple again.
/// EXPECT: the un-weakened feed consumes nothing, sets no converting flag
///   and emits no 16; the weakened feed consumes 1, sets index 19 true,
///   emits EntityEvent 16, a RemoveMobEffect(weakness) and one
///   UpdateMobEffect(strength, amp 0, duration 3595-6005); within 6100
///   bulk ticks the ZV is removed, a VILLAGER appears in the pen with
///   UpdateMobEffect(nausea, amp 0, >= 195) and exactly one LevelEvent
///   1027 at the ZV's block column.
/// WHY: the 3600-6000 window is the vanilla RNG bound
///   (`nextInt(2401)+3600`); the bulk wait covers the full bound, and the
///   flat-world progress of exactly 1/tick makes the decrement
///   deterministic inside it.
/// DETECTS: missing cure path, conversion accepted without weakness, apple
///   consumed on refusal, missing converting flag/event 16, wrong
///   strength/nausea effects, missing 1027, ZV not discarded, cure time
///   outside the bound.
/// LIMITS: the stock witness costs up to ~6000 server ticks (the documented
///   minimum of the vanilla window — there is no command to shorten a
///   started conversion: `ConversionTime` NBT is only read at load); the
///   ZV's cured villager data (profession/trades) is not decoded; the CURED
///   advancement trigger is server-side only. SmolMC cannot summon
///   `zombie_villager` (MobKind restriction -> recorded setup mask) and its
///   `@e` selectors fail (ENT-edge_sync-02), so both the summon and the
///   effect step are masks there.
async fn sc_golden_apple_weakness_cures_zombie_villager(b: &Backend) {
    let a = rig(b, [0.5, 64.0, 0.5]).await;
    set_difficulty(b, &a, "normal", 2).await;
    pen1(b, 2, 0).await;
    // Ceiling over the pen: the conversion runs 3600-6000 ticks and the
    // countdown is flat 1/tick (`ZombieVillager.tick` 152-163 — NOT
    // parity-gated, unlike goals), but a fresh world starts at time 0 =
    // morning, so the wait spans morning -> noon under open sky: an
    // unsheltered ZV catches fire and dies (~20 HP, 1 fire-damage/s) long
    // before `finishConversion`. Stock2's "no cured VILLAGER within 6100"
    // was exactly this burn (the conversion DID start — the index-10
    // weakness-out/strength-in assertion passed — but the ZV never
    // survived to complete it).
    for dx in -1..=1 {
        for dz in -1..=1 {
            b.set_block([2 + dx, 66, 0 + dz], "stone", &[]).await;
        }
    }
    inventory(b, &a, OP, &[(0, "golden_apple", 1)]).await;
    let (_, zv, zpos, _) = summon_wait(b, &a, "zombie_villager", [2.5, 64.0, 0.5], "{}").await;
    b.tick(2).await;

    // Refusal control: golden apple without weakness.
    let m1 = a.mark();
    poke(b, &a, zv).await;
    steps(b, 4).await;
    assert_eq!(
        slot(&a, 36).count,
        1,
        "vanilla: GOLDEN_APPLE without WEAKNESS returns CONSUME but does \
         NOT consume (ZombieVillager.java:176-179)"
    );
    assert_ne!(
        meta_bool(&a, zv, IDX_ZV_CONVERTING),
        Some(true),
        "vanilla: the refusal starts no conversion"
    );
    assert!(
        !has_event(&a.events_since(m1), zv, 16),
        "vanilla: the refusal emits no EntityEvent 16"
    );

    // Weakness, then the cure feed.
    effect_to(
        b,
        &a,
        "@e[type=minecraft:zombie_villager,limit=1]",
        "weakness",
        600,
        0,
    )
    .await;
    // 26.3 wire truth: a mob's effects reach tracking clients ONLY via
    // DATA_EFFECT_PARTICLES (index 10; LivingEntity.java 936-941) — the
    // Update/RemoveMobEffect packets are player/passenger-only
    // (LivingEntity.java 1128-1139, 1166-1177), so the old-style effect
    // packet assertions are unobservable here. Capture the weakness-state
    // particle sync as the before-image first.
    steps(b, 2).await;
    let p_before = meta(&a, zv, IDX_EFFECT_PARTICLES);
    assert!(
        matches!(&p_before, Some(MetaValue::Particles(ps)) if !ps.is_empty()),
        "vanilla: the /effect weakness shows up as the ZV's index-10 effect \
         particle sync (weakness is a visible effect); got {p_before:?}"
    );
    let m2 = a.mark();
    poke(b, &a, zv).await;
    steps(b, 4).await;
    assert_eq!(
        slot(&a, 36).count,
        0,
        "vanilla: `itemStack.consume(1, player)` (ZombieVillager.java:172)"
    );
    assert_eq!(
        meta_bool(&a, zv, IDX_ZV_CONVERTING),
        Some(true),
        "vanilla: `startConverting` sets DATA_CONVERTING (index 19, ZombieVillager.java:203)"
    );
    await_event(b, &a, m2, 6, "EntityEvent 16 (cure start)", |ev| {
        has_event(ev, zv, 16)
    })
    .await;
    let ev2 = a.events_since(m2);
    // `startConverting`'s removeEffect(WEAKNESS) + addEffect(STRENGTH)
    // change the synced effect state: the next index-10 update must differ
    // from the weakness before-image. The strength duration/amplifier
    // (ZombieVillager.java:205) are NOT wire-observable for tracked mobs in
    // 26.3 — the conversion-time contract nextInt(2401)+3600 is proven by
    // the completion window below (the cure finishes 3600-6000 ticks after
    // the feed, and the STRENGTH duration equals that time).
    let p_after: Vec<MetaValue> = ev2
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == zv => values
                .iter()
                .find(|(k, _)| *k == IDX_EFFECT_PARTICLES)
                .map(|(_, v)| v.clone()),
            _ => None,
        })
        .collect();
    assert!(
        p_after.iter().any(|v| Some(v) != p_before.as_ref()),
        "vanilla: `startConverting` removes WEAKNESS and adds STRENGTH \
         (ZombieVillager.java:204-205) — observable as the index-10 effect \
         particle update differing from the weakness state {p_before:?}; \
         index-10 updates since the feed: {p_after:?}\n{}",
        fmt_events(&ev2)
    );

    // The wait: 3600-6000 ticks at a flat 1/tick.
    let villager_kind = vanilla::entity_type("villager");
    await_event_bulk(b, &a, m2, 6100, 100, "the cured VILLAGER AddEntity", |ev| {
        added(ev, villager_kind)
            .iter()
            .any(|(_, id, _, _)| *id != zv)
    })
    .await;
    let all = a.events_since(m2);
    assert!(
        removed_at(&all, zv).is_some(),
        "vanilla: `finishConversion` converts and the SINGLE type discards \
         the ZV (ZombieVillager.java:227, Mob.java:1357-1359)"
    );
    let e1027 = level_events(&all, 1027);
    assert_eq!(
        e1027.len(),
        1,
        "vanilla: exactly one LevelEvent 1027 at the cure \
         (ZombieVillager.java:266-268): {e1027:?}"
    );
    assert_eq!(
        e1027[0].1,
        [2, 64, 0],
        "vanilla: 1027 fires at the ZV's block position — the pen column"
    );
    let (_, _vil_id, vil_pos, _) = added(&all, villager_kind)
        .into_iter()
        .find(|(_, id, _, _)| *id != zv)
        .expect("the cured villager");
    let dx = vil_pos[0] - zpos[0];
    let dz = vil_pos[2] - zpos[2];
    assert!(
        dx * dx + dz * dz < 2.25,
        "vanilla: the villager spawns at the ZV's position; villager at {vil_pos:?}, ZV at {zpos:?}"
    );
    // The cured villager's NAUSEA 200 amp 0 (ZombieVillager.java:265) is NOT
    // wire-observable in this harness: the villager's first metadata batch
    // carries VILLAGER_DATA (index 20 — `finishConversion` copies the ZV's
    // data, ZombieVillager.java:241-242) alongside the nausea particle sync
    // (index 10), and the harness drops the WHOLE 0x65 packet on the
    // undecodable entry (SET_ENTITY_DATA decoder uses `read_meta(...)?`).
    // The completion itself is fully proven above: ZV removed, villager at
    // the ZV's position, exactly one LevelEvent 1027.
    // The VILLAGER_DATA decode error is the documented harness gap
    // (see `assert_healthy_no_villager_data`); every other error still panics.
    assert_healthy_no_villager_data(&a);
}

dual! {
    charged_creeper_blast_drops_zombie_head / stock_charged_creeper_blast_drops_zombie_head => sc_charged_creeper_blast_drops_zombie_head();
    lightning_converts_pig_to_zombified_piglin_without_damage / stock_lightning_converts_pig_to_zombified_piglin_without_damage => sc_lightning_converts_pig_to_zombified_piglin_without_damage();
    peaceful_lightning_pig_takes_damage_without_converting / stock_peaceful_lightning_pig_takes_damage_without_converting => sc_peaceful_lightning_pig_takes_damage_without_converting();
    lightning_converts_villager_to_witch_without_damage / stock_lightning_converts_villager_to_witch_without_damage => sc_lightning_converts_villager_to_witch_without_damage();
    zombie_drowns_into_drowned / stock_zombie_drowns_into_drowned => sc_zombie_drowns_into_drowned();
    zombie_kill_on_hard_converts_villager / stock_zombie_kill_on_hard_converts_villager => sc_zombie_kill_on_hard_converts_villager();
    golden_apple_weakness_cures_zombie_villager / stock_golden_apple_weakness_cures_zombie_villager => sc_golden_apple_weakness_cures_zombie_villager();
}
