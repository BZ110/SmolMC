//! Stock witnesses for the entity save/load round-trip (A4): every field
//! this slice can put on the wire across a `Stock::restart` of the same work
//! directory. Status: awaiting independent validation.
//!
//! Every expectation is derived from `unz/net/minecraft/**` and cited in the
//! test's doc block. The save path is `stop` → `MinecraftServer.stopServer`
//! → `saveAllChunks` (`MinecraftServer.java:620,712`) →
//! `world/level/chunk/storage/EntityStorage.java:31` (per-chunk `Entities`
//! list) with each entity's NBT from `Entity.saveWithoutId`
//! (`world/entity/Entity.java:2241-2318`) + the type's
//! `addAdditionalSaveData`; the load path is `EntityStorage.loadEntities` →
//! `EntityType.loadEntityRecursive` (`EntityType.java:340-395`) →
//! `Entity.load` (`Entity.java:2325-2400`) + `readAdditionalSaveData`, and
//! re-pairing is `ChunkMap.addEntity` → `TrackedEntity.updatePlayers` →
//! `ServerEntity.sendPairingData` (`ServerEntity.java:331-390`).
//!
//! SmolMC masks (why these are stock-only): `crates/sessions/src/world_save/`
//! has no entity section (only `item_section.rs` + `level_rules.rs`), and
//! SmolMC `/summon` ignores mob NBT (`loot_xp_matrix.md` LXM-05), so none of
//! the precondition NBT (Health, Age, Color, Sheared, Owner, Sitting,
//! Passengers, Fire) or the mob-targeted `/effect give` selector
//! (`@e[type=...]`, players-only selectors on SmolMC) is representable
//! there. The SmolMC-side root-cause MISSING is reported by
//! `edge_persist_smolmc::cow_persists_across_smolmc_restart`.

use super::edge_persist_support::*;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::vanilla;

/// Flat-world witness spot: grass block at y=63, top surface y=64.0
/// (`REFERENCE.md` "Live-stock findings": layers place grass at y = 63 and
/// spawn at y = 64); ~8 blocks from the world spawn (0.5, 64.0, 0.5) so the
/// specimen stays inside the default simulation distance.
const POS: [f64; 3] = [8.5, 64.0, 0.5];

/// VANILLA: `world/entity/LivingEntity.java:761` (`addAdditionalSaveData`
/// stores `Health` as a float) and `:837` (`readAdditionalSaveData`:
/// `setHealth(input.getFloatOr("Health", this.getMaxHealth()))`). The summon
/// NBT reaches it through `SummonCommand.createEntity` →
/// `EntityType.loadEntityRecursive` → `Entity.load` → `readAdditionalSaveData`
/// (`server/commands/SummonCommand.java:58-62`; `snbt.parser` float suffix
/// `f`, `SnbtGrammar.java:446-448`). The health floats on the wire at
/// metadata index 9 (`LivingEntity.DATA_HEALTH_ID`, `LivingEntity.java:185`;
/// FLOAT serializer = raw `ByteBufCodecs.FLOAT`,
/// `EntityDataSerializers.java:58`).
/// PATH: console `summon minecraft:cow 8.5 64 0.5 {NoAI:1b,Health:7.5f}` →
///   load → pairing (`ServerEntity.sendPairingData` → AddEntity +
///   SetEntityData non-default snapshot) → `stop` saves → restart → chunk
///   load → re-pairing.
/// EXPECT: before the restart the cow's index-9 metadata is exactly
///   `Float(7.5)`; after the restart the same UUID is re-added at exactly
///   (8.5, 64.0, 0.5) with index-9 metadata exactly `Float(7.5)`.
/// WHY: 7.5 is stored and read back verbatim as a float tag; AddEntity
///   coordinates are doubles; the cow is NoAI (`Mob.java:438-439,459`) so it
///   cannot move; its UUID persists (`Entity.java:2261,2348-2351`).
/// DETECTS: health reset to max (10.0) or to the tracked default (1.0),
///   position reset to spawn, entity loss, re-pairing without the saved NBT.
/// LIMITS: `finalizeSpawn` is skipped for NBT summons
///   (`SummonCommand.java:46` passes `finalize=false`), so no spawn
///   pipeline can overwrite the saved health; cow max health 10.0
///   (`animal/cow/AbstractCow.java:59-60`) makes 7.5 clearly non-default.
#[tokio::test(start_paused = true)]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_cow_health_survives_a_same_world_restart() {
    let mut r = Rig::stock().await;
    let c = r.join("PersistH").await;
    r.stock_ref()
        .summon("minecraft:cow", POS, Some("{NoAI:1b,Health:7.5f}"))
        .await;
    let kind = vanilla::entity_type("cow");
    wait(r.b(), &c, 200, "cow with saved health tracked", |st| {
        st.entities.values().any(|e| e.kind == kind)
    })
    .await;
    let added = added_of_kind(&c.events_since(0), kind)
        .pop()
        .expect("cow AddEntity before the restart");
    {
        let ev = c.events_since(0);
        let st = c.st();
        assert_eq!(
            health(&st, &added.uuid),
            Some(7.5),
            "PRECONDITION: pre-restart index-9 health of cow #{}:\n{}",
            added.id,
            fmt_events(&ev)
        );
    }
    let mut clients = r.restart(vec![c], &["PersistH"]).await.clients;
    let c = clients.remove(0);
    let uuid = added.uuid;
    wait(
        r.b(),
        &c,
        200,
        "cow re-tracked by its saved UUID after the restart",
        |st| tracked(st, &uuid).is_some(),
    )
    .await;
    {
        let ev = c.events_since(0);
        let st = c.st();
        let view = tracked(&st, &uuid).expect("cow tracked");
        assert_eq!(
            view.pos,
            POS,
            "cow position after the restart (expected the exact summoned spot):\n{}",
            fmt_events(&ev)
        );
        assert_eq!(
            health(&st, &uuid),
            Some(7.5),
            "index-9 health after the restart (vanilla: the saved float 7.5):\n{}",
            fmt_events(&ev)
        );
    }
    c.assert_healthy();
}

