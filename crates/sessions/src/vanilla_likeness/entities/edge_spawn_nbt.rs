//! `/summon` NBT tags as they reach the wire: shared entity flags, NoAI,
//! Silent, Invulnerable, Health and attributes, equipment and drop chances,
//! Age / IsBaby / AgeLocked, and the variant tags of every variant-carrying
//! animal (Awaiting validation).
//!
//! Entity data indices (`SynchedEntityData.defineId` order per class):
//! `Entity` 0 shared flags, 1 air, 2 custom name, 3 name visible, 4 silent,
//! 5 no gravity, 6 pose, 7 frozen ticks; `LivingEntity` 8-14 (9 health);
//! `Mob` 15 flags (bit 0 NO_AI); `AgeableMob` 16 baby, 17 age locked;
//! `Zombie` 16 baby. Pairing sends only non-default values
//! (`SynchedEntityData.getNonDefaultValues` in
//! `server/level/ServerEntity.java` `sendPairingData`).
use super::edge_spawn_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{MetaValue, out};

fn byte(v: Option<MetaValue>) -> Option<i8> {
    match v {
        Some(MetaValue::Byte(b)) => Some(b),
        _ => None,
    }
}

/// VANILLA: `world/entity/Entity.java` `load` (2356-2360):
///   `setCustomName(CustomName)`, `setCustomNameVisible`, `setSilent`,
///   `setNoGravity`, `setGlowingTag` (shared flag `FLAG_GLOWING` = 6 →
///   bit 0x40 of data 0); `Mob.readAdditionalSaveData` `setNoAi(NoAI)` →
///   `DATA_MOB_FLAGS_ID` (15) bit `MOB_FLAG_NO_AI` = 1.
/// EXPECT: pairing data of the tagged cow: 0 = 0x40, 2 = Some("Bessie"),
///   3 = true, 4 = true, 5 = true, 15 = 0x01. A cow summoned with `{}`
///   pairs none of the indices 0, 2, 3, 4, 5, 15 (all at their defaults).
/// DETECTS: NBT tags ignored on /summon, wrong indices or serializers,
///   defaults sent as if set.
async fn entity_flag_tags_reach_pairing_data(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let tagged = summon(
        b,
        &c,
        "cow",
        [2.5, 64.0, 4.5],
        "{CustomName:\"Bessie\",CustomNameVisible:1b,Silent:1b,NoGravity:1b,Glowing:1b,NoAI:1b}",
    )
    .await;
    let plain = summon(b, &c, "cow", [6.5, 64.0, 4.5], "{}").await;
    b.quiet().await;
    let ev = c.events_since(0);
    let t = tagged.id;
    let name = match pairing_value(&ev, t, 2) {
        Some(MetaValue::OptText(Some(text))) => Some(flat(&text.0)),
        _ => None,
    };
    let got = (
        byte(pairing_value(&ev, t, 0)),
        name,
        pairing_value(&ev, t, 3),
        pairing_value(&ev, t, 4),
        pairing_value(&ev, t, 5),
        byte(pairing_value(&ev, t, 15)),
    );
    assert_eq!(
        got,
        (
            Some(0x40),
            Some("Bessie".to_string()),
            Some(MetaValue::Bool(true)),
            Some(MetaValue::Bool(true)),
            Some(MetaValue::Bool(true)),
            Some(0x01)
        ),
        "tagged cow pairing (flags, name, name visible, silent, no gravity, mob flags); all data {:?}",
        pairing_data(&ev, t)
    );
    let defaults: Vec<u8> = pairing_data(&ev, plain.id)
        .into_iter()
        .map(|(k, _)| k)
        .filter(|k| [0u8, 2, 3, 4, 5, 15].contains(k))
        .collect();
    assert!(
        defaults.is_empty(),
        "a cow summoned with {{}} pairs none of 0/2/3/4/5/15 (defaults); got indices {defaults:?}"
    );
    c.assert_healthy();
}

