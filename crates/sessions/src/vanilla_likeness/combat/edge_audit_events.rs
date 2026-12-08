//! Remaining protocol-visible branches of player/living damage found by the
//! audit matrix: the `ENTITY_DAMAGE` game event, the non-finite damage
//! clamp, the below-world boundary, lightning fire per difficulty, the
//! helmet path of the other `damages_helmet` types, and shoulder parrots
//! dropped by damage. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/` and `unz/data/minecraft/`):
//! - `world/entity/player/Player.java` `actuallyHurt`: `if (dmg != 0.0F) {
//!   ...; this.gameEvent(GameEvent.ENTITY_DAMAGE); }` (after absorption).
//! - `world/level/gameevent/vibrations/VibrationSystem.java`: frequency of
//!   `entity_damage` is 7 (non-zero, so a sculk sensor can receive it);
//!   `world/level/block/entity/SculkSensorBlockEntity.java`
//!   `getListenerRadius` 8, `canReceiveVibration` (inactive phase),
//!   `onReceiveVibration` → `SculkSensorBlock.activate` → block state
//!   `sculk_sensor_phase=active` (`setBlockAndUpdate`).
//! - `world/entity/LivingEntity.java` `hurtServer`: after blocking, freezing
//!   and helmet, `if (Float.isNaN(damage) || Float.isInfinite(damage))
//!   damage = Float.MAX_VALUE`; `getDamageAfterMagicAbsorb`: Resistance
//!   `absorb = 25 - (amp + 1) * 5`, `damage = max(damage * absorb / 25, 0)`,
//!   `if (damage <= 0) return 0`; `Player.hurtServer` HARD scaling
//!   `damage * 3.0F / 2.0F` for `always` types (`damage_type/explosion.json`).
//! - `world/entity/Entity.java` `checkBelowWorld`: `getY() < minY - 64` →
//!   `onBelowWorld`; `LivingEntity.onBelowWorld` → `hurt(fellOutOfWorld(), 4.0F)`.
//! - `world/entity/LightningBolt.java`: constructor `life = 2`, `flashes =
//!   random.nextInt(3) + 1`; `tick`: at `life == 2` NORMAL/HARD →
//!   `spawnFire(4)`; later re-flash when `life < -random.nextInt(10)` →
//!   `spawnFire(0)` at any difficulty; `spawnFire` places fire at the bolt's
//!   own block first when it is air and fire can survive
//!   (`canSpreadFireAround`: `fire_spread_radius_around_player` 128).
//! - `LivingEntity.hurtServer` `DAMAGES_HELMET` (`tags/damage_type/damages_helmet.json`:
//!   falling_anvil, falling_block, falling_stalactite): `hurtHelmet(source,
//!   damage)` then `damage *= 0.75F`; `Player.hurtHelmet`/`hurtArmor` →
//!   `doHurtEquipment` (`(int) max(1, damage / 4)` per piece).
//! - `world/entity/animal/parrot/ShoulderRidingEntity.java` (`canSitOnShoulder`:
//!   `rideCooldownCounter > 100`, counted per entity tick),
//!   `world/entity/ai/goal/LandOnOwnersShoulderGoal.java` (bounding boxes
//!   intersect → `setEntityOnShoulder` → `discard`),
//!   `server/level/ServerPlayer.java` `setEntityOnShoulder` (on ground →
//!   `timeEntitySatOnShoulder = gameTime`), `removeEntitiesOnShoulder`
//!   (`timeEntitySatOnShoulder + 20 < gameTime` → respawn the parrot),
//!   called from `Player.hurtServer` before scaling.
use super::edge_audit_support::*;
use super::edge_death_common::{DEFENDER, damage, duelists};
use super::edge_defense_support::{dtype, give_effect, health_after_first, wear};
use super::edge_mobs_support::{Diff, dual, set_difficulty, summon_configured};
use super::formulas::after_armor;
use super::pvp_support::op_command;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