/// VANILLA: `world/entity/AgeableMob.java:161-168` (`addAdditionalSaveData`
/// stores `Age` when `canBeABaby()`), `:176-183` (`readAdditionalSaveData`:
/// `setAge(input.getIntOr("Age", 0))`), `:145-153` (`setAge` sets
/// `DATA_BABY_ID = newAge < 0` when the age crosses 0 — a fresh entity has
/// `age = 0`/`DATA_BABY_ID = false`, `AgeableMob.java:38-40`, so loading
/// `Age:-1000` crosses the boundary and sets the baby flag), and `:209-217`
/// (a baby ages `++age` per tick — 1000 ticks to grow, far beyond this
/// window). The baby flag is synched at index 16 (BOOLEAN,
/// `AgeableMob.DATA_BABY_ID`, `AgeableMob.java:30`).
/// PATH: console `summon minecraft:cow ... {NoAI:1b,Age:-1000}` → load →
///   pairing snapshot includes the non-default baby flag → `stop` → restart
///   → load → re-pairing.
/// EXPECT: the cow's index-16 metadata is exactly `Bool(true)` before the
///   restart and still exactly `Bool(true)` after it, at the same position.
/// WHY: `Age:-1000` (SNBT int, no suffix needed) is restored verbatim; the
///   baby grows +1/tick (`AgeableMob.java:213`) so ~60 test ticks cannot
///   reach adulthood; the flag is non-default so pairing sends it.
/// DETECTS: baby flag lost on load (age read but flag not set, or age
///   clamped to 0), baby aged to adulthood across the restart, entity loss.
/// LIMITS: NoAI keeps the cow in place; the witness never steps near the
///   1000-tick growth horizon.
#[tokio::test(start_paused = true)]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_baby_cow_flag_survives_a_same_world_restart() {
    let mut r = Rig::stock().await;
    let c = r.join("PersistB").await;
    r.stock_ref()
        .summon("minecraft:cow", POS, Some("{NoAI:1b,Age:-1000}"))
        .await;
    let kind = vanilla::entity_type("cow");
    wait(r.b(), &c, 200, "baby cow tracked", |st| {
        st.entities.values().any(|e| e.kind == kind)
    })
    .await;
    let added = added_of_kind(&c.events_since(0), kind)
        .pop()
        .expect("cow AddEntity before the restart");
    {
        let ev = c.events_since(0);
        let st = c.st();
        assert_eq!(
            bool_meta(&st, &added.uuid, META_BABY),
            Some(true),
            "PRECONDITION: pre-restart baby flag (index 16) of cow #{}:\n{}",
            added.id,
            fmt_events(&ev)
        );
        assert_eq!(
            health(&st, &added.uuid),
            Some(10.0),
            "PRECONDITION: baby cow health control:\n{}",
            fmt_events(&ev)
        );
    }
    let mut clients = r.restart(vec![c], &["PersistB"]).await.clients;
    let c = clients.remove(0);
    let uuid = added.uuid;
    wait(
        r.b(),
        &c,
        200,
        "baby cow re-tracked after the restart",
        |st| tracked(st, &uuid).is_some(),
    )
    .await;
    {
        let ev = c.events_since(0);
        let st = c.st();
        assert_eq!(
            bool_meta(&st, &uuid, META_BABY),
            Some(true),
            "baby flag after the restart (vanilla: the saved Age:-1000 keeps the cow a baby):\n{}",
            fmt_events(&ev)
        );
        assert_eq!(
            tracked(&st, &uuid).map(|e| e.pos),
            Some(POS),
            "baby cow position after the restart:\n{}",
            fmt_events(&ev)
        );
    }
    c.assert_healthy();
}

/// VANILLA: the negative counterpart of `stock_baby_cow_flag_survives_a_same_world_restart`:
/// an adult cow has `age = 0` (`AgeableMob.java:38-40`), `DATA_BABY_ID`
/// defaults to `false` (`AgeableMob.java:102-106`), and pairing only sends
/// non-default values (`ServerEntity` constructor:
/// `trackedDataValues = entity.getEntityData().getNonDefaultValues()`).
/// PATH: console `summon minecraft:cow ... {NoAI:1b}` (no `Age` tag →
///   `getIntOr("Age", 0)` → adult) → pairing → restart → re-pairing.
/// EXPECT: the cow is tracked before and after the restart (index-9 health
///   `Float(10.0)` proves it), and index 16 is absent from its paired
///   metadata both times — no baby flag may appear.
/// WHY: a default-valued accessor is excluded from the pairing snapshot, so
///   "absent" is the exact vanilla wire form of "not a baby"; the health
///   control is positive evidence the specimen exists in the same scenario.
/// DETECTS: a spurious baby flag after load (e.g. `setAge` inverting the
///   sign or defaulting babies), and — via the health control — a missing
///   specimen that would make the absence vacuous.
/// LIMITS: same NoAI/flat-ground assumptions as the baby witness.
#[tokio::test(start_paused = true)]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_adult_cow_has_no_baby_flag_before_or_after_restart() {
    let mut r = Rig::stock().await;
    let c = r.join("PersistA").await;
    r.stock_ref()
        .summon("minecraft:cow", POS, Some("{NoAI:1b}"))
        .await;
    let kind = vanilla::entity_type("cow");
    wait(r.b(), &c, 200, "adult cow tracked", |st| {
        st.entities.values().any(|e| e.kind == kind)
    })
    .await;
    let added = added_of_kind(&c.events_since(0), kind)
        .pop()
        .expect("cow AddEntity before the restart");
    {
        let ev = c.events_since(0);
        let st = c.st();
        assert_eq!(
            meta(&st, &added.uuid, META_BABY),
            None,
            "PRECONDITION: adult cow must have no index-16 entry before the restart:\n{}",
            fmt_events(&ev)
        );
        assert_eq!(
            health(&st, &added.uuid),
            Some(10.0),
            "PRECONDITION: adult cow health control:\n{}",
            fmt_events(&ev)
        );
    }
    let mut clients = r.restart(vec![c], &["PersistA"]).await.clients;
    let c = clients.remove(0);
    let uuid = added.uuid;
    wait(
        r.b(),
        &c,
        200,
        "adult cow re-tracked after the restart",
        |st| tracked(st, &uuid).is_some(),
    )
    .await;
    {
        let ev = c.events_since(0);
        let st = c.st();
        assert_eq!(
            health(&st, &uuid),
            Some(10.0),
            "positive control: the adult cow exists after the restart:\n{}",
            fmt_events(&ev)
        );
        assert_eq!(
            meta(&st, &uuid, META_BABY),
            None,
            "index 16 after the restart (vanilla: an adult stays an adult, and a default value is never paired):\n{}",
            fmt_events(&ev)
        );
    }
    c.assert_healthy();
}