/// VANILLA: `LivingEntity.hurtServer` → `playHurtSound` →
///   `Mob.makeSound` → `Entity.playSound(sound, volume, pitch)`, which
///   plays only `if (!this.isSilent())`; `DamageEvent` is broadcast
///   (`ServerLevel.broadcastDamageEvent`) regardless of Silent.
///   `Zombie.getHurtSound` = `entity.zombie.hurt`.
/// EXPECT: a survival punch on a plain NoAI zombie sends its DamageEvent and
///   one `entity.zombie.hurt`; on a `Silent:1b` zombie the DamageEvent but
///   no hurt sound.
/// DETECTS: Silent ignored, or Silent suppressing the hit itself.
async fn silent_mob_takes_the_hit_without_a_hurt_sound(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let loud = summon(b, &c, "zombie", [2.5, 64.0, 2.5], "{NoAI:1b}").await;
    let quiet = summon(b, &c, "zombie", [-1.5, 64.0, 2.5], "{NoAI:1b,Silent:1b}").await;
    let mut rows = Vec::new();
    for (s, want) in [(&loud, 1usize), (&quiet, 0usize)] {
        b.tick(10).await;
        let m = c.mark();
        c.send_all(vec![out::attack(s.id), out::client_tick_end()]);
        b.quiet().await;
        b.tick(3).await;
        let ev = c.events_since(m);
        rows.push((
            s.id,
            damage_ticks(&ev, s.id).len(),
            sound_count(&ev, "entity.zombie.hurt"),
            want,
            fmt_events(&ev),
        ));
    }
    for (id, hits, sounds, want, ev) in &rows {
        assert!(
            *hits == 1 && sounds == want,
            "zombie #{id}: vanilla 1 DamageEvent and {want} entity.zombie.hurt; got {hits} / {sounds}\n{ev}"
        );
    }
    c.assert_healthy();
}

/// VANILLA: `Entity.load` `Invulnerable` → `permanentlyInvulnerable`;
///   `Entity.isInvulnerableToBase`: invulnerable unless the source
///   `BYPASSES_INVULNERABILITY` or `isCreativePlayer()`
///   (`DamageSource.isCreativePlayer`: player with `instabuild`).
///   `LivingEntity.hurtServer` returns false first. `/kill` uses
///   `genericKill` (`data/minecraft/tags/damage_type/bypasses_invulnerability.json`
///   lists `generic_kill`) → `die` → EntityEvent 3.
///   `AbstractCow.createAttributes` max health 10, armour 0; a fully
///   charged fist deals 1.
/// EXPECT: survival punch → no DamageEvent, no health update; creative
///   punch → DamageEvent and health 9.0; `/kill` → `kill.success.single`
///   and EntityEvent 3.
/// DETECTS: Invulnerable ignored, creative players blocked by it, /kill
///   blocked by it.
async fn invulnerable_mob_rejects_survival_hits_only(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let cow = summon(b, &c, "cow", [2.5, 64.0, 2.5], "{NoAI:1b,Invulnerable:1b}").await;
    b.tick(10).await;
    let m = c.mark();
    c.send_all(vec![out::attack(cow.id), out::client_tick_end()]);
    b.quiet().await;
    b.tick(3).await;
    let ev = c.events_since(m);
    assert!(
        damage_ticks(&ev, cow.id).is_empty() && data_values(&ev, cow.id, 9).is_empty(),
        "survival punch on an Invulnerable cow: no DamageEvent, no health change\n{}",
        fmt_events(&ev)
    );
    match b {
        Backend::Stock(s) => s.gamemode("creative", OP).await,
        Backend::SmolMc(s) => s.fixture_game_mode(&c, 1).await,
    }
    b.tick(10).await;
    let m = c.mark();
    c.send_all(vec![out::attack(cow.id), out::client_tick_end()]);
    b.quiet().await;
    b.tick(3).await;
    let ev = c.events_since(m);
    let health: Vec<MetaValue> = data_values(&ev, cow.id, 9)
        .into_iter()
        .map(|v| v.1)
        .collect();
    assert!(
        damage_ticks(&ev, cow.id).len() == 1 && health == vec![MetaValue::Float(9.0)],
        "creative punch bypasses Invulnerable: one DamageEvent, health 9.0; got health {health:?}\n{}",
        fmt_events(&ev)
    );
    let m = c.mark();
    ok(
        b,
        &c,
        "kill @e[type=minecraft:cow]",
        "commands.kill.success.single",
    )
    .await;
    b.tick(1).await;
    let ev = c.events_since(m);
    assert!(
        entity_events(&ev, cow.id).iter().any(|(_, e)| *e == 3),
        "/kill bypasses Invulnerable: EntityEvent 3\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `LivingEntity.aiStep`: `travel` runs only
///   `if (canSimulateMovement() && isEffectiveAi())`; `Mob.isEffectiveAi`
///   is false with NoAI, so gravity never moves the mob.
/// EXPECT: a NoAI cow summoned 3.5 blocks above the grass is still exactly
///   at (2.5, 67.5, 4.5) after 40 ticks (every relative move and position
///   sync included); a cow summoned with `{}` at
///   the same height reaches the grass (y 64.0).
/// DETECTS: NoAI mobs falling or being nudged.
async fn noai_mob_never_moves(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let still = summon(b, &c, "cow", [2.5, 67.5, 4.5], "{NoAI:1b}").await;
    let falls = summon(b, &c, "cow", [6.5, 67.5, 4.5], "{}").await;
    let m = c.mark();
    b.tick(40).await;
    let ev = c.events_since(m);
    let syncs: Vec<[f64; 3]> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            crate::vanilla_likeness::harness::packets::Cb::EntityPositionSync {
                id, pos, ..
            }
            | crate::vanilla_likeness::harness::packets::Cb::TeleportEntity { id, pos, .. }
                if id == still.id =>
            {
                Some(pos)
            }
            _ => None,
        })
        .collect();
    let (p_still, y_falls) = {
        let st = c.st();
        (
            st.entities.get(&still.id).map(|e| e.pos),
            st.entities.get(&falls.id).map(|e| e.pos[1]),
        )
    };
    assert!(
        p_still == Some([2.5, 67.5, 4.5]) && syncs.iter().all(|p| *p == [2.5, 67.5, 4.5]),
        "NoAI cow stays exactly at (2.5, 67.5, 4.5): tracked {p_still:?}, position syncs {syncs:?}"
    );
    assert!(
        y_falls.is_some_and(|y| (y - 64.0).abs() < 1e-3),
        "PRECONDITION: the AI cow falls to the grass (y 64.0); y={y_falls:?}"
    );
    c.assert_healthy();
}