fn block_name(c: &Client, p: [i32; 3]) -> Option<String> {
    c.st().block(p).map(|s| {
        vanilla::describe_state(s)
            .trim_start_matches("minecraft:")
            .to_string()
    })
}
fn is_fire(c: &Client, p: [i32; 3]) -> bool {
    block_name(c, p).is_some_and(|d| d == "fire" || d.starts_with("fire["))
}
fn sensor_phase(c: &Client, p: [i32; 3]) -> Option<String> {
    let d = block_name(c, p)?;
    let i = d.find("sculk_sensor_phase=")?;
    Some(
        d[i + "sculk_sensor_phase=".len()..]
            .split([',', ']'])
            .next()
            .unwrap_or("")
            .to_string(),
    )
}

// ------------------------------------------------------- ENTITY_DAMAGE event

const SENSOR: [i32; 3] = [2, 64, 3];

/// VANILLA: module docs. A sculk sensor at (2, 64, 3) listens 8 blocks; the
///   defender at (2.5, 64, 0.5) is about 3.04 blocks from its centre, so a
///   vibration arrives after `floor(distance)` = 3 ticks. After 20 quiet
///   ticks the sensor is inactive. `absorbed`: the defender first gets
///   Absorption I (4.0 absorption), so `/damage ... 2 generic` is fully
///   absorbed (dmg 0 after absorption).
/// EXPECT: plain hit: the sensor turns `sculk_sensor_phase=active` within
///   10 ticks of `/damage PvpDefender 2 minecraft:generic`; fully absorbed
///   hit: a `generic` DamageEvent is still sent (full hit in `hurtServer`),
///   health stays 20.0 and the sensor stays inactive for 20 ticks.
/// DETECTS: no `entity_damage` game event on player damage, or one emitted
///   for a hit that the absorption pool swallowed entirely.
async fn sensor_hears_damage(b: &Backend, absorbed: bool) {
    let (a, d) = duelists(b, &[], &[]).await;
    b.set_block(SENSOR, "sculk_sensor", &[]).await;
    b.tick_bulk(20).await;
    assert_eq!(
        sensor_phase(&a, SENSOR).as_deref(),
        Some("inactive"),
        "PRECONDITION: quiet sculk sensor"
    );
    if absorbed {
        give_effect(b, &d, DEFENDER, "absorption", 0, 60, false).await;
        b.tick_bulk(2).await;
    }
    let (am, dm) = (a.mark(), d.mark());
    damage(b, &a, DEFENDER, 2.0, "generic", None).await;
    if absorbed {
        b.tick_bulk(20).await;
        let dev = d.events_since(dm);
        assert_eq!(
            count_hits(&d, &dev, d.entity(), "generic"),
            1,
            "the absorbed hit is still a full hit: {}",
            quiet(&dev)
        );
        assert_health(&d, 20.0, "fully absorbed hit");
        assert_eq!(
            sensor_phase(&a, SENSOR).as_deref(),
            Some("inactive"),
            "no entity_damage event for a fully absorbed hit: {}",
            quiet(&a.events_since(am))
        );
    } else {
        b.until(&a, 10, "sculk sensor activated by entity_damage", |st| {
            st.block(SENSOR)
                .is_some_and(|s| vanilla::describe_state(s).contains("sculk_sensor_phase=active"))
        })
        .await;
        assert_health(&d, 18.0, "PRECONDITION: plain 2.0 generic hit");
    }
    healthy_except_vibration_particles(&a);
    healthy_except_vibration_particles(&d);
}

/// `assert_healthy` that tolerates exactly one known harness gap: the
/// shared particle decoder has no codec for `minecraft:vibration`
/// (`core/particles/VibrationParticleOption.java`: PositionSource + int
/// arrival ticks), which an activated sculk sensor's vibration sends in a
/// ClientboundLevelParticlesPacket. Every other decode error and any
/// disconnect still fail (harness request in the area doc).
fn healthy_except_vibration_particles(c: &Client) {
    let st = c.st();
    let other: Vec<&String> = st
        .decode_errors
        .iter()
        .filter(|e| !e.contains("no codec for particle options vibration"))
        .collect();
    assert!(
        other.is_empty(),
        "{}: packets failed vanilla decoding: {other:#?}",
        st.name
    );
    assert!(
        st.closed.is_none(),
        "{}: connection closed: {:?}",
        st.name,
        st.closed
    );
}
async fn sensor_plain(b: &Backend) {
    sensor_hears_damage(b, false).await;
}
async fn sensor_absorbed(b: &Backend) {
    sensor_hears_damage(b, true).await;
}