/// VANILLA: `world/entity/animal/sheep/Sheep.java:190-195`
/// (`addAdditionalSaveData` stores `Sheared` and `Color` via
/// `DyeColor.LEGACY_ID_CODEC`), `:197-201` (`readAdditionalSaveData`
/// restores both; `Color` falls back to `DEFAULT_COLOR` when absent),
/// `world/item/DyeColor.java:48` (`LEGACY_ID_CODEC = Codec.BYTE`, so the
/// SNBT byte suffix `b` is the exact tag type) and `:33` (PURPLE id 10).
/// The wool byte is synched at index 18 (`Sheep.DATA_WOOL_ID`,
/// `Sheep.java:64`): low nibble = color (`setColor`, `Sheep.java:227-231`),
/// bit 4 = sheared (`Sheep.java:255-265`); default 0 (white, unsheared).
/// PATH: console `summon minecraft:sheep ... {NoAI:1b,Color:10b}` → load →
///   pairing (byte 10 is non-default) → `stop` → restart → load → re-pair.
/// EXPECT: index-18 metadata is exactly `Byte(10)` before and after the
///   restart, at the same position.
/// WHY: `DyeColor.byId(10)` = PURPLE (`DyeColor.java:33`); the byte round-
///   trips through the region file verbatim; NoAI + flat ground keep the
///   position exact.
/// DETECTS: color lost on load (reset to white), color applied to the wrong
///   nibble, entity loss.
/// LIMITS: one color row; the full 16-dye wire matrix is
///   `sheep_dye_matrix.rs` (live, no restart) and is not re-covered here.
#[tokio::test(start_paused = true)]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_sheep_color_survives_a_same_world_restart() {
    let mut r = Rig::stock().await;
    let c = r.join("PersistC").await;
    r.stock_ref()
        .summon("minecraft:sheep", POS, Some("{NoAI:1b,Color:10b}"))
        .await;
    let kind = vanilla::entity_type("sheep");
    wait(r.b(), &c, 200, "purple sheep tracked", |st| {
        st.entities.values().any(|e| e.kind == kind)
    })
    .await;
    let added = added_of_kind(&c.events_since(0), kind)
        .pop()
        .expect("sheep AddEntity before the restart");
    {
        let ev = c.events_since(0);
        let st = c.st();
        assert_eq!(
            byte_meta(&st, &added.uuid, META_WOOL),
            Some(10),
            "PRECONDITION: pre-restart wool byte (index 18, purple=10) of sheep #{}:\n{}",
            added.id,
            fmt_events(&ev)
        );
    }
    let mut clients = r.restart(vec![c], &["PersistC"]).await.clients;
    let c = clients.remove(0);
    let uuid = added.uuid;
    wait(r.b(), &c, 200, "sheep re-tracked after the restart", |st| {
        tracked(st, &uuid).is_some()
    })
    .await;
    {
        let ev = c.events_since(0);
        let st = c.st();
        assert_eq!(
            byte_meta(&st, &uuid, META_WOOL),
            Some(10),
            "wool byte after the restart (vanilla: the saved Color 10b survives):\n{}",
            fmt_events(&ev)
        );
        assert_eq!(
            tracked(&st, &uuid).map(|e| e.pos),
            Some(POS),
            "sheep position after the restart:\n{}",
            fmt_events(&ev)
        );
    }
    c.assert_healthy();
}

/// VANILLA: `Sheep.java:192` stores `Sheared` (boolean) and `:199` restores
/// it (`setSheared(input.getBooleanOr("Sheared", false))`);
/// `Sheep.java:255-265` (`setSheared` sets/clears bit 4 of
/// `DATA_WOOL_ID`). With no `Color` tag the color stays the default white
/// (0, `Sheep.java:200` `orElse(DEFAULT_COLOR)`), so the saved byte is
/// exactly 16 (sheared, white) — non-default, therefore paired.
/// PATH: console `summon minecraft:sheep ... {NoAI:1b,Sheared:1b}` → load →
///   pairing → `stop` → restart → load → re-pair.
/// EXPECT: index-18 metadata is exactly `Byte(16)` before and after the
///   restart.
/// WHY: bit 4 = sheared (`Sheep.java:259-262`), low nibble 0 = white; the
///   boolean round-trips through the region file verbatim.
/// DETECTS: sheared flag lost on load (wool regrowing into the wire state),
///   flag applied to the color nibble, entity loss.
/// LIMITS: the shearing interaction itself is `ai_deep.rs`/`sheep_dye_matrix`
///   territory; this witness only pins the saved/restored flag.
#[tokio::test(start_paused = true)]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_sheared_flag_survives_a_same_world_restart() {
    let mut r = Rig::stock().await;
    let c = r.join("PersistS").await;
    r.stock_ref()
        .summon("minecraft:sheep", POS, Some("{NoAI:1b,Sheared:1b}"))
        .await;
    let kind = vanilla::entity_type("sheep");
    wait(r.b(), &c, 200, "sheared sheep tracked", |st| {
        st.entities.values().any(|e| e.kind == kind)
    })
    .await;
    let added = added_of_kind(&c.events_since(0), kind)
        .pop()
        .expect("sheep AddEntity before the restart");
    {
        let ev = c.events_since(0);
        let st = c.st();
        assert_eq!(
            byte_meta(&st, &added.uuid, META_WOOL),
            Some(16),
            "PRECONDITION: pre-restart wool byte (index 18, sheared white=16) of sheep #{}:\n{}",
            added.id,
            fmt_events(&ev)
        );
    }
    let mut clients = r.restart(vec![c], &["PersistS"]).await.clients;
    let c = clients.remove(0);
    let uuid = added.uuid;
    wait(
        r.b(),
        &c,
        200,
        "sheared sheep re-tracked after the restart",
        |st| tracked(st, &uuid).is_some(),
    )
    .await;
    {
        let ev = c.events_since(0);
        let st = c.st();
        assert_eq!(
            byte_meta(&st, &uuid, META_WOOL),
            Some(16),
            "wool byte after the restart (vanilla: the saved Sheared:1b survives):\n{}",
            fmt_events(&ev)
        );
    }
    c.assert_healthy();
}