/// VANILLA: `LivingEntity.readAdditionalSaveData`: `attributes` applied
///   first (`AttributeMap.apply`, `AttributeInstance.Packed` fields `id`,
///   `base`), then `setHealth(Health or getMaxHealth())`;
///   `LivingEntity.setHealth` clamps to [0, max health]. `Attributes`
///   `max_health`, `movement_speed` and `scale` are syncable, so pairing's
///   UpdateAttributes carries their base values. Cow max health 10
///   (`AbstractCow.createAttributes`).
/// EXPECT (health index 9 / UpdateAttributes base):
///   Health 5 → 5.0; Health 10.5 → 10.0 (clamped); max_health 40 and
///   Health 30 → 30.0 and max_health 40.0; max_health 40 alone → 40.0;
///   movement_speed 0.5 and scale 2.0 → those bases.
/// DETECTS: Health ignored or unclamped, attributes applied after health,
///   attribute tags ignored.
async fn health_and_attribute_tags(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let rows: [(&str, f32, &[(&str, f64)]); 5] = [
        ("{NoAI:1b,Health:5.0f}", 5.0, &[]),
        ("{NoAI:1b,Health:10.5f}", 10.0, &[]),
        (
            "{NoAI:1b,Health:30.0f,attributes:[{id:\"minecraft:max_health\",base:40.0d}]}",
            30.0,
            &[("max_health", 40.0)],
        ),
        (
            "{NoAI:1b,attributes:[{id:\"minecraft:max_health\",base:40.0d}]}",
            40.0,
            &[("max_health", 40.0)],
        ),
        (
            "{NoAI:1b,attributes:[{id:\"minecraft:movement_speed\",base:0.5d},{id:\"minecraft:scale\",base:2.0d}]}",
            10.0,
            &[("movement_speed", 0.5), ("scale", 2.0)],
        ),
    ];
    let mut wrong = Vec::new();
    for (i, (nbt, health, attrs)) in rows.iter().enumerate() {
        let s = summon(b, &c, "cow", [-6.5 + 4.0 * i as f64, 64.0, 6.5], nbt).await;
        b.quiet().await;
        let ev = c.events_since(0);
        let h = pairing_value(&ev, s.id, 9);
        if h != Some(MetaValue::Float(*health)) {
            wrong.push(format!("{nbt}: health {health}; got {h:?}"));
        }
        let snaps = pairing_attributes(&ev, s.id);
        for (name, base) in attrs.iter() {
            let got = attribute(&snaps, name).map(|a| a.base);
            if got != Some(*base) {
                wrong.push(format!("{nbt}: {name} base {base}; got {got:?}"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "health / attribute rows:\n{}",
        wrong.join("\n")
    );
    c.assert_healthy();
}

/// VANILLA: `LivingEntity.readAdditionalSaveData` `equipment`
///   (`EntityEquipment.CODEC`: map of `EquipmentSlot` serialized name to
///   `ItemStack.CODEC` {id, count}); `ServerEntity.sendPairingData` sends
///   `ClientboundSetEquipmentPacket` with every non-empty slot, keyed by
///   `EquipmentSlot.ordinal()` (MAINHAND 0, OFFHAND 1, FEET 2, HEAD 5).
/// EXPECT: SetEquipment for the zombie = {0 iron_sword, 1 shield,
///   2 iron_boots, 5 iron_helmet}.
/// DETECTS: equipment tags ignored, wrong slot numbering.
async fn equipment_tag_pairs_set_equipment(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let z = summon(
        b,
        &c,
        "zombie",
        [2.5, 64.0, 4.5],
        "{NoAI:1b,equipment:{mainhand:{id:\"minecraft:iron_sword\",count:1},offhand:{id:\"minecraft:shield\",count:1},feet:{id:\"minecraft:iron_boots\",count:1},head:{id:\"minecraft:iron_helmet\",count:1}}}",
    )
    .await;
    b.quiet().await;
    let eq = equipment(&c.events_since(0), z.id);
    assert_eq!(
        eq,
        vec![
            (0, "iron_sword".to_string()),
            (1, "shield".to_string()),
            (2, "iron_boots".to_string()),
            (5, "iron_helmet".to_string())
        ],
        "zombie pairing SetEquipment"
    );
    c.assert_healthy();
}

/// VANILLA: `Mob.dropCustomDeathLoot` (969-1000): per slot with chance
///   != 0, the item drops only if `(killedByPlayer || preserve) &&
///   random.nextFloat() < chance`, where `preserve =
///   DropChances.isPreserved` (chance > 1.0); a preserved item keeps its
///   damage. `killedByPlayer` is `lastHurtByPlayerMemoryTime > 0`
///   (`LivingEntity.dropAllDeathLoot`), never set by `/kill`
///   (`genericKill`, no entity). The item entity spawns at the mob's
///   position (`Entity.spawnAtLocation` → `new ItemEntity(x, y + 0, z)`).
/// EXPECT: `/kill` of three NoAI zombies holding an iron sword with
///   `drop_chances` mainhand 2.0 / 1.0 / default 0.085 → exactly one
///   iron_sword item entity, at the 2.0 zombie's position (2.5, 64.0, 4.5),
///   undamaged; `kill.success.multiple` [3].
/// DETECTS: equipment dropping on non-player kills, preserved drops lost or
///   damaged, drop_chances ignored.
async fn drop_chances_under_kill_command(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let sword = "equipment:{mainhand:{id:\"minecraft:iron_sword\",count:1}}";
    for (x, chances) in [
        (2.5, ",drop_chances:{mainhand:2.0f}"),
        (8.5, ",drop_chances:{mainhand:1.0f}"),
        (14.5, ""),
    ] {
        summon(
            b,
            &c,
            "zombie",
            [x, 64.0, 4.5],
            &format!("{{NoAI:1b,{sword}{chances}}}"),
        )
        .await;
    }
    let m = c.mark();
    let (t, _) = ok(
        b,
        &c,
        "kill @e[type=minecraft:zombie]",
        "commands.kill.success.multiple",
    )
    .await;
    assert_eq!(
        args_of(&t).iter().map(flat).collect::<Vec<_>>(),
        vec!["3"],
        "kill count"
    );
    b.tick(2).await;
    let ev = c.events_since(m);
    let swords: Vec<_> = dropped_items(&ev)
        .into_iter()
        .filter(|(_, _, s)| s.name() == "iron_sword")
        .map(|(_, p, s)| (p, s.damage()))
        .collect();
    assert_eq!(
        swords,
        vec![([2.5, 64.0, 4.5], None)],
        "only the preserved (chance 2.0) sword drops under /kill, undamaged\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: as above with a player kill: `lastHurtByPlayerMemoryTime` is
///   set by the player's hit, so `killedByPlayer` holds; chance 1.0 passes
///   `random.nextFloat() < 1.0` for every seed, chance 0.0 is skipped
///   (`dropChance != 0.0F`). A non-preserved damageable item gets
///   `setDamageValue(max - nextInt(1 + nextInt(max(max - 3, 1))))`: for
///   the iron sword (max 250) damage in [4, 250]. Zombie armour 2 turns a
///   1.0 fist hit into 0.94 (`CombatRules.getDamageAfterAbsorb`), so the
///   zombies start at Health 0.5.
/// EXPECT: punching the chance-1.0 zombie drops one iron_sword at its
///   position with damage in [4, 250]; the chance-0.0 zombie drops none.
/// DETECTS: player kills ignoring drop_chances, missing durability roll.
async fn drop_chances_under_player_kill(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let sword = "equipment:{mainhand:{id:\"minecraft:iron_sword\",count:1}}";
    let one = summon(
        b,
        &c,
        "zombie",
        [2.5, 64.0, 2.5],
        &format!("{{NoAI:1b,Health:0.5f,{sword},drop_chances:{{mainhand:1.0f}}}}"),
    )
    .await;
    let zero = summon(
        b,
        &c,
        "zombie",
        [-1.5, 64.0, 2.5],
        &format!("{{NoAI:1b,Health:0.5f,{sword},drop_chances:{{mainhand:0.0f}}}}"),
    )
    .await;
    let mut got = Vec::new();
    for s in [&one, &zero] {
        b.tick(10).await;
        let m = c.mark();
        c.send_all(vec![out::attack(s.id), out::client_tick_end()]);
        b.quiet().await;
        b.tick(3).await;
        let ev = c.events_since(m);
        assert!(
            entity_events(&ev, s.id).iter().any(|(_, e)| *e == 3),
            "PRECONDITION: the 0.5-health zombie #{} dies to one punch\n{}",
            s.id,
            fmt_events(&ev)
        );
        got.push(
            dropped_items(&ev)
                .into_iter()
                .filter(|(_, _, st)| st.name() == "iron_sword")
                .map(|(_, p, st)| (p, st.damage()))
                .collect::<Vec<_>>(),
        );
    }
    assert!(
        got[0].len() == 1
            && got[0][0].0 == [2.5, 64.0, 2.5]
            && got[0][0].1.is_some_and(|d| (4..=250).contains(&d)),
        "chance 1.0, killed by player: one iron_sword at (2.5, 64.0, 2.5) with damage in [4, 250]; got {:?}",
        got[0]
    );
    assert!(
        got[1].is_empty(),
        "chance 0.0: no sword even when killed by a player; got {:?}",
        got[1]
    );
    c.assert_healthy();
}

/// VANILLA: `AgeableMob.readAdditionalSaveData` `setAge(Age)` (baby flag 16
///   = age < 0) and `setAgeLocked(AgeLocked)` (17); `AgeableMob.aiStep`
///   (runs without AI) ages a baby by +1 per tick unless locked
///   (`canAgeUp`), flipping 16 to false when the age reaches 0; the change
///   made in the first entity tick after the summon is sent by the next
///   `ChunkMap.tick` pass (`ServerEntity.sendChanges`; `ServerLevel.tick`
///   runs chunkSource before entities), i.e. 2 ticks after the AddEntity
///   on a running server. TRAP: a frozen stock server still runs that
///   chunk pass between `tick step`s without advancing game time, so the
///   witness stamps it +1; the bound is therefore [1, 2]. `Zombie`
///   `IsBaby` → `setBaby` (16) adds the transient `minecraft:baby`
///   movement_speed modifier (0.5, ADD_MULTIPLIED_BASE = 1).
/// EXPECT rows: Age -24000 → 16 true, stays 20 ticks; Age 0 and Age 6000 →
///   16 absent; Age -1 → 16 true, then false 1 to 2 ticks after
///   AddEntity; Age -1 + AgeLocked → 16 true and 17 true, no false in 20
///   ticks; zombie IsBaby 1b → 16 true and the baby modifier; IsBaby 0b →
///   neither.
/// DETECTS: Age/IsBaby ignored, ageing without the lock check, wrong
///   timing, missing baby speed modifier.
async fn age_and_baby_tags(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let rows: [(&str, &str); 7] = [
        ("cow", "{NoAI:1b,Age:-24000}"),
        ("cow", "{NoAI:1b,Age:0}"),
        ("cow", "{NoAI:1b,Age:6000}"),
        ("cow", "{NoAI:1b,Age:-1}"),
        ("cow", "{NoAI:1b,Age:-1,AgeLocked:1b}"),
        ("zombie", "{NoAI:1b,IsBaby:1b}"),
        ("zombie", "{NoAI:1b,IsBaby:0b}"),
    ];
    let mut ids = Vec::new();
    for (i, (kind, nbt)) in rows.iter().enumerate() {
        let s = summon(b, &c, kind, [-10.5 + 3.0 * i as f64, 64.0, 6.5], nbt).await;
        ids.push((s.id, s.tick));
    }
    b.tick(20).await;
    let ev = c.events_since(0);
    let baby = |i: usize| pairing_value(&ev, ids[i].0, 16);
    let later = |i: usize| -> Vec<(u64, MetaValue)> {
        data_values(&ev, ids[i].0, 16).into_iter().skip(1).collect()
    };
    let mut wrong = Vec::new();
    let t = Some(MetaValue::Bool(true));
    let flipped = |i: usize| later(i).iter().any(|(_, v)| *v == MetaValue::Bool(false));
    if baby(0) != t || flipped(0) {
        wrong.push(format!(
            "Age -24000: baby true, unchanged; got {:?} then {:?}",
            baby(0),
            later(0)
        ));
    }
    for i in [1, 2] {
        if !data_values(&ev, ids[i].0, 16).is_empty() {
            wrong.push(format!(
                "{}: no baby data (adult = default); got {:?}",
                rows[i].1,
                data_values(&ev, ids[i].0, 16)
            ));
        }
    }
    let grown: Vec<u64> = later(3)
        .into_iter()
        .filter(|(_, v)| *v == MetaValue::Bool(false))
        .map(|(tick, _)| tick - ids[3].1)
        .collect();
    if baby(3) != t || grown.len() != 1 || !(1..=2).contains(&grown[0]) {
        wrong.push(format!(
            "Age -1: baby true then one false 1-2 ticks after AddEntity; got {:?}, false after {grown:?}",
            baby(3)
        ));
    }
    if baby(4) != t || pairing_value(&ev, ids[4].0, 17) != t || flipped(4) {
        wrong.push(format!(
            "Age -1 AgeLocked: baby and locked true, never grows; got {:?} / {:?} then {:?}",
            baby(4),
            pairing_value(&ev, ids[4].0, 17),
            later(4)
        ));
    }
    let baby_mod = |i: usize| {
        attribute(&pairing_attributes(&ev, ids[i].0), "movement_speed").map(|a| {
            a.modifiers
                .iter()
                .any(|(id, amount, op)| id == "minecraft:baby" && *amount == 0.5 && *op == 1)
        })
    };
    if baby(5) != t || baby_mod(5) != Some(true) {
        wrong.push(format!(
            "zombie IsBaby 1b: baby true and minecraft:baby speed modifier; got {:?} / {:?}",
            baby(5),
            baby_mod(5)
        ));
    }
    if baby(6).is_some() || baby_mod(6) != Some(false) {
        wrong.push(format!(
            "zombie IsBaby 0b: no baby data, no baby modifier; got {:?} / {:?}",
            baby(6),
            baby_mod(6)
        ));
    }
    assert!(wrong.is_empty(), "age rows:\n{}", wrong.join("\n"));
    c.assert_healthy();
}

/// VANILLA: `Sheep.readAdditionalSaveData` `Color` (`DyeColor.LEGACY_ID_CODEC`)
///   → `setColor`: `DATA_WOOL_ID` (18, byte) = (wool & 0xF0) | (id & 0x0F);
///   the data default is 0 (white), which pairing omits.
/// EXPECT: Color 0 → index 18 absent; Color 1..15 → byte = id.
/// DETECTS: colours ignored or shifted, default colour sent.
async fn sheep_color_tag_all_sixteen(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let mut wrong = Vec::new();
    for i in 0..16i8 {
        let s = summon(
            b,
            &c,
            "sheep",
            [-15.5 + 2.0 * f64::from(i), 64.0, 8.5],
            &format!("{{NoAI:1b,Color:{i}b}}"),
        )
        .await;
        b.quiet().await;
        let got = pairing_value(&c.events_since(0), s.id, 18);
        let want = (i != 0).then_some(MetaValue::Byte(i));
        if got != want {
            wrong.push(format!("Color {i}: {want:?}; got {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "sheep colours:\n{}", wrong.join("\n"));
    c.assert_healthy();
}

/// VANILLA: `world/entity/variant/VariantUtils.readVariant(input, registry)`
///   (tag `variant`, a registry key) in `Cow`, `Pig`, `Chicken`, `Frog`,
///   `Wolf`, `Cat` `readAdditionalSaveData`; the entity data serializer
///   (`EntityDataSerializers.*_VARIANT`) writes the holder's network id in
///   the registry synchronised during configuration. Data defaults
///   (`defineSynchedData`): cow/pig/chicken/frog temperate, wolf pale, cat
///   black — omitted from pairing. Indices: cow 18, pig 19 (after boost
///   time), chicken 18, frog 18, wolf 23 (Tamable 18-19, interested,
///   collar, anger), cat 20 (Tamable 18-19). Entries:
///   `unz/data/minecraft/<type>_variant/*.json`.
/// EXPECT: per type and variant: default → index absent; other → Holder(id
///   of `minecraft:<variant>` in the synchronised `minecraft:<type>_variant`
///   registry).
/// DETECTS: variant tags ignored, ids from a different ordering than the
///   synchronised registry, defaults sent.
async fn registry_variant_tags(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let table: [(&str, u8, &str, &[&str]); 6] = [
        ("cow", 18, "temperate", &["temperate", "warm", "cold"]),
        ("pig", 19, "temperate", &["temperate", "warm", "cold"]),
        ("chicken", 18, "temperate", &["temperate", "warm", "cold"]),
        ("frog", 18, "temperate", &["temperate", "warm", "cold"]),
        (
            "wolf",
            23,
            "pale",
            &[
                "pale", "spotted", "snowy", "black", "ashen", "rusty", "woods", "chestnut",
                "striped",
            ],
        ),
        (
            "cat",
            20,
            "black",
            &[
                "tabby",
                "black",
                "red",
                "siamese",
                "british_shorthair",
                "calico",
                "persian",
                "ragdoll",
                "white",
                "jellie",
                "all_black",
            ],
        ),
    ];
    let mut wrong = Vec::new();
    for (row, (kind, index, default, variants)) in table.iter().enumerate() {
        for (i, v) in variants.iter().enumerate() {
            let pos = [-12.5 + 2.0 * i as f64, 64.0, 6.5 + 3.0 * row as f64];
            let s = summon(
                b,
                &c,
                kind,
                pos,
                &format!("{{NoAI:1b,variant:\"minecraft:{v}\"}}"),
            )
            .await;
            b.quiet().await;
            let got = pairing_value(&c.events_since(0), s.id, *index);
            let want = if v == default {
                None
            } else {
                let reg = format!("minecraft:{kind}_variant");
                let id = c
                    .st()
                    .registry_index(&reg, &format!("minecraft:{v}"))
                    .unwrap_or_else(|| panic!("{reg} lacks minecraft:{v} in configuration"));
                Some(MetaValue::Holder(id))
            };
            if got != want {
                wrong.push(format!("{kind} {v}: index {index} {want:?}; got {got:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "registry variants:\n{}", wrong.join("\n"));
    c.assert_healthy();
}

/// VANILLA (`readAdditionalSaveData` and `Variant` enums of each class):
///   rabbit `RabbitType` (`ByIdMap.sparse`, unknown → BROWN 0; EVIL 99;
///   index 18); fox `Type` (string codec, `snow` = 1; 18); parrot `Variant`
///   (`ByIdMap.continuous` CLAMP, 0..4; 20); axolotl `Variant` (ZERO
///   strategy, 0..4; 18); llama `Variant` (CLAMP, 0..3; 21 after the chest
///   flag 19 and strength 20); mooshroom `Type` (`brown` = 1; 18); horse
///   `Variant` read raw (`setTypeVariant(getIntOr)`, no validation; 19).
///   Every default (0 / red) is omitted from pairing.
/// EXPECT: the per-row byte/int listed in the table.
/// DETECTS: unvalidated or wrongly clamped variant ids, missing horse raw
///   value, defaults sent.
async fn int_variant_tags(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let rows: [(&str, &str, u8, Option<i32>); 26] = [
        ("rabbit", "RabbitType:0", 18, None),
        ("rabbit", "RabbitType:1", 18, Some(1)),
        ("rabbit", "RabbitType:2", 18, Some(2)),
        ("rabbit", "RabbitType:3", 18, Some(3)),
        ("rabbit", "RabbitType:4", 18, Some(4)),
        ("rabbit", "RabbitType:5", 18, Some(5)),
        ("rabbit", "RabbitType:99", 18, Some(99)),
        ("rabbit", "RabbitType:7", 18, None),
        ("fox", "Type:\"red\"", 18, None),
        ("fox", "Type:\"snow\"", 18, Some(1)),
        ("parrot", "Variant:3", 20, Some(3)),
        ("parrot", "Variant:9", 20, Some(4)),
        ("parrot", "Variant:-3", 20, None),
        ("axolotl", "Variant:1", 18, Some(1)),
        ("axolotl", "Variant:4", 18, Some(4)),
        ("axolotl", "Variant:7", 18, None),
        ("llama", "Variant:2", 21, Some(2)),
        ("llama", "Variant:8", 21, Some(3)),
        ("llama", "Variant:0", 21, None),
        ("mooshroom", "Type:\"red\"", 18, None),
        ("mooshroom", "Type:\"brown\"", 18, Some(1)),
        ("horse", "Variant:0", 19, None),
        ("horse", "Variant:6", 19, Some(6)),
        ("horse", "Variant:1030", 19, Some(1030)),
        ("horse", "Variant:99999", 19, Some(99999)),
        ("parrot", "Variant:0", 20, None),
    ];
    let mut wrong = Vec::new();
    for (i, (kind, tag, index, want)) in rows.iter().enumerate() {
        let pos = [
            -12.5 + 3.0 * (i % 9) as f64,
            64.0,
            6.5 + 4.0 * (i / 9) as f64,
        ];
        let s = summon(b, &c, kind, pos, &format!("{{NoAI:1b,{tag}}}")).await;
        b.quiet().await;
        let got = match pairing_value(&c.events_since(0), s.id, *index) {
            Some(MetaValue::Int(v)) => Some(v),
            None => None,
            other => {
                wrong.push(format!(
                    "{kind} {tag}: index {index} must be an INT; got {other:?}"
                ));
                continue;
            }
        };
        if got != *want {
            wrong.push(format!(
                "{kind} {tag}: index {index} = {want:?}; got {got:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "int variant rows:\n{}", wrong.join("\n"));
    c.assert_healthy();
}

dual! {
    summon_flag_tags_reach_pairing_entity_data => entity_flag_tags_reach_pairing_data();
    silent_mob_is_hit_without_a_hurt_sound => silent_mob_takes_the_hit_without_a_hurt_sound();
    invulnerable_mob_ignores_survival_hits_but_not_creative_hits_or_kill => invulnerable_mob_rejects_survival_hits_only();
    noai_mob_hangs_without_any_movement_packet => noai_mob_never_moves();
    health_and_attribute_tags_set_clamped_health_and_bases => health_and_attribute_tags();
    equipment_tag_pairs_every_slot_by_ordinal => equipment_tag_pairs_set_equipment();
    drop_chances_under_kill_drop_only_preserved_items => drop_chances_under_kill_command();
    drop_chances_under_player_kill_one_drops_zero_never => drop_chances_under_player_kill();
    age_isbaby_and_agelocked_tags => age_and_baby_tags();
    sheep_color_tag_every_dye => sheep_color_tag_all_sixteen();
    registry_variant_tags_use_synced_registry_ids => registry_variant_tags();
    int_variant_tags_validate_clamp_or_pass_raw => int_variant_tags();
}