// ------------------------------------------------- non-finite damage clamp

/// VANILLA: module docs. At HARD, `/damage PvpDefender <Float.MAX_VALUE>
///   minecraft:explosion` scales to `MAX * 3 / 2` = +Infinity, which
///   `LivingEntity.hurtServer` clamps to `Float.MAX_VALUE`. With Resistance
///   V (`amp` 4) `absorb = 0`: `MAX * 0 = 0` → 0 damage, so the defender
///   survives at 20.0 (an unclamped +Infinity would give `Inf * 0 = NaN`,
///   which `getDamageAfterMagicAbsorb` does not reject). With Resistance IV
///   (`amp` 3) `absorb = 5`: `MAX * 5` overflows to +Infinity, `/ 25` stays
///   +Infinity → lethal.
/// EXPECT: one `explosion` DamageEvent for the defender in both rows;
///   amp 4: health stays 20.0 over 5 ticks; amp 3: SetHealth 0.0.
/// DETECTS: no clamp (NaN health), clamping to a finite value other than
///   `Float.MAX_VALUE`, scaling applied after the clamp.
async fn clamp_row(b: &Backend, amp: u8) {
    let (a, d) = duelists(b, &[], &[]).await;
    set_difficulty(b, &a, Diff::Hard).await;
    give_effect(b, &d, DEFENDER, "resistance", amp, 60, false).await;
    b.tick_bulk(2).await;
    let dm = d.mark();
    damage(b, &a, DEFENDER, f32::MAX, "explosion", None).await;
    b.tick_bulk(5).await;
    let dev = d.events_since(dm);
    assert_eq!(
        count_hits(&d, &dev, d.entity(), "explosion"),
        1,
        "one explosion hit: {}",
        quiet(&dev)
    );
    if amp == 4 {
        assert_health(
            &d,
            20.0,
            "Float.MAX_VALUE x 0 (Resistance V) after the clamp",
        );
    } else {
        assert_eq!(
            health_after_first(&dev, d.entity(), dtype(&d, "explosion")),
            Some(0.0),
            "lethal through Resistance IV: {}",
            quiet(&dev)
        );
    }
    a.assert_healthy();
    d.assert_healthy();
}
async fn clamp_resistance_five(b: &Backend) {
    clamp_row(b, 4).await;
}
async fn clamp_resistance_four(b: &Backend) {
    clamp_row(b, 3).await;
}

// ------------------------------------------------------- below-world boundary

/// VANILLA: module docs. The flat test world has `minY` -64, so the
///   threshold is y < -128. A pig with `NoGravity` and `NoAI` stays exactly
///   where `/summon` put it (no gravity, no AI movement, zero motion).
///   The pig's first tick runs in the summon step, before the observer
///   tracks it (AddEntity is sent by the chunk map after entity ticks), so
///   the first hit's DamageEvent is not observable; the second full hit
///   follows 10 or 11 ticks later (`damageCooldownTime`), the third 10 or 11
///   after that (pig health 10: 10 → 6 → 2 → dead).
/// EXPECT: y = -128.01: within 14 more ticks at least one `out_of_world`
///   DamageEvent for the pig, and its last synced health (LivingEntity data
///   index 9) is 2.0; y = -128.0 (not strictly below): no DamageEvent, no
///   removal and health 10.0 for 30 ticks.
/// DETECTS: `<=` instead of `<`, a threshold other than `minY - 64`, mobs
///   discarded instead of hurt below the world.
async fn below_world(b: &Backend, y: f64, hurts: bool) {
    let (a, _d) = duelists(b, &[], &[]).await;
    let m = a.mark();
    let pig = summon_configured(
        b,
        &a,
        "pig",
        [6.5, y, 0.5],
        "{NoGravity:1b,NoAI:1b,PersistenceRequired:1b}",
    )
    .await;
    b.tick_bulk(if hurts { 14 } else { 30 }).await;
    let ev = a.events_since(m);
    let n = count_hits(&a, &ev, pig, "out_of_world");
    let health = meta_of(&a, pig, 9);
    if hurts {
        assert!(n >= 1, "pig at y = {y} is below minY - 64: {}", quiet(&ev));
        assert_eq!(
            health,
            Some(MetaValue::Float(2.0)),
            "pig health after two 4.0 hits: {}",
            quiet(&ev)
        );
    } else {
        assert_eq!(
            n,
            0,
            "pig at y = {y} is not below minY - 64: {}",
            quiet(&ev)
        );
        let removed = ev
            .iter()
            .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&pig)));
        assert!(!removed, "pig must stay: {}", quiet(&ev));
        assert_eq!(
            health,
            Some(MetaValue::Float(10.0)),
            "pig health untouched: {}",
            quiet(&ev)
        );
    }
    a.assert_healthy();
}
async fn below_world_hurts(b: &Backend) {
    below_world(b, -128.01, true).await;
}
async fn at_world_limit_safe(b: &Backend) {
    below_world(b, -128.0, false).await;
}