/// VANILLA: `world/entity/TamableAnimal.java:58-65` (`addAdditionalSaveData`
/// stores `Owner` via `EntityReference.store` and `Sitting`), `:67-86`
/// (`readAdditionalSaveData`: `EntityReference.readWithOldOwnerConversion`
/// → when an owner UUID is present, set `DATA_OWNERUUID_ID` and
/// `setTame(true, false)`; then `orderedToSit = getBooleanOr("Sitting")` →
/// `setInSittingPose`). `EntityReference.store` writes
/// `UUIDUtil.CODEC` (`EntityReference.java:104-106`), i.e. the `[I;a,b,c,d]`
/// int-array form (`UUIDUtil.java:24,68-77`). The owner reference is synched
/// at index 19 (OPTIONAL_LIVING_ENTITY_REFERENCE,
/// `TamableAnimal.java:43`, harness `MetaValue::OptUuid`), and the tame/sit
/// bits live in the index-18 flags byte (tame = bit 4,
/// `TamableAnimal.java:122-137`; sitting = bit 1, `:151-166`). Wolf max
/// health 8.0 (`animal/wolf/Wolf.java:205-207`).
/// PATH: harness client joins (its server-assigned offline UUID comes from
///   `ClientboundLoginFinishedPacket`) → console
///   `summon minecraft:wolf ... {NoAI:1b,Owner:[I;..],Sitting:1b}` → load
///   resolves the owner reference → pairing sends flags 5 + owner UUID →
///   `stop` → restart → load → re-pair.
/// EXPECT: before the restart the wolf's index-18 byte is exactly `Byte(5)`
///   (tame|sit) and index-19 is `OptUuid(Some(player uuid))`; after the
///   restart the same UUID is re-added at the same position with the same
///   flags byte and owner UUID.
/// WHY: the owner UUID is written as the player's own UUID (offline-mode
///   `UUIDUtil.createOfflinePlayerUUID`, `UUIDUtil.java:52-54` — the server
///   assigned exactly that to the harness client at login), so the restored
///   reference must equal `c.uuid()` byte-for-byte; 5 = 4|1 is the only
///   non-default value a tamed sitting wolf produces here; NoAI prevents the
///   tamed-wolf follow/teleport goals (`TamableAnimal.java:39`).
/// DETECTS: owner reference dropped on load (untamed wolf after restart),
///   sitting state lost, flags byte corrupted, entity loss.
/// LIMITS: stock-only — SmolMC has no wolf (`replication/mobs.rs:43-76`) and
///   ignores summon NBT (LXM-05), so the precondition is unrepresentable
///   there; the leash branch of `Mob.writeLeashData`/`readLeashData`
///   (`Mob.java:424,450`, `Leashable.java:74-87`) is NOT covered here (see
///   the area doc's not-covered list).
#[tokio::test(start_paused = true)]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_tamed_sitting_wolf_owner_survives_a_same_world_restart() {
    let mut r = Rig::stock().await;
    let c = r.join("PersistW").await;
    let owner = c.uuid();
    let owner_nbt = int_array_snbt(&uuid_to_int_array(&owner));
    r.stock_ref()
        .summon(
            "minecraft:wolf",
            POS,
            Some(&format!("{{NoAI:1b,Owner:{owner_nbt},Sitting:1b}}")),
        )
        .await;
    let kind = vanilla::entity_type("wolf");
    wait(r.b(), &c, 200, "tamed wolf tracked", |st| {
        st.entities.values().any(|e| e.kind == kind)
    })
    .await;
    let added = added_of_kind(&c.events_since(0), kind)
        .pop()
        .expect("wolf AddEntity before the restart");
    {
        let ev = c.events_since(0);
        let st = c.st();
        assert_eq!(
            byte_meta(&st, &added.uuid, META_TAME_FLAGS),
            Some(5),
            "PRECONDITION: pre-restart wolf flags (index 18, tame|sit = 5) of wolf #{}:\n{}",
            added.id,
            fmt_events(&ev)
        );
        assert_eq!(
            opt_uuid_meta(&st, &added.uuid, META_OWNER_UUID),
            Some(Some(owner)),
            "PRECONDITION: pre-restart owner UUID (index 19) of wolf #{}:\n{}",
            added.id,
            fmt_events(&ev)
        );
        assert_eq!(
            health(&st, &added.uuid),
            Some(8.0),
            "PRECONDITION: wolf health control (max 8.0):\n{}",
            fmt_events(&ev)
        );
    }
    let mut clients = r.restart(vec![c], &["PersistW"]).await.clients;
    let c = clients.remove(0);
    let uuid = added.uuid;
    wait(r.b(), &c, 200, "wolf re-tracked after the restart", |st| {
        tracked(st, &uuid).is_some()
    })
    .await;
    {
        let ev = c.events_since(0);
        let st = c.st();
        assert_eq!(
            tracked(&st, &uuid).map(|e| e.pos),
            Some(POS),
            "wolf position after the restart:\n{}",
            fmt_events(&ev)
        );
        assert_eq!(
            byte_meta(&st, &uuid, META_TAME_FLAGS),
            Some(5),
            "wolf flags after the restart (vanilla: Owner + Sitting are restored, so tamed|sit = 5):\n{}",
            fmt_events(&ev)
        );
        assert_eq!(
            opt_uuid_meta(&st, &uuid, META_OWNER_UUID),
            Some(Some(owner)),
            "owner UUID after the restart (vanilla: the saved Owner reference resolves to the same player UUID):\n{}",
            fmt_events(&ev)
        );
    }
    c.assert_healthy();
}

