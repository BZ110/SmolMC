//! `ConversionType` copy-rules end to end (slice `edge_conv`, scout row D5):
//! what `ConversionType.convert` / `convertCommon` copies from the `from` mob
//! onto the `to` mob, observed through the post-conversion entity sync.
//! Status: Awaiting validation.
//!
//! The conversion EVENTS (creeper blast, the three lightning conversions, the
//! drowning conversion, the hard-difficulty villager conversion and the
//! golden-apple cure) are already covered by `edge_breed_transform.rs` and are
//! NOT re-tested here; this slice pins the per-field COPY contract of
//! `unz/net/minecraft/world/entity/ConversionType.java`:
//! - `SINGLE.convert` :21-79 — copyPosition :24, passengers :22-40, vehicle
//!   :42-47, equipment :49-61 (`params.keepEquipment()`), leash :73-76;
//! - `convertCommon` :113-186 — absorption :114, active effects :115-121,
//!   baby :123-125, AgeableMob age :127-133, Brain ANGRY_AT :135-140,
//!   canPickUpLoot :142-144, leftHanded/NoAi/persistenceRequired :146-150,
//!   customNameVisible :152, onFire :153, permanentlyInvulnerable :154,
//!   invulnerableTime :155, noGravity :156, portalCooldown :157, silent :158,
//!   entityTags :159-162, COMPONENTS_TO_COPY (CUSTOM_NAME, CUSTOM_DATA —
//!   `:100`) :163-169, team :171-178, zombie canBreakDoors :180-184;
//! - `SPLIT_ON_DEATH.convert` :83-97 — the cube-mob death split
//!   (`AbstractCubeMob.remove` :191-212) reaches the same `convertCommon`.
//!
//! Conversion vehicles used (all stock-reachable):
//! - lightning `Pig.thunderHit` (`Pig.java:222-238`,
//!   `single(this, false, true)`) -> ZOMBIFIED_PIGLIN;
//! - lightning `Villager.thunderHit` (`Villager.java:800-818`,
//!   `single(this, false, false)`) -> WITCH;
//! - the zombie drowning tracker (`ConversionTracker.java:96`,
//!   `single(mob, true, true)`) -> DROWNED;
//! - cube-mob death splitting (`AbstractCubeMob.java:205`,
//!   `SPLIT_ON_DEATH`, `keepEquipment=false, team=parent's team`);
//! - `Passengers` summon NBT (`EntityType.loadPassengersRecursive`
//!   `EntityType.java:404-417`) + lightning;
//! - `/ride <target> mount <vehicle>` (`RideCommand.java:42-62`) + shearing
//!   (`MushroomCow.shear` :179-192, `single(this, false, false)`);
//! - a lead (`Entity.interact` :2539-2554 -> `Leashable.setLeashedTo`
//!   :337-344) + lightning.
//!
//! Pre-state NBT reaches the mob through `Entity.load`
//! (`Entity.java:2325-2400`) + `readAdditionalSaveData`
//! (`LivingEntity.java:820-860` equipment/active_effects, `Mob.java:450-460`
//! NoAI/LeftHanded, `AgeableMob.java:175-184` Age/ForcedAge,
//! `Zombie.java:377-384` IsBaby/CanBreakDoors). NOTE: `/summon <e> <pos>
//! <nbt>` runs with `finalize = false` (`SummonCommand.java:46`), so
//! `Mob.finalizeSpawn` (which randomises left-handedness at
//! `Mob.java:1192`) and the type-specific group logic never run on an NBT
//! summon — the pre-state is exactly the NBT.
//!
//! SmolMC masks (defect reports, never weakened): `/summon` admits only the
//! six `replication/mobs.rs` MobKinds and drops the NBT
//! (`commands/handlers.rs:1044-1068`); its lightning sim hits players only
//! (`replication/entities.rs:461-517`, LIMITS "no ... mob conversions");
//! `@e[type=<mob>]` selectors fail (ENT-edge_sync-02); `/ride` does not exist.
//! Every SmolMC dual below therefore fails at its first precondition or setup
//! command and is recorded as `ENT-edge_conv-NN` in the area doc.
//!
//! Observation discipline: `await_event` fires on the FIRST matching event —
//! the packets that follow it in the same tick may not be pumped yet — so
//! every metadata read after a conversion is preceded by bounded settle steps
//! (the `edge_breed_transform` pattern), and pairing-snapshot-only values are
//! read from the event stream (`first_data`).
use super::edge_breed_support::*;
use super::edge_conv_support::*;
use super::edge_spawn_support::equipment;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// The custom-name metadata value (index 2, `OPTIONAL_COMPONENT`) as plain
/// text, or `None` when absent/`OptText(None)`.
fn name_of(c: &Client, id: i32, idx: u8) -> Option<String> {
    match meta(c, id, idx) {
        Some(MetaValue::OptText(Some(t))) => Some(t.plain()),
        _ => None,
    }
}

/// Rig: an operator at `pos` on a frozen server.
async fn rig(b: &Backend, op: &str, pos: [f64; 3]) -> Client {
    let a = op_player(b, op, pos).await;
    b.freeze().await;
    a
}

/// Wait for the AddEntity of the converted mob (any id != `exclude`) and
/// return `(tick, id, pos)` after bounded settle steps, so the pairing
/// `SetEntityData`/`SetEquipment`/link packets that follow it have been pumped.
async fn await_converted(
    b: &Backend,
    a: &Client,
    mark: usize,
    kind: i32,
    exclude: i32,
    what: &str,
) -> (u64, i32, [f64; 3]) {
    let ev = await_event(b, a, mark, 20, what, |ev| {
        added(ev, kind).iter().any(|(_, id, _, _)| *id != exclude)
    })
    .await;
    let (t, id, pos, _) = added(&ev, kind)
        .into_iter()
        .find(|(_, id, _, _)| *id != exclude)
        .expect("the await_event predicate just saw it");
    steps(b, 3).await;
    (t, id, pos)
}

// ---------------------------------------------------------------------------
// S1 — pig flag battery through the lightning conversion
// ---------------------------------------------------------------------------