// ------------------------------------------------------- lightning fire

const BOLT: [f64; 3] = [10.5, 64.0, 0.5];
const BOLT_BLOCK: [i32; 3] = [10, 64, 0];

/// VANILLA: module docs. A bolt summoned at (10.5, 64, 0.5) (air above the
///   flat world's grass; both players more than 3 blocks away). With the
///   server frozen, `/summon` plus one step is exactly the bolt's first
///   tick (`life == 2`).
/// EXPECT: NORMAL: the bolt's block (10, 64, 0) is fire after that first
///   tick. EASY: no fire there after two bolt ticks (no `spawnFire(4)`; the
///   first re-flash needs `life < -nextInt(10)`, i.e. tick 3 or later), and
///   fire there within 12 more ticks (a re-flash is guaranteed:
///   `flashes >= 1`, and `life <= -10` satisfies the condition for every
///   roll).
/// DETECTS: lightning fire ignoring difficulty, no fire at all at EASY
///   (re-flash fire missing), the strike block not set on fire first.
async fn lightning_fire(b: &Backend, diff: Diff) {
    let (a, _d) = duelists(b, &[], &[]).await;
    set_difficulty(b, &a, diff).await;
    assert!(
        !is_fire(&a, BOLT_BLOCK),
        "PRECONDITION: no fire before the bolt"
    );
    summon_cmd(b, &a, &a, "lightning_bolt", BOLT, None).await;
    if diff == Diff::Normal {
        assert!(
            is_fire(&a, BOLT_BLOCK),
            "NORMAL: fire at the strike block on the bolt's first tick: {:?}",
            block_name(&a, BOLT_BLOCK)
        );
    } else {
        b.tick_bulk(1).await;
        assert!(
            !is_fire(&a, BOLT_BLOCK),
            "EASY: no fire during the first two bolt ticks: {:?}",
            block_name(&a, BOLT_BLOCK)
        );
        b.until(
            &a,
            12,
            "EASY: re-flash sets the strike block on fire",
            |st| {
                st.block(BOLT_BLOCK).is_some_and(|s| {
                    let d = vanilla::describe_state(s);
                    let d = d.trim_start_matches("minecraft:");
                    d == "fire" || d.starts_with("fire[")
                })
            },
        )
        .await;
    }
    a.assert_healthy();
}
async fn lightning_fire_normal(b: &Backend) {
    lightning_fire(b, Diff::Normal).await;
}
async fn lightning_fire_easy(b: &Backend) {
    lightning_fire(b, Diff::Easy).await;
}

// ------------------------------------------------------- damages_helmet types