/// VANILLA: `Entity.java:2299-2312` (`saveWithoutId` writes a `Passengers`
/// list; each passenger via `saveAsPassenger` = its `id` + full
/// `saveWithoutId`, `Entity.java:2221-2235`; a rider's saved `Pos` is
/// `(vehicle.x, own y, vehicle.z)`, `Entity.java:2241-2246`),
/// `SummonCommand.java:62-64` (the postLoad lambda `ex.snapTo(pos…)` is
/// applied at EVERY recursion level: `EntityType.java:386-393` maps it onto
/// the main entity and `loadPassengersRecursive` `EntityType.java:404-416`
/// passes the same postLoad into each passenger's own `loadEntityRecursive`,
/// after `Entity.load` had applied the passenger NBT `Pos`,
/// `Entity.java:2325-2336` — so the COMMAND position wins over a passenger
/// NBT `Pos`), `EntityType.java:412` (`startRiding`, which only sets the
/// relation, `Entity.java:2661-2696`), `ServerEntity.java:373-379`
/// (`sendPairingData` sends `ClientboundSetPassengersPacket` when the entity
/// has passengers or is a passenger) and
/// `network/protocol/game/ClientboundSetPassengersPacket.java:34-35` (varint
/// vehicle + varint passenger ids; packet id 0x6d, `generated/ids.rs:185`).
/// PATH: console
///   `summon minecraft:cow ... {NoAI:1b,Passengers:[{id:"minecraft:zombie",NoAI:1b,Pos:[8.5d,65.4d,0.5d]}]}`
///   → load mounts the zombie (both entities snap to the command position:
///   the zombie's NBT `Pos` 65.4 is overridden) → pairing sends
///   AddEntity(cow) + AddEntity(zombie) + SetPassengers(cow → [zombie]) →
///   `stop` (cow saves the zombie as a passenger: its NBT `Pos` becomes
///   `(8.5, 64.0, 0.5)` = vehicle x/z + own y) → restart → load → re-pair.
/// EXPECT: before and after the restart the client sees one cow and one
///   zombie AddEntity at the SAME position `[8.5, 64.0, 0.5]` (the command
///   position; the zombie's NBT `Pos` 65.4 never survives the summon), and
///   a SetPassengers whose vehicle is the cow's (re-added) id with exactly
///   the zombie's (re-added) id as its only passenger.
/// WHY: the zombie's saved NBT rides inside the cow's `Passengers` list, so
///   the relation is restored by the same load path; both are NoAI and the
///   server stays frozen, so neither dismounts nor moves; the round-tripped
///   passenger position is asserted exactly on both sides — the persisted
///   contract is the relation plus the entity's persisted state. Here own y
///   == vehicle y (the summon override puts both at 64.0), so the
///   `(vehicle.x, own y, vehicle.z)` formula collapses to identity; the
///   formula's distinguishing branch is not separately pinned (documented
///   in the area doc's not-covered list).
/// DETECTS: passenger dropped on load (zombie gone or dismounted),
///   SetPassengers missing or pointing at stale ids, cow moved, entity loss.
/// LIMITS: stock-only — SmolMC `/summon` ignores NBT (LXM-05) and admits no
///   zombie-as-passenger surface, so the precondition is unrepresentable
///   there.
#[tokio::test(start_paused = true)]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_cow_passenger_relation_survives_a_same_world_restart() {
    let mut r = Rig::stock().await;
    let c = r.join("PersistP").await;
    // The summon command position wins over the passenger's NBT `Pos`: the
    // postLoad lambda in `SummonCommand.createEntity`
    // (`SummonCommand.java:62-64`, `ex.snapTo(pos.x, pos.y, pos.z, ...)`) is
    // applied at EVERY recursion level — `EntityType.loadEntityRecursive`
    // (`EntityType.java:386-393`) maps it onto the main entity and
    // `loadPassengersRecursive` (`:404-416`) passes the same postLoad into
    // each passenger's own `loadEntityRecursive`, AFTER the passenger's NBT
    // `Pos` was already applied by `Entity.load` (`Entity.java:2325-2336`).
    // The NBT `Pos` below is therefore deliberately kept as the pinned
    // trap: vanilla 26.3 loads the zombie at the COMMAND position
    // (64.0), not at its NBT spot (65.4) — observed on live 26.3. Both are
    // NoAI and the server stays frozen, so neither dismounts nor moves;
    // `startRiding` only sets the relation (`Entity.java:2661-2696`).
    r.stock_ref()
        .summon(
            "minecraft:cow",
            POS,
            Some("{NoAI:1b,Passengers:[{id:\"minecraft:zombie\",NoAI:1b,Pos:[8.5d,65.4d,0.5d]}]}"),
        )
        .await;
    let cow_kind = vanilla::entity_type("cow");
    let zombie_kind = vanilla::entity_type("zombie");
    wait(r.b(), &c, 200, "cow and zombie passenger tracked", |st| {
        st.entities.values().any(|e| e.kind == cow_kind)
            && st.entities.values().any(|e| e.kind == zombie_kind)
    })
    .await;
    let added_cow = added_of_kind(&c.events_since(0), cow_kind)
        .pop()
        .expect("cow AddEntity before the restart");
    let added_zombie = added_of_kind(&c.events_since(0), zombie_kind)
        .pop()
        .expect("zombie AddEntity before the restart");
    assert_eq!(
        added_zombie.pos,
        POS,
        "PRECONDITION: the passenger loaded at the COMMAND position, not at \
         its NBT Pos 65.4 (SummonCommand postLoad cascade, \
         SummonCommand.java:62-64 + EntityType.java:386-393,404-416):\n{}",
        fmt_events(&c.events_since(0))
    );
    let before = set_passengers_events(&c.events_since(0));
    assert!(
        before
            .iter()
            .any(|(_, vehicle, passengers)| *vehicle == added_cow.id
                && passengers == &[added_zombie.id][..]),
        "PRECONDITION: SetPassengers(cow #{} → [zombie #{}]) before the restart, got {before:?}:\n{}",
        added_cow.id,
        added_zombie.id,
        fmt_events(&c.events_since(0))
    );
    let mut clients = r.restart(vec![c], &["PersistP"]).await.clients;
    let c = clients.remove(0);
    let cow_uuid = added_cow.uuid;
    let zombie_uuid = added_zombie.uuid;
    wait(
        r.b(),
        &c,
        200,
        "cow and zombie re-tracked after the restart",
        |st| tracked(st, &cow_uuid).is_some() && tracked(st, &zombie_uuid).is_some(),
    )
    .await;
    // The event mirror and the re-added entities are read BEFORE the state
    // guard is taken: `events_since` locks ClientState, and the harness
    // deadlock guard aborts a live call while any `c.st()` guard is alive.
    let ev = c.events_since(0);
    let after = set_passengers_events(&ev);
    let cow_added = added_of_kind(&ev, cow_kind)
        .pop()
        .expect("cow AddEntity after the restart");
    let zombie_added = added_of_kind(&ev, zombie_kind)
        .pop()
        .expect("zombie AddEntity after the restart");
    {
        let st = c.st();
        assert_eq!(
            tracked(&st, &cow_uuid).map(|e| e.pos),
            Some(POS),
            "cow position after the restart:\n{}",
            fmt_events(&ev)
        );
        assert_eq!(
            tracked(&st, &zombie_uuid).map(|e| e.pos),
            Some(POS),
            "passenger position after the restart (the passenger's saved NBT \
             Pos = (vehicle.x, own y, vehicle.z) round-trips; here own y == \
             vehicle y because the summon command position wins over the \
             passenger NBT Pos, so both load at the same spot):\n{}",
            fmt_events(&ev)
        );
        assert!(
            after
                .iter()
                .any(|(_, vehicle, passengers)| *vehicle == cow_added.id
                    && passengers == &[zombie_added.id][..]),
            "SetPassengers after the restart (vanilla: the saved Passengers list restores the relation), got {after:?}:\n{}",
            fmt_events(&ev)
        );
    }
    c.assert_healthy();
}