/// VANILLA: `ConversionType.java` `convertCommon` — the copied fields observable
/// on a pig -> ZOMBIFIED_PIGLIN conversion (`Pig.thunderHit` `Pig.java:222-238`
/// calls `single(this, false, true)`; the afterConversion lambda
/// `populateDefaultEquipmentSlots` + `setPersistenceRequired` runs AFTER
/// `convert`, and `Mob.convertTo` `Mob.java:1338-1364` adds the new mob with
/// `addFreshEntity`, so every value `convert`/`convertCommon` set is inside the
/// pairing snapshot `ServerEntity.java:97` (`getNonDefaultValues`)):
/// - :123-125 baby: `from.isBaby()` (AgeableMob `AgeableMob.java:265-267`,
///   `Age:-1000` -> age < 0) -> `to.setBaby(true)` — ZombifiedPiglin extends
///   Zombie (`ZombifiedPiglin.java:49`) which overrides `setBaby`
///   (`Zombie.java:188-199`) -> `Zombie.DATA_BABY_ID` (index 16);
/// - :146-147 leftHanded/NoAi -> `Mob.DATA_MOB_FLAGS_ID` (index 15) bits
///   LEFTHANDED 2 / NO_AI 1 (`Mob.java:103-105,1422-1433`) -> byte 0x03;
/// - :152 customNameVisible -> index 3 (`Entity.java:3659-3664`);
/// - :153 onFire -> shared flag 0 bit 0 (`Entity.java:626-628`) — EPHEMERAL:
///   the flag is copied but `remainingFireTicks` is NOT, so the piglin's first
///   `Entity.tick` re-clears it (`Entity.java:603`); the copy is only visible
///   in the FIRST entity-data packet;
/// - :156 noGravity -> index 5 (`Entity.java:1630-1632`);
/// - :158 silent -> index 4 (`Entity.java:1622-1624`);
/// - :163-169 `COMPONENTS_TO_COPY` = {CUSTOM_NAME, CUSTOM_DATA} (`:100`) —
///   CUSTOM_NAME via `copyComponent` -> `Entity.setComponent`
///   (`Entity.java:4489-4502`) -> `setCustomName` -> index 2
///   (`Entity.java:3645-3647`).
/// The pre-state itself: `Entity.load` `Entity.java:2356-2359` (CustomName ->
/// `setCustomName`, CustomNameVisible, Silent, NoGravity), `Mob.
/// readAdditionalSaveData` `Mob.java:456,459` (LeftHanded, NoAI),
/// `AgeableMob.readAdditionalSaveData` `AgeableMob.java:178-181` (Age ->
/// `setAge` -> DATA_BABY_ID index 16, `AgeableMob.java:145-153`),
/// `Entity.java:2342` Fire -> `remainingFireTicks` (400 ticks = 20s; a
/// negative value would NOT count as on fire — `isOnFire` is
/// `remainingFireTicks > 0`, `Entity.java:2936-2939`) and the pig's own first
/// tick sets the on-fire shared flag (`Entity.java:603`).
/// PATH: operator 10 blocks away; `/summon pig` with the full NBT;
/// `/summon lightning_bolt` at the pig on NORMAL (the peaceful branch is
/// `edge_breed`'s); `LightningBolt.tick` scans +/-3 on its first server tick
/// (`LightningBolt.java:139-145`).
/// EXPECT: the pig pairs name/visible/silent/noGravity/baby/mob-flags 0x03 and
/// the on-fire bit; after the bolt the ZOMBIFIED_PIGLIN appears at the pig's
/// exact position (`copyPosition` `ConversionType.java:24`), the pig is
/// removed, and the piglin pairs the SAME name, visible, silent, noGravity,
/// baby, 0x03 mob flags, and its FIRST entity-data packet carries shared-flag
/// bit 0.
/// WHY: every copied value is set before `addFreshEntity`, so the pairing
/// snapshot (`ServerEntity.java:97`) carries it; the fire bit is asserted from
/// the first entity-data packet because the piglin's first tick clears it
/// (`Entity.java:603` — the copied flag has no `remainingFireTicks` behind it).
/// DETECTS: any single copy rule being dropped (name, visible, silent,
/// noGravity, baby, leftHanded, NoAi, fire), wrong indices/serializers, the
/// source not being discarded.
/// LIMITS: SmolMC masks the whole pre-state (summon NBT dropped —
/// ENT-edge_conv-01 at the first precondition) and its lightning never hits
/// mobs; the piglin's random default equipment (`Pig.java:226-229`) and full
/// health (no health copy) are not asserted; the fire bit's later re-clear is
/// expected vanilla behaviour and not asserted.
async fn sc_pig_flag_battery(b: &Backend) {
    let a = rig(b, "ConvPigOp", [12.5, 64.0, 0.5]).await;
    set_difficulty(b, &a, "normal", 2).await;
    let m = a.mark();
    let (_, pig, ppos, _) = summon_wait(
        b,
        &a,
        "pig",
        [2.5, 64.0, 0.5],
        "{Fire:20s,NoGravity:1b,Silent:1b,CustomName:\"ConvPig\",CustomNameVisible:1b,NoAI:1b,LeftHanded:1b,Age:-1000}",
    )
    .await;
    // The pig's first tick runs within these 3 ticks: it sets the on-fire
    // shared flag (Entity.java:603) and the pairing/dirty sync lands.
    steps(b, 3).await;

    // PRECONDITION: every NBT tag landed on the pig itself — on SmolMC this
    // is where the test dies (summon NBT dropped, LXM-05/ENT-edge_phys-01).
    assert_eq!(
        name_of(&a, pig, 2),
        Some("ConvPig".to_string()),
        "PRECONDITION: `Entity.load` CustomName (Entity.java:2356) -> index 2 \
         OPTIONAL_COMPONENT; a summon that drops the tag cannot run this \
         scenario (LXM-05/ENT-edge_phys-01)"
    );
    assert_eq!(
        meta_bool(&a, pig, 3),
        Some(true),
        "PRECONDITION: CustomNameVisible (Entity.java:2357) -> index 3"
    );
    assert_eq!(
        meta_bool(&a, pig, 4),
        Some(true),
        "PRECONDITION: Silent (Entity.java:2358) -> index 4"
    );
    assert_eq!(
        meta_bool(&a, pig, 5),
        Some(true),
        "PRECONDITION: NoGravity (Entity.java:2359) -> index 5"
    );
    assert_eq!(
        meta_bool(&a, pig, 16),
        Some(true),
        "PRECONDITION: Age -1000 -> AgeableMob.setAge -> DATA_BABY_ID \
         (AgeableMob.java:145-153,178-181) -> index 16"
    );
    assert_eq!(
        meta_byte(&a, pig, 15),
        Some(3),
        "PRECONDITION: NoAI|LeftHanded -> mob flags bits 0|1 (Mob.java:456,459, \
         1422-1433) -> index 15 == 0x03 (`/summon <e> <pos> <nbt>` runs with \
         finalize=false, SummonCommand.java:46, so Mob.finalizeSpawn's 5% \
         left-handed randomisation (Mob.java:1192) never overwrites it)"
    );
    let pig_flags = meta_byte(&a, pig, 0);
    assert_eq!(
        pig_flags.map(|v| v & 1),
        Some(1),
        "PRECONDITION: Fire 400 ticks -> remainingFireTicks > 0 -> the pig's \
         first tick sets shared flag bit 0 (Entity.java:603,2936-2939); got \
         index 0 = {pig_flags:?}"
    );

    let (t_bolt, bolt, _, _) = summon_wait(b, &a, "lightning_bolt", [2.5, 64.0, 0.5], "{}").await;
    b.tick(2).await;

    let zp_kind = vanilla::entity_type("zombified_piglin");
    let (t_zp, zp, zpos) =
        await_converted(b, &a, m, zp_kind, bolt, "the ZOMBIFIED_PIGLIN AddEntity").await;
    assert!(
        (t_bolt..=t_bolt + 3).contains(&t_zp),
        "vanilla: the bolt's first server tick thunderHits everything in \
         +/-3 (LightningBolt.java:139-145); observed t_zp-t_bolt = {}",
        t_zp as i64 - t_bolt as i64
    );
    let dx = zpos[0] - ppos[0];
    let dy = zpos[1] - ppos[1];
    let dz = zpos[2] - ppos[2];
    assert!(
        dx * dx + dy * dy + dz * dz < 0.0025,
        "vanilla: `copyPosition` is exact (ConversionType.java:24); piglin at \
         {zpos:?}, pig at {ppos:?}"
    );
    let all = a.events_since(m);
    assert!(
        removed_at(&all, pig).is_some(),
        "vanilla: SINGLE conversions discard the source (Mob.java:1357-1359)"
    );

    // The copied state on the piglin.
    assert_eq!(
        name_of(&a, zp, 2),
        Some("ConvPig".to_string()),
        "vanilla: COMPONENTS_TO_COPY CUSTOM_NAME (ConversionType.java:100, \
         163-169) via Entity.setComponent (Entity.java:4489-4502) -> index 2"
    );
    assert_eq!(
        meta_bool(&a, zp, 3),
        Some(true),
        "vanilla: convertCommon :152 copies customNameVisible -> index 3"
    );
    assert_eq!(
        meta_bool(&a, zp, 4),
        Some(true),
        "vanilla: convertCommon :158 copies silent -> index 4"
    );
    assert_eq!(
        meta_bool(&a, zp, 5),
        Some(true),
        "vanilla: convertCommon :156 copies noGravity -> index 5"
    );
    assert_eq!(
        meta_bool(&a, zp, 16),
        Some(true),
        "vanilla: convertCommon :123-125 `if (from.isBaby()) to.setBaby(true)` \
         — the baby pig sets Zombie.DATA_BABY_ID on the ZombifiedPiglin \
         (Zombie.java:188-199, ZombifiedPiglin.java:49) -> index 16"
    );
    assert_eq!(
        meta_byte(&a, zp, 15),
        Some(3),
        "vanilla: convertCommon :146-147 copies leftHanded+NoAi -> index 15 \
         == 0x03 (Mob.java:1422-1433)"
    );
    // The fire bit lives only in the FIRST entity-data packet: the piglin's
    // first tick re-clears shared flag 0 because remainingFireTicks (0) is
    // not copied (Entity.java:603 vs ConversionType.java:153).
    let first = first_data(&all, zp);
    let fire_bit = first
        .as_ref()
        .and_then(|(_, values)| values.iter().find(|(k, _)| *k == 0))
        .and_then(|(_, v)| match v {
            MetaValue::Byte(b) => Some(b & 1),
            _ => None,
        });
    assert_eq!(
        fire_bit,
        Some(1),
        "vanilla: convertCommon :153 `to.setSharedFlagOnFire(from.isOnFire())` \
         sets shared flag 0 bit 0 BEFORE addFreshEntity, so the pairing \
         snapshot (ServerEntity.java:97) carries it; the piglin's first tick \
         re-clears it (Entity.java:603 — remainingFireTicks is not copied). \
         First entity-data packet for the piglin: {first:?}\n{}",
        fmt_events(&all)
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// S2 — baby villager -> witch: baby LOST, name carried, equipment NOT carried
// ---------------------------------------------------------------------------

/// VANILLA: `Villager.thunderHit` (`Villager.java:800-818`) converts on
/// non-PEACEFUL with `ConversionParams.single(this, false, false)` —
/// `keepEquipment = false` gates the equipment copy (`ConversionType.java:49`
/// `if (params.keepEquipment())`), and the afterConversion lambda runs
/// `wx.finalizeSpawn(...)` (`Villager.java:805`) — note `Mob.finalizeSpawn`
/// re-randomises left-handedness (`Mob.java:1192`, 5%), so the witch's mob
/// flags are NOT asserted. The baby flag: `convertCommon` :123-125 calls
/// `to.setBaby(true)` — a Witch inherits the `Mob.setBaby` NO-OP
/// (`Mob.java:1452`; Witch -> Raider -> PatrollingMonster -> Monster, no
/// override anywhere in that chain) and :127-133 needs BOTH mobs to be
/// `AgeableMob` — a Witch is not one — so the baby state is DROPPED. The name:
/// `COMPONENTS_TO_COPY` CUSTOM_NAME (`ConversionType.java:100,163-169`) and
/// customNameVisible (`:152`) are copied regardless of the target type.
/// The pre-state: `Age:-1000` -> `AgeableMob.readAdditionalSaveData`
/// (`AgeableMob.java:178-181`) -> baby (index 16); `equipment` ->
/// `LivingEntity.readAdditionalSaveData` (`LivingEntity.java:856`,
/// `EntityEquipment.CODEC` = map of `EquipmentSlot` name ("mainhand",
/// `EquipmentSlot.java:14`) to `ItemStack` {id, count}) -> the villager pairs
/// `SetEquipment` at add (`ServerEntity.java:355-370`). A bare villager keeps
/// `VILLAGER_DATA` at its defined default (`Villager.java:469,491-499` — only
/// an explicit `VillagerData`/`VillagerDataFinalized` tag changes it), so the
/// harness decodes the villager's pairing packet (no VILLAGER_DATA gap).
/// PATH: operator 10 blocks away; `/summon villager` with Age/CustomName/
/// equipment; `/summon lightning_bolt` at the villager on NORMAL.
/// EXPECT: the baby villager pairs index 16 true, the name and the mainhand
/// gold_ingot; after the bolt a WITCH appears at the exact position, the
/// villager is removed, the witch pairs the same name + visible, the witch's
/// baby state is NOT true (no index-16 true anywhere), and the witch's
/// equipment never contains the villager's gold_ingot.
/// WHY: the witch rows are negative-with-positive-trigger cases: the villager's
/// own synced baby/equipment prove the pre-state existed in the same window,
/// and the witch's AddEntity proves the conversion happened. The equipment
/// contract is "no VILLAGER item on the witch", NOT "no equipment at all":
/// the witch's own `aiStep` drink-rolls can legally equip a POTION into the
/// mainhand (`Witch.java:137-152` — 15% water-breathing in water, 15% fire
/// resistance while burning, 5% healing when hurt, 50% swiftness when its
/// target is >11 blocks away), which is its AI, not the conversion (stock
/// mutation run 1: the flipped `is_empty` form passed because a drink-roll
/// fired — trap 16).
/// DETECTS: baby state leaking onto a non-AgeableMob/non-overriding target,
/// equipment copied despite `keepEquipment=false`, name/visible not copied,
/// wrong conversion target.
/// LIMITS: SmolMC cannot summon a villager at all (MobKind restriction ->
/// `commands.summon.failed` setup mask, ENT-edge_sync-02 family); the witch's
/// mob flags are unassertable (finalizeSpawn 5% left-handed randomisation,
/// `Mob.java:1192`); a witch potion from its own drink-roll is tolerated by
/// the equipment assertion (it cannot be the copied villager item).
async fn sc_baby_villager_becomes_witch_losing_baby_and_equipment(b: &Backend) {
    let a = rig(b, "ConvWitchOp", [12.5, 64.0, -0.5]).await;
    set_difficulty(b, &a, "normal", 2).await;
    let m = a.mark();
    let (_, vil, vpos, _) = summon_wait(
        b,
        &a,
        "villager",
        [2.5, 64.0, 0.5],
        "{Age:-1000,CustomName:\"WitchFood\",CustomNameVisible:1b,equipment:{mainhand:{id:\"minecraft:gold_ingot\",count:1}}}",
    )
    .await;
    steps(b, 3).await;

    // PRECONDITION: the baby villager with name + equipment really exists.
    assert_eq!(
        meta_bool(&a, vil, 16),
        Some(true),
        "PRECONDITION: Age -1000 -> baby flag (AgeableMob.java:145-153,178-181) \
         -> index 16 true (a summon that drops Age cannot run this scenario)"
    );
    assert_eq!(
        name_of(&a, vil, 2),
        Some("WitchFood".to_string()),
        "PRECONDITION: CustomName (Entity.java:2356) -> index 2"
    );
    let vil_eq = equipment(&a.events_since(m), vil);
    assert_eq!(
        vil_eq,
        vec![(0u8, "gold_ingot".to_string())],
        "PRECONDITION: the villager pairs its mainhand gold_ingot \
         (LivingEntity.java:856 + ServerEntity.java:355-370); got {vil_eq:?}"
    );

    let (t_bolt, _bolt, _, _) = summon_wait(b, &a, "lightning_bolt", [2.5, 64.0, 0.5], "{}").await;
    b.tick(2).await;

    let witch_kind = vanilla::entity_type("witch");
    let (t_w, witch, wpos) =
        await_converted(b, &a, m, witch_kind, vil, "the WITCH AddEntity").await;
    assert!(
        (t_bolt..=t_bolt + 3).contains(&t_w),
        "vanilla: the bolt's first scan converts (LightningBolt.java:139-145); \
         observed t_w-t_bolt = {}",
        t_w as i64 - t_bolt as i64
    );
    let dx = wpos[0] - vpos[0];
    let dy = wpos[1] - vpos[1];
    let dz = wpos[2] - vpos[2];
    assert!(
        dx * dx + dy * dy + dz * dz < 0.0025,
        "vanilla: `copyPosition` is exact (ConversionType.java:24); witch at \
         {wpos:?}, villager at {vpos:?}"
    );
    let all = a.events_since(m);
    assert!(
        removed_at(&all, vil).is_some(),
        "vanilla: SINGLE conversions discard the source (Mob.java:1357-1359)"
    );
    assert_eq!(
        name_of(&a, witch, 2),
        Some("WitchFood".to_string()),
        "vanilla: COMPONENTS_TO_COPY CUSTOM_NAME (ConversionType.java:100, \
         163-169) copies the name onto ANY target type -> witch index 2"
    );
    assert_eq!(
        meta_bool(&a, witch, 3),
        Some(true),
        "vanilla: convertCommon :152 copies customNameVisible -> witch index 3"
    );
    assert_ne!(
        meta_bool(&a, witch, 16),
        Some(true),
        "vanilla: the baby flag is DROPPED — `Mob.setBaby` is a no-op \
         (Mob.java:1452; Witch -> Raider -> PatrollingMonster -> Monster has \
         no override) and the AgeableMob age copy (:127-133) needs BOTH mobs \
         AgeableMob — a witch is not; the villager's own index-16 true above \
         is the positive pre-state trigger. Got witch index 16 = {:?}",
        meta(&a, witch, 16)
    );
    let witch_eq = equipment(&all, witch);
    assert!(
        !witch_eq.iter().any(|(_, name)| name == "gold_ingot"),
        "vanilla: `keepEquipment = false` (Villager.java:803 single(this, \
         false, false)) skips the equipment copy (ConversionType.java:49) — \
         the villager's gold_ingot must NOT appear on the witch; the \
         villager's own SetEquipment above is the positive trigger. A POTION \
         on the witch is its OWN `aiStep` drink-roll (`Witch.java:137-152`), \
         not the conversion — the contract is 'no villager item', not 'no \
         equipment'. Got {witch_eq:?}\n{}",
        fmt_events(&all)
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// S3 — zombie -> drowned battery: equipment, effects, team
// ---------------------------------------------------------------------------

/// VANILLA: the drowning conversion (`Zombie.java:103-109` ConversionTracker;
/// `ConversionTracker.doConversion` `ConversionTracker.java:96` calls
/// `convertTo(DROWNED, single(mob, true, true), ...)` — `keepEquipment = true`,
/// `preserveCanPickUpLoot = true`, `team = mob.getTeam()` (`ConversionParams.
/// java:9-12`)) copies, through `SINGLE.convert` + `convertCommon`:
/// - :49-61 equipment: every non-empty slot moves with `copyAndClear` + its
///   drop chance -> the DROWNED pairs `SetEquipment` (mainhand iron_sword,
///   slot 0 = `EquipmentSlot` ordinal, `ServerEntity.java:355-370`);
/// - :115-121 active effects: `to.addEffect(new MobEffectInstance(effect))` —
///   the copy constructor preserves duration/amplifier/ambient/visible
///   (`MobEffectInstance.java:75-79,99-106`); a visible effect syncs through
///   index 10 (`LivingEntity.java:936-941`), and the weakness particle of a
///   non-ambient instance is `ColorParticleOption(ENTITY_EFFECT,
///   ARGB(255, 4738376))` = wire bytes FF 48 4D 48 (`MobEffects.java:33`,
///   `MobEffect.java:56-65`, `EffectCommands.java:84`,
///   `ColorParticleOption.java:23-27`). The dirty flush happens in
///   `updateDataBeforeSync` (`LivingEntity.java:863-867`) from
///   `ServerEntity.sendChanges` (`ServerEntity.java:100-101`) — the particles
///   land within ~1 tick of the drowned's AddEntity;
/// - :171-178 team: `params.team()` = the zombie's team ->
///   `scoreboard.addPlayerToTeam(to.getStringUUID(), team)` (ADD broadcast,
///   `ServerScoreboard.java:120-130`) then, since `from.getTeam() ==
///   params.team()`, `removePlayerFromTeam(from...)` (REMOVE broadcast,
///   `ServerScoreboard.java:132-138`). The team key is the entity's
///   `stringUUID` (`Entity.java:316-317,3622-3624`), derived here from the
///   AddEntity uuid bytes (`FriendlyByteBuf.writeUUID`
///   `network/FriendlyByteBuf.java:439-442`).
/// The pre-state: `Team:"convteam"` NBT -> `Entity.load` `Entity.java:2372-2379`
/// (`getString("Team")` -> `addPlayerToTeam(getStringUUID(), team)` — the team
/// must exist first, hence `/team add`), which broadcasts the zombie's own ADD
/// at summon time; `equipment` NBT -> `LivingEntity.java:856`; weakness via
/// `/effect give` (`EffectCommands.java:84`).
/// PATH: `/team add convteam`; the sealed 3x3 pool of `edge_breed` phase B
/// (floor y62, water y63-64, ceiling y65 — `isEyeInFluid(WATER)` stays true,
/// the zombie cannot surface); `/summon zombie` with Team+equipment into the
/// pool; weakness; 600 affliction + 300 conversion ticks (flat 1/tick on a
/// flat world).
/// EXPECT: the zombie pairs the team ADD (its uuid), the iron_sword and the
/// weakness particles before conversion; after ~900+ ticks the DROWNED appears
/// in the pool with the zombie removed, exactly one LevelEvent 1040, the
/// iron_sword SetEquipment, the exact weakness particle list at index 10, and
/// the team pair ADD(drowned uuid) before REMOVE(zombie uuid).
/// WHY: the drowning timer is deterministic (edge_breed established the pool
/// geometry); the three post-conversion observations are each pinned to an
/// exact wire value (slot+item, particle kind+ARGB, team packet method+uuid
/// string+order).
/// DETECTS: equipment not copied on keepEquipment=true conversions, effects
/// not copied (or copied invisible), team membership not transferred (or the
/// source not removed), wrong team key, missing 1040, source not discarded.
/// LIMITS: `/summon <e> <pos> <nbt>` runs with finalize=false
/// (`SummonCommand.java:46`), so the zombie's 5% baby/jockey group
/// randomisation (`Zombie.finalizeSpawn` :428-460) never runs — the zombie is
/// deterministically an adult; the drowned's `handleAttributes` leader bonuses
/// (random attribute modifiers, `Zombie.java:505-525`) are not asserted;
/// SmolMC masks this whole scenario (no Team/equipment NBT, `@e` selectors
/// fail, no drowning conversion — ENT-edge_conv-03 at the team precondition);
/// bulk steps stamp packets at batch end on stock, so the conversion-window
/// assertions are presence-based (edge_breed's pattern).
async fn sc_zombie_pool_conversion_copies_equipment_effects_and_team(b: &Backend) {
    let a = rig(b, "ConvPoolOp", [2.5, 64.0, -3.5]).await;
    cmd(b, &a, "team add convteam", "commands.team.add.success").await;

    // The sealed 3x3 pool of edge_breed_transform phase B.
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

    let m = a.mark();
    let (_, zb, _, _) = summon_wait(
        b,
        &a,
        "zombie",
        [2.5, 63.0, 0.5],
        "{Team:\"convteam\",equipment:{mainhand:{id:\"minecraft:iron_sword\",count:1}}}",
    )
    .await;
    steps(b, 3).await;

    // PRECONDITION 1: the zombie joined the team at load — a team ADD member
    // packet (method 3) carrying the zombie's stringUUID.
    let all0 = a.events_since(m);
    let z_uuid =
        add_entity_uuid(&all0, zb).unwrap_or_else(|| panic!("the zombie #{zb} AddEntity uuid"));
    let z_key = uuid_str(z_uuid);
    let add_at_summon = team_packets(&all0)
        .iter()
        .filter(|(_, name, method, players)| {
            *method == 3
                && name == "convteam"
                && players
                    .as_ref()
                    .is_some_and(|p| p.len() == 1 && p[0] == z_key)
        })
        .count();
    assert_eq!(
        add_at_summon,
        1,
        "PRECONDITION: `Entity.load` Team tag (Entity.java:2372-2379) -> \
         `ServerScoreboard.addPlayerToTeam` broadcasts method-3 ADD with the \
         zombie's stringUUID ({z_key}); got {add_at_summon} such packets \
         (a summon that drops the Team tag cannot run this scenario):\n{}",
        fmt_events(&all0)
    );
    // PRECONDITION 2: the equipment pairs.
    let z_eq = equipment(&all0, zb);
    assert_eq!(
        z_eq,
        vec![(0u8, "iron_sword".to_string())],
        "PRECONDITION: equipment NBT (LivingEntity.java:856) pairs at add \
         (ServerEntity.java:355-370); got {z_eq:?}"
    );
    // PRECONDITION 3: the weakness effect.
    effect_to(
        b,
        &a,
        "@e[type=minecraft:zombie,limit=1]",
        "weakness",
        600,
        0,
    )
    .await;
    // 26.3 wire truth (the `edge_breed_transform` cure-test pattern): the
    // effect-command response and the index-10 particle sync can land in the
    // SAME pump batch, so do NOT mark after `effect_to` and await the event —
    // a same-batch particle packet is recorded BEFORE the mark and the window
    // would never see it. Settle, then read the LIVE meta.
    steps(b, 2).await;
    let p_before = meta(&a, zb, IDX_EFFECT_PARTICLES);
    assert!(
        matches!(&p_before, Some(MetaValue::Particles(ps))
            if ps.len() == 1 && is_weakness_particles(&MetaValue::Particles(ps.clone()))),
        "PRECONDITION: the zombie carries the exact weakness particle (index \
         10); got {p_before:?}"
    );

    // Affliction anchor: 600 ticks of eye-in-water -> converting flag.
    bulk_steps(b, 660, 50).await;
    assert_eq!(
        meta_bool(&a, zb, IDX_ZOMBIE_DROWNED_CONVERTING),
        Some(true),
        "vanilla: 600 ticks of `isEyeInFluid(WATER)` start the conversion \
         (Zombie.java:104-106, ConversionTracker.tick)"
    );

    // Conversion: 300 more ticks -> DROWNED + LevelEvent 1040.
    let drowned_kind = vanilla::entity_type("drowned");
    let mark_c = a.mark();
    await_event_bulk(b, &a, mark_c, 400, 50, "the DROWNED AddEntity", |ev| {
        added(ev, drowned_kind)
            .iter()
            .any(|(_, id, _, _)| *id != zb)
    })
    .await;
    // Settle so the pairing SetEquipment + the first dirty data packet (the
    // copied effect particles flush in `updateDataBeforeSync`,
    // LivingEntity.java:863-867) are pumped before the event window is read.
    steps(b, 3).await;
    let all = a.events_since(m);
    let (_, drowned, d_pos, _) = added(&all, drowned_kind)
        .into_iter()
        .find(|(_, id, _, _)| *id != zb)
        .expect("the await_event_bulk predicate just saw it");
    let dx = d_pos[0] - 2.5;
    let dz = d_pos[2] - 0.5;
    assert!(
        dx * dx + dz * dz < 4.0,
        "vanilla: `copyPosition` keeps the zombie in the pool; drowned at \
         {d_pos:?}"
    );
    assert!(
        removed_at(&all, zb).is_some(),
        "vanilla: SINGLE conversions discard the source (Mob.java:1357-1359)"
    );
    let e1040 = level_events(&all, 1040);
    assert_eq!(
        e1040.len(),
        1,
        "vanilla: exactly one LevelEvent 1040 at the conversion \
         (ConversionTracker.doConversion); got {e1040:?}"
    );

    let d_uuid = add_entity_uuid(&all, drowned).expect("the drowned AddEntity uuid");
    let d_key = uuid_str(d_uuid);

    // COPY RULE: equipment (keepEquipment = true).
    let d_eq = equipment(&all, drowned);
    assert_eq!(
        d_eq,
        vec![(0u8, "iron_sword".to_string())],
        "vanilla: `SINGLE.convert` :49-61 moves every non-empty slot when \
         `params.keepEquipment()` (true here — ConversionTracker.java:96); \
         drowned SetEquipment {d_eq:?}\n{}",
        fmt_events(&all)
    );
    // COPY RULE: effects (visible weakness carried with its particle).
    assert!(
        matches!(meta(&a, drowned, IDX_EFFECT_PARTICLES), Some(v) if is_weakness_particles(&v)),
        "vanilla: convertCommon :115-121 copies every active effect with the \
         copy constructor (visible preserved) — the drowned's index-10 sync \
         must be exactly the weakness particle FF 48 4D 48; got {:?}",
        meta(&a, drowned, IDX_EFFECT_PARTICLES)
    );
    // COPY RULE: team transfer (ADD drowned before REMOVE zombie).
    let tps = team_packets(&all);
    let d_add = tps.iter().position(|(_, name, method, players)| {
        *method == 3
            && name == "convteam"
            && players
                .as_ref()
                .is_some_and(|p| p.len() == 1 && p[0] == d_key)
    });
    let z_remove = tps.iter().position(|(_, name, method, players)| {
        *method == 4
            && name == "convteam"
            && players
                .as_ref()
                .is_some_and(|p| p.len() == 1 && p[0] == z_key)
    });
    let (d_add, z_remove) = match (d_add, z_remove) {
        (Some(i), Some(j)) => (i, j),
        _ => panic!(
            "vanilla: convertCommon :171-178 transfers the team — ADD(drowned \
             {d_key}) then REMOVE(zombie {z_key}); team packets since the \
             summon: {tps:?}"
        ),
    };
    assert!(
        d_add < z_remove,
        "vanilla: :174 addPlayerToTeam(to) runs before :176 \
         removePlayerFromTeam(from) — ADD at {d_add}, REMOVE at {z_remove} in \
         {tps:?}"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// S4 — SPLIT_ON_DEATH: the slime split copies name + effects to its children
// ---------------------------------------------------------------------------

/// VANILLA: `AbstractCubeMob.remove` (`AbstractCubeMob.java:191-212`): a
/// server-side removal of a cube mob with `size > 1` while `isDeadOrDying`
/// (`LivingEntity.java:1245-1247` — health <= 0) calls `convertTo` once per
/// child (`getSplitCount` = `2 + nextInt(3)` -> 2..=4) with
/// `new ConversionParams(ConversionType.SPLIT_ON_DEATH, false, false, team)`
/// (`:205` — the PARENT's team) and `EntitySpawnReason.TRIGGERED`.
/// `SPLIT_ON_DEATH.convert` (`ConversionType.java:83-97`) drops the root
/// passenger + leash and then runs the SAME `convertCommon` — so every child
/// copies the parent's CUSTOM_NAME (`:163-169`, index 2) and active effects
/// (`:115-121`, index 10 weakness particle FF 48 4D 48), while the death
/// itself is the normal 20-tick animation (`LivingEntity.tickDeath`
/// `LivingEntity.java:579-586`: EntityEvent 60 then `remove(KILLED)`).
/// The pre-state: `Size` NBT is size-1 (`AbstractCubeMob.java:110-114`
/// `setSize(getIntOr("Size", 0) + 1, false)`) — `Size:1` = actual size 2;
/// `CustomName` + weakness as in S1/S3. `/summon` runs with finalize=false
/// (`SummonCommand.java:46`), so no group logic interferes.
/// PATH: operator 10 blocks away; `/summon slime {Size:1,...}`; weakness;
/// `/damage <slime> 1000.0` (`DamageCommand.java:27-28` — `generic`
/// source, `commands.damage.success`); the death animation runs 20 ticks, then
/// the split.
/// EXPECT: EntityEvent 60 on the parent, the parent removed, and 2..=4 slime
/// AddEntities near the parent — each pairing the parent's name and the exact
/// weakness particle list.
/// WHY: the child count is the only RNG (bounded 2..=4 by `getSplitCount`);
/// name/particles are deterministic copies.
/// DETECTS: the split conversion skipping `convertCommon` (children without
/// the name/effects), a wrong split-count bound, the parent surviving, the
/// death animation being skipped.
/// LIMITS: SmolMC cannot summon a slime (MobKind restriction — ENT-edge_sync-02
/// family setup mask); child positions carry the ±width/4 split offsets
/// (`setUpSplitCube` `:214-218`) + random yaw, asserted only within 1.5 blocks;
/// the SPLIT_ON_DEATH passenger/leash branches (`:84-94`) are not exercised (a
/// summoned split slime has neither — documented in the area doc).
async fn sc_slime_split_copies_name_and_effects(b: &Backend) {
    let a = rig(b, "ConvSlimeOp", [12.5, 64.0, 0.5]).await;
    let m = a.mark();
    let (_, slime, spos, _) = summon_wait(
        b,
        &a,
        "slime",
        [2.5, 64.0, 0.5],
        "{Size:1,CustomName:\"SplitMom\",NoAI:1b}",
    )
    .await;
    steps(b, 2).await;
    assert_eq!(
        name_of(&a, slime, 2),
        Some("SplitMom".to_string()),
        "PRECONDITION: CustomName (Entity.java:2356) -> index 2 (a summon \
         that drops the tag cannot run this scenario)"
    );
    effect_to(
        b,
        &a,
        "@e[type=minecraft:slime,limit=1]",
        "weakness",
        600,
        0,
    )
    .await;
    // 26.3 wire truth (the `edge_breed_transform` cure-test pattern): the
    // effect-command response and the index-10 particle sync can land in the
    // SAME pump batch — settle, then read the LIVE meta (never mark after
    // `effect_to`; a same-batch particle packet precedes the mark).
    steps(b, 2).await;
    let p_eff = meta(&a, slime, IDX_EFFECT_PARTICLES);
    assert!(
        matches!(&p_eff, Some(MetaValue::Particles(ps))
            if ps.len() == 1 && is_weakness_particles(&MetaValue::Particles(ps.clone()))),
        "PRECONDITION: the slime carries the exact weakness particle (index \
         10); got {p_eff:?}"
    );

    let m_kill = a.mark();
    cmd(
        b,
        &a,
        "damage @e[type=minecraft:slime,limit=1] 1000.0",
        "commands.damage.success",
    )
    .await;
    // Death animation (20 ticks) + split + child pairing.
    await_event(b, &a, m_kill, 40, "the slime split children", |ev| {
        let kids = added(ev, vanilla::entity_type("slime"))
            .into_iter()
            .filter(|(_, id, _, _)| *id != slime)
            .count();
        kids >= 2
    })
    .await;
    steps(b, 3).await;
    let all = a.events_since(m);
    assert!(
        has_event(&all, slime, 60),
        "vanilla: the 20-tick death animation broadcasts EntityEvent 60 \
         (LivingEntity.tickDeath :581-583)\n{}",
        fmt_events(&all)
    );
    assert!(
        removed_at(&all, slime).is_some(),
        "vanilla: `remove(KILLED)` after the death animation removes the \
         parent (LivingEntity.java:583)"
    );
    let slime_kind = vanilla::entity_type("slime");
    let kids: Vec<(i32, [f64; 3])> = added(&all, slime_kind)
        .into_iter()
        .filter(|(_, id, _, _)| *id != slime)
        .map(|(_, id, pos, _)| (id, pos))
        .collect();
    assert!(
        (2..=4).contains(&kids.len()),
        "vanilla: `getSplitCount` = 2 + nextInt(3) -> 2..=4 children \
         (AbstractCubeMob.java:198,219-221); got {}\n{}",
        kids.len(),
        fmt_events(&all)
    );
    for (id, pos) in &kids {
        let dx = pos[0] - spos[0];
        let dy = pos[1] - spos[1];
        let dz = pos[2] - spos[2];
        assert!(
            dx * dx + dy * dy + dz * dz < 2.25,
            "vanilla: `setUpSplitCube` snaps the child within +/-width/4 of \
             the parent (AbstractCubeMob.java:214-218); child #{id} at {pos:?}, \
             parent at {spos:?}"
        );
        assert_eq!(
            name_of(&a, *id, 2),
            Some("SplitMom".to_string()),
            "vanilla: SPLIT_ON_DEATH reaches the same convertCommon — \
             CUSTOM_NAME (:163-169) copies onto EVERY child; child #{id}"
        );
        assert!(
            matches!(meta(&a, *id, IDX_EFFECT_PARTICLES), Some(v) if is_weakness_particles(&v)),
            "vanilla: the effect copy (:115-121) reaches EVERY child — the \
             weakness particle FF 48 4D 48 at index 10; child #{id} got {:?}",
            meta(&a, *id, IDX_EFFECT_PARTICLES)
        );
    }
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// S5 — SINGLE passenger re-boarding (:22-40)
// ---------------------------------------------------------------------------

/// VANILLA: `SINGLE.convert` `ConversionType.java:22-40`: `rootPassenger =
/// from.getFirstPassenger()`; if present — `rootPassenger.stopRiding()` +
/// `boardingCooldown = 0`, any passengers already on `to` are removed, then
/// `rootPassenger.startRiding(to)`. The passenger relation is observable via
/// `ClientboundSetPassengersPacket` (id 0x6d): at pairing
/// (`ServerEntity.java:372-379`) and on every passenger-list change
/// (`ServerEntity.sendChanges` :100-106). The bolt also scans the passenger
/// (`LightningBolt.java:139-145` — every alive entity in +/-3): a cow has no
/// `thunderHit` override, so it takes the default `Entity.thunderHit`
/// (`Entity.java:3116-3123` — 5.0 lightning damage, and `igniteForSeconds(8)`
/// only when the incremented `remainingFireTicks == 0`, i.e. never for a
/// non-burning entity) — a 10-HP cow survives the FIRST scan at 5 HP and
/// stays to be re-boarded; the bolt's SECOND scan (`LightningBolt.java:41,105,
/// 135-153` — it scans on BOTH of its life ticks; the mutation-2 log's t83
/// DamageEvent on the just-converted witch proves the second scan reaches
/// conversion targets) lands 5.0 more, so the cow's death completes just
/// outside this window.
/// The pre-state: `Passengers` summon NBT — `SummonCommand` ->
/// `EntityType.loadEntityRecursive` -> `loadPassengersRecursive`
/// (`EntityType.java:404-417`: each child tag is loaded and
/// `startRiding(entity, true, false)`-ed).
/// PATH: operator 10 blocks away; `/summon pig {NoAI:1b,Passengers:[{id:
/// "minecraft:cow",NoAI:1b}]}`; `/summon lightning_bolt` at the pig on NORMAL.
/// EXPECT: the pig pairs SetPassengers(pig -> [cow]) and the cow takes a
/// lightning DamageEvent from the same bolt scan; after conversion the
/// ZOMBIFIED_PIGLIN appears at the pig's position, the pig is removed, the
/// cow is NOT removed (window-scoped: the bolt's second scan zeroes its
/// health and the KILLED removal lands ~20 ticks later, outside the window),
/// and SetPassengers(piglin -> [cow]) is observed.
/// WHY: the re-boarding is the only observable of the :22-40 branch; the
/// cow's DamageEvent is the positive proof the same bolt scan reached the
/// passenger (and explains why the cow is unharmed-by-conversion but not
/// untouched).
/// DETECTS: the passenger left behind/dropped on conversion, the piglin
/// spawning without its passenger, the source not discarded, the bolt scan
/// missing the passenger.
/// LIMITS: SmolMC masks the passenger NBT (summon NBT dropped) and its
/// lightning never hits mobs (ENT-edge_conv-05 at the SetPassengers
/// precondition); the bolt scans on BOTH life ticks (the edge_breed_transform
/// trap, `LightningBolt.java:41,105,135-153`): the cow takes 5.0 twice and
/// dies just outside this window — "cow NOT removed" is window-scoped; the
/// cow's health trajectory (5 HP after the first scan, 0 after the second)
/// and its 1-tick fire tick (`remainingFireTicks` 0+1,
/// `Entity.java:3117-3119`) are not asserted; the conversion order between
/// pig and cow inside one scan is not asserted (the final state is
/// order-independent: either way the cow ends on the piglin).
async fn sc_pig_passenger_reboards_onto_the_converted_mob(b: &Backend) {
    let a = rig(b, "ConvRideOp", [12.5, 64.0, 0.5]).await;
    set_difficulty(b, &a, "normal", 2).await;
    let m = a.mark();
    let (_, pig, ppos, _) = summon_wait(
        b,
        &a,
        "pig",
        [2.5, 64.0, 0.5],
        "{NoAI:1b,Passengers:[{id:\"minecraft:cow\",NoAI:1b}]}",
    )
    .await;
    let cow_kind = vanilla::entity_type("cow");
    // The passenger's own AddEntity follows the pig's (tryAddFreshEntityWithPassengers).
    let ev0 = await_event(b, &a, m, 10, "the passenger cow's AddEntity", |ev| {
        !added(ev, cow_kind).is_empty()
    })
    .await;
    let cow = added(&ev0, cow_kind)
        .first()
        .expect("the predicate just saw it")
        .1;
    steps(b, 3).await;
    // PRECONDITION: the pairing carries the passenger relation.
    await_event(b, &a, m, 6, "SetPassengers(pig -> [cow])", |ev| {
        passengers(ev)
            .iter()
            .any(|(vehicle, list)| *vehicle == pig && list == &vec![cow])
    })
    .await;

    let (t_bolt, bolt, _, _) = summon_wait(b, &a, "lightning_bolt", [2.5, 64.0, 0.5], "{}").await;
    b.tick(2).await;

    let zp_kind = vanilla::entity_type("zombified_piglin");
    let (t_zp, zp, zpos) =
        await_converted(b, &a, m, zp_kind, bolt, "the ZOMBIFIED_PIGLIN AddEntity").await;
    assert!(
        (t_bolt..=t_bolt + 3).contains(&t_zp),
        "vanilla: the bolt's first scan converts; observed t_zp-t_bolt = {}",
        t_zp as i64 - t_bolt as i64
    );
    let dx = zpos[0] - ppos[0];
    let dy = zpos[1] - ppos[1];
    let dz = zpos[2] - ppos[2];
    assert!(
        dx * dx + dy * dy + dz * dz < 0.0025,
        "vanilla: `copyPosition` is exact (ConversionType.java:24); piglin at \
         {zpos:?}, pig at {ppos:?}"
    );
    let all = a.events_since(m);
    assert!(
        removed_at(&all, pig).is_some(),
        "vanilla: SINGLE conversions discard the source (Mob.java:1357-1359)"
    );
    assert!(
        removed_at(&all, cow).is_none(),
        "vanilla: the passenger survives the conversion WITHIN THIS WINDOW — \
         it took the default thunderHit (5.0 of 10 HP, Entity.java:3116-3123) \
         and was re-boarded, not removed; the bolt's second scan \
         (LightningBolt.java:41,105,135-153) zeroes it and the KILLED removal \
         lands ~20 ticks later, outside the window\n{}",
        fmt_events(&all)
    );
    let ty = damage_type_id(&a, "minecraft:lightning_bolt");
    assert!(
        all.iter()
            .any(|e| matches!(&e.pkt, Cb::DamageEvent { id, source_type, .. }
            if *id == cow && *source_type == ty)),
        "vanilla: the bolt's scan also thunderHits the passenger (default \
         5.0 lightning hit — positive proof the scan reached it); cow \
         DamageEvents in window: {:?}\n{}",
        all.iter()
            .filter(|e| matches!(&e.pkt, Cb::DamageEvent { id, .. } if *id == cow))
            .count(),
        fmt_events(&all)
    );
    // The re-boarding (:39 rootPassenger.startRiding(to)).
    await_event(b, &a, m, 10, "SetPassengers(piglin -> [cow])", |ev| {
        passengers(ev)
            .iter()
            .any(|(vehicle, list)| *vehicle == zp && list == &vec![cow])
    })
    .await;
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// S6 — SINGLE vehicle takeover (:42-47) via the mooshroom shear conversion
// ---------------------------------------------------------------------------

/// VANILLA: `SINGLE.convert` `ConversionType.java:42-47`: if the source rides
/// a vehicle, `from.stopRiding()` then `to.startRiding(vehicle, false, false)`
/// — the TARGET takes the vehicle over. Lightning cannot exercise this branch
/// with a boat/minecart (the same bolt scan `thunderHit`s the vehicle, whose
/// `VehicleEntity.hurtServer` accumulates `damage * 10` and destroys it above
/// 40 — `VehicleEntity.java:36-71` — 5.0 lightning = 50), so the shear
/// conversion is used: `MushroomCow.mobInteract` (`MushroomCow.java:130-141`,
/// SHEARS + `readyForShearing()` = `!isBaby()` `:193-195`) -> `MushroomCow.
/// shear` (`:179-192`) -> `convertTo(COW, single(this, false, false), ...)` +
/// an EXPLOSION particle at the mooshroom. The vehicle relation is observable
/// via SetPassengers (vehicle-keyed): `ServerEntity.sendChanges` :100-106 on
/// every change, pairing :372-379.
/// The pre-state: `/ride <target> mount <vehicle>` (`RideCommand.java:42-62`
/// — `EntityArgument.entity()` accepts any entity; `startRiding(vehicle, true,
/// true)`; `commands.ride.mount.success`); an adult mooshroom (`Age` absent).
/// The mooshroom is summoned 3.0 blocks from the boat ON PURPOSE: `AbstractBoat`
/// 's tick auto-mounts every pushable, unmounted `LivingEntity` inside its
/// bounding box inflated by (0.2, -0.01, 0.2) (`AbstractBoat.java:278-296` —
/// `addNewPassengers` when no player controls the boat), so an adjacent
/// mooshroom is ALREADY riding when `/ride` runs (stock run 1 observed
/// `commands.ride.already_riding[mooshroom, oak_boat]`).
/// PATH: operator starts 10 blocks away; `/summon oak_boat` + `/summon
/// mooshroom {NoAI:1b}` 3.0 blocks apart; `/ride` the mooshroom onto the
/// boat; move the operator to [5.0, 64, 0.5] (within the ~3.0 interact gate,
/// outside the boat's auto-mount box); shears into the hotbar; interact
/// (poke) the mooshroom.
/// EXPECT: SetPassengers(boat -> [mooshroom]) before the shear; after the
/// poke the mooshroom is removed, a COW appears at the mooshroom's position,
/// an EXPLOSION particle fires, and SetPassengers(boat -> [cow]) is observed.
/// WHY: the vehicle branch has no other protocol-visible effect; the boat is
/// the constant across the conversion, so its passenger list flipping
/// [mooshroom] -> [cow] pins the takeover (`:46`).
/// DETECTS: the vehicle left with the discarded source, the target not taking
/// it over, the conversion not happening, the shear gate leaking a baby.
/// LIMITS: `/ride` exists (commands/mod.rs:419) and oak_boat IS summonable
/// (mobs.rs:215) — those premises are retired (re-inventory R7 bookkeeping
/// fold); the mooshroom leg alone keeps the ENT-edge_conv-06 setup mask (kind
/// absent). The
/// conversion's own `to.startRiding(boat, false, false)` (force=false, :991)
/// must pass the dismount check (a cow fits a boat) — if stock refuses, the
/// test fails and the branch is re-investigated, not weakened; the shearing
/// loot drops (`dropFromShearingLootTable` `:183-190`) are not asserted; the
/// cow's position is compared against the BOAT's live client position (x/z
/// exact, y = the seat offset) because a mounted passenger's own packets are
/// rotation-only (`ServerEntity.java:151-160`) — the harness client's
/// mooshroom position stays stale at the summon spot (stock run 3).
async fn sc_mooshroom_in_boat_takes_over_vehicle_on_shear_conversion(b: &Backend) {
    let a = rig(b, "ConvShearOp", [12.5, 64.0, 0.5]).await;
    let m = a.mark();
    let (_, boat, _, _) = summon_wait(b, &a, "oak_boat", [2.5, 64.0, 0.5], "{}").await;
    // 3.0 blocks from the boat: outside `AbstractBoat`'s auto-mount box
    // (half-width + 0.2 inflate, `AbstractBoat.java:278-296`) — an adjacent
    // mooshroom would already be riding before `/ride` (stock run 1:
    // `commands.ride.already_riding`).
    let (_, mush, _, _) = summon_wait(b, &a, "mooshroom", [5.5, 64.0, 0.5], "{NoAI:1b}").await;
    steps(b, 2).await;
    cmd(
        b,
        &a,
        "ride @e[type=minecraft:mooshroom,limit=1] mount @e[type=minecraft:oak_boat,limit=1]",
        "commands.ride.mount.success",
    )
    .await;
    // PRECONDITION: the mooshroom rides the boat.
    await_event(b, &a, m, 6, "SetPassengers(boat -> [mooshroom])", |ev| {
        passengers(ev)
            .iter()
            .any(|(vehicle, list)| *vehicle == boat && list == &vec![mush])
    })
    .await;
    // Move the operator within the ~3.0 interact gate of the boat-mounted
    // mooshroom (nearest box point ~2.1 blocks from [5.0, 64, 0.5]) while
    // staying OUTSIDE the boat's auto-mount box (x > 3.45 = half-width +
    // 0.2 inflate; `AbstractBoat.java:278-296` — `getMaxPassengers()` is 2
    // and the player fits `hasEnoughSpaceFor`, `:683-685,831-833`, so a
    // player inside that box would be auto-mounted as the second passenger
    // and pollute the exact `[cow]` list assertion below).
    place(b, &a, "ConvShearOp", [5.0, 64.0, 0.5]).await;
    steps(b, 1).await;
    inventory(b, &a, "ConvShearOp", &[(0, "shears", 1)]).await;
    // Position reference: the BOAT, not the mooshroom. Once mounted, the
    // mooshroom's own `ServerEntity` sends rotation-only packets for a
    // passenger (`ServerEntity.sendChanges` :151-160 — the client derives
    // the rider position from the vehicle), so the harness client's
    // mooshroom position stays STALE at the summon spot (stock run 3:
    // mooshroom read [5.5, 64.0, 0.5] while the cow was correctly added at
    // [2.5, 64.1875, 0.5] — the boat seat). The cow is added at the
    // mooshroom's server position ON the boat (`copyPosition`,
    // ConversionType.java:24): boat position + seat offset.
    let boat_pos = {
        let st = a.st();
        st.entities
            .get(&boat)
            .map(|e| e.pos)
            .expect("the boat is in the client state")
    };

    let m_shear = a.mark();
    poke(b, &a, mush).await;
    steps(b, 4).await;
    let all = a.events_since(m_shear);
    let cow_kind = vanilla::entity_type("cow");
    let cows = added(&all, cow_kind);
    assert!(
        !cows.is_empty(),
        "vanilla: the shear converts the mooshroom to a COW \
         (MushroomCow.shear :179-192)\n{}",
        fmt_events(&all)
    );
    let (_, cow, cpos, _) = cows[0];
    let dx = cpos[0] - boat_pos[0];
    let dy = cpos[1] - boat_pos[1];
    let dz = cpos[2] - boat_pos[2];
    assert!(
        dx * dx < 0.01 && dz * dz < 0.01 && (-0.1..0.5).contains(&dy),
        "vanilla: `copyPosition` is exact (ConversionType.java:24) — the cow \
         is added at the mooshroom's position on the boat (the boat is the \
         constant; x/z match the boat, y = the seat offset); cow at \
         {cpos:?}, boat at {boat_pos:?}\n{}",
        fmt_events(&all)
    );
    assert!(
        removed_at(&all, mush).is_some(),
        "vanilla: SINGLE conversions discard the source (Mob.java:1357-1359)"
    );
    assert!(
        count_particles(&all, "explosion") >= 1,
        "vanilla: `shear` sends the EXPLOSION particle at the mooshroom \
         (MushroomCow.java:181) — positive proof the shear path ran\n{}",
        fmt_events(&all)
    );
    // The vehicle takeover (:42-47): the boat's passenger list flips.
    await_event(b, &a, m_shear, 10, "SetPassengers(boat -> [cow])", |ev| {
        passengers(ev)
            .iter()
            .any(|(vehicle, list)| *vehicle == boat && list == &vec![cow])
    })
    .await;
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// S7 — SINGLE leash copy (:73-76)
// ---------------------------------------------------------------------------

/// VANILLA: `SINGLE.convert` `ConversionType.java:73-76`: `leashHolder =
/// from.getLeashHolder(); if (leashHolder != null) to.setLeashedTo(leashHolder,
/// true)`. The leash state is wire-visible through
/// `ClientboundSetEntityLinkPacket` (id 0x66 — `writeInt(source)`,
/// `writeInt(dest)`, 0 = unlink — `ClientboundSetEntityLinkPacket.java:16-25`):
/// `Leashable.setLeashedTo(holder, synch=true)` broadcasts it to tracking
/// players (`Leashable.java:337-344`), and the pairing of a leashed entity
/// carries it too (`ServerEntity.java:381-387`). (The direct
/// `sendToTrackingPlayers` inside `convert()` is lost — the target is not
/// tracked yet — the PAIRING packet is the observable.) Leash stability: the
/// holder sits 4.0 blocks away — inside `leashSnapDistance` 12 (no break,
/// `Leashable.java:175-177,197-199`) and inside `leashElasticDistance` 6.0
/// minus both bounding-box widths (~4.5 — no elastic pull, `:178-180,201-203`),
/// so a NoAI pig does not move and the geometry stays exact.
/// The pre-state: the lead is used on the pig through the interact packet
/// (`Entity.interact` `Entity.java:2539-2554` — main-hand LEAD +
/// `canHaveALeashAttachedTo` (`Leashable.java:56-59`: <= 12 blocks,
/// `canBeLeashed`) -> `setLeashedTo(player, true)`; the interact itself is
/// range-gated at 3.0 of the target box,
/// `ServerGamePacketListenerImpl.java:2126-2137`, hence the player starts 2.5
/// blocks away and is MOVED to 6.5 after leashing — outside the bolt's +/-3
/// scan box (`LightningBolt.java:139-145`) so the bolt does not also strike
/// the holder).
/// PATH: `/summon pig {NoAI:1b}` at (2.5, 64, 0.5); lead in the hotbar; poke;
/// move the operator to (6.5, 64, 0.5); `/summon lightning_bolt` at the pig on
/// NORMAL.
/// EXPECT: SetEntityLink(pig -> player) after the poke; after the bolt the
/// ZOMBIFIED_PIGLIN appears at the pig's exact position, the pig is removed,
/// and the piglin's pairing carries SetEntityLink(piglin -> player).
/// WHY: the link packet is the only wire surface of the leash; the piglin's
/// pairing is deterministic (the leash was set before `addFreshEntity`).
/// DETECTS: the leash dropped on conversion, the target not re-leashed, wrong
/// link packet fields, the source not discarded.
/// LIMITS: SmolMC does not implement lead use (the SetEntityLink precondition
/// never arrives — ENT-edge_conv-07 setup mask); the piglin's inherited leash
/// physics after conversion are not observed beyond the pairing packet; the
/// unlink packet (if any) on the pig's removal is not asserted.
async fn sc_leashed_pig_keeps_its_leash_through_conversion(b: &Backend) {
    let a = rig(b, "ConvLeadOp", [5.0, 64.0, 0.5]).await;
    set_difficulty(b, &a, "normal", 2).await;
    inventory(b, &a, "ConvLeadOp", &[(0, "lead", 1)]).await;
    let m = a.mark();
    let (_, pig, ppos, _) = summon_wait(b, &a, "pig", [2.5, 64.0, 0.5], "{NoAI:1b}").await;
    steps(b, 2).await;
    let player_id = a.st().entity;
    poke(b, &a, pig).await;
    // PRECONDITION: the lead tied — SetEntityLink(pig -> player).
    await_event(b, &a, m, 6, "SetEntityLink(pig -> player)", |ev| {
        entity_links(ev)
            .iter()
            .any(|(_, source, dest)| *source == pig && *dest == player_id)
    })
    .await;
    // Move the holder outside the bolt's scan box (still <= 4.5 leash distance:
    // no elastic pull, no break).
    place(b, &a, "ConvLeadOp", [6.5, 64.0, 0.5]).await;
    steps(b, 2).await;

    let m2 = a.mark();
    let (t_bolt, bolt, _, _) = summon_wait(b, &a, "lightning_bolt", [2.5, 64.0, 0.5], "{}").await;
    b.tick(2).await;

    let zp_kind = vanilla::entity_type("zombified_piglin");
    let (t_zp, zp, zpos) =
        await_converted(b, &a, m2, zp_kind, bolt, "the ZOMBIFIED_PIGLIN AddEntity").await;
    assert!(
        (t_bolt..=t_bolt + 3).contains(&t_zp),
        "vanilla: the bolt's first scan converts; observed t_zp-t_bolt = {}",
        t_zp as i64 - t_bolt as i64
    );
    let dx = zpos[0] - ppos[0];
    let dy = zpos[1] - ppos[1];
    let dz = zpos[2] - ppos[2];
    assert!(
        dx * dx + dy * dy + dz * dz < 0.0025,
        "vanilla: `copyPosition` is exact (ConversionType.java:24); piglin at \
         {zpos:?}, pig at {ppos:?}"
    );
    let all = a.events_since(m2);
    assert!(
        removed_at(&all, pig).is_some(),
        "vanilla: SINGLE conversions discard the source (Mob.java:1357-1359)"
    );
    assert!(
        entity_links(&all)
            .iter()
            .any(|(_, source, dest)| *source == zp && *dest == player_id),
        "vanilla: `SINGLE.convert` :73-76 `to.setLeashedTo(leashHolder, true)` \
         runs before addFreshEntity — the piglin's pairing carries \
         SetEntityLink(piglin -> player) (ServerEntity.java:381-387); links in \
         window: {:?}\n{}",
        entity_links(&all),
        fmt_events(&all)
    );
    a.assert_healthy();
}

dual! {
    pig_flag_battery_copies_the_convert_common_state / stock_pig_flag_battery_copies_the_convert_common_state => sc_pig_flag_battery();
    baby_villager_becomes_witch_losing_baby_and_equipment / stock_baby_villager_becomes_witch_losing_baby_and_equipment => sc_baby_villager_becomes_witch_losing_baby_and_equipment();
    zombie_pool_conversion_copies_equipment_effects_and_team / stock_zombie_pool_conversion_copies_equipment_effects_and_team => sc_zombie_pool_conversion_copies_equipment_effects_and_team();
    slime_split_copies_name_and_effects / stock_slime_split_copies_name_and_effects => sc_slime_split_copies_name_and_effects();
    pig_passenger_reboards_onto_the_converted_mob / stock_pig_passenger_reboards_onto_the_converted_mob => sc_pig_passenger_reboards_onto_the_converted_mob();
    mooshroom_in_boat_takes_over_vehicle_on_shear_conversion / stock_mooshroom_in_boat_takes_over_vehicle_on_shear_conversion => sc_mooshroom_in_boat_takes_over_vehicle_on_shear_conversion();
    leashed_pig_keeps_its_leash_through_conversion / stock_leashed_pig_keeps_its_leash_through_conversion => sc_leashed_pig_keeps_its_leash_through_conversion();
}