/// VANILLA: module docs. `/damage PvpDefender 8 minecraft:<ty>` (no entity)
///   on a defender wearing only an iron helmet (armor 2): `hurtHelmet(8)`
///   wears it `(int) max(1, 2) = 2`, damage becomes 6, `hurtArmor(6)` wears
///   it `(int) max(1, 1.5) = 1` more, and armor 2 reduces 6 to
///   `after_armor(6, 2, 0)`.
/// EXPECT: health `20 - after_armor(6, 2, 0)`; helmet durability damage 3;
///   one DamageEvent of `ty`.
/// DETECTS: the helmet path limited to `falling_anvil`, the 0.75 factor
///   missing for falling blocks and stalactites.
async fn helmet_row(b: &Backend, ty: &str) {
    let (a, d) = duelists(b, &[], &[(HEAD, "iron_helmet", 1)]).await;
    let dm = d.mark();
    damage(b, &a, DEFENDER, 8.0, ty, None).await;
    b.tick_bulk(2).await;
    let dev = d.events_since(dm);
    assert_eq!(
        count_hits(&d, &dev, d.entity(), ty),
        1,
        "one {ty} hit: {}",
        quiet(&dev)
    );
    assert_health(
        &d,
        20.0f32 - after_armor(6.0, 2.0, 0.0),
        &format!("{ty} on an iron helmet"),
    );
    assert_eq!(
        wear(b, &d, &[HEAD]).await,
        vec![Some(3)],
        "{ty}: helmet worn by hurtHelmet(8) and hurtArmor(6)"
    );
    a.assert_healthy();
    d.assert_healthy();
}
async fn helmet_falling_block(b: &Backend) {
    helmet_row(b, "falling_block").await;
}
async fn helmet_falling_stalactite(b: &Backend) {
    helmet_row(b, "falling_stalactite").await;
}

// ------------------------------------------------------- shoulder parrot

/// `Owner:[I;...]` of a UUID (`UUIDUtil.uuidToIntArray`: four big-endian ints).
fn uuid_ints(u: [u8; 16]) -> String {
    let w: Vec<String> = u
        .chunks(4)
        .map(|c| i32::from_be_bytes([c[0], c[1], c[2], c[3]]).to_string())
        .collect();
    format!("[I;{}]", w.join(","))
}

/// VANILLA: module docs. A parrot owned by the defender is summoned at the
///   defender's feet and ticked 101 times (`canSitOnShoulder`); if it has
///   not landed yet it is teleported onto the defender, whose box it then
///   intersects. Landing is seen by the attacker as the parrot's
///   RemoveEntities. `/damage PvpDefender 1 minecraft:generic` then runs
///   `gap` ticks after the landing.
/// EXPECT: gap 25 (> 20): a new parrot AddEntity reaches the attacker within
///   2 ticks of the hit. gap 5 (≤ 20): no parrot AddEntity within 5 ticks.
///   Both: one `generic` DamageEvent, health 19.0.
/// DETECTS: shoulder parrots never dropped by damage, dropped without the
///   20-tick grace, or only dropped on death.
async fn shoulder(b: &Backend, gap: u64) {
    let (a, d) = duelists(b, &[], &[]).await;
    let nbt = format!("{{Owner:{},PersistenceRequired:1b}}", uuid_ints(d.uuid()));
    let m0 = a.mark();
    let parrot = summon_configured(b, &a, "parrot", B_POS, &nbt).await;
    b.tick_bulk(101).await;
    let landed = |a: &Client| {
        a.events_since(m0)
            .iter()
            .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&parrot)))
    };
    if !landed(&a) {
        op_command(
            b,
            &a,
            &format!("tp @e[type=minecraft:parrot,limit=1] {DEFENDER}"),
            "Teleported ",
            "commands.teleport.success",
        )
        .await;
    }
    b.until(
        &a,
        20,
        "PRECONDITION: parrot landed on the defender's shoulder",
        move |st| {
            st.events[m0..]
                .iter()
                .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&parrot)))
        },
    )
    .await;
    b.tick_bulk(gap).await;
    let (am, dm) = (a.mark(), d.mark());
    damage(b, &a, DEFENDER, 1.0, "generic", None).await;
    b.tick_bulk(if gap > 20 { 2 } else { 5 }).await;
    let (aev, dev) = (a.events_since(am), d.events_since(dm));
    assert_eq!(
        count_hits(&d, &dev, d.entity(), "generic"),
        1,
        "one generic hit: {}",
        quiet(&dev)
    );
    assert_health(&d, 19.0, "1.0 generic");
    let respawned = aev.iter().any(
        |e| matches!(&e.pkt, Cb::AddEntity { kind, .. } if *kind == vanilla::entity_type("parrot")),
    );
    if gap > 20 {
        assert!(
            respawned,
            "damage {gap} ticks after landing drops the parrot: {}",
            quiet(&aev)
        );
    } else {
        assert!(
            !respawned,
            "damage within 20 ticks of landing keeps the parrot: {}",
            quiet(&aev)
        );
    }
    a.assert_healthy();
    d.assert_healthy();
}
async fn shoulder_late(b: &Backend) {
    shoulder(b, 25).await;
}
async fn shoulder_early(b: &Backend) {
    shoulder(b, 5).await;
}