/// VANILLA: `world/effect/MobEffects.java:39` (`GLOWING` = plain
/// `MobEffect(NEUTRAL, 9740385)`), `LivingEntity.java:4290-4292`
/// (`isCurrentlyGlowing` = `hasEffect(MobEffects.GLOWING)` server-side),
/// `LivingEntity.java:863,916,942-948` (`updateDataBeforeSync` →
/// `updateDirtyEffects` → `updateGlowingStatus` sets shared flag 6 when it
/// changes), `Entity.java:257,338` (shared flags = index 0, BYTE;
/// `setSharedFlag`), and the effect persistence itself:
/// `LivingEntity.java:768-770` (`active_effects` saved when non-empty via
/// `MobEffectInstance.CODEC.listOf()`) + `:827-835` (restored into
/// `activeEffects` with `effectsDirty = true`, `:1120-1122`).
/// PATH: console
///   `effect give @e[type=minecraft:cow,limit=1] minecraft:glowing 149 0 true`
///   (149 s = 2980 ticks, `EffectCommands.java:63-64,93-94`) → the next
///   `ServerEntity.sendChanges` runs `updateDataBeforeSync` → flag 6 set →
///   dirty → sent (`ServerEntity.java:100-147`) → `stop` saves the effect →
///   restart → load restores it (`effectsDirty`) → first `sendChanges` after
///   re-pairing sets and sends the flag again.
/// EXPECT: before the restart the cow's index-0 byte has bit 6 set within 2
///   stepped ticks; after the restart the same UUID is re-added and its
///   index-0 byte has bit 6 set again within 2 stepped ticks, with health
///   still exactly `Float(10.0)` (a neutral effect deals no damage).
/// WHY: the flag is derived state recomputed from `activeEffects` on every
///   sync, so its reappearance proves the effect instance (id, amplifier,
///   remaining duration) survived the save/load, not a stale client mirror
///   (the rejoining client starts empty). Bit 6 of a NoAI cow standing on
///   flat ground is the only bit this scenario can set (fire bit 0 needs
///   `remainingFireTicks > 0`, `Entity.java:603,626-627`).
/// DETECTS: effects dropped on load (glow gone after restart), effect
///   restored but never re-synced, entity loss.
/// LIMITS: stock-only — SmolMC's `/effect` surface targets the caller's own
///   player (harness `fixture_effect`), and mob selectors are players-only,
///   so a mob effect is unrepresentable there; the wither cadence witness
///   below carries the damage-side persistence.
#[tokio::test(start_paused = true)]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_glowing_effect_flag_survives_a_same_world_restart() {
    let mut r = Rig::stock().await;
    let c = r.join("PersistG").await;
    r.stock_ref()
        .summon("minecraft:cow", POS, Some("{NoAI:1b}"))
        .await;
    let kind = vanilla::entity_type("cow");
    wait(r.b(), &c, 200, "cow tracked before the effect", |st| {
        st.entities.values().any(|e| e.kind == kind)
    })
    .await;
    let added = added_of_kind(&c.events_since(0), kind)
        .pop()
        .expect("cow AddEntity before the effect");
    r.stock_ref()
        .command("effect give @e[type=minecraft:cow,limit=1] minecraft:glowing 149 0 true");
    // The flag appears via updateDataBeforeSync on the first sendChanges
    // after the give; bound it at 2 stepped ticks (chunkSource.tick runs
    // sendChanges every tick for entities in ticking range,
    // ChunkMap.java:1365-1368).
    let mut flagged = false;
    for _ in 0..3 {
        r.b().tick(1).await;
        let st = c.st();
        if byte_meta(&st, &added.uuid, META_SHARED_FLAGS).is_some_and(|b| b & 64 != 0) {
            flagged = true;
        }
        drop(st);
        if flagged {
            break;
        }
    }
    assert!(
        flagged,
        "PRECONDITION: glowing flag (index 0 bit 6) after the effect give:\n{}",
        fmt_events(&c.events_since(0))
    );
    {
        let ev = c.events_since(0);
        let st = c.st();
        assert_eq!(
            health(&st, &added.uuid),
            Some(10.0),
            "PRECONDITION: a neutral effect deals no damage:\n{}",
            fmt_events(&ev)
        );
    }
    let mut clients = r.restart(vec![c], &["PersistG"]).await.clients;
    let c = clients.remove(0);
    let uuid = added.uuid;
    wait(r.b(), &c, 200, "cow re-tracked after the restart", |st| {
        tracked(st, &uuid).is_some()
    })
    .await;
    let mut flagged = false;
    for _ in 0..3 {
        r.b().tick(1).await;
        let st = c.st();
        if byte_meta(&st, &uuid, META_SHARED_FLAGS).is_some_and(|b| b & 64 != 0) {
            flagged = true;
        }
        drop(st);
        if flagged {
            break;
        }
    }
    assert!(
        flagged,
        "glowing flag after the restart (vanilla: active_effects are saved and restored, so the flag is recomputed and re-sent):\n{}",
        fmt_events(&c.events_since(0))
    );
    {
        let ev = c.events_since(0);
        let st = c.st();
        assert_eq!(
            health(&st, &uuid),
            Some(10.0),
            "health after the restart (control):\n{}",
            fmt_events(&ev)
        );
        assert_eq!(
            tracked(&st, &uuid).map(|e| e.pos),
            Some(POS),
            "cow position after the restart:\n{}",
            fmt_events(&ev)
        );
    }
    c.assert_healthy();
}