// ------------------------------------------------------- dimension change

/// VANILLA: `server/level/ServerPlayer.java` `isInvulnerableTo`:
///   `isChangingDimension() && !source.is(ENDER_PEARL)`; `teleport` to
///   another level sets `isChangingDimension = true` and sends Respawn;
///   `ServerGamePacketListenerImpl.handleAcceptTeleportPacket` (matching
///   id) → `hasChangedDimension()` clears it. Setup (stock console): a
///   force-loaded obsidian floor with air above at (0, 63, 0) in the Nether,
///   then `/execute in minecraft:the_nether run tp PvpDefender 0.5 64 0.5`
///   while the defender does not answer the teleport.
/// EXPECT: `generic`: `/damage PvpDefender 2 minecraft:generic` is rejected
///   (`commands.damage.invulnerable`), no SetHealth, health 20.0; after the
///   defender accepts the teleport, the same command applies (one SetHealth,
///   18.0). `ender_pearl`: applies while the teleport is still pending (one
///   SetHealth, 18.0). Health (SetHealth) is the observable here: in stock
///   runs no DamageEvent reached the player after this console dimension
///   change even when the damage applied (open question in the area doc).
/// DETECTS: no dimension-change invulnerability, or one that also blocks
///   ender pearl damage, or one that outlives the teleport acknowledgement.
async fn changing_dimension(b: &Backend, pearl: bool) {
    let (a, d) = duelists(b, &[], &[]).await;
    for cmd in [
        "execute in minecraft:the_nether run forceload add 0 0",
        "execute in minecraft:the_nether run fill -2 63 -2 2 63 2 minecraft:obsidian",
        "execute in minecraft:the_nether run fill -2 64 -2 2 67 2 minecraft:air",
    ] {
        let fb = if cmd.contains("forceload") {
            "force loaded"
        } else {
            "illed"
        };
        op_command(b, &a, cmd, fb, "commands.").await;
    }
    d.st().auto.teleport = false;
    let m = d.mark();
    op_command(
        b,
        &a,
        &format!("execute in minecraft:the_nether run tp {DEFENDER} 0.5 64 0.5"),
        "Teleported ",
        "commands.teleport.success",
    )
    .await;
    b.until(
        &d,
        20,
        "PRECONDITION: Respawn into the Nether and a pending teleport",
        move |st| {
            st.events[m..]
                .iter()
                .any(|e| e.id == vanilla::play_cb::RESPAWN)
                && st.pending_teleport.is_some()
        },
    )
    .await;
    // The player's TrackedEntity in the new level (the target of
    // `sendToTrackingPlayersAndSelf`, hence of the DamageEvent) exists only
    // once its entity section is tracked (`ChunkMap.addEntity` via the
    // entity manager); a first stock run that damaged 3 ticks after the
    // acknowledgement saw SetHealth 18 but no DamageEvent. Wait 40 ticks
    // (the server re-sends the pending teleport every 20 ticks; the flag
    // stays set) before any damage.
    b.tick_bulk(40).await;
    assert!(
        d.st().pending_teleport.is_some(),
        "PRECONDITION: teleport still unacknowledged"
    );
    let dm = d.mark();
    if pearl {
        damage(b, &a, DEFENDER, 2.0, "ender_pearl", None).await;
        b.tick_bulk(2).await;
        let dev = d.events_since(dm);
        assert_eq!(
            super::edge_defense_support::health_values(&dev),
            vec![18.0],
            "ender pearl damage during the dimension change: {}",
            quiet(&dev)
        );
    } else {
        damage_rejected(b, &a, DEFENDER, 2.0, "generic").await;
        b.tick_bulk(3).await;
        let dev = d.events_since(dm);
        assert!(
            super::edge_defense_support::health_values(&dev).is_empty(),
            "no health change while changing dimension: {}",
            quiet(&dev)
        );
        assert_health(&d, 20.0, "generic while changing dimension");
        let (id, pos, rot) = {
            let st = d.st();
            (
                st.pending_teleport.expect("pending teleport"),
                st.position.expect("position"),
                st.rotation,
            )
        };
        d.send_all(vec![
            out::accept_teleport(id, pos, rot.0, rot.1),
            out::move_pos(pos, true),
            out::client_tick_end(),
        ]);
        d.st().pending_teleport = None;
        b.quiet().await;
        b.tick_bulk(5).await;
        let dm2 = d.mark();
        damage(b, &a, DEFENDER, 2.0, "generic", None).await;
        b.tick_bulk(2).await;
        let dev2 = d.events_since(dm2);
        assert_eq!(
            super::edge_defense_support::health_values(&dev2),
            vec![18.0],
            "generic damage after the teleport is accepted: {}",
            quiet(&dev2)
        );
    }
    a.assert_healthy();
    super::edge_death2_support::assert_healthy_except_dimension_chunks(&d);
}
async fn changing_dimension_generic(b: &Backend) {
    changing_dimension(b, false).await;
}
async fn changing_dimension_pearl(b: &Backend) {
    changing_dimension(b, true).await;
}

dual! {
    generic_rejected_until_dimension_change_acknowledged / stock_generic_rejected_until_dimension_change_acknowledged => changing_dimension_generic();
    ender_pearl_damage_applies_during_dimension_change / stock_ender_pearl_damage_applies_during_dimension_change => changing_dimension_pearl();
    damage_vibration_activates_sculk_sensor / stock_damage_vibration_activates_sculk_sensor => sensor_plain();
    fully_absorbed_hit_emits_no_damage_vibration / stock_fully_absorbed_hit_emits_no_damage_vibration => sensor_absorbed();
    infinite_hard_explosion_clamped_then_zeroed_by_resistance_five / stock_infinite_hard_explosion_clamped_then_zeroed_by_resistance_five => clamp_resistance_five();
    infinite_hard_explosion_lethal_through_resistance_four / stock_infinite_hard_explosion_lethal_through_resistance_four => clamp_resistance_four();
    pig_just_below_world_limit_takes_out_of_world / stock_pig_just_below_world_limit_takes_out_of_world => below_world_hurts();
    pig_exactly_at_world_limit_is_safe / stock_pig_exactly_at_world_limit_is_safe => at_world_limit_safe();
    lightning_at_normal_ignites_strike_block_first_tick / stock_lightning_at_normal_ignites_strike_block_first_tick => lightning_fire_normal();
    lightning_at_easy_ignites_only_on_reflash / stock_lightning_at_easy_ignites_only_on_reflash => lightning_fire_easy();
    falling_block_damage_wears_and_softens_helmet / stock_falling_block_damage_wears_and_softens_helmet => helmet_falling_block();
    falling_stalactite_damage_wears_and_softens_helmet / stock_falling_stalactite_damage_wears_and_softens_helmet => helmet_falling_stalactite();
    damage_25_ticks_after_landing_drops_shoulder_parrot / stock_damage_25_ticks_after_landing_drops_shoulder_parrot => shoulder_late();
    damage_5_ticks_after_landing_keeps_shoulder_parrot / stock_damage_5_ticks_after_landing_keeps_shoulder_parrot => shoulder_early();
}

#[test]
fn edge_audit_events_anchor_values() {
    // Player.hurtServer HARD: MAX * 3 overflows; / 2 stays infinite.
    let hard = f32::MAX * 3.0f32 / 2.0f32;
    assert!(hard.is_infinite());
    // Clamp then Resistance V: MAX * 0 = 0; unclamped: Inf * 0 = NaN.
    assert_eq!((f32::MAX * 0.0f32 / 25.0f32).max(0.0), 0.0);
    assert!((hard * 0.0f32).is_nan());
    // Resistance IV: MAX * 5 overflows.
    assert!((f32::MAX * 5.0f32 / 25.0f32).is_infinite());
    // f32::MAX prints as an integer literal that Float.parseFloat maps back to MAX.
    assert_eq!(format!("{}", f32::MAX).parse::<f32>().unwrap(), f32::MAX);
    assert_eq!(
        uuid_ints([0, 0, 0, 1, 255, 255, 255, 255, 0, 0, 0, 0, 128, 0, 0, 0]),
        "[I;1,-1,0,-2147483648]"
    );
}