/// VANILLA: `world/effect/WitherMobEffect.java` (`DAMAGE_INTERVAL = 40`;
/// `shouldApplyEffectTickThisTick`: `interval = 40 >> amplifier`, damage
/// when `tickCount % interval == 0`; `applyEffectTick`: 1.0 wither damage,
/// no floor) with `MobEffectInstance.tickServer` (tickCount = the remaining
/// duration BEFORE this tick's decrement, then `tickDownDuration`) driven by
/// `LivingEntity.tickEffects` (`LivingEntity.java:500,868-890`, every tick,
/// independent of NoAI). Effect persistence: `LivingEntity.java:768-770`
/// saves `active_effects`; `:827-835` restores it. Damage reaches the wire
/// through index-9 health (`LivingEntity.java:185`); a change made in the
/// entity tick of level tick T is packed by `sendChanges` in the
/// chunkSource.tick of level tick T+1 (`ServerLevel.tick`: line 387
/// `getChunkSource().tick` runs BEFORE line 443 `entityManager.tick`, and
/// `ChunkMap.tick` → `sendChanges` per tracked entity,
/// `ChunkMap.java:1365-1368`) — a one-tick sync lag this witness pins.
/// PATH: summon cow → console `effect give ... minecraft:wither 149 0 true`
///   (2980 ticks) → step exactly 22 ticks (first damage at entity tick 21,
///   duration 2960; observed after tick 22) → `stop` (duration 2958 saved)
///   → restart — the unattended window cannot tick the cow (no player online
///   → no simulation ticket → chunk level 33 → outside the entity-ticking
///   range) → rejoin → the first damage lands at level tick
///   `k* = (2958 mod 40) + 1 = 39`, observed one tick later at 40.
/// EXPECT: health is exactly 10.0 after 20 steps (no damage before the
///   40-tick cadence reaches duration 2960), exactly 9.0 after 22 steps,
///   and after the restart stays exactly 9.0 through level tick 39, then
///   exactly 8.0 from tick 40 through 42 (the second damage, at 79, is
///   outside the window). No U gate is needed: the window provably cannot
///   change entity state (cited below); `window_ticks` is kept for the
///   failure diagnostics only.
/// WHY: duration decrements exactly once per level tick in which the cow is
///   entity-ticked — true with the pre-restart client online and with every
///   post-rejoin step, never true during the player-less window
///   (`ServerLevel.java:419` ticks an entity only when it is a
///   `ServerPlayer` or `inEntityTickingRange`; `DistanceManager.java:164-166`
///   → `SimulationChunkTracker.java:19` `defaultReturnValue((byte) 33)` →
///   `ChunkLevel.java:64-66` `isEntityTicking(level) = level <= 31`);
///   damage ticks are the duration values ≡ 0 (mod 40); pre-restart the
///   only multiple of 40 between 2920 and 2960 is 2960 (> 2958, never
///   reached), and post-rejoin `tickCount(k) = 2958 − (k − 1)`, so the
///   first damage is exactly k* = 39.
/// DETECTS: effects dropped on load (health frozen at 9.0 forever), effect
///   duration reset (cadence phase shift), off-by-one in the sync lag,
///   entity loss, entity ticking during the player-less window (the
///   cadence would shift and the exact k* assertions would fail).
/// LIMITS: stock-only (mob effect selectors, see the glowing witness);
///   wither would kill the 10-HP cow at 400 ticks — the 42-tick observation
///   window stays far below; each step is bounded by the harness's
///   real-time `tick step` limits.
#[tokio::test(start_paused = true)]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_wither_effect_damage_cadence_survives_a_same_world_restart() {
    let mut r = Rig::stock().await;
    let c = r.join("PersistWi").await;
    r.stock_ref()
        .summon("minecraft:cow", POS, Some("{NoAI:1b}"))
        .await;
    let kind = vanilla::entity_type("cow");
    wait(r.b(), &c, 200, "cow tracked before the effect", |st| {
        st.entities.values().any(|e| e.kind == kind)
    })
    .await;
    let added = added_of_kind(&c.events_since(0), kind)
        .pop()
        .expect("cow AddEntity before the effect");
    let uuid = added.uuid;
    r.stock_ref()
        .command("effect give @e[type=minecraft:cow,limit=1] minecraft:wither 149 0 true");
    // 20 steps: duration 2980 → 2960, no damage yet (first at 2960 % 40
    // == 0 on entity tick 21).
    r.b().tick(20).await;
    {
        let ev = c.events_since(0);
        let st = c.st();
        assert_eq!(
            health(&st, &uuid),
            Some(10.0),
            "PRECONDITION: no wither damage before duration reaches 2960 (entity tick 21):\n{}",
            fmt_events(&ev)
        );
    }
    // 2 more steps: damage on entity tick 21, packed by tick 22.
    r.b().tick(2).await;
    {
        let ev = c.events_since(0);
        let st = c.st();
        assert_eq!(
            health(&st, &uuid),
            Some(9.0),
            "PRECONDITION: first wither damage (1.0) observed one tick after entity tick 21:\n{}",
            fmt_events(&ev)
        );
    }
    let mut restarted = r.restart(vec![c], &["PersistWi"]).await;
    // The unattended window CANNOT change entity state: with no player
    // online no chunk holds a simulation ticket, `SimulationChunkTracker`
    // reports level 33 for chunks it does not track
    // (`SimulationChunkTracker.java:19`, `defaultReturnValue((byte) 33)`),
    // and an entity only ticks when it is a player or inside the
    // entity-ticking range (`ServerLevel.java:419` →
    // `DistanceManager.java:164-166` → `ChunkLevel.java:64-66`:
    // `isEntityTicking(level) = level <= 31`). So the effect duration at
    // the first stepped tick is exactly the saved 2958 whatever the window
    // ran; `u` is kept for the failure diagnostics only. (Confirmed
    // empirically: a U = 21 run showed no health change through 19 stepped
    // ticks — the old `U <= 35` phase gate guarded against a phantom.)
    let u = restarted.window_ticks;
    let c = restarted.clients.remove(0);
    wait(r.b(), &c, 200, "cow re-tracked after the restart", |st| {
        tracked(st, &uuid).is_some()
    })
    .await;
    // Duration at the first stepped tick: 2980 - 22 = 2958 (the saved
    // duration; the window cannot decrement it — see above). The first
    // damaged level tick is k* = (2958 mod 40) + 1 = 39 (tickCount 2920
    // == 0 mod 40 there), observed one tick later at 40.
    let d_freeze = 2958i64;
    let k_star = (d_freeze % 40) + 1; // 1..=40: first damaged level tick after the freeze.
    assert_eq!(k_star, 39, "k* derivation changed: {k_star}");
    {
        let ev = c.events_since(0);
        let st = c.st();
        assert_eq!(
            health(&st, &uuid),
            Some(9.0),
            "health at the rejoin (the saved 9.0; the window cannot damage \
             the cow — no entity ticks without a player):\n{}",
            fmt_events(&ev)
        );
    }
    for k in 1..=k_star + 3 {
        r.b().tick(1).await;
        let ev = c.events_since(0);
        let st = c.st();
        let expected = if k <= k_star { 9.0f32 } else { 8.0f32 };
        assert_eq!(
            health(&st, &uuid),
            Some(expected),
            "wither cadence at level tick {k} after the restart \
             (first damage at k*={k_star}, observed one tick later; duration at freeze {d_freeze}, window {u}):\n{}",
            fmt_events(&ev)
        );
        drop(st);
    }
    c.assert_healthy();
}

/// VANILLA: `Entity.java:2252` (`saveWithoutId` stores `Fire` as a short of
/// `remainingFireTicks`), `:2342` (`load`: `getShortOr("Fire", 0)`),
/// `:582-590` (`baseTick`: while `remainingFireTicks > 0`, 1.0 on-fire
/// damage when `remainingFireTicks % 20 == 0` and not in lava, then the
/// ticks decrement), `:603,626-627` (`baseTick` sets shared flag 0 from
/// `remainingFireTicks > 0`; the flag is index 0, `Entity.java:257`), and
/// `Mob.java:438-439,459` (NoAI is saved/restored — the cow stays put but
/// `baseTick` still runs every tick, `Entity.tick` → `Entity.baseTick`,
/// `Entity.java:538-555`).
/// PATH: console `summon minecraft:cow ... {NoAI:1b,Fire:400s}` (SNBT short
///   suffix, `SnbtGrammar.java:414`) → entity tick 1 burns (400 % 20 == 0:
///   damage 10 → 9, fire → 399, flag set) → observed after tick 2 (sync
///   lag; fire 398 at the stop) → `stop` (Fire 398 saved) → restart — the
///   unattended window cannot tick the cow (no player online → no
///   simulation ticket → chunk level 33 → outside the entity-ticking range)
///   → rejoin: the flag arrives with the pairing data (shared flag bit 0 is
///   non-default while fire > 0) and is recomputed by every `baseTick`.
/// EXPECT: before the restart, after 2 stepped ticks the cow's index-0 byte
///   has bit 0 set and index-9 health is exactly `Float(9.0)`; after the
///   restart the same UUID is re-added, bit 0 is set again within 2 stepped
///   ticks, and health is exactly `Float(9.0)` through 3 further
///   observations: the next fire damage lands at level tick 19 (fire 380),
///   observed at 20 — outside the 5-step window for ANY window length.
/// WHY: the fire flag is recomputed every `baseTick` from the restored
///   `remainingFireTicks`, so its reappearance proves the short survived
///   the save/load; the window provably cannot change entity state
///   (`ServerLevel.java:419` ticks an entity only when it is a
///   `ServerPlayer` or `inEntityTickingRange`; `DistanceManager.java:164-166`
///   → `SimulationChunkTracker.java:19` `defaultReturnValue((byte) 33)` →
///   `ChunkLevel.java:64-66` `isEntityTicking(level) = level <= 31`), so
///   the fire at the first stepped tick is exactly 398 and the first damage
///   exactly level tick 19; fire 398 > 0 at the rejoin, so the flag
///   assertion cannot pass vacuously through a fire that merely never ended.
/// DETECTS: fire ticks dropped on load (flag gone, burning stopped), flag
///   stuck on after the fire truly ended, off-by-one sync lag, entity loss,
///   entity ticking during the player-less window (the damage would land
///   earlier than step 20 and the health assertions would fail).
/// LIMITS: stock-only (summon NBT `Fire` is unrepresentable on SmolMC,
///   LXM-05); rain would extinguish the fire — the fresh flat world starts
///   clear and the weather cycle cannot turn within this window.
#[tokio::test(start_paused = true)]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_fire_ticks_and_burning_flag_survive_a_same_world_restart() {
    let mut r = Rig::stock().await;
    let c = r.join("PersistF").await;
    r.stock_ref()
        .summon("minecraft:cow", POS, Some("{NoAI:1b,Fire:400s}"))
        .await;
    let kind = vanilla::entity_type("cow");
    wait(r.b(), &c, 200, "burning cow tracked", |st| {
        st.entities.values().any(|e| e.kind == kind)
    })
    .await;
    let added = added_of_kind(&c.events_since(0), kind)
        .pop()
        .expect("cow AddEntity before the restart");
    let uuid = added.uuid;
    // Entity tick 1 burns (damage + flag); the chunkSource.tick of tick 2
    // packs both.
    r.b().tick(2).await;
    {
        let ev = c.events_since(0);
        let st = c.st();
        assert!(
            byte_meta(&st, &uuid, META_SHARED_FLAGS).is_some_and(|b| b & 1 != 0),
            "PRECONDITION: burning flag (index 0 bit 0) after 2 ticks:\n{}",
            fmt_events(&ev)
        );
        assert_eq!(
            health(&st, &uuid),
            Some(9.0),
            "PRECONDITION: first fire damage (400 % 20 == 0) after 2 ticks:\n{}",
            fmt_events(&ev)
        );
    }
    let mut restarted = r.restart(vec![c], &["PersistF"]).await;
    // The unattended window CANNOT change entity state: with no player
    // online no chunk holds a simulation ticket, `SimulationChunkTracker`
    // reports level 33 for chunks it does not track
    // (`SimulationChunkTracker.java:19`, `defaultReturnValue((byte) 33)`),
    // and an entity only ticks when it is a player or inside the
    // entity-ticking range (`ServerLevel.java:419` →
    // `DistanceManager.java:164-166` → `ChunkLevel.java:64-66`:
    // `isEntityTicking(level) = level <= 31`). So the fire is exactly the
    // saved 398 at the first stepped tick whatever the window ran, and the
    // next damage lands at level tick 19; `u` is kept for the failure
    // diagnostics only.
    let u = restarted.window_ticks;
    let c = restarted.clients.remove(0);
    wait(
        r.b(),
        &c,
        200,
        "burning cow re-tracked after the restart",
        |st| tracked(st, &uuid).is_some(),
    )
    .await;
    // The flag is part of the rejoin pairing data (shared flag bit 0 is
    // non-default while fire > 0, and pairing sends every non-default
    // value); the stepped bound of 2 ticks is a safety margin for the
    // baseTick recompute.
    let mut flagged = false;
    for _ in 0..2 {
        r.b().tick(1).await;
        let st = c.st();
        if byte_meta(&st, &uuid, META_SHARED_FLAGS).is_some_and(|b| b & 1 != 0) {
            flagged = true;
        }
        drop(st);
        if flagged {
            break;
        }
    }
    assert!(
        flagged,
        "burning flag after the restart (vanilla: the saved Fire short is restored and baseTick recomputes the flag):\n{}",
        fmt_events(&c.events_since(0))
    );
    // Three more observations: the next fire damage lands at level tick 19
    // (fire_before(n) = 399 − n; 399 − 19 = 380), observed one tick later
    // at 20 — far outside the 5-step window (level ticks 1..=5, however
    // many the flag loop consumed), for ANY window length: the window
    // cannot tick the cow (no player → no simulation ticket → chunk level
    // 33 → not entity-ticking range, see the restart note above).
    for _ in 0..3 {
        r.b().tick(1).await;
        let ev = c.events_since(0);
        let st = c.st();
        assert_eq!(
            health(&st, &uuid),
            Some(9.0),
            "health after the restart (next fire damage observed at step \
             20; window u = {u} ticks, diagnostic only):\n{}",
            fmt_events(&ev)
        );
        drop(st);
    }
    {
        let ev = c.events_since(0);
        let st = c.st();
        assert_eq!(
            tracked(&st, &uuid).map(|e| e.pos),
            Some(POS),
            "cow position after the restart:\n{}",
            fmt_events(&ev)
        );
    }
    c.assert_healthy();
}
